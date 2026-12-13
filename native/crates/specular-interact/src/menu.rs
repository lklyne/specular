//! The menu bar's Canvas, Edit, Arrange, Comment, Page, Tools and View
//! menus, as data.
//!
//! Each item is a command of the registry, which gives its label and its
//! [`Action`]. It takes its shortcut from the row of
//! [`BINDINGS`] that runs the same action, so a menu and the keyboard cannot
//! disagree. The shell turns the model into native menus and sends the
//! action of a chosen item back as an [`Event::Action`](crate::Event).

use std::borrow::Cow;

use specular_doc::ItemId;

use crate::commands::{Run, command};
use crate::{
    Action, App, BINDINGS, Binding, CanvasAction, Chord, Context, PageState, Tool, groups,
    page_state,
};

/// One menu of the menu bar.
#[derive(Debug, Clone, PartialEq)]
pub struct Menu {
    /// The title in the menu bar.
    pub title: &'static str,
    /// The items, top to bottom.
    pub entries: Vec<MenuEntry>,
}

/// One row of a menu.
#[derive(Debug, Clone, PartialEq)]
pub enum MenuEntry {
    /// Something to choose.
    Item(MenuItem),
    /// A dividing line.
    Separator,
}

/// A menu item that runs an [`Action`].
#[derive(Debug, Clone, PartialEq)]
pub struct MenuItem {
    /// The text.
    pub label: Cow<'static, str>,
    /// What choosing it does.
    pub action: Action,
    /// The key that does the same, from the binding table.
    pub chord: Option<Chord>,
    /// Whether it can be chosen now.
    pub enabled: bool,
    /// For an item with a check mark, whether it is checked.
    pub checked: Option<bool>,
}

/// The first row of the binding table that runs `action`.
pub(crate) fn binding_of(action: &Action) -> Option<&'static Binding> {
    BINDINGS.iter().find(|binding| binding.action == *action)
}

/// The registry command `name` as the label and action of a menu item.
/// `None` for a name the registry lacks or a command that needs arguments.
fn named(name: &str) -> Option<(&'static str, Action)> {
    let spec = command(name)?;
    match spec.plain()? {
        Run::Action(action) => Some((spec.label, action)),
        Run::Shell(_) | Run::Api(_) => None,
    }
}

