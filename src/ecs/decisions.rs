use super::{
    Age, AgentState, AgentStateEnum, AgentTag, EcsWorld, Energy, Genes, MotionSettings, Position,
    Resource, ResourceTag, SpawnAnimation, Velocity,
};
use hecs::{Entity, World};
use rand::Rng;

pub const PREDATOR_TRAIT_THRESHOLD: f64 = 0.5;
const ATTACK_DRIVE_THRESHOLD: f64 = 0.55;

#[derive(Clone, Copy)]
struct NearbyResource {
    x: f64,
    y: f64,
    energy: f64,
    distance: f64,
}

#[derive(Clone, Copy)]
struct NearbyAgent {
    x: f64,
    y: f64,
    distance: f64,
    energy_current: f64,
    energy_max: f64,
    age: f64,
    last_reproduction: f64,
    reproduction_threshold: f64,
    size: f64,
    aggression: f64,
    is_predator: f64,
    hunting_speed: f64,
    attack_power: f64,
    defense: f64,
    stealth: f64,
    stamina: f64,
}

impl NearbyAgent {
    fn predator_drive(&self) -> f64 {
        self.is_predator.max(self.aggression * 0.75)
    }

    fn combat_strength(&self) -> f64 {
        combat_strength(self.attack_power, self.defense, self.size, self.stamina)
    }

    fn can_reproduce(&self) -> bool {
        EcsWorld::is_reproduction_candidate_from_values(
            self.energy_current,
            self.energy_max,
            self.age,
            self.last_reproduction,
            self.reproduction_threshold,
        )
    }
}

#[derive(Clone, Copy)]
struct AgentDecision {
    state: AgentStateEnum,
    target: Option<(f64, f64)>,
    speed_multiplier: f64,
}

#[derive(Clone, Copy)]
struct DecisionContext {
    sense_range: f64,
    consumption_radius: f64,
    fighting_radius: f64,
    can_reproduce: bool,
    own_energy_ratio: f64,
    own_predator_drive: f64,
    own_combat_strength: f64,
    own_aggression: f64,
    own_hunting_speed: f64,
    own_stamina: f64,
    own_stealth: f64,
    personal_space: f64,
    pos_x: f64,
    pos_y: f64,
    canvas_width: f64,
    canvas_height: f64,
}

struct SelfSnapshot {
    sense_range: f64,
    personal_space: f64,
    pos_x: f64,
    pos_y: f64,
    own_energy_current: f64,
    own_energy_max: f64,
    own_age: f64,
    own_last_reproduction: f64,
    own_speed: f64,
    own_size: f64,
    own_reproduction_threshold: f64,
    own_aggression: f64,
    own_is_predator: f64,
    own_hunting_speed: f64,
    own_attack_power: f64,
    own_defense: f64,
    own_stealth: f64,
    own_stamina: f64,
}

pub(crate) fn combat_strength(attack_power: f64, defense: f64, size: f64, stamina: f64) -> f64 {
    attack_power * 1.2 + defense * 0.8 + size + stamina * 0.3
}

pub(crate) fn update_single_agent(
    ecs_world: &mut EcsWorld,
    entity: Entity,
    delta_time: f64,
    canvas_width: f64,
    canvas_height: f64,
    motion_settings: MotionSettings,
) {
    let motion_settings = motion_settings.normalized();
    let Some(snapshot) = read_self_snapshot(&ecs_world.world, entity) else {
        return;
    };

    let (nearby_resources, nearby_agents) = collect_nearby_percepts(
        &ecs_world.world,
        &ecs_world.spatial_grid,
        entity,
        snapshot.pos_x,
        snapshot.pos_y,
        snapshot.sense_range,
    );

    let context = build_decision_context(&snapshot, canvas_width, canvas_height);
    let decision = choose_agent_decision(&nearby_resources, &nearby_agents, context);
    let (avoidance_dx, avoidance_dy) = compute_avoidance(
        &nearby_agents,
        snapshot.pos_x,
        snapshot.pos_y,
        snapshot.personal_space,
    );

    let random_turn = ecs_world.rng.random::<f64>() < motion_settings.wander_probability();
    let random_turn_angle = ecs_world.rng.random_range(0.0..2.0 * std::f64::consts::PI);
    let fallback_angle = ecs_world.rng.random_range(0.0..2.0 * std::f64::consts::PI);

    apply_agent_step(
        &mut ecs_world.world,
        entity,
        delta_time,
        canvas_width,
        canvas_height,
        motion_settings,
        decision,
        (avoidance_dx, avoidance_dy),
        random_turn,
        random_turn_angle,
        fallback_angle,
        snapshot.own_speed,
    );
}

