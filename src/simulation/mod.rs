use crate::agent::{Agent, InspectedAgent};
use crate::ecs::{
    Age, AgentState, AgentTag, EcsWorld, Energy, Genes, MotionSettings, Position, ResourceTag,
    Velocity, VisualPulse,
};
use crate::resource::Resource;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};

pub mod stats;
pub use stats::SimulationStats;

// ============================================================================
// RUNTIME CAPABILITIES
// ============================================================================

/// Explicit platform capability flags controlling parallel resource updates.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct RuntimeCapabilities {
    pub parallel_resources: bool,
}

impl RuntimeCapabilities {
    pub fn native_parallel() -> Self {
        Self {
            parallel_resources: true,
        }
    }
}

// ============================================================================
// ECOLOGY SETTINGS
// ============================================================================

/// Live-tunable environmental growth and reproduction multipliers.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct EcologySettings {
    pub resource_growth_scale: f64,
    pub reproduction_scale: f64,
}

impl Default for EcologySettings {
    fn default() -> Self {
        Self {
            resource_growth_scale: 1.0,
            reproduction_scale: 1.0,
        }
    }
}

impl EcologySettings {
    pub fn new(resource_growth_scale: f64, reproduction_scale: f64) -> Self {
        Self {
            resource_growth_scale,
            reproduction_scale,
        }
        .normalized()
    }

    pub fn normalized(self) -> Self {
        let defaults = Self::default();
        Self {
            resource_growth_scale: finite_or_default(
                self.resource_growth_scale,
                defaults.resource_growth_scale,
            )
            .clamp(0.25, 2.5),
            reproduction_scale: finite_or_default(
                self.reproduction_scale,
                defaults.reproduction_scale,
            )
            .clamp(0.25, 2.5),
        }
    }
}

fn finite_or_default(value: f64, default: f64) -> f64 {
    if value.is_finite() {
        value
    } else {
        default
    }
}

// ============================================================================
// SIMULATION CONFIG
// ============================================================================

/// Configuration used to initialize and reset a `Simulation`.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SimulationConfig {
    pub width: f64,
    pub height: f64,
    pub max_agents: usize,
    pub max_resources: usize,
    pub initial_agents: usize,
    pub initial_resources: usize,
    pub seed: Option<u64>,
    pub motion: MotionSettings,
    pub ecology: EcologySettings,
}

impl Default for SimulationConfig {
    fn default() -> Self {
        Self {
            width: 1000.0,
            height: 800.0,
            max_agents: 5000,
            max_resources: 2000,
            initial_agents: 500,
            initial_resources: 500,
            seed: None,
            motion: MotionSettings::default(),
            ecology: EcologySettings::default(),
        }
    }
}

// ============================================================================
// CORE SIMULATION
// ============================================================================

/// Public simulation facade owning configuration, runtime capabilities, frame clock, and ECS state.
pub struct Simulation {
    ecs_world: EcsWorld,
    config: SimulationConfig,
    runtime_capabilities: RuntimeCapabilities,
    time: f64,
    step: u64,
}

impl Default for Simulation {
    fn default() -> Self {
        Self::new()
    }
}

impl Simulation {
    pub fn new() -> Self {
        Self::new_with_config(SimulationConfig::default())
    }

    pub fn with_seed(seed: u64) -> Self {
        Self::new_with_config(SimulationConfig {
            seed: Some(seed),
            ..SimulationConfig::default()
        })
    }

    pub fn new_with_config(config: SimulationConfig) -> Self {
        Self::new_with_config_and_capabilities(config, RuntimeCapabilities::default())
    }

    pub fn new_with_config_and_capabilities(
        config: SimulationConfig,
        runtime_capabilities: RuntimeCapabilities,
    ) -> Self {
        let ecs_world = EcsWorld::new_with_population_and_seed(
            config.width,
            config.height,
            config.max_agents,
            config.max_resources,
            config.initial_agents,
            config.initial_resources,
            config.seed,
        );

        Self {
            ecs_world,
            config,
            runtime_capabilities,
            time: 0.0,
            step: 0,
        }
    }

