//! The two models themselves: the toolbar, and a set of controls. Their
//! controls are in [`model`](super::model).

use serde::Serialize;
use specular_doc::Color;

use super::model::{Button, Control, Dropdown, DropdownSection, Label};
use super::{ControlId, Field, Icon};
use crate::{Action, Chord, Tool, ToolsPlace};

/// A tool button of the toolbar.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ToolButton {
    /// Its name.
    pub id: ControlId,
    /// The tool it arms.
    #[serde(skip)]
    pub(crate) tool: Tool,
    /// What it is called.
    pub label: Label,
    /// The glyph.
    pub icon: Icon,
    /// What the glyph is painted in, for the tools whose glyph shows their
    /// current color.
    pub tint: Option<Color>,
    /// Whether the tool is the active one.
    pub active: bool,
    /// The key that arms the tool.
    pub chord: Option<Chord>,
    /// What pressing it does: arm the tool, or put it down when it is one
    /// that a second press puts down.
    #[serde(skip)]
    pub action: Action,
}

/// One block of the toolbar. Blocks are set apart from each other.
#[derive(Debug, Clone, PartialEq)]
pub enum ToolbarSection {
    /// Tool buttons.
    Tools(Vec<ToolButton>),
    /// The zoom readout, which opens the zoom levels.
    Zoom(Dropdown),
}

/// The zoom readout is written as its id alone. Its face and its levels'
/// checks follow the camera, and the camera stays out of the keyed state
/// so a pan or a pinch moves no key: whatever shows the zoom is the host's.
impl Serialize for ToolbarSection {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeMap as _;
        let mut map = serializer.serialize_map(Some(1))?;
        match self {
            Self::Tools(tools) => map.serialize_entry("tools", tools)?,
            Self::Zoom(readout) => {
                map.serialize_entry("zoom", &serde_json::json!({ "id": readout.id }))?;
            }
        }
        map.end()
    }
}

/// A button of the toolbar that shows and hides a side panel.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SidebarButton {
    /// Its name.
    pub id: ControlId,
    /// What it is called: it says what pressing it does.
    pub label: Label,
    /// The glyph.
    pub icon: Icon,
    /// Whether the panel is shown.
    pub open: bool,
    /// What pressing it does.
    #[serde(skip)]
    pub action: Action,
}

/// The Share button at the right end of the tab row, and the popover it
/// opens.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ShareButton {
    /// Its name.
    pub id: ControlId,
    /// Which link it shows and copies: the one to view, comment or edit.
    pub access: Dropdown,
    /// Generate link, until the canvas has links: off while they are made.
    pub generate: Option<Button>,
    /// The link for the access picked, once there is one.
    pub link: Option<Label>,
    /// Copies the link, beside it.
    pub copy: Option<Button>,
    /// How the publish goes ("Uploading 3 of 7…", "Up to date"), or why it
    /// failed.
    pub note: Option<Label>,
    /// Whether a publish is running: the links being made or the uploads
    /// going, shown with a spinner.
    pub busy: bool,
    /// Stop sharing, while the canvas is shared: its links stop working.
    pub stop: Option<Button>,
}

/// The toolbar's theme button, which flips the theme between light and
/// dark.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ThemeButton {
    /// Its name.
    pub id: ControlId,
    /// What it is called: what pressing it does.
    pub label: Label,
    /// The glyph of what is drawn now.
    pub icon: Icon,
    /// What pressing it does: draw the other, as a fixed choice or by
    /// following the system again.
    #[serde(skip)]
    pub action: Action,
}

/// The toolbar as it is now.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ToolbarModel {
    /// The button for the right panel, at the right edge. Only a shell that
    /// has a right panel gets one.
    pub chat: Option<SidebarButton>,
    /// The button for the sidebar, after the traffic lights, while the
    /// layout has a sidebar that is not shown up to the window's top (which
    /// then holds it).
    pub sidebar: Option<SidebarButton>,
    /// Whether the tab row holds the traffic lights: the sidebar does while
    /// it is shown up to the window's top, and a layout that hides them
    /// leaves no room for them.
    pub lights: bool,
    /// The Share button, just before the right panel's.
    #[serde(skip)]
    pub share: ShareButton,
    /// The theme button, just before the zoom readout.
    pub theme: ThemeButton,
    /// The blocks, left to right.
    pub sections: Vec<ToolbarSection>,
    /// Where the tools' ribbon is now ([`crate::App::tools_place`]).
    pub tools: ToolsPlace,
    /// How the tab showing looks at its item, at the right end: a toggle
    /// Minimize, then a toggle for each lens. On the Canvas tab, the
    /// button that opens the one page or Document selected in a tab, or
    /// nothing.
    pub view: Vec<Control>,
}

impl ToolbarModel {}

/// A set of controls shown together: the dock's row for the tool in hand
/// or the selection, or the one list of choices that is a context menu.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ControlsModel {
    /// Its controls in order, with a separator between groups.
    pub controls: Vec<Control>,
}

impl ControlsModel {
    /// The field named `id`, in a row or a list's rows.
    pub fn field(&self, id: &str) -> Option<&Field> {
        fn find<'a>(controls: &'a [Control], id: &str) -> Option<&'a Field> {
            controls.iter().find_map(|control| match control {
                Control::Field(field) if field.id.as_str() == id => Some(field),
                Control::Dropdown(Dropdown { content, .. }) => {
                    (content.iter()).find_map(|section| match section {
                        DropdownSection::Controls(controls) => find(controls, id),
                        DropdownSection::Options { options, .. } => (options.iter())
                            .flat_map(|option| &option.fields)
                            .find(|field| field.id.as_str() == id),
                    })
                }
                Control::Button(_)
                | Control::Toggle(_)
                | Control::Swatches(_)
                | Control::Stepper(_)
                | Control::Field(_)
                | Control::Choices(_)
                | Control::Separator => None,
            })
        }
        find(&self.controls, id)
    }
}
