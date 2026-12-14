//! Running a control the Kit draws, and handing the keys back to the
//! canvas after it.

use gpui_kit::{App, FocusHandle, Global, Window};
use specular_interact::{Action, Event};

use super::dropdown;
use crate::canvas;

/// The canvas slot's focus, so a click on a Kit control can hand the keys
/// back to the canvas.
pub(crate) struct CanvasFocus(pub(crate) FocusHandle);

impl Global for CanvasFocus {}

/// Runs `action` through `update` and gives the keys back to the canvas,
/// unless a list it was chosen in is still open and has them. A rename
/// asks for its row's field, which takes the keys as it is drawn.
pub(crate) fn run(action: &Action, window: &mut Window, cx: &mut App) {
    canvas::dispatch(Event::Action(action.clone()));
    give_back_keys(window, cx);
}

/// Gives the keys back to the canvas after a control ran, unless a list it
/// was chosen in is still open and has them, or a text field does: a mod's
/// field that ran a command on Return keeps them for the next line.
pub(crate) fn give_back_keys(window: &mut Window, cx: &mut App) {
    if !dropdown::list_open(window, cx) && !in_text_field(window) {
        focus_canvas(window, cx);
    }
}

/// Whether the keys are in a text field, the Kit's own or a mod's: every
/// one is under the `Input` key context.
pub(crate) fn in_text_field(window: &Window) -> bool {
    (window.context_stack().iter()).any(|context| context.contains("Input"))
}

/// Gives the keys back to the canvas.
pub(crate) fn focus_canvas(window: &mut Window, cx: &mut App) {
    if let Some(focus) = cx.try_global::<CanvasFocus>().map(|focus| focus.0.clone()) {
        window.focus(&focus, cx);
    }
}
