//! The page rows of the context menu: lists that open beside it, for the
//! device a page is sized as and the frame it is drawn in.

use super::super::super::{Control, ControlId, Dropdown, DropdownSection, Face};
use super::size::{all_presets, frame_choice, frame_color_choice};
use crate::property::read;
use crate::{Action, App, Property};

/// The lists the context menu offers for the pages selected: every device
/// size, the frame, and the frame's colour while one is drawn.
pub(crate) fn page_lists(app: &App) -> Vec<Control> {
    let list = |id: &'static str, label: &'static str, content: Vec<DropdownSection>| {
        Control::Dropdown(Dropdown {
            id: ControlId::new(id),
            label: label.into(),
            summary: Face::text(label),
            content,
        })
    };
    let device = ControlId::new("menu.device");
    let sizes = all_presets(&device, read::viewport_preset(app), |index| {
        Action::SetProperty(Property::ViewportPreset(index))
    });
    let mut lists = vec![
        list("menu.device", "Device", sizes),
        list("menu.frame", "Frame", vec![frame_choice(app, "menu.frame")]),
    ];
    if read::any_device_frame(app) {
        let colors = vec![frame_color_choice(app, "menu.frame-color")];
        lists.push(list("menu.frame-color", "Frame color", colors));
    }
    lists
}
