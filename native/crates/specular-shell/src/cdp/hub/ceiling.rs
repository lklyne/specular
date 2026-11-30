//! The ceiling thread: an input is never held longer than
//! [`HOLD_CEILING_MS`](specular_api::cdp::HOLD_CEILING_MS), so a loop that
//! stops drawing cannot hang an agent.

use std::sync::PoisonError;
use std::time::Duration;

use specular_doc::EntityId;

use super::{Hub, State, ToLoop};

impl Hub {
    /// Sends on every input held past its ceiling.
    fn expire(&self, state: &mut State, now: u64, to_loop: &mut Vec<ToLoop>) {
        let entities: Vec<EntityId> = state.pages.keys().cloned().collect();
        for entity in entities {
            if let Some(entry) = state.pages.get_mut(&entity) {
                if entry.proxy.overdue(now) {
                    tracing::debug!(page = %entity, "an input held to the ceiling went on");
                }
                let out = entry.proxy.expire(now);
                self.deliver(state, &entity, out, to_loop);
            }
        }
    }

    /// The ceiling thread: sleeps until the oldest held input reaches its
    /// ceiling and sends it on, until [`stop`](Self::stop).
    pub(in crate::cdp) fn watch(&self) {
        let mut state = self.state();
        loop {
            if state.stopped {
                return;
            }
            let now = self.now_ms();
            let next = (state.pages.values())
                .filter_map(|entry| entry.proxy.next_ceiling())
                .min();
            match next {
                None => {
                    state = (self.ceiling.wait(state)).unwrap_or_else(PoisonError::into_inner);
                }
                Some(due) if due > now => {
                    let wait = Duration::from_millis(due - now);
                    state = (self.ceiling.wait_timeout(state, wait))
                        .unwrap_or_else(PoisonError::into_inner)
                        .0;
                }
                Some(_) => {
                    let mut to_loop = Vec::new();
                    self.expire(&mut state, now, &mut to_loop);
                    drop(state);
                    self.send_to_loop(to_loop);
                    state = self.state();
                }
            }
        }
    }

    /// Ends [`watch`](Self::watch).
    pub(in crate::cdp) fn stop(&self) {
        self.state().stopped = true;
        self.ceiling.notify_all();
    }
}