    /// Advances the simulation by one fixed step.
    pub fn update(&mut self) {
        let delta_time = 10.0 / 60.0;
        self.time += delta_time;
        self.step += 1;
        self.ecs_world.begin_frame();
        self.ecs_world.advance_environment(delta_time);

        self.ecs_world.update_spatial_grid();

        if self.runtime_capabilities.parallel_resources {
            self.update_resources_parallel(delta_time);
        } else {
            self.update_resources_sequential(delta_time);
        }

        self.ecs_world.handle_consumption();
        self.update_agents_spatial(delta_time);
        self.ecs_world.handle_death();
        self.ecs_world
            .handle_reproduction_with_scale(self.config.ecology.reproduction_scale);

        self.ecs_world.handle_resource_depletion();
        self.ecs_world
            .maintain_resource_floor(self.config.initial_resources);
    }

    fn update_resources_parallel(&mut self, delta_time: f64) {
        let resource_growth_scale = self.config.ecology.resource_growth_scale;

        let resource_data: Vec<_> = self
            .ecs_world
            .world
            .query::<(hecs::Entity, &crate::ecs::Resource)>()
            .with::<&ResourceTag>()
            .iter()
            .map(|(entity, resource)| (entity, resource.clone()))
            .collect();

        let updates: Vec<_> = resource_data
            .par_iter()
            .map(|(entity, resource)| {
                let mut updated_resource = resource.clone();
                updated_resource.update_with_growth_scale(delta_time, resource_growth_scale);
                (*entity, updated_resource)
            })
            .collect();

        for (entity, updated_resource) in updates {
            if let Ok(mut resource) = self
                .ecs_world
                .world
                .get::<&mut crate::ecs::Resource>(entity)
            {
                *resource = updated_resource;
            }
        }
    }

    fn update_resources_sequential(&mut self, delta_time: f64) {
        let resource_growth_scale = self.config.ecology.resource_growth_scale;

        for resource in self
            .ecs_world
            .world
            .query_mut::<&mut crate::ecs::Resource>()
        {
            resource.update_with_growth_scale(delta_time, resource_growth_scale);
        }
    }

    fn update_agents_spatial(&mut self, delta_time: f64) {
        let mut agent_entities: Vec<_> = self
            .ecs_world
            .world
            .query::<hecs::Entity>()
            .with::<(
                &Position,
                &Velocity,
                &Energy,
                &Age,
                &AgentState,
                &Genes,
                &AgentTag,
            )>()
            .iter()
            .collect();
        agent_entities.sort_by_key(|entity| entity.to_bits().get());

        for entity in agent_entities {
            self.ecs_world.update_single_agent_optimized_with_motion(
                entity,
                delta_time,
                self.config.width,
                self.config.height,
                self.config.motion,
            );
        }
    }

    pub fn add_agent(&mut self, x: f64, y: f64) {
        if self.ecs_world.get_agent_count() < self.config.max_agents {
            self.ecs_world.add_agent(x, y);
        }
    }

    pub fn add_resource(&mut self, x: f64, y: f64) {
        if self.ecs_world.get_resource_count() < self.config.max_resources {
            self.ecs_world.add_resource(x, y);
        }
    }

    pub fn reset(&mut self) {
        self.ecs_world.reset_with_population_and_seed(
            self.config.initial_agents,
            self.config.initial_resources,
            self.config.seed,
        );
        self.time = 0.0;
        self.step = 0;
    }

    /// Resets the simulation with an explicit or fresh entropy-selected seed.
    pub fn reset_with_seed(&mut self, seed: Option<u64>) {
        self.config.seed = seed;
        self.reset();
    }

    /// Replaces configuration and rebuilds the simulation world cleanly.
    pub fn reset_with_config(&mut self, config: SimulationConfig) {
        self.config = config;
        self.ecs_world = EcsWorld::new_with_population_and_seed(
            self.config.width,
            self.config.height,
            self.config.max_agents,
            self.config.max_resources,
            self.config.initial_agents,
            self.config.initial_resources,
            self.config.seed,
        );
        self.time = 0.0;
        self.step = 0;
    }

    pub fn set_seed(&mut self, seed: Option<u64>) {
        self.config.seed = seed;
    }

    pub fn active_seed(&self) -> u64 {
        self.ecs_world.active_seed()
    }

    pub fn configured_seed(&self) -> Option<u64> {
        self.config.seed
    }

    pub fn step(&self) -> u64 {
        self.step
    }

    pub fn time(&self) -> f64 {
        self.time
    }

    pub fn set_runtime_capabilities(&mut self, runtime_capabilities: RuntimeCapabilities) {
        self.runtime_capabilities = runtime_capabilities;
    }

    pub fn runtime_capabilities(&self) -> RuntimeCapabilities {
        self.runtime_capabilities
    }