fn read_self_snapshot(world: &World, entity: Entity) -> Option<SelfSnapshot> {
    let entity_ref = world.entity(entity).ok()?;
    let genes = entity_ref.get::<&Genes>()?;
    let pos = entity_ref.get::<&Position>()?;
    let energy = entity_ref.get::<&Energy>()?;
    let age = entity_ref.get::<&Age>()?;
    let state = entity_ref.get::<&AgentState>()?;

    Some(SelfSnapshot {
        sense_range: genes.sense_range,
        personal_space: genes.personal_space,
        pos_x: pos.x,
        pos_y: pos.y,
        own_energy_current: energy.current,
        own_energy_max: energy.max,
        own_age: age.value,
        own_last_reproduction: state.last_reproduction,
        own_speed: genes.speed,
        own_size: genes.size,
        own_reproduction_threshold: genes.reproduction_threshold,
        own_aggression: genes.aggression,
        own_is_predator: genes.is_predator,
        own_hunting_speed: genes.hunting_speed,
        own_attack_power: genes.attack_power,
        own_defense: genes.defense,
        own_stealth: genes.stealth,
        own_stamina: genes.stamina,
    })
}

fn collect_nearby_percepts(
    world: &World,
    spatial_grid: &super::SpatialGrid,
    self_entity: Entity,
    pos_x: f64,
    pos_y: f64,
    sense_range: f64,
) -> (Vec<NearbyResource>, Vec<NearbyAgent>) {
    let mut nearby_resources = Vec::new();
    let mut nearby_agents = Vec::new();

    spatial_grid.for_each_nearby_entity(pos_x, pos_y, sense_range, |nearby_entity| {
        let Ok(entity_ref) = world.entity(nearby_entity) else {
            return;
        };

        if entity_ref.has::<ResourceTag>() {
            if let (Some(resource_pos), Some(resource)) =
                (entity_ref.get::<&Position>(), entity_ref.get::<&Resource>())
            {
                if resource.is_available() {
                    let distance = ((pos_x - resource_pos.x).powi(2)
                        + (pos_y - resource_pos.y).powi(2))
                    .sqrt();
                    nearby_resources.push(NearbyResource {
                        x: resource_pos.x,
                        y: resource_pos.y,
                        energy: resource.energy,
                        distance,
                    });
                }
            }
            return;
        }

        if nearby_entity == self_entity || !entity_ref.has::<AgentTag>() {
            return;
        }

        let (
            Some(agent_pos),
            Some(agent_energy),
            Some(agent_age),
            Some(agent_state),
            Some(agent_genes),
        ) = (
            entity_ref.get::<&Position>(),
            entity_ref.get::<&Energy>(),
            entity_ref.get::<&Age>(),
            entity_ref.get::<&AgentState>(),
            entity_ref.get::<&Genes>(),
        )
        else {
            return;
        };

        if agent_energy.current <= 0.0 {
            return;
        }

        let distance = ((pos_x - agent_pos.x).powi(2) + (pos_y - agent_pos.y).powi(2)).sqrt();
        nearby_agents.push(NearbyAgent {
            x: agent_pos.x,
            y: agent_pos.y,
            distance,
            energy_current: agent_energy.current,
            energy_max: agent_energy.max,
            age: agent_age.value,
            last_reproduction: agent_state.last_reproduction,
            reproduction_threshold: agent_genes.reproduction_threshold,
            size: agent_genes.size,
            aggression: agent_genes.aggression,
            is_predator: agent_genes.is_predator,
            hunting_speed: agent_genes.hunting_speed,
            attack_power: agent_genes.attack_power,
            defense: agent_genes.defense,
            stealth: agent_genes.stealth,
            stamina: agent_genes.stamina,
        });
    });

    (nearby_resources, nearby_agents)
}

