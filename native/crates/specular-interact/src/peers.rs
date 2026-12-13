//! Peer cursors: where each person in a shared canvas's live room points,
//! by name (ADR 0066).
//!
//! ```text
//! pointer moves --> settle --> Effect::SharePointer --> the room --> the others
//! the room --> ShareEvent::Peer / PeerLeft --> peers --> App::peer_cursors
//! ```
//!
//! Presence is never part of the document: it changes no undo step, no
//! shared state and no file. What this app sends is worked out after every
//! event from where the pointer is, so the desktop and the browser send the
//! same way: at most one frame each [`MIN_GAP_MS`], at once when the
//! pointer leaves, and again each [`HEARTBEAT_MS`] while it rests, so a
//! peer that has heard nothing for [`STALE_MS`] can be dropped.

use std::collections::BTreeMap;

use glam::DVec2;
use serde_json::{Value, json};

use crate::share_button::Status;
use crate::{App, CanvasId, Effect, ShareEvent};

/// The least time between two frames this app sends, 20 a second.
pub const MIN_GAP_MS: u64 = 50;
/// How often a resting pointer is sent again.
pub const HEARTBEAT_MS: u64 = 10_000;
/// How long a peer is kept without a word.
pub const STALE_MS: u64 = 30_000;

/// The longest name the room passes on (`MAX_NAME_CHARS` in
/// `server/src/presence.ts`); a frame is sized to fit one.
pub const MAX_NAME_CHARS: usize = 40;

/// The peer cursors' colours. A peer's is picked by its id, so every
/// screen in the room shows it in the same one.
pub const PEER_COLORS: [[u8; 3]; 8] = [
    [229, 72, 77],
    [16, 163, 127],
    [124, 58, 237],
    [234, 88, 12],
    [37, 99, 235],
    [219, 39, 119],
    [202, 138, 4],
    [8, 145, 178],
];

/// One peer's presence, as the room passes it on.
#[derive(Debug, Clone, PartialEq)]
pub struct RoomPeer {
    /// The id the room gave the peer's socket.
    pub id: String,
    /// What the peer goes by.
    pub name: String,
    /// Its pointer in canvas space, or `None` while off the canvas.
    pub at: Option<DVec2>,
}

/// This app's pointer, for the room.
#[derive(Debug, Clone, PartialEq)]
pub struct PeerPointer {
    /// What this app goes by.
    pub name: String,
    /// Where it points in canvas space, or `None` off the canvas.
    pub at: Option<DVec2>,
}

impl PeerPointer {
    /// The payload of the room's presence frame, the name trimmed and cut
    /// to [`MAX_NAME_CHARS`] as the room would.
    pub fn to_json(&self) -> String {
        let at = self.at.map_or(Value::Null, |at| json!([at.x, at.y]));
        let name: String = self.name.trim().chars().take(MAX_NAME_CHARS).collect();
        json!({ "name": name, "at": at }).to_string()
    }
}

/// What a presence frame from the room says about `canvas`'s peers, or
/// `None` for one this app does not understand.
pub fn room_presence(canvas: CanvasId, payload: &[u8]) -> Option<ShareEvent> {
    let value: Value = serde_json::from_slice(payload).ok()?;
    let id = value.get("peer")?.as_str()?.to_owned();
    if value.get("gone").and_then(Value::as_bool) == Some(true) {
        return Some(ShareEvent::PeerLeft { canvas, peer: id });
    }
    let name = value.get("name")?.as_str()?.to_owned();
    let at = match value.get("at")? {
        Value::Null => None,
        Value::Array(xy) => match xy.as_slice() {
            [x, y] => Some(DVec2::new(x.as_f64()?, y.as_f64()?)),
            _ => return None,
        },
        _ => return None,
    };
    Some(ShareEvent::Peer {
        canvas,
        peer: RoomPeer { id, name, at },
    })
}

/// One peer cursor as a frame draws it.
#[derive(Debug, Clone, PartialEq)]
pub struct PeerCursor {
    /// The tip, in canvas space.
    pub at: DVec2,
    /// The peer's name.
    pub name: String,
    /// Its colour, from [`PEER_COLORS`].
    pub color: [u8; 3],
}

#[derive(Debug, Clone, PartialEq)]
struct Heard {
    name: String,
    at: Option<DVec2>,
    /// When the room last spoke for this peer.
    at_ms: u64,
}

/// What was last sent, and where.
#[derive(Debug, Clone, PartialEq, Default)]
struct Sent {
    canvas: Option<CanvasId>,
    pointer: Option<PeerPointer>,
    /// When it went.
    at_ms: u64,
}

/// Every peer of every shared canvas, and what this app last told them.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct Peers {
    heard: BTreeMap<(CanvasId, String), Heard>,
    sent: Sent,
    /// What this app goes by, when the shell named it.
    name: Option<String>,
    /// Counts the changes to what is drawn.
    epoch: u64,
}

