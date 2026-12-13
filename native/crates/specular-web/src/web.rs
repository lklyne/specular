//! The browser half: [`WebViewer`], what the web page calls. It owns the
//! canvas element's GPU surface and the compositor, turns DOM input into
//! the viewer's, and draws a frame when one is asked for and something
//! changed.
//!
//! WebGPU is used where the browser has it and WebGL2 everywhere else.

mod chrome;
mod comments;
mod files;
mod input;
mod live;
mod local;
mod pages;

use std::collections::HashMap;
use std::sync::Arc;

use glam::Vec2;
use js_sys::Uint8Array;
use specular_compositor::{Compositor, DotGrid, FrameView};
use specular_core::{FrameEvent, FrameLayer, PageEvent, PageFrame};
use specular_scene::{ColumnMeasure, ImageId, ViewCache};
use wasm_bindgen::prelude::*;
use web_sys::HtmlCanvasElement;
use web_time::Instant;

use specular_doc::EntityId;

use self::input::on_a_mac;
use crate::Access;
use crate::viewer::{Mode, Upload, Viewer};

/// The GPU the canvas element draws with.
#[derive(Debug)]
struct Gpu {
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    compositor: Compositor,
}

/// A published canvas in a `<canvas>` element. See the module docs.
#[wasm_bindgen]
#[derive(Debug)]
pub struct WebViewer {
    viewer: Viewer,
    gpu: Gpu,
    cache: ViewCache,
    viewport: Vec2,
    scale: f32,
    /// Whether the last frame drawn owes another: its text held at an
    /// older zoom's raster, or laid out a part of a pixel off.
    owed: bool,
    /// Whether the browser runs on a Mac, where Command makes the chords.
    mac: bool,
    /// What each Document's rows measured when the app was last told.
    note_layouts: HashMap<EntityId, ColumnMeasure>,
}

fn error(message: impl std::fmt::Display) -> JsValue {
    JsValue::from_str(&message.to_string())
}

#[wasm_bindgen]
impl WebViewer {
    /// Opens `canvas_text` in `canvas`. `scope` is what the link allows:
    /// `view`, `comment` or `edit`. `seed` starts the ids of what is made
    /// here and the client id the live room knows this viewer by. `webgl`
    /// draws on WebGL2 even where the browser has WebGPU.
    pub async fn create(
        canvas: HtmlCanvasElement,
        canvas_text: String,
        scope: String,
        seed: f64,
        webgl: bool,
    ) -> Result<WebViewer, JsValue> {
        console_error_panic_hook::set_once();
        let (width, height) = (canvas.width().max(1), canvas.height().max(1));
        let descriptor = wgpu::InstanceDescriptor {
            backends: if webgl {
                wgpu::Backends::GL
            } else {
                wgpu::Backends::BROWSER_WEBGPU | wgpu::Backends::GL
            },
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        };
        let instance = wgpu::util::new_instance_with_webgpu_detection(descriptor).await;
        let surface = instance
            .create_surface(wgpu::SurfaceTarget::Canvas(canvas))
            .map_err(error)?;
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                compatible_surface: Some(&surface),
                ..wgpu::RequestAdapterOptions::default()
            })
            .await
            .map_err(error)?;
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: Some("specular-web"),
                required_limits: adapter.limits(),
                ..wgpu::DeviceDescriptor::default()
            })
            .await
            .map_err(error)?;
        // wgpu's own handler panics, which would leave the page with a
        // viewer that can no longer be called.
        device.on_uncaptured_error(Arc::new(|gpu_error| {
            web_sys::console::error_1(&format!("GPU error: {gpu_error}").into());
        }));
        let mut config = surface
            .get_default_config(&adapter, width, height)
            .ok_or_else(|| error("the canvas cannot be drawn on by this GPU"))?;
        // Not an sRGB format, as on the desktop: encoded colours blend the
        // way a browser blends them.
        let plain = config.format.remove_srgb_suffix();
        if surface.get_capabilities(&adapter).formats.contains(&plain) {
            config.format = plain;
        }
        let format = config.format;
        surface.configure(&device, &config);
        let compositor = Compositor::new(device.clone(), queue.clone(), format);
        let access = Access::from_scope(&scope);
        let mut viewer = Viewer::new(&canvas_text, access, seed.to_bits()).map_err(error)?;
        viewer.set_text_measure(Arc::new(compositor.text_measure()));
        Ok(Self {
            viewer,
            gpu: Gpu {
                surface,
                device,
                queue,
                config,
                compositor,
            },
            cache: ViewCache::default(),
            viewport: Vec2::ZERO,
            scale: 1.0,
            owed: false,
            mac: on_a_mac(),
            note_layouts: HashMap::new(),
        })
    }

    /// The canvas element is `width` by `height` CSS pixels at `scale`
    /// device pixels each.
    pub fn resize(&mut self, width: f32, height: f32, scale: f32) {
        self.viewport = Vec2::new(width, height);
        self.scale = scale;
        let gpu = &mut self.gpu;
        gpu.config.width = ((width * scale).round() as u32).max(1);
        gpu.config.height = ((height * scale).round() as u32).max(1);
        gpu.surface.configure(&gpu.device, &gpu.config);
        self.viewer.resize(self.viewport, scale);
    }

    /// A published image or markdown file, by the path the canvas writes.
    pub fn add_file(&mut self, path: &str, bytes: &Uint8Array) {
        self.viewer.add_file(path, bytes.to_vec());
    }

    /// Every published file has been given.
    pub fn files_complete(&mut self) {
        self.viewer.files_complete();
    }

    /// What a press does now, `pan` or `comment`: the edit link's keys can
    /// change it.
    pub fn mode(&self) -> String {
        match self.viewer.mode() {
            Mode::Pan => "pan",
            Mode::Comment => "comment",
        }
        .to_owned()
    }

    /// Whether input edits the canvas: an edit link on the live one.
    pub fn can_edit(&self) -> bool {
        self.viewer.policy() == crate::Policy::Edit
    }

    /// The CSS cursor for the canvas element.
    pub fn cursor(&self) -> String {
        use specular_core::Cursor;
        match self.viewer.cursor() {
            Cursor::Crosshair => "crosshair",
            Cursor::Grab => "grab",
            Cursor::Grabbing => "grabbing",
            Cursor::Text | Cursor::VerticalText => "text",
            Cursor::Pointer => "pointer",
            _ => "default",
        }
        .to_owned()
    }

    /// Fits the whole canvas in the view.
    pub fn zoom_to_fit(&mut self) {
        self.viewer.zoom_to_fit();
    }

    /// Zooms one step closer, or with `closer` false one step out.
    pub fn zoom_step(&mut self, closer: bool) {
        self.viewer.zoom_step(closer);
    }

    /// Zooms to 100%.
    pub fn zoom_reset(&mut self) {
        self.viewer.zoom_reset();
    }

    /// The zoom, 1 at 100%.
    pub fn zoom(&self) -> f32 {
        self.viewer.app().session().camera.zoom
    }

    /// Draws text only through pass viewports inside the canvas, for a
    /// browser whose WebGPU rejects one that reaches past it, as Safari's
    /// does: it drops the whole frame, and the canvas freezes while the
    /// camera moves.
    pub fn keep_viewports_inside_canvas(&mut self) {
        self.gpu.compositor.keep_viewports_inside_target();
    }

    /// Whether the page is in the dark theme.
    pub fn set_dark(&mut self, dark: bool) {
        self.viewer.set_dark(dark);
    }

    /// One animation frame at `now_ms` (`Date.now()`). Draws only when
    /// something changed. Returns whether it drew.
    pub fn frame(&mut self, now_ms: f64) -> Result<bool, JsValue> {
        self.viewer.tick(now_ms as u64);
        self.upload()?;
        if !self.viewer.take_dirty() && !self.owed {
            return Ok(false);
        }
        // Text keeps its raster size while the zoom moves, as on the
        // desktop, and the first frame once it has settled sharpens it.
        let zooming = self.viewer.app().zoom_moving();
        self.owed = self.draw(zooming) || zooming;
        self.report_note_layouts();
        Ok(true)
    }
}

