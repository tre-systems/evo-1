use hecs::{Entity, World};
use rand::{rngs::StdRng, Rng, SeedableRng};
use std::collections::HashSet;

pub mod components;
mod interactions;
pub mod motion;
mod movement;
mod perception;
mod reproduction;
pub mod spatial;

pub use components::*;
pub use motion::MotionSettings;
pub use perception::PREDATOR_TRAIT_THRESHOLD;
pub use spatial::{IndexGrid, SpatialGrid};

/// Short-lived world-space ripple triggered by births, predation strikes, and nutrient blooms.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VisualPulse {
    pub x: f32,
    pub y: f32,
    pub hue: f32,
    /// `0` = birth bloom, `1` = predation strike, `2` = nutrient bloom.
    pub kind: u8,
    pub age: f32,
    pub max_age: f32,
    pub radius: f32,
}

/// Owns the `hecs::World`, spatial index, lifecycle counters, and seeded RNG.
pub struct EcsWorld {
    pub world: World,
    pub canvas_width: f64,
    pub canvas_height: f64,
    pub max_agents: usize,
    pub max_resources: usize,
    pub target_agents: usize,
    pub target_resources: usize,
    pub spatial_grid: SpatialGrid,
    pub(crate) agent_index_grid: IndexGrid,
    pub(crate) resource_index_grid: IndexGrid,
    pub(crate) cached_agents: Vec<perception::CachedAgent>,
    pub(crate) cached_resources: Vec<perception::CachedResource>,
    pub consumption_events_this_frame: usize,
    pub total_consumption_events: usize,
    pub birth_events_this_frame: usize,
    pub death_events_this_frame: usize,
    pub kill_events_this_frame: usize,
    pub total_birth_events: usize,
    pub total_death_events: usize,
    pub total_kill_events: usize,
    pub frame_events: Vec<FrameEvent>,
    pub visual_pulses: Vec<VisualPulse>,
    pub(crate) rng: StdRng,
    seed: Option<u64>,
    effective_seed: u64,
    oasis_phase: f64,
}

impl EcsWorld {
    pub fn new(canvas_width: f64, canvas_height: f64) -> Self {
        Self::new_with_population(canvas_width, canvas_height, 10000, 1500, 100, 500)
    }

    pub fn new_with_population(
        canvas_width: f64,
        canvas_height: f64,
        max_agents: usize,
        max_resources: usize,
        initial_agents: usize,
        initial_resources: usize,
    ) -> Self {
        Self::new_with_population_and_seed(
            canvas_width,
            canvas_height,
            max_agents,
            max_resources,
            initial_agents,
            initial_resources,
            None,
        )
    }

    pub fn new_with_population_and_seed(
        canvas_width: f64,
        canvas_height: f64,
        max_agents: usize,
        max_resources: usize,
        initial_agents: usize,
        initial_resources: usize,
        seed: Option<u64>,
    ) -> Self {
        let world = World::new();
        let spatial_grid = SpatialGrid::new(canvas_width, canvas_height, 50.0);
        let agent_index_grid = IndexGrid::new(canvas_width, canvas_height, 50.0);
        let resource_index_grid = IndexGrid::new(canvas_width, canvas_height, 50.0);
        let (rng, effective_seed) = Self::rng_from_seed(seed);

        let mut ecs_world = Self {
            world,
            canvas_width,
            canvas_height,
            max_agents,
            max_resources,
            target_agents: initial_agents.min(max_agents),
            target_resources: initial_resources.min(max_resources),
            spatial_grid,
            agent_index_grid,
            resource_index_grid,
            cached_agents: Vec::with_capacity(initial_agents.min(max_agents)),
            cached_resources: Vec::with_capacity(initial_resources.min(max_resources)),
            consumption_events_this_frame: 0,
            total_consumption_events: 0,
            birth_events_this_frame: 0,
            death_events_this_frame: 0,
            kill_events_this_frame: 0,
            total_birth_events: 0,
            total_death_events: 0,
            total_kill_events: 0,
            frame_events: Vec::new(),
            visual_pulses: Vec::new(),
            rng,
            seed,
            effective_seed,
            oasis_phase: 0.0,
        };

        ecs_world.spawn_initial_population(
            initial_agents.min(max_agents),
            initial_resources.min(max_resources),
        );

        ecs_world
    }

