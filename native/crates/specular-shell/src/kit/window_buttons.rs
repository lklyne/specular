//! The window's close, minimize and zoom buttons as a layout asks for them
//! (ADR 0059): where the app puts them, somewhere else, or hidden for a
//! layout whose own title bar draws them and runs `window.close`,
//! `app.minimize` and `window.zoom`. And the radius macOS rounds the
//! window's corners to, which a layout's window border follows.

use std::cell::Cell;

use gpui_kit::{Window, point, px};
use objc2::runtime::{AnyObject, Bool};
use objc2::{msg_send, sel};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

mod follow;

/// The corner radius when the window will not say: macOS's before 26.
const CORNER_RADIUS: f32 = 10.0;

/// What was applied last.
#[derive(Clone, Copy, PartialEq)]
enum Applied {
    /// Nothing yet.
    Nothing,
    /// The buttons hidden.
    Hidden,
    /// The first button's corner there.
    At((f32, f32)),
}

thread_local! {
    static APPLIED: Cell<Applied> = const { Cell::new(Applied::Nothing) };
    /// The window's corner radius, once read.
    static CORNERS: Cell<Option<f32>> = const { Cell::new(None) };
}

/// The `NSWindow` GPUI's window is.
fn ns_window(window: &Window) -> Option<*mut AnyObject> {
    let handle = HasWindowHandle::window_handle(window).ok()?;
    let RawWindowHandle::AppKit(handle) = handle.as_raw() else {
        return None;
    };
    let view: *mut AnyObject = handle.ns_view.as_ptr().cast();
    // SAFETY: the view is GPUI's live content view, read on the main thread.
    let ns_window: *mut AnyObject = unsafe { msg_send![view, window] };
    (!ns_window.is_null()).then_some(ns_window)
}

/// Shows or hides the three buttons.
fn set_hidden(ns_window: *mut AnyObject, hidden: bool) {
    for kind in 0_usize..3 {
        // SAFETY: `standardWindowButton:` with `NSWindowCloseButton`,
        // `NSWindowMiniaturizeButton` and `NSWindowZoomButton` on a live
        // window answers its button or nil, on the main thread.
        let button: *mut AnyObject = unsafe { msg_send![ns_window, standardWindowButton: kind] };
        if !button.is_null() {
            // SAFETY: a documented setter on a live button.
            let _: () = unsafe { msg_send![button, setHidden: Bool::new(hidden)] };
        }
    }
}

/// Puts the first button's corner at `lights`, in points from the
/// window's top-left, or hides the buttons for `None`. GPUI keeps the place
/// and uses it again on its own window events (a resize, leaving full
/// screen); `follow` puts them back whenever `AppKit` moves them.
pub(crate) fn apply(lights: Option<(f32, f32)>, window: &mut Window) {
    let Some(ns_window) = ns_window(window) else {
        return;
    };
    follow::keep(ns_window, lights);
    let wanted = lights.map_or(Applied::Hidden, Applied::At);
    if APPLIED.get() == wanted {
        return;
    }
    APPLIED.set(wanted);
    match lights {
        None => set_hidden(ns_window, true),
        Some(corner) => {
            set_hidden(ns_window, false);
            window.set_traffic_light_position(point(px(corner.0), px(corner.1)));
        }
    }
}

/// Lays the window's title bar out now and puts the buttons back, after a
/// change `AppKit` answers by laying the title bar out again (the title,
/// the unsaved dot). Done at once, the system's place for the buttons is
/// never drawn.
pub(crate) fn settle(ns_window: *mut AnyObject) {
    // SAFETY: `layoutIfNeeded` on a live window, on the main thread.
    let _: () = unsafe { msg_send![ns_window, layoutIfNeeded] };
    follow::settle();
}

/// Closes the window as its close button does.
pub(crate) fn close(window: &Window) {
    if let Some(ns_window) = ns_window(window) {
        // SAFETY: `performClose:` with a nil sender on a live window, on the
        // main thread.
        let _: () =
            unsafe { msg_send![ns_window, performClose: std::ptr::null_mut::<AnyObject>()] };
    }
}

/// The radius, in points, macOS rounds the window's corners to. Read from
/// the window's private `_cornerRadius`, which changes with the macOS
/// release and the window's style, when it answers to it.
pub(crate) fn corner_radius(window: &Window) -> f32 {
    if let Some(radius) = CORNERS.with(Cell::get) {
        return radius;
    }
    let Some(ns_window) = ns_window(window) else {
        return CORNER_RADIUS;
    };
    // SAFETY: `respondsToSelector:` on a live window, on the main thread.
    let answers: Bool = unsafe { msg_send![ns_window, respondsToSelector: sel!(_cornerRadius)] };
    let radius = if answers.as_bool() {
        // SAFETY: the window answers to `_cornerRadius`, which takes nothing
        // and returns a `CGFloat`.
        let radius: f64 = unsafe { msg_send![ns_window, _cornerRadius] };
        #[expect(clippy::cast_possible_truncation, reason = "a corner radius in points")]
        let radius = radius as f32;
        if radius.is_finite() && radius >= 0.0 {
            radius
        } else {
            CORNER_RADIUS
        }
    } else {
        CORNER_RADIUS
    };
    CORNERS.with(|corners| corners.set(Some(radius)));
    radius
}
