//! [`context_menu`]: the menu a right press opens, as a [`ControlsModel`] of
//! choices.
//!
//! It holds the items Electron's menus for a page and for any other canvas
//! item have (`register-canvas-entity-ipc.ts`): back, forward and reload on
//! a page, duplicate, the four stack-order moves and delete, with the labels
//! and keys the bindings give them. The edit and group items round it out
//! to what the menu bar's Edit and Arrange menus offer for the same target.
//! Pages also get lists that open beside the menu: the device and the frame.

use glam::Vec2;
use specular_doc::ItemId;

use super::{
    Choices, Control, ControlId, ControlsModel, DropdownOption, DropdownSection, Face, OptionLayout,
};
use crate::menu::{self, MenuItem};
use crate::{Action, App, CanvasAction, CanvasId, Hit, Tool, groups};

/// What a context menu is about. It closes when its target changes.
#[derive(Debug, Clone, PartialEq)]
pub enum MenuTarget {
    /// A canvas in the sidebar.
    Canvas(CanvasId),
    /// The selected items, as they were when the menu opened.
    Selection(Vec<ItemId>),
    /// Empty canvas.
    Empty,
}

/// The menu a right press on a canvas, an item, or a canvas of the sidebar
/// opened.
#[derive(Debug, Clone, PartialEq)]
pub struct ContextMenu {
    /// What it is about. It closes when that changes.
    pub target: MenuTarget,
    /// Where the pointer was, which is the menu's corner.
    pub at: Vec2,
}

/// Opens the menu for a right press at `screen` that landed on `hit`, when
/// the shell draws one. Returns whether the press was taken.
pub(crate) fn open(app: &mut App, screen: Vec2, hit: &Hit) -> bool {
    app.session.panel.shell_chrome && open_for_press(app, screen, hit)
}

/// Opens the menu for a right press at `screen` that landed on `hit`, after
/// selecting what the press is on: an item that is not selected becomes the
/// selection, one that is keeps it, and empty canvas clears it. Returns
/// whether the press was taken. A press on the entered page belongs to the
/// page, and so does any press while a tool, a drag or a text edit has the
/// pointer.
pub(crate) fn open_for_press(app: &mut App, screen: Vec2, hit: &Hit) -> bool {
    let session = &app.session;
    if session.tool != Tool::Select || session.gesture.is_some() || session.editing.is_some() {
        return false;
    }
    let on = match hit {
        Hit::PageContent { page, .. } if session.focus.page() == Some(page) => return false,
        Hit::PageContent { page: entity, .. }
        | Hit::EntityBody { entity }
        | Hit::GroupLabel { group: entity }
        | Hit::GroupBorder { group: entity } => Some(ItemId::Entity(entity.clone())),
        Hit::Edge { edge } => Some(ItemId::Edge(edge.clone())),
        // A handle and an anchor belong to what is already selected.
        Hit::Handle { .. } | Hit::Anchor { .. } | Hit::Layout(_) => None,
        Hit::Empty => {
            app.session.selection.set([]);
            None
        }
        Hit::Comment { .. } => return false,
    };
    if let Some(item) = on
        && !app.session.selection.contains(&item)
    {
        app.session.selection.set([item]);
    }
    let items = app.session.selection.items().to_vec();
    let target = if items.is_empty() {
        MenuTarget::Empty
    } else {
        MenuTarget::Selection(items)
    };
    app.session.pointer = Some(screen);
    app.session.panel.open = None;
    let menu = ContextMenu { target, at: screen };
    app.session.panel.menu = context_menu(app, &menu.target).map(|_| menu);
    true
}

/// Opens `menu`, closing any list open, unless its target is not there.
pub(crate) fn open_target(app: &mut App, menu: ContextMenu) {
    app.session.panel.open = None;
    app.session.panel.menu = context_menu(app, &menu.target).map(|_| menu);
}

/// An item with the name its control has.
type Entry = (ControlId, MenuItem);

/// One section of the menu: items run together, set apart from the next
/// section by a line.
type Section = Vec<Entry>;

/// The name of an item: `menu.` and its label in lower case, joined by
/// dashes.
fn named(item: MenuItem) -> Entry {
    let slug = item.label.to_lowercase().replace(' ', "-");
    (ControlId::new("menu").child(slug), item)
}

fn option((id, item): Entry) -> DropdownOption {
    DropdownOption {
        id,
        label: item.label.clone(),
        face: Face::text(item.label),
        trailing: None,
        fields: Vec::new(),
        chord: item.chord,
        selected: false,
        enabled: item.enabled,
        action: item.action,
    }
}

