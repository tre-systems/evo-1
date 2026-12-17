use crate::agent::{Agent, AgentState};
use crate::ecs::{
    AgentState as EcsAgentState, AgentStateEnum, AgentTag, DeathAnimation, EcsWorld, Energy, Genes,
    Position, Resource as EcsResource, ResourceTag, SpawnAnimation, Velocity, VisualPulse,
    PREDATOR_TRAIT_THRESHOLD,
};
use crate::resource::Resource;

/// Packed `f32` stride per instance uploaded to the GPU renderer.
pub const INSTANCE_FLOATS: usize = 16;

/// Trait color overlay mode shared across WebGPU, WebGL, and Canvas2D backends.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u32)]
pub enum ColorLens {
    #[default]
    Lineage = 0,
    Role = 1,
    Energy = 2,
    Behavior = 3,
}

impl ColorLens {
    pub fn from_u32(value: u32) -> Self {
        match value {
            1 => Self::Role,
            2 => Self::Energy,
            3 => Self::Behavior,
            _ => Self::Lineage,
        }
    }

    pub fn as_f32(self) -> f32 {
        self as u32 as f32
    }
}

/// Interactive camera state in simulation-world coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RenderCamera {
    pub zoom: f32,
    pub pan_x: f32,
    pub pan_y: f32,
}

impl Default for RenderCamera {
    fn default() -> Self {
        Self {
            zoom: 1.0,
            pan_x: 0.0,
            pan_y: 0.0,
        }
    }
}

impl RenderCamera {
    pub fn clamped(self) -> Self {
        Self {
            zoom: if self.zoom.is_finite() {
                self.zoom.clamp(0.4, 8.0)
            } else {
                1.0
            },
            pan_x: if self.pan_x.is_finite() {
                self.pan_x.clamp(-1200.0, 1200.0)
            } else {
                0.0
            },
            pan_y: if self.pan_y.is_finite() {
                self.pan_y.clamp(-1200.0, 1200.0)
            } else {
                0.0
            },
        }
    }
}

/// Aspect-preserving mapping between simulation world bounds and display canvas pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ViewportTransform {
    pub world_width: f32,
    pub world_height: f32,
    pub canvas_width: f32,
    pub canvas_height: f32,
    pub scale: f32,
    pub center_world_x: f32,
    pub center_world_y: f32,
}

impl ViewportTransform {
    pub fn new(
        world_width: f32,
        world_height: f32,
        canvas_width: f32,
        canvas_height: f32,
        camera: RenderCamera,
    ) -> Self {
        Self::with_framing(
            world_width,
            world_height,
            canvas_width,
            canvas_height,
            camera,
            false,
        )
    }

    pub fn with_framing(
        world_width: f32,
        world_height: f32,
        canvas_width: f32,
        canvas_height: f32,
        camera: RenderCamera,
        cover_viewport: bool,
    ) -> Self {
        let safe_world_w = world_width.max(1.0);
        let safe_world_h = world_height.max(1.0);
        let safe_canvas_w = canvas_width.max(1.0);
        let safe_canvas_h = canvas_height.max(1.0);
        let camera = camera.clamped();

        let base_scale = if cover_viewport {
            (safe_canvas_w / safe_world_w).max(safe_canvas_h / safe_world_h) * 1.01
        } else {
            (safe_canvas_w / safe_world_w).min(safe_canvas_h / safe_world_h) * 0.985
        };
        let scale = (base_scale * camera.zoom).max(0.01);

        Self {
            world_width: safe_world_w,
            world_height: safe_world_h,
            canvas_width: safe_canvas_w,
            canvas_height: safe_canvas_h,
            scale,
            center_world_x: safe_world_w * 0.5 - camera.pan_x,
            center_world_y: safe_world_h * 0.5 - camera.pan_y,
        }
    }

