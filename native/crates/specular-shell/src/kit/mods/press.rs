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
//!
//! A click is bound to the marks drawn when its press was taken
//! ([`MarkClick::generation`]): it is delivered only while the window
//! still draws exactly those marks, so a mark that moved, went, or is now
//! drawn by another copy, or by the same copy loaded again (its script
//! saved, its block switched to a clone), is not clicked in its place.

use std::cell::{Cell, RefCell};

use gpui_kit::{
    App, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PlatformInput,
    Window, point, px,
};
use specular_interact::{DrawnControls, Event, MarkClick};

use crate::view::DrawnMark;
use crate::{canvas, view};

#[cfg(test)]
mod tests;

/// The marks the app was last told of, and their generation.
#[derive(Default)]
struct Told {
    generation: u64,
    marks: Vec<DrawnMark>,
}

thread_local! {
    static TOLD: RefCell<Told> = RefCell::new(Told::default());
    /// Set while a click `control.press` delivered is being handled.
    static PRESSING: Cell<bool> = const { Cell::new(false) };
}

/// Tells the app which mod controls the frame GPUI last drew shows, when
/// they changed since it was last told. It runs every frame: the app
/// checks a press against this set the moment the press arrives, with no
/// window to ask, and what covers a mark (a scrim, an open list) can
/// change while the marks do not. What the hit tests cost is logged at
/// debug level.
pub(crate) fn publish(window: &Window) {
    let started = std::time::Instant::now();
    let marks = view::mod_controls(window);
    tracing::debug!(
        marks = marks.len(),
        micros = started.elapsed().as_micros(),
        "mod marks hit-tested"
    );
    let drawn = TOLD.with_borrow_mut(|told| {
        if told.marks == marks {
            return None;
        }
        told.generation += 1;
        told.marks = marks;
        Some(DrawnControls {
            generation: told.generation,
            controls: told.marks.iter().map(|mark| mark.id.clone()).collect(),
        })
    });
    if let Some(drawn) = drawn {
        canvas::dispatch(Event::ControlsDrawn(drawn));
    }
}

/// Whether a click `control.press` delivered is being handled now.
pub(crate) fn pressing() -> bool {
    PRESSING.get()
}

/// Clicks the mark `click` names at its middle, then puts GPUI's pointer
/// back where it was, and tells the app the click is done. One whose
/// marks changed since its press was taken is not clicked, nor one while
/// a person holds the pointer (`held` says why), and the log says why.
pub(crate) fn click(
    click: &MarkClick,
    held: Option<&'static str>,
    window: &mut Window,
    cx: &mut App,
) {
    match target(click, window).and_then(|at| held.map_or(Ok(at), |why| Err(why.to_owned()))) {
        Ok(at) => deliver(at, window, cx),
        Err(why) => tracing::warn!("control.press `{}`: {why}; not clicked", click.id),
    }
    canvas::dispatch(Event::MarkClickDone(click.ticket));
}

/// Where `click` lands, if the window still draws the marks its press was
/// taken against.
fn target(click: &MarkClick, window: &Window) -> Result<glam::Vec2, String> {
    publish(window);
    TOLD.with_borrow(|told| {
        if told.generation != click.generation {
            return Err("the marks the window draws changed since the press was taken".to_owned());
        }
        (told.marks.iter())
            .find(|mark| mark.id == click.id)
            .map(DrawnMark::at)
            .ok_or_else(|| "no mod draws it now".to_owned())
    })
}

/// Holds [`pressing`] true while alive, and puts back what it was when
/// dropped, a panic's unwinding included.
struct Pressing {
    before: bool,
}

impl Pressing {
    fn hold() -> Self {
        Self {
            before: PRESSING.replace(true),
        }
    }
}

impl Drop for Pressing {
    fn drop(&mut self) {
        PRESSING.set(self.before);
    }
}

/// A left click at `at` handed to GPUI, then GPUI's pointer put back. The
/// whole of it is a click `control.press` delivered: the hover a move in
/// or back out sets off runs under the guard too.
fn deliver(at: glam::Vec2, window: &mut Window, cx: &mut App) {
    let position = point(px(at.x), px(at.y));
    let back = window.mouse_position();
    let modifiers = Modifiers::default();
    let mut send = |input: PlatformInput| {
        window.dispatch_event(input, cx);
    };
    let _pressing = Pressing::hold();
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
    send(PlatformInput::MouseMove(MouseMoveEvent {
        position: back,
        pressed_button: None,
        modifiers,
    }));
}
