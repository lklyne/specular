//! Pressing a control a mod draws, which no model has.
//!
//! A mod marks a button it draws with a control name (`Icon { control }`),
//! and the window says which of those marks it drew in its last frame with
//! nothing in front of them ([`Event::ControlsDrawn`](crate::Event)).
//! `control.press` takes a model's control first; a name only a mod's mark
//! has is clicked where the window drew it ([`Effect::ClickControl`]), so
//! the mod's own click handler runs. A run that draws nothing has no marks,
//! and such a name is refused.

use super::{ControlId, UnknownControl, activate_control, control_named, named_controls};
use crate::{App, Effect};

/// `name` as a control `control.press` reaches now: a model's, or one a mod
/// drew. The error lists both.
pub(crate) fn pressable(app: &App, name: &str) -> Result<ControlId, UnknownControl> {
    let unknown = match control_named(app, name) {
        Ok(id) => return Ok(id),
        Err(unknown) => unknown,
    };
    let drawn = &app.session.panel.drawn;
    if let Some(id) = drawn.iter().find(|id| id.as_str() == name) {
        return Ok(id.clone());
    }
    let drawn = (drawn.iter())
        .map(|id| id.as_str().to_owned())
        .filter(|id| !unknown.shown.contains(id))
        .collect();
    Err(UnknownControl { drawn, ..unknown })
}

/// Presses the control `id`: a model's does what its click does, and a
/// mark only a mod drew is clicked in the window.
pub(crate) fn press(app: &mut App, id: &ControlId, effects: &mut Vec<Effect>) {
    let modelled = named_controls(app).contains(id);
    if !modelled && app.session.panel.drawn.contains(id) {
        effects.push(Effect::ClickControl(id.clone()));
        return;
    }
    activate_control(app, id, specular_core::Modifiers::default(), effects);
}

/// The second list of an [`UnknownControl`]'s message: the names mods draw.
pub(super) fn listed(drawn: &[String]) -> String {
    if drawn.is_empty() {
        String::new()
    } else {
        format!("; mods draw: {}", drawn.join(" "))
    }
}