    /// Returns the concrete `u64` seed driving this world's RNG (explicit or entropy-picked).
    pub fn active_seed(&self) -> u64 {
        self.effective_seed
    }

    /// Returns the explicit seed configured for reproducible resets, if any.
    pub fn configured_seed(&self) -> Option<u64> {
        self.seed
    }

    fn rng_from_seed(seed: Option<u64>) -> (StdRng, u64) {
        let effective_seed = seed.unwrap_or_else(|| rand::random_range(100_000..1_000_000_000));
        (StdRng::seed_from_u64(effective_seed), effective_seed)
    }

    pub fn update(&mut self) {
        let delta_time = 10.0 / 60.0;
        self.begin_frame();
        self.advance_environment(delta_time);

        self.update_resources(delta_time);
        self.rebuild_tick_caches();
        self.handle_consumption();
        self.update_all_agents_batched(delta_time, MotionSettings::default(), false);
        self.handle_death();
        self.handle_reproduction();
        self.handle_resource_depletion();
    }

    /// Rebuilds flat cache-hot agent/resource arrays and separate `u32` spatial grids once per tick.
    pub fn rebuild_tick_caches(&mut self) {
        self.cached_agents.clear();
        self.cached_resources.clear();
        self.agent_index_grid.clear();
        self.resource_index_grid.clear();

        for (entity, pos, vel, energy, age, state, genes) in self
            .world
            .query::<(
                Entity,
                &Position,
                &Velocity,
                &Energy,
                &Age,
                &AgentState,
                &Genes,
            )>()
            .with::<&AgentTag>()
            .iter()
        {
            if energy.current <= 0.0 {
                continue;
            }
            let energy_ratio = if energy.max > 0.0 {
                energy.current / energy.max
            } else {
                0.0
            };
            let predator_drive = genes.is_predator.max(genes.aggression * 0.75);
            let strength = perception::combat_strength(
                genes.attack_power,
                genes.defense,
                genes.size,
                genes.stamina,
            );
            let can_reproduce = Self::is_reproduction_candidate_from_values(
                energy.current,
                energy.max,
                age.value,
                state.last_reproduction,
                genes.reproduction_threshold,
            );
            self.cached_agents.push(perception::CachedAgent {
                entity,
                entity_bits: entity.to_bits().get(),
                x: pos.x,
                y: pos.y,
                dx: vel.dx,
                dy: vel.dy,
                energy_current: energy.current,
                energy_ratio,
                sense_range: genes.sense_range,
                personal_space: genes.personal_space,
                speed: genes.speed,
                size: genes.size,
                color_hue: genes.color_hue,
                aggression: genes.aggression,
                is_predator: genes.is_predator,
                hunting_speed: genes.hunting_speed,
                attack_power: genes.attack_power,
                stealth: genes.stealth,
                pack_mentality: genes.pack_mentality,
                stamina: genes.stamina,
                predator_drive,
                combat_strength: strength,
                can_reproduce,
            });
        }
        // Canonical deterministic order by entity bits
        self.cached_agents.sort_unstable_by_key(|a| a.entity_bits);
        for (idx, agent) in self.cached_agents.iter().enumerate() {
            self.agent_index_grid.add(idx as u32, agent.x, agent.y);
        }

        for (entity, pos, resource) in self
            .world
            .query::<(Entity, &Position, &Resource)>()
            .with::<&ResourceTag>()
            .iter()
        {
            if !resource.is_available() {
                continue;
            }
            let idx = self.cached_resources.len() as u32;
            self.cached_resources.push(perception::CachedResource {
                entity,
                x: pos.x,
                y: pos.y,
                energy: resource.energy,
            });
            self.resource_index_grid.add(idx, pos.x, pos.y);
        }
    }

