//! The Share button's side of sharing (ADR 0050): generating the active
//! canvas's links, publishing it with its page snapshots and files, taking
//! it live through its edit link, and taking the links away again. The
//! network work is the shell's: it hears [`Effect::SharePublish`] and
//! answers with [`ShareEvent::Links`](crate::ShareEvent::Links) as soon as
//! the server has made them, [`ShareEvent::Progress`](crate::ShareEvent::Progress)
//! as the uploads go, then [`ShareEvent::Published`](crate::ShareEvent::Published)
//! or [`ShareEvent::PublishFailed`](crate::ShareEvent::PublishFailed).

use std::collections::BTreeMap;

use crate::space::CanvasId;
use crate::{App, Effect, ShareEvent};

/// The three links a published canvas opens with, one per scope.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShareLinks {
    /// Opens the canvas to edit, in the web viewer or another app.
    pub edit: String,
    /// Opens it to read and comment on.
    pub comment: String,
    /// Opens it to read.
    pub view: String,
}

/// What a share link lets its holder do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkScope {
    /// Edit.
    Edit,
    /// Read and comment.
    Comment,
    /// Read.
    View,
}

/// Something done in the Share popover.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShareAction {
    /// Which link the popover shows and copies. `None` stops sharing, as
    /// [`ShareAction::Stop`] does.
    SetAccess(Option<LinkScope>),
    /// Make the active canvas's links and publish it.
    Generate,
    /// Copy the active canvas's link for the access picked, generating it
    /// first when there is none yet.
    CopyLink,
    /// Stop sharing the active canvas: its links stop working and it goes
    /// offline. Its document stays as it is.
    Stop,
}

/// Where one canvas's share stands.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Status {
    /// The shell is publishing it.
    Publishing {
        /// The links, once the server has made them.
        links: Option<ShareLinks>,
        /// Whether the link goes on the clipboard once it is made.
        copy: bool,
        /// How many uploads are done, of how many.
        sent: u32,
        /// How many uploads there are, once known.
        total: u32,
    },
    /// Published, with these links. Live once its room answers.
    Published(ShareLinks),
    /// Joined through a link, which is all it knows.
    Joined(String),
    /// Publishing failed, the room refused the canvas, or its links could
    /// not be taken away: what to tell the person.
    Failed(String),
}

/// Which link a canvas's popover shows until its owner picks another.
pub(crate) const DEFAULT_ACCESS: LinkScope = LinkScope::Edit;

/// Each canvas's share, by canvas, and the access picked for it.
/// Space-wide: a canvas left keeps its own.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct Shares {
    status: BTreeMap<CanvasId, Status>,
    access: BTreeMap<CanvasId, LinkScope>,
}

impl Shares {
    pub(crate) fn of(&self, canvas: &CanvasId) -> Option<&Status> {
        self.status.get(canvas)
    }

    pub(crate) fn set(&mut self, canvas: CanvasId, status: Status) {
        self.status.insert(canvas, status);
    }

    /// Which link `canvas`'s popover shows.
    pub(crate) fn access(&self, canvas: &CanvasId) -> LinkScope {
        self.access.get(canvas).copied().unwrap_or(DEFAULT_ACCESS)
    }
}

pub(crate) fn run(app: &mut App, action: ShareAction, effects: &mut Vec<Effect>) {
    let canvas = app.space.active().id.clone();
    match action {
        ShareAction::SetAccess(Some(scope)) => {
            app.shares.access.insert(canvas, scope);
        }
        ShareAction::SetAccess(None) | ShareAction::Stop => stop(app, &canvas, effects),
        ShareAction::Generate => publish(app, canvas, false, effects),
        ShareAction::CopyLink => {
            let scope = app.shares.access(&canvas);
            match app.shares.status.get_mut(&canvas) {
                Some(Status::Publishing {
                    links: None, copy, ..
                }) => *copy = true,
                status => match link(status.as_deref(), scope) {
                    Some(link) => effects.push(Effect::WriteClipboard(link.to_owned())),
                    None => publish(app, canvas, true, effects),
                },
            }
        }
    }
}

