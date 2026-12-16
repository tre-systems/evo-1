use super::perception::{combat_strength, PREDATOR_TRAIT_THRESHOLD};
use super::{
    Age, AgentState, AgentTag, DeathAnimation, DeathReason, EcsWorld, Energy, FrameEvent, Genes,
    Position, Resource, ResourceTag,
};
use hecs::Entity;
use std::collections::HashSet;

const ATTACK_DRIVE_THRESHOLD: f64 = 0.55;

pub(crate) fn handle_consumption(ecs_world: &mut EcsWorld) {
    let consumed_resources = collect_resource_consumptions(ecs_world);
    apply_resource_consumptions(ecs_world, consumed_resources);

    let to_kill = collect_predation_kills(ecs_world);
    apply_predation_kills(ecs_world, to_kill);
}

fn collect_resource_consumptions(ecs_world: &EcsWorld) -> Vec<(Entity, Entity, f64)> {
    let mut consumed_resources = Vec::new();

    for (agent_entity, agent_pos, agent_genes) in ecs_world
        .world
        .query::<(Entity, &Position, &Genes)>()
        .with::<&AgentTag>()
        .iter()
    {
        let consumption_radius = agent_genes.size * 5.0 + 4.0;
        ecs_world.spatial_grid.for_each_nearby_entity(
            agent_pos.x,
            agent_pos.y,
            consumption_radius,
            |resource_entity| {
                let Ok(entity_ref) = ecs_world.world.entity(resource_entity) else {
                    return;
                };
                if !entity_ref.has::<ResourceTag>() {
                    return;
                }
                let (Some(resource_pos), Some(resource)) =
                    (entity_ref.get::<&Position>(), entity_ref.get::<&Resource>())
                else {
                    return;
                };
                if !resource.is_available() {
                    return;
                }

                let distance = ((agent_pos.x - resource_pos.x).powi(2)
                    + (agent_pos.y - resource_pos.y).powi(2))
                .sqrt();

                if distance <= consumption_radius {
                    consumed_resources.push((
                        agent_entity,
                        resource_entity,
                        agent_genes.energy_efficiency,
                    ));
                }
            },
        );
    }

    consumed_resources
}

fn apply_resource_consumptions(
    ecs_world: &mut EcsWorld,
    consumed_resources: Vec<(Entity, Entity, f64)>,
) {
    for (agent_entity, resource_entity, energy_efficiency) in consumed_resources {
        if let Ok(mut resource) = ecs_world.world.get::<&mut Resource>(resource_entity) {
            let consumption_amount = (resource.energy * 0.8).min(100.0);
            let actual_consumed = resource.consume(consumption_amount);

            if actual_consumed <= 0.0 {
                continue;
            }

            ecs_world.consumption_events_this_frame += 1;
            ecs_world.total_consumption_events += 1;
            ecs_world.frame_events.push(FrameEvent::ResourceConsumed {
                agent: agent_entity,
                resource: resource_entity,
                amount: actual_consumed,
            });

            if let Ok(mut agent_energy) = ecs_world.world.get::<&mut Energy>(agent_entity) {
                let energy_gain = actual_consumed * energy_efficiency;
                agent_energy.current = (agent_energy.current + energy_gain).min(agent_energy.max);
            }

            if resource.energy <= 0.0 {
                resource.is_depleting = true;
            }
        }
    }
}