    pub fn world_to_canvas(&self, wx: f32, wy: f32) -> (f32, f32) {
        let cx = self.canvas_width * 0.5 + (wx - self.center_world_x) * self.scale;
        let cy = self.canvas_height * 0.5 + (wy - self.center_world_y) * self.scale;
        (cx, cy)
    }

    pub fn canvas_to_world(&self, cx: f32, cy: f32) -> (f32, f32) {
        let wx = self.center_world_x + (cx - self.canvas_width * 0.5) / self.scale;
        let wy = self.center_world_y + (cy - self.canvas_height * 0.5) / self.scale;
        (wx, wy)
    }
}

/// Converts HSL (`h` in degrees `0..360`, `s` and `l` in `0..100`) to normalized RGB.
pub fn hsl_to_rgb(h: f32, s: f32, l: f32) -> (f32, f32, f32) {
    let h = h.rem_euclid(360.0) / 360.0;
    let s = (s / 100.0).clamp(0.0, 1.0);
    let l = (l / 100.0).clamp(0.0, 1.0);

    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let x = c * (1.0 - ((h * 6.0) % 2.0 - 1.0).abs());
    let m = l - c / 2.0;

    let (r, g, b) = if h < 1.0 / 6.0 {
        (c, x, 0.0)
    } else if h < 2.0 / 6.0 {
        (x, c, 0.0)
    } else if h < 3.0 / 6.0 {
        (0.0, c, x)
    } else if h < 4.0 / 6.0 {
        (0.0, x, c)
    } else if h < 5.0 / 6.0 {
        (x, 0.0, c)
    } else {
        (c, 0.0, x)
    };

    (r + m, g + m, b + m)
}

pub fn agent_state_code(state: &AgentState) -> f32 {
    match state {
        AgentState::Seeking => 0.0,
        AgentState::Hunting => 1.0,
        AgentState::Feeding => 2.0,
        AgentState::Reproducing => 3.0,
        AgentState::Fighting => 4.0,
        AgentState::Fleeing => 5.0,
    }
}

/// Computes `(hue, saturation_pct, lightness_pct)` for an agent under the active `ColorLens`.
pub fn agent_hsl_for_lens(agent: &Agent, lens: ColorLens) -> (f32, f32, f32) {
    let energy_ratio = if agent.max_energy > 0.0 {
        (agent.energy / agent.max_energy).clamp(0.0, 1.0) as f32
    } else {
        0.0
    };

    match lens {
        ColorLens::Lineage => (
            agent.genes.color_hue as f32,
            72.0,
            45.0 + energy_ratio * 18.0,
        ),
        ColorLens::Role => {
            if agent.genes.is_predator >= PREDATOR_TRAIT_THRESHOLD {
                (14.0, 86.0, 52.0 + energy_ratio * 14.0)
            } else {
                (188.0, 78.0, 48.0 + energy_ratio * 18.0)
            }
        }
        ColorLens::Energy => {
            let hue = 225.0 - energy_ratio * 170.0;
            (hue, 84.0, 44.0 + energy_ratio * 20.0)
        }
        ColorLens::Behavior => match agent.state {
            AgentState::Seeking => (198.0, 68.0, 58.0),
            AgentState::Hunting => (10.0, 90.0, 56.0),
            AgentState::Feeding => (136.0, 78.0, 56.0),
            AgentState::Reproducing => (44.0, 92.0, 62.0),
            AgentState::Fighting => (28.0, 95.0, 56.0),
            AgentState::Fleeing => (212.0, 88.0, 66.0),
        },
    }
}