fn build_decision_context(
    snapshot: &SelfSnapshot,
    canvas_width: f64,
    canvas_height: f64,
) -> DecisionContext {
    let own_energy_ratio = if snapshot.own_energy_max > 0.0 {
        snapshot.own_energy_current / snapshot.own_energy_max
    } else {
        0.0
    };
    let own_predator_drive = snapshot.own_is_predator.max(snapshot.own_aggression * 0.75);
    let own_combat_strength = combat_strength(
        snapshot.own_attack_power,
        snapshot.own_defense,
        snapshot.own_size,
        snapshot.own_stamina,
    );
    let can_reproduce = EcsWorld::is_reproduction_candidate_from_values(
        snapshot.own_energy_current,
        snapshot.own_energy_max,
        snapshot.own_age,
        snapshot.own_last_reproduction,
        snapshot.own_reproduction_threshold,
    );

    DecisionContext {
        sense_range: snapshot.sense_range,
        consumption_radius: snapshot.own_size * 5.0 + 4.0,
        fighting_radius: snapshot.own_size * 6.0 + snapshot.own_attack_power * 5.0 + 4.0,
        can_reproduce,
        own_energy_ratio,
        own_predator_drive,
        own_combat_strength,
        own_aggression: snapshot.own_aggression,
        own_hunting_speed: snapshot.own_hunting_speed,
        own_stamina: snapshot.own_stamina,
        own_stealth: snapshot.own_stealth,
        personal_space: snapshot.personal_space,
        pos_x: snapshot.pos_x,
        pos_y: snapshot.pos_y,
        canvas_width,
        canvas_height,
    }
}

fn choose_agent_decision(
    nearby_resources: &[NearbyResource],
    nearby_agents: &[NearbyAgent],
    context: DecisionContext,
) -> AgentDecision {
    if let Some((threat, score)) = assess_best_threat(nearby_agents, context) {
        let immediate_danger = threat.distance < context.personal_space * 1.8
            || threat.combat_strength() > context.own_combat_strength + 0.5;
        if score > 1.0 && (immediate_danger || context.own_energy_ratio < 0.75) {
            return build_flee_decision(threat, context);
        }
    }

    choose_non_fleeing_decision(nearby_resources, nearby_agents, context)
}

fn assess_best_threat(
    nearby_agents: &[NearbyAgent],
    context: DecisionContext,
) -> Option<(NearbyAgent, f64)> {
    let mut best_threat: Option<(NearbyAgent, f64)> = None;
    for candidate in nearby_agents {
        let proximity = (1.0 - candidate.distance / context.sense_range).clamp(0.0, 1.0);
        let strength_gap = candidate.combat_strength() - context.own_combat_strength;
        let predator_pressure = candidate.predator_drive()
            - context.own_predator_drive * 0.6
            - context.own_stealth * 0.15;
        let aggression_pressure = candidate.aggression - context.own_aggression * 0.6;
        let low_energy_risk = if context.own_energy_ratio < 0.45 {
            0.5
        } else {
            0.0
        };
        let score = strength_gap.max(0.0) * 0.9
            + predator_pressure.max(0.0) * 1.4
            + aggression_pressure.max(0.0) * 0.35
            + proximity * 0.8
            + low_energy_risk;

        if best_threat.is_none_or(|(_, best_score)| score > best_score) {
            best_threat = Some((*candidate, score));
        }
    }
    best_threat
}

fn build_flee_decision(threat: NearbyAgent, context: DecisionContext) -> AgentDecision {
    let dx = context.pos_x - threat.x;
    let dy = context.pos_y - threat.y;
    let distance = (dx * dx + dy * dy).sqrt().max(1.0);
    let escape_distance = context.sense_range.min(160.0) * (1.0 + (1.0 - context.own_energy_ratio));
    let escape_x =
        (context.pos_x + dx / distance * escape_distance).clamp(0.0, context.canvas_width);
    let escape_y =
        (context.pos_y + dy / distance * escape_distance).clamp(0.0, context.canvas_height);

    AgentDecision {
        state: AgentStateEnum::Fleeing,
        target: Some((escape_x, escape_y)),
        speed_multiplier: 1.2 + context.own_stamina * 0.25,
    }
}

