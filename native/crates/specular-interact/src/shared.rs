//! Canvases shared with peers (ADR 0048). A shared canvas's undo steps go
//! through a [`CanvasSync`] instead of the plain [`History`], whatever
//! changes its document reaches peers after each event, and a peer's update
//! lands as commands with no undo step.
//!
//! Carrying updates between peers is the shell's: it hears
//! [`Effect::ShareSend`] and answers with [`ShareEvent::Receive`].

use std::collections::HashSet;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use specular_doc::{AnnotationId, Command, CommandError, Document, History};
use specular_sync::CanvasSync;

use crate::space::{CanvasId, Parked};
use crate::update::{drop_dangling, open_document};
use crate::{ApiOutcome, App, Effect, Selection, edit, pages};

/// A shared canvas's part in an [`Event`](crate::Event).
#[derive(Debug, Clone, PartialEq)]
pub enum ShareEvent {
    /// Share the active canvas. Its whole state goes out as one
    /// [`Effect::ShareSend`], for the transport to publish.
    Start,
    /// Show a peer's shared canvas in the active one: `state` is the whole
    /// shared document, as a `Start` sent it. The canvas's document is
    /// replaced.
    Join(Vec<u8>),
    /// A peer's update for a shared canvas, the active one or another.
    Receive {
        /// The canvas.
        canvas: CanvasId,
        /// The yrs update.
        update: Vec<u8>,
    },
    /// The live room of a canvas [`Effect::ShareConnect`] connected
    /// answered with `state`, everything shared so far. Empty, the room is
    /// new and the canvas is shared from here; otherwise the canvas shows
    /// the shared one. Again after a dropped connection, the two are
    /// merged and the canvas sends what the room may have missed.
    Connected {
        /// The canvas.
        canvas: CanvasId,
        /// The room's whole state, as one yrs update.
        state: Vec<u8>,
    },
    /// Stop sharing the active canvas. Its document stays as it is.
    Stop,
    /// The share server made the links of a canvas being published for
    /// [`Effect::SharePublish`]; its files are still uploading.
    Links {
        /// The canvas.
        canvas: CanvasId,
        /// Its links.
        links: crate::ShareLinks,
    },
    /// `sent` of `total` uploads of a canvas being published are done.
    Progress {
        /// The canvas.
        canvas: CanvasId,
        /// How many are done.
        sent: u32,
        /// How many there are.
        total: u32,
    },
    /// The shell published a canvas for
    /// [`Effect::SharePublish`]; it goes live through the edit link.
    Published {
        /// The canvas.
        canvas: CanvasId,
        /// Its links.
        links: crate::ShareLinks,
    },
    /// Publishing a canvas failed.
    PublishFailed {
        /// The canvas.
        canvas: CanvasId,
        /// Why, for the person.
        reason: String,
    },
    /// A canvas's links could not be taken away for
    /// [`Effect::ShareRevoke`].
    RevokeFailed {
        /// The canvas.
        canvas: CanvasId,
        /// Why, for the person.
        reason: String,
    },
    /// The share server holds the bytes of `file` under `hash`: the shell
    /// uploaded them for [`Effect::ShareUploadAsset`], found them in the
    /// space folder for [`Effect::ShareFetchAsset`], or (in a browser) the
    /// page uploaded a dropped file. The shared canvas names the hash, with
    /// no undo step.
    AssetShared {
        /// The canvas.
        canvas: CanvasId,
        /// The file, relative to the space folder.
        file: String,
        /// The hash of its bytes.
        hash: String,
    },
    /// The shell wrote `file` into the space folder from the share server,
    /// for [`Effect::ShareFetchAsset`].
    AssetWritten {
        /// The canvas.
        canvas: CanvasId,
        /// The file, relative to the space folder.
        file: String,
        /// The hash of its bytes.
        hash: String,
    },
    /// A peer named `theirs` for `file`, and the space folder holds other
    /// bytes there, `ours`, now on the share server too. The folder's file
    /// is kept and the canvas names `ours`; `theirs` is written beside it
    /// as a conflict copy, shown next to the file.
    AssetConflict {
        /// The canvas.
        canvas: CanvasId,
        /// The file, relative to the space folder.
        file: String,
        /// The hash the peer named.
        theirs: String,
        /// The hash of the bytes in the space folder.
        ours: String,
    },
    /// A person in a canvas's live room moved their pointer, took it off
    /// the canvas, or was there when this app connected (ADR 0066).
    Peer {
        /// The canvas.
        canvas: CanvasId,
        /// Who, and where they point.
        peer: crate::RoomPeer,
    },
    /// A person's socket into a canvas's live room closed.
    PeerLeft {
        /// The canvas.
        canvas: CanvasId,
        /// The id the room gave them.
        peer: String,
    },
    /// A canvas's room connection dropped. Its people are forgotten until
    /// it is back and the room says who is there.
    Dropped {
        /// The canvas.
        canvas: CanvasId,
    },
    /// What this app goes by in live rooms, in place of the owner or guest
    /// it is to the canvas.
    Named(String),
    /// A canvas's room refused it for good: the link was revoked or cannot
    /// edit. The canvas is no longer shared.
    Ended {
        /// The canvas.
        canvas: CanvasId,
        /// Why, for the person.
        reason: String,
    },
}

