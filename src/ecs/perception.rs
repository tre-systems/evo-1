use super::{
    Age, AgentState, AgentStateEnum, AgentTag, EcsWorld, Energy, Genes, Position, Resource,
    ResourceTag, SpatialGrid, Velocity,
};
use hecs::{Entity, World};

pub const PREDATOR_TRAIT_THRESHOLD: f64 = 0.5;
const ATTACK_DRIVE_THRESHOLD: f64 = 0.55;

#[derive(Clone, Copy)]
pub(crate) struct NearbyResource {
    pub(crate) x: f64,
    pub(crate) y: f64,
    pub(crate) energy: f64,
    pub(crate) distance: f64,
}

#[derive(Clone, Copy)]
pub(crate) struct NearbyAgent {
    pub(crate) x: f64,
    pub(crate) y: f64,
    pub(crate) dx: f64,
    pub(crate) dy: f64,
    pub(crate) distance: f64,
    pub(crate) energy_current: f64,
    pub(crate) energy_max: f64,
    pub(crate) age: f64,
    pub(crate) last_reproduction: f64,
    pub(crate) reproduction_threshold: f64,
    pub(crate) size: f64,
    pub(crate) color_hue: f64,
    pub(crate) aggression: f64,
    pub(crate) is_predator: f64,
    pub(crate) hunting_speed: f64,
    pub(crate) attack_power: f64,
    pub(crate) defense: f64,
    pub(crate) stealth: f64,
    pub(crate) pack_mentality: f64,
    pub(crate) stamina: f64,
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
pub(crate) struct AgentDecision {
    pub(crate) state: AgentStateEnum,
    pub(crate) target: Option<(f64, f64)>,
    pub(crate) speed_multiplier: f64,
}

#[derive(Clone, Copy)]
pub(crate) struct DecisionContext {
    pub(crate) sense_range: f64,
    pub(crate) consumption_radius: f64,
    pub(crate) fighting_radius: f64,
    pub(crate) can_reproduce: bool,
    pub(crate) own_energy_ratio: f64,
    pub(crate) own_predator_drive: f64,
    pub(crate) own_combat_strength: f64,
    pub(crate) own_aggression: f64,
    pub(crate) own_hunting_speed: f64,
    pub(crate) own_stamina: f64,
    pub(crate) own_stealth: f64,
    pub(crate) personal_space: f64,
    pub(crate) pos_x: f64,
    pub(crate) pos_y: f64,
    pub(crate) canvas_width: f64,
    pub(crate) canvas_height: f64,
}

pub(crate) struct SelfSnapshot {
    pub(crate) sense_range: f64,
    pub(crate) personal_space: f64,
    pub(crate) pos_x: f64,
    pub(crate) pos_y: f64,
    pub(crate) own_energy_current: f64,
    pub(crate) own_energy_max: f64,
    pub(crate) own_age: f64,
    pub(crate) own_last_reproduction: f64,
    pub(crate) own_speed: f64,
    pub(crate) own_size: f64,
    pub(crate) own_color_hue: f64,
    pub(crate) own_reproduction_threshold: f64,
    pub(crate) own_aggression: f64,
    pub(crate) own_is_predator: f64,
    pub(crate) own_hunting_speed: f64,
    pub(crate) own_attack_power: f64,
    pub(crate) own_defense: f64,
    pub(crate) own_stealth: f64,
    pub(crate) own_pack_mentality: f64,
    pub(crate) own_stamina: f64,
}

pub(crate) fn combat_strength(attack_power: f64, defense: f64, size: f64, stamina: f64) -> f64 {
    attack_power * 1.2 + defense * 0.8 + size + stamina * 0.3
}

pub(crate) fn read_self_snapshot(world: &World, entity: Entity) -> Option<SelfSnapshot> {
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
        own_color_hue: genes.color_hue,
        own_reproduction_threshold: genes.reproduction_threshold,
        own_aggression: genes.aggression,
        own_is_predator: genes.is_predator,
        own_hunting_speed: genes.hunting_speed,
        own_attack_power: genes.attack_power,
        own_defense: genes.defense,
        own_stealth: genes.stealth,
        own_pack_mentality: genes.pack_mentality,
        own_stamina: genes.stamina,
    })
}

