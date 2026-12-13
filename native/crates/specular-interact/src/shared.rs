//! Canvases shared with peers (ADR 0048). A shared canvas's undo steps go
//! through a [`CanvasSync`] instead of the plain [`History`], whatever
//! changes its document reaches peers after each event, and a peer's update
//! lands as commands with no undo step.
//!
//! Carrying updates between peers is the shell's: it hears
//! [`Effect::ShareSend`] and answers with [`ShareEvent::Receive`].

mod event;
mod room;

use std::collections::HashSet;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use specular_doc::{AnnotationId, Command, CommandError, Document, History};
use specular_sync::CanvasSync;

use crate::{App, Effect, Selection};

pub use event::ShareEvent;
pub(crate) use event::on_event;
pub(crate) use room::connect;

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
