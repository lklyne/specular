//! What the proxy asks a page itself while it holds an input: how far the
//! page is scrolled, where the focused element is, and where a frame sits.
//!
//! Each question goes down the page's devtools channel with an id from
//! [`LOOK_ID_BASE`](super::LOOK_ID_BASE) up, so its answer is never taken
//! for a client's or for one of the shell's own scripts.

use glam::DVec2;
use serde_json::{Map, Value, json};

use super::hold::{Answer, HoldId};
use super::{ClientId, Out, PageProxy};

/// The script that reads the page's scroll and, when asked, the centre of
/// the element keys would type into. It looks through shadow roots and
/// same-origin frames, and finds nothing when only the body has focus.
const VIEW_JS: &str = r"((focus) => {
  const view = { sx: scrollX, sy: scrollY, focus: null };
  if (!focus) return view;
  let el = document.activeElement, x = 0, y = 0;
  for (;;) {
    while (el && el.shadowRoot && el.shadowRoot.activeElement) el = el.shadowRoot.activeElement;
    if (!el || (el.tagName !== 'IFRAME' && el.tagName !== 'FRAME')) break;
    const doc = el.contentDocument;
    const inner = doc && doc.activeElement;
    if (!inner || inner === doc.body) break;
    const box = el.getBoundingClientRect();
    x += box.left + el.clientLeft;
    y += box.top + el.clientTop;
    el = inner;
  }
  const root = el && el.ownerDocument;
  if (!el || !root || el === root.body || el === root.documentElement) return view;
  const box = el.getBoundingClientRect();
  view.focus = [x + box.left + box.width / 2, y + box.top + box.height / 2];
  return view;
})";

/// What one question asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Asked {
    /// [`VIEW_JS`]: the scroll when `scroll`, the focused element when
    /// `focus`.
    View { scroll: bool, focus: bool },
    /// Which element of the page hosts a frame.
    Owner,
    /// Where that element's content box is.
    FrameBox,
}

/// A question waiting for the page's answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Look {
    pub(super) client: ClientId,
    pub(super) hold: HoldId,
    pub(super) asked: Asked,
}

/// What [`VIEW_JS`] found.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct View {
    pub(super) scroll: DVec2,
    pub(super) focus: Option<DVec2>,
}

fn message(id: i32, session: Option<&str>, method: &str, params: &Value) -> String {
    let mut message = Map::new();
    message.insert("id".to_owned(), json!(id));
    message.insert("method".to_owned(), json!(method));
    message.insert("params".to_owned(), params.clone());
    if let Some(session) = session {
        message.insert("sessionId".to_owned(), json!(session));
    }
    Value::Object(message).to_string()
}

/// Runs [`VIEW_JS`] on `session`, the page's own when `None`.
pub(super) fn view(id: i32, session: Option<&str>, focus: bool) -> String {
    let expression = format!("{VIEW_JS}({focus})");
    let params = json!({ "expression": expression, "returnByValue": true });
    message(id, session, "Runtime.evaluate", &params)
}

/// Asks the page which element hosts the frame `frame`.
pub(super) fn owner(id: i32, frame: &str) -> String {
    message(id, None, "DOM.getFrameOwner", &json!({ "frameId": frame }))
}

/// Asks the page for the box of the element `node`.
pub(super) fn frame_box(id: i32, node: i64) -> String {
    let params = json!({ "backendNodeId": node });
    message(id, None, "DOM.getBoxModel", &params)
}

/// What a [`view`] answer found, or `None` when it found nothing readable.
pub(super) fn read_view(answer: &Value) -> Option<View> {
    let result = answer.get("result")?;
    if result.get("exceptionDetails").is_some() {
        return None;
    }
    let value = &result["result"]["value"];
    let scroll = DVec2::new(value["sx"].as_f64()?, value["sy"].as_f64()?);
    let focus = &value["focus"];
    let focus = (focus[0].as_f64()).zip(focus[1].as_f64());
    Some(View {
        scroll,
        focus: focus.map(|(x, y)| DVec2::new(x, y)),
    })
}

/// The node an [`owner`] answer names.
pub(super) fn read_owner(answer: &Value) -> Option<i64> {
    answer["result"]["backendNodeId"].as_i64()
}

/// The top left of the content box a [`frame_box`] answer gives, in the
/// page's viewport CSS pixels.
pub(super) fn read_frame_box(answer: &Value) -> Option<DVec2> {
    let content = answer["result"]["model"]["content"].as_array()?;
    Some(DVec2::new(
        content.first()?.as_f64()?,
        content.get(1)?.as_f64()?,
    ))
}

impl PageProxy {
    /// Takes the page's answer to the question `id`, `None` when it could
    /// not be asked. Returns whether `id` was one of the proxy's questions.
    pub(super) fn looked(
        &mut self,
        id: i32,
        answer: Option<&Value>,
        now_ms: u64,
        out: &mut Vec<Out>,
    ) -> bool {
        let Some(Look {
            client,
            hold,
            asked,
        }) = self.looks.remove(&id)
        else {
            return false;
        };
        let Some(held) = (self.clients.get_mut(&client))
            .and_then(|state| state.input.held.as_mut())
            .filter(|held| held.id == hold)
        else {
            return true;
        };
        match asked {
            Asked::View { scroll, focus } => {
                let view = answer.and_then(read_view);
                if scroll {
                    held.scroll = view.map_or(Answer::Failed, |view| Answer::Got(view.scroll));
                }
                if focus {
                    held.focus = Some(view.map_or(Answer::Failed, |view| Answer::Got(view.focus)));
                }
            }
            Asked::Owner => match answer.and_then(read_owner) {
                Some(node) => {
                    self.ask(
                        client,
                        hold,
                        Asked::FrameBox,
                        |look| frame_box(look, node),
                        out,
                    );
                    return true;
                }
                None => held.offset = Some(Answer::Failed),
            },
            Asked::FrameBox => {
                held.offset = Some(
                    answer
                        .and_then(read_frame_box)
                        .map_or(Answer::Failed, Answer::Got),
                );
            }
        }
        self.settle(client, now_ms, out);
        true
    }
}