    pub fn update_all_agents_batched(
        &mut self,
        delta_time: f64,
        motion_settings: MotionSettings,
        use_parallel: bool,
    ) {
        movement::update_all_agents_batched(
            self,
            delta_time,
            self.canvas_width,
            self.canvas_height,
            motion_settings,
            use_parallel,
        );
    }

    pub fn advance_environment(&mut self, delta_time: f64) {
        self.oasis_phase += delta_time;
        let dt_f32 = (delta_time * 0.1).max(0.008) as f32;
        self.visual_pulses.retain_mut(|pulse| {
            pulse.age += dt_f32;
            pulse.age < pulse.max_age
        });
    }

    pub fn push_visual_pulse(
        &mut self,
        x: f64,
        y: f64,
        hue: f64,
        kind: u8,
        max_age: f32,
        radius: f32,
    ) {
        const MAX_PULSES: usize = 128;
        if self.visual_pulses.len() >= MAX_PULSES {
            self.visual_pulses.remove(0);
        }
        self.visual_pulses.push(VisualPulse {
            x: x as f32,
            y: y as f32,
            hue: hue as f32,
            kind,
            age: 0.0,
            max_age: max_age.max(0.1),
            radius: radius.max(6.0),
        });
    }

    pub fn begin_frame(&mut self) {
        self.consumption_events_this_frame = 0;
        self.birth_events_this_frame = 0;
        self.death_events_this_frame = 0;
        self.kill_events_this_frame = 0;
        self.frame_events.clear();
    }

    pub fn resources_consumed_this_frame(&self) -> usize {
        self.frame_events
            .iter()
            .filter_map(|event| match event {
                FrameEvent::ResourceConsumed { resource, .. } => Some(*resource),
                _ => None,
            })
            .collect::<HashSet<_>>()
            .len()
    }

    pub fn handle_resource_depletion(&mut self) {
        interactions::handle_resource_depletion(self);
    }

    pub fn handle_consumption(&mut self) {
        interactions::handle_consumption(self);
    }

    pub fn update_spatial_grid(&mut self) {
        self.spatial_grid.clear();

        for (entity, pos) in self
            .world
            .query::<(Entity, &Position)>()
            .with::<&AgentTag>()
            .iter()
        {
            self.spatial_grid.add_entity(entity, pos.x, pos.y);
        }

        for (entity, pos) in self
            .world
            .query::<(Entity, &Position)>()
            .with::<&ResourceTag>()
            .iter()
        {
            self.spatial_grid.add_entity(entity, pos.x, pos.y);
        }
    }

    fn update_resources(&mut self, delta_time: f64) {
        for resource in self.world.query_mut::<&mut Resource>() {
            resource.update(delta_time);
        }
    }

    pub fn update_single_agent_optimized(
        &mut self,
        entity: Entity,
        delta_time: f64,
        canvas_width: f64,
        canvas_height: f64,
    ) {
        self.update_single_agent_optimized_with_motion(
            entity,
            delta_time,
            canvas_width,
            canvas_height,
            MotionSettings::default(),
        );
    }

    pub fn update_single_agent_optimized_with_motion(
        &mut self,
        entity: Entity,
        delta_time: f64,
        canvas_width: f64,
        canvas_height: f64,
        motion_settings: MotionSettings,
    ) {
        movement::update_single_agent(
            self,
            entity,
            delta_time,
            canvas_width,
            canvas_height,
            motion_settings,
        );
    }

    pub fn handle_death(&mut self) {
        interactions::handle_death(self);
    }

    pub fn handle_reproduction(&mut self) {
        self.handle_reproduction_with_scale(1.0);
    }

    pub fn handle_reproduction_with_scale(&mut self, reproduction_scale: f64) {
        reproduction::handle_reproduction_with_scale(self, reproduction_scale);
    }

    pub fn is_reproduction_candidate_from_values(
        energy_current: f64,
        energy_max: f64,
        age: f64,
        last_reproduction: f64,
        reproduction_threshold: f64,
    ) -> bool {
        reproduction::is_reproduction_candidate_from_values(
            energy_current,
            energy_max,
            age,
            last_reproduction,
            reproduction_threshold,
        )
    }

