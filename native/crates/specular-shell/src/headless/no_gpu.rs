//! The CPU lane: a headless run with no window and no GPU adapter.
//!
//! [`NoGpu`] has no values, so a `Runtime<NoGpu>` can never hold a window,
//! a compositor or a device: the type is the proof that the lane asks for
//! no adapter. Everything else is the GPU lane's: the script parser, the
//! driver, the synthetic pages and `update`. Text is measured on the same
//! fonts the compositor shapes with ([`GlyphMeasure`]), on the CPU.
//!
//! What only the GPU does is not faked. A `snapshot` step is skipped and
//! listed. A run that comes to state the GPU produces (a Document's rows
//! are measured by the scene pass's text system; an image is installed by
//! the compositor before the app hears of it) stops with [`NeedsGpu`], and
//! the script counts as unavailable on this lane, not as passed.

use std::path::Path;

use glam::Vec2;
use specular_compositor::{Compositor, GlyphMeasure, SceneStats};
use specular_core::Camera;
use specular_interact::{ControlId, Cursor, Event};
use specular_scene::Scene;

use super::window::Surface;
use crate::app::{PageOf, Runtime, ShellWindow};

/// The window of the CPU lane, which never exists.
#[derive(Debug)]
pub(crate) enum NoGpu {}

impl Surface for NoGpu {
    fn attach(
        runtime: &mut Runtime<Self>,
        (width, height): (u32, u32),
        _: f32,
    ) -> anyhow::Result<()> {
        // What `attach_window` does, less the window: the text measure on
        // the compositor's fonts, then the viewport.
        (runtime.app).set_text_measure(std::sync::Arc::new(GlyphMeasure::new()));
        runtime.dispatch(Event::ViewportResized(Vec2::new(
            width as f32,
            height as f32,
        )));
        Ok(())
    }

    fn save(&self, _: &Path) -> anyhow::Result<()> {
        match *self {}
    }
}

impl ShellWindow for NoGpu {
    fn compositor(&self) -> &Compositor {
        match *self {}
    }

    fn compositor_mut(&mut self) -> &mut Compositor {
        match *self {}
    }

    fn scale_factor(&self) -> f32 {
        match *self {}
    }

    fn logical_viewport(&self) -> Vec2 {
        match *self {}
    }

    fn capture_area(
        &mut self,
        _: Camera,
        _: Vec2,
        _: &Scene,
        _: PageOf<'_>,
    ) -> anyhow::Result<(Vec<u8>, u32, u32)> {
        match *self {}
    }

    fn render(&mut self, _: Camera, _: bool, _: &mut Scene, _: PageOf<'_>) -> Option<SceneStats> {
        match *self {}
    }

    fn capture(
        &mut self,
        _: Camera,
        _: &Scene,
        _: PageOf<'_>,
    ) -> anyhow::Result<(Vec<u8>, u32, u32)> {
        match *self {}
    }

    fn set_ime_allowed(&self, _: bool) {
        match *self {}
    }

    fn set_ime_cursor_area(&self, _: Vec2, _: Vec2) {
        match *self {}
    }

    fn set_cursor(&self, _: Cursor) {
        match *self {}
    }

    fn edit_field(&self, _: &ControlId) {
        match *self {}
    }

    fn run_shell(&self, _: specular_interact::ShellCommand) {
        match *self {}
    }

    fn click_control(&self, _: &specular_interact::MarkClick) {
        match *self {}
    }

    fn set_title(&self, _: &str, _: bool) {
        match *self {}
    }
}

/// Why the CPU lane stopped a script: it came to state only the GPU
/// produces.
#[derive(Debug, thiserror::Error)]
#[error("needs a GPU adapter, which the CPU lane does not create: {0}")]
pub struct NeedsGpu(pub(crate) &'static str);
