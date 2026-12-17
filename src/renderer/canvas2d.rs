use crate::ecs::PREDATOR_TRAIT_THRESHOLD;
use crate::render_data::{agent_hsl_for_lens, ColorLens, SelectionMarker, ViewportTransform};
use crate::simulation::Simulation;
use wasm_bindgen::JsCast;
use web_sys::{CanvasRenderingContext2d, HtmlCanvasElement};

pub struct Canvas2dBackend {
    ctx: CanvasRenderingContext2d,
}

impl Canvas2dBackend {
    pub fn create(canvas: &HtmlCanvasElement) -> Result<Self, String> {
        let context = canvas
            .get_context("2d")
            .map_err(|_| "Canvas 2D context creation threw an error".to_string())?
            .ok_or_else(|| "Canvas 2D context unavailable".to_string())?;
        let ctx = context
            .dyn_into::<CanvasRenderingContext2d>()
            .map_err(|_| "Canvas 2D context has unexpected type".to_string())?;
        Ok(Self { ctx })
    }

    pub fn render(
        &self,
        simulation: &Simulation,
        viewport: ViewportTransform,
        color_lens: ColorLens,
        trail_persistence: f32,
        interp_alpha: f32,
        selection: Option<SelectionMarker>,
    ) {
        let ctx = &self.ctx;

        ctx.set_fill_style_str("#04070e");
        ctx.fill_rect(
            0.0,
            0.0,
            viewport.canvas_width as f64,
            viewport.canvas_height as f64,
        );

        ctx.save();
        let _ = ctx.translate(
            viewport.canvas_width as f64 * 0.5,
            viewport.canvas_height as f64 * 0.5,
        );
        let _ = ctx.scale(viewport.scale as f64, viewport.scale as f64);
        let _ = ctx.translate(
            -viewport.center_world_x as f64,
            -viewport.center_world_y as f64,
        );

        self.draw_field_frame(viewport);

        let resources = simulation.get_resources();
        for resource in &resources {
            self.draw_resource(resource);
        }

        let agents = simulation.get_agents();
        let dt_interp = f64::from(interp_alpha.clamp(0.0, 1.0)) * 0.16667;
        for agent in &agents {
            self.draw_agent(agent, color_lens, trail_persistence, dt_interp, viewport);
        }

        for pulse in simulation.get_visual_pulses() {
            self.draw_pulse(pulse, viewport.scale);
        }

        if let Some(marker) = selection {
            self.draw_selection_ring(marker, viewport.scale);
        }

        ctx.restore();
    }

    fn draw_field_frame(&self, viewport: ViewportTransform) {
        let ctx = &self.ctx;
        let w = viewport.world_width as f64;
        let h = viewport.world_height as f64;

        ctx.set_fill_style_str("#071122");
        ctx.fill_rect(0.0, 0.0, w, h);

        ctx.set_stroke_style_str("rgba(85, 215, 230, 0.07)");
        ctx.set_line_width(1.0 / viewport.scale.max(0.25) as f64);
        ctx.begin_path();
        let mut x = 50.0;
        while x < w {
            ctx.move_to(x, 0.0);
            ctx.line_to(x, h);
            x += 50.0;
        }
        let mut y = 50.0;
        while y < h {
            ctx.move_to(0.0, y);
            ctx.line_to(w, y);
            y += 50.0;
        }
        ctx.stroke();

        ctx.set_stroke_style_str("rgba(85, 215, 230, 0.34)");
        ctx.set_line_width(1.5 / viewport.scale.max(0.25) as f64);
        ctx.stroke_rect(0.0, 0.0, w, h);
    }