    pub fn set_motion_controls(&mut self, smoothness: f64, speed_scale: f64, wander: f64) {
        self.config.motion = MotionSettings::new(smoothness, speed_scale, wander);
    }

    pub fn motion_settings(&self) -> MotionSettings {
        self.config.motion
    }

    pub fn set_ecology_controls(&mut self, resource_growth_scale: f64, reproduction_scale: f64) {
        self.config.ecology = EcologySettings::new(resource_growth_scale, reproduction_scale);
    }

    pub fn ecology_settings(&self) -> EcologySettings {
        self.config.ecology
    }

    pub fn get_stats(&self) -> SimulationStats {
        SimulationStats::from_ecs(&self.ecs_world, self.step)
    }

    pub fn agent_count(&self) -> usize {
        self.ecs_world.get_agent_count()
    }

    pub fn resource_count(&self) -> usize {
        self.ecs_world.get_resource_count()
    }

    pub fn get_agents(&self) -> Vec<Agent> {
        self.ecs_world.get_agent_snapshots()
    }

    pub fn pick_agent_near(&self, x: f64, y: f64, max_radius: f64) -> Option<u64> {
        self.ecs_world.pick_agent_near(x, y, max_radius)
    }

    pub fn inspect_agent(&self, id: u64) -> Option<InspectedAgent> {
        self.ecs_world.inspect_agent(id)
    }

    pub fn get_visual_pulses(&self) -> &[VisualPulse] {
        &self.ecs_world.visual_pulses
    }

    /// Computes normalized ecological audio features for the generative soundscape:
    /// `[agent_count, avg_vitality, predator_share, avg_activity, hue_bin0..hue_bin5, total_births, total_kills]`.
    pub fn audio_features(&self) -> [f32; 12] {
        let mut count = 0u32;
        let mut vitality_sum = 0.0f64;
        let mut predator_count = 0u32;
        let mut speed_sum = 0.0f64;
        let mut hue_bins = [0.0f32; 6];

        for (vel, energy, genes) in self
            .ecs_world
            .world
            .query::<(&Velocity, &Energy, &Genes)>()
            .with::<&AgentTag>()
            .iter()
        {
            count += 1;
            if energy.max > 0.0 {
                vitality_sum += (energy.current / energy.max).clamp(0.0, 1.0);
            }
            if genes.is_predator >= crate::ecs::PREDATOR_TRAIT_THRESHOLD {
                predator_count += 1;
            }
            speed_sum += (vel.dx * vel.dx + vel.dy * vel.dy).sqrt();
            let bin = (((genes.color_hue.rem_euclid(360.0)) / 60.0) as usize).min(5);
            hue_bins[bin] += 1.0;
        }

        let inv = if count > 0 { 1.0 / count as f64 } else { 0.0 };
        if count > 0 {
            let inv_f32 = 1.0 / count as f32;
            for bin in &mut hue_bins {
                *bin *= inv_f32;
            }
        }

        [
            count as f32,
            (vitality_sum * inv).clamp(0.0, 1.0) as f32,
            (predator_count as f64 * inv).clamp(0.0, 1.0) as f32,
            ((speed_sum * inv) / 3.0).clamp(0.0, 1.0) as f32,
            hue_bins[0],
            hue_bins[1],
            hue_bins[2],
            hue_bins[3],
            hue_bins[4],
            hue_bins[5],
            self.ecs_world.total_birth_events as f32,
            self.ecs_world.total_kill_events as f32,
        ]
    }

    pub fn get_resources(&self) -> Vec<Resource> {
        self.ecs_world
            .get_resources()
            .into_iter()
            .map(|(pos, ecs_resource, size)| Resource {
                x: pos.x,
                y: pos.y,
                energy: ecs_resource.energy,
                max_energy: ecs_resource.max_energy,
                size: size.value,
                growth_rate: ecs_resource.growth_rate,
                regeneration_rate: ecs_resource.regeneration_rate,
                age: ecs_resource.age,
                target_energy: ecs_resource.target_energy,
                is_spawning: ecs_resource.is_spawning,
                spawn_fade: ecs_resource.spawn_fade,
                is_depleting: ecs_resource.is_depleting,
                deplete_fade: ecs_resource.deplete_fade,
            })
            .collect()
    }