fn sections(app: &App, target: &MenuTarget) -> Option<Vec<Section>> {
    match target {
        MenuTarget::Canvas(id) => canvas(app, id),
        MenuTarget::Selection(items) => (items.as_slice() == app.session.selection.items())
            .then(|| selection(app))
            .filter(|sections| !sections.is_empty()),
        MenuTarget::Empty => Some(empty(app)),
    }
}

fn canvas(app: &App, id: &CanvasId) -> Option<Vec<Section>> {
    let row = crate::sidebar(app)
        .canvases
        .into_iter()
        .find(|row| row.id == *id)?;
    let label = |name| crate::command(name).map_or("", |spec| spec.label);
    let item = |part: &str, label: &'static str, action| {
        let item = MenuItem {
            label: label.into(),
            action,
            chord: None,
            enabled: true,
            checked: None,
        };
        (row.control.child("menu").child(part), item)
    };
    Some(vec![vec![
        item(
            "rename",
            label("canvas.begin-rename"),
            Action::Canvas(CanvasAction::BeginRename(Some(row.id.clone()))),
        ),
        item("delete", label("canvas.delete"), row.delete.clone()),
    ]])
}

/// The items of the registry commands `names`, in order, leaving out what
/// the shell cannot host.
fn commands(app: &App, names: &[&str]) -> Section {
    (names.iter())
        .filter_map(|name| menu::command_item(app, name))
        .filter(|item| app.caps.allows(&item.action))
        .map(named)
        .collect()
}

fn empty(app: &App) -> Vec<Section> {
    vec![
        commands(app, &["edit.paste"]),
        commands(app, &["edit.select-all"]),
    ]
}

/// The items for what is selected: the page's history, the clipboard and
/// duplicate for entities, the stack order, grouping and annotating, delete.
fn selection(app: &App) -> Vec<Section> {
    let selection = &app.session.selection;
    let entities = selection.entities().count();
    let page = app.caps.pages
        && selection
            .single_entity()
            .and_then(|id| app.document.entity(id))
            .is_some_and(|it| crate::app::is_page(app, it));
    let mut sections: Vec<Section> = Vec::new();
    if page {
        sections.push(
            ["page.back", "page.forward", "page.reload"]
                .into_iter()
                .filter_map(|name| menu::page_command_item(app, name))
                .map(named)
                .collect(),
        );
    }
    if entities > 0 {
        sections.push(commands(
            app,
            &["edit.cut", "edit.copy", "edit.paste", "edit.duplicate"],
        ));
    }
    sections.push(commands(
        app,
        &[
            "arrange.bring-forward",
            "arrange.send-backward",
            "arrange.bring-to-front",
            "arrange.send-to-back",
        ],
    ));
    let mut arrange = Vec::new();
    if entities > 1 {
        arrange.push("arrange.group");
    }
    if groups::lone_group(app).is_some() {
        arrange.push("arrange.ungroup");
    }
    if entities > 0 {
        arrange.push("comment.annotate-selection");
    }
    if !arrange.is_empty() {
        sections.push(commands(app, &arrange));
    }
    sections.push(commands(app, &["edit.delete"]));
    sections
}

/// Whether everything selected is a page.
fn only_pages(app: &App) -> bool {
    let selection = &app.session.selection;
    let pages = (selection.entities())
        .filter_map(|id| app.document.entity(id))
        .filter(|entity| crate::app::is_page(app, entity))
        .count();
    pages > 0 && pages == selection.items().len()
}

/// The menu for `target`, or `None` once the
/// target has changed or gone: a selection that is no longer the one the menu
/// was opened on, a canvas that was removed.
pub fn context_menu(app: &App, target: &MenuTarget) -> Option<ControlsModel> {
    let mut content: Vec<DropdownSection> = sections(app, target)?
        .into_iter()
        .map(|items| DropdownSection::Options {
            layout: OptionLayout::List,
            options: items.into_iter().map(option).collect(),
        })
        .collect();
    if matches!(target, MenuTarget::Selection(_)) && app.caps.pages && only_pages(app) {
        // Under the page's own section when the menu has one.
        let at = usize::from(app.session.selection.single_entity().is_some());
        content.insert(
            at.min(content.len()),
            DropdownSection::Controls(super::dock::page_lists(app)),
        );
    }
    let id = ControlId::new("menu");
    Some(ControlsModel {
        controls: vec![Control::Choices(Choices {
            label: "Menu".into(),
            content,
            id,
        })],
    })
}