/// A canvas's undo steps: a plain [`History`], or the shared document's
/// while the canvas is shared.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct Undo {
    local: History<Selection>,
    shared: Option<Shared>,
}

/// The shared document of one canvas. A clone of an [`App`] shares it with
/// the original, as two views of one canvas would.
#[derive(Clone)]
struct Shared(Arc<Mutex<CanvasSync<Selection>>>);

impl std::fmt::Debug for Shared {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.lock().fmt(f)
    }
}

impl PartialEq for Shared {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Shared {
    fn new(sync: CanvasSync<Selection>) -> Self {
        Self(Arc::new(Mutex::new(sync)))
    }

    fn lock(&self) -> MutexGuard<'_, CanvasSync<Selection>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Undo {
    /// Whether the canvas is shared.
    pub(crate) fn is_shared(&self) -> bool {
        self.shared.is_some()
    }

    /// Stops sharing; the steps made while shared are forgotten with the
    /// shared document.
    pub(crate) fn unshare(&mut self) {
        self.shared = None;
    }

    /// Runs `command` on `document` as one undo step.
    pub(crate) fn apply_from(
        &mut self,
        document: &mut Document,
        command: Command,
        before: Selection,
    ) -> Result<(), CommandError> {
        match &self.shared {
            Some(shared) => shared.lock().apply_from(document, command, before),
            None => self.local.apply_from(document, command, before),
        }
    }

    pub(crate) fn settle(&mut self, after: Selection) {
        match &self.shared {
            Some(shared) => shared.lock().settle(after),
            None => self.local.settle(after),
        }
    }

    pub(crate) fn is_open(&self) -> bool {
        match &self.shared {
            Some(shared) => shared.lock().is_open(),
            None => self.local.is_open(),
        }
    }

    pub(crate) fn undo(
        &mut self,
        document: &mut Document,
    ) -> Result<Option<Selection>, CommandError> {
        match &self.shared {
            Some(shared) => Ok(shared.lock().undo(document)),
            None => self.local.undo(document),
        }
    }

    pub(crate) fn redo(
        &mut self,
        document: &mut Document,
    ) -> Result<Option<Selection>, CommandError> {
        match &self.shared {
            Some(shared) => Ok(shared.lock().redo(document)),
            None => self.local.redo(document),
        }
    }

    pub(crate) fn can_undo(&self) -> bool {
        match &self.shared {
            Some(shared) => shared.lock().can_undo(),
            None => self.local.can_undo(),
        }
    }

    pub(crate) fn can_redo(&self) -> bool {
        match &self.shared {
            Some(shared) => shared.lock().can_redo(),
            None => self.local.can_redo(),
        }
    }

    /// Goes up with every step, undo, redo and applied peer change. Both
    /// counts only ever grow, so their sum does too across a start or stop.
    pub(crate) fn revision(&self) -> u64 {
        let shared = self
            .shared
            .as_ref()
            .map_or(0, |shared| shared.lock().revision());
        self.local.revision() + shared
    }

    /// Forgets every step, as after the document was replaced. A shared
    /// canvas stays shared.
    pub(crate) fn clear(&mut self) {
        self.local.clear();
        if let Some(shared) = &self.shared {
            shared.lock().clear_undo();
        }
    }

    /// Takes in what `document` holds before its guest comments change, so
    /// the guests are the only change the shared document is told of.
    pub(crate) fn guests_changing(&self, document: &Document) {
        if let Some(shared) = &self.shared {
            shared.lock().reconcile(document);
        }
    }

