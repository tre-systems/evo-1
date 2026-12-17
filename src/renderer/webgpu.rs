use crate::render_data::{
    pack_ecs_agent_instances, pack_ecs_resource_instances, pack_pulse_instances,
    pack_selection_instance, ColorLens, SelectionMarker, ViewportTransform,
};
use crate::simulation::Simulation;
use js_sys::Float32Array;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;

const ORGANISMS_WGSL: &str = include_str!("organisms.wgsl");

#[wasm_bindgen(module = "/src/renderer/webgpu_bridge.js")]
extern "C" {
    #[wasm_bindgen(js_name = createWebGpuRenderer, catch)]
    fn create_webgpu_renderer(
        canvas_id: &str,
        shader_source: &str,
    ) -> Result<js_sys::Promise, JsValue>;

    #[wasm_bindgen(js_name = renderWebGpu, catch)]
    #[allow(clippy::too_many_arguments)]
    fn render_webgpu(
        renderer: &JsValue,
        agents: &Float32Array,
        agent_count: u32,
        resources: &Float32Array,
        resource_count: u32,
        pulses: &Float32Array,
        pulse_count: u32,
        upload_instances: bool,
        selection: &Float32Array,
        has_selection: bool,
        world_width: f32,
        world_height: f32,
        scale: f32,
        center_world_x: f32,
        center_world_y: f32,
        time: f32,
        color_mode: f32,
        trail_persistence: f32,
        bloom_strength: f32,
        interp_alpha: f32,
        clear_trails: bool,
    ) -> Result<(), JsValue>;
}

pub struct WebGpuBackend {
    renderer: JsValue,
    agent_buffer: Vec<f32>,
    resource_buffer: Vec<f32>,
    pulse_buffer: Vec<f32>,
    selection_buffer: Vec<f32>,
    last_step: u64,
    last_counts: (usize, usize, usize),
    cached_agent_count: u32,
    cached_resource_count: u32,
    cached_pulse_count: u32,
}

impl WebGpuBackend {
    pub async fn create(canvas_id: &str) -> Result<Self, String> {
        let promise = create_webgpu_renderer(canvas_id, ORGANISMS_WGSL)
            .map_err(|err| format_js_error(&err))?;
        let renderer = JsFuture::from(promise)
            .await
            .map_err(|err| format_js_error(&err))?;
        Ok(Self {
            renderer,
            agent_buffer: Vec::new(),
            resource_buffer: Vec::new(),
            pulse_buffer: Vec::new(),
            selection_buffer: vec![0.0; crate::render_data::INSTANCE_FLOATS],
            last_step: u64::MAX,
            last_counts: (usize::MAX, usize::MAX, usize::MAX),
            cached_agent_count: 0,
            cached_resource_count: 0,
            cached_pulse_count: 0,
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render(
        &mut self,
        simulation: &Simulation,
        viewport: ViewportTransform,
        time: f32,
        color_lens: ColorLens,
        trail_persistence: f32,
        bloom_strength: f32,
        interp_alpha: f32,
        clear_trails: bool,
        selection: Option<SelectionMarker>,
    ) {
        let step = simulation.step();
        let pulses = simulation.get_visual_pulses();
        let current_counts = (
            simulation.agent_count(),
            simulation.resource_count(),
            pulses.len(),
        );
        let upload_instances =
            clear_trails || step != self.last_step || current_counts != self.last_counts;

        if upload_instances {
            let ecs_world = simulation.ecs_world();
            self.cached_agent_count = pack_ecs_agent_instances(ecs_world, &mut self.agent_buffer);
            self.cached_resource_count =
                pack_ecs_resource_instances(ecs_world, &mut self.resource_buffer);
            pack_pulse_instances(pulses, &mut self.pulse_buffer);
            self.cached_pulse_count = pulses.len() as u32;
            self.last_step = step;
            self.last_counts = current_counts;
        }

        let has_selection = if let Some(marker) = selection {
            pack_selection_instance(marker, &mut self.selection_buffer);
            true
        } else {
            false
        };

        let agents_array = unsafe { Float32Array::view(&self.agent_buffer) };
        let resources_array = unsafe { Float32Array::view(&self.resource_buffer) };
        let pulses_array = unsafe { Float32Array::view(&self.pulse_buffer) };
        let selection_array = unsafe { Float32Array::view(&self.selection_buffer) };

        if let Err(error) = render_webgpu(
            &self.renderer,
            &agents_array,
            self.cached_agent_count,
            &resources_array,
            self.cached_resource_count,
            &pulses_array,
            self.cached_pulse_count,
            upload_instances,
            &selection_array,
            has_selection,
            viewport.world_width,
            viewport.world_height,
            viewport.scale,
            viewport.center_world_x,
            viewport.center_world_y,
            time,
            color_lens.as_f32(),
            trail_persistence,
            bloom_strength,
            interp_alpha,
            clear_trails,
        ) {
            web_sys::console::error_1(&format!("WebGPU render failed: {:?}", error).into());
        }
    }
}

pub(crate) fn format_js_error(error: &JsValue) -> String {
    let raw = if let Some(msg) = error.as_string() {
        msg
    } else {
        js_sys::Reflect::get(error, &"message".into())
            .ok()
            .and_then(|value| value.as_string())
            .unwrap_or_else(|| format!("{error:?}"))
    };
    raw.lines()
        .next()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .unwrap_or("WebGPU unavailable")
        .to_string()
}
