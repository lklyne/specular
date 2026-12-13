//! [`Viewer`]: the app, driven by a browser, as the share link allows: to
//! look, to comment, or to edit the live canvas.
//!
//! The canvas is the desktop app's own [`App`], fed the browser's input as
//! [`Event`]s and answered for what it asks with what the published bundle
//! holds: a page is its snapshot, an image or a Document is its published
//! file, and a page asked what element is under a point has none. Nothing
//! here touches the GPU; what has to reach the renderer comes out as
//! [`Upload`]s.
//!
//! What input may do is the [`Policy`]: the link's [`Access`], and for an
//! edit link whether the room has given it the canvas yet.
//!
//! - To view or comment, input is filtered first: in pan mode a drag moves
//!   the camera and a click only focuses a comment, and keys reach the app
//!   only while a comment is being written. After every input the canvas is
//!   checked against the last one accepted, so whatever slips through is
//!   put back: an entity, an edge or the stack order that changed, or a
//!   comment that was edited or removed. A comment that is new is kept,
//!   when the link allows comments, and goes out through
//!   [`Viewer::take_new_comments`].
//! - To edit, input reaches the app as on the desktop, keys through its
//!   bindings, and its changes go to the live room through
//!   [`Viewer::take_live_updates`]. The middle button still pans.
//!
//! The server's comments are guest comments either way (ADR 0065): drawn on
//! the canvas, never sent to the room.
//!
//! An HTML file published with its site is not a snapshot: the page frames
//! the live site over the canvas where the page is, placed by
//! [`Viewer::site_frames`]. A site takes no input until it is clicked, so a
//! drag over it still pans; a click elsewhere or Escape lets it go.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

mod chrome;
mod comments;
mod edit;
mod effects;
mod files;
mod guests;
mod input;
mod live;
mod local;
mod notes;
mod pages;
mod sites;

pub use files::{AssetUpload, MAX_UPLOAD_BYTES};
pub use guests::GuestChange;
pub use pages::SvgJob;
pub use sites::SiteFrame;

use self::pages::Host;

use glam::Vec2;
use specular_core::{CpuFrame, CssSize, PageId, PixelSize, PointerEventKind};
use specular_doc::{Annotation, CanvasError, Document, EntityId};
use specular_interact::{
    Action, App, Appearance, Event, ImageKey, PointerInput, ShellCaps, TextMeasure, Tool, update,
};

use crate::{Access, Policy};

/// What a press on the canvas does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode {
    /// A drag pans and a click focuses the comment under it. To edit, the
    /// app's select tool.
    #[default]
    Pan,
    /// The app's comment tool: a click comments on a point, a drag on a
    /// region.
    Comment,
}

/// What the renderer has to be given.
#[derive(Debug)]
pub enum Upload {
    /// A page's snapshot, shown as its only frame.
    PageFrame {
        /// The renderer's page.
        page: PageId,
        /// The CSS size the page is laid out at.
        viewport: CssSize,
        /// Premultiplied BGRA texels.
        frame: CpuFrame,
    },
    /// A page is no longer shown.
    ClosePage(PageId),
    /// A decoded image: straight-alpha RGBA, `size.width * 4` bytes a row.
    Image {
        /// The texture's key.
        key: ImageKey,
        /// Its size.
        size: PixelSize,
        /// The texels.
        rgba: Vec<u8>,
    },
    /// An image is no longer shown.
    DropImage(ImageKey),
}