    pub fn get_config(&self) -> &SimulationConfig {
        &self.config
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snapshot_signatures(sim: &Simulation) -> Vec<(u64, u64, u64, u64, u64)> {
        let mut items: Vec<_> = sim
            .get_agents()
            .into_iter()
            .map(|agent| {
                (
                    agent.x.to_bits(),
                    agent.y.to_bits(),
                    agent.dx.to_bits(),
                    agent.dy.to_bits(),
                    agent.energy.to_bits(),
                )
            })
            .collect();
        items.sort_unstable();
        items
    }

    #[test]
    fn parallel_and_sequential_resource_modes_are_bit_identical_when_seeded() {
        let config = SimulationConfig {
            initial_agents: 40,
            initial_resources: 80,
            max_agents: 150,
            max_resources: 150,
            seed: Some(2026),
            ..SimulationConfig::default()
        };

        let mut sequential = Simulation::new_with_config_and_capabilities(
            config.clone(),
            RuntimeCapabilities {
                parallel_resources: false,
            },
        );
        let mut parallel = Simulation::new_with_config_and_capabilities(
            config,
            RuntimeCapabilities {
                parallel_resources: true,
            },
        );

        for _ in 0..180 {
            sequential.update();
            parallel.update();
        }

        assert_eq!(sequential.step(), 180);
        assert_eq!(parallel.step(), 180);
        assert_eq!(
            sequential.get_stats().total_energy.to_bits(),
            parallel.get_stats().total_energy.to_bits()
        );
        assert_eq!(
            sequential.get_stats().total_resource_energy.to_bits(),
            parallel.get_stats().total_resource_energy.to_bits()
        );
        assert_eq!(
            snapshot_signatures(&sequential),
            snapshot_signatures(&parallel)
        );
    }

    #[test]
    fn reset_with_same_seed_reproduces_identical_trajectory() {
        let mut sim = Simulation::new_with_config(SimulationConfig {
            initial_agents: 35,
            initial_resources: 60,
            max_agents: 120,
            max_resources: 120,
            seed: Some(909),
            ..SimulationConfig::default()
        });

        for _ in 0..120 {
            sim.update();
        }
        let first_pass = snapshot_signatures(&sim);

        sim.reset();
        assert_eq!(sim.step(), 0);
        assert_eq!(sim.active_seed(), 909);

        for _ in 0..120 {
            sim.update();
        }
        let second_pass = snapshot_signatures(&sim);

        assert_eq!(first_pass, second_pass);
    }

    #[test]
    fn ecology_settings_clamp_and_handle_non_finite_inputs() {
        let settings = EcologySettings::new(f64::NAN, 99.0);
        assert_eq!(settings.resource_growth_scale, 1.0);
        assert_eq!(settings.reproduction_scale, 2.5);

        let low = EcologySettings::new(-1.0, f64::NEG_INFINITY);
        assert_eq!(low.resource_growth_scale, 0.25);
        assert_eq!(low.reproduction_scale, 1.0);
    }

    #[test]
    fn simulation_enforces_energy_and_population_bounds_over_multi_tick_run() {
        let mut sim = Simulation::new_with_config(SimulationConfig {
            initial_agents: 60,
            initial_resources: 90,
            max_agents: 120,
            max_resources: 120,
            seed: Some(4242),
            ..SimulationConfig::default()
        });

        for _ in 0..240 {
            sim.update();
            assert!(sim.agent_count() <= 120);
            assert!(sim.resource_count() <= 120);
        }

        for agent in sim.get_agents() {
            assert!(agent.energy.is_finite());
            assert!(agent.energy > 0.0 && agent.energy <= agent.max_energy);
            assert!(agent.x >= 0.0 && agent.x <= 1000.0);
            assert!(agent.y >= 0.0 && agent.y <= 800.0);
        }
        for resource in sim.get_resources() {
            assert!(resource.energy.is_finite());
            assert!(resource.energy >= 0.0 && resource.energy <= resource.max_energy);
        }
    }

    #[test]
    fn audio_features_report_normalized_lineage_hue_distribution_and_vitality() {
        let sim = Simulation::new_with_config(SimulationConfig {
            initial_agents: 80,
            initial_resources: 80,
            max_agents: 120,
            max_resources: 120,
            seed: Some(909),
            ..SimulationConfig::default()
        });
        let features = sim.audio_features();
        assert_eq!(features[0], 80.0);
        assert!(features[1] > 0.0 && features[1] <= 1.0);
        assert!((0.0..=1.0).contains(&features[2]));
        assert!((0.0..=1.0).contains(&features[3]));
        let hue_sum: f32 = features[4..10].iter().sum();
        assert!((hue_sum - 1.0).abs() < 1e-4);
    }
}
