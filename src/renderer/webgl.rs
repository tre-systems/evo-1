use crate::ecs::PREDATOR_TRAIT_THRESHOLD;
use crate::render_data::{
    agent_hsl_for_lens, hsl_to_rgb, ColorLens, SelectionMarker, ViewportTransform,
};
use crate::simulation::Simulation;
use wasm_bindgen::JsCast;
use web_sys::{
    HtmlCanvasElement, WebGlBuffer, WebGlProgram, WebGlRenderingContext, WebGlShader,
    WebGlUniformLocation,
};

const VERTEX_SHADER: &str = r#"
attribute vec2 a_position;
varying vec2 v_position;

uniform vec2 u_canvas_size;
uniform float u_scale;
uniform vec2 u_center_world;
uniform vec2 u_position;
uniform vec2 u_direction;
uniform vec2 u_shape_scale;
uniform float u_size;

void main() {
    vec2 tangent = vec2(-u_direction.y, u_direction.x);
    vec2 local_offset =
        u_direction * (a_position.x * u_shape_scale.x * u_size) +
        tangent * (a_position.y * u_shape_scale.y * u_size);
    vec2 world_pos = u_position + local_offset;
    vec2 canvas_pos = u_canvas_size * 0.5 + (world_pos - u_center_world) * u_scale;
    vec2 clip = (canvas_pos / u_canvas_size) * 2.0 - 1.0;
    gl_Position = vec4(clip.x, -clip.y, 0.0, 1.0);
    v_position = a_position;
}
"#;

const FRAGMENT_SHADER: &str = r#"
precision mediump float;
varying vec2 v_position;

uniform vec3 u_color;
uniform float u_time;
uniform float u_alpha;
uniform float u_mode; // 0.0 = agent cell, 1.0 = resource mote, 2.0 = flat frame/border

void main() {
    if (u_mode > 1.5) {
        gl_FragColor = vec4(u_color, u_alpha);
        return;
    }

    float dist = length(v_position);
    if (u_mode > 0.5) {
        float halo = pow(max(0.0, 1.0 - dist), 1.9) * 0.45;
        float core = (1.0 - smoothstep(0.0, 0.45, dist)) * 0.42;
        gl_FragColor = vec4(u_color, (halo + core) * u_alpha);
        return;
    }

    float membrane = pow(1.0 - smoothstep(0.80, 0.98, dist), 1.4);
    float cell_wall = pow(1.0 - smoothstep(0.68, 0.88, dist), 1.7) * 0.65;
    float nucleus = pow(1.0 - smoothstep(0.0, 0.30, dist), 2.4);
    float cytoplasm = pow(1.0 - smoothstep(0.16, 0.65, dist), 1.5) * 0.45;
    float breath = 0.93 + 0.07 * sin(u_time * 2.0);

    vec3 cell_color = u_color * breath;
    vec3 membrane_color = mix(cell_color, vec3(1.0), 0.34);
    vec3 nucleus_color = mix(cell_color, vec3(1.0), 0.28);

    vec3 final_color = nucleus_color * nucleus * 0.88
        + cell_color * cytoplasm * 0.72
        + membrane_color * cell_wall * 0.75
        + membrane_color * membrane * 0.92;

    float alpha = (membrane * 0.78 + cell_wall * 0.58 + cytoplasm * 0.44 + nucleus * 0.88) * u_alpha;
    gl_FragColor = vec4(final_color, min(alpha, 0.94));
}
"#;

const CIRCLE_SEGMENTS: i32 = 16;

pub struct WebGlBackend {
    gl: WebGlRenderingContext,
    program: WebGlProgram,
    vertex_buffer: WebGlBuffer,
    frame_buffer: WebGlBuffer,
    a_position: u32,
    u_canvas_size: Option<WebGlUniformLocation>,
    u_scale: Option<WebGlUniformLocation>,
    u_center_world: Option<WebGlUniformLocation>,
    u_position: Option<WebGlUniformLocation>,
    u_direction: Option<WebGlUniformLocation>,
    u_shape_scale: Option<WebGlUniformLocation>,
    u_size: Option<WebGlUniformLocation>,
    u_color: Option<WebGlUniformLocation>,
    u_time: Option<WebGlUniformLocation>,
    u_alpha: Option<WebGlUniformLocation>,
    u_mode: Option<WebGlUniformLocation>,
}