/// Publishes `canvas` unless it is shared or publishing already.
fn publish(app: &mut App, canvas: CanvasId, copy: bool, effects: &mut Vec<Effect>) {
    match app.shares.of(&canvas) {
        Some(Status::Publishing { .. } | Status::Published(_) | Status::Joined(_)) => {}
        None | Some(Status::Failed(_)) => {
            let status = Status::Publishing {
                links: None,
                copy,
                sent: 0,
                total: 0,
            };
            app.shares.set(canvas.clone(), status);
            let title = app.space.active().name.clone();
            effects.push(Effect::SharePublish { canvas, title });
        }
    }
}

/// Stops sharing `canvas`: a canvas it published has its links taken away
/// on the server; a joined one only leaves its room.
fn stop(app: &mut App, canvas: &CanvasId, effects: &mut Vec<Effect>) {
    if matches!(
        app.shares.of(canvas),
        Some(Status::Published(_) | Status::Publishing { links: Some(_), .. })
    ) {
        effects.push(Effect::ShareRevoke {
            canvas: canvas.clone(),
        });
    }
    crate::shared::on_event(app, ShareEvent::Stop, effects);
    app.shares.status.remove(canvas);
}

/// The link of `scope` that `status` knows, if it knows one. A joined
/// canvas knows only the link it joined through.
pub(crate) fn link(status: Option<&Status>, scope: LinkScope) -> Option<&str> {
    let links = match status? {
        Status::Published(links)
        | Status::Publishing {
            links: Some(links), ..
        } => links,
        Status::Joined(link) => return Some(link),
        Status::Publishing { links: None, .. } | Status::Failed(_) => return None,
    };
    Some(match scope {
        LinkScope::Edit => &links.edit,
        LinkScope::Comment => &links.comment,
        LinkScope::View => &links.view,
    })
}

/// The server made `canvas`'s links: the popover shows them while the
/// uploads go on, and copies one if a Copy link asked for it.
pub(crate) fn links_made(
    app: &mut App,
    canvas: &CanvasId,
    made: ShareLinks,
    effects: &mut Vec<Effect>,
) {
    let scope = app.shares.access(canvas);
    let Some(Status::Publishing { links, copy, .. }) = app.shares.status.get_mut(canvas) else {
        return;
    };
    if *copy {
        let status = Status::Published(made.clone());
        if let Some(link) = link(Some(&status), scope) {
            effects.push(Effect::WriteClipboard(link.to_owned()));
        }
        *copy = false;
    }
    *links = Some(made);
}

/// `sent` of `total` uploads of `canvas`'s publish are done.
pub(crate) fn progress(app: &mut App, canvas: &CanvasId, done: u32, of: u32) {
    if let Some(Status::Publishing { sent, total, .. }) = app.shares.status.get_mut(canvas) {
        (*sent, *total) = (done, of);
    }
}

/// The shell published `canvas`: it goes live through the edit link if it
/// is still the one showing. A publish whose share was stopped meanwhile is
/// left alone.
pub(crate) fn published(
    app: &mut App,
    canvas: CanvasId,
    links: ShareLinks,
    effects: &mut Vec<Effect>,
) {
    if !matches!(app.shares.of(&canvas), Some(Status::Publishing { .. })) {
        return;
    }
    links_made(app, &canvas, links.clone(), effects);
    let edit = links.edit.clone();
    app.shares.set(canvas.clone(), Status::Published(links));
    if canvas == app.space.active().id && !app.is_shared() {
        effects.push(Effect::ShareConnect { canvas, link: edit });
    }
}

/// Publishing `canvas` failed for `reason`.
pub(crate) fn failed(app: &mut App, canvas: CanvasId, reason: &str) {
    if matches!(app.shares.of(&canvas), Some(Status::Publishing { .. })) {
        app.shares
            .set(canvas, Status::Failed(format!("Not shared: {reason}")));
    }
}

/// The room refused `canvas` for good: it is no longer shared.
pub(crate) fn ended(app: &mut App, canvas: &CanvasId, reason: &str) {
    if *canvas == app.space.active().id {
        app.history.unshare();
    } else if let Some(parked) = app.space.parked_mut(canvas) {
        parked.history.unshare();
    }
    let status = Status::Failed(format!("Not shared: {reason}"));
    app.shares.set(canvas.clone(), status);
}

/// `canvas`'s links could not be taken away: they may still open it.
pub(crate) fn revoke_failed(app: &mut App, canvas: CanvasId, reason: &str) {
    let status = Status::Failed(format!("Its links may still work: {reason}"));
    app.shares.set(canvas, status);
}
