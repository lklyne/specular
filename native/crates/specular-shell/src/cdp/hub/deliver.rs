//! What a proxy says, sent where it goes: to a client's socket at once,
//! and to the event loop as a page message or an input for a cursor.

use specular_api::cdp::{ClientId, Out};
use specular_doc::EntityId;

use super::{Held, PendingAct, State, ToLoop, ToPage};

impl State {
    /// Sends what `entity`'s proxy said: to sockets now, to the loop by
    /// `to_loop`. Returns whether an input was held.
    pub(super) fn deliver(
        &mut self,
        entity: &EntityId,
        out: Vec<Out>,
        to_loop: &mut Vec<ToLoop>,
    ) -> bool {
        let Some(page) = self.pages.get(entity).map(|entry| entry.page) else {
            return false;
        };
        let mut held = false;
        for out in out {
            match out {
                Out::ToClient(client, text) => {
                    if let Some(connection) = self.connections.get(&client) {
                        connection.socket.send(text);
                    }
                }
                Out::ToPage { id, message } => {
                    to_loop.push(ToLoop::Page(ToPage { page, id, message }));
                }
                Out::Held {
                    client,
                    hold,
                    input,
                    at,
                    scroll,
                } => {
                    let Some(agent) = self.agent_of(client) else {
                        continue;
                    };
                    self.next_ticket += 1;
                    let ticket = self.next_ticket;
                    let entry = Held {
                        entity: entity.clone(),
                        client,
                        hold,
                    };
                    self.held.insert(ticket, entry);
                    held = true;
                    to_loop.push(ToLoop::Act(PendingAct {
                        ticket: Some(ticket),
                        entity: entity.clone(),
                        agent,
                        input,
                        at,
                        scroll,
                    }));
                }
                Out::Passed { client, input, at } => {
                    let Some(agent) = self.agent_of(client) else {
                        continue;
                    };
                    to_loop.push(ToLoop::Act(PendingAct {
                        ticket: None,
                        entity: entity.clone(),
                        agent,
                        input,
                        at,
                        scroll: None,
                    }));
                }
            }
        }
        held
    }

    fn agent_of(&self, client: ClientId) -> Option<String> {
        self.connections.get(&client)?.agent.clone()
    }
}
