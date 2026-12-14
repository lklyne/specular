//! The left sidebar, as data: the projects and their canvases (ADR 0062),
//! and the Notes and Pages sections of the active canvas.
//!
//! Like [`menus`](crate::menus), this is a pure reading of the [`App`].
//! Every row and control carries the [`Action`] a click on it sends, and
//! the state a renderer would need to keep, whether the sidebar is shown,
//! which sections are folded and which rows are open, is in the session
//! ([`SidebarView`]) and reported here, so whatever draws the sidebar holds
//! none of it.

mod pick;
mod projects;
mod rows;
mod state;

use specular_doc::EntityId;

pub(crate) use self::pick::picked;
pub(crate) use self::projects::project_controls;
pub use self::projects::{OriginRow, ProjectSection};
use self::rows::{Tree, leaves};
pub use self::state::{SidebarAction, SidebarSection, SidebarView};
use crate::panel::{ControlId, Field, FieldSubmit, FieldWidth, Icon, SidebarButton};
use crate::{Action, App, CanvasAction, CanvasId};

/// Everything the sidebar shows.
#[derive(Debug, Clone, PartialEq)]
pub struct SidebarModel {
    /// Whether the sidebar is shown at all.
    pub visible: bool,
    /// What shows or hides it.
    pub(crate) toggle: Action,
    /// The head of the Canvases list.
    pub canvases_head: SectionHead,
    /// The canvases of the space, in its order: each project's in turn.
    pub canvases: Vec<CanvasRow>,
    /// The projects, each with its canvases, in the sidebar's order. Empty
    /// for canvases in no folder.
    pub projects: Vec<ProjectSection>,
    /// What the add button next to the Canvases head sends.
    pub add_canvas: Action,
    /// The head of the Notes section.
    pub notes_head: SectionHead,
    /// The Notes section: everything on the active canvas that is not a
    /// page, front of the stack first.
    pub notes: Vec<SidebarRow>,
    /// The head of the Pages section.
    pub pages_head: SectionHead,
    /// The Pages section: the active canvas's pages, front of the stack
    /// first, each with what is hooked to it.
    pub pages: Vec<SidebarRow>,
    /// The sidebar's own toggle, beside the traffic lights at its top,
    /// while it reaches the window's top edge. Otherwise the tab row has it.
    pub title: Option<SidebarButton>,
    /// Where it is drawn, `[x, top, width]`, for the strip over its right
    /// edge that drags it wider, while it is drawn.
    pub edge: Option<[f32; 3]>,
}

/// The button that shows or hides the sidebar.
pub(crate) fn sidebar_toggle(app: &App) -> SidebarButton {
    let open = app.session.sidebar.shown();
    SidebarButton {
        id: ControlId::new("sidebar.toggle"),
        label: if open {
            "Collapse left panel"
        } else {
            "Expand left panel"
        }
        .into(),
        icon: Icon::PanelLeft,
        open,
        action: Action::Sidebar(SidebarAction::Toggle),
    }
}

/// The head of a section: the title that folds it.
#[derive(Debug, Clone, PartialEq)]
pub struct SectionHead {
    /// Its name.
    pub id: ControlId,
    /// Which section it heads.
    pub(crate) section: SidebarSection,
    /// The title. A folded Canvases list is titled by the active canvas.
    pub title: String,
    /// Whether the section is folded away.
    pub folded: bool,
    /// What a click on the head sends: fold or unfold.
    pub toggle: Action,
}

/// One canvas in the Canvases list.
#[derive(Debug, Clone, PartialEq)]
pub struct CanvasRow {
    /// The row's name.
    pub control: ControlId,
    /// The canvas.
    pub id: CanvasId,
    /// Its name.
    pub label: String,
    /// Whether it is the one the window shows.
    pub active: bool,
    /// How many entities it holds.
    pub entity_count: usize,
    /// The project it is in.
    pub project: crate::ProjectId,
    /// What a click sends: a switch to it.
    pub action: Action,
    /// The field that renames it in place. Its value is the name, and an
    /// empty or unchanged name asks for nothing.
    pub rename: Field,
    /// What removing it sends. Removing the last canvas leaves a fresh one.
    pub(crate) delete: Action,
}

/// One row of the Notes or Pages section.
#[derive(Debug, Clone, PartialEq)]
pub struct SidebarRow {
    /// The row's name, which is unique among the rows shown: a group with
    /// notes and pages has a row in each section.
    pub id: ControlId,
    /// What the row stands for.
    pub(crate) target: RowTarget,
    /// What sort of row it is.
    pub(crate) kind: RowKind,
    /// The text.
    pub label: String,
    /// The glyph before the text.
    pub glyph: Icon,
    /// The text at the row's far end: a group's count, a page's size, a
    /// comment's number of messages.
    pub trailing: Option<String>,
    /// Whether what it stands for is selected, or for a comment, focused.
    pub selected: bool,
    /// Whether it is drawn faded: it is hooked to a document its page has
    /// navigated away from.
    pub dimmed: bool,
    /// Whether the rows inside it are shown, for a row that has any.
    pub expanded: Option<bool>,
    /// What opens or closes it, for a row that has rows inside it.
    pub toggle: Option<Action>,
    /// The rows inside it: a group's members, or what is hooked to a page.
    pub children: Vec<Self>,
    /// What a click sends: select what the row stands for and bring it into
    /// view.
    pub(crate) action: Action,
}

