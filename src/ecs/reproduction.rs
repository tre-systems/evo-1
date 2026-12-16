use super::{Age, AgentState, AgentTag, EcsWorld, Energy, FrameEvent, Genes, Position};
use hecs::Entity;
use rand::{seq::SliceRandom, Rng};

pub(crate) fn handle_reproduction_with_scale(ecs_world: &mut EcsWorld, reproduction_scale: f64) {
    let reproduction_scale = if reproduction_scale.is_finite() {
        reproduction_scale.clamp(0.25, 2.5)
    } else {
        1.0
    };

    if ecs_world.get_agent_count() >= ecs_world.reproduction_soft_cap() {
        return;
    }

    let mut potential_parents: Vec<_> = ecs_world
        .world
        .query::<(Entity, &Position, &Energy, &Age, &AgentState, &Genes)>()
        .with::<&AgentTag>()
        .iter()
        .filter(|(_, _, energy, age, state, genes)| {
            is_reproduction_candidate_from_values(
                energy.current,
                energy.max,
                age.value,
                state.last_reproduction,
                genes.reproduction_threshold,
            )
        })
        .map(|(entity, pos, energy, age, state, genes)| {
            (
                entity,
                pos.clone(),
                energy.clone(),
                age.clone(),
                state.clone(),
                genes.clone(),
            )
        })
        .collect();

    if potential_parents.len() < 2 {
        return;
    }

    potential_parents.sort_by_key(|(entity, ..)| entity.to_bits().get());
    potential_parents.shuffle(&mut ecs_world.rng);

    let mut i = 0;
    while i < potential_parents.len() - 1
        && ecs_world.get_agent_count() < ecs_world.reproduction_soft_cap()
    {
        let (entity1, pos1, energy1, age1, state1, genes1) = &potential_parents[i];
        let (entity2, pos2, energy2, age2, state2, genes2) = &potential_parents[i + 1];

        let distance = ((pos1.x - pos2.x).powi(2) + (pos1.y - pos2.y).powi(2)).sqrt();
        if distance < 100.0 {
            let energy_factor = (energy1.current / energy1.max).min(energy2.current / energy2.max);
            let age_factor = (age1.value / 5.0).min(age2.value / 5.0).min(1.0);
            let reproduction_chance =
                (energy_factor * age_factor * 0.25 * reproduction_scale).min(0.95);

            if ecs_world.rng.random::<f64>() < reproduction_chance {
                let mutation_rate = (genes1.mutation_rate + genes2.mutation_rate) / 2.0;
                let offspring_genes =
                    genes1.inherit_from_with_rng(genes2, mutation_rate, &mut ecs_world.rng);
                let offspring_x = ((pos1.x + pos2.x) / 2.0).clamp(0.0, ecs_world.canvas_width);
                let offspring_y = ((pos1.y + pos2.y) / 2.0).clamp(0.0, ecs_world.canvas_height);
                let offspring_generation = state1.generation.max(state2.generation) + 1;

                let offspring_hue = offspring_genes.color_hue;
                let offspring = ecs_world.spawn_agent(
                    offspring_x,
                    offspring_y,
                    offspring_genes,
                    offspring_generation,
                );
                ecs_world.birth_events_this_frame += 1;
                ecs_world.total_birth_events += 1;
                ecs_world.frame_events.push(FrameEvent::AgentBorn {
                    agent: offspring,
                    generation: offspring_generation,
                });
                ecs_world.push_visual_pulse(offspring_x, offspring_y, offspring_hue, 0, 0.72, 22.0);

                update_parent_after_birth(ecs_world, *entity1, age1.value);
                update_parent_after_birth(ecs_world, *entity2, age2.value);
            }
        }
        i += 2;
    }
}

fn update_parent_after_birth(ecs_world: &mut EcsWorld, entity: Entity, age_value: f64) {
    if let Ok(mut state_mut) = ecs_world.world.get::<&mut AgentState>(entity) {
        state_mut.last_reproduction = age_value;
    }
    if let Ok(mut energy_mut) = ecs_world.world.get::<&mut Energy>(entity) {
        energy_mut.current = (energy_mut.current - 25.0).max(15.0);
    }
}

pub(crate) fn is_reproduction_candidate_from_values(
    energy_current: f64,
    energy_max: f64,
    age: f64,
    last_reproduction: f64,
    reproduction_threshold: f64,
) -> bool {
    energy_max > 0.0
        && energy_current >= reproduction_threshold
        && energy_current / energy_max > 0.6
        && age > 8.0
        && age - last_reproduction > 10.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ecs::test_helpers::{baseline_genes, set_energy_and_age};

    #[test]
    fn reproduction_candidate_enforces_energy_age_and_cooldown() {
        assert!(is_reproduction_candidate_from_values(
            80.0, 120.0, 20.0, 5.0, 70.0
        ));
        assert!(!is_reproduction_candidate_from_values(
            65.0, 120.0, 20.0, 5.0, 70.0
        ));
        assert!(!is_reproduction_candidate_from_values(
            80.0, 120.0, 7.0, 0.0, 70.0
        ));
        assert!(!is_reproduction_candidate_from_values(
            80.0, 120.0, 20.0, 12.0, 70.0
        ));
    }

    #[test]
    fn reproduction_spawns_offspring_updates_parents_and_respects_soft_cap() {
        let mut world =
            EcsWorld::new_with_population_and_seed(200.0, 200.0, 10, 10, 0, 0, Some(51));
        world.target_agents = 4;

        let p1 = world.spawn_agent(50.0, 50.0, baseline_genes(), 1);
        let p2 = world.spawn_agent(60.0, 50.0, baseline_genes(), 3);
        set_energy_and_age(&mut world, p1, 115.0, 30.0);
        set_energy_and_age(&mut world, p2, 115.0, 35.0);

        for _ in 0..20 {
            world.begin_frame();
            world.handle_reproduction_with_scale(2.5);
            if world.birth_events_this_frame > 0 {
                break;
            }
        }

        assert_eq!(world.get_agent_count(), 3);
        assert_eq!(world.total_birth_events, 1);

        let p1_energy = world.world.get::<&Energy>(p1).expect("p1 energy").current;
        let p2_energy = world.world.get::<&Energy>(p2).expect("p2 energy").current;
        assert!((p1_energy - 90.0).abs() < 1e-9);
        assert!((p2_energy - 90.0).abs() < 1e-9);

        let max_gen = world
            .get_agents()
            .into_iter()
            .map(|(_, _, _, _, state, _, _)| state.generation)
            .max()
            .unwrap_or(0);
        assert_eq!(max_gen, 4);
    }

    #[test]
    fn distant_parents_beyond_pairing_radius_do_not_reproduce() {
        let mut world =
            EcsWorld::new_with_population_and_seed(400.0, 400.0, 10, 10, 0, 0, Some(52));
        let p1 = world.spawn_agent(10.0, 10.0, baseline_genes(), 0);
        let p2 = world.spawn_agent(300.0, 300.0, baseline_genes(), 0);
        set_energy_and_age(&mut world, p1, 115.0, 30.0);
        set_energy_and_age(&mut world, p2, 115.0, 30.0);

        for _ in 0..25 {
            world.handle_reproduction_with_scale(2.5);
        }

        assert_eq!(world.get_agent_count(), 2);
        assert_eq!(world.total_birth_events, 0);
    }
}