    pub(crate) fn reproduction_soft_cap(&self) -> usize {
        if self.target_agents == 0 {
            return self.max_agents;
        }

        (self.target_agents + (self.target_agents * 3 / 4)).min(self.max_agents)
    }

    pub(crate) fn spawn_agent(&mut self, x: f64, y: f64, genes: Genes, generation: u32) -> Entity {
        let (clamped_x, clamped_y) = self.clamp_position(x, y);
        let angle = self.rng.random_range(0.0..2.0 * std::f64::consts::PI);
        let size_value = genes.size * 3.0;

        self.world.spawn((
            Position {
                x: clamped_x,
                y: clamped_y,
            },
            Velocity {
                dx: angle.cos() * genes.speed,
                dy: angle.sin() * genes.speed,
            },
            Energy {
                current: 70.0,
                max: 120.0,
            },
            Age { value: 0.0 },
            genes,
            AgentState {
                state: AgentStateEnum::Seeking,
                target_x: None,
                target_y: None,
                last_reproduction: 0.0,
                kills: 0,
                generation,
            },
            DeathAnimation {
                fade: 0.0,
                reason: DeathReason::NaturalCauses,
                is_dying: false,
            },
            SpawnAnimation {
                fade: 0.0,
                spawn_position: Some((clamped_x, clamped_y)),
            },
            Size { value: size_value },
            AgentTag,
        ))
    }

    fn drifting_oasis_center(&self, index: usize) -> (f64, f64) {
        let seed_offset = ((self.effective_seed.wrapping_mul(2_654_435_761) >> 12) as f64) * 0.001;
        let idx = index as f64;
        let t = self.oasis_phase * (0.011 + idx * 0.0035) + seed_offset + idx * 2.094_395;
        let cx = self.canvas_width * (0.5 + 0.30 * (t * 0.85).cos() + 0.08 * (t * 1.9).sin());
        let cy = self.canvas_height * (0.5 + 0.30 * (t * 1.15).sin() + 0.08 * (t * 1.6).cos());
        (cx, cy)
    }

    pub fn spawn_resource(&mut self) {
        let margin = (self.canvas_width.min(self.canvas_height) * 0.05).clamp(8.0, 32.0);
        let max_x = (self.canvas_width - margin).max(margin);
        let max_y = (self.canvas_height - margin).max(margin);

        // 75% of new nutrients cluster around slowly drifting fertile oases; 25% scatter openly.
        let (x, y) = if self.rng.random::<f64>() < 0.75 {
            let oasis_idx = self.rng.random_range(0..3);
            let (ox, oy) = self.drifting_oasis_center(oasis_idx);
            let spread = (self.canvas_width.min(self.canvas_height) * 0.16).clamp(24.0, 140.0);
            let angle = self.rng.random_range(0.0..std::f64::consts::TAU);
            let radial = (self.rng.random::<f64>() + self.rng.random::<f64>()) * 0.5 * spread;
            (
                (ox + angle.cos() * radial).clamp(margin, max_x),
                (oy + angle.sin() * radial).clamp(margin, max_y),
            )
        } else {
            (
                self.rng.random_range(margin..=max_x),
                self.rng.random_range(margin..=max_y),
            )
        };

        let initial_energy = self.rng.random_range(40.0..90.0);
        let max_energy = self.rng.random_range(70.0..120.0);

        self.world.spawn((
            Position { x, y },
            Resource {
                energy: initial_energy,
                max_energy,
                size: 3.0,
                growth_rate: self.rng.random_range(0.1..0.5),
                regeneration_rate: self.rng.random_range(0.08..0.18),
                age: 0.0,
                target_energy: max_energy,
                is_spawning: false,
                spawn_fade: 1.0,
                is_depleting: false,
                deplete_fade: 0.0,
            },
            Size { value: 3.0 },
            ResourceTag,
        ));
    }