/// How a menu's items are enabled and keyed.
type Make = fn(&App, &'static str, Action) -> MenuItem;

/// The rows of a menu from registry names, with `""` for a line.
fn rows(app: &App, names: &[&str], make: Make) -> Vec<MenuEntry> {
    (names.iter())
        .filter_map(|&name| match name {
            "" => Some(MenuEntry::Separator),
            name => named(name).map(|(label, action)| MenuEntry::Item(make(app, label, action))),
        })
        .collect()
}

/// The registry command `name` as a menu item, enabled by the context and
/// target of its binding.
pub(crate) fn command_item(app: &App, name: &str) -> Option<MenuItem> {
    named(name).map(|(label, action)| item(app, label, action))
}

/// The registry command `name` as an item of the Page menu.
pub(crate) fn page_command_item(app: &App, name: &str) -> Option<MenuItem> {
    named(name).map(|(label, action)| page_menu_item(app, label, action))
}

/// The Edit menu's commands, top to bottom, with `""` for a line.
const EDIT: &[&str] = &[
    "edit.undo",
    "edit.redo",
    "",
    "edit.cut",
    "edit.copy",
    "edit.paste",
    "edit.duplicate",
    "edit.delete",
    "",
    "edit.select-all",
];
/// The Arrange menu's commands.
const ARRANGE: &[&str] = &[
    "arrange.bring-forward",
    "arrange.send-backward",
    "arrange.bring-to-front",
    "arrange.send-to-back",
    "",
    "arrange.group",
    "arrange.ungroup",
    "arrange.auto-layout",
];
/// The Comment menu's commands.
const COMMENT: &[&str] = &[
    "comment.annotate-selection",
    "comment.resolve",
    "comment.delete",
];
/// The View menu's commands.
const VIEW: &[&str] = &[
    "view.zoom-in",
    "view.zoom-out",
    "view.zoom-reset",
    "view.zoom-to-fit",
    "",
    "view.toggle-sidebar",
    "layout.switch",
];

/// The Canvas, Edit, Arrange, Comment, Page, Tools and View menus for `app`
/// as it is now. The Canvas menu ends in the space's canvases, so its
/// entries change with the space. In every other menu the entries and
/// their order never change, only `enabled` and `checked`.
pub fn menus(app: &App) -> Vec<Menu> {
    let mut canvas = rows(
        app,
        &["canvas.new", "canvas.duplicate", "canvas.delete", ""],
        item,
    );
    canvas.extend(app.space.canvases().iter().map(|canvas| {
        let mut item = self::item(
            app,
            "",
            Action::Canvas(CanvasAction::Switch(canvas.id.clone())),
        );
        item.label = Cow::Owned(canvas.name.clone());
        item.checked = Some(canvas.is_active());
        MenuEntry::Item(item)
    }));
    let edit = rows(app, EDIT, edit_item);
    let arrange = rows(app, ARRANGE, item);
    let comment = rows(app, COMMENT, item);
    let tools = Tool::ALL
        .into_iter()
        .map(|tool| {
            let mut item = self::item(app, tool_label(tool), tool_action(tool));
            item.checked = Some(app.session.tool == tool);
            MenuEntry::Item(item)
        })
        .collect();
    let view = rows(app, VIEW, item);
    vec![
        Menu {
            title: "Canvas",
            entries: canvas,
        },
        Menu {
            title: "Edit",
            entries: edit,
        },
        Menu {
            title: "Arrange",
            entries: arrange,
        },
        Menu {
            title: "Comment",
            entries: comment,
        },
        Menu {
            title: "Page",
            entries: page_entries(app),
        },
        Menu {
            title: "Tools",
            entries: tools,
        },
        Menu {
            title: "View",
            entries: view,
        },
    ]
}

/// The Page menu: a new page in its own tab, closing the tab showing, then
/// what the page in the dock can be asked.
fn page_entries(app: &App) -> Vec<MenuEntry> {
    let mut entries = rows(app, &["page.new-tab", "tab.close"], item);
    entries.extend(rows(
        app,
        &[
            "page.edit-address",
            "",
            "page.back",
            "page.forward",
            "page.reload",
            "page.stop",
            "",
            "page.frame",
            "page.frame-color",
            "page.rotate",
            "page.scheme",
        ],
        page_menu_item,
    ));
    entries
}

/// An Edit menu item that follows the focus: inside an entered page it is
/// the page's command, under the same key, and always enabled, since only
/// the page knows whether it has anything to undo or copy.
fn edit_item(app: &App, label: &'static str, action: Action) -> MenuItem {
    let canvas = item(app, label, action);
    let edit = crate::page_edit(&canvas.action).filter(|_| Context::EnteredPage.holds(app));
    match edit {
        Some(edit) => MenuItem {
            enabled: true,
            action: Action::PageEdit(edit),
            ..canvas
        },
        None => canvas,
    }
}

/// `action` as an item, enabled by the context and target of its binding.
pub(crate) fn item(app: &App, label: &'static str, action: Action) -> MenuItem {
    let binding = binding_of(&action);
    // An item with no key works where the plain canvas keys do.
    let context = binding.map_or(Context::Canvas, |binding| binding.context);
    MenuItem {
        label: Cow::Borrowed(label),
        chord: app.keymap.chord_for(&action, binding),
        enabled: context.holds(app) && app.session.gesture.is_none() && has_target(app, &action),
        checked: None,
        action,
    }
}

/// An item of the Page menu. It works on a selected page as well as an
/// entered one, whatever its key's context, and shows a key only where the
/// key does the same in both: the bracket keys restack a selected page.
fn page_menu_item(app: &App, label: &'static str, action: Action) -> MenuItem {
    let chord = binding_of(&action)
        .filter(|binding| matches!(binding.context, Context::PageTarget | Context::FrameTarget))
        .map(|binding| binding.chord);
    MenuItem {
        label: Cow::Borrowed(label),
        chord,
        enabled: Context::PageTarget.holds(app)
            && app.session.gesture.is_none()
            && has_target(app, &action),
        checked: None,
        action,
    }
}

/// Whether `action` has something to act on, in a shell that hosts it.
pub(crate) fn has_target(app: &App, action: &Action) -> bool {
    if !app.caps.allows(action) {
        return false;
    }
    let selection = &app.session.selection;
    match action {
        Action::Undo => app.session.editing.is_some() || app.can_undo(),
        Action::Redo => app.session.editing.is_some() || app.can_redo(),
        Action::Cut | Action::Copy | Action::Duplicate => {
            (selection.items().iter()).any(|item| matches!(item, ItemId::Entity(_)))
        }
        Action::Delete => !selection.is_empty() || app.session.focused_comment.is_some(),
        Action::ResolveComment(_) | Action::DeleteComment(_) => {
            app.session.focused_comment.is_some()
        }
        Action::BringForward | Action::SendBackward | Action::BringToFront | Action::SendToBack => {
            !selection.is_empty()
        }
        Action::AnnotateSelection => selection.entities().next().is_some(),
        Action::Arrange(_) | Action::Group => selection.entities().nth(1).is_some(),
        Action::Ungroup | Action::GroupLayout(_) | Action::GroupGap(_) => {
            groups::lone_group(app).is_some()
        }
        Action::AutoLayout => {
            groups::lone_group(app).is_some() || selection.entities().nth(1).is_some()
        }
        Action::CloseTab(None) => app.shown_item().is_some(),
        Action::CloseTab(Some(item)) => app.session.tabs.order.contains(item),
        Action::SelectAll | Action::ZoomToFit => app.document.entities().next().is_some(),
        // Choosing the canvas already showing is harmless, and its item
        // has to stay enabled to keep its check mark readable.
        Action::Canvas(_)
        | Action::Project(_)
        | Action::Chat(_)
        | Action::Repo(_)
        | Action::Space(_)
        | Action::Setting(_)
        | Action::Share(_)
        | Action::Cancel
        | Action::SetTool(_)
        | Action::SetToolDefault(_)
        | Action::SetTheme(_)
        | Action::SetToolVariant(_)
        | Action::Select(_)
        | Action::Reveal { .. }
        | Action::RevealComment(_)
        | Action::Sidebar(_)
        | Action::SetCamera(_)
        | Action::Follow(_)
        | Action::FocusComment(_)
        | Action::Show(_)
        | Action::OpenTab(_)
        | Action::PrepareShow(_)
        | Action::SetLens(_)
        | Action::ShowOthers(_)
        | Action::ShowNext
        | Action::ShowPrevious
        | Action::NewPageTab
        | Action::Nudge { .. }
        | Action::AddItem(_)
        | Action::PressControl(_)
        | Action::Layout(_)
        | Action::Overlay(_)
        | Action::OpenMenu(_)
        | Action::DismissNotice(_)
        | Action::Mod(_)
        | Action::Paste
        | Action::ZoomIn
        | Action::ZoomOut
        | Action::ZoomReset
        | Action::ZoomTo(_) => true,
        Action::SetProperty(property) => property.applies_to(app),
        Action::StepPage(step) => step.next(app).applies_to(app),
        Action::Format(_) => app.session.editing.is_some(),
        Action::PageBack => page_can(app, |state| state.can_go_back),
        Action::PageForward => page_can(app, |state| state.can_go_forward),
        Action::PageStop => page_can(app, |state| state.loading),
        Action::PageEdit(_) => Context::EnteredPage.holds(app),
        Action::PageReload => page_state::target(app).is_some(),
        Action::PageNavigate(_) | Action::EditPageUrl => !page_state::addressed(app).is_empty(),
        Action::ToggleSync => app.selection_synced().is_some(),
    }
}

/// Whether the page a navigation action is for has said `allowed`.
fn page_can(app: &App, allowed: fn(&PageState) -> bool) -> bool {
    page_state::target(app)
        .and_then(|page| app.page_state(page))
        .is_some_and(allowed)
}

/// What a tool's menu item runs: the action its key runs, so the two cannot
/// differ, or a plain switch for a tool with no key.
pub(crate) fn tool_action(tool: Tool) -> Action {
    let bound = BINDINGS.iter().find(|binding| match &binding.action {
        Action::SetTool(bound) => *bound == tool,
        Action::SetToolVariant(patch) => patch.tool() == tool,
        _ => false,
    });
    bound.map_or(Action::SetTool(tool), |binding| binding.action.clone())
}

pub(crate) const fn tool_label(tool: Tool) -> &'static str {
    match tool {
        Tool::Select => "Select",
        Tool::AddPage => "Page",
        Tool::AddText => "Text",
        Tool::AddSticky => "Sticky note",
        Tool::AddDocument => "Document",
        Tool::AddShape => "Shape",
        Tool::Draw => "Draw",
        Tool::Comment => "Comment",
        Tool::Inspect => "Inspect",
        Tool::Mod(_) => "Mod tool",
    }
}
