//! The canvas slot a script's Kit window would give the app.
//!
//! The Kit window shows the canvas through a slot from the window's corner
//! to the canvas block's far corner (`kit/view/frame.rs`), and that slot,
//! not the window, is the app's viewport. A root's padding or an open right
//! panel puts the far corner inside the window, so a headless script keeps
//! its viewport to the same slot, or what it centres lands a few points off
//! from where the window centres it.

use glam::Vec2;
use specular_interact::{App, Content, Frame, Shown, place};

use super::Headless;

/// The far corner of the canvas block in a window `window` across: the
/// size of the slot the canvas is seen through. The whole window when no
/// block holds the canvas.
fn canvas_slot(app: &App, window: Vec2) -> Vec2 {
    let frame = Frame::sized(window.x, window.y);
    place(app.layout(), app.layout_toggles(), Shown::of(app), frame)
        .into_iter()
        .find(|placed| placed.node.content == Some(Content::Canvas))
        .map_or(window, |placed| {
            Vec2::new(placed.frame.right(), placed.frame.bottom())
        })
}

impl Headless {
    /// Moves the app's viewport to the slot the Kit window would give it
    /// now, as the window does after each render.
    pub(super) fn follow_slot(&mut self) -> anyhow::Result<()> {
        let Some(window) = self.slot_window else {
            return Ok(());
        };
        let slot = canvas_slot(self.hands.app(), window);
        if slot == self.hands.app().session().viewport {
            return Ok(());
        }
        self.drive(|app| app.viewport(slot))
    }
}