impl WebGlBackend {
    pub fn create(canvas: &HtmlCanvasElement) -> Result<Self, String> {
        let context = canvas
            .get_context("webgl")
            .map_err(|_| "WebGL context creation threw an error".to_string())?
            .ok_or_else(|| "WebGL context unavailable in this browser".to_string())?;
        let gl = context
            .dyn_into::<WebGlRenderingContext>()
            .map_err(|_| "Canvas webgl context has unexpected type".to_string())?;

        gl.enable(WebGlRenderingContext::BLEND);
        gl.blend_func(
            WebGlRenderingContext::SRC_ALPHA,
            WebGlRenderingContext::ONE_MINUS_SRC_ALPHA,
        );

        let vertex_shader = compile_shader(
            &gl,
            WebGlRenderingContext::VERTEX_SHADER,
            VERTEX_SHADER,
            "vertex",
        )?;
        let fragment_shader = compile_shader(
            &gl,
            WebGlRenderingContext::FRAGMENT_SHADER,
            FRAGMENT_SHADER,
            "fragment",
        )?;

        let program = gl
            .create_program()
            .ok_or_else(|| "Failed to allocate WebGL shader program".to_string())?;
        gl.attach_shader(&program, &vertex_shader);
        gl.attach_shader(&program, &fragment_shader);
        gl.link_program(&program);
        check_program(&gl, &program)?;

        let vertex_buffer = create_circle_buffer(&gl)?;
        let frame_buffer = gl
            .create_buffer()
            .ok_or_else(|| "Failed to create WebGL frame buffer".to_string())?;

        let a_position = gl.get_attrib_location(&program, "a_position").max(0) as u32;

        Ok(Self {
            u_canvas_size: gl.get_uniform_location(&program, "u_canvas_size"),
            u_scale: gl.get_uniform_location(&program, "u_scale"),
            u_center_world: gl.get_uniform_location(&program, "u_center_world"),
            u_position: gl.get_uniform_location(&program, "u_position"),
            u_direction: gl.get_uniform_location(&program, "u_direction"),
            u_shape_scale: gl.get_uniform_location(&program, "u_shape_scale"),
            u_size: gl.get_uniform_location(&program, "u_size"),
            u_color: gl.get_uniform_location(&program, "u_color"),
            u_time: gl.get_uniform_location(&program, "u_time"),
            u_alpha: gl.get_uniform_location(&program, "u_alpha"),
            u_mode: gl.get_uniform_location(&program, "u_mode"),
            gl,
            program,
            vertex_buffer,
            frame_buffer,
            a_position,
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render(
        &self,
        simulation: &Simulation,
        viewport: ViewportTransform,
        time: f32,
        color_lens: ColorLens,
        trail_persistence: f32,
        interp_alpha: f32,
        selection: Option<SelectionMarker>,
    ) {
        let gl = &self.gl;
        gl.viewport(
            0,
            0,
            viewport.canvas_width as i32,
            viewport.canvas_height as i32,
        );
        gl.clear_color(0.009, 0.015, 0.032, 1.0);
        gl.clear(WebGlRenderingContext::COLOR_BUFFER_BIT);

        gl.use_program(Some(&self.program));
        if let Some(loc) = &self.u_canvas_size {
            gl.uniform2f(Some(loc), viewport.canvas_width, viewport.canvas_height);
        }
        if let Some(loc) = &self.u_scale {
            gl.uniform1f(Some(loc), viewport.scale);
        }
        if let Some(loc) = &self.u_center_world {
            gl.uniform2f(Some(loc), viewport.center_world_x, viewport.center_world_y);
        }
        if let Some(loc) = &self.u_time {
            gl.uniform1f(Some(loc), time);
        }

        self.draw_field_frame(viewport);

        gl.bind_buffer(
            WebGlRenderingContext::ARRAY_BUFFER,
            Some(&self.vertex_buffer),
        );
        gl.enable_vertex_attrib_array(self.a_position);
        gl.vertex_attrib_pointer_with_i32(
            self.a_position,
            2,
            WebGlRenderingContext::FLOAT,
            false,
            8,
            0,
        );

        if let Some(loc) = &self.u_mode {
            gl.uniform1f(Some(loc), 1.0);
        }
        let resources = simulation.get_resources();
        for resource in &resources {
            let energy_ratio = if resource.max_energy > 0.0 {
                (resource.energy / resource.max_energy).clamp(0.0, 1.0) as f32
            } else {
                0.0
            };
            let depletion = (1.0 - resource.deplete_fade as f32).max(0.20);
            let size = (resource.size as f32 * 1.45 * depletion).max(1.4);
            let (r, g, b) = hsl_to_rgb(94.0 + energy_ratio * 44.0, 58.0, 56.0);

            self.draw_disc(
                resource.x as f32,
                resource.y as f32,
                (1.0, 0.0),
                (1.0, 1.0),
                size,
                (r, g, b),
                0.55 * depletion,
            );
        }

        if let Some(loc) = &self.u_mode {
            gl.uniform1f(Some(loc), 0.0);
        }
        let agents = simulation.get_agents();
        let dt_interp = interp_alpha.clamp(0.0, 1.0) * 0.16667;
        for agent in &agents {
            let energy_ratio = if agent.max_energy > 0.0 {
                (agent.energy / agent.max_energy).clamp(0.0, 1.0) as f32
            } else {
                0.0
            };
            let size = (agent.genes.size as f32 * 9.5 * energy_ratio.max(0.22)).max(2.2);
            let speed = ((agent.dx * agent.dx + agent.dy * agent.dy).sqrt()) as f32;
            let direction = if speed > 0.0001 {
                (agent.dx as f32 / speed, agent.dy as f32 / speed)
            } else {
                (1.0, 0.0)
            };
            let ax =
                (agent.x as f32 + agent.dx as f32 * dt_interp).clamp(0.0, viewport.world_width);
            let ay =
                (agent.y as f32 + agent.dy as f32 * dt_interp).clamp(0.0, viewport.world_height);
            let is_predator = agent.genes.is_predator >= PREDATOR_TRAIT_THRESHOLD;
            let length_scale = 1.24
                + agent.genes.aggression.clamp(0.0, 1.0) as f32 * 0.42
                + if is_predator { 0.22 } else { 0.0 };
            let width_scale = 0.72 + energy_ratio * 0.24 - if is_predator { 0.08 } else { 0.0 };

            let (hue, sat, light) = agent_hsl_for_lens(agent, color_lens);
            let (r, g, b) = hsl_to_rgb(hue, sat, light);
            let alpha = (0.56 + energy_ratio * 0.40) * (0.58 + agent.spawn_fade as f32 * 0.42);

            if trail_persistence > 0.05 && speed > 0.35 {
                let tail_scale = trail_persistence.clamp(0.0, 0.95);
                let tail_len = (1.75 + (speed * 0.5).min(2.6)) * tail_scale;
                let tail_offset = size * tail_len * 0.56;
                self.draw_disc(
                    ax - direction.0 * tail_offset,
                    ay - direction.1 * tail_offset,
                    direction,
                    (tail_len, width_scale * 0.48),
                    size,
                    (r, g, b),
                    alpha * 0.24 * tail_scale,
                );
            }

            // Soft outer bioluminescent bloom aura
            self.draw_disc(
                ax,
                ay,
                direction,
                (length_scale * 1.38, width_scale * 1.48),
                size,
                (r, g, b),
                alpha * (0.14 + energy_ratio * 0.14),
            );

            self.draw_disc(
                ax,
                ay,
                direction,
                (length_scale, width_scale),
                size,
                (r, g, b),
                alpha,
            );
        }

        for pulse in simulation.get_visual_pulses() {
            let progress = (pulse.age / pulse.max_age.max(0.05)).clamp(0.0, 1.0);
            let fade = (1.0 - progress) * (1.0 - progress);
            let radius = pulse.radius * (0.4 + progress * 1.1);
            let color = match pulse.kind {
                1 => (1.0, 0.40, 0.22),
                2 => (0.42, 0.96, 0.62),
                _ => hsl_to_rgb(pulse.hue, 80.0, 72.0),
            };
            self.draw_ring(pulse.x, pulse.y, radius, color, fade * 0.65);
        }

        if let Some(marker) = selection {
            let pulse = 1.0 + 0.08 * (time * 4.2).sin();
            let radius = (marker.radius * 2.2).max(15.0) * pulse;
            self.draw_ring(marker.x, marker.y, radius, (0.35, 0.88, 0.96), 0.88);
        }
    }

    fn draw_ring(&self, cx: f32, cy: f32, radius: f32, color: (f32, f32, f32), alpha: f32) {
        let gl = &self.gl;
        let mut ring = Vec::with_capacity((CIRCLE_SEGMENTS as usize) * 2);
        for i in 0..CIRCLE_SEGMENTS {
            let angle = (i as f32) * std::f32::consts::TAU / (CIRCLE_SEGMENTS as f32);
            ring.push(cx + angle.cos() * radius);
            ring.push(cy + angle.sin() * radius);
        }

        if let Some(loc) = &self.u_mode {
            gl.uniform1f(Some(loc), 2.0);
        }
        if let Some(loc) = &self.u_position {
            gl.uniform2f(Some(loc), 0.0, 0.0);
        }
        if let Some(loc) = &self.u_direction {
            gl.uniform2f(Some(loc), 1.0, 0.0);
        }
        if let Some(loc) = &self.u_shape_scale {
            gl.uniform2f(Some(loc), 1.0, 1.0);
        }
        if let Some(loc) = &self.u_size {
            gl.uniform1f(Some(loc), 1.0);
        }

        gl.bind_buffer(
            WebGlRenderingContext::ARRAY_BUFFER,
            Some(&self.frame_buffer),
        );
        unsafe {
            let view = js_sys::Float32Array::view(&ring);
            gl.buffer_data_with_array_buffer_view(
                WebGlRenderingContext::ARRAY_BUFFER,
                &view,
                WebGlRenderingContext::DYNAMIC_DRAW,
            );
        }
        gl.enable_vertex_attrib_array(self.a_position);
        gl.vertex_attrib_pointer_with_i32(
            self.a_position,
            2,
            WebGlRenderingContext::FLOAT,
            false,
            8,
            0,
        );
        if let Some(loc) = &self.u_color {
            gl.uniform3f(Some(loc), color.0, color.1, color.2);
        }
        if let Some(loc) = &self.u_alpha {
            gl.uniform1f(Some(loc), alpha);
        }
        gl.draw_arrays(WebGlRenderingContext::LINE_LOOP, 0, CIRCLE_SEGMENTS);
    }

    fn draw_field_frame(&self, viewport: ViewportTransform) {
        let gl = &self.gl;
        let w = viewport.world_width;
        let h = viewport.world_height;

        if let Some(loc) = &self.u_mode {
            gl.uniform1f(Some(loc), 2.0);
        }
        if let Some(loc) = &self.u_position {
            gl.uniform2f(Some(loc), 0.0, 0.0);
        }
        if let Some(loc) = &self.u_direction {
            gl.uniform2f(Some(loc), 1.0, 0.0);
        }
        if let Some(loc) = &self.u_shape_scale {
            gl.uniform2f(Some(loc), 1.0, 1.0);
        }
        if let Some(loc) = &self.u_size {
            gl.uniform1f(Some(loc), 1.0);
        }

        let backdrop = [0.0, 0.0, w, 0.0, 0.0, h, 0.0, h, w, 0.0, w, h];
        gl.bind_buffer(
            WebGlRenderingContext::ARRAY_BUFFER,
            Some(&self.frame_buffer),
        );
        unsafe {
            let view = js_sys::Float32Array::view(&backdrop);
            gl.buffer_data_with_array_buffer_view(
                WebGlRenderingContext::ARRAY_BUFFER,
                &view,
                WebGlRenderingContext::DYNAMIC_DRAW,
            );
        }
        gl.enable_vertex_attrib_array(self.a_position);
        gl.vertex_attrib_pointer_with_i32(
            self.a_position,
            2,
            WebGlRenderingContext::FLOAT,
            false,
            8,
            0,
        );
        if let Some(loc) = &self.u_color {
            gl.uniform3f(Some(loc), 0.024, 0.047, 0.094);
        }
        if let Some(loc) = &self.u_alpha {
            gl.uniform1f(Some(loc), 1.0);
        }
        gl.draw_arrays(WebGlRenderingContext::TRIANGLES, 0, 6);

        let border = [0.0, 0.0, w, 0.0, w, h, 0.0, h];
        unsafe {
            let view = js_sys::Float32Array::view(&border);
            gl.buffer_data_with_array_buffer_view(
                WebGlRenderingContext::ARRAY_BUFFER,
                &view,
                WebGlRenderingContext::DYNAMIC_DRAW,
            );
        }
        if let Some(loc) = &self.u_color {
            gl.uniform3f(Some(loc), 0.34, 0.85, 0.91);
        }
        if let Some(loc) = &self.u_alpha {
            gl.uniform1f(Some(loc), 0.42);
        }
        gl.draw_arrays(WebGlRenderingContext::LINE_LOOP, 0, 4);
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_disc(
        &self,
        x: f32,
        y: f32,
        direction: (f32, f32),
        shape_scale: (f32, f32),
        size: f32,
        color: (f32, f32, f32),
        alpha: f32,
    ) {
        let gl = &self.gl;
        if let Some(loc) = &self.u_position {
            gl.uniform2f(Some(loc), x, y);
        }
        if let Some(loc) = &self.u_direction {
            gl.uniform2f(Some(loc), direction.0, direction.1);
        }
        if let Some(loc) = &self.u_shape_scale {
            gl.uniform2f(Some(loc), shape_scale.0, shape_scale.1);
        }
        if let Some(loc) = &self.u_size {
            gl.uniform1f(Some(loc), size);
        }
        if let Some(loc) = &self.u_color {
            gl.uniform3f(Some(loc), color.0, color.1, color.2);
        }
        if let Some(loc) = &self.u_alpha {
            gl.uniform1f(Some(loc), alpha);
        }
        gl.draw_arrays(WebGlRenderingContext::TRIANGLES, 0, CIRCLE_SEGMENTS * 3);
    }
}

fn create_circle_buffer(gl: &WebGlRenderingContext) -> Result<WebGlBuffer, String> {
    let buffer = gl
        .create_buffer()
        .ok_or_else(|| "Failed to create WebGL vertex buffer".to_string())?;
    gl.bind_buffer(WebGlRenderingContext::ARRAY_BUFFER, Some(&buffer));

    let mut vertices = Vec::with_capacity((CIRCLE_SEGMENTS as usize) * 6);
    for i in 0..CIRCLE_SEGMENTS {
        let angle1 = (i as f32) * std::f32::consts::TAU / (CIRCLE_SEGMENTS as f32);
        let angle2 = ((i + 1) as f32) * std::f32::consts::TAU / (CIRCLE_SEGMENTS as f32);
        vertices.extend_from_slice(&[
            0.0,
            0.0,
            angle1.cos(),
            angle1.sin(),
            angle2.cos(),
            angle2.sin(),
        ]);
    }

    unsafe {
        let array = js_sys::Float32Array::view(&vertices);
        gl.buffer_data_with_array_buffer_view(
            WebGlRenderingContext::ARRAY_BUFFER,
            &array,
            WebGlRenderingContext::STATIC_DRAW,
        );
    }

    Ok(buffer)
}

fn compile_shader(
    gl: &WebGlRenderingContext,
    shader_type: u32,
    source: &str,
    label: &str,
) -> Result<WebGlShader, String> {
    let shader = gl
        .create_shader(shader_type)
        .ok_or_else(|| format!("Failed to create {label} shader"))?;
    gl.shader_source(&shader, source);
    gl.compile_shader(&shader);

    if gl
        .get_shader_parameter(&shader, WebGlRenderingContext::COMPILE_STATUS)
        .as_bool()
        .unwrap_or(false)
    {
        Ok(shader)
    } else {
        let info = gl
            .get_shader_info_log(&shader)
            .unwrap_or_else(|| "unknown error".to_string());
        Err(format!("{label} shader compile failed: {info}"))
    }
}

fn check_program(gl: &WebGlRenderingContext, program: &WebGlProgram) -> Result<(), String> {
    if gl
        .get_program_parameter(program, WebGlRenderingContext::LINK_STATUS)
        .as_bool()
        .unwrap_or(false)
    {
        Ok(())
    } else {
        let info = gl
            .get_program_info_log(program)
            .unwrap_or_else(|| "unknown error".to_string());
        Err(format!("WebGL program link failed: {info}"))
    }
}
