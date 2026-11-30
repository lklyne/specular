//! Every page's proxy and every client's socket, behind one lock.
//!
//! Four threads meet here. A connection thread brings a client's message
//! and leaves with what goes to the page queued for the event loop. The
//! event loop registers pages, drains that queue into the page backend and
//! releases a held input when its cursor arrives ([`Hub::go`]). The
//! backend's devtools sink, on the main thread inside the backend's own
//! pump, brings a page's answer and writes it to the client's queue. The
//! ceiling thread ([`Hub::watch`]) sends on any input held past
//! [`HOLD_CEILING_MS`](specular_api::cdp::HOLD_CEILING_MS), so a loop that
//! stops drawing cannot hang an agent. None of them calls another while
//! holding the lock: what is bound for the loop is sent, and the loop
//! woken, after it is let go.
//!
//! Each endpoint's token names a page and the caller's session, which is
//! the agent its cursor stands for. A connection with no session has its
//! input sent on at once and no cursor.

use std::collections::HashMap;
use std::sync::mpsc::Sender;
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use glam::DVec2;
use serde_json::{Value, json};
use specular_api::Response;
use specular_api::cdp::{ClientId, HoldId, Out, PageProxy, Target};
use specular_core::PageId;
use specular_doc::EntityId;
use specular_interact::AgentInput;

use self::scripts::Waiting;
use super::socket::{WsHandler, WsSender};

mod ceiling;
mod deliver;
mod scripts;

/// The path a page's websocket is served under, before its token.
pub(super) const PATH: &str = "/cdp/page/";

/// A client's message on its way to a page's devtools channel.
#[derive(Debug)]
pub(super) struct ToPage {
    pub(super) page: PageId,
    /// The message's id on that channel, to refuse it by.
    pub(super) id: i32,
    pub(super) message: String,
}

/// An agent's input to a page, for its cursor.
#[derive(Debug)]
pub(super) struct PendingAct {
    /// What [`Hub::go`] releases it by. `None` for an input that went on
    /// at once.
    pub(super) ticket: Option<u64>,
    pub(super) entity: EntityId,
    pub(super) agent: String,
    pub(super) input: AgentInput,
    /// Where, in the page's viewport CSS pixels.
    pub(super) at: DVec2,
    /// How far the page was scrolled, when it said.
    pub(super) scroll: Option<DVec2>,
}

/// What a client's message asks of the event loop.
#[derive(Debug)]
pub(super) enum ToLoop {
    Page(ToPage),
    Act(PendingAct),
}

/// One page with an endpoint.
struct Entry {
    /// The backend page hosting it now. A page hosted again gets a new one.
    page: PageId,
    proxy: PageProxy,
}

/// What an endpoint's token names.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Token {
    entity: EntityId,
    /// The caller's session.
    agent: Option<String>,
}

/// One client's socket.
struct Connection {
    entity: EntityId,
    agent: Option<String>,
    socket: WsSender,
}

/// A held input waiting for its cursor.
struct Held {
    entity: EntityId,
    client: ClientId,
    hold: HoldId,
}

/// How many times a page has moved to another document, and which of those
/// an agent last read.
#[derive(Debug, Clone, Copy, Default)]
struct Generation {
    current: u64,
    snapshot: Option<u64>,
}

#[derive(Default)]
struct State {
    pages: HashMap<EntityId, Entry>,
    /// What each endpoint's token names.
    tokens: HashMap<String, Token>,
    connections: HashMap<u64, Connection>,
    next_connection: u64,
    generations: HashMap<EntityId, Generation>,
    /// Each held input with a cursor on its way, by ticket.
    held: HashMap<u64, Held>,
    next_ticket: u64,
    /// Each script sent to a page by the app, by its message id.
    scripts: HashMap<i32, Waiting>,
    next_script: i32,
    /// Whether the ceiling thread is to stop.
    stopped: bool,
}

/// See the module docs.
pub(super) struct Hub {
    state: Mutex<State>,
    /// Wakes the ceiling thread when an input is held or the hub stops.
    ceiling: Condvar,
    /// What clients ask of the event loop: messages bound for a page, and
    /// inputs for a cursor.
    to_loop: Mutex<Sender<ToLoop>>,
    /// Gets the event loop to drain them.
    wake: Box<dyn Fn() + Send + Sync>,
    /// The clock the proxies are given.
    epoch: Instant,
}

