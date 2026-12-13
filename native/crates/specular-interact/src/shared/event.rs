//! What reaches a shared canvas from its room, its share server and its
//! shell, and where each goes.

use super::room::{connected, join, receive, start};
use crate::space::CanvasId;
use crate::{App, Effect};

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
