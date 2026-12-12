//! The browser half: [`WebViewer`], what the web page calls. It owns the
//! canvas element's GPU surface and the compositor, turns DOM input into
//! the viewer's, and draws a frame when one is asked for and something
//! changed.
//!
//! WebGPU is used where the browser has it and WebGL2 everywhere else.

mod chrome;
mod files;
mod local;

use std::collections::HashMap;
use std::sync::Arc;

use glam::Vec2;
use js_sys::Uint8Array;
use specular_compositor::{Compositor, DotGrid, FrameView};
use specular_core::{
    FrameEvent, FrameLayer, Modifiers, PageEvent, PageFrame, PixelSize, PointerButton,
    PointerEventKind,
};
use specular_scene::{ColumnMeasure, ImageId, ViewCache};
use wasm_bindgen::prelude::*;
use web_sys::HtmlCanvasElement;
use web_time::Instant;

use crate::keys::{control_as_command, key_input};
use specular_doc::{AnnotationId, EntityId};
use specular_interact::ImageKey;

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

/// Whether the browser runs on a Mac, from `navigator.platform`.
fn on_a_mac() -> bool {
    let platform = js_sys::Reflect::get(&js_sys::global(), &"navigator".into())
        .and_then(|navigator| js_sys::Reflect::get(&navigator, &"platform".into()))
        .ok()
        .and_then(|platform| platform.as_string())
        .unwrap_or_default();
    platform.starts_with("Mac") || platform.starts_with("iP")
}

/// Modifier keys as the page packs them: shift 1, control 2, alt 4, meta 8.
fn modifiers(bits: u8) -> Modifiers {
    Modifiers {
        shift: bits & 1 != 0,
        control: bits & 2 != 0,
        alt: bits & 4 != 0,
        meta: bits & 8 != 0,
    }
}