    fn draw_resource(&self, resource: &crate::resource::Resource) {
        let ctx = &self.ctx;
        let energy_ratio = if resource.max_energy > 0.0 {
            (resource.energy / resource.max_energy).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let depletion = (1.0 - resource.deplete_fade).max(0.20);
        let radius = (resource.size * 1.45 * depletion).max(1.4);
        let hue = 94.0 + energy_ratio * 44.0;

        ctx.set_fill_style_str(&format!(
            "hsla({hue:.1}, 58%, 52%, {:.3})",
            0.22 * depletion
        ));
        ctx.begin_path();
        let _ = ctx.arc(resource.x, resource.y, radius, 0.0, std::f64::consts::TAU);
        ctx.fill();

        ctx.set_fill_style_str(&format!(
            "hsla({hue:.1}, 68%, 68%, {:.3})",
            0.46 * depletion
        ));
        ctx.begin_path();
        let _ = ctx.arc(
            resource.x,
            resource.y,
            radius * 0.42,
            0.0,
            std::f64::consts::TAU,
        );
        ctx.fill();
    }

    fn draw_agent(
        &self,
        agent: &crate::agent::Agent,
        color_lens: ColorLens,
        trail_persistence: f32,
        dt_interp: f64,
        viewport: ViewportTransform,
    ) {
        let ctx = &self.ctx;
        let energy_ratio = if agent.max_energy > 0.0 {
            (agent.energy / agent.max_energy).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let radius = (agent.genes.size * 9.5 * energy_ratio.max(0.22)).max(2.2);
        let (hue, sat, light) = agent_hsl_for_lens(agent, color_lens);
        let alpha = (0.50 + energy_ratio * 0.45) * (0.60 + agent.spawn_fade.clamp(0.0, 1.0) * 0.40);
        let speed = (agent.dx * agent.dx + agent.dy * agent.dy).sqrt();
        let angle = if speed > 0.0001 {
            agent.dy.atan2(agent.dx)
        } else {
            0.0
        };
        let is_predator = agent.genes.is_predator >= PREDATOR_TRAIT_THRESHOLD;
        let rx = radius
            * (1.18
                + agent.genes.aggression.clamp(0.0, 1.0) * 0.4
                + if is_predator { 0.18 } else { 0.0 });
        let ry = radius * (0.74 + energy_ratio * 0.22);
        let ax = (agent.x + agent.dx * dt_interp).clamp(0.0, f64::from(viewport.world_width));
        let ay = (agent.y + agent.dy * dt_interp).clamp(0.0, f64::from(viewport.world_height));

        ctx.save();
        let _ = ctx.translate(ax, ay);
        let _ = ctx.rotate(angle);

        if trail_persistence > 0.05 && speed > 0.35 {
            let tail_scale = f64::from(trail_persistence.clamp(0.0, 0.95));
            let tail_rx = rx * (1.1 + (speed * 0.35).min(1.6)) * tail_scale;
            ctx.set_fill_style_str(&format!(
                "hsla({hue:.1}, {sat:.0}%, {light:.1}%, {:.3})",
                alpha * 0.22 * tail_scale
            ));
            ctx.begin_path();
            let _ = ctx.ellipse(
                -tail_rx * 0.65,
                0.0,
                tail_rx,
                ry * 0.45,
                0.0,
                0.0,
                std::f64::consts::TAU,
            );
            ctx.fill();
        }

        ctx.set_fill_style_str(&format!(
            "hsla({hue:.1}, {sat:.0}%, {light:.1}%, {:.3})",
            alpha * 0.72
        ));
        ctx.begin_path();
        let _ = ctx.ellipse(0.0, 0.0, rx, ry, 0.0, 0.0, std::f64::consts::TAU);
        ctx.fill();

        ctx.set_stroke_style_str(&format!(
            "hsla({hue:.1}, {sat:.0}%, {:.1}%, {:.3})",
            (light + 16.0).min(90.0),
            alpha * 0.85
        ));
        ctx.set_line_width(1.1);
        ctx.stroke();

        ctx.set_fill_style_str(&format!(
            "hsla({hue:.1}, {sat:.0}%, {:.1}%, {:.3})",
            (light + 22.0).min(95.0),
            alpha
        ));
        ctx.begin_path();
        let _ = ctx.arc(
            rx * 0.24,
            0.0,
            (radius * 0.28).max(0.9),
            0.0,
            std::f64::consts::TAU,
        );
        ctx.fill();

        ctx.restore();
    }

    fn draw_pulse(&self, pulse: &crate::ecs::VisualPulse, scale: f32) {
        let ctx = &self.ctx;
        let progress = (pulse.age / pulse.max_age.max(0.05)).clamp(0.0, 1.0);
        let fade = (1.0 - progress) * (1.0 - progress);
        let radius = f64::from(pulse.radius * (0.4 + progress * 1.1));
        let stroke = match pulse.kind {
            1 => format!("rgba(255, 108, 64, {:.3})", fade * 0.72),
            2 => format!("rgba(108, 245, 158, {:.3})", fade * 0.65),
            _ => format!("hsla({:.1}, 84%, 72%, {:.3})", pulse.hue, fade * 0.68),
        };
        ctx.set_stroke_style_str(&stroke);
        ctx.set_line_width(1.4 / f64::from(scale.max(0.25)));
        ctx.begin_path();
        let _ = ctx.arc(
            f64::from(pulse.x),
            f64::from(pulse.y),
            radius,
            0.0,
            std::f64::consts::TAU,
        );
        ctx.stroke();
    }

    fn draw_selection_ring(&self, marker: SelectionMarker, scale: f32) {
        let ctx = &self.ctx;
        let radius = f64::from((marker.radius * 2.2).max(15.0));
        ctx.set_stroke_style_str("rgba(88, 216, 232, 0.88)");
        ctx.set_line_width(1.6 / f64::from(scale.max(0.25)));
        ctx.begin_path();
        let _ = ctx.arc(
            f64::from(marker.x),
            f64::from(marker.y),
            radius,
            0.0,
            std::f64::consts::TAU,
        );
        ctx.stroke();
    }
}