fn choose_non_fleeing_decision(
    nearby_resources: &[NearbyResource],
    nearby_agents: &[NearbyAgent],
    context: DecisionContext,
) -> AgentDecision {
    if let Some(decision) = choose_prey_decision(nearby_agents, context) {
        return decision;
    }

    if let Some(decision) = choose_mate_decision(nearby_agents, context) {
        return decision;
    }

    if let Some(decision) = choose_resource_decision(nearby_resources, context) {
        return decision;
    }

    AgentDecision {
        state: AgentStateEnum::Seeking,
        target: None,
        speed_multiplier: 1.0,
    }
}

fn choose_prey_decision(
    nearby_agents: &[NearbyAgent],
    context: DecisionContext,
) -> Option<AgentDecision> {
    let can_attack = (context.own_predator_drive >= ATTACK_DRIVE_THRESHOLD
        && context.own_energy_ratio > 0.25)
        || (context.own_aggression > 0.72 && context.own_energy_ratio > 0.45);
    if !can_attack {
        return None;
    }

    let mut best_prey: Option<(NearbyAgent, f64)> = None;
    for prey in nearby_agents {
        if prey.energy_current <= 0.0 {
            continue;
        }

        let distance_factor = (1.0 - prey.distance / context.sense_range).clamp(0.0, 1.0);
        let energy_ratio = if prey.energy_max > 0.0 {
            prey.energy_current / prey.energy_max
        } else {
            0.0
        };
        let advantage = context.own_combat_strength + context.own_predator_drive
            - prey.combat_strength()
            - prey.stealth * 0.35;
        let weaker_prey_bonus = (1.0 - energy_ratio).clamp(0.0, 1.0) * 0.35;
        let prey_value = (prey.energy_current / 100.0).min(1.0) * 0.45;
        let predator_mismatch = (context.own_predator_drive - prey.predator_drive()).max(-0.5);
        let score = advantage * 0.75
            + predator_mismatch * 0.55
            + (context.own_aggression - 0.45) * 0.45
            + distance_factor * 0.7
            + prey_value
            + weaker_prey_bonus
            - prey.hunting_speed * 0.05;

        if best_prey.is_none_or(|(_, best_score)| score > best_score) {
            best_prey = Some((*prey, score));
        }
    }

    let (prey, score) = best_prey?;
    (score > 0.55).then_some(AgentDecision {
        state: if prey.distance <= context.fighting_radius {
            AgentStateEnum::Fighting
        } else {
            AgentStateEnum::Hunting
        },
        target: Some((prey.x, prey.y)),
        speed_multiplier: context.own_hunting_speed.max(1.0),
    })
}

fn choose_mate_decision(
    nearby_agents: &[NearbyAgent],
    context: DecisionContext,
) -> Option<AgentDecision> {
    if !context.can_reproduce || context.own_energy_ratio <= 0.68 {
        return None;
    }

    let mut best_mate: Option<(NearbyAgent, f64)> = None;
    for mate in nearby_agents {
        if !mate.can_reproduce() {
            continue;
        }

        let distance_factor = (1.0 - mate.distance / context.sense_range).clamp(0.0, 1.0);
        let mate_energy_ratio = if mate.energy_max > 0.0 {
            mate.energy_current / mate.energy_max
        } else {
            0.0
        };
        let score = distance_factor * 0.7 + mate_energy_ratio * 0.3;
        if best_mate.is_none_or(|(_, best_score)| score > best_score) {
            best_mate = Some((*mate, score));
        }
    }

    let (mate, score) = best_mate?;
    (score > 0.25).then_some(AgentDecision {
        state: AgentStateEnum::Reproducing,
        target: Some((mate.x, mate.y)),
        speed_multiplier: 0.9,
    })
}

fn choose_resource_decision(
    nearby_resources: &[NearbyResource],
    context: DecisionContext,
) -> Option<AgentDecision> {
    let mut best_resource: Option<(NearbyResource, f64)> = None;
    for resource in nearby_resources {
        let hunger_bonus = (1.0 - context.own_energy_ratio).clamp(0.0, 1.0) * 0.7;
        let distance_factor = (1.0 - resource.distance / context.sense_range).clamp(0.0, 1.0);
        let score =
            resource.energy / (resource.distance + 8.0) + distance_factor * 0.4 + hunger_bonus;
        if best_resource.is_none_or(|(_, best_score)| score > best_score) {
            best_resource = Some((*resource, score));
        }
    }

    let (resource, _) = best_resource?;
    Some(AgentDecision {
        state: if resource.distance <= context.consumption_radius * 1.5 {
            AgentStateEnum::Feeding
        } else {
            AgentStateEnum::Hunting
        },
        target: Some((resource.x, resource.y)),
        speed_multiplier: if resource.distance <= context.consumption_radius {
            0.45
        } else {
            1.0
        },
    })
}