fn collect_predation_kills(ecs_world: &EcsWorld) -> Vec<(Entity, Entity)> {
    let mut to_kill = Vec::new();
    let mut claimed_prey = HashSet::new();

    for (predator_entity, predator_pos, predator_genes, predator_energy) in ecs_world
        .world
        .query::<(Entity, &Position, &Genes, &Energy)>()
        .with::<&AgentTag>()
        .iter()
    {
        let predator_drive = predator_genes
            .is_predator
            .max(predator_genes.aggression * 0.75);
        if claimed_prey.contains(&predator_entity)
            || predator_drive < ATTACK_DRIVE_THRESHOLD
            || predator_energy.current <= 35.0
        {
            continue;
        }

        let predator_strength = combat_strength(
            predator_genes.attack_power,
            predator_genes.defense,
            predator_genes.size,
            predator_genes.stamina,
        );
        let hunting_radius = predator_genes.size * 6.0 + predator_genes.attack_power * 5.0 + 4.0;
        let mut selected_prey = None;

        ecs_world.spatial_grid.for_each_nearby_entity(
            predator_pos.x,
            predator_pos.y,
            hunting_radius,
            |prey_entity| {
                if selected_prey.is_some()
                    || prey_entity == predator_entity
                    || claimed_prey.contains(&prey_entity)
                {
                    return;
                }
                let Ok(entity_ref) = ecs_world.world.entity(prey_entity) else {
                    return;
                };
                if !entity_ref.has::<AgentTag>() {
                    return;
                }

                let (Some(prey_pos), Some(prey_genes), Some(prey_energy)) = (
                    entity_ref.get::<&Position>(),
                    entity_ref.get::<&Genes>(),
                    entity_ref.get::<&Energy>(),
                ) else {
                    return;
                };
                if prey_energy.current <= 0.0 {
                    return;
                }

                let distance = ((predator_pos.x - prey_pos.x).powi(2)
                    + (predator_pos.y - prey_pos.y).powi(2))
                .sqrt();
                let prey_strength = combat_strength(
                    prey_genes.attack_power,
                    prey_genes.defense,
                    prey_genes.size,
                    prey_genes.stamina,
                ) + prey_genes.stealth * 0.35;
                let prey_drive = prey_genes.is_predator.max(prey_genes.aggression * 0.75);
                let matchup_advantage =
                    predator_strength + predator_drive - prey_strength - prey_drive * 0.35;

                if distance <= hunting_radius
                    && (prey_genes.is_predator < PREDATOR_TRAIT_THRESHOLD
                        || predator_drive > prey_drive + 0.15)
                    && matchup_advantage > 0.35
                {
                    selected_prey = Some(prey_entity);
                }
            },
        );

        if let Some(prey_entity) = selected_prey {
            to_kill.push((predator_entity, prey_entity));
            claimed_prey.insert(prey_entity);
        }
    }

    to_kill
}

fn apply_predation_kills(ecs_world: &mut EcsWorld, to_kill: Vec<(Entity, Entity)>) {
    let killed_prey: HashSet<_> = to_kill.iter().map(|(_, prey)| *prey).collect();

    for (predator_entity, prey_entity) in to_kill {
        if killed_prey.contains(&predator_entity) {
            continue;
        }

        let kill_pos = ecs_world
            .world
            .get::<&Position>(prey_entity)
            .ok()
            .map(|p| (p.x, p.y));

        if let Ok(mut death_anim) = ecs_world.world.get::<&mut DeathAnimation>(prey_entity) {
            death_anim.is_dying = true;
            death_anim.reason = DeathReason::KilledByPredator;
        }
        if let Ok(mut prey_energy) = ecs_world.world.get::<&mut Energy>(prey_entity) {
            prey_energy.current = 0.0;
        }
        if let Ok(mut predator_state) = ecs_world.world.get::<&mut AgentState>(predator_entity) {
            predator_state.kills += 1;
        }
        if let Ok(mut predator_energy) = ecs_world.world.get::<&mut Energy>(predator_entity) {
            predator_energy.current = (predator_energy.current + 25.0).min(predator_energy.max);
        }

        ecs_world.kill_events_this_frame += 1;
        ecs_world.total_kill_events += 1;
        ecs_world.frame_events.push(FrameEvent::AgentKilled {
            predator: predator_entity,
            prey: prey_entity,
        });
        if let Some((kx, ky)) = kill_pos {
            ecs_world.push_visual_pulse(kx, ky, 14.0, 1, 0.55, 24.0);
        }
    }
}

pub(crate) fn handle_death(ecs_world: &mut EcsWorld) {
    let mut to_despawn = Vec::new();

    for (entity, pos, energy, age, genes, death_animation) in ecs_world
        .world
        .query::<(Entity, &Position, &Energy, &Age, &Genes, &DeathAnimation)>()
        .with::<&AgentTag>()
        .iter()
    {
        let reason = if death_animation.is_dying {
            Some(death_animation.reason.clone())
        } else if energy.current <= 0.0 {
            Some(DeathReason::Starvation)
        } else if age.value > 1000.0 {
            Some(DeathReason::OldAge)
        } else {
            None
        };

        if let Some(reason) = reason {
            let recycled_energy = match reason {
                DeathReason::KilledByPredator => 24.0 + genes.size * 10.0,
                _ => 28.0 + genes.size * 16.0,
            };
            to_despawn.push((entity, reason, pos.x, pos.y, recycled_energy));
        }
    }

    for (entity, reason, x, y, recycled_energy) in to_despawn {
        ecs_world.world.despawn(entity).ok();
        ecs_world.death_events_this_frame += 1;
        ecs_world.total_death_events += 1;
        ecs_world.frame_events.push(FrameEvent::AgentDied {
            agent: entity,
            reason,
        });
        ecs_world.spawn_decomposed_resource(x, y, recycled_energy);
    }
}

