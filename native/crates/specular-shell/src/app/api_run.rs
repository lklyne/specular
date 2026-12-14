//! The shell as the HTTP API's host: starting the server, answering what it
//! queues, and drawing the canvas for a screenshot.

use super::runtime::{Runtime, ShellWindow, unix_ms};
use crate::api::ApiHost;
use crate::cdp::CdpHost;
use serde_json::{Value, json};
use specular_api::{CdpAsk, Host, LaterReply, PageScript, Response, Screenshot};
use specular_interact::{ApiOutcome, App, DroppedFile, Event, PageNotice};

impl<W: ShellWindow> Runtime<W> {
    /// Starts the API and the page CDP endpoints. `wake` is called on a
    /// server thread when a request is waiting, and the shell then calls
    /// [`serve_api`](Self::serve_api) on its own. A server that cannot
    /// start is logged and the app runs on without it.
    pub fn start_api(&mut self, wake: impl Fn() + Send + Sync + 'static) {
        let wake = std::sync::Arc::new(wake);
        let for_api = std::sync::Arc::clone(&wake);
        match ApiHost::start(unix_ms(), move || for_api()) {
            Ok(api) => self.api = Some(api),
            Err(error) => tracing::warn!("the API is off: {error:#}"),
        }
        match CdpHost::start(move || wake()) {
            Ok(cdp) => {
                self.source.set_devtools_sink(Some(cdp.sink()));
                self.cdp = Some(cdp);
            }
            Err(error) => tracing::warn!("the page CDP endpoints are off: {error}"),
        }
    }

    /// Keeps what the window's mods have cost, for `GET /mods`.
    pub fn set_mod_stats(&mut self, stats: Value) {
        self.mod_stats = Some(stats);
    }

    /// Answers the requests the API has queued, and sends on what CDP
    /// clients have said to their pages.
    pub fn serve_api(&mut self) {
        if self.closing {
            return;
        }
        // Taken out for the call: answering borrows the whole shell.
        if let Some(mut api) = self.api.take() {
            api.serve(self);
            self.api = Some(api);
        }
        if let Some(cdp) = self.cdp.as_mut() {
            let acts = cdp.serve(self.source.as_mut());
            // A backend with no loop of its own answers when pumped.
            self.source.pump();
            for (act, scroll) in acts {
                // The proxy read the scroll as it held the input, and the
                // page's own word of a scroll made a moment before may not
                // have come yet.
                if let Some(scroll) = scroll {
                    let notice = PageNotice::Scrolled {
                        x: scroll.x,
                        y: scroll.y,
                    };
                    let page = act.page.clone();
                    self.dispatch(Event::Page { page, notice });
                }
                tracing::debug!(
                    ticket = act.ticket,
                    page = %act.page,
                    agent = %act.agent,
                    input = ?act.input,
                    x = act.at.x,
                    y = act.at.y,
                    scroll_y = scroll.map(|scroll| scroll.y),
                    "an agent's input"
                );
                self.dispatch(Event::AgentAct(act));
            }
        }
    }
}

impl<W: ShellWindow> Host for Runtime<W> {
    fn app(&self) -> &App {
        &self.app
    }

    fn run(&mut self, event: Event) -> Option<ApiOutcome> {
        self.api_outcome = None;
        self.dispatch(event);
        self.api_outcome.take()
    }

    fn screenshot(&mut self, shot: &Screenshot) -> Result<Value, String> {
        self.shoot(shot)
    }

    fn cdp(&mut self, ask: &CdpAsk) -> Result<Value, Response> {
        let off = || {
            Response::error(
                503,
                "the page CDP endpoints did not start; see the app's log",
            )
        };
        let cdp = self.cdp.as_ref().ok_or_else(off)?;
        match ask {
            CdpAsk::Target {
                page,
                target,
                agent,
            } => {
                let host = self.hosts.get(page).ok_or_else(|| {
                    Response::error(503, format!("Page {page} is not hosted yet"))
                })?;
                let body = cdp.target((page, host.page), target, agent.as_deref());
                let (endpoints, clients) = cdp.counts();
                tracing::debug!(%page, endpoints, clients, "CDP target resolved");
                Ok(body)
            }
            CdpAsk::SnapshotSeen { page } => {
                Ok(json!({ "ok": true, "generation": cdp.snapshot_seen(page) }))
            }
        }
    }

    fn page_script(&mut self, script: PageScript, reply: LaterReply) {
        let Some(cdp) = self.cdp.as_ref() else {
            reply(Response::error(
                503,
                "the page devtools channel did not start; see the app's log",
            ));
            return;
        };
        let Some(host) = self.hosts.get(&script.page).map(|host| host.page) else {
            reply(Response::error(
                503,
                format!("Page {} is not hosted yet", script.page),
            ));
            return;
        };
        let page = script.page.clone();
        cdp.run_script(self.source.as_mut(), (&page, host), script, reply);
        // A backend with no loop of its own answers when pumped.
        self.source.pump();
    }

    fn inspect_file(&self, path: &str) -> Option<DroppedFile> {
        self.inspect_space_file(path)
    }

    fn mods(&self) -> Value {
        let mut body = (self.mod_stats.clone()).unwrap_or_else(|| json!({ "mods": [] }));
        // Absolute, resolved here: a relative SPECULAR_NATIVE_CONFIG_DIR
        // names a folder under the app's working directory, and a caller
        // reading this runs in another.
        let folder =
            (self.mods_folder.as_deref()).and_then(|folder| std::path::absolute(folder).ok());
        let folder = folder.as_deref().and_then(std::path::Path::to_str);
        if let (Some(folder), Some(body)) = (folder, body.as_object_mut()) {
            body.insert("folder".to_owned(), json!(folder));
        }
        body
    }

    fn space_entries(&self) -> Vec<String> {
        self.list_space_folder()
    }
}