fn compute_avoidance(
    nearby_agents: &[NearbyAgent],
    pos_x: f64,
    pos_y: f64,
    personal_space: f64,
) -> (f64, f64) {
    let mut avoidance_dx = 0.0;
    let mut avoidance_dy = 0.0;

    for neighbor in nearby_agents {
        let dx = pos_x - neighbor.x;
        let dy = pos_y - neighbor.y;
        let distance = neighbor.distance;
        if distance > 0.0 && distance < personal_space {
            let strength = (personal_space - distance) / personal_space;
            avoidance_dx += (dx / distance) * strength;
            avoidance_dy += (dy / distance) * strength;
        }
    }

    (avoidance_dx, avoidance_dy)
}

#[allow(clippy::too_many_arguments)]
fn apply_agent_step(
    world: &mut World,
    entity: Entity,
    delta_time: f64,
    canvas_width: f64,
    canvas_height: f64,
    motion_settings: MotionSettings,
    decision: AgentDecision,
    avoidance: (f64, f64),
    random_turn: bool,
    random_turn_angle: f64,
    fallback_angle: f64,
    own_speed: f64,
) {
    {
        let Ok((pos, vel, energy, age, state, genes)) = world.query_one_mut::<(
            &mut Position,
            &mut Velocity,
            &mut Energy,
            &mut Age,
            &mut AgentState,
            &Genes,
        )>(entity) else {
            return;
        };

        age.value += delta_time;

        let base_energy_cost = (genes.size * 0.08 + genes.speed * 0.04) * delta_time;
        let metabolism_factor = genes.metabolism;
        let environmental_factor = 1.0 + (pos.x / canvas_width + pos.y / canvas_height) * 0.001;
        let action_factor = match decision.state {
            AgentStateEnum::Fleeing | AgentStateEnum::Fighting => 1.25,
            AgentStateEnum::Hunting => 1.1,
            AgentStateEnum::Reproducing => 1.05,
            AgentStateEnum::Feeding | AgentStateEnum::Seeking => 1.0,
        };
        let total_energy_cost =
            base_energy_cost * metabolism_factor * environmental_factor * action_factor;
        energy.current -= total_energy_cost / genes.energy_efficiency;

        state.state = decision.state;
        let base_speed = genes.speed * motion_settings.speed_scale;
        let mut desired_dx = vel.dx;
        let mut desired_dy = vel.dy;
        let mut has_desired_velocity = false;

        if let Some((tx, ty)) = decision.target {
            state.target_x = Some(tx);
            state.target_y = Some(ty);

            let dx = tx - pos.x;
            let dy = ty - pos.y;
            let distance = (dx * dx + dy * dy).sqrt();
            if distance > 0.0 {
                let target_speed = base_speed * decision.speed_multiplier;
                desired_dx = (dx / distance) * target_speed;
                desired_dy = (dy / distance) * target_speed;
                has_desired_velocity = true;
            }
        } else {
            state.target_x = None;
            state.target_y = None;

            if random_turn {
                desired_dx = random_turn_angle.cos() * base_speed;
                desired_dy = random_turn_angle.sin() * base_speed;
                has_desired_velocity = true;
            }

            let current_speed = (vel.dx * vel.dx + vel.dy * vel.dy).sqrt();
            if current_speed < base_speed * 0.5 {
                desired_dx = fallback_angle.cos() * base_speed;
                desired_dy = fallback_angle.sin() * base_speed;
                has_desired_velocity = true;
            } else if !has_desired_velocity && current_speed > 0.0 {
                desired_dx = (vel.dx / current_speed) * base_speed;
                desired_dy = (vel.dy / current_speed) * base_speed;
                has_desired_velocity = true;
            }
        }

        let (avoidance_dx, avoidance_dy) = avoidance;
        let avoidance_strength = (avoidance_dx * avoidance_dx + avoidance_dy * avoidance_dy).sqrt();
        if avoidance_strength > 0.0 {
            desired_dx += avoidance_dx * base_speed * 0.4;
            desired_dy += avoidance_dy * base_speed * 0.4;
            has_desired_velocity = true;
        }

        if has_desired_velocity {
            let mut steering_response = motion_settings.steering_response();
            if matches!(
                decision.state,
                AgentStateEnum::Fleeing | AgentStateEnum::Fighting
            ) {
                steering_response = (steering_response * 1.3).min(0.68);
            }

            vel.dx += (desired_dx - vel.dx) * steering_response;
            vel.dy += (desired_dy - vel.dy) * steering_response;
        }

        let current_speed = (vel.dx * vel.dx + vel.dy * vel.dy).sqrt();
        let max_speed =
            own_speed * motion_settings.speed_scale * decision.speed_multiplier.max(1.0) * 1.35;
        if current_speed > max_speed {
            vel.dx = (vel.dx / current_speed) * max_speed;
            vel.dy = (vel.dy / current_speed) * max_speed;
        }

        pos.x += vel.dx * delta_time;
        pos.y += vel.dy * delta_time;

        if pos.x < 0.0 {
            pos.x = canvas_width;
        }
        if pos.x > canvas_width {
            pos.x = 0.0;
        }
        if pos.y < 0.0 {
            pos.y = canvas_height;
        }
        if pos.y > canvas_height {
            pos.y = 0.0;
        }
    }

    if let Ok(mut spawn_anim) = world.get::<&mut SpawnAnimation>(entity) {
        if spawn_anim.fade < 1.0 {
            spawn_anim.fade = (spawn_anim.fade + delta_time * 3.0).min(1.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ecs::test_helpers::{baseline_genes, set_energy_and_age, spawn_test_resource};

    #[test]
    fn agent_targets_nearby_resource_as_feeding() {
        let mut world = EcsWorld::new_with_population_and_seed(100.0, 100.0, 10, 10, 0, 0, Some(1));
        let agent = world.spawn_agent(50.0, 50.0, baseline_genes(), 0);
        spawn_test_resource(&mut world, 53.0, 50.0);

        world.update_spatial_grid();
        world.update_single_agent_optimized(agent, 1.0 / 60.0, 100.0, 100.0);

        let state = world.world.get::<&AgentState>(agent).expect("agent state");
        assert_eq!(state.state, AgentStateEnum::Feeding);
        assert!(state.target_x.is_some());
    }

    #[test]
    fn agent_hunts_distant_resource_within_sense_range() {
        let mut world = EcsWorld::new_with_population_and_seed(200.0, 200.0, 10, 10, 0, 0, Some(9));
        let agent = world.spawn_agent(50.0, 50.0, baseline_genes(), 0);
        spawn_test_resource(&mut world, 120.0, 50.0);

        world.update_spatial_grid();
        world.update_single_agent_optimized(agent, 1.0 / 60.0, 200.0, 200.0);

        let state = world.world.get::<&AgentState>(agent).expect("agent state");
        assert_eq!(state.state, AgentStateEnum::Hunting);
        assert_eq!(state.target_x, Some(120.0));
        assert_eq!(state.target_y, Some(50.0));
    }

    #[test]
    fn smooth_motion_turns_toward_targets_without_snapping() {
        let mut world =
            EcsWorld::new_with_population_and_seed(100.0, 100.0, 10, 10, 0, 0, Some(11));
        let agent = world.spawn_agent(50.0, 50.0, baseline_genes(), 0);
        spawn_test_resource(&mut world, 80.0, 50.0);

        {
            let mut velocity = world
                .world
                .get::<&mut Velocity>(agent)
                .expect("agent velocity");
            velocity.dx = 0.0;
            velocity.dy = 2.0;
        }

        world.update_spatial_grid();
        world.update_single_agent_optimized_with_motion(
            agent,
            1.0 / 60.0,
            100.0,
            100.0,
            MotionSettings::new(1.0, 1.0, 0.0),
        );

        let velocity = world.world.get::<&Velocity>(agent).expect("agent velocity");
        assert!(velocity.dx > 0.0);
        assert!(velocity.dx < 0.5);
        assert!(velocity.dy > 1.0);
    }

    #[test]
    fn agent_flees_from_stronger_nearby_threat() {
        let mut world = EcsWorld::new_with_population_and_seed(100.0, 100.0, 10, 10, 0, 0, Some(2));

        let mut prey_genes = baseline_genes();
        prey_genes.defense = 0.4;
        prey_genes.stealth = 0.0;
        let prey = world.spawn_agent(50.0, 50.0, prey_genes, 0);
        set_energy_and_age(&mut world, prey, 35.0, 20.0);

        let mut threat_genes = baseline_genes();
        threat_genes.is_predator = 1.0;
        threat_genes.aggression = 0.95;
        threat_genes.attack_power = 2.4;
        threat_genes.defense = 1.8;
        threat_genes.size = 1.6;
        world.spawn_agent(56.0, 50.0, threat_genes, 0);

        world.update_spatial_grid();
        world.update_single_agent_optimized(prey, 1.0 / 60.0, 100.0, 100.0);

        let state = world.world.get::<&AgentState>(prey).expect("agent state");
        assert_eq!(state.state, AgentStateEnum::Fleeing);
        assert!(state.target_x.is_some());
    }

    #[test]
    fn predator_targets_weak_prey_as_fighting() {
        let mut world = EcsWorld::new_with_population_and_seed(100.0, 100.0, 10, 10, 0, 0, Some(3));

        let mut predator_genes = baseline_genes();
        predator_genes.is_predator = 1.0;
        predator_genes.aggression = 0.9;
        predator_genes.attack_power = 2.2;
        predator_genes.hunting_speed = 1.8;
        let predator = world.spawn_agent(50.0, 50.0, predator_genes, 0);
        set_energy_and_age(&mut world, predator, 85.0, 20.0);

        let mut prey_genes = baseline_genes();
        prey_genes.defense = 0.4;
        prey_genes.stealth = 0.0;
        world.spawn_agent(56.0, 50.0, prey_genes, 0);

        world.update_spatial_grid();
        world.update_single_agent_optimized(predator, 1.0 / 60.0, 100.0, 100.0);

        let state = world
            .world
            .get::<&AgentState>(predator)
            .expect("agent state");
        assert_eq!(state.state, AgentStateEnum::Fighting);
        assert!(state.target_x.is_some());
    }

    #[test]
    fn eligible_agent_seeks_nearby_mate() {
        let mut world = EcsWorld::new_with_population_and_seed(100.0, 100.0, 10, 10, 0, 0, Some(4));
        let first = world.spawn_agent(50.0, 50.0, baseline_genes(), 0);
        let second = world.spawn_agent(65.0, 50.0, baseline_genes(), 0);
        set_energy_and_age(&mut world, first, 95.0, 30.0);
        set_energy_and_age(&mut world, second, 95.0, 30.0);

        world.update_spatial_grid();
        world.update_single_agent_optimized(first, 1.0 / 60.0, 100.0, 100.0);

        let state = world.world.get::<&AgentState>(first).expect("agent state");
        assert_eq!(state.state, AgentStateEnum::Reproducing);
        assert!(state.target_x.is_some());
    }

    #[test]
    fn agent_wraps_across_world_bounds_and_spends_energy() {
        let mut world =
            EcsWorld::new_with_population_and_seed(100.0, 100.0, 10, 10, 0, 0, Some(22));
        let agent = world.spawn_agent(99.5, 50.0, baseline_genes(), 0);
        {
            let mut vel = world
                .world
                .get::<&mut Velocity>(agent)
                .expect("agent velocity");
            vel.dx = 12.0;
            vel.dy = 0.0;
        }
        let initial_energy = world.world.get::<&Energy>(agent).expect("energy").current;

        world.update_spatial_grid();
        world.update_single_agent_optimized_with_motion(
            agent,
            0.5,
            100.0,
            100.0,
            MotionSettings::new(0.5, 1.0, 0.0),
        );

        let pos = world.world.get::<&Position>(agent).expect("position");
        let energy = world.world.get::<&Energy>(agent).expect("energy");
        assert!(pos.x >= 0.0 && pos.x <= 100.0);
        assert!(energy.current < initial_energy);
        let spawn = world
            .world
            .get::<&SpawnAnimation>(agent)
            .expect("spawn anim");
        assert!(spawn.fade > 0.0);
    }
}
