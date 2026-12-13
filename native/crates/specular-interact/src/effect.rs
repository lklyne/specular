//! [`Effect`]: the I/O [`update`](crate::update) asks the shell to do.

use glam::Vec2;
use specular_agent::{RunRequest, ThreadId};
use specular_core::{CssSize, Cursor, InputEvent, LocatorBundle, PageDevice, PageNav, PointKind};
use specular_doc::{ColorScheme, EntityId, Rect};

use crate::{
    ApiOutcome, AppSettings, AssetBytes, CanvasId, ImageKey, PageRegion, Theme, ToolDefaults,
};

/// One thing for the shell to do after an [`update`](crate::update). Effects
/// run in the order they are returned.
#[derive(Debug, Clone, PartialEq)]
pub enum Effect {
    /// Run the window's own command (a `keys.json` key bound to one).
    RunShell(crate::ShellCommand),
    /// Copy each mod from the space folder (its `from`, relative to the
    /// space folder) into the app home's `mods/`, then answer with
    /// [`Event::ModCatalog`](crate::Event::ModCatalog). The person asked
    /// for it: installing runs the mod's code with their access.
    InstallMods(Vec<specular_doc::ModNeed>),
    /// Copy the installed mod `name` into the space folder's `mods/<name>`,
    /// where the canvas's `specular.mods` says it can be had, so the
    /// canvas carries what its items need.
    BundleMod(String),
    /// Answer the [`Event::Api`](crate::Event::Api) that carried `ticket`,
    /// once the event's other effects have run. The document and the
    /// session are by then as the call left them.
    ApiReply {
        /// The call's ticket.
        ticket: u64,
        /// How it went.
        outcome: ApiOutcome,
    },
    /// Send on the input an [`Event::AgentAct`](crate::Event::AgentAct)
    /// held: its cursor is where the input lands.
    AgentGo {
        /// The act's ticket.
        ticket: u64,
    },
    /// Start hosting a page entity.
    CreatePage {
        /// The page entity.
        page: EntityId,
        /// The URL to load.
        url: String,
        /// The layout viewport in CSS pixels.
        viewport: CssSize,
    },
    /// Stop hosting a page entity.
    ClosePage(EntityId),
    /// Re-lay-out a hosted page at a new viewport.
    SetPageViewport {
        /// The page entity.
        page: EntityId,
        /// The new layout viewport in CSS pixels.
        viewport: CssSize,
    },
    /// Move a hosted page through its history, or to another address. The
    /// page stays hosted: it keeps its history, its focus and its frames.
    Navigate {
        /// The page entity.
        page: EntityId,
        /// Where to.
        nav: PageNav,
    },
    /// Ask a hosted page how far its document is scrolled, as a fraction of
    /// how far it can scroll. The answer is a
    /// [`PageNotice::ScrollProgress`](crate::PageNotice::ScrollProgress).
    AskScrollProgress(EntityId),
    /// Ask a hosted page whether anything under `at`, in its CSS pixels,
    /// can scroll with a finger that moves `toward`. The answer is a
    /// [`PageNotice::ScrollRoom`](crate::PageNotice::ScrollRoom).
    AskScrollRoom {
        /// The page.
        page: EntityId,
        /// Where the finger is.
        at: Vec2,
        /// The way the finger is moving.
        toward: Vec2,
    },
    /// Scroll a hosted page's document to a fraction of how far it can
    /// scroll: what keeps the pages of a sync set at the same place in
    /// their content whatever their widths.
    ScrollPage {
        /// The page entity.
        page: EntityId,
        /// The fraction along x and y, each in `0..=1`.
        progress: Vec2,
    },
    /// Report the hovers and clicks the user gives this page, as
    /// [`PageNotice::Pointed`](crate::PageNotice::Pointed), and no other
    /// page's. `None` stops the reports.
    CapturePage(Option<EntityId>),
    /// Ask a hosted page for the elements `bundle` could mean. The answer
    /// is a [`PageNotice::Candidates`](crate::PageNotice::Candidates) with
    /// this `request`.
    AskCandidates {
        /// The page entity.
        page: EntityId,
        /// What the answer repeats.
        request: u64,
        /// The element another page was pointed at.
        bundle: Box<LocatorBundle>,
    },
    /// Replay a hover or a click on a hosted page as trusted input.
    ReplayPointer {
        /// The page entity.
        page: EntityId,
        /// A move or a click.
        kind: PointKind,
        /// Where, in the page's viewport CSS pixels.
        point: Vec2,
    },
    /// Give a page keyboard focus, or take it from every page.
    FocusPage(Option<EntityId>),
    /// Send one input event into a page, in its CSS pixels.
    ForwardInput {
        /// The page entity.
        page: EntityId,
        /// The event.
        event: InputEvent,
    },
    /// Give the keys to the field named here, with its text selected. Only
    /// asked of a shell that draws the chrome: with none, `update` edits the
    /// field itself.
    EditField(crate::ControlId),
    /// Turn the OS input method on or off for the window.
    SetImeAllowed(bool),
    /// Put the OS candidate window next to this rect, in logical screen
    /// pixels.
    SetImeCursorArea {
        /// Top-left corner.
        origin: Vec2,
        /// Width and height.
        size: Vec2,
    },
    /// Show this cursor over the canvas.
    SetCursor(Cursor),
    /// The active canvas changed: write it to its file once changes stop.
    Save,
    /// Write a canvas of the space to its file now, making the file if
    /// there is none: a new canvas, a copy, or a background canvas that
    /// changed. What to write is
    /// [`App::canvas_to_save`](crate::App::canvas_to_save).
    WriteCanvas(CanvasId),
    /// Send a yrs update of the shared canvas `canvas` to its peers. The
    /// first one after [`ShareEvent::Start`](crate::ShareEvent::Start) is
    /// the whole shared document.
    ShareSend {
        /// The canvas.
        canvas: CanvasId,
        /// The update.
        update: Vec<u8>,
    },
    /// Tell the live room of the shared canvas `canvas` where this app's
    /// pointer is (ADR 0066). Presence: the room passes it on and keeps
    /// none of it, so a frame lost while the socket is down needs no
    /// resending; only the newest one waiting matters.
    SharePointer {
        /// The canvas.
        canvas: CanvasId,
        /// The pointer and the name it goes by.
        pointer: crate::PeerPointer,
    },
    /// Connect the canvas `canvas` to the live room a share link opens.
    /// The room's first answer comes back as
    /// [`ShareEvent::Connected`](crate::ShareEvent::Connected).
    ShareConnect {
        /// The canvas.
        canvas: CanvasId,
        /// The link: `<server>/c/<doc id>#t=<link token>`.
        link: String,
    },
    /// Close the canvas's connection to its live room.
    ShareDisconnect(CanvasId),
    /// Write the canvas's file and publish it to the share server, as
    /// `title`, with a snapshot of each of its pages. The answers come back
    /// as [`ShareEvent::Links`](crate::ShareEvent::Links), then
    /// [`ShareEvent::Progress`](crate::ShareEvent::Progress) as the uploads
    /// go, then [`ShareEvent::Published`](crate::ShareEvent::Published) or
    /// [`ShareEvent::PublishFailed`](crate::ShareEvent::PublishFailed).
    SharePublish {
        /// The canvas.
        canvas: CanvasId,
        /// What the shared canvas is called.
        title: String,
    },
    /// Take away every link `canvas` was published with, so none opens it
    /// any more. Answered only if it fails, with
    /// [`ShareEvent::RevokeFailed`](crate::ShareEvent::RevokeFailed).
    ShareRevoke {
        /// The canvas.
        canvas: CanvasId,
    },
    /// Put the bytes of `file`, an image in the space folder that the shared
    /// canvas `canvas` shows, on the share server, and answer with
    /// [`ShareEvent::AssetShared`](crate::ShareEvent::AssetShared) and the
    /// hash, so peers without the folder can load it.
    ShareUploadAsset {
        /// The canvas.
        canvas: CanvasId,
        /// The file, relative to the space folder.
        file: String,
    },
    /// A peer named `hash` as the bytes of `file` on the shared canvas
    /// `canvas`. A file there with those bytes is answered with
    /// [`ShareEvent::AssetShared`](crate::ShareEvent::AssetShared); no
    /// file, with the bytes fetched from the share server, checked against
    /// the hash and written, and
    /// [`ShareEvent::AssetWritten`](crate::ShareEvent::AssetWritten); other
    /// bytes are kept, uploaded, and answered with
    /// [`ShareEvent::AssetConflict`](crate::ShareEvent::AssetConflict).
    ShareFetchAsset {
        /// The canvas.
        canvas: CanvasId,
        /// The file, relative to the space folder.
        file: String,
        /// The hash of the bytes the peer named.
        hash: String,
    },
    /// A canvas was renamed: move its file, inside the space folder. What
    /// is unsaved goes to the old name first.
    RenameCanvasFile {
        /// The canvas.
        canvas: CanvasId,
        /// The file's name until now.
        from: String,
        /// Its name from now on.
        to: String,
    },
    /// A canvas was deleted: send its file to the system trash and stop
    /// following it.
    TrashCanvasFile {
        /// The canvas, which the space no longer lists.
        canvas: CanvasId,
        /// Its file's name inside the space folder.
        file: String,
    },
    /// The list of canvases or the active one changed: write the space's
    /// index from [`App::space`](crate::App::space).
    SaveSpaceMeta,
    /// Put text on the system clipboard: the selected text of an edit, or
    /// the selected entities as [`copy`](crate::Action::Copy) writes them.
    WriteClipboard(String),
    /// Read the system clipboard and answer with
    /// [`Event::Clipboard`](crate::Event::Clipboard).
    ReadClipboard,
    /// Write `bytes` to a new file in the space folder. It comes before the
    /// effect that loads the file.
    WriteAsset {
        /// Where, relative to the space folder.
        file: String,
        /// The file's contents.
        bytes: AssetBytes,
    },
    /// Copy a file from outside the space folder into it. It comes before
    /// the effect that loads the copy.
    CopyAsset {
        /// The absolute path of the file to copy.
        from: String,
        /// Where the copy goes, relative to the space folder.
        file: String,
    },
    /// Decode an image file and upload it under `image`, then answer with
    /// [`Event::Image`](crate::Event::Image).
    LoadImage {
        /// The key the answer and the renderer use.
        image: ImageKey,
        /// The path as the document writes it: relative to the space folder,
        /// absolute, or a URL.
        file: String,
    },
    /// Draw the svg at `image` again at a new size and upload it over the
    /// old raster, then answer with [`Event::Image`](crate::Event::Image).
    /// The size is what the svg is drawn at in logical pixels, which the
    /// shell scales to the window's pixels.
    RasterImage {
        /// The key of the svg's earlier load.
        image: ImageKey,
        /// The path as the document writes it.
        file: String,
        /// What to draw at, in logical pixels.
        size: specular_core::PixelSize,
    },
    /// Forget an image: nothing shows it any more.
    DropImage(ImageKey),
    /// Read a markdown file and answer with
    /// [`Event::Note`](crate::Event::Note), then again whenever the file
    /// changes on disk.
    LoadNote {
        /// The path as the document writes it, which the answer repeats.
        file: String,
    },
    /// Write `text` to a markdown file, making the file if there is none.
    /// The shell must not overwrite a text it has not seen: if the file
    /// holds something other than what was last read from it or written to
    /// it, the write is left out and answered with
    /// [`NoteNotice::Refused`](crate::NoteNotice::Refused).
    WriteNote {
        /// The path as the document writes it.
        file: String,
        /// The whole text of the file.
        text: String,
    },
    /// Make an empty markdown file in the space folder under a name no file
    /// there has, and answer with
    /// [`Event::NoteCreated`](crate::Event::NoteCreated).
    CreateNote {
        /// Where the Document for the file goes, which the answer repeats.
        rect: Rect,
    },
    /// Stop watching a markdown file: nothing shows it any more.
    DropNote {
        /// The path as the document writes it.
        file: String,
    },
    /// Find the element a page has under a point and answer with
    /// [`Event::ElementAt`](crate::Event::ElementAt), which repeats the page
    /// and the point. An answer of no element is still an answer.
    QueryElement {
        /// The page entity.
        page: EntityId,
        /// The point, in the page's viewport CSS pixels.
        point: Vec2,
    },
    /// Read the node a page has under a point, as the inspect tool shows it,
    /// and answer with a
    /// [`PageNotice::Inspected`](crate::PageNotice::Inspected) that repeats
    /// the point and `pick`. An answer of no node is still an answer.
    InspectAt {
        /// The page entity.
        page: EntityId,
        /// The point, in the page's viewport CSS pixels.
        point: Vec2,
        /// Whether a click asked, so the node becomes the selected one. A
        /// hover asks with `false`.
        pick: bool,
    },
    /// Write the connected repos, as
    /// [`Repos::to_json`](specular_agent::Repos::to_json) of
    /// [`App::repos`](crate::App::repos) gives them, to this app's own
    /// `repos.json`.
    SaveRepos,
    /// Ask the user for a folder, open it as the space and remember it for
    /// the next launch. The space that was open is saved first and left as
    /// it is. A cancelled dialog changes nothing.
    ChooseSpace {
        /// Whether the dialog is worded for making a space.
        create: bool,
    },
    /// Open the folder at this path as the space and remember it.
    OpenSpace(String),
    /// Show the open space's folder in the file manager.
    RevealSpace,
    /// Ask the user for a folder and open it as a project beside the ones
    /// open (ADR 0062), answering with
    /// [`Event::ProjectOpened`](crate::Event::ProjectOpened). A cancelled
    /// dialog changes nothing.
    ChooseProject,
    /// Open the folder at this path as a project beside the ones open,
    /// unless it is one of them.
    OpenProject(String),
    /// Show a project's folder in the file manager.
    RevealProject(crate::ProjectId),
    /// Keep the list of open projects, and each one's git choice, for the
    /// next launch.
    SaveProjects,
    /// Write `.specular/.gitignore` in the project's folder for the git
    /// choice [`App::space`](crate::App::space) has for it.
    WriteGitChoice(crate::ProjectId),
    /// The canvas showing is now in another project: relative file paths
    /// start from that project's canvas folder from here on. Comes before
    /// the effects that load the new canvas's pages, images and Documents.
    ProjectEntered,
    /// Write every unsaved change of the project's canvases now, then
    /// answer with [`Event::ProjectClosed`](crate::Event::ProjectClosed),
    /// which takes it out of the list. The canvas showing is in another
    /// project already.
    CloseProject(crate::ProjectId),
    /// Quit the app.
    Quit,
    /// Write the settings to the preferences file, under `show`.
    SaveSettings(AppSettings),
    /// Keep what was toggled over the layout named, apart from its file.
    SaveLayoutToggles(String, crate::Toggles),
    /// Keep which layout is shown, for the next start.
    SaveActiveLayout(String),
    /// Set every toggles' file aside and write the shipped layouts again:
    /// the app is back on the shipped default.
    ResetLayout,
    /// Count the elements each page has inside a comment region and answer
    /// with [`Event::RegionGrab`](crate::Event::RegionGrab), which repeats
    /// the region and lists the pages in this order.
    QueryRegionGrab {
        /// The region, in canvas space.
        region: Rect,
        /// The pages the region lies over, front to back, each with the
        /// part of it the region covers.
        pages: Vec<PageRegion>,
    },
    /// Read the boxes of the elements each page has inside the comment
    /// region being dragged, and answer for each page with a
    /// [`PageNotice::RegionElements`](crate::PageNotice::RegionElements).
    /// A page that cannot be asked is not answered for.
    PreviewRegion {
        /// The pages the region lies over, front to back, each with the
        /// part of it the region covers.
        pages: Vec<PageRegion>,
    },
    /// Ask a page which element an item centred on a point of its document
    /// should follow (ADR 0032), and answer with a
    /// [`PageNotice::ElementCaptured`](crate::PageNotice::ElementCaptured)
    /// carrying `request`. A page that cannot be asked is not answered for.
    CaptureElement {
        /// The page entity.
        page: EntityId,
        /// The number the answer repeats.
        request: u64,
        /// The point, in the page's document CSS pixels.
        point: Vec2,
    },
    /// Tell a page which elements anchored items follow. It answers with a
    /// [`PageNotice::ElementPlaces`](crate::PageNotice::ElementPlaces) for
    /// all of them, and again for each that moves. Replaces the set named
    /// before.
    TrackElements {
        /// The page entity.
        page: EntityId,
        /// The elements' selectors, sorted.
        selectors: Vec<String>,
    },
    /// Write the tool defaults to the preferences file, under `toolDefaults`,
    /// as [`ToolDefaults::to_json`] gives them.
    SaveToolDefaults(Box<ToolDefaults>),
    /// Write the agent's model to the preferences file, under `agentModel`,
    /// as a run is started with it.
    SaveAgentModel(String),
    /// Write the theme choice to the preferences file, under `themeMode`,
    /// as [`Theme::key`] names it.
    SaveTheme(Theme),
    /// Tell a hosted page which `prefers-color-scheme` to report
    /// (`applyPageColorScheme`). `scheme` is the page's own setting; `None`
    /// follows the app, so the shell resolves it with
    /// [`App::appearance`](crate::App::appearance). Asked when a page is
    /// made, when its setting changes and when the app's appearance does.
    SetPageColorScheme {
        /// The page entity.
        page: EntityId,
        /// The page's own scheme, if it has one.
        scheme: Option<ColorScheme>,
    },
    /// Tell a hosted page the device it is on, and load it again so its
    /// document is the one that device is served. Asked when the page's
    /// preset names another device; the shell gives a new page its device
    /// ([`App::page_device`](crate::App::page_device)) as it makes it.
    SetPageDevice {
        /// The page entity.
        page: EntityId,
        /// The device its preset names.
        device: PageDevice,
    },
    /// Read every thread file under `.specular/threads/` of the space
    /// folder, and `index.json` beside them, and answer with
    /// [`Event::ThreadsLoaded`](crate::Event::ThreadsLoaded). Asked when a
    /// space with a folder opens. Files that are not threads are skipped.
    LoadThreads,
    /// Read the threads of one project just opened and answer with
    /// [`Event::ThreadsAdded`](crate::Event::ThreadsAdded).
    LoadProjectThreads(crate::ProjectId),
    /// Write one thread to `.specular/threads/<canvas id>/<thread id>.json`
    /// in the space folder. The text is
    /// [`Thread::to_json`](specular_agent::Thread::to_json) of
    /// `app.threads().get(id)`; a thread that is gone writes nothing.
    WriteThread(ThreadId),
    /// Write `.specular/threads/index.json` in the space folder, from
    /// [`App::thread_index_json`](crate::App::thread_index_json).
    WriteThreadIndex,
    /// Start the `claude` CLI for a thread, in the request's `cwd` or else
    /// the space folder, and answer
    /// with an [`Event::Agent`](crate::Event::Agent) for each thing its
    /// output says, the last being a
    /// [`Notice::Finished`](specular_agent::Notice::Finished) or a
    /// [`Notice::Failed`](specular_agent::Notice::Failed). The images the
    /// request lists were written (by a [`WriteAsset`](Self::WriteAsset)
    /// before this effect) relative to the space folder.
    RunAgent(Box<RunRequest>),
    /// Stop a thread's run and answer with
    /// [`Notice::Cancelled`](specular_agent::Notice::Cancelled).
    CancelAgent(ThreadId),
}
