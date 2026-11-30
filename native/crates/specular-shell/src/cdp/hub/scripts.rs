//! The app's own scripts on a page, such as a snapshot, with ids from
//! [`APP_ID_BASE`] up to the proxies' [`LOOK_ID_BASE`].

use serde_json::Value;
use specular_api::cdp::{APP_ID_BASE, LOOK_ID_BASE};
use specular_api::{LaterReply, PageScript, Response};
use specular_doc::EntityId;

use super::{Hub, State};

/// A script waiting for its page's answer.
pub(super) struct Waiting {
    entity: EntityId,
    pub(super) script: PageScript,
    pub(super) reply: LaterReply,
}

/// Takes every script waiting on `entity`'s page out of the list.
pub(super) fn take_for(state: &mut State, entity: &EntityId) -> Vec<Waiting> {
    let gone: Vec<i32> = (state.scripts.iter())
        .filter(|(_, waiting)| waiting.entity == *entity)
        .map(|(id, _)| *id)
        .collect();
    (gone.iter())
        .filter_map(|id| state.scripts.remove(id))
        .collect()
}

impl Hub {
    /// Notes `script`, about to be sent to `entity`'s page, and returns the
    /// id its message carries. `reply` is called with the answer.
    pub(in crate::cdp) fn expect_script(
        &self,
        entity: &EntityId,
        script: PageScript,
        reply: LaterReply,
    ) -> i32 {
        let mut state = self.state();
        let id = APP_ID_BASE.saturating_add(state.next_script);
        state.next_script = (state.next_script + 1) % (LOOK_ID_BASE - APP_ID_BASE);
        let entity = entity.clone();
        state.scripts.insert(
            id,
            Waiting {
                entity,
                script,
                reply,
            },
        );
        id
    }

    /// The script `id` could not be sent: its caller hears why.
    pub(in crate::cdp) fn script_failed(&self, id: i32, reason: &str) {
        let waiting = self.state().scripts.remove(&id);
        if let Some(waiting) = waiting {
            (waiting.reply)(Response::error(500, format!("snapshot failed: {reason}")));
        }
    }

    /// The answer to one of the app's scripts, taken out of the waiting
    /// list, or `None` for a message that is not one.
    pub(super) fn script_answer(&self, text: &str) -> Option<(Waiting, Value)> {
        let message: Value = serde_json::from_str(text).ok()?;
        let id = i32::try_from(message["id"].as_i64()?).ok()?;
        if !(APP_ID_BASE..LOOK_ID_BASE).contains(&id) {
            return None;
        }
        Some((self.state().scripts.remove(&id)?, message))
    }
}
