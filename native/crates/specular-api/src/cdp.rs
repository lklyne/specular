//! One page's devtools endpoint, as a browser-level CDP client sees it.
//!
//! ```text
//! client  --Target.*-->  PageProxy              answered here: one target
//! client  --session-->   PageProxy  --> page    id rewritten, session dropped
//! client  <--session--   PageProxy  <-- page    id restored, session put back
//! client  --Input.*-->   PageProxy  ..held..    until the agent's cursor is there
//! ```
//!
//! A client such as agent-browser connects to what it takes for a browser:
//! it lists the targets, attaches to one and then talks to that session. A
//! [`PageProxy`] plays the browser for exactly one page. The `Target` domain
//! is answered here with that page alone, and everything addressed to the
//! session goes to the page's own devtools channel
//! ([`PageSource::devtools_send`](specular_core::PageSource::devtools_send)),
//! which no other page shares. So a client cannot see or drive another page
//! however many there are.
//!
//! A client an agent's cursor stands for has the input that begins each of
//! its gestures held until the cursor is drawn where the input lands
//! (the `hold` module): [`Out::Held`] names the point, [`PageProxy::release`] sends
//! the input on.
//!
//! Nothing here opens a socket, touches a page or reads a clock: messages
//! come in as text with the time they arrived and go out as [`Out`].

mod browser;
mod focus;
mod go;
mod hold;
mod inner;
mod input;
mod look;
mod target;
mod turns;

use self::browser::{refused_on_page, reply_error};
use self::hold::InputState;
pub use self::hold::{HOLD_CEILING_MS, HoldId};
pub use self::input::PAUSE_MS;
use self::look::Look;
pub use self::target::Target;

use std::collections::HashMap;

use glam::DVec2;
use serde_json::{Map, Value, json};
use specular_core::DEVTOOLS_CLIENT_ID_BASE;
use specular_interact::AgentInput;

/// One connected client of a [`PageProxy`].
pub type ClientId = u64;

/// The JSON-RPC code for a request the server will not carry out.
const SERVER_ERROR: i32 = -32000;
/// The JSON-RPC code for parameters that name nothing.
const INVALID_PARAMS: i32 = -32602;

/// The first id of the app's own devtools messages to a page, such as a
/// snapshot's script. A client's ids are kept below it, so an answer is
/// never taken for the other's.
pub const APP_ID_BASE: i32 = i32::MAX - (1 << 24);

/// The first id of the questions a [`PageProxy`] asks a page while it holds
/// an input. The shell's own scripts keep their ids between
/// [`APP_ID_BASE`] and this.
pub const LOOK_ID_BASE: i32 = APP_ID_BASE + (1 << 23);

/// Where a message goes next.
#[derive(Debug, Clone, PartialEq)]
pub enum Out {
    /// To this client, as is.
    ToClient(ClientId, String),
    /// To the page's devtools channel. `id` is the message's own id there;
    /// if it cannot be sent, say so with [`PageProxy::refuse`].
    ToPage {
        /// The id the message carries to the page.
        id: i32,
        /// The message.
        message: String,
    },
    /// `client`'s input is held. Call [`PageProxy::release`] with `hold`
    /// once its cursor is at `at`.
    Held {
        /// The client whose input it is.
        client: ClientId,
        /// What to release it by.
        hold: HoldId,
        /// What kind of input it is.
        input: AgentInput,
        /// Where it lands, in the page's viewport CSS pixels.
        at: DVec2,
        /// How far the page is scrolled, in CSS pixels, when it said.
        scroll: Option<DVec2>,
    },
    /// `client`'s input went to the page at `at`, in the page's viewport
    /// CSS pixels: its cursor follows.
    Passed {
        /// The client whose input it is.
        client: ClientId,
        /// What kind of input it is.
        input: AgentInput,
        /// Where it landed.
        at: DVec2,
    },
}

/// A request the page has not answered yet.
#[derive(Debug)]
struct Waiting {
    client: ClientId,
    /// The id the client gave it.
    id: Value,
    /// The session the client sent it on, when that is one made here. A
    /// session the page made itself (a frame or a worker) is in the page's
    /// answer already.
    session: Option<String>,
}

#[derive(Debug, Default)]
struct Client {
    /// The sessions this client holds on the page, made here.
    sessions: Vec<String>,
    input: InputState,
}

