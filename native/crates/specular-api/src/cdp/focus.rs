//! The element a held key types into keeps the focus through the hold.
//!
//! agent-browser focuses a field by script and then sends its keys, and the
//! hold puts the cursor's travel between the two. Another client's focus
//! script or click in that time would take the keys, though without the
//! hold they follow the focus within a millisecond. So when a key on the
//! page's own session is held, the proxy takes a reference to the element
//! focused then, and focuses it again just before the key goes on.

use serde_json::{Value, json};

use super::{ClientId, Out, PageProxy};

/// The element keys would type into, through shadow roots and same-origin
/// frames, or `null` when only the body has focus.
const FOCUSED_JS: &str = r"(() => {
  let el = document.activeElement;
  for (;;) {
    while (el && el.shadowRoot && el.shadowRoot.activeElement) el = el.shadowRoot.activeElement;
    const doc = el && (el.tagName === 'IFRAME' || el.tagName === 'FRAME') && el.contentDocument;
    if (!doc || !doc.activeElement || doc.activeElement === doc.body) break;
    el = doc.activeElement;
  }
  const root = el && el.ownerDocument;
  return !el || !root || el === root.body || el === root.documentElement ? null : el;
})()";

/// The element a held key types into, focused again before it goes on.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Kept {
    /// Its reference is asked for.
    Asking,
    /// A reference to it.
    Element(String),
    /// It is being focused again.
    Focusing,
    /// None, or none could be had.
    Nothing,
}

/// Asks the page for a reference to the focused element.
pub(super) fn focused(id: i32) -> String {
    let params = json!({ "expression": FOCUSED_JS, "returnByValue": false });
    json!({ "id": id, "method": "Runtime.evaluate", "params": params }).to_string()
}

/// The element a [`focused`] answer refers to.
pub(super) fn read_focused(answer: &Value) -> Option<String> {
    let result = &answer["result"]["result"];
    (result["subtype"] == "node")
        .then(|| result["objectId"].as_str().map(str::to_owned))
        .flatten()
}

fn call(id: i32, method: &str, params: &Value) -> String {
    json!({ "id": id, "method": method, "params": params }).to_string()
}

impl PageProxy {
    /// Focuses the element `client`'s held key types into again, and lets
    /// the reference go. Returns whether it did, after which the key waits
    /// for the page's answer.
    pub(super) fn refocus(&mut self, client: ClientId, out: &mut Vec<Out>) -> bool {
        let Some(held) =
            (self.clients.get_mut(&client)).and_then(|state| state.input.held.as_mut())
        else {
            return false;
        };
        let Some(Kept::Element(object)) = held.kept.take() else {
            return false;
        };
        held.kept = Some(Kept::Focusing);
        let hold = held.id;
        let focus = json!({ "objectId": object,
            "functionDeclaration": "function () { this.focus({ preventScroll: true }); }" });
        self.ask(
            client,
            hold,
            super::look::Asked::Refocus,
            |id| call(id, "Runtime.callFunctionOn", &focus),
            out,
        );
        let id = self.fresh_look();
        let message = call(id, "Runtime.releaseObject", &json!({ "objectId": object }));
        out.push(Out::ToPage { id, message });
        true
    }
}