impl Hub {
    pub(super) fn new(to_loop: Sender<ToLoop>, wake: Box<dyn Fn() + Send + Sync>) -> Self {
        Self {
            state: Mutex::new(State::default()),
            ceiling: Condvar::new(),
            to_loop: Mutex::new(to_loop),
            wake,
            epoch: Instant::now(),
        }
    }

    /// Every write under the lock is one insert, remove or proxy call that
    /// leaves the maps whole, so a panic elsewhere does not poison them.
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn now_ms(&self) -> u64 {
        u64::try_from(self.epoch.elapsed().as_millis()).unwrap_or(u64::MAX)
    }

    /// Hands `to_loop` to the event loop and wakes it. Called with the
    /// lock let go.
    fn send_to_loop(&self, to_loop: Vec<ToLoop>) {
        if to_loop.is_empty() {
            return;
        }
        let sender = self.to_loop.lock().unwrap_or_else(PoisonError::into_inner);
        for message in to_loop {
            // The loop has gone only while the app is closing.
            let _ = sender.send(message);
        }
        drop(sender);
        (self.wake)();
    }

    /// Delivers `out` from `entity`'s proxy under `state`, and wakes the
    /// ceiling thread when the proxy has something waiting: a held input,
    /// or input waiting its turn.
    fn deliver(
        &self,
        state: &mut State,
        entity: &EntityId,
        out: Vec<Out>,
        to_loop: &mut Vec<ToLoop>,
    ) {
        state.deliver(entity, out, to_loop);
        let waiting = (state.pages.get(entity)).and_then(|entry| entry.proxy.next_ceiling());
        if waiting.is_some() {
            self.ceiling.notify_one();
        }
    }

    /// The token of the endpoint for `entity` and the caller `agent`, made
    /// with `fresh` on first asking, the page brought up to date with where
    /// it is hosted and what it shows.
    pub(super) fn register(
        &self,
        (entity, page): (&EntityId, PageId),
        target: &Target,
        agent: Option<&str>,
        fresh: impl FnOnce() -> String,
    ) -> String {
        let mut state = self.state();
        if let Some(entry) = state.pages.get_mut(entity) {
            entry.page = page;
            entry.proxy.set_target(&target.url, &target.title);
        } else {
            let entry = Entry {
                page,
                proxy: PageProxy::new(target.clone()),
            };
            state.pages.insert(entity.clone(), entry);
        }
        let named = Token {
            entity: entity.clone(),
            agent: agent.map(str::to_owned),
        };
        if let Some((token, _)) = state.tokens.iter().find(|(_, held)| **held == named) {
            return token.clone();
        }
        let token = fresh();
        state.tokens.insert(token.clone(), named);
        token
    }

    /// `generation` and `lastSnapshotGeneration`, as the CLI reads them.
    pub(super) fn generations(&self, entity: &EntityId) -> Value {
        let generation = (self.state().generations.get(entity).copied()).unwrap_or_default();
        json!({
            "generation": generation.current,
            "lastSnapshotGeneration": generation.snapshot,
        })
    }

    /// An agent read the page as it is now. Returns the generation it saw.
    pub(super) fn snapshot_seen(&self, entity: &EntityId) -> u64 {
        let mut state = self.state();
        let generation = state.generations.entry(entity.clone()).or_default();
        generation.snapshot = Some(generation.current);
        generation.current
    }

    /// The page shows another address: refs from before it are stale.
    pub(super) fn navigated(&self, entity: &EntityId, url: &str) {
        let mut state = self.state();
        state.generations.entry(entity.clone()).or_default().current += 1;
        if let Some(entry) = state.pages.get_mut(entity) {
            let title = entry.proxy.target().title.clone();
            entry.proxy.set_target(url, &title);
        }
    }

    /// The page is no longer hosted: its endpoints go, and its clients are
    /// hung up on.
    pub(super) fn page_closed(&self, entity: &EntityId) {
        let mut state = self.state();
        let gone = scripts::take_for(&mut state, entity);
        state.generations.remove(entity);
        state.tokens.retain(|_, token| token.entity != *entity);
        state.held.retain(|_, held| held.entity != *entity);
        if state.pages.remove(entity).is_some() {
            for connection in state.connections.values() {
                if connection.entity == *entity {
                    connection.socket.close();
                }
            }
        }
        drop(state);
        // Called outside the lock: a reply may take its time.
        for waiting in gone {
            (waiting.reply)(Response::error(503, format!("Page {entity} closed")));
        }
    }