pub(crate) fn collect_nearby_percepts(
    world: &World,
    spatial_grid: &SpatialGrid,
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
            Some(agent_vel),
            Some(agent_energy),
            Some(agent_age),
            Some(agent_state),
            Some(agent_genes),
        ) = (
            entity_ref.get::<&Position>(),
            entity_ref.get::<&Velocity>(),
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
            dx: agent_vel.dx,
            dy: agent_vel.dy,
            distance,
            energy_current: agent_energy.current,
            energy_max: agent_energy.max,
            age: agent_age.value,
            last_reproduction: agent_state.last_reproduction,
            reproduction_threshold: agent_genes.reproduction_threshold,
            size: agent_genes.size,
            color_hue: agent_genes.color_hue,
            aggression: agent_genes.aggression,
            is_predator: agent_genes.is_predator,
            hunting_speed: agent_genes.hunting_speed,
            attack_power: agent_genes.attack_power,
            defense: agent_genes.defense,
            stealth: agent_genes.stealth,
            pack_mentality: agent_genes.pack_mentality,
            stamina: agent_genes.stamina,
        });
    });

    (nearby_resources, nearby_agents)
}

pub(crate) fn build_decision_context(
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

pub(crate) fn choose_agent_decision(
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
    let mut dir_x = context.pos_x - threat.x;
    let mut dir_y = context.pos_y - threat.y;
    let distance = (dir_x * dir_x + dir_y * dir_y).sqrt().max(1.0);
    dir_x /= distance;
    dir_y /= distance;

    // Curve fleeing trajectories smoothly back toward open water instead of pinning against walls.
    let margin = (context.canvas_width.min(context.canvas_height) * 0.14).clamp(12.0, 56.0);
    let mut inward_x = 0.0;
    let mut inward_y = 0.0;
    if context.pos_x < margin {
        inward_x += (margin - context.pos_x) / margin;
    } else if context.pos_x > context.canvas_width - margin {
        inward_x -= (context.pos_x - (context.canvas_width - margin)) / margin;
    }
    if context.pos_y < margin {
        inward_y += (margin - context.pos_y) / margin;
    } else if context.pos_y > context.canvas_height - margin {
        inward_y -= (context.pos_y - (context.canvas_height - margin)) / margin;
    }

    if inward_x != 0.0 || inward_y != 0.0 {
        dir_x += inward_x * 1.35;
        dir_y += inward_y * 1.35;
        let norm = (dir_x * dir_x + dir_y * dir_y).sqrt().max(1e-6);
        dir_x /= norm;
        dir_y /= norm;
    }

    let escape_distance = context.sense_range.min(160.0) * (1.0 + (1.0 - context.own_energy_ratio));
    let safe_x_max = (context.canvas_width - margin).max(margin);
    let safe_y_max = (context.canvas_height - margin).max(margin);
    let escape_x = (context.pos_x + dir_x * escape_distance).clamp(margin, safe_x_max);
    let escape_y = (context.pos_y + dir_y * escape_distance).clamp(margin, safe_y_max);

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

pub(crate) fn compute_avoidance(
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

fn circular_hue_distance(a: f64, b: f64) -> f64 {
    let diff = (a - b).rem_euclid(360.0);
    diff.min(360.0 - diff)
}

/// Computes velocity alignment and gentle cohesion with nearby kin, weighted by `pack_mentality`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn compute_flocking(
    nearby_agents: &[NearbyAgent],
    pos_x: f64,
    pos_y: f64,
    own_color_hue: f64,
    own_pack_mentality: f64,
    own_is_predator: f64,
    personal_space: f64,
    sense_range: f64,
) -> (f64, f64) {
    let pack_weight = own_pack_mentality.clamp(0.0, 1.0);
    if pack_weight < 0.08 {
        return (0.0, 0.0);
    }

    let own_predator_guild = own_is_predator >= PREDATOR_TRAIT_THRESHOLD;
    let flock_radius = (sense_range * 0.72).max(personal_space * 2.5);
    let mut align_x = 0.0;
    let mut align_y = 0.0;
    let mut cohere_x = 0.0;
    let mut cohere_y = 0.0;
    let mut total_weight = 0.0;

    for neighbor in nearby_agents {
        if neighbor.distance <= 0.0 || neighbor.distance > flock_radius {
            continue;
        }
        let neighbor_predator_guild = neighbor.is_predator >= PREDATOR_TRAIT_THRESHOLD;
        if neighbor_predator_guild != own_predator_guild {
            continue;
        }

        let hue_diff = circular_hue_distance(own_color_hue, neighbor.color_hue);
        if hue_diff > 54.0 {
            continue;
        }

        let kin_affinity = (1.0 - hue_diff / 54.0) * (0.45 + 0.55 * neighbor.pack_mentality);
        let dist_weight = (1.0 - neighbor.distance / flock_radius).clamp(0.0, 1.0);
        let weight = kin_affinity * (0.35 + 0.65 * dist_weight);
        if weight <= 0.0 {
            continue;
        }

        let speed = (neighbor.dx * neighbor.dx + neighbor.dy * neighbor.dy).sqrt();
        if speed > 1e-4 {
            align_x += (neighbor.dx / speed) * weight;
            align_y += (neighbor.dy / speed) * weight;
        }

        if neighbor.distance > personal_space * 1.45 {
            cohere_x += ((neighbor.x - pos_x) / neighbor.distance) * weight;
            cohere_y += ((neighbor.y - pos_y) / neighbor.distance) * weight;
        }
        total_weight += weight;
    }

    if total_weight <= 1e-6 {
        return (0.0, 0.0);
    }

    let inv = 1.0 / total_weight;
    let fx = (align_x * inv * 0.72 + cohere_x * inv * 0.28) * pack_weight;
    let fy = (align_y * inv * 0.72 + cohere_y * inv * 0.28) * pack_weight;
    (fx, fy)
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
    fn flee_decision_curves_escape_target_away_from_hard_edges() {
        let mut world = EcsWorld::new_with_population_and_seed(400.0, 400.0, 10, 10, 0, 0, Some(6));
        let mut prey_genes = baseline_genes();
        prey_genes.defense = 0.4;
        let prey = world.spawn_agent(6.0, 200.0, prey_genes, 0);
        set_energy_and_age(&mut world, prey, 35.0, 20.0);

        let mut threat_genes = baseline_genes();
        threat_genes.is_predator = 1.0;
        threat_genes.aggression = 0.95;
        threat_genes.attack_power = 2.4;
        threat_genes.size = 1.6;
        world.spawn_agent(22.0, 200.0, threat_genes, 0);

        world.update_spatial_grid();
        world.update_single_agent_optimized(prey, 1.0 / 60.0, 400.0, 400.0);

        let state = world.world.get::<&AgentState>(prey).expect("agent state");
        assert_eq!(state.state, AgentStateEnum::Fleeing);
        assert!(
            state.target_x.expect("escape x") >= 20.0,
            "escape target should steer inside safe margin rather than pinning on x=0"
        );
    }

    #[test]
    fn kin_with_high_pack_mentality_align_with_same_hue_neighbors() {
        let mut world = EcsWorld::new_with_population_and_seed(300.0, 300.0, 10, 10, 0, 0, Some(8));
        let mut kin_genes = baseline_genes();
        kin_genes.color_hue = 190.0;
        kin_genes.pack_mentality = 0.95;
        let follower = world.spawn_agent(100.0, 100.0, kin_genes.clone(), 0);
        let leader = world.spawn_agent(130.0, 100.0, kin_genes, 0);

        world
            .world
            .get::<&mut Velocity>(leader)
            .expect("leader vel")
            .dx = 0.0;
        world
            .world
            .get::<&mut Velocity>(leader)
            .expect("leader vel")
            .dy = 3.0;

        world.update_spatial_grid();
        let (_, nearby) = collect_nearby_percepts(
            &world.world,
            &world.spatial_grid,
            follower,
            100.0,
            100.0,
            140.0,
        );
        let (fx, fy) = compute_flocking(&nearby, 100.0, 100.0, 190.0, 0.95, 0.0, 10.0, 140.0);
        assert!(
            fy > 0.3,
            "expected strong upward alignment with kin leader, got ({fx}, {fy})"
        );
    }
}
