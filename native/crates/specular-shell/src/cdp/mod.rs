//! A CDP websocket for each page, speaking for that page alone.
//!
//! ```text
//! agent-browser --ws--> socket --> Hub --ToPage--> event loop --> page's devtools channel
//! agent-browser <--ws-- socket <-- Hub <------- devtools sink <-- page's devtools channel
//! ```
//!
//! `GET /pages/<id>/cdp-target` answers with
//! `ws://127.0.0.1:<port>/cdp/page/<token>`. The token names one page, and
//! what is said on that socket goes down that page's own devtools channel
//! ([`PageSource::devtools_send`]), so there is no shared debugging port to
//! pick the wrong page on. The routing is `specular_api::cdp`; this module
//! is the transport: [`socket`] and the framing under it, and [`hub`],
//! where the threads meet.

mod frame;
mod handshake;
mod hub;
pub(crate) mod socket;

use std::sync::Arc;
use std::sync::mpsc::{self, Receiver};

use glam::DVec2;
use serde_json::{Value, json};
use specular_api::cdp::Target;
use specular_api::{LaterReply, PageScript, Response};
use specular_core::{DevtoolsSink, PageId, PageSource};
use specular_doc::EntityId;
use specular_interact::AgentAct;

pub(crate) use self::hub::{CallAnswer, Unanswered};
use self::hub::{Hub, PendingAct, ToLoop, ToPage};
use self::socket::WsServer;

/// The endpoints as the event loop holds them.
pub(crate) struct CdpHost {
    hub: Arc<Hub>,
    inbox: Receiver<ToLoop>,
    server: WsServer,
}

impl CdpHost {
    /// Starts the websocket server. `wake` is called on a connection's
    /// thread when a client's message is waiting; it must get the event
    /// loop to call [`serve`](Self::serve).
    pub(crate) fn start(wake: impl Fn() + Send + Sync + 'static) -> std::io::Result<Self> {
        let (to_loop, inbox) = mpsc::channel();
        let hub = Arc::new(Hub::new(to_loop, Box::new(wake)));
        let server = WsServer::spawn(Arc::clone(&hub) as Arc<dyn socket::WsHandler>)?;
        tracing::info!(port = server.port(), "page CDP endpoints listening");
        Ok(Self { hub, inbox, server })
    }

    /// What the page backend hands every page's devtools messages to.
    pub(crate) fn sink(&self) -> DevtoolsSink {
        let hub = Arc::clone(&self.hub);
        Arc::new(move |page, message| hub.page_said(page, message))
    }

    /// The answer to `GET /pages/<id>/cdp-target` for the page entity
    /// `entity`, hosted as `page`.
    pub(crate) fn target(&self, entity: &EntityId, page: PageId, target: &Target) -> Value {
        let token = (self.hub).register(entity, page, target, crate::api::new_secret);
        let mut body = self.hub.generations(entity);
        let port = self.server.port();
        body["webSocketDebuggerUrl"] = json!(format!("ws://127.0.0.1:{port}{}{token}", hub::PATH));
        body
    }

    /// An agent read the page; see [`Hub::snapshot_seen`].
    pub(crate) fn snapshot_seen(&self, entity: &EntityId) -> u64 {
        self.hub.snapshot_seen(entity)
    }

    /// Sends `script` to `entity`'s page, hosted as `page`, and calls
    /// `reply` with the page's answer.
    pub(crate) fn run_script(
        &self,
        source: &mut dyn PageSource,
        (entity, page): (&EntityId, PageId),
        script: PageScript,
        reply: LaterReply,
    ) {
        let message_of = script.clone();
        let closed = format!("Page {entity} closed");
        let answer: CallAnswer = Box::new(move |answer| {
            reply(match answer {
                Ok(message) => script.answer(&message),
                Err(Unanswered::Refused(reason)) => {
                    Response::error(500, format!("snapshot failed: {reason}"))
                }
                Err(Unanswered::Closed) => Response::error(503, closed),
            });
        });
        self.call(
            source,
            (entity, page),
            |id| message_of.devtools_message(id),
            answer,
        );
    }

    /// Sends the devtools message `message(id)` to `entity`'s page, hosted
    /// as `page`, and calls `answer` with the page's reply.
    pub(crate) fn call(
        &self,
        source: &mut dyn PageSource,
        (entity, page): (&EntityId, PageId),
        message: impl FnOnce(i32) -> String,
        answer: CallAnswer,
    ) {
        let id = self.hub.expect_call(entity, answer);
        if let Err(error) = source.devtools_send(page, &message(id)) {
            self.hub.call_failed(id, &error.to_string());
        }
    }

    /// The page shows another address.
    pub(crate) fn navigated(&self, entity: &EntityId, url: &str) {
        self.hub.navigated(entity, url);
    }

    /// The page is no longer hosted.
    pub(crate) fn page_closed(&self, entity: &EntityId) {
        self.hub.page_closed(entity);
    }

    /// Sends every waiting client message to its page. Returns the acts
    /// clients have announced, each to be answered with [`go`](Self::go),
    /// with how far its page was scrolled when the client measured the
    /// point.
    pub(crate) fn serve(&mut self, source: &mut dyn PageSource) -> Vec<(AgentAct, Option<DVec2>)> {
        let mut acts = Vec::new();
        while let Ok(message) = self.inbox.try_recv() {
            match message {
                ToLoop::Page(ToPage { page, id, message }) => {
                    if let Err(error) = source.devtools_send(page, &message) {
                        self.hub.refuse(page, id, &error.to_string());
                    }
                }
                ToLoop::Act(PendingAct {
                    ticket,
                    entity,
                    act,
                }) => {
                    let scroll = act.scroll.map(|(x, y)| DVec2::new(x, y));
                    let act = AgentAct {
                        ticket,
                        page: entity,
                        session: act.session,
                        action: act.action,
                        at: DVec2::new(act.x, act.y),
                    };
                    acts.push((act, scroll));
                }
            }
        }
        acts
    }

    /// Lets the client waiting on the act `ticket` carry it out.
    pub(crate) fn go(&self, ticket: u64) {
        self.hub.go(ticket);
    }

    /// How many endpoints and connected clients there are, for the log.
    pub(crate) fn counts(&self) -> (usize, usize) {
        self.hub.counts()
    }
}

impl Drop for CdpHost {
    fn drop(&mut self) {
        self.server.stop();
    }
}
