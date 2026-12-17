use crate::render_data::{ColorLens, RenderCamera, SelectionMarker, ViewportTransform};
use crate::simulation::Simulation;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::HtmlCanvasElement;

mod canvas2d;
mod webgl;
mod webgpu;

enum RendererBackend {
    WebGpu(webgpu::WebGpuBackend),
    WebGl(webgl::WebGlBackend),
    Canvas2d(canvas2d::Canvas2dBackend),
}

/// Browser renderer selecting WebGPU first and degrading cleanly to WebGL or Canvas2D.
pub struct WebRenderer {
    canvas: HtmlCanvasElement,
    backend: RendererBackend,
    detail: String,
    start_time: f64,
    camera: RenderCamera,
    cover_viewport: bool,
    color_lens: ColorLens,
    trail_persistence: f32,
    bloom_strength: f32,
    clear_trails_next: bool,
    selected_agent: Option<u64>,
}

impl WebRenderer {
    /// Initializes WebGPU when available, falling back to WebGL or Canvas2D with diagnostic detail.
    pub async fn new(canvas_id: &str) -> Result<Self, JsValue> {
        let canvas = Self::canvas_by_id(canvas_id)?;

        match webgpu::WebGpuBackend::create(canvas_id).await {
            Ok(backend) => {
                web_sys::console::log_1(&"Using WebGPU rendering".into());
                Ok(Self {
                    canvas,
                    backend: RendererBackend::WebGpu(backend),
                    detail: "Hardware WebGPU HDR + bloom pipeline".to_string(),
                    start_time: 0.0,
                    camera: RenderCamera::default(),
                    cover_viewport: true,
                    color_lens: ColorLens::Lineage,
                    trail_persistence: 0.88,
                    bloom_strength: 0.44,
                    clear_trails_next: true,
                    selected_agent: None,
                })
            }
            Err(webgpu_reason) => {
                web_sys::console::warn_1(
                    &format!(
                        "WebGPU unavailable ({webgpu_reason}); trying WebGL/Canvas2D fallback"
                    )
                    .into(),
                );
                Self::new_fallback_from_canvas(canvas, Some(webgpu_reason))
            }
        }
    }

    /// Synchronous fallback constructor selecting WebGL first, then Canvas2D.
    pub fn new_fallback(canvas_id: &str) -> Result<Self, JsValue> {
        let canvas = Self::canvas_by_id(canvas_id)?;
        Self::new_fallback_from_canvas(canvas, None)
    }

    fn canvas_by_id(canvas_id: &str) -> Result<HtmlCanvasElement, JsValue> {
        let window = web_sys::window().ok_or("No browser window available")?;
        let document = window.document().ok_or("No document available")?;
        document
            .get_element_by_id(canvas_id)
            .and_then(|el| el.dyn_into::<HtmlCanvasElement>().ok())
            .ok_or_else(|| JsValue::from_str(&format!("Canvas '{canvas_id}' was not found")))
    }

    fn new_fallback_from_canvas(
        canvas: HtmlCanvasElement,
        webgpu_reason: Option<String>,
    ) -> Result<Self, JsValue> {
        match webgl::WebGlBackend::create(&canvas) {
            Ok(backend) => {
                web_sys::console::log_1(&"Using WebGL rendering".into());
                let detail = match webgpu_reason {
                    Some(reason) => format!("WebGL fallback ({reason})"),
                    None => "WebGL shader pipeline".to_string(),
                };
                Ok(Self {
                    canvas,
                    backend: RendererBackend::WebGl(backend),
                    detail,
                    start_time: 0.0,
                    camera: RenderCamera::default(),
                    cover_viewport: true,
                    color_lens: ColorLens::Lineage,
                    trail_persistence: 0.88,
                    bloom_strength: 0.44,
                    clear_trails_next: true,
                    selected_agent: None,
                })
            }
            Err(webgl_reason) => {
                web_sys::console::warn_1(
                    &format!("WebGL unavailable ({webgl_reason}); falling back to Canvas2D").into(),
                );
                let backend = canvas2d::Canvas2dBackend::create(&canvas)
                    .map_err(|err| JsValue::from_str(&err))?;
                web_sys::console::log_1(&"Using Canvas2D rendering".into());
                let detail = match webgpu_reason {
                    Some(reason) => format!("Canvas2D fallback ({reason}; {webgl_reason})"),
                    None => format!("Canvas2D fallback ({webgl_reason})"),
                };
                Ok(Self {
                    canvas,
                    backend: RendererBackend::Canvas2d(backend),
                    detail,
                    start_time: 0.0,
                    camera: RenderCamera::default(),
                    cover_viewport: true,
                    color_lens: ColorLens::Lineage,
                    trail_persistence: 0.88,
                    bloom_strength: 0.44,
                    clear_trails_next: true,
                    selected_agent: None,
                })
            }
        }
    }

