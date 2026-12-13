//! The share effects: publishing a canvas, taking its links away, a live
//! room connection per shared canvas, the updates handed to it, and what the
//! rooms sent, told to the app.

use std::collections::HashMap;
use std::sync::mpsc::{self, Receiver, TryRecvError};

use specular_interact::{CanvasId, Event, PeerPointer, ShareEvent, room_presence};

use super::runtime::{Runtime, ShellWindow};
use super::share_snapshots::Snapshots;
use crate::share::assets::AssetWorker;
use crate::share::publish::{self, Note, Publish};
use crate::share::{Incoming, LiveLink, ShareLink, revoke};

/// The live room connection of each shared canvas, the publishes and
/// revokes in flight, and the page snapshots still to draw for a publish.
#[derive(Debug, Default)]
pub(crate) struct Shares {
    live: HashMap<CanvasId, LiveLink>,
    /// The link each live room was opened with, for its files.
    pub(super) links: HashMap<CanvasId, ShareLink>,
    /// The shared canvases' files on their way to or from the server.
    pub(super) assets: AssetWorker,
    publishing: Vec<(CanvasId, Receiver<Note>)>,
    revoking: Vec<(CanvasId, Receiver<Result<(), String>>)>,
    pub(super) snapshots: Vec<Snapshots>,
}

impl<W: ShellWindow> Runtime<W> {
    pub(super) fn share_publish(&mut self, canvas: CanvasId, title: String) {
        self.write_canvas(&canvas);
        // The pages are drawn one a turn (`snapshot_one`), so the window
        // keeps answering while the publish waits for them.
        let to_draw = if canvas == self.app.space().active().id {
            self.snapshot_pages()
        } else {
            Vec::new()
        };
        let told = if let Some(file) = self.canvas_file(&canvas) {
            let (send, pages) = mpsc::channel();
            let page_count = to_draw.len();
            if page_count > 0 {
                self.start_snapshots(to_draw, send);
            }
            publish::start(Publish {
                file,
                title,
                server: publish::server(),
                page_count,
                pages,
            })
        } else {
            let (tell, told) = mpsc::channel();
            let _ = tell.send(Note::Failed("the canvas has no file to publish".to_owned()));
            told
        };
        self.shares.publishing.push((canvas, told));
    }

    pub(super) fn share_revoke(&mut self, canvas: &CanvasId) {
        let answer = if let Some(file) = self.canvas_file(canvas) {
            revoke::start(file, publish::server())
        } else {
            let (answer, answered) = mpsc::channel();
            let _ = answer.send(Err("the canvas has no file".to_owned()));
            answered
        };
        self.shares.revoking.push((canvas.clone(), answer));
    }

    fn canvas_file(&self, canvas: &CanvasId) -> Option<std::path::PathBuf> {
        (self.files.as_ref()).and_then(|files| files.path_of(&self.app, canvas))
    }

    pub(super) fn share_connect(&mut self, canvas: CanvasId, link: &str) {
        let started = ShareLink::parse(link).and_then(|link| {
            let live = LiveLink::start(link.clone());
            live.map(|live| (link, live))
                .map_err(|error| format!("cannot start the share thread: {error}"))
        });
        match started {
            // A canvas connected again replaces its old connection.
            Ok((link, live)) => {
                self.shares.links.insert(canvas.clone(), link);
                self.shares.live.insert(canvas, live);
            }
            Err(error) => tracing::warn!("the canvas is not shared: {error}"),
        }
    }

    pub(super) fn share_send(&mut self, canvas: &CanvasId, update: Vec<u8>) {
        if let Some(live) = self.shares.live.get(canvas) {
            live.send(update);
        } else {
            tracing::debug!("share update for {canvas}: {} bytes, no room", update.len());
        }
    }

    pub(super) fn share_pointer(&mut self, canvas: &CanvasId, pointer: &PeerPointer) {
        if let Some(live) = self.shares.live.get(canvas) {
            live.send_presence(pointer.to_json().into_bytes());
        }
    }

    pub(super) fn share_disconnect(&mut self, canvas: &CanvasId) {
        self.shares.live.remove(canvas);
        self.shares.links.remove(canvas);
    }

    /// Whether a room, a publish or a revoke may answer with no event to
    /// wake the loop, or a page snapshot is still to draw.
    pub(super) fn sharing(&self) -> bool {
        !self.shares.live.is_empty()
            || !self.shares.publishing.is_empty()
            || !self.shares.revoking.is_empty()
            || !self.shares.snapshots.is_empty()
            || self.shares.assets.busy()
    }

    /// Tells the app what every publish, revoke and room answered since the
    /// last turn.
    pub(super) fn take_share_notices(&mut self) {
        self.snapshot_one();
        let mut events = Vec::new();
        self.shares.publishing.retain(|(canvas, told)| {
            loop {
                let canvas = canvas.clone();
                match told.try_recv() {
                    Ok(Note::Links(links)) => events.push(ShareEvent::Links { canvas, links }),
                    Ok(Note::Progress { sent, total }) => events.push(ShareEvent::Progress {
                        canvas,
                        sent,
                        total,
                    }),
                    Ok(Note::Done(links)) => {
                        events.push(ShareEvent::Published { canvas, links });
                        break false;
                    }
                    Ok(Note::Failed(reason)) => {
                        tracing::warn!("the canvas was not published: {reason}");
                        events.push(ShareEvent::PublishFailed { canvas, reason });
                        break false;
                    }
                    Err(TryRecvError::Empty) => break true,
                    Err(TryRecvError::Disconnected) => {
                        let reason = "publishing stopped".to_owned();
                        events.push(ShareEvent::PublishFailed { canvas, reason });
                        break false;
                    }
                }
            }
        });
        self.shares
            .revoking
            .retain(|(canvas, answer)| match answer.try_recv() {
                Ok(Err(reason)) => {
                    tracing::warn!("the canvas's links were not revoked: {reason}");
                    let canvas = canvas.clone();
                    events.push(ShareEvent::RevokeFailed { canvas, reason });
                    false
                }
                Err(TryRecvError::Empty) => true,
                Ok(Ok(())) | Err(TryRecvError::Disconnected) => false,
            });
        let mut refused = Vec::new();
        for (canvas, live) in &self.shares.live {
            while let Some(incoming) = live.take() {
                let canvas = canvas.clone();
                events.extend(match incoming {
                    Incoming::State(state) => Some(ShareEvent::Connected { canvas, state }),
                    Incoming::Update(update) => Some(ShareEvent::Receive { canvas, update }),
                    Incoming::Presence(payload) => room_presence(canvas, &payload),
                    Incoming::Dropped => Some(ShareEvent::Dropped { canvas }),
                    Incoming::Refused(reason) => {
                        refused.push(canvas.clone());
                        Some(ShareEvent::Ended { canvas, reason })
                    }
                });
            }
        }
        for canvas in refused {
            self.shares.live.remove(&canvas);
            self.shares.links.remove(&canvas);
        }
        events.extend(self.take_asset_answers());
        for event in events {
            self.dispatch(Event::Share(event));
        }
    }
}
