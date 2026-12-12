//! The live room (ADR 0050): what it sends comes in as share events, and an
//! edit link's own changes go out through [`Viewer::take_live_updates`].
//! Every link's pointer goes out through [`Viewer::take_presence`] once the
//! canvas is live (ADR 0066).

use specular_interact::{Event, ShareEvent, room_presence};

use super::{Mode, Viewer};
use crate::{Access, Policy};

impl Viewer {
    /// The live room's whole state, the first frame of each connection to
    /// it. From the first one the canvas is the live one, not the published
    /// one, and every [`live_update`](Self::live_update) moves it on. An
    /// empty state is a room nobody has shared into yet, which the browser
    /// never shares into itself.
    pub fn live_state(&mut self, state: Vec<u8>) {
        if state.is_empty() {
            return;
        }
        let canvas = self.app.space().active().id.clone();
        let event = if self.access == Access::Edit {
            // Joins the room, or after a dropped connection merges it and
            // sends back whatever the room missed.
            ShareEvent::Connected { canvas, state }
        } else if self.app.is_shared() {
            ShareEvent::Receive {
                canvas,
                update: state,
            }
        } else {
            ShareEvent::Join(state)
        };
        self.live(event);
    }

    /// One update from the live room. The first into a room that was
    /// empty is the sharer's whole canvas, which the viewer joins.
    pub fn live_update(&mut self, update: Vec<u8>) {
        let event = if self.app.is_shared() {
            let canvas = self.app.space().active().id.clone();
            ShareEvent::Receive { canvas, update }
        } else {
            ShareEvent::Join(update)
        };
        self.live(event);
    }

    /// Whether the canvas is the live one.
    pub fn is_live(&self) -> bool {
        self.app.is_shared()
    }

    /// The room will not have this link again: it was revoked or reset.
    /// From then on the viewer only looks, so nothing is made here that
    /// could not reach anyone.
    pub fn link_ended(&mut self) {
        self.access = Access::View;
        self.accept();
        self.set_mode(Mode::Pan);
    }

    /// What an edit link changed since the last call, as yrs updates for
    /// the page to send to the room, oldest first. While the socket is
    /// closed the page holds them; the room merges them whenever they come.
    pub fn take_live_updates(&mut self) -> Vec<Vec<u8>> {
        std::mem::take(&mut self.live_out)
    }

    /// Queues an update for the room, when this viewer may edit. A viewer
    /// that may not sends nothing: the room would close its socket.
    pub(super) fn share_out(&mut self, update: Vec<u8>) {
        if self.policy() == Policy::Edit {
            self.live_out.push(update);
        }
    }

    /// Where the pointer is now, as the payload of the room's presence
    /// frame, when that is news to the room. Only the live canvas has one:
    /// before the room gives it, the published canvas is not the one the
    /// others see.
    pub fn take_presence(&mut self) -> Option<String> {
        self.presence_out.take()
    }

    /// A presence frame's payload from the room: a peer moved, left the
    /// canvas or closed its socket.
    pub fn live_presence(&mut self, payload: &[u8]) {
        let canvas = self.app.space().active().id.clone();
        if let Some(event) = room_presence(canvas, payload) {
            self.send(Event::Share(event));
        }
    }

    /// The room's socket closed: its peers are forgotten until it is back.
    pub fn live_dropped(&mut self) {
        let canvas = self.app.space().active().id.clone();
        self.send(Event::Share(ShareEvent::Dropped { canvas }));
    }

    /// The name the pointer goes by in the room.
    pub fn set_presence_name(&mut self, name: &str) {
        self.send(Event::Share(ShareEvent::Named(name.to_owned())));
    }

    /// Takes in what the room sent. The server's comments stay over it as
    /// guests.
    fn live(&mut self, event: ShareEvent) {
        self.send(Event::Share(event));
        self.accept();
    }
}