    /// Recycles a fallen organism's biomass into a local nutrient bloom within target capacity.
    pub(crate) fn spawn_decomposed_resource(&mut self, x: f64, y: f64, energy: f64) {
        let cap = self.target_resources.min(self.max_resources);
        if cap == 0 || self.get_resource_count() >= cap {
            return;
        }
        let (clamped_x, clamped_y) = self.clamp_position(x, y);
        let initial_energy = energy.clamp(22.0, 68.0);
        let max_energy = (initial_energy * 1.45).clamp(55.0, 110.0);
        self.world.spawn((
            Position {
                x: clamped_x,
                y: clamped_y,
            },
            Resource {
                energy: initial_energy,
                max_energy,
                size: 3.8,
                growth_rate: 0.25,
                regeneration_rate: 0.14,
                age: 0.0,
                target_energy: max_energy,
                is_spawning: false,
                spawn_fade: 1.0,
                is_depleting: false,
                deplete_fade: 0.0,
            },
            Size { value: 3.8 },
            ResourceTag,
        ));
        self.push_visual_pulse(clamped_x, clamped_y, 136.0, 2, 0.55, 18.0);
    }

    fn spawn_initial_population(&mut self, initial_agents: usize, initial_resources: usize) {
        for _ in 0..initial_agents {
            let x = self.rng.random_range(0.0..self.canvas_width);
            let y = self.rng.random_range(0.0..self.canvas_height);
            let genes = self.generate_random_genes();
            self.spawn_agent(x, y, genes, 0);
        }

        for _ in 0..initial_resources {
            self.spawn_resource();
        }
    }

    fn generate_random_genes(&mut self) -> Genes {
        Genes::random_with_rng(&mut self.rng)
    }

    fn clamp_position(&self, x: f64, y: f64) -> (f64, f64) {
        let safe_x = if x.is_finite() {
            x.clamp(0.0, self.canvas_width)
        } else {
            self.canvas_width * 0.5
        };
        let safe_y = if y.is_finite() {
            y.clamp(0.0, self.canvas_height)
        } else {
            self.canvas_height * 0.5
        };
        (safe_x, safe_y)
    }

    pub fn maintain_resource_floor(&mut self, target_resources: usize) {
        let target_resources = target_resources.min(self.max_resources);
        let deficit = target_resources.saturating_sub(self.get_resource_count());
        for _ in 0..deficit.min(8) {
            self.spawn_resource();
        }
    }

    pub fn get_agent_count(&self) -> usize {
        self.world.query::<&AgentTag>().iter().count()
    }

    pub fn get_resource_count(&self) -> usize {
        self.world.query::<&ResourceTag>().iter().count()
    }

    pub fn add_agent(&mut self, x: f64, y: f64) {
        if self.get_agent_count() < self.max_agents {
            let genes = self.generate_random_genes();
            self.spawn_agent(x, y, genes, 0);
        }
    }

    pub fn add_resource(&mut self, x: f64, y: f64) {
        if self.get_resource_count() < self.max_resources {
            let (clamped_x, clamped_y) = self.clamp_position(x, y);
            let _entity = self.world.spawn((
                Position {
                    x: clamped_x,
                    y: clamped_y,
                },
                Resource {
                    energy: 15.0,
                    max_energy: 75.0,
                    size: 4.0,
                    growth_rate: 0.3,
                    regeneration_rate: 0.14,
                    age: 0.0,
                    target_energy: 75.0,
                    is_spawning: true,
                    spawn_fade: 0.35,
                    is_depleting: false,
                    deplete_fade: 0.0,
                },
                Size { value: 4.0 },
                ResourceTag,
            ));
            self.push_visual_pulse(clamped_x, clamped_y, 138.0, 2, 0.65, 22.0);
        }
    }

    pub fn reset(&mut self) {
        self.reset_with_population(100, 500);
    }

    pub fn reset_with_population(&mut self, initial_agents: usize, initial_resources: usize) {
        self.reset_with_population_and_seed(initial_agents, initial_resources, self.seed);
    }