impl WebViewer {
    /// Hands the compositor what the viewer has for it.
    fn upload(&mut self) -> Result<(), JsValue> {
        let compositor = &mut self.gpu.compositor;
        for upload in self.viewer.take_uploads() {
            match upload {
                Upload::PageFrame {
                    page,
                    viewport,
                    frame,
                } => compositor
                    .handle_page_event(PageEvent::Frame(FrameEvent {
                        page,
                        layer: FrameLayer::View,
                        viewport,
                        frame: PageFrame::Cpu(frame),
                        produced_at: Instant::now(),
                    }))
                    .map_err(error)?,
                Upload::ClosePage(page) => compositor.remove_page(page),
                Upload::Image { key, size, rgba } => compositor
                    .set_image(ImageId(key.texture(0)), size, &rgba)
                    .map_err(error)?,
                Upload::DropImage(key) => compositor.remove_image(ImageId(key.texture(0))),
            }
        }
        Ok(())
    }

    /// Tells the viewer how the rows of each Document drawn came out, when
    /// that changed since it was last told: a Document scrolls and its
    /// tasks tick by it.
    fn report_note_layouts(&mut self) {
        let changed: Vec<_> = (self.gpu.compositor.column_measures().iter())
            .filter(|(entity, measure)| self.note_layouts.get(entity) != Some(measure))
            .cloned()
            .collect();
        self.note_layouts.extend(changed.iter().cloned());
        let layouts = (changed.into_iter())
            .map(|(entity, measure)| (entity, measure.into()))
            .collect();
        self.viewer.note_layouts(layouts);
    }

    /// Draws a frame. Returns whether its text is still settling, so the
    /// next frame must be drawn too.
    fn draw(&mut self, zooming: bool) -> bool {
        let app = self.viewer.app();
        let scene = specular_scene::view(app, self.viewport, &self.cache);
        let frame = FrameView {
            camera: app.session().camera,
            viewport: self.viewport,
            scale_factor: self.scale,
            grid: DotGrid::themed(scene.colors()),
            zooming,
        };
        let gpu = &mut self.gpu;
        let (wgpu::CurrentSurfaceTexture::Success(texture)
        | wgpu::CurrentSurfaceTexture::Suboptimal(texture)) = gpu.surface.get_current_texture()
        else {
            gpu.surface.configure(&gpu.device, &gpu.config);
            return true;
        };
        let target = texture
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let viewer = &self.viewer;
        let stats = gpu
            .compositor
            .render_scene(&target, &frame, &scene, |entity| viewer.page_of(entity));
        gpu.queue.present(texture);
        stats.text.settling
    }
}
