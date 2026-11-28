//! The window's close, minimize and zoom buttons as a layout asks for them
//! (ADR 0059): where the app puts them, somewhere else, or hidden for a
//! layout whose own title bar draws them and runs `window.close`,
//! `app.minimize` and `window.zoom`. And the radius macOS rounds the
//! window's corners to, which a layout's window border follows.

use std::cell::Cell;

use gpui_kit::{Window, point, px};
use objc2::runtime::{AnyObject, Bool};
use objc2::{msg_send, sel};
use objc2_foundation::NSRect;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

/// The corner radius when the window will not say: macOS's before 26.
const CORNER_RADIUS: f32 = 10.0;

/// How far, in points, the close button may sit from where it was put and
/// still count as there.
const SLACK: f64 = 0.5;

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

/// Whether the close button's corner is at `(x, y)` in its title bar,
/// as GPUI leaves it, or the window has no close button to check.
fn placed_at(ns_window: *mut AnyObject, (x, y): (f32, f32)) -> bool {
    // SAFETY: `standardWindowButton:` with `NSWindowCloseButton` on a live
    // window answers its button or nil, on the main thread.
    let close: *mut AnyObject = unsafe { msg_send![ns_window, standardWindowButton: 0_usize] };
    if close.is_null() {
        return true;
    }
    // SAFETY: `frame` on a live button, which returns an `NSRect`.
    let frame: NSRect = unsafe { msg_send![close, frame] };
    (frame.origin.x - f64::from(x)).abs() <= SLACK && (frame.origin.y - f64::from(y)).abs() <= SLACK
}

/// Puts the first button's corner at `lights`, in points from the
/// window's top-left, or hides the buttons for `None`.
///
/// GPUI places them again on its own window events (a resize, a title it
/// sets, leaving full screen), but `AppKit` lays the title bar out again
/// on others, such as a view added to the content view (`reshaped`: the
/// root's material put behind the canvas, the canvas's clip moved), and
/// puts the buttons back at the system's place. So a render checks where
/// they are and places them again when they moved, and after a reshape
/// asks for one more render to catch a layout `AppKit` defers.
pub(crate) fn apply(lights: Option<(f32, f32)>, reshaped: bool, window: &mut Window) {
    let Some(ns_window) = ns_window(window) else {
        return;
    };
    let wanted = lights.map_or(Applied::Hidden, Applied::At);
    let same = APPLIED.get() == wanted;
    match lights {
        None if same => {}
        None => set_hidden(ns_window, true),
        Some(corner) => {
            // In full screen macOS has the buttons, and GPUI places them
            // again on the way out.
            let there = window.is_fullscreen() || placed_at(ns_window, corner);
            if !(same && there) {
                set_hidden(ns_window, false);
                window.set_traffic_light_position(point(px(corner.0), px(corner.1)));
            }
            if reshaped {
                window.on_next_frame(|window, _| window.refresh());
            }
        }
    }
    APPLIED.set(wanted);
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