/// A DOM `MouseEvent.button`.
fn button(index: u8) -> PointerButton {
    match index {
        1 => PointerButton::Middle,
        2 => PointerButton::Right,
        _ => PointerButton::Left,
    }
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

    /// A page's snapshot PNG.
    pub fn add_snapshot(&mut self, page: &str, png: &Uint8Array) {
        self.viewer.add_snapshot(page, png.to_vec());
    }

    /// The paths of the files published as live sites: the manifest's
    /// `sites`.
    pub fn set_sites(&mut self, paths: Vec<String>) {
        self.viewer.set_sites(paths);
    }

    /// Where to frame each live HTML page, back to front, as `{ page, file,
    /// x, y, width, height, scale, visible, active }`: an element `width`
    /// by `height` CSS pixels, scaled by `scale` about its top-left corner,
    /// which sits at (`x`, `y`) in the canvas element. See
    /// [`SiteFrame`](crate::SiteFrame).
    pub fn site_frames(&self) -> js_sys::Array {
        (self.viewer.site_frames().into_iter())
            .map(|frame| {
                let object = js_sys::Object::new();
                let set = |key: &str, value: JsValue| {
                    let _ = js_sys::Reflect::set(&object, &key.into(), &value);
                };
                set("page", frame.page.as_str().into());
                set("file", frame.file.into());
                set("x", frame.origin.x.into());
                set("y", frame.origin.y.into());
                set("width", frame.viewport.width.into());
                set("height", frame.viewport.height.into());
                set("scale", frame.scale.into());
                set("visible", frame.visible.into());
                set("active", frame.active.into());
                object
            })
            .collect()
    }

    /// The svgs to draw since the last call, as `{ image, file, width,
    /// height }`: `image` is answered to [`WebViewer::svg_drawn`], and the
    /// width and height in device pixels are absent for the svg's own size.
    pub fn take_svg_jobs(&mut self) -> js_sys::Array {
        (self.viewer.take_svg_jobs().into_iter())
            .map(|job| {
                let object = js_sys::Object::new();
                let set = |key: &str, value: JsValue| {
                    let _ = js_sys::Reflect::set(&object, &key.into(), &value);
                };
                set("image", JsValue::from(job.image.0));
                set("file", job.file.into());
                if let Some(want) = job.want {
                    set("width", want.width.into());
                    set("height", want.height.into());
                }
                object
            })
            .collect()
    }

    /// The svg `image` drawn into `width` by `height` pixels of RGBA, at
    /// its own size `intrinsic_width` by `intrinsic_height`.
    pub fn svg_drawn(
        &mut self,
        image: u64,
        intrinsic_width: u32,
        intrinsic_height: u32,
        width: u32,
        height: u32,
        rgba: &Uint8Array,
    ) {
        self.viewer.svg_drawn(
            ImageKey(image),
            PixelSize::new(intrinsic_width, intrinsic_height),
            PixelSize::new(width, height),
            rgba.to_vec(),
        );
    }

    /// The svg `image` could not be drawn.
    pub fn svg_failed(&mut self, image: u64) {
        self.viewer.svg_failed(ImageKey(image));
    }

    /// Two fingers on a touch screen, in CSS pixels: their midpoint is at
    /// (`x`, `y`) and moved by (`dx`, `dy`), and they are `spread` times as
    /// far apart as they were.
    pub fn touch_gesture(&mut self, x: f32, y: f32, dx: f32, dy: f32, spread: f32) {
        self.viewer
            .touch_gesture(Vec2::new(x, y), Vec2::new(dx, dy), spread);
    }

    /// A pointer event: `kind` is `move`, `down`, `up` or `leave`, at CSS
    /// pixels from the canvas element's top-left. `clicks` is a press's
    /// click count, 2 for the second of a double click.
    pub fn pointer(&mut self, kind: &str, x: f32, y: f32, button_index: u8, mods: u8, clicks: u8) {
        let button = button(button_index);
        let click_count = clicks.max(1);
        let kind = match kind {
            "down" => PointerEventKind::Down {
                button,
                click_count,
            },
            "up" => PointerEventKind::Up {
                button,
                click_count,
            },
            "leave" => PointerEventKind::Leave,
            _ => PointerEventKind::Move,
        };
        self.viewer.pointer(kind, Vec2::new(x, y), modifiers(mods));
    }

    /// A wheel event's `deltaX` and `deltaY`, in CSS pixels. The DOM's
    /// positive `deltaY` scrolls down, moving content up, the opposite of
    /// the app's.
    pub fn wheel(&mut self, dx: f32, dy: f32, mods: u8) {
        self.viewer.wheel(-Vec2::new(dx, dy), modifiers(mods));
    }

    /// A key event. Returns whether the viewer used it, so the page can
    /// call `preventDefault`.
    pub fn key(&mut self, code: &str, key: &str, pressed: bool, repeat: bool, mods: u8) -> bool {
        let mut modifiers = modifiers(mods);
        if !self.mac {
            modifiers = control_as_command(modifiers);
        }
        self.viewer
            .key(key_input(code, key, pressed, repeat, modifiers))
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

    /// The live room's whole state: the first frame of a connection.
    pub fn live_state(&mut self, state: &Uint8Array) {
        self.viewer.live_state(state.to_vec());
    }

    /// One update from the live room.
    pub fn live_update(&mut self, update: &Uint8Array) {
        self.viewer.live_update(update.to_vec());
    }

    /// What this viewer changed since the last call, for the page to send
    /// to the live room as update frames, oldest first.
    pub fn take_live_updates(&mut self) -> js_sys::Array {
        (self.viewer.take_live_updates().iter())
            .map(|update| JsValue::from(Uint8Array::from(update.as_slice())))
            .collect()
    }

    /// Where the pointer is, as the JSON payload of a presence frame, when
    /// the room has yet to hear it; `undefined` otherwise.
    pub fn take_presence(&mut self) -> Option<String> {
        self.viewer.take_presence()
    }

    /// A presence frame's payload from the live room.
    pub fn live_presence(&mut self, payload: &Uint8Array) {
        self.viewer.live_presence(&payload.to_vec());
    }

    /// The live room's socket closed.
    pub fn live_dropped(&mut self) {
        self.viewer.live_dropped();
    }

    /// The name this viewer's pointer goes by in the live room.
    pub fn set_presence_name(&mut self, name: &str) {
        self.viewer.set_presence_name(name);
    }

    /// The room will not have this link again: the viewer only looks.
    pub fn link_ended(&mut self) {
        self.viewer.link_ended();
    }

    /// Whether the canvas shown is the live one.
    pub fn is_live(&self) -> bool {
        self.viewer.is_live()
    }

    /// The server's comments, as a JSON array of `.canvas` annotations.
    pub fn set_comments(&mut self, json: &str) -> Result<(), JsValue> {
        let comments = serde_json::from_str(json).map_err(error)?;
        self.viewer.set_comments(comments);
        Ok(())
    }

    /// The comments made here since the last call, as a JSON array, for the
    /// page to send.
    pub fn take_new_comments(&mut self) -> Result<String, JsValue> {
        serde_json::to_string(&self.viewer.take_new_comments()).map_err(error)
    }

    /// Every comment on the canvas as it is drawn, as a JSON array of
    /// `.canvas` annotations: the published ones, the server's and the ones
    /// made here.
    pub fn comments(&self) -> Result<String, JsValue> {
        serde_json::to_string(self.viewer.app().document().annotations()).map_err(error)
    }

    /// The id of the comment that has the focus.
    pub fn focused_comment(&self) -> Option<String> {
        self.viewer
            .focused_comment()
            .map(|id| id.as_str().to_owned())
    }

    /// Gives a comment the focus, or with no id takes it away.
    pub fn focus_comment(&mut self, id: Option<String>) {
        self.viewer.focus_comment(id.map(AnnotationId::new));
    }

    /// Brings a comment into view and gives it the focus.
    pub fn reveal_comment(&mut self, id: String) {
        self.viewer.reveal_comment(AnnotationId::new(id));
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
