//! A mod's look over a model field: [`FieldStyle`].

use gpui_kit::component::input::Input;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{Hsla, Styled};

use crate::theme;

/// How a mod draws a field over the app's own look: its corner radius, its
/// fill, its edge and its edge's colour while it has the keys. Each left out
/// keeps the app's. A field a mod styles shows its focus on its own edge:
/// the Kit's ring sits outside it, rounded, and would undo a square look.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct FieldStyle {
    /// The corner radius, in points.
    pub radius: Option<f32>,
    /// The fill.
    pub background: Option<Hsla>,
    /// The edge's colour.
    pub border: Option<Hsla>,
    /// The edge's colour while the field has the keys.
    pub focus: Option<Hsla>,
}

impl FieldStyle {
    /// Whether a mod set any of it.
    pub(crate) fn is_set(self) -> bool {
        self.radius.is_some()
            || self.background.is_some()
            || self.border.is_some()
            || self.focus.is_some()
    }

    pub(crate) fn over(self, input: Input, focused: bool) -> Input {
        let focus = self
            .focus
            .unwrap_or_else(|| theme::solid(theme::focus_ring()));
        input
            .when_some(self.radius, |this, radius| {
                this.rounded(crate::theme::corner(radius))
            })
            .when_some(self.background, Styled::bg)
            .when_some(self.border, Styled::border_color)
            .when(self.is_set(), |this| this.focus_bordered(false))
            .when(self.is_set() && focused, |this| this.border_color(focus))
    }
}
