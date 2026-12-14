//! Pressing a control a mod draws, which no model has.
//!
//! A mod marks a button it draws with a control name (`Icon { control }`),
//! and the window says which of those marks it drew in its last frame with
//! nothing in front of them ([`Event::ControlsDrawn`](crate::Event)).
//! `control.press` takes a model's control first; a name only a mod's mark
//! has is clicked where the window drew it ([`Effect::ClickControl`]), so
//! the mod's own click handler runs. A run that draws nothing has no marks,
//! and such a name is refused.
//!
//! Only a caller outside the mods may have a mark clicked. A mod's click
//! handler that forwards its own id to `control.press` (the shipped
//! sidebar's rows do) would otherwise have the window click the same
//! button again, for ever; so a mod's press reaches the models' controls
//! only ([`Caller::Mod`]).

use super::{ControlId, UnknownControl, control_named};
use crate::{Action, App, Effect, RunError};

/// The most clicks on marks the window holds unanswered. A press past it
/// is refused rather than dropped.
pub const MAX_WAITING_CLICKS: usize = 8;

/// The marks the window drew in a frame ([`Event::ControlsDrawn`](crate::Event)).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DrawnControls {
    /// Moves each time the marks the window draws change: a name, where
    /// one is, or which mod copy drew it.
    pub generation: u64,
    /// Their names, each once.
    pub controls: Vec<ControlId>,
}

/// A click on a mark the window is asked for ([`Effect::ClickControl`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarkClick {
    /// The mark's name.
    pub id: ControlId,
    /// The [`DrawnControls::generation`] the press was taken against: the
    /// window clicks only while it still draws exactly those marks.
    pub generation: u64,
    /// What the window answers with ([`Event::MarkClickDone`](crate::Event)),
    /// clicked or dropped.
    pub ticket: u64,
}

/// Who asks `control.press`, which decides what it may reach.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Caller {
    /// The API, a script or the app's own palette: a model's control, or a
    /// mark a mod draws. (A key bound to `control.press` builds the press
    /// itself and reaches the models' controls only.)
    Outside,
    /// A mod's own script: a model's control only, never a mark, so no
    /// click a mod's handler asks for can lead to another click.
    Mod,
}

/// What `control.press` on `name` does now for `caller`: a model's
/// control is pressed ([`Action::PressControl`]); a mark only a mod drew is
/// clicked ([`Action::ClickMark`]) for a caller outside the mods, while
/// the window has room for another click. The error lists what there is.
pub(crate) fn pressable(app: &App, name: &str, caller: Caller) -> Result<Action, RunError> {
    let unknown = match control_named(app, name) {
        Ok(id) => return Ok(Action::PressControl(id)),
        Err(unknown) => unknown,
    };
    let ui = &app.session.panel;
    let drawn = &ui.drawn.controls;
    let marked = drawn.iter().find(|id| id.as_str() == name);
    match (marked, caller) {
        (Some(_), Caller::Outside) if ui.clicks.len() >= MAX_WAITING_CLICKS => {
            Err(RunError::Busy(format!(
                "the window has {MAX_WAITING_CLICKS} clicks waiting to be drawn; \
                 press `{name}` again once they are"
            )))
        }
        (Some(id), Caller::Outside) => Ok(Action::ClickMark(id.clone())),
        (Some(_), Caller::Mod) => Err(UnknownControl {
            mark_from_mod: true,
            ..unknown
        }
        .into()),
        (None, Caller::Outside) => {
            let drawn = (drawn.iter())
                .map(|id| id.as_str().to_owned())
                .filter(|id| !unknown.shown.contains(id))
                .collect();
            Err(UnknownControl { drawn, ..unknown }.into())
        }
        (None, Caller::Mod) => Err(unknown.into()),
    }
}

/// Asks the window to click the mark `id` a mod drew, if it draws it now
/// and has room for another click, bound to the marks drawn now.
pub(crate) fn click(app: &mut App, id: &ControlId, effects: &mut Vec<Effect>) {
    let ui = &mut app.session.panel;
    if !ui.drawn.controls.contains(id) || ui.clicks.len() >= MAX_WAITING_CLICKS {
        return;
    }
    ui.ticket += 1;
    ui.clicks.push(ui.ticket);
    effects.push(Effect::ClickControl(MarkClick {
        id: id.clone(),
        generation: ui.drawn.generation,
        ticket: ui.ticket,
    }));
}

/// The window answered the click `ticket`.
pub(crate) fn clicked(app: &mut App, ticket: u64) {
    app.session
        .panel
        .clicks
        .retain(|waiting| *waiting != ticket);
}

/// The end of an [`UnknownControl`]'s message: the names mods draw, or
/// why a mod's press did not reach one.
pub(super) fn listed(drawn: &[String], mark_from_mod: bool) -> String {
    if mark_from_mod {
        return "; a mod's `control.press` reaches the panels' controls only, not a button \
                a mod marked"
            .to_owned();
    }
    if drawn.is_empty() {
        String::new()
    } else {
        format!("; mods draw: {}", drawn.join(" "))
    }
}
