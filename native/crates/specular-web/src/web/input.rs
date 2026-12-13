//! DOM input's half of [`WebViewer`]: the pointer, wheel, touch and keys
//! as the page packs them, turned into the viewer's.

use glam::Vec2;
use specular_core::{Modifiers, PointerButton, PointerEventKind};
use wasm_bindgen::prelude::*;

use super::WebViewer;
use crate::keys::{control_as_command, key_input};

/// Whether the browser runs on a Mac, from `navigator.platform`.
pub(super) fn on_a_mac() -> bool {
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

#[wasm_bindgen]
impl WebViewer {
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
}
