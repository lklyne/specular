//! Running a control the Kit draws, and handing the keys back to the
//! canvas after it.

use gpui_kit::{App, FocusHandle, Global, Window};
use specular_interact::{Action, CanvasAction, Event, Region, SidebarAction};

use super::{dropdown, field};
use crate::canvas;

/// The canvas slot's focus, so a click on a Kit control can hand the keys
/// back to the canvas.
pub(crate) struct CanvasFocus(pub(crate) FocusHandle);

impl Global for CanvasFocus {}

/// Runs `action` through `update` and gives the keys back to the canvas,
/// unless a list it was chosen in is still open and has them.
///
/// Renaming a canvas is the one action a renderer answers itself while the
/// Kit's own sidebar is drawn: the model asks for the row's name field to
/// be typed in, and there that field is the Kit's.
pub(crate) fn run(action: &Action, window: &mut Window, cx: &mut App) {
    if let Action::Canvas(CanvasAction::BeginRename(canvas)) = action {
        begin_rename(canvas.as_ref(), window, cx);
        return;
    }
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

/// Opens the name field on the row of `canvas`, or of the canvas showing,
/// with the sidebar shown first if it was hidden.
fn begin_rename(canvas: Option<&specular_interact::CanvasId>, window: &mut Window, cx: &mut App) {
    if canvas::models().is_some_and(|models| !models.sidebar.visible) {
        canvas::dispatch(Event::Action(Action::Sidebar(SidebarAction::Toggle)));
    }
    let Some(models) = canvas::models() else {
        return;
    };
    // A mod's sidebar draws the row's field from the app's own rename.
    if models.layout.fill(Region::Sidebar).is_some() {
        let begin = CanvasAction::BeginRename(canvas.cloned());
        canvas::dispatch(Event::Action(Action::Canvas(begin)));
        return;
    }
    let row = (models.sidebar.canvases.iter()).find(|row| match canvas {
        Some(canvas) => row.id == *canvas,
        None => row.active,
    });
    if let Some(row) = row {
        field::begin_inline(&row.rename, window, cx);
    }
}

/// Gives the keys back to the canvas.
pub(crate) fn focus_canvas(window: &mut Window, cx: &mut App) {
    if let Some(focus) = cx.try_global::<CanvasFocus>().map(|focus| focus.0.clone()) {
        window.focus(&focus, cx);
    }
}
