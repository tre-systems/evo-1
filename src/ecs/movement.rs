use super::perception::{
    build_decision_context, choose_agent_decision, collect_nearby_percepts, compute_avoidance,
    compute_flocking, evaluate_agent_from_cache, read_self_snapshot, AgentDecision,
};
use super::{
    Age, AgentState, AgentStateEnum, EcsWorld, Energy, Genes, MotionSettings, Position,
    SpawnAnimation, Velocity,
};
use hecs::{Entity, World};
use rand::Rng;
use rayon::prelude::*;

pub(crate) fn update_all_agents_batched(
    ecs_world: &mut EcsWorld,
    delta_time: f64,
    canvas_width: f64,
    canvas_height: f64,
    motion_settings: MotionSettings,
    use_parallel: bool,
) {
    let motion_settings = motion_settings.normalized();
    let count = ecs_world.cached_agents.len();
    if count == 0 {
        return;
    }

    let decisions: Vec<super::perception::EvaluatedAgent> = if use_parallel && count >= 128 {
        let agents = &ecs_world.cached_agents;
        let resources = &ecs_world.cached_resources;
        let agent_grid = &ecs_world.agent_index_grid;
        let resource_grid = &ecs_world.resource_index_grid;
        (0..count)
            .into_par_iter()
            .map(|idx| {
                evaluate_agent_from_cache(
                    idx,
                    agents,
                    resources,
                    agent_grid,
                    resource_grid,
                    canvas_width,
                    canvas_height,
                )
            })
            .collect()
    } else {
        let agents = &ecs_world.cached_agents;
        let resources = &ecs_world.cached_resources;
        let agent_grid = &ecs_world.agent_index_grid;
        let resource_grid = &ecs_world.resource_index_grid;
        (0..count)
            .map(|idx| {
                evaluate_agent_from_cache(
                    idx,
                    agents,
                    resources,
                    agent_grid,
                    resource_grid,
                    canvas_width,
                    canvas_height,
                )
            })
            .collect()
    };

    let wander_prob = motion_settings.wander_probability();
    for (idx, (decision, avoidance, flocking)) in decisions.into_iter().enumerate() {
        let cached = ecs_world.cached_agents[idx];
        let random_turn = ecs_world.rng.random::<f64>() < wander_prob;
        let random_turn_angle = ecs_world.rng.random_range(0.0..2.0 * std::f64::consts::PI);
        let fallback_angle = ecs_world.rng.random_range(0.0..2.0 * std::f64::consts::PI);

        apply_agent_step(
            &mut ecs_world.world,
            cached.entity,
            delta_time,
            canvas_width,
            canvas_height,
            motion_settings,
            decision,
            avoidance,
            flocking,
            random_turn,
            random_turn_angle,
            fallback_angle,
            cached.speed,
        );
    }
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
    let (flock_dx, flock_dy) = compute_flocking(
        &nearby_agents,
        snapshot.pos_x,
        snapshot.pos_y,
        snapshot.own_color_hue,
        snapshot.own_pack_mentality,
        snapshot.own_is_predator,
        snapshot.personal_space,
        snapshot.sense_range,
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
        (flock_dx, flock_dy),
        random_turn,
        random_turn_angle,
        fallback_angle,
        snapshot.own_speed,
    );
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
    flocking: (f64, f64),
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

        let (flock_dx, flock_dy) = flocking;
        if flock_dx != 0.0 || flock_dy != 0.0 {
            let flock_gain = match decision.state {
                AgentStateEnum::Seeking => 0.42,
                AgentStateEnum::Hunting | AgentStateEnum::Fleeing => 0.28,
                AgentStateEnum::Reproducing => 0.22,
                AgentStateEnum::Feeding | AgentStateEnum::Fighting => 0.10,
            };
            desired_dx += flock_dx * base_speed * flock_gain;
            desired_dy += flock_dy * base_speed * flock_gain;
            has_desired_velocity = true;
        }

        // Smooth inward edge repulsion prevents wall-hugging and keeps trails seamless.
        let edge_margin = (canvas_width.min(canvas_height) * 0.14).clamp(10.0, 58.0);
        let mut edge_dx = 0.0;
        let mut edge_dy = 0.0;
        if pos.x < edge_margin {
            let t = (edge_margin - pos.x) / edge_margin;
            edge_dx += t * t;
        } else if pos.x > canvas_width - edge_margin {
            let t = (pos.x - (canvas_width - edge_margin)) / edge_margin;
            edge_dx -= t * t;
        }
        if pos.y < edge_margin {
            let t = (edge_margin - pos.y) / edge_margin;
            edge_dy += t * t;
        } else if pos.y > canvas_height - edge_margin {
            let t = (pos.y - (canvas_height - edge_margin)) / edge_margin;
            edge_dy -= t * t;
        }
        if edge_dx != 0.0 || edge_dy != 0.0 {
            desired_dx += edge_dx * base_speed * 1.75;
            desired_dy += edge_dy * base_speed * 1.75;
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

        let pad = 1.0_f64.min(canvas_width * 0.02).min(canvas_height * 0.02);
        if pos.x < pad {
            pos.x = pad;
            vel.dx = vel.dx.abs() * 0.75;
        } else if pos.x > canvas_width - pad {
            pos.x = canvas_width - pad;
            vel.dx = -vel.dx.abs() * 0.75;
        }
        if pos.y < pad {
            pos.y = pad;
            vel.dy = vel.dy.abs() * 0.75;
        } else if pos.y > canvas_height - pad {
            pos.y = canvas_height - pad;
            vel.dy = -vel.dy.abs() * 0.75;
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
    use crate::ecs::test_helpers::{baseline_genes, spawn_test_resource};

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

    #[test]
    fn edge_repulsion_steers_agents_smoothly_inward_near_walls() {
        let mut world =
            EcsWorld::new_with_population_and_seed(400.0, 400.0, 10, 10, 0, 0, Some(23));
        let agent = world.spawn_agent(6.0, 200.0, baseline_genes(), 0);
        {
            let mut vel = world
                .world
                .get::<&mut Velocity>(agent)
                .expect("agent velocity");
            vel.dx = -2.0;
            vel.dy = 0.0;
        }

        world.update_spatial_grid();
        world.update_single_agent_optimized_with_motion(
            agent,
            0.2,
            400.0,
            400.0,
            MotionSettings::new(0.4, 1.0, 0.0),
        );

        let vel = world.world.get::<&Velocity>(agent).expect("agent velocity");
        assert!(
            vel.dx > -2.0,
            "edge repulsion should push leftward velocity back inward, got {}",
            vel.dx
        );
    }
}