    pub fn reset_with_population_and_seed(
        &mut self,
        initial_agents: usize,
        initial_resources: usize,
        seed: Option<u64>,
    ) {
        self.world = World::new();
        self.spatial_grid.clear();
        let (rng, effective_seed) = Self::rng_from_seed(seed);
        self.rng = rng;
        self.seed = seed;
        self.effective_seed = effective_seed;
        self.target_agents = initial_agents.min(self.max_agents);
        self.target_resources = initial_resources.min(self.max_resources);
        self.consumption_events_this_frame = 0;
        self.total_consumption_events = 0;
        self.birth_events_this_frame = 0;
        self.death_events_this_frame = 0;
        self.kill_events_this_frame = 0;
        self.total_birth_events = 0;
        self.total_death_events = 0;
        self.total_kill_events = 0;
        self.frame_events.clear();
        self.visual_pulses.clear();
        self.oasis_phase = 0.0;
        self.spawn_initial_population(
            initial_agents.min(self.max_agents),
            initial_resources.min(self.max_resources),
        );
    }

    pub fn get_agents(&self) -> Vec<(Position, Velocity, Energy, Age, AgentState, Genes, Size)> {
        self.world
            .query::<(
                &Position,
                &Velocity,
                &Energy,
                &Age,
                &AgentState,
                &Genes,
                &Size,
            )>()
            .with::<&AgentTag>()
            .iter()
            .map(|(pos, vel, energy, age, state, genes, size)| {
                (
                    pos.clone(),
                    vel.clone(),
                    energy.clone(),
                    age.clone(),
                    state.clone(),
                    genes.clone(),
                    size.clone(),
                )
            })
            .collect()
    }

    pub fn get_agent_snapshots(&self) -> Vec<crate::agent::Agent> {
        self.world
            .query::<(
                &Position,
                &Velocity,
                &Energy,
                &Age,
                &AgentState,
                &Genes,
                &DeathAnimation,
                &SpawnAnimation,
            )>()
            .with::<&AgentTag>()
            .iter()
            .map(
                |(pos, vel, energy, age, state, genes, death_anim, spawn_anim)| {
                    crate::agent::Agent {
                        x: pos.x,
                        y: pos.y,
                        dx: vel.dx,
                        dy: vel.dy,
                        energy: energy.current,
                        max_energy: energy.max,
                        age: age.value,
                        genes: genes.clone(),
                        target_x: state.target_x,
                        target_y: state.target_y,
                        state: match state.state {
                            AgentStateEnum::Seeking => crate::agent::AgentState::Seeking,
                            AgentStateEnum::Hunting => crate::agent::AgentState::Hunting,
                            AgentStateEnum::Feeding => crate::agent::AgentState::Feeding,
                            AgentStateEnum::Reproducing => crate::agent::AgentState::Reproducing,
                            AgentStateEnum::Fighting => crate::agent::AgentState::Fighting,
                            AgentStateEnum::Fleeing => crate::agent::AgentState::Fleeing,
                        },
                        last_reproduction: state.last_reproduction,
                        kills: state.kills,
                        generation: state.generation,
                        death_fade: death_anim.fade,
                        death_reason: death_anim.is_dying.then_some(match death_anim.reason {
                            DeathReason::Starvation => crate::agent::DeathReason::Starvation,
                            DeathReason::OldAge => crate::agent::DeathReason::OldAge,
                            DeathReason::KilledByPredator => {
                                crate::agent::DeathReason::KilledByPredator
                            }
                            DeathReason::Combat => crate::agent::DeathReason::Combat,
                            DeathReason::NaturalCauses => crate::agent::DeathReason::NaturalCauses,
                        }),
                        is_dying: death_anim.is_dying,
                        spawn_fade: spawn_anim.fade,
                        spawn_position: spawn_anim.spawn_position,
                    }
                },
            )
            .collect()
    }

    pub fn get_resources(&self) -> Vec<(Position, Resource, Size)> {
        self.world
            .query::<(&Position, &Resource, &Size)>()
            .with::<&ResourceTag>()
            .iter()
            .map(|(pos, resource, _)| {
                (
                    pos.clone(),
                    resource.clone(),
                    Size {
                        value: resource.size,
                    },
                )
            })
            .collect()
    }

