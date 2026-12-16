use crate::ecs::{AgentStateEnum, EcsWorld, PREDATOR_TRAIT_THRESHOLD};
use serde::{Deserialize, Serialize};

/// Committed-frame simulation metrics and lifecycle counters serialized to callers.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SimulationStats {
    pub step: u64,
    pub agent_count: usize,
    pub resource_count: usize,
    pub total_energy: f64,
    pub average_age: f64,
    pub average_speed: f64,
    pub average_size: f64,
    pub average_aggression: f64,
    pub average_sense_range: f64,
    pub average_energy_efficiency: f64,
    pub max_generation: u32,
    pub total_kills: u32,
    pub average_fitness: f64,
    pub seeking_agents: usize,
    pub hunting_agents: usize,
    pub feeding_agents: usize,
    pub fleeing_agents: usize,
    pub fighting_agents: usize,
    pub reproducing_agents: usize,
    pub predator_agents: usize,
    pub prey_agents: usize,
    pub reproduction_candidates: usize,
    pub total_resource_energy: f64,
    pub average_resource_energy: f64,
    pub resources_being_consumed: usize,
    pub consumption_events_this_frame: usize,
    pub total_consumption_events: usize,
    pub birth_events_this_frame: usize,
    pub death_events_this_frame: usize,
    pub kill_events_this_frame: usize,
    pub total_birth_events: usize,
    pub total_death_events: usize,
    pub average_agent_energy: f64,
    pub agents_with_targets: usize,
}

impl SimulationStats {
    /// Aggregates committed-frame population, trait, behavior, and resource telemetry.
    pub fn from_ecs(ecs_world: &EcsWorld, step: u64) -> Self {
        let agent_count = ecs_world.get_agent_count();
        let resource_count = ecs_world.get_resource_count();
        let resources = ecs_world.get_resources();
        let total_resource_energy: f64 = resources
            .iter()
            .map(|(_, resource, _)| resource.energy)
            .sum();
        let average_resource_energy = if resource_count > 0 {
            total_resource_energy / resource_count as f64
        } else {
            0.0
        };
        let resources_being_consumed = ecs_world.resources_consumed_this_frame();

        if agent_count == 0 {
            return Self {
                step,
                resource_count,
                total_kills: ecs_world.total_kill_events as u32,
                total_resource_energy,
                average_resource_energy,
                resources_being_consumed,
                consumption_events_this_frame: ecs_world.consumption_events_this_frame,
                total_consumption_events: ecs_world.total_consumption_events,
                birth_events_this_frame: ecs_world.birth_events_this_frame,
                death_events_this_frame: ecs_world.death_events_this_frame,
                kill_events_this_frame: ecs_world.kill_events_this_frame,
                total_birth_events: ecs_world.total_birth_events,
                total_death_events: ecs_world.total_death_events,
                ..Self::default()
            };
        }

        let agents = ecs_world.get_agents();
        let agent_divisor = agent_count as f64;

        let mut total_energy = 0.0;
        let mut total_age = 0.0;
        let mut total_speed = 0.0;
        let mut total_size = 0.0;
        let mut total_aggression = 0.0;
        let mut total_sense_range = 0.0;
        let mut total_energy_efficiency = 0.0;
        let mut total_fitness = 0.0;
        let mut max_generation = 0;

        let mut seeking_agents = 0;
        let mut hunting_agents = 0;
        let mut feeding_agents = 0;
        let mut fleeing_agents = 0;
        let mut fighting_agents = 0;
        let mut reproducing_agents = 0;
        let mut predator_agents = 0;
        let mut reproduction_candidates = 0;
        let mut agents_with_targets = 0;

        for (_, _, energy, age, state, genes, _) in &agents {
            total_energy += energy.current;
            total_age += age.value;
            total_speed += genes.speed;
            total_size += genes.size;
            total_aggression += genes.aggression;
            total_sense_range += genes.sense_range;
            total_energy_efficiency += genes.energy_efficiency;
            if energy.max > 0.0 {
                total_fitness += energy.current / energy.max;
            }
            max_generation = max_generation.max(state.generation);

            match state.state {
                AgentStateEnum::Seeking => seeking_agents += 1,
                AgentStateEnum::Hunting => hunting_agents += 1,
                AgentStateEnum::Feeding => feeding_agents += 1,
                AgentStateEnum::Fleeing => fleeing_agents += 1,
                AgentStateEnum::Fighting => fighting_agents += 1,
                AgentStateEnum::Reproducing => reproducing_agents += 1,
            }

            if genes.is_predator >= PREDATOR_TRAIT_THRESHOLD {
                predator_agents += 1;
            }

            if EcsWorld::is_reproduction_candidate_from_values(
                energy.current,
                energy.max,
                age.value,
                state.last_reproduction,
                genes.reproduction_threshold,
            ) {
                reproduction_candidates += 1;
            }

            if state.target_x.is_some() || state.target_y.is_some() {
                agents_with_targets += 1;
            }
        }

        let prey_agents = agent_count.saturating_sub(predator_agents);

        Self {
            step,
            agent_count,
            resource_count,
            total_energy,
            average_age: total_age / agent_divisor,
            average_speed: total_speed / agent_divisor,
            average_size: total_size / agent_divisor,
            average_aggression: total_aggression / agent_divisor,
            average_sense_range: total_sense_range / agent_divisor,
            average_energy_efficiency: total_energy_efficiency / agent_divisor,
            max_generation,
            total_kills: ecs_world.total_kill_events as u32,
            average_fitness: total_fitness / agent_divisor,
            seeking_agents,
            hunting_agents,
            feeding_agents,
            fleeing_agents,
            fighting_agents,
            reproducing_agents,
            predator_agents,
            prey_agents,
            reproduction_candidates,
            total_resource_energy,
            average_resource_energy,
            resources_being_consumed,
            consumption_events_this_frame: ecs_world.consumption_events_this_frame,
            total_consumption_events: ecs_world.total_consumption_events,
            birth_events_this_frame: ecs_world.birth_events_this_frame,
            death_events_this_frame: ecs_world.death_events_this_frame,
            kill_events_this_frame: ecs_world.kill_events_this_frame,
            total_birth_events: ecs_world.total_birth_events,
            total_death_events: ecs_world.total_death_events,
            average_agent_energy: total_energy / agent_divisor,
            agents_with_targets,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stats_compute_resource_energy_even_when_agent_count_is_zero() {
        let world = EcsWorld::new_with_population_and_seed(100.0, 100.0, 10, 10, 0, 5, Some(77));
        let stats = SimulationStats::from_ecs(&world, 12);

        assert_eq!(stats.step, 12);
        assert_eq!(stats.agent_count, 0);
        assert_eq!(stats.resource_count, 5);
        assert!(stats.total_resource_energy > 0.0);
        assert!(stats.average_resource_energy > 0.0);
    }
}