/// Packs agent snapshot records into `INSTANCE_FLOATS` (`16`) `f32` values per organism.
pub fn pack_agent_instances(agents: &[Agent], out: &mut Vec<f32>) {
    out.clear();
    out.reserve(agents.len() * INSTANCE_FLOATS);

    for agent in agents {
        let energy_ratio = if agent.max_energy > 0.0 {
            (agent.energy / agent.max_energy).clamp(0.0, 1.0) as f32
        } else {
            0.0
        };
        let size = (agent.genes.size as f32 * 9.5 * energy_ratio.max(0.22)).max(2.2);
        let death_fade = if agent.is_dying {
            agent.death_fade.clamp(0.0, 1.0) as f32
        } else {
            0.0
        };
        let speed_norm = ((agent.genes.speed as f32 - 0.1) / 3.1).clamp(0.0, 1.0);
        let sense_norm = ((agent.genes.sense_range as f32 - 5.0) / 155.0).clamp(0.0, 1.0);

        out.extend_from_slice(&[
            agent.x as f32,
            agent.y as f32,
            agent.dx as f32,
            agent.dy as f32,
            size,
            agent.genes.color_hue as f32,
            energy_ratio,
            agent_state_code(&agent.state),
            agent.spawn_fade.clamp(0.0, 1.0) as f32,
            death_fade,
            agent.genes.aggression.clamp(0.0, 1.0) as f32,
            agent.genes.stealth.clamp(0.0, 1.0) as f32,
            agent.genes.is_predator.clamp(0.0, 1.0) as f32,
            speed_norm,
            sense_norm,
            agent.genes.pack_mentality.clamp(0.0, 1.0) as f32,
        ]);
    }
}

/// World-space marker for a single actively inspected organism.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SelectionMarker {
    pub x: f32,
    pub y: f32,
    pub radius: f32,
}

/// Packs a single inspected-organism highlight halo into `INSTANCE_FLOATS` (`16`) `f32` values.
pub fn pack_selection_instance(marker: SelectionMarker, out: &mut Vec<f32>) {
    out.clear();
    out.extend_from_slice(&[
        marker.x,
        marker.y,
        1.0,
        0.0,
        (marker.radius * 2.4).max(16.0),
        186.0,
        1.0,
        0.0,
        1.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
    ]);
}

/// Zero-copy packs agents directly from `hecs::World` into GPU instance floats.
pub fn pack_ecs_agent_instances(ecs_world: &EcsWorld, out: &mut Vec<f32>) -> u32 {
    out.clear();
    let mut count = 0u32;
    for (pos, vel, energy, state, genes, death_anim, spawn_anim) in ecs_world
        .world
        .query::<(
            &Position,
            &Velocity,
            &Energy,
            &EcsAgentState,
            &Genes,
            &DeathAnimation,
            &SpawnAnimation,
        )>()
        .with::<&AgentTag>()
        .iter()
    {
        let energy_ratio = if energy.max > 0.0 {
            (energy.current / energy.max).clamp(0.0, 1.0) as f32
        } else {
            0.0
        };
        let size = (genes.size as f32 * 9.5 * energy_ratio.max(0.22)).max(2.2);
        let death_fade = if death_anim.is_dying {
            death_anim.fade.clamp(0.0, 1.0) as f32
        } else {
            0.0
        };
        let speed_norm = ((genes.speed as f32 - 0.1) / 3.1).clamp(0.0, 1.0);
        let sense_norm = ((genes.sense_range as f32 - 5.0) / 155.0).clamp(0.0, 1.0);
        let state_code = match state.state {
            AgentStateEnum::Seeking => 0.0,
            AgentStateEnum::Hunting => 1.0,
            AgentStateEnum::Feeding => 2.0,
            AgentStateEnum::Reproducing => 3.0,
            AgentStateEnum::Fighting => 4.0,
            AgentStateEnum::Fleeing => 5.0,
        };

        out.extend_from_slice(&[
            pos.x as f32,
            pos.y as f32,
            vel.dx as f32,
            vel.dy as f32,
            size,
            genes.color_hue as f32,
            energy_ratio,
            state_code,
            spawn_anim.fade.clamp(0.0, 1.0) as f32,
            death_fade,
            genes.aggression.clamp(0.0, 1.0) as f32,
            genes.stealth.clamp(0.0, 1.0) as f32,
            genes.is_predator.clamp(0.0, 1.0) as f32,
            speed_norm,
            sense_norm,
            genes.pack_mentality.clamp(0.0, 1.0) as f32,
        ]);
        count += 1;
    }
    count
}