    /// Finds the closest living agent within `max_radius` world units of `(x, y)`.
    pub fn pick_agent_near(&self, x: f64, y: f64, max_radius: f64) -> Option<u64> {
        if !x.is_finite() || !y.is_finite() || !max_radius.is_finite() || max_radius <= 0.0 {
            return None;
        }

        let mut best: Option<(u64, f64)> = None;
        for (entity, pos, energy, genes) in self
            .world
            .query::<(Entity, &Position, &Energy, &Genes)>()
            .with::<&AgentTag>()
            .iter()
        {
            if energy.current <= 0.0 {
                continue;
            }
            let energy_ratio = if energy.max > 0.0 {
                (energy.current / energy.max).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let visual_radius = (genes.size * 9.5 * energy_ratio.max(0.22)).max(2.2);
            let dist = ((pos.x - x).powi(2) + (pos.y - y).powi(2)).sqrt();
            let hit_limit = max_radius.max(visual_radius * 1.45);
            if dist > hit_limit {
                continue;
            }
            let id = entity.to_bits().get();
            let is_better = match best {
                None => true,
                Some((best_id, best_dist)) => {
                    dist < best_dist - 1e-9 || ((dist - best_dist).abs() <= 1e-9 && id < best_id)
                }
            };
            if is_better {
                best = Some((id, dist));
            }
        }
        best.map(|(id, _)| id)
    }

    /// Returns a live telemetry snapshot for an agent identified by `entity.to_bits().get()`.
    pub fn inspect_agent(&self, id: u64) -> Option<crate::agent::InspectedAgent> {
        let entity = Entity::from_bits(id)?;
        let entity_ref = self.world.entity(entity).ok()?;
        if !entity_ref.has::<AgentTag>() {
            return None;
        }
        let pos = entity_ref.get::<&Position>()?;
        let vel = entity_ref.get::<&Velocity>()?;
        let energy = entity_ref.get::<&Energy>()?;
        let age = entity_ref.get::<&Age>()?;
        let state = entity_ref.get::<&AgentState>()?;
        let genes = entity_ref.get::<&Genes>()?;

        let energy_ratio = if energy.max > 0.0 {
            (energy.current / energy.max).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let visual_radius = (genes.size * 9.5 * energy_ratio.max(0.22)).max(2.2);

        Some(crate::agent::InspectedAgent {
            id: id.to_string(),
            x: pos.x,
            y: pos.y,
            speed_now: (vel.dx * vel.dx + vel.dy * vel.dy).sqrt(),
            energy: energy.current,
            max_energy: energy.max,
            age: age.value,
            generation: state.generation,
            kills: state.kills,
            state: match state.state {
                AgentStateEnum::Seeking => crate::agent::AgentState::Seeking,
                AgentStateEnum::Hunting => crate::agent::AgentState::Hunting,
                AgentStateEnum::Feeding => crate::agent::AgentState::Feeding,
                AgentStateEnum::Reproducing => crate::agent::AgentState::Reproducing,
                AgentStateEnum::Fighting => crate::agent::AgentState::Fighting,
                AgentStateEnum::Fleeing => crate::agent::AgentState::Fleeing,
            },
            is_predator: genes.is_predator >= PREDATOR_TRAIT_THRESHOLD,
            visual_radius,
            genes: (*genes).clone(),
        })
    }
}

#[cfg(test)]
pub(crate) mod test_helpers {
    use super::*;

    pub(crate) fn baseline_genes() -> Genes {
        let mut genes = Genes::new();
        genes.speed = 2.0;
        genes.sense_range = 140.0;
        genes.size = 1.0;
        genes.energy_efficiency = 1.0;
        genes.reproduction_threshold = 60.0;
        genes.mutation_rate = 0.03;
        genes.aggression = 0.2;
        genes.is_predator = 0.0;
        genes.hunting_speed = 1.2;
        genes.attack_power = 0.8;
        genes.defense = 1.0;
        genes.stealth = 0.2;
        genes.pack_mentality = 0.2;
        genes.territory_size = 80.0;
        genes.metabolism = 1.0;
        genes.intelligence = 1.0;
        genes.stamina = 1.0;
        genes.personal_space = 10.0;
        genes
    }

    pub(crate) fn spawn_test_resource(world: &mut EcsWorld, x: f64, y: f64) -> Entity {
        world.world.spawn((
            Position { x, y },
            Resource {
                energy: 80.0,
                max_energy: 100.0,
                size: 5.0,
                growth_rate: 0.3,
                regeneration_rate: 0.1,
                age: 0.0,
                target_energy: 100.0,
                is_spawning: false,
                spawn_fade: 1.0,
                is_depleting: false,
                deplete_fade: 0.0,
            },
            Size { value: 5.0 },
            ResourceTag,
        ))
    }

    pub(crate) fn set_energy_and_age(world: &mut EcsWorld, entity: Entity, energy: f64, age: f64) {
        world
            .world
            .get::<&mut Energy>(entity)
            .expect("agent energy")
            .current = energy;
        world
            .world
            .get::<&mut Age>(entity)
            .expect("agent age")
            .value = age;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resource_floor_replenishes_up_to_eight_per_tick_and_respects_cap() {
        let mut world = EcsWorld::new_with_population_and_seed(100.0, 100.0, 10, 12, 0, 0, Some(7));
        world.maintain_resource_floor(15);
        assert_eq!(world.get_resource_count(), 8);

        world.maintain_resource_floor(15);
        assert_eq!(world.get_resource_count(), 12);
    }

    #[test]
    fn add_agent_and_add_resource_clamp_non_finite_coordinates_and_respect_caps() {
        let mut world = EcsWorld::new_with_population_and_seed(100.0, 80.0, 1, 1, 0, 0, Some(8));
        world.add_agent(f64::NAN, 999.0);
        world.add_agent(10.0, 10.0);
        assert_eq!(world.get_agent_count(), 1);

        let agents = world.get_agent_snapshots();
        assert_eq!(agents[0].x, 50.0);
        assert_eq!(agents[0].y, 80.0);

        world.add_resource(-50.0, f64::INFINITY);
        world.add_resource(10.0, 10.0);
        assert_eq!(world.get_resource_count(), 1);

        let resources = world.get_resources();
        assert_eq!(resources[0].0.x, 0.0);
        assert_eq!(resources[0].0.y, 40.0);
    }

    #[test]
    fn pick_and_inspect_agent_returns_nearest_living_agent_and_clears_after_despawn() {
        let mut world =
            EcsWorld::new_with_population_and_seed(200.0, 200.0, 10, 10, 0, 0, Some(31));
        let mut pred_genes = test_helpers::baseline_genes();
        pred_genes.is_predator = 0.9;
        let near = world.spawn_agent(60.0, 60.0, pred_genes, 4);
        world.spawn_agent(150.0, 150.0, test_helpers::baseline_genes(), 1);

        let picked = world
            .pick_agent_near(64.0, 62.0, 24.0)
            .expect("should pick nearby organism");
        assert_eq!(picked, near.to_bits().get());

        let snapshot = world.inspect_agent(picked).expect("should inspect picked");
        assert_eq!(snapshot.generation, 4);
        assert!(snapshot.is_predator);
        assert!(snapshot.visual_radius >= 2.2);

        assert!(world.pick_agent_near(10.0, 10.0, 5.0).is_none());
        assert!(world.pick_agent_near(f64::NAN, 60.0, 20.0).is_none());

        world.world.despawn(near).expect("despawn near");
        assert!(world.inspect_agent(picked).is_none());
    }

    #[test]
    fn death_decomposition_recycles_nutrients_and_emits_decaying_visual_pulses() {
        let mut world =
            EcsWorld::new_with_population_and_seed(200.0, 200.0, 10, 10, 0, 0, Some(41));
        world.target_resources = 5;
        let starving = world.spawn_agent(80.0, 90.0, test_helpers::baseline_genes(), 0);
        test_helpers::set_energy_and_age(&mut world, starving, 0.0, 10.0);

        world.handle_death();
        assert_eq!(world.get_agent_count(), 0);
        assert_eq!(world.get_resource_count(), 1);
        assert_eq!(world.visual_pulses.len(), 1);
        assert_eq!(world.visual_pulses[0].kind, 2);

        for _ in 0..40 {
            world.advance_environment(1.0);
        }
        assert!(world.visual_pulses.is_empty());
    }
}