/// A frame the page attached a session for.
#[derive(Debug)]
struct Frame {
    /// Its target id, which is its frame id.
    target: String,
    /// Where it sits in the page's viewport, as last read.
    offset: Option<DVec2>,
}

/// The browser one page's clients talk to. See the module docs.
#[derive(Debug)]
pub struct PageProxy {
    target: Target,
    next_id: i32,
    next_session: u64,
    waiting: HashMap<i32, Waiting>,
    clients: HashMap<ClientId, Client>,
    /// The frames the page has sessions for, by session.
    frames: HashMap<String, Frame>,
    /// The questions asked about held inputs, by message id.
    looks: HashMap<i32, Look>,
    next_look: i32,
    next_hold: HoldId,
    /// The client whose mouse button or finger is down on the page.
    pointer: Option<ClientId>,
    /// The client whose keys are going in.
    keys: Option<ClientId>,
}

impl PageProxy {
    /// A proxy for the page `target` describes, with no clients.
    pub fn new(target: Target) -> Self {
        Self {
            target,
            next_id: DEVTOOLS_CLIENT_ID_BASE,
            next_session: 0,
            waiting: HashMap::new(),
            clients: HashMap::new(),
            frames: HashMap::new(),
            looks: HashMap::new(),
            next_look: LOOK_ID_BASE,
            next_hold: 0,
            pointer: None,
            keys: None,
        }
    }

    /// The page as clients are told of it.
    pub const fn target(&self) -> &Target {
        &self.target
    }

    /// Follows the page to a new address or title.
    pub fn set_target(&mut self, url: &str, title: &str) {
        url.clone_into(&mut self.target.url);
        title.clone_into(&mut self.target.title);
    }

    /// Whether any client is connected.
    pub fn has_clients(&self) -> bool {
        !self.clients.is_empty()
    }

    /// A client connected. With `holds`, an agent's cursor stands for it
    /// and its input is held for the cursor.
    pub fn connect(&mut self, client: ClientId, holds: bool) {
        self.clients.entry(client).or_default().input.holds = holds;
    }

    /// A client went away at `now_ms`. What it asked and was not answered
    /// is forgotten, so a late answer goes nowhere, and what it held is
    /// dropped. Input that waited for its turn goes on.
    pub fn disconnect(&mut self, client: ClientId, now_ms: u64) -> Vec<Out> {
        self.clients.remove(&client);
        self.waiting.retain(|_, waiting| waiting.client != client);
        self.looks.retain(|_, look| look.client != client);
        if self.pointer == Some(client) {
            self.pointer = None;
        }
        if self.keys == Some(client) {
            self.keys = None;
        }
        let mut out = Vec::new();
        self.wake(now_ms, &mut out);
        out
    }

    /// Takes one message from `client`, arrived at `now_ms` on the
    /// shell's clock.
    pub fn from_client(&mut self, client: ClientId, text: &str, now_ms: u64) -> Vec<Out> {
        let Ok(Value::Object(message)) = serde_json::from_str::<Value>(text) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        self.take(client, message, now_ms, &mut out);
        self.wake(now_ms, &mut out);
        out
    }

    /// Routes one message from `client`: answered here, refused, or sent on
    /// to the page.
    fn route(&mut self, client: ClientId, mut message: Map<String, Value>, out: &mut Vec<Out>) {
        let id = message.get("id").cloned().unwrap_or(Value::Null);
        let method = (message.get("method").and_then(Value::as_str))
            .unwrap_or_default()
            .to_owned();
        let session = (message.get("sessionId").and_then(Value::as_str)).map(str::to_owned);
        let held = (self.clients.get(&client))
            .is_some_and(|c| session.as_ref().is_some_and(|s| c.sessions.contains(s)));

        // A session made here stands for the one target clients are shown.
        // The page would name itself by its own id, which nothing here
        // attaches by.
        let names_target = (message.get("params")).is_some_and(|p| !p["targetId"].is_null());
        if held && method == "Target.getTargetInfo" && !names_target {
            let reply = json!({ "id": id, "sessionId": session,
                "result": { "targetInfo": self.target.info(true) } });
            out.push(Out::ToClient(client, reply.to_string()));
            return;
        }
        if session.is_none() {
            let params = message.get("params").cloned().unwrap_or(Value::Null);
            if let Some(answered) = self.browser_level(client, &id, &method, &params) {
                out.extend(answered);
                return;
            }
        }
        if let Some(reason) = refused_on_page(&method) {
            let reply = reply_error(&id, session.as_deref(), SERVER_ERROR, reason);
            out.push(Out::ToClient(client, reply));
            return;
        }
        // The page has one session, so the one made here is not named to it.
        if held {
            message.remove("sessionId");
        }
        let upstream = self.fresh_id();
        message.insert("id".to_owned(), json!(upstream));
        let session = session.filter(|_| held);
        self.waiting.insert(
            upstream,
            Waiting {
                client,
                id,
                session,
            },
        );
        out.push(Out::ToPage {
            id: upstream,
            message: Value::Object(message).to_string(),
        });
    }

