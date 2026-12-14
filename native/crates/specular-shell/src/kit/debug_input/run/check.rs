//! The steps that check the app, or remember or reopen its canvas.

use specular_doc::Document;
use specular_interact::{Action, ControlId, Event};
use specular_shell::script::{Checks, Expect};

use super::super::steps::Do;
use crate::canvas;

/// More undo steps than any script makes.
const UNDO_LIMIT: usize = 10_000;

/// Runs `check` on the app. With no canvas there is nothing to check.
fn checked(
    check: impl FnOnce(&specular_interact::App) -> anyhow::Result<()>,
) -> Result<(), String> {
    canvas::with(|canvas| check(canvas.runtime.app()))
        .ok_or("there is no canvas")?
        .map_err(|error| format!("{error:#}"))
}

/// Undoes until nothing is left, then checks the canvas is the start.
fn undo_to_start(checks: &Checks, except: &[String]) -> Result<(), String> {
    for _ in 0..UNDO_LIMIT {
        let more = canvas::with(|canvas| canvas.runtime.app().can_undo()).unwrap_or(false);
        if !more {
            break;
        }
        canvas::dispatch(Event::Action(Action::Undo));
    }
    checked(|app| checks.back_at_start(app, except))
}

/// Does a step that checks the app or remembers its canvas. `typed` is
/// the Kit field being typed in, if one is.
pub(super) fn check_step(
    step: Do,
    checks: &mut Checks,
    typed: Option<(ControlId, String)>,
) -> Result<(), String> {
    match step {
        Do::Expect(Expect::Editing(wanted)) if let Some((_, typed)) = typed => {
            typed_is(&typed, wanted)
        }
        Do::Expect(expect) => checked(|app| checks.check(app, &expect)),
        Do::Mark(name) => canvas::with(|canvas| checks.mark(canvas.runtime.app(), &name))
            .ok_or("there is no canvas")?
            .map_err(|error| format!("{error:#}")),
        Do::Reopen => reopen(),
        Do::UndoToStart(except) => undo_to_start(checks, &except),
        // `step` hands over only the steps above.
        _ => Ok(()),
    }
}

/// Writes the canvas as a save would and opens what was written.
fn reopen() -> Result<(), String> {
    let text = canvas::with(|canvas| canvas.runtime.canvas_text())
        .ok_or("there is no canvas")?
        .map_err(|error| format!("{error:#}"))?;
    let document = Document::from_canvas_str(&text).map_err(|error| error.to_string())?;
    canvas::dispatch(Event::DocumentOpened(Box::new(document)));
    Ok(())
}

/// What is being typed in a Kit field, checked against `expect editing`.
/// The app hands a field's keys to the Kit and edits nothing itself, so
/// the window's field is what a headless run's edit is.
fn typed_is(typed: &str, wanted: Option<String>) -> Result<(), String> {
    if wanted.as_deref() == Some(typed) {
        return Ok(());
    }
    let wanted = wanted.unwrap_or_else(|| "none".to_owned());
    Err(format!(
        "editing is {typed} in a Kit field, expected {wanted}"
    ))
}

/// `expect editing-in`: the Kit's input with the keys is `field` and holds
/// `text`. The app's own edit does not count.
pub(super) fn editing_in(
    field: &str,
    text: &str,
    typed: Option<(ControlId, String)>,
) -> Result<(), String> {
    match typed {
        Some((id, typed)) if id.as_str() == field && typed == text => Ok(()),
        Some((id, typed)) => Err(format!(
            "the Kit field {id} has the keys, holding `{typed}`; expected {field} holding `{text}`"
        )),
        None => Err(format!(
            "no Kit field has the keys; expected {field} holding `{text}`"
        )),
    }
}