pub(crate) fn handle_resource_depletion(ecs_world: &mut EcsWorld) {
    let mut to_deplete = Vec::new();

    for (entity, resource) in ecs_world
        .world
        .query::<(Entity, &Resource)>()
        .with::<&ResourceTag>()
        .iter()
    {
        if resource.energy <= 0.0 {
            to_deplete.push(entity);
        }
    }

    for entity in to_deplete {
        ecs_world.world.despawn(entity).ok();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ecs::test_helpers::{baseline_genes, set_energy_and_age, spawn_test_resource};

    #[test]
    fn foraging_transfers_capped_energy_and_records_consumption_events() {
        let mut world =
            EcsWorld::new_with_population_and_seed(100.0, 100.0, 10, 10, 0, 0, Some(31));
        let mut genes = baseline_genes();
        genes.energy_efficiency = 1.5;
        let agent = world.spawn_agent(50.0, 50.0, genes, 0);
        set_energy_and_age(&mut world, agent, 90.0, 10.0);
        let resource = spawn_test_resource(&mut world, 51.0, 50.0);

        world.begin_frame();
        world.update_spatial_grid();
        world.handle_consumption();

        let agent_energy = world.world.get::<&Energy>(agent).expect("agent energy");
        let res = world.world.get::<&Resource>(resource).expect("resource");
        assert_eq!(agent_energy.current, agent_energy.max);
        assert!((res.energy - 16.0).abs() < 1e-9);
        assert_eq!(world.consumption_events_this_frame, 1);
        assert_eq!(world.total_consumption_events, 1);
        assert_eq!(world.resources_consumed_this_frame(), 1);
    }

    #[test]
    fn depleted_resources_are_despawned() {
        let mut world =
            EcsWorld::new_with_population_and_seed(100.0, 100.0, 10, 10, 0, 0, Some(32));
        let resource = spawn_test_resource(&mut world, 50.0, 50.0);
        world
            .world
            .get::<&mut Resource>(resource)
            .expect("resource")
            .energy = 0.0;

        world.handle_resource_depletion();
        assert_eq!(world.get_resource_count(), 0);
    }

    #[test]
    fn predator_kill_records_events_and_removes_prey() {
        let mut world =
            EcsWorld::new_with_population_and_seed(100.0, 100.0, 10, 10, 0, 0, Some(33));

        let mut predator_genes = baseline_genes();
        predator_genes.is_predator = 1.0;
        predator_genes.hunting_speed = 10.0;
        predator_genes.aggression = 0.9;
        predator_genes.attack_power = 2.3;
        predator_genes.defense = 1.6;

        let mut prey_genes = baseline_genes();
        prey_genes.is_predator = 0.0;
        prey_genes.defense = 0.4;
        prey_genes.stealth = 0.0;

        let predator = world.spawn_agent(50.0, 50.0, predator_genes, 0);
        let prey = world.spawn_agent(52.0, 50.0, prey_genes, 0);

        world
            .world
            .get::<&mut Energy>(predator)
            .expect("predator energy")
            .current = 80.0;

        world.begin_frame();
        world.update_spatial_grid();
        world.handle_consumption();

        assert_eq!(world.kill_events_this_frame, 1);
        assert_eq!(world.total_kill_events, 1);

        world.handle_death();

        assert_eq!(world.get_agent_count(), 1);
        assert!(world.world.get::<&AgentTag>(predator).is_ok());
        assert!(world.world.get::<&AgentTag>(prey).is_err());
        assert_eq!(world.death_events_this_frame, 1);
        assert_eq!(world.total_death_events, 1);
    }

    #[test]
    fn handle_death_despawns_starved_and_old_agents_with_reasons() {
        let mut world =
            EcsWorld::new_with_population_and_seed(100.0, 100.0, 10, 10, 0, 0, Some(34));
        let starved = world.spawn_agent(20.0, 20.0, baseline_genes(), 0);
        let aged = world.spawn_agent(40.0, 40.0, baseline_genes(), 0);
        let healthy = world.spawn_agent(60.0, 60.0, baseline_genes(), 0);

        set_energy_and_age(&mut world, starved, 0.0, 10.0);
        set_energy_and_age(&mut world, aged, 80.0, 1001.0);
        set_energy_and_age(&mut world, healthy, 80.0, 50.0);

        world.begin_frame();
        world.handle_death();

        assert_eq!(world.get_agent_count(), 1);
        assert!(world.world.get::<&AgentTag>(healthy).is_ok());
        assert_eq!(world.death_events_this_frame, 2);

        let reasons: Vec<_> = world
            .frame_events
            .iter()
            .filter_map(|event| match event {
                FrameEvent::AgentDied { reason, .. } => Some(reason.clone()),
                _ => None,
            })
            .collect();
        assert!(reasons.contains(&DeathReason::Starvation));
        assert!(reasons.contains(&DeathReason::OldAge));
    }
}
