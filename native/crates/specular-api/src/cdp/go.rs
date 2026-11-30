//! Sending a held input on: when its cursor arrives and it is its turn, or
//! when it has been held for [`HOLD_CEILING_MS`], and then what waited
//! behind it.

use super::hold::{HOLD_CEILING_MS, HoldId, Queued};
use super::{ClientId, Out, PageProxy};

impl PageProxy {
    /// Sends `client`'s held input on, then what waited behind it, until
    /// one of those is held in turn. Unless `forced`, it waits its turn: it
    /// keeps its hold while another client's keys go in, and pointer input
    /// goes back in the queue while another's button is down.
    pub(super) fn forward(
        &mut self,
        client: ClientId,
        now_ms: u64,
        forced: bool,
        out: &mut Vec<Out>,
    ) {
        let keys_busy = !forced && self.keys_busy(client);
        let owner = self.pointer.filter(|owner| *owner != client && !forced);
        let Some(state) = self.clients.get_mut(&client) else {
            return;
        };
        if keys_busy && let Some(held) = state.input.held.as_mut() {
            held.arrived = true;
            return;
        }
        let Some(held) = state.input.held.take() else {
            return;
        };
        state.input.gesture.sent(now_ms);
        if owner.is_some() && held.input.is_pointer() {
            let queued = Queued {
                message: held.message,
                paused: true,
            };
            state.input.behind.push_front(queued);
            state.input.blocked_since = Some(now_ms);
            return;
        }
        self.pass(
            client,
            held.message,
            held.input,
            held.session.as_deref(),
            false,
            out,
        );
        self.drain(client, now_ms, out);
    }

    /// The cursor of `client`'s held input `hold` has arrived: the input
    /// goes to the page. A hold already sent on is left alone.
    pub fn release(&mut self, client: ClientId, hold: HoldId, now_ms: u64) -> Vec<Out> {
        let mut out = Vec::new();
        let current = (self.clients.get(&client))
            .and_then(|state| state.input.held.as_ref())
            .map(|held| held.id);
        if current == Some(hold) {
            self.go(client, now_ms, &mut out);
        }
        self.wake(now_ms, &mut out);
        out
    }

    /// Sends `client`'s held input on once it is its turn: a key's element
    /// is focused again first, and the key goes on the page's answer.
    pub(super) fn go(&mut self, client: ClientId, now_ms: u64, out: &mut Vec<Out>) {
        let busy = self.keys_busy(client);
        let Some(held) =
            (self.clients.get_mut(&client)).and_then(|state| state.input.held.as_mut())
        else {
            return;
        };
        held.arrived = busy;
        if busy {
            return;
        }
        if !held.input.is_pointer() {
            self.keys = Some(client);
        }
        if !self.refocus(client, out) {
            self.forward(client, now_ms, false, out);
        }
    }

    /// Sends on every input held, or waiting its turn, for
    /// [`HOLD_CEILING_MS`] or longer by `now_ms`, and ends a keyboard turn
    /// whose client has paused.
    pub fn expire(&mut self, now_ms: u64) -> Vec<Out> {
        let due = |since: u64| now_ms >= since + HOLD_CEILING_MS;
        let held: Vec<ClientId> = (self.clients.iter())
            .filter(|(_, state)| (state.input.held.as_ref()).is_some_and(|held| due(held.since_ms)))
            .map(|(client, _)| *client)
            .collect();
        let blocked: Vec<ClientId> = (self.clients.iter())
            .filter(|(_, state)| state.input.blocked_since.is_some_and(due))
            .map(|(client, _)| *client)
            .collect();
        let mut out = Vec::new();
        self.end_turns(now_ms, !blocked.is_empty());
        for client in held {
            self.forward(client, now_ms, true, &mut out);
        }
        for client in blocked {
            if let Some(state) = self.clients.get_mut(&client) {
                state.input.blocked_since = None;
            }
            self.drain(client, now_ms, &mut out);
        }
        self.wake(now_ms, &mut out);
        out
    }

    /// Whether any input has been held, or waited its turn, for
    /// [`HOLD_CEILING_MS`] by `now_ms`.
    pub fn overdue(&self, now_ms: u64) -> bool {
        (self.clients.values()).any(|state| {
            let held = state.input.held.as_ref().map(|held| held.since_ms);
            (held.into_iter().chain(state.input.blocked_since))
                .any(|since| now_ms >= since + HOLD_CEILING_MS)
        })
    }

    /// When the oldest held or waiting input reaches its ceiling, or a
    /// keyboard turn others wait for ends by a pause; `None` when nothing
    /// waits.
    pub fn next_ceiling(&self) -> Option<u64> {
        let held = (self.clients.values())
            .filter_map(|state| state.input.held.as_ref())
            .map(|held| held.since_ms);
        let blocked = (self.clients.values()).filter_map(|state| state.input.blocked_since);
        held.chain(blocked)
            .map(|since| since + HOLD_CEILING_MS)
            .chain(self.turn_ends())
            .min()
    }
}