/// What a sidebar row stands for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RowTarget {
    /// An entity of the active canvas.
    Entity(EntityId),
    /// A comment bound to a page.
    Comment(specular_doc::AnnotationId),
}

/// What sort of thing a sidebar row is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowKind {
    /// A group. A group with members in both sections has a row in each.
    Group {
        /// How many items it holds in this section, at any depth.
        entity_count: usize,
    },
    /// A live web page.
    Page,
    /// Plain text or a sticky note.
    Text,
    /// A file: a Document, an image.
    File,
    /// A freehand drawing.
    Drawing {
        /// How many strokes it has.
        strokes: usize,
    },
    /// A shape.
    Shape(specular_doc::ShapeKind),
    /// An open comment on a page.
    Comment {
        /// The comment and its replies.
        messages: usize,
    },
}

/// The sidebar for `app` as it is now.
pub fn sidebar(app: &App) -> SidebarModel {
    let view = &app.session.sidebar;
    // A row is named by its place in the list, from 1: a canvas's id is a
    // hash of its file name in a window and a counter headless, and a
    // script names the same row in both.
    let canvases: Vec<CanvasRow> = (app.space.canvases().iter().enumerate())
        .map(|(index, canvas)| {
            let id = ControlId::new("sidebar.canvas").child(index + 1);
            CanvasRow {
                control: id.clone(),
                id: canvas.id.clone(),
                label: canvas.name.clone(),
                active: canvas.is_active(),
                entity_count: (app.canvas_document(&canvas.id))
                    .map_or(0, |document| document.entities().count()),
                project: canvas.project.clone(),
                action: Action::Canvas(CanvasAction::Switch(canvas.id.clone())),
                rename: Field {
                    id: id.child("name"),
                    label: "Canvas name".into(),
                    caption: None,
                    value: canvas.name.clone(),
                    placeholder: None,
                    width: FieldWidth::Wide,
                    submit: FieldSubmit::CanvasName(canvas.id.clone()),
                },
                delete: Action::Canvas(CanvasAction::Delete(Some(canvas.id.clone()))),
            }
        })
        .collect();
    let head = |section, name: &'static str, title: &str| SectionHead {
        id: ControlId::new("sidebar.head").child(name),
        section,
        title: title.to_owned(),
        folded: view.is_folded(section),
        toggle: Action::Sidebar(SidebarAction::Section(section)),
    };
    let mut canvases_head = head(SidebarSection::Canvases, "canvases", "Canvases");
    if canvases_head.folded
        && let Some(active) = canvases.iter().find(|canvas| canvas.active)
    {
        canvases_head.title.clone_from(&active.label);
    }
    let rows = Tree::new(app).top_rows();
    let projects = projects::sections(app, &canvases);
    SidebarModel {
        visible: view.shown(),
        toggle: Action::Sidebar(SidebarAction::Toggle),
        canvases_head,
        canvases,
        projects,
        add_canvas: Action::Canvas(CanvasAction::New(None)),
        notes_head: head(SidebarSection::Notes, "notes", "Notes"),
        notes: partition(&rows, SidebarSection::Notes, view),
        pages_head: head(SidebarSection::Pages, "pages", "Pages"),
        pages: partition(&rows, SidebarSection::Pages, view),
        title: app.sidebar_holds_title().then(|| sidebar_toggle(app)),
        edge: (app.sidebar_frame()).map(|frame| [frame.x, frame.y, frame.width]),
    }
}

/// The rows of `rows` that belong in `section`, named and opened as that
/// section has them. A group is kept where it has members, with only those
/// members, so a group of notes and pages has a row in each section.
fn partition(rows: &[SidebarRow], section: SidebarSection, view: &SidebarView) -> Vec<SidebarRow> {
    let mut kept = Vec::new();
    for row in rows {
        match row.kind {
            RowKind::Group { .. } => {
                let children = partition(&row.children, section, view);
                if !children.is_empty() {
                    let entity_count = leaves(&children);
                    kept.push(opened(
                        SidebarRow {
                            kind: RowKind::Group { entity_count },
                            trailing: Some(entity_count.to_string()),
                            children,
                            ..row.clone()
                        },
                        section,
                        view,
                    ));
                }
            }
            RowKind::Page => {
                if section == SidebarSection::Pages {
                    kept.push(opened(row.clone(), section, view));
                }
            }
            RowKind::Text
            | RowKind::File
            | RowKind::Drawing { .. }
            | RowKind::Shape(_)
            | RowKind::Comment { .. } => {
                if section == SidebarSection::Notes {
                    kept.push(opened(row.clone(), section, view));
                }
            }
        }
    }
    kept
}