impl Peers {
    fn forget(&mut self, canvas: &CanvasId) {
        let before = self.heard.len();
        self.heard.retain(|(of, _), _| of != canvas);
        if self.heard.len() != before {
            self.epoch += 1;
        }
        // The room forgot this app's pointer too: send it again.
        if self.sent.canvas.as_ref() == Some(canvas) {
            self.sent.pointer = None;
            self.sent.at_ms = 0;
        }
    }
}

pub(crate) fn heard(app: &mut App, canvas: CanvasId, peer: RoomPeer) {
    let heard = Heard {
        name: peer.name,
        at: peer.at,
        at_ms: app.session.now_ms,
    };
    app.peers.heard.insert((canvas, peer.id), heard);
    app.peers.epoch += 1;
}

pub(crate) fn left(app: &mut App, canvas: CanvasId, peer: String) {
    if app.peers.heard.remove(&(canvas, peer)).is_some() {
        app.peers.epoch += 1;
    }
}

/// The room's socket went away or came back: its peers are forgotten until
/// it says who is there.
pub(crate) fn forget(app: &mut App, canvas: &CanvasId) {
    app.peers.forget(canvas);
}

pub(crate) fn named(app: &mut App, name: String) {
    app.peers.name = Some(name);
}

/// Drops the peers that have gone quiet.
pub(crate) fn on_tick(app: &mut App) {
    let now = app.session.now_ms;
    let before = app.peers.heard.len();
    (app.peers.heard).retain(|_, heard| now.saturating_sub(heard.at_ms) < STALE_MS);
    if app.peers.heard.len() != before {
        app.peers.epoch += 1;
    }
}

/// After every event: tells the room where the pointer is now, if that is
/// news and the last frame was long enough ago. A canvas left behind is
/// told the pointer is gone.
pub(crate) fn settle(app: &mut App, effects: &mut Vec<Effect>) {
    let now = app.session.now_ms;
    let canvas = app
        .history
        .is_shared()
        .then(|| app.space.active().id.clone());
    if app.peers.sent.canvas != canvas {
        if let Some(old) = app.peers.sent.canvas.take()
            && let Some(mut pointer) = app.peers.sent.pointer.take()
            && pointer.at.is_some()
        {
            pointer.at = None;
            effects.push(Effect::SharePointer {
                canvas: old,
                pointer,
            });
        }
        app.peers.sent = Sent {
            canvas: canvas.clone(),
            ..Sent::default()
        };
    }
    let Some(canvas) = canvas else {
        return;
    };
    let at =
        (app.session.pointer).map(|screen| app.session.camera.screen_to_world(screen).as_dvec2());
    let pointer = PeerPointer {
        name: name_of(app, &canvas),
        at,
    };
    let sent = &app.peers.sent;
    let since = now.saturating_sub(sent.at_ms);
    let first = sent.pointer.is_none();
    // Off the canvas, a new name is nothing the room can show.
    let off = pointer.at.is_none() && sent.pointer.as_ref().is_some_and(|was| was.at.is_none());
    let news = sent.pointer.as_ref() != Some(&pointer) && !off;
    // A pointer that left goes at once: a cursor left standing is worse
    // than one frame over the rate.
    let due = first || since >= MIN_GAP_MS || (news && pointer.at.is_none());
    let resting = pointer.at.is_some() && since >= HEARTBEAT_MS;
    if (news && due) || resting {
        // A pointer never on the canvas has nothing to take back.
        if first && pointer.at.is_none() {
            app.peers.sent.pointer = Some(pointer);
            return;
        }
        app.peers.sent.pointer = Some(pointer.clone());
        app.peers.sent.at_ms = now;
        effects.push(Effect::SharePointer { canvas, pointer });
    }
}

/// The shell's name for this app, or who it is to the canvas: whoever
/// published it is its owner, and whoever joined through a link a guest,
/// as the share server's comments say.
fn name_of(app: &App, canvas: &CanvasId) -> String {
    if let Some(name) = &app.peers.name {
        return name.clone();
    }
    match app.shares.of(canvas) {
        Some(Status::Joined(_)) => "Guest",
        Some(Status::Publishing { .. } | Status::Published(_) | Status::Failed(_)) | None => {
            "Owner"
        }
    }
    .to_owned()
}

/// The colour of the peer `id`, the same on every screen.
pub fn peer_color(id: &str) -> [u8; 3] {
    // FNV-1a: small, and the same in every build.
    let hash = (id.bytes()).fold(0x811c_9dc5_u32, |hash, byte| {
        (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193)
    });
    PEER_COLORS[hash as usize % PEER_COLORS.len()]
}

impl App {
    /// The peer cursors on the canvas shown, by peer id.
    pub fn peer_cursors(&self) -> Vec<PeerCursor> {
        let canvas = &self.space.active().id;
        (self.peers.heard.iter())
            .filter(|((of, _), _)| of == canvas)
            .filter_map(|((_, id), heard)| {
                Some(PeerCursor {
                    at: heard.at?,
                    name: heard.name.clone(),
                    color: peer_color(id),
                })
            })
            .collect()
    }

    /// Counts the changes to the peer cursors, so a shell can tell a frame
    /// is owed when only they moved.
    pub fn peer_cursor_epoch(&self) -> u64 {
        self.peers.epoch
    }
}