    /// Holds the comments `ids` out of the shared document.
    pub(crate) fn set_guests(&self, ids: HashSet<AnnotationId>, document: &mut Document) {
        if let Some(shared) = &self.shared {
            shared.lock().set_guests(ids, document);
        }
    }

    /// Shares whatever `document` holds that peers have not seen, and
    /// returns the update to send them.
    fn flush(&self, document: &Document) -> Option<Vec<u8>> {
        let shared = self.shared.as_ref()?;
        let mut sync = shared.lock();
        sync.reconcile(document);
        sync.take_outgoing()
    }
}

pub(crate) fn on_event(app: &mut App, event: ShareEvent, effects: &mut Vec<Effect>) {
    match event {
        ShareEvent::Start => start(app, effects),
        ShareEvent::Join(state) => join(app, &state, effects),
        ShareEvent::Receive { canvas, update } => receive(app, &canvas, &update, effects),
        ShareEvent::Connected { canvas, state } => {
            crate::shared_assets::forget(app, &canvas);
            crate::peers::forget(app, &canvas);
            connected(app, &canvas, &state, effects);
        }
        ShareEvent::Stop => {
            crate::shared_assets::forget(app, &app.space.active().id.clone());
            crate::peers::forget(app, &app.space.active().id.clone());
            if app.history.shared.take().is_some() {
                effects.push(Effect::ShareDisconnect(app.space.active().id.clone()));
            }
        }
        ShareEvent::Links { canvas, links } => {
            crate::share_button::links_made(app, &canvas, links, effects);
        }
        ShareEvent::Progress {
            canvas,
            sent,
            total,
        } => crate::share_button::progress(app, &canvas, sent, total),
        ShareEvent::Published { canvas, links } => {
            crate::share_button::published(app, canvas, links, effects);
        }
        ShareEvent::PublishFailed { canvas, reason } => {
            crate::share_button::failed(app, canvas, &reason);
        }
        ShareEvent::RevokeFailed { canvas, reason } => {
            crate::share_button::revoke_failed(app, canvas, &reason);
        }
        ShareEvent::Ended { canvas, reason } => {
            crate::peers::forget(app, &canvas);
            crate::share_button::ended(app, &canvas, &reason);
        }
        ShareEvent::Peer { canvas, peer } => crate::peers::heard(app, canvas, peer),
        ShareEvent::PeerLeft { canvas, peer } => crate::peers::left(app, canvas, peer),
        ShareEvent::Dropped { canvas } => crate::peers::forget(app, &canvas),
        ShareEvent::Named(name) => crate::peers::named(app, name),
        ShareEvent::AssetShared { canvas, file, hash } => {
            crate::shared_assets::shared(app, &canvas, file, hash);
        }
        ShareEvent::AssetWritten { canvas, file, hash } => {
            crate::shared_assets::written(app, &canvas, &file, &hash, effects);
        }
        ShareEvent::AssetConflict {
            canvas,
            file,
            theirs,
            ours,
        } => crate::shared_assets::conflict(app, &canvas, &file, (theirs, ours), effects),
    }
}

/// Starts connecting the active canvas, or a new one with `fresh`, to the
/// live room `link` opens.
pub(crate) fn connect(
    app: &mut App,
    link: String,
    fresh: bool,
    effects: &mut Vec<Effect>,
) -> ApiOutcome {
    if fresh {
        if let Err(reason) = crate::space::create(
            app,
            &app.space.active().project.clone(),
            None,
            true,
            effects,
        ) {
            return ApiOutcome::Refused(reason);
        }
    } else if app.history.is_shared() {
        return ApiOutcome::Refused("this canvas is shared already".to_owned());
    }
    let canvas = app.space.active().id.clone();
    let status = crate::share_button::Status::Joined(link.clone());
    app.shares.set(canvas.clone(), status);
    effects.push(Effect::ShareConnect { canvas, link });
    ApiOutcome::Done
}

fn connected(app: &mut App, canvas: &CanvasId, state: &[u8], effects: &mut Vec<Effect>) {
    let shared = if *canvas == app.space.active().id {
        app.history.shared.clone()
    } else {
        let parked = app.space.parked_mut(canvas);
        parked.and_then(|parked| parked.history.shared.clone())
    };
    if let Some(shared) = shared {
        // Back after a drop: take what the room has, and send it everything
        // this canvas holds, which may include edits it never got.
        receive(app, canvas, state, effects);
        let update = shared.lock().encode_state();
        effects.push(Effect::ShareSend {
            canvas: canvas.clone(),
            update,
        });
        return;
    }
    if *canvas != app.space.active().id {
        tracing::warn!("a share connected after its canvas was left; it is closed");
        effects.push(Effect::ShareDisconnect(canvas.clone()));
        return;
    }
    if state.is_empty() {
        start(app, effects);
    } else {
        join(app, state, effects);
    }
}

/// The steps made before sharing were made against no shared document, so
/// they cannot be undone through one and are forgotten.
fn start(app: &mut App, effects: &mut Vec<Effect>) {
    if app.history.is_shared() {
        return;
    }
    edit::note_shared::hold_read(app);
    let shareable = crate::guest_comments::shareable(app);
    let mut sync = match app.share_client {
        Some(client) => CanvasSync::new_as(&shareable, client),
        None => CanvasSync::new(&shareable),
    };
    sync.set_guests(crate::guest_comments::ids(app), &mut app.document);
    let state = sync.encode_state();
    app.history.local.clear();
    app.history.shared = Some(Shared::new(sync));
    effects.push(Effect::ShareSend {
        canvas: app.space.active().id.clone(),
        update: state,
    });
}

fn join(app: &mut App, state: &[u8], effects: &mut Vec<Effect>) {
    let joined = match app.share_client {
        Some(client) => CanvasSync::join_as(state, client),
        None => CanvasSync::join(state),
    };
    match joined {
        Ok((sync, document)) => {
            open_document(app, document, effects);
            // Every file it shows was named by a peer.
            crate::shared_assets::peer_named(app, &HashSet::new());
            app.history.shared = Some(Shared::new(sync));
            crate::guest_comments::reopen(app);
            effects.push(Effect::Save);
        }
        Err(error) => tracing::warn!("shared canvas not joined: {error}"),
    }
}

fn receive(app: &mut App, canvas: &CanvasId, update: &[u8], effects: &mut Vec<Effect>) {
    if *canvas != app.space.active().id {
        let found = app.space.parked_mut(canvas).is_some_and(|parked| {
            let Parked {
                document, history, ..
            } = parked;
            history.receive(update, document)
        });
        if found {
            effects.push(Effect::WriteCanvas(canvas.clone()));
        }
        return;
    }
    // As an undo does, keep the page hosts, the notes and the selection in
    // step with what the peer changed. Unlike an undo it lands mid-drag
    // too: the drag's next frame writes over any field they share.
    // The edit's text goes in first, so the peer's change merges with it
    // and comes back into the edit as only the peer's.
    edit::note_shared::share_working_text(app, effects);
    let before = pages::snapshot(app);
    let notes_before = edit::note::held(app);
    let files_before = crate::shared_assets::named_files(app);
    if !app.history.receive(update, &mut app.document) {
        return;
    }
    crate::shared_assets::peer_named(app, &files_before);
    edit::note_shared::take_peer_text(app);
    edit::note_shared::write_received(app, &notes_before, effects);
    drop_dangling(app, effects);
    pages::reconcile(&before, app, effects);
}

impl App {
    /// Whether the canvas the window shows is shared.
    pub fn is_shared(&self) -> bool {
        self.history.is_shared()
    }