/// Why a viewer could not be made.
#[derive(Debug, thiserror::Error)]
pub enum ViewerError {
    /// The published `.canvas` could not be read.
    #[error("the canvas could not be read: {0:?}")]
    Canvas(CanvasError),
    /// A comment from the server is not an annotation.
    #[error("a comment could not be read: {0}")]
    Comment(#[from] serde_json::Error),
}

/// A press in pan mode.
#[derive(Debug, Clone, Copy)]
struct Press {
    start: Vec2,
    last: Vec2,
    moved: bool,
}

/// See the module docs.
#[derive(Debug)]
pub struct Viewer {
    app: App,
    access: Access,
    mode: Mode,
    /// The canvas as last accepted. Input that changes anything else is put
    /// back to it.
    accepted: Document,
    /// The published files by the path the canvas writes them with.
    files: HashMap<String, Arc<[u8]>>,
    /// Whether every published file has arrived, so one not among them is
    /// missing rather than late.
    files_complete: bool,
    /// Each page's snapshot PNG.
    snapshots: HashMap<EntityId, Arc<[u8]>>,
    /// The paths of the files published as live sites.
    sites: HashSet<String>,
    /// The site that takes the pointer.
    active_site: Option<EntityId>,
    hosts: HashMap<EntityId, Host>,
    next_page: u64,
    /// Images to answer once their files arrive, with the device pixels an
    /// svg is drawn at when the app asked for a size.
    images_waiting: Vec<(ImageKey, String, Option<PixelSize>)>,
    /// Svgs for the page to draw, and the ones it is drawing.
    svg_jobs: Vec<SvgJob>,
    svgs_drawing: HashSet<ImageKey>,
    notes_waiting: Vec<String>,
    /// Files dropped here and files fetched by hash.
    transfers: files::Transfers,
    /// Where the tags of the Documents made here are drawn from.
    note_tags: u64,
    uploads: Vec<Upload>,
    /// The comments the server holds, shown as guests over the canvas's
    /// own. One with the id of the canvas's own comment is the newer.
    remote: Vec<Annotation>,
    /// Comments made here that the server has yet to list.
    posted: Vec<Annotation>,
    /// Comments made here that have yet to be sent.
    outbox: Vec<Annotation>,
    /// An edit link's updates for the live room that have yet to be sent.
    live_out: Vec<Vec<u8>>,
    /// Where the pointer is, for the live room, while it has yet to be sent.
    presence_out: Option<String>,
    /// An edit link's changes to the server's comments, yet to be sent.
    guest_out: Vec<GuestChange>,
    /// The palette last given to the page, by its hash.
    chrome_shown: Option<u64>,
    /// The field the app asked to be given the keys.
    edit_field: Option<String>,
    clipboard: local::Clipboard,
    /// The tool defaults as JSON, changed since the page last kept them.
    tool_defaults_out: Option<String>,
    /// The server's list waited for a draft to close before it was shown.
    comments_waiting: bool,
    press: Option<Press>,
    viewport: Option<Vec2>,
    /// Device pixels to a logical pixel.
    scale: f32,
    cursor: specular_core::Cursor,
    /// Whether something changed that a frame has not shown yet.
    dirty: bool,
}

impl Viewer {
    /// Opens the published `.canvas` text. `id_seed` starts the ids of the
    /// comments made here; pass something random, since every viewer of the
    /// canvas draws from its own.
    pub fn new(canvas: &str, access: Access, id_seed: u64) -> Result<Self, ViewerError> {
        let document = Document::from_canvas_str(canvas).map_err(ViewerError::Canvas)?;
        let mut viewer = Self {
            app: App::new(id_seed),
            access,
            mode: Mode::Pan,
            accepted: document.clone(),
            files: HashMap::new(),
            files_complete: false,
            snapshots: HashMap::new(),
            sites: HashSet::new(),
            active_site: None,
            hosts: HashMap::new(),
            next_page: 1,
            images_waiting: Vec::new(),
            svg_jobs: Vec::new(),
            svgs_drawing: HashSet::new(),
            notes_waiting: Vec::new(),
            transfers: files::Transfers::default(),
            note_tags: id_seed,
            uploads: Vec::new(),
            remote: Vec::new(),
            posted: Vec::new(),
            outbox: Vec::new(),
            live_out: Vec::new(),
            presence_out: None,
            guest_out: Vec::new(),
            chrome_shown: None,
            edit_field: None,
            clipboard: local::Clipboard::default(),
            tool_defaults_out: None,
            comments_waiting: false,
            press: None,
            viewport: None,
            scale: 1.0,
            cursor: specular_core::Cursor::Default,
            dirty: true,
        };
        viewer.app.set_share_client(id_seed);
        // A browser hosts no live page, inspector, space folder or agent.
        // An edit link makes Documents and takes dropped files, whose text
        // and bytes reach the space folder through the room.
        let edits = access == Access::Edit;
        viewer.send(Event::ShellCaps(ShellCaps {
            notes: edits,
            files: edits,
            ..ShellCaps::NONE
        }));
        // An edit link's page draws the app's palette over the canvas.
        if access == Access::Edit {
            viewer.send(Event::FloatingChrome);
        }
        viewer.send(Event::DocumentOpened(Box::new(document)));
        viewer.accept();
        Ok(viewer)
    }

    fn can_comment(&self) -> bool {
        self.access.can_comment()
    }

    /// What input may do now.
    pub fn policy(&self) -> Policy {
        Policy::of(self.access, self.is_live())
    }

    /// The app as it stands, for the scene.
    pub fn app(&self) -> &App {
        &self.app
    }

    /// Lays text out with the renderer's own fonts, so a comment's caret
    /// sits where its glyphs are drawn.
    pub fn set_text_measure(&mut self, measure: Arc<dyn TextMeasure>) {
        self.app.set_text_measure(measure);
    }

