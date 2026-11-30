//! Holding the input that begins a gesture until the agent's cursor is
//! there (ADR 0064).
//!
//! ```text
//! mouseMoved (new point) --held--> looks --> Out::Held --> release --> page
//! mousePressed, the drag's moves, mouseReleased -----------------------> page, Out::Passed
//! ```
//!
//! A gesture begins with a mouse move or press, or a touch, that lands
//! away from where the client last pointed or comes after a pause in its
//! input, or with the first key after a pause. That input is held, the
//! page is asked how far it is scrolled (and, for a key, where the focused
//! element is; for a frame's session, where the frame sits), and then
//! [`Out::Held`] names the point. The input goes to the page on
//! [`PageProxy::release`], or after [`HOLD_CEILING_MS`] on
//! [`PageProxy::expire`]. Whatever the client sends meanwhile waits behind
//! it in order. The rest of the gesture is not held: it goes at once and
//! [`Out::Passed`] lets the cursor follow its points.
//!
//! An input whose point cannot be read goes at once with no cursor: a key
//! with only the body focused, or input on a frame whose place is unknown.

use std::collections::VecDeque;

use glam::DVec2;
use serde_json::{Map, Value};
use specular_interact::AgentInput;

use super::input::{self, Gesture, Input};
use super::look::{self, Asked, Look};
use super::{ClientId, Out, PageProxy};

/// The longest an input is held, in milliseconds, whatever its cursor is
/// doing.
pub const HOLD_CEILING_MS: u64 = 1_000;

/// Names one held input of a [`PageProxy`].
pub type HoldId = u64;

/// One answer a held input waits for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Answer<T> {
    Waiting,
    Got(T),
    Failed,
}

impl<T: Copy> Answer<T> {
    const fn got(self) -> Option<T> {
        match self {
            Self::Got(value) => Some(value),
            Self::Waiting | Self::Failed => None,
        }
    }

    const fn waiting(&self) -> bool {
        matches!(self, Self::Waiting)
    }
}

/// What one client's input has done lately, and what of it is held.
#[derive(Debug, Default)]
pub(super) struct InputState {
    /// Whether the client's input is held at all: only a client an agent's
    /// cursor stands for.
    pub(super) holds: bool,
    gesture: Gesture,
    pub(super) held: Option<Hold>,
    /// What it sent after the held input, in order.
    behind: VecDeque<Queued>,
}

#[derive(Debug)]
struct Queued {
    message: Map<String, Value>,
    paused: bool,
}

/// A held input.
#[derive(Debug)]
pub(super) struct Hold {
    pub(super) id: HoldId,
    message: Map<String, Value>,
    input: Input,
    kind: AgentInput,
    session: Option<String>,
    /// The pointer's point, in the session's CSS pixels. `None` for a key.
    at: Option<DVec2>,
    since_ms: u64,
    pub(super) scroll: Answer<DVec2>,
    /// The focused element's centre, for a key.
    pub(super) focus: Option<Answer<Option<DVec2>>>,
    /// Where the frame sits in the page, for a frame's session.
    pub(super) offset: Option<Answer<DVec2>>,
    /// Whether [`Out::Held`] has named it.
    named: bool,
}

impl PageProxy {
    /// Takes one message from `client`: queued behind its held input, held
    /// itself, or routed.
    pub(super) fn take(
        &mut self,
        client: ClientId,
        message: Map<String, Value>,
        now_ms: u64,
        out: &mut Vec<Out>,
    ) {
        let input = (message.get("method").and_then(Value::as_str))
            .is_some_and(|method| method.starts_with("Input."));
        let Some(state) = (self.clients.get_mut(&client)).filter(|state| state.input.holds) else {
            self.route(client, message, out);
            return;
        };
        let paused = input && state.input.gesture.arrive(now_ms);
        if state.input.held.is_some() {
            state.input.behind.push_back(Queued { message, paused });
            return;
        }
        self.consider(client, message, paused, now_ms, out);
    }

    /// Holds `message` when it begins a gesture and routes it otherwise.
    fn consider(
        &mut self,
        client: ClientId,
        message: Map<String, Value>,
        paused: bool,
        now_ms: u64,
        out: &mut Vec<Out>,
    ) {
        let method = (message.get("method").and_then(Value::as_str)).unwrap_or_default();
        let params = message.get("params").unwrap_or(&Value::Null);
        let Some(input) = input::read(method, params) else {
            self.route(client, message, out);
            return;
        };
        let session = (message.get("sessionId").and_then(Value::as_str)).map(str::to_owned);
        let begins = (self.clients.get(&client)).and_then(|state| {
            state
                .input
                .gesture
                .begins(input, paused, session.as_deref())
        });
        let Some((kind, at)) = begins else {
            self.pass(client, message, input, session.as_deref(), true, out);
            return;
        };
        let frame = session
            .as_deref()
            .filter(|session| self.is_frame(client, session));
        let target = frame
            .and_then(|frame| self.frames.get(frame))
            .map(|frame| frame.target.clone());
        if frame.is_some() && target.is_none() {
            self.pass(client, message, input, session.as_deref(), false, out);
            return;
        }
        self.next_hold += 1;
        let id = self.next_hold;
        let key = kind == AgentInput::Key;
        let focus_here = key && frame.is_none();
        let scroll = Asked::View {
            scroll: true,
            focus: focus_here,
        };
        self.ask(
            client,
            id,
            scroll,
            |look| look::view(look, None, focus_here),
            out,
        );
        if let Some(frame) = frame.map(str::to_owned) {
            if key {
                let focus = Asked::View {
                    scroll: false,
                    focus: true,
                };
                self.ask(
                    client,
                    id,
                    focus,
                    |look| look::view(look, Some(&frame), true),
                    out,
                );
            }
            let target = target.unwrap_or_default();
            self.ask(
                client,
                id,
                Asked::Owner,
                |look| look::owner(look, &target),
                out,
            );
        }
        let hold = Hold {
            id,
            message,
            input,
            kind,
            at,
            since_ms: now_ms,
            scroll: Answer::Waiting,
            focus: key.then_some(Answer::Waiting),
            offset: frame.map(|_| Answer::Waiting),
            session,
            named: false,
        };
        if let Some(state) = self.clients.get_mut(&client) {
            state.input.held = Some(hold);
        }
    }