    /// Shares canvases as the yrs client `client` from now on, in place of
    /// a random one. No other peer of a canvas may use the same.
    pub fn set_share_client(&mut self, client: u64) {
        self.share_client = Some(client);
    }
}

impl Undo {
    /// Applies a peer's update to `document`. Whether it changed anything:
    /// not when the canvas is not shared or the update was refused.
    fn receive(&mut self, update: &[u8], document: &mut Document) -> bool {
        let Some(shared) = &self.shared else {
            return false;
        };
        match shared.lock().apply_remote(update, document) {
            Ok(ran) => ran.is_some(),
            Err(error) => {
                tracing::warn!("a peer's update was refused: {error}");
                false
            }
        }
    }
}

/// After every event: whatever each shared canvas's document holds that
/// its peers have not seen goes out.
pub(crate) fn flush(app: &mut App, effects: &mut Vec<Effect>) {
    if let Some(update) = app.history.flush(&app.document) {
        effects.push(Effect::ShareSend {
            canvas: app.space.active().id.clone(),
            update,
        });
    }
    for (canvas, parked) in app.space.parked() {
        if let Some(update) = parked.history.flush(&parked.document) {
            effects.push(Effect::ShareSend {
                canvas: canvas.clone(),
                update,
            });
        }
    }
}