    /// The canvas element is `viewport` logical pixels, each `scale` device
    /// pixels. The first size fits the canvas in it.
    pub fn resize(&mut self, viewport: Vec2, scale: f32) {
        let first = self.viewport.is_none();
        self.viewport = Some(viewport);
        self.scale = scale;
        self.send(Event::ViewportResized(viewport));
        if first {
            self.act(Action::ZoomToFit);
        }
    }

    /// Whether the canvas has to be drawn again. Reading it clears it.
    pub fn take_dirty(&mut self) -> bool {
        std::mem::take(&mut self.dirty)
    }

    /// The cursor the canvas wants under the pointer.
    pub fn cursor(&self) -> specular_core::Cursor {
        if self.press.is_some_and(|press| press.moved) {
            specular_core::Cursor::Grabbing
        } else if self.mode == Mode::Pan && self.policy() != Policy::Edit {
            match self.cursor {
                specular_core::Cursor::Pointer => specular_core::Cursor::Pointer,
                _ => specular_core::Cursor::Grab,
            }
        } else {
            self.cursor
        }
    }

    /// What a press does now.
    pub fn mode(&self) -> Mode {
        // To edit, keys pick tools too; any but the comment tool is the
        // pan button's.
        if self.policy() == Policy::Edit {
            return if self.app.session().tool == Tool::Comment {
                Mode::Comment
            } else {
                Mode::Pan
            };
        }
        self.mode
    }

    /// Switches what a press does. Commenting needs a link that allows it;
    /// without one this returns `false` and nothing changes.
    pub fn set_mode(&mut self, mode: Mode) -> bool {
        if mode == Mode::Comment && !self.can_comment() {
            return false;
        }
        self.mode = mode;
        self.press = None;
        self.set_active_site(None);
        let tool = match mode {
            Mode::Pan => Tool::Select,
            Mode::Comment => Tool::Comment,
        };
        self.act(Action::SetTool(tool));
        true
    }

    /// A published file arrived: an image or a markdown file the canvas
    /// names, by the path it writes.
    pub fn add_file(&mut self, path: &str, bytes: Vec<u8>) {
        self.files.insert(path.to_owned(), bytes.into());
        self.answer_waiting();
    }

    /// Every published file has arrived. One still asked for is missing.
    pub fn files_complete(&mut self) {
        self.files_complete = true;
        self.answer_waiting();
    }

    /// What the renderer has to be given since the last call.
    pub fn take_uploads(&mut self) -> Vec<Upload> {
        std::mem::take(&mut self.uploads)
    }

    /// The wall clock, once a frame.
    pub fn tick(&mut self, unix_ms: u64) {
        self.send(Event::Tick { unix_ms });
        if self.comments_waiting && self.app.comment_draft().is_none() {
            self.show_comments();
        }
    }

    /// Draws the canvas in the dark theme or the light, as the browser
    /// prefers. A canvas follows the system the way the app's does.
    pub fn set_dark(&mut self, dark: bool) {
        self.send(Event::SystemAppearance(if dark {
            Appearance::Dark
        } else {
            Appearance::Light
        }));
    }

    fn act(&mut self, action: Action) {
        self.input(Event::Action(action));
    }

    /// Sends input from the viewer, then, unless it may edit, holds the
    /// canvas to what it may change.
    fn input(&mut self, event: Event) {
        if self.policy() == Policy::Edit {
            self.send(event);
            self.note_guest_changes();
            return;
        }
        let checks = !matches!(
            event,
            Event::Pointer(PointerInput {
                kind: PointerEventKind::Move | PointerEventKind::Leave,
                ..
            }) | Event::Wheel(_)
        ) || self.app.session().gesture.is_some();
        self.send(event);
        if checks {
            self.hold();
        }
    }

    fn accept(&mut self) {
        self.accepted = self.app.document().clone();
    }

    /// Sends `event` and runs what it asks for, and what that asks for.
    fn send(&mut self, event: Event) {
        // A canvas that reads its own markdown back, or fits a Document to
        // its text, changes without input: that is accepted as it comes.
        let unprompted = matches!(
            event,
            Event::Note { .. } | Event::Image { .. } | Event::NoteLayouts(_)
        );
        let mut queue = vec![event];
        while let Some(event) = queue.pop() {
            self.dirty |= !matches!(event, Event::Tick { .. });
            let camera = self.app.session().camera;
            for effect in update(&mut self.app, event) {
                self.run(effect, &mut queue);
            }
            self.dirty |= self.app.session().camera != camera;
        }
        if unprompted {
            self.accept();
        }
    }
}