    /// Routes one message from the page, arrived at `now_ms`: an answer
    /// to the client that asked or to the proxy's own question, an event to
    /// every session on the page.
    pub fn from_page(&mut self, text: &str, now_ms: u64) -> Vec<Out> {
        let Ok(Value::Object(mut message)) = serde_json::from_str::<Value>(text) else {
            return Vec::new();
        };
        if let Some(id) = message.get("id") {
            let Some(id) = id.as_i64().and_then(|id| i32::try_from(id).ok()) else {
                return Vec::new();
            };
            if id >= LOOK_ID_BASE {
                let mut out = Vec::new();
                self.looked(id, Some(&Value::Object(message)), now_ms, &mut out);
                self.wake(now_ms, &mut out);
                return out;
            }
            let Some(waiting) = self.waiting.remove(&id) else {
                return Vec::new();
            };
            message.insert("id".to_owned(), waiting.id);
            if let Some(session) = waiting.session {
                message.insert("sessionId".to_owned(), json!(session));
            }
            return vec![Out::ToClient(
                waiting.client,
                Value::Object(message).to_string(),
            )];
        }
        self.follow_frames(&message);
        // An event of a session the page made itself already names it.
        if message.contains_key("sessionId") {
            let text = Value::Object(message).to_string();
            return (self.clients.iter())
                .filter(|(_, client)| !client.sessions.is_empty())
                .map(|(id, _)| Out::ToClient(*id, text.clone()))
                .collect();
        }
        let mut out = Vec::new();
        for (id, client) in &self.clients {
            for session in &client.sessions {
                message.insert("sessionId".to_owned(), json!(session));
                out.push(Out::ToClient(
                    *id,
                    Value::Object(message.clone()).to_string(),
                ));
            }
        }
        out
    }

    /// The message `id` could not be sent to the page at `now_ms`: its
    /// client hears why, or a held input that needed it goes at once.
    pub fn refuse(&mut self, id: i32, reason: &str, now_ms: u64) -> Vec<Out> {
        let mut out = Vec::new();
        if self.looked(id, None, now_ms, &mut out) {
            self.wake(now_ms, &mut out);
            return out;
        }
        let Some(waiting) = self.waiting.remove(&id) else {
            return out;
        };
        let reply = reply_error(
            &waiting.id,
            waiting.session.as_deref(),
            SERVER_ERROR,
            reason,
        );
        out.push(Out::ToClient(waiting.client, reply));
        out
    }

    /// Keeps the frames the page attaches sessions for, so input on one can
    /// be placed in the page.
    fn follow_frames(&mut self, message: &Map<String, Value>) {
        let params = &message.get("params").unwrap_or(&Value::Null);
        let session = params["sessionId"].as_str();
        match (message.get("method").and_then(Value::as_str), session) {
            (Some("Target.attachedToTarget"), Some(session))
                if params["targetInfo"]["type"] == "iframe" =>
            {
                let target = params["targetInfo"]["targetId"]
                    .as_str()
                    .unwrap_or_default();
                let frame = Frame {
                    target: target.to_owned(),
                    offset: None,
                };
                self.frames.insert(session.to_owned(), frame);
            }
            (Some("Target.detachedFromTarget"), Some(session)) => {
                self.frames.remove(session);
            }
            _ => {}
        }
    }

    pub(super) fn fresh_look(&mut self) -> i32 {
        let id = self.next_look;
        self.next_look = (self.next_look.checked_add(1)).unwrap_or(LOOK_ID_BASE);
        id
    }

    fn fresh_id(&mut self) -> i32 {
        let id = self.next_id;
        self.next_id = (self.next_id.checked_add(1))
            .filter(|next| *next < APP_ID_BASE)
            .unwrap_or(DEVTOOLS_CLIENT_ID_BASE);
        id
    }
}
