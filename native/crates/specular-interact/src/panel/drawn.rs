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
use crate::{Action, App, Effect};

/// Who asks `control.press`, which decides what it may reach.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Caller {
    /// The API, a script, the palette or a key: a model's control, or a
    /// mark a mod draws.
    Outside,
    /// A mod's own script: a model's control only, never a mark, so no
    /// click a mod's handler asks for can lead to another click.
    Mod,
}

/// What `control.press` on `name` does now for `caller`: a model's
/// control is pressed ([`Action::PressControl`]); a mark only a mod drew is
/// clicked ([`Action::ClickMark`]) for a caller outside the mods. The
/// error lists what there is.
pub(crate) fn pressable(app: &App, name: &str, caller: Caller) -> Result<Action, UnknownControl> {
    let unknown = match control_named(app, name) {
        Ok(id) => return Ok(Action::PressControl(id)),
        Err(unknown) => unknown,
    };
    let drawn = &app.session.panel.drawn;
    let marked = drawn.iter().find(|id| id.as_str() == name);
    match (marked, caller) {
        (Some(id), Caller::Outside) => Ok(Action::ClickMark(id.clone())),
        (Some(_), Caller::Mod) => Err(UnknownControl {
            mark_from_mod: true,
            ..unknown
        }),
        (None, Caller::Outside) => {
            let drawn = (drawn.iter())
                .map(|id| id.as_str().to_owned())
                .filter(|id| !unknown.shown.contains(id))
                .collect();
            Err(UnknownControl { drawn, ..unknown })
        }
        (None, Caller::Mod) => Err(unknown),
    }
}

/// Clicks the mark `id` a mod drew, in the window, if it is still drawn.
pub(crate) fn click(app: &App, id: &ControlId, effects: &mut Vec<Effect>) {
    if app.session.panel.drawn.contains(id) {
        effects.push(Effect::ClickControl(id.clone()));
    }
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
