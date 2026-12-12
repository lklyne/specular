//! A page has one pointer and one keyboard, and clients take turns at them.
//!
//! Two clients pressing at once would interleave their presses and
//! releases, and the page would see neither click. So while one client's
//! mouse button or finger is down, another client's mouse and touch input
//! waits for it to lift.
//!
//! Keys go to whatever has the focus, which agent-browser sets by script
//! just before it types. So while one client's keys are going in, from its
//! first key until it sends anything else or pauses, everything another
//! client sends waits, and a held key whose cursor arrives meanwhile keeps
//! its hold until the keyboard is free.
//!
//! Nothing waits its turn longer than [`HOLD_CEILING_MS`].
//!
//! [`HOLD_CEILING_MS`]: super::HOLD_CEILING_MS

use serde_json::{Map, Value};

use super::hold::Queued;
use super::input::{self, Input, PAUSE_MS};
use super::{ClientId, Out, PageProxy};

fn method(message: &Map<String, Value>) -> &str {
    (message.get("method").and_then(Value::as_str)).unwrap_or_default()
}

fn read(message: &Map<String, Value>) -> Option<Input> {
    input::read(
        method(message),
        message.get("params").unwrap_or(&Value::Null),
    )
}

/// Whether `message` is part of typing: a key going down or up, or text.
fn typing(message: &Map<String, Value>) -> bool {
    matches!(
        method(message),
        "Input.dispatchKeyEvent" | "Input.insertText" | "Input.imeSetComposition"
    )
}

impl PageProxy {
    /// Queues `queued` when it must wait its turn; gives it back otherwise.
    /// A message from the client whose keys are going in that is not part
    /// of typing ends its turn at the keyboard.
    pub(super) fn wait_turn(
        &mut self,
        client: ClientId,
        queued: Queued,
        now_ms: u64,
    ) -> Option<Queued> {
        if self.keys == Some(client) && !typing(&queued.message) {
            self.keys = None;
        }
        if !self.waits(client, &queued) {
            return Some(queued);
        }
        if let Some(state) = self.clients.get_mut(&client) {
            state.input.behind.push_back(queued);
            state.input.blocked_since.get_or_insert(now_ms);
        }
        None
    }

    fn waits(&self, client: ClientId, queued: &Queued) -> bool {
        let other = |owner: Option<ClientId>| owner.is_some_and(|owner| owner != client);
        let pointer = read(&queued.message).is_some_and(Input::is_pointer);
        other(self.keys) || (pointer && other(self.pointer))
    }

    /// Whether a key of `client`'s must wait for another client's keys.
    pub(super) fn keys_busy(&self, client: ClientId) -> bool {
        self.keys.is_some_and(|owner| owner != client)
    }

    /// Notes `client`'s input going to the page: a press or a touch takes
    /// the pointer, a release or the touch's end lets it go, and a key
    /// takes the keyboard.
    pub(super) fn note_turn(&mut self, client: ClientId, input: Input) {
        match input {
            Input::MousePress { .. } | Input::TouchStart { .. } => self.pointer = Some(client),
            Input::MouseRelease { .. } | Input::TouchEnd => {
                if self.pointer == Some(client) {
                    self.pointer = None;
                }
            }
            Input::Key => self.keys = Some(client),
            Input::MouseMove { .. } | Input::TouchMove { .. } | Input::Other => {}
        }
    }

    /// Takes what waits behind `client`'s last input, in order, until one
    /// of those is held or must wait its turn.
    pub(super) fn drain(&mut self, client: ClientId, now_ms: u64, out: &mut Vec<Out>) {
        loop {
            let Some(state) = self.clients.get_mut(&client) else {
                return;
            };
            if state.input.held.is_some() || state.input.blocked_since.is_some() {
                return;
            }
            let Some(next) = state.input.behind.pop_front() else {
                return;
            };
            if self.waits(client, &next) {
                if let Some(state) = self.clients.get_mut(&client) {
                    state.input.behind.push_front(next);
                    state.input.blocked_since = Some(now_ms);
                }
                return;
            }
            self.consider(client, next.message, next.paused, now_ms, out);
        }
    }

    /// Lets the clients that waited their turn go on, once it is theirs:
    /// first the held keys whose cursors arrived, then whatever was
    /// queued, the longest waiting first.
    pub(super) fn wake(&mut self, now_ms: u64, out: &mut Vec<Out>) {
        let arrived: Vec<ClientId> = (self.clients.iter())
            .filter(|(_, state)| (state.input.held.as_ref()).is_some_and(|held| held.arrived))
            .map(|(client, _)| *client)
            .collect();
        for client in arrived {
            if !self.keys_busy(client) {
                self.go(client, now_ms, out);
            }
        }
        let mut waiting: Vec<(u64, ClientId)> = (self.clients.iter())
            .filter_map(|(client, state)| Some((state.input.blocked_since?, *client)))
            .collect();
        waiting.sort_unstable();
        for (since, client) in waiting {
            if let Some(state) = self.clients.get_mut(&client) {
                state.input.blocked_since = None;
            }
            self.drain(client, now_ms, out);
            // Still waiting: it keeps the time it began to.
            if let Some(state) = self.clients.get_mut(&client)
                && state.input.blocked_since.is_some()
            {
                state.input.blocked_since = Some(since);
            }
        }
    }

    /// The keyboard is let go by a client that stopped typing a pause ago,
    /// and the pointer and keyboard by any that held them while another
    /// waited its turn as long as a hold may.
    pub(super) fn end_turns(&mut self, now_ms: u64, overdue: bool) {
        let paused = (self.keys.and_then(|owner| self.clients.get(&owner)))
            .and_then(|state| state.input.gesture.last_ms())
            .is_none_or(|last| now_ms >= last + PAUSE_MS);
        if paused || overdue {
            self.keys = None;
        }
        if overdue {
            self.pointer = None;
        }
    }

    /// When the keyboard's turn ends by a pause, while another waits.
    pub(super) fn turn_ends(&self) -> Option<u64> {
        let waiting = (self.clients.values()).any(|state| {
            state.input.blocked_since.is_some()
                || (state.input.held.as_ref()).is_some_and(|held| held.arrived)
        });
        let owner = self.keys.filter(|_| waiting)?;
        let last = self.clients.get(&owner)?.input.gesture.last_ms()?;
        Some(last + PAUSE_MS)
    }
}