/// Zero-copy packs resources directly from `hecs::World` into GPU instance floats.
pub fn pack_ecs_resource_instances(ecs_world: &EcsWorld, out: &mut Vec<f32>) -> u32 {
    out.clear();
    let mut count = 0u32;
    for (pos, resource) in ecs_world
        .world
        .query::<(&Position, &EcsResource)>()
        .with::<&ResourceTag>()
        .iter()
    {
        let energy_ratio = if resource.max_energy > 0.0 {
            (resource.energy / resource.max_energy).clamp(0.0, 1.0) as f32
        } else {
            0.0
        };
        let depletion = 1.0 - resource.deplete_fade as f32;
        let size = (resource.size as f32 * 1.45 * depletion.max(0.2)).max(1.4);
        let hue = 94.0 + energy_ratio * 44.0;

        out.extend_from_slice(&[
            pos.x as f32,
            pos.y as f32,
            0.0,
            0.0,
            size,
            hue,
            energy_ratio,
            0.0,
            resource.spawn_fade.clamp(0.0, 1.0) as f32,
            resource.deplete_fade.clamp(0.0, 1.0) as f32,
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
        ]);
        count += 1;
    }
    count
}

/// Packs active world-space event pulses into `INSTANCE_FLOATS` (`16`) `f32` values each.
pub fn pack_pulse_instances(pulses: &[VisualPulse], out: &mut Vec<f32>) {
    out.clear();
    out.reserve(pulses.len() * INSTANCE_FLOATS);
    for pulse in pulses {
        let progress = (pulse.age / pulse.max_age.max(0.05)).clamp(0.0, 1.0);
        let current_radius = pulse.radius * (0.35 + progress * 1.15);
        out.extend_from_slice(&[
            pulse.x,
            pulse.y,
            1.0,
            0.0,
            current_radius,
            pulse.hue,
            progress,
            pulse.kind as f32,
            1.0 - progress,
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
        ]);
    }
}