    /// A message from the page `page`'s devtools agent.
    pub(super) fn page_said(&self, page: PageId, text: &str) {
        tracing::trace!(%page, message = %text, "a page said");
        if let Some((waiting, message)) = self.script_answer(text) {
            // Called outside the lock: the reply may take its time.
            (waiting.reply)(waiting.script.answer(&message));
            return;
        }
        let now = self.now_ms();
        let mut to_loop = Vec::new();
        {
            let mut state = self.state();
            let Some((entity, entry)) = (state.pages.iter_mut())
                .find(|(_, entry)| entry.page == page && entry.proxy.has_clients())
            else {
                return;
            };
            let out = entry.proxy.from_page(text, now);
            let entity = entity.clone();
            self.deliver(&mut state, &entity, out, &mut to_loop);
        }
        self.send_to_loop(to_loop);
    }

    /// The page would not take the message `id`: its client hears why.
    pub(super) fn refuse(&self, page: PageId, id: i32, reason: &str) {
        let now = self.now_ms();
        let mut to_loop = Vec::new();
        {
            let mut state = self.state();
            let Some((entity, entry)) =
                (state.pages.iter_mut()).find(|(_, entry)| entry.page == page)
            else {
                return;
            };
            let out = entry.proxy.refuse(id, reason, now);
            let entity = entity.clone();
            self.deliver(&mut state, &entity, out, &mut to_loop);
        }
        self.send_to_loop(to_loop);
    }

    /// The cursor of the input `ticket` has arrived: the input goes to its
    /// page. One sent on already, or whose client has gone, is let be.
    pub(super) fn go(&self, ticket: u64) {
        let now = self.now_ms();
        let mut to_loop = Vec::new();
        {
            let mut state = self.state();
            let Some(held) = state.held.remove(&ticket) else {
                return;
            };
            let Some(entry) = state.pages.get_mut(&held.entity) else {
                return;
            };
            let out = entry.proxy.release(held.client, held.hold, now);
            self.deliver(&mut state, &held.entity, out, &mut to_loop);
        }
        self.send_to_loop(to_loop);
    }

    /// How many endpoints and how many connected clients there are.
    pub(super) fn counts(&self) -> (usize, usize) {
        let state = self.state();
        (state.tokens.len(), state.connections.len())
    }
}

impl WsHandler for Hub {
    fn open(&self, path: &str, out: WsSender) -> Option<u64> {
        let token = path.strip_prefix(PATH)?;
        let mut state = self.state();
        let Token { entity, agent } = state.tokens.get(token)?.clone();
        state.next_connection += 1;
        let connection = state.next_connection;
        (state.pages.get_mut(&entity)?.proxy).connect(connection, agent.is_some());
        let socket = Connection {
            entity,
            agent,
            socket: out,
        };
        state.connections.insert(connection, socket);
        Some(connection)
    }

    fn message(&self, connection: u64, text: String) {
        let now = self.now_ms();
        let mut to_loop = Vec::new();
        {
            let mut state = self.state();
            let Some(socket) = state.connections.get(&connection) else {
                return;
            };
            let agent = socket.agent.as_deref().unwrap_or_default();
            tracing::trace!(connection, agent, message = %text, "a client said");
            let entity = socket.entity.clone();
            let Some(entry) = state.pages.get_mut(&entity) else {
                return;
            };
            let out = entry.proxy.from_client(connection, &text, now);
            self.deliver(&mut state, &entity, out, &mut to_loop);
        }
        self.send_to_loop(to_loop);
    }

    fn closed(&self, connection: u64) {
        let now = self.now_ms();
        let mut to_loop = Vec::new();
        {
            let mut state = self.state();
            state.held.retain(|_, held| held.client != connection);
            if let Some(gone) = state.connections.remove(&connection)
                && let Some(entry) = state.pages.get_mut(&gone.entity)
            {
                let out = entry.proxy.disconnect(connection, now);
                self.deliver(&mut state, &gone.entity, out, &mut to_loop);
            }
        }
        self.send_to_loop(to_loop);
    }
}