/// `row` and what is inside it named for `section`, with the state of its
/// fold. A group starts closed and a page open (`useState(false)` and
/// `useState(true)` in `SidebarCanvasTree.tsx`).
fn opened(mut row: SidebarRow, section: SidebarSection, view: &SidebarView) -> SidebarRow {
    let name = match &row.target {
        RowTarget::Entity(id) => id.as_str().to_owned(),
        RowTarget::Comment(id) => format!("comment.{}", id.as_str()),
    };
    let section_name = match section {
        SidebarSection::Notes => "notes",
        SidebarSection::Pages => "pages",
        SidebarSection::Canvases => "canvases",
    };
    row.id = ControlId::new("sidebar").child(section_name).child(name);
    let starts_open = match row.kind {
        RowKind::Group { .. } => Some(false),
        RowKind::Page => Some(true),
        RowKind::Text
        | RowKind::File
        | RowKind::Drawing { .. }
        | RowKind::Shape(_)
        | RowKind::Comment { .. } => None,
    };
    if let (Some(starts_open), RowTarget::Entity(entity)) = (starts_open, &row.target) {
        let open = view.is_open(section, entity, starts_open);
        let has_children = !row.children.is_empty();
        row.expanded = has_children.then_some(open);
        row.toggle = has_children.then(|| {
            Action::Sidebar(SidebarAction::Row {
                section,
                entity: entity.clone(),
            })
        });
        if matches!(row.kind, RowKind::Group { .. }) {
            row.glyph = if open { Icon::FolderOpen } else { Icon::Folder };
        }
    }
    row.children = (row.children.iter().cloned())
        .map(|child| opened(child, section, view))
        .collect();
    row
}

/// Starts typing a new name in the sidebar's row for `canvas`, the one
/// rename every route takes, in either sidebar: the menu, a double click,
/// a press on the row's name field by its name. What hides the row is
/// undone first: the sidebar is shown, and the Canvases section and the
/// row's project are unfolded (the app's own sidebar folds every canvas
/// away under a folded Canvases head while section mods are drawn, a
/// mod's under its project's head). A shell drawing the row is then asked
/// to give its field the keys. With no row for the canvas, or no sidebar
/// the layout shows, nothing changes.
pub(crate) fn begin_rename(
    app: &mut App,
    canvas: &crate::CanvasId,
    effects: &mut Vec<crate::Effect>,
) {
    let before = app.session.sidebar.clone();
    if !app.session.sidebar.shown() {
        app.session.sidebar.apply(SidebarAction::Toggle);
    }
    let model = crate::sidebar(app);
    let row = model.canvases.iter().find(|row| row.id == *canvas);
    let Some(row) = row.filter(|_| app.sidebar_frame().is_some()) else {
        app.session.sidebar = before;
        return;
    };
    for unfold in unfolding(&model, row) {
        app.session.sidebar.apply(unfold);
    }
    let field = row.rename.id.clone();
    crate::edit::begin_field(app, &field, effects);
    app.session.sidebar.renaming = Some(canvas.clone());
    // The edit marks the row as renamed; a shell drawing the row types in
    // its own field until it sends `FieldClosed`.
    if app.session.panel.shell_chrome {
        effects.push(crate::Effect::EditField(field));
    }
}

/// What unfolds the sections `row` is folded away in: the Canvases
/// section and its project's.
fn unfolding(model: &SidebarModel, row: &CanvasRow) -> Vec<SidebarAction> {
    let head = &model.canvases_head;
    let canvases = head.folded.then_some(SidebarAction::Section(head.section));
    let project = (model.projects.iter())
        .find(|project| project.id == row.project && project.folded)
        .map(|project| SidebarAction::Project(project.id.clone()));
    canvases.into_iter().chain(project).collect()
}

/// The name field of the canvas a rename is under way for, while that
/// field is the one being edited: what a shell gives the keys to. `None`
/// once the edit ended (Escape, Return, a press elsewhere) or when the
/// canvas's row is no longer the one the edit began on, so a request never
/// reaches another canvas's field.
pub fn renaming_field(app: &App) -> Option<ControlId> {
    let canvas = app.session.sidebar.renaming.as_ref()?;
    let index = (app.space.canvases().iter()).position(|row| row.id == *canvas)?;
    let field = ControlId::new("sidebar.canvas")
        .child(index + 1)
        .child("name");
    let edit = app
        .session
        .editing
        .as_ref()
        .filter(|edit| edit.is_field())?;
    (edit.entity.as_str() == field.as_str()).then_some(field)
}