/// Packs resource snapshot records into `INSTANCE_FLOATS` (`16`) `f32` values per nutrient node.
pub fn pack_resource_instances(resources: &[Resource], out: &mut Vec<f32>) {
    out.clear();
    out.reserve(resources.len() * INSTANCE_FLOATS);

    for resource in resources {
        let energy_ratio = if resource.max_energy > 0.0 {
            (resource.energy / resource.max_energy).clamp(0.0, 1.0) as f32
        } else {
            0.0
        };
        let depletion = 1.0 - resource.deplete_fade as f32;
        let size = (resource.size as f32 * 1.45 * depletion.max(0.2)).max(1.4);
        let hue = 94.0 + energy_ratio * 44.0;

        out.extend_from_slice(&[
            resource.x as f32,
            resource.y as f32,
            0.0,
            0.0,
            size,
            hue,
            energy_ratio,
            0.0,
            resource.spawn_fade.clamp(0.0, 1.0) as f32,
            resource.deplete_fade.clamp(0.0, 1.0) as f32,
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
        ]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::genes::Genes;
    use rand::{rngs::StdRng, SeedableRng};

    #[test]
    fn viewport_transform_round_trips_on_landscape_and_portrait_viewports() {
        let desktop = ViewportTransform::new(
            1000.0,
            800.0,
            1440.0,
            900.0,
            RenderCamera {
                zoom: 1.5,
                pan_x: 40.0,
                pan_y: -25.0,
            },
        );
        let (cx, cy) = desktop.world_to_canvas(250.0, 600.0);
        let (wx, wy) = desktop.canvas_to_world(cx, cy);
        assert!((wx - 250.0).abs() < 1e-3);
        assert!((wy - 600.0).abs() < 1e-3);

        let mobile = ViewportTransform::new(1000.0, 800.0, 390.0, 844.0, RenderCamera::default());
        let (left_x, _) = mobile.world_to_canvas(0.0, 400.0);
        let (right_x, _) = mobile.world_to_canvas(1000.0, 400.0);
        assert!(left_x >= 0.0);
        assert!(right_x <= 390.0);

        let cover = ViewportTransform::with_framing(
            1000.0,
            800.0,
            1280.0,
            720.0,
            RenderCamera::default(),
            true,
        );
        let (cov_left, cov_top) = cover.world_to_canvas(0.0, 0.0);
        let (cov_right, cov_bottom) = cover.world_to_canvas(1000.0, 800.0);
        assert!(cov_left <= 0.0 && cov_right >= 1280.0);
        assert!(cov_top <= 0.0 && cov_bottom >= 720.0);
    }

    #[test]
    fn hsl_to_rgb_covers_all_sectors_and_wraps_hue() {
        let (r0, g0, b0) = hsl_to_rgb(0.0, 100.0, 50.0);
        let (r360, g360, b360) = hsl_to_rgb(360.0, 100.0, 50.0);
        assert!((r0 - 1.0).abs() < 1e-5 && g0.abs() < 1e-5 && b0.abs() < 1e-5);
        assert!((r0 - r360).abs() < 1e-5 && (g0 - g360).abs() < 1e-5 && (b0 - b360).abs() < 1e-5);

        let (r, g, b) = hsl_to_rgb(120.0, 100.0, 50.0);
        assert!(r.abs() < 1e-5 && (g - 1.0).abs() < 1e-5 && b.abs() < 1e-5);

        let (rb, gb, bb) = hsl_to_rgb(240.0, 100.0, 50.0);
        assert!(rb.abs() < 1e-5 && gb.abs() < 1e-5 && (bb - 1.0).abs() < 1e-5);
    }

    #[test]
    fn pack_instances_emits_expected_strides_and_clamped_ratios() {
        let mut rng = StdRng::seed_from_u64(5);
        let genes = Genes::random_with_rng(&mut rng);
        let agents = vec![Agent {
            x: 120.0,
            y: 340.0,
            dx: 1.5,
            dy: -0.5,
            energy: 200.0,
            max_energy: 100.0,
            age: 10.0,
            genes,
            target_x: None,
            target_y: None,
            state: AgentState::Fighting,
            last_reproduction: 0.0,
            kills: 1,
            generation: 2,
            death_fade: 0.5,
            death_reason: None,
            is_dying: false,
            spawn_fade: 1.2,
            spawn_position: None,
        }];
        let mut out = Vec::new();
        pack_agent_instances(&agents, &mut out);
        assert_eq!(out.len(), INSTANCE_FLOATS);
        assert_eq!(out[6], 1.0);
        assert_eq!(out[7], 4.0);
        assert_eq!(out[8], 1.0);
        assert_eq!(out[9], 0.0);

        let resources = vec![Resource {
            x: 50.0,
            y: 60.0,
            energy: 50.0,
            max_energy: 100.0,
            size: 4.0,
            growth_rate: 0.2,
            regeneration_rate: 0.1,
            age: 1.0,
            target_energy: 100.0,
            is_spawning: false,
            spawn_fade: 1.0,
            is_depleting: false,
            deplete_fade: 0.0,
        }];
        pack_resource_instances(&resources, &mut out);
        assert_eq!(out.len(), INSTANCE_FLOATS);
        assert_eq!(out[6], 0.5);

        let ecs_world = crate::ecs::EcsWorld::new_with_population_and_seed(
            200.0,
            200.0,
            20,
            20,
            5,
            7,
            Some(99),
        );
        let packed_agents = pack_ecs_agent_instances(&ecs_world, &mut out);
        assert_eq!(packed_agents, 5);
        assert_eq!(out.len(), 5 * INSTANCE_FLOATS);

        let packed_resources = pack_ecs_resource_instances(&ecs_world, &mut out);
        assert_eq!(packed_resources, 7);
        assert_eq!(out.len(), 7 * INSTANCE_FLOATS);
    }
}
