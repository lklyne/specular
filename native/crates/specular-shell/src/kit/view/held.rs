//! Whether a person holds the pointer in the window now: a button down, a
//! drag GPUI carries, or a drag the shell captured itself (a panel's edge,
//! a press that began on the canvas). A click `control.press` hands GPUI is
//! not delivered meanwhile: its move would carry the drag along and its
//! release would end it.

use gpui_kit::App;
use objc2::{class, msg_send};

/// Why the pointer is taken now, if it is: `buttons` is whether a mouse
/// button is down ([`buttons_down`] reads the system's), and `chat_edge`
/// and `canvas` are the root view's own captures, the right panel's edge
/// and a press on the canvas.
pub(crate) fn held(buttons: bool, chat_edge: bool, canvas: bool, cx: &App) -> Option<&'static str> {
    if buttons {
        Some("a mouse button is held down")
    } else if cx.has_active_drag() {
        Some("a drag is held")
    } else if super::sidebar_resize::held() || chat_edge {
        Some("a panel's edge is being dragged")
    } else if canvas {
        Some("a press on the canvas is held")
    } else {
        None
    }
}

/// Whether any mouse button is down now, wherever the press began.
pub(crate) fn buttons_down() -> bool {
    // SAFETY: `pressedMouseButtons` is a class method of `NSEvent` that
    // takes nothing and returns an `NSUInteger`.
    let pressed: usize = unsafe { msg_send![class!(NSEvent), pressedMouseButtons] };
    pressed != 0
}