    pub fn set_camera(&mut self, zoom: f32, pan_x: f32, pan_y: f32) {
        self.camera = RenderCamera { zoom, pan_x, pan_y }.clamped();
    }

    pub fn camera(&self) -> RenderCamera {
        self.camera
    }

    pub fn set_cover_viewport(&mut self, cover: bool) {
        if self.cover_viewport != cover {
            self.cover_viewport = cover;
            self.clear_trails_next = true;
        }
    }

    pub fn cover_viewport(&self) -> bool {
        self.cover_viewport
    }

    pub fn set_color_mode(&mut self, mode: u32) {
        self.color_lens = ColorLens::from_u32(mode);
        self.clear_trails_next = true;
    }

    pub fn set_trail_persistence(&mut self, persistence: f32) {
        let next = if persistence.is_finite() {
            persistence.clamp(0.0, 0.95)
        } else {
            0.0
        };
        if (next - self.trail_persistence).abs() > 0.01 && next <= 0.01 {
            self.clear_trails_next = true;
        }
        self.trail_persistence = next;
    }

    pub fn set_bloom_strength(&mut self, strength: f32) {
        self.bloom_strength = if strength.is_finite() {
            strength.clamp(0.0, 1.2)
        } else {
            0.44
        };
    }

    pub fn clear_trails(&mut self) {
        self.clear_trails_next = true;
    }

    pub fn set_selected_agent(&mut self, id: Option<u64>) {
        self.selected_agent = id;
    }

    pub fn selected_agent(&self) -> Option<u64> {
        self.selected_agent
    }

    pub fn render(&mut self, simulation: &Simulation) {
        self.render_with_interp(simulation, 0.0);
    }

    pub fn render_with_interp(&mut self, simulation: &Simulation, interp_alpha: f32) {
        let current_time = js_sys::Date::now() / 1000.0;
        if self.start_time == 0.0 {
            self.start_time = current_time;
        }
        let time = (current_time - self.start_time) as f32;

        let config = simulation.get_config();
        let viewport = ViewportTransform::with_framing(
            config.width as f32,
            config.height as f32,
            self.canvas.width() as f32,
            self.canvas.height() as f32,
            self.camera,
            self.cover_viewport,
        );

        let selection = self.selected_agent.and_then(|id| {
            let inspected = simulation.inspect_agent(id);
            if inspected.is_none() {
                self.selected_agent = None;
            }
            inspected.map(|agent| SelectionMarker {
                x: agent.x as f32,
                y: agent.y as f32,
                radius: agent.visual_radius as f32,
            })
        });

        let clear_trails = self.clear_trails_next;
        self.clear_trails_next = false;

        match &mut self.backend {
            RendererBackend::WebGpu(backend) => {
                backend.render(
                    simulation,
                    viewport,
                    time,
                    self.color_lens,
                    self.trail_persistence,
                    self.bloom_strength,
                    interp_alpha,
                    clear_trails,
                    selection,
                );
            }
            RendererBackend::WebGl(backend) => {
                backend.render(
                    simulation,
                    viewport,
                    time,
                    self.color_lens,
                    self.trail_persistence,
                    interp_alpha,
                    selection,
                );
            }
            RendererBackend::Canvas2d(backend) => {
                backend.render(
                    simulation,
                    viewport,
                    self.color_lens,
                    self.trail_persistence,
                    interp_alpha,
                    selection,
                );
            }
        }
    }

    pub fn get_rendering_mode(&self) -> String {
        match &self.backend {
            RendererBackend::WebGpu(_) => "WebGPU".to_string(),
            RendererBackend::WebGl(_) => "WebGL".to_string(),
            RendererBackend::Canvas2d(_) => "Canvas2D".to_string(),
        }
    }

    pub fn get_rendering_detail(&self) -> String {
        self.detail.clone()
    }
}