    /// Routes an input to the page and notes it. With `follow`, the cursor
    /// follows its point.
    fn pass(
        &mut self,
        client: ClientId,
        message: Map<String, Value>,
        input: Input,
        session: Option<&str>,
        follow: bool,
        out: &mut Vec<Out>,
    ) {
        let followed = (self.clients.get_mut(&client))
            .and_then(|state| state.input.gesture.forwarded(input, session));
        let offset = self.offset_of(client, session);
        self.route(client, message, out);
        if follow && let Some(((kind, at), offset)) = followed.zip(offset) {
            out.push(Out::Passed {
                client,
                input: kind,
                at: at + offset,
            });
        }
    }

    /// Whether `session` is a frame's, which the page made itself.
    fn is_frame(&self, client: ClientId, session: &str) -> bool {
        (self.clients.get(&client))
            .is_none_or(|state| !state.sessions.iter().any(|held| held == session))
    }

    /// Where the frame of `session` sits in the page, as last read: zero
    /// for the page's own session, `None` for a frame never read.
    fn offset_of(&self, client: ClientId, session: Option<&str>) -> Option<DVec2> {
        match session.filter(|session| self.is_frame(client, session)) {
            None => Some(DVec2::ZERO),
            Some(frame) => self.frames.get(frame).and_then(|frame| frame.offset),
        }
    }

    pub(super) fn ask(
        &mut self,
        client: ClientId,
        hold: HoldId,
        asked: Asked,
        message: impl FnOnce(i32) -> String,
        out: &mut Vec<Out>,
    ) {
        let id = self.fresh_look();
        self.looks.insert(
            id,
            Look {
                client,
                hold,
                asked,
            },
        );
        out.push(Out::ToPage {
            id,
            message: message(id),
        });
    }

    /// Names the held input's point once every answer is in, or sends the
    /// input on at once when the point cannot be read.
    pub(super) fn settle(&mut self, client: ClientId, now_ms: u64, out: &mut Vec<Out>) {
        let Some(held) =
            (self.clients.get_mut(&client)).and_then(|state| state.input.held.as_mut())
        else {
            return;
        };
        let waiting = held.scroll.waiting()
            || held.focus.as_ref().is_some_and(Answer::waiting)
            || held.offset.as_ref().is_some_and(Answer::waiting);
        if held.named || waiting {
            return;
        }
        let offset = held.offset.map_or(Some(DVec2::ZERO), Answer::got);
        let point = held.focus.map_or(held.at, |focus| focus.got().flatten());
        let Some((offset, point)) = offset.zip(point) else {
            self.forward(client, now_ms, out);
            return;
        };
        held.named = true;
        out.push(Out::Held {
            client,
            hold: held.id,
            input: held.kind,
            at: point + offset,
            scroll: held.scroll.got(),
        });
        // The rest of the gesture is followed with the offset just read.
        let frame = (held.offset.is_some())
            .then(|| held.session.clone())
            .flatten();
        if let Some(frame) = frame.and_then(|frame| self.frames.get_mut(&frame)) {
            frame.offset = Some(offset);
        }
    }

    /// Sends `client`'s held input on, then what waited behind it, until
    /// one of those is held in turn.
    fn forward(&mut self, client: ClientId, now_ms: u64, out: &mut Vec<Out>) {
        let Some(held) = (self.clients.get_mut(&client)).and_then(|state| state.input.held.take())
        else {
            return;
        };
        self.pass(
            client,
            held.message,
            held.input,
            held.session.as_deref(),
            false,
            out,
        );
        while let Some(state) = self.clients.get_mut(&client)
            && state.input.held.is_none()
            && let Some(next) = state.input.behind.pop_front()
        {
            self.consider(client, next.message, next.paused, now_ms, out);
        }
    }

    /// The cursor of `client`'s held input `hold` has arrived: the input
    /// goes to the page. A hold already sent on is left alone.
    pub fn release(&mut self, client: ClientId, hold: HoldId, now_ms: u64) -> Vec<Out> {
        let mut out = Vec::new();
        let current = (self.clients.get(&client))
            .and_then(|state| state.input.held.as_ref())
            .map(|held| held.id);
        if current == Some(hold) {
            self.forward(client, now_ms, &mut out);
        }
        out
    }

    /// Sends on every input held for [`HOLD_CEILING_MS`] or longer by
    /// `now_ms`.
    pub fn expire(&mut self, now_ms: u64) -> Vec<Out> {
        let due: Vec<ClientId> = (self.clients.iter())
            .filter(|(_, state)| {
                (state.input.held.as_ref())
                    .is_some_and(|held| now_ms >= held.since_ms + HOLD_CEILING_MS)
            })
            .map(|(client, _)| *client)
            .collect();
        let mut out = Vec::new();
        for client in due {
            self.forward(client, now_ms, &mut out);
        }
        out
    }

    /// When the oldest held input reaches its ceiling, or `None` when
    /// nothing is held.
    pub fn next_ceiling(&self) -> Option<u64> {
        (self.clients.values())
            .filter_map(|state| state.input.held.as_ref())
            .map(|held| held.since_ms + HOLD_CEILING_MS)
            .min()
    }
}
