//! `control.press` on a button a mod draws (`Icon { control }`).
//!
//! The window tells the app which mod marks it drew with nothing in front
//! of them ([`publish`]), so the command can refuse a name the window does
//! not show, as it refuses one no model has. A press on one of them is a
//! left click at the mark's middle handed to GPUI ([`click`]), the path a
//! hardware click takes once `AppKit` has given it to the window: the
//! mod's own click handler runs, nothing outside this window's elements is
//! reached, the window is not brought forward and the system pointer does
//! not move. While the click is handled a mod may not run the window's own
//! commands (`app.quit`, `window.close`, ...), which `POST /run` refuses.

use std::cell::{Cell, RefCell};

use gpui_kit::{
    App, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PlatformInput,
    Window, point, px,
};
use specular_interact::{ControlId, Event};

use crate::{canvas, view};

thread_local! {
    /// The mod controls the app was last told of.
    static TOLD: RefCell<Vec<ControlId>> = const { RefCell::new(Vec::new()) };
    /// Set while a click `control.press` delivered is being handled.
    static PRESSING: Cell<bool> = const { Cell::new(false) };
}

/// Tells the app which mod controls the frame GPUI last drew shows, when
/// that changed since it was last told.
pub(crate) fn publish(window: &Window) {
    let drawn = view::mod_controls(window);
    let changed = TOLD.with(|told| {
        let mut told = told.borrow_mut();
        let changed = *told != drawn;
        if changed {
            told.clone_from(&drawn);
        }
        changed
    });
    if changed {
        canvas::dispatch(Event::ControlsDrawn(drawn));
    }
}

/// Whether a click `control.press` delivered is being handled now.
pub(crate) fn pressing() -> bool {
    PRESSING.get()
}

/// Clicks the mod control `control` at the middle of its mark, then puts
/// GPUI's pointer back where it was. One that is gone or covered since the
/// command was taken is not clicked, and the log says why.
pub(crate) fn click(control: &ControlId, window: &mut Window, cx: &mut App) {
    let at = match view::mod_control_at(control.as_str(), window) {
        Ok(at) => at,
        Err(why) => {
            tracing::warn!("control.press: {why}; not clicked");
            return;
        }
    };
    let position = point(px(at.x), px(at.y));
    let back = window.mouse_position();
    let modifiers = Modifiers::default();
    let mut send = |input: PlatformInput| {
        window.dispatch_event(input, cx);
    };
    PRESSING.set(true);
    send(PlatformInput::MouseMove(MouseMoveEvent {
        position,
        pressed_button: None,
        modifiers,
    }));
    send(PlatformInput::MouseDown(MouseDownEvent {
        button: MouseButton::Left,
        position,
        modifiers,
        click_count: 1,
        first_mouse: false,
    }));
    send(PlatformInput::MouseUp(MouseUpEvent {
        button: MouseButton::Left,
        position,
        modifiers,
        click_count: 1,
    }));
    PRESSING.set(false);
    send(PlatformInput::MouseMove(MouseMoveEvent {
        position: back,
        pressed_button: None,
        modifiers,
    }));
}
