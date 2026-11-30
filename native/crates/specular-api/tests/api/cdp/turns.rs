//! Turns: a page has one pointer and one keyboard, and two agents acting
//! on it at once take turns, so neither's click or text lands inside the
//! other's.
//!
//! The change that breaks it: two presses interleaved, keys of one agent
//! typed into the field another just focused, or a turn that never ends.
use serde_json::json;
use specular_api::cdp::{HOLD_CEILING_MS, Out, PAUSE_MS};

use super::Wire;
use super::hold::{element, held, input, mouse, release, sent, view};

#[test]
fn two_clients_take_turns_with_the_pages_one_pointer() {
    let mut wire = Wire::new("p1");
    let a = wire.attach_as(1, true);
    let b = wire.attach_as(2, true);
    wire.client_says(1, &mouse(2, &a, "mouseMoved", (10.0, 10.0), 0));
    wire.client_says(2, &mouse(2, &b, "mouseMoved", (200.0, 10.0), 0));
    for look in wire.looks() {
        wire.answer(&look, &view((0.0, 0.0), None));
    }
    for act in std::mem::take(&mut wire.acts) {
        let Out::Held { client, hold, .. } = act else {
            panic!("only held inputs, not {act:?}");
        };
        let out = wire.proxy.release(client, hold, wire.now);
        wire.deliver(out);
    }
    wire.to_page.clear();
    // Both press at once, as two agent-browsers whose cursors landed
    // together do: the second press waits for the first click to end.
    wire.client_says(1, &mouse(3, &a, "mousePressed", (10.0, 10.0), 1));
    wire.client_says(2, &mouse(3, &b, "mousePressed", (200.0, 10.0), 1));
    wire.client_says(1, &mouse(4, &a, "mouseReleased", (10.0, 10.0), 0));
    wire.client_says(2, &mouse(4, &b, "mouseReleased", (200.0, 10.0), 0));
    let order: Vec<(String, f64)> = (wire.to_page.drain(..))
        .map(|m| {
            (
                m["params"]["type"].as_str().unwrap().to_owned(),
                m["params"]["x"].as_f64().unwrap(),
            )
        })
        .collect();
    let want = [
        ("mousePressed", 10.0),
        ("mouseReleased", 10.0),
        ("mousePressed", 200.0),
        ("mouseReleased", 200.0),
    ];
    let want: Vec<(String, f64)> = want.iter().map(|(t, x)| ((*t).to_owned(), *x)).collect();
    assert_eq!(order, want);

    // A button that never lifts holds the other client back no longer
    // than the ceiling.
    wire.now += PAUSE_MS;
    wire.client_says(1, &mouse(5, &a, "mousePressed", (10.0, 10.0), 1));
    for look in wire.looks() {
        wire.answer(&look, &view((0.0, 0.0), None));
    }
    let (hold, ..) = held(&mut wire);
    release(&mut wire, hold);
    wire.to_page.clear();
    let start = wire.now;
    wire.client_says(2, &mouse(5, &b, "mouseMoved", (200.0, 10.0), 0));
    assert!(wire.to_page.is_empty(), "it waits for the button");
    assert_eq!(wire.proxy.next_ceiling(), Some(start + HOLD_CEILING_MS));
    wire.now = start + HOLD_CEILING_MS;
    let due = wire.proxy.expire(wire.now);
    wire.deliver(due);
    // It goes on as any gesture's start: held for its own cursor.
    for look in wire.looks() {
        wire.answer(&look, &view((0.0, 0.0), None));
    }
    let Some(Out::Held {
        client: 2, hold, ..
    }) = wire.acts.pop()
    else {
        panic!("the waiting move is held for its cursor");
    };
    let out = wire.proxy.release(2, hold, wire.now);
    wire.deliver(out);
    assert_eq!(sent(&mut wire), ["Input.dispatchMouseEvent mouseMoved"]);
}

#[test]
fn two_clients_take_turns_with_the_pages_one_keyboard() {
    let mut wire = Wire::new("p1");
    let a = wire.attach_as(1, true);
    let b = wire.attach_as(2, true);
    let text = |id, session: &str, text: &str| {
        input(id, session, "Input.insertText", &json!({ "text": text }))
    };
    wire.client_says(1, &text(2, &a, "a"));
    wire.client_says(2, &text(2, &b, "b"));
    let looks = wire.looks();
    for look in &looks {
        // Each client's question about the focused element is answered
        // with that client's own field.
        let field = if looks.iter().position(|l| l == look) < Some(2) {
            "A"
        } else {
            "B"
        };
        if look["params"]["returnByValue"] == true {
            wire.answer(look, &view((0.0, 0.0), Some((10.0, 10.0))));
        } else {
            wire.answer(look, &element(Some(field)));
        }
    }
    // Both cursors arrive at once.
    for act in std::mem::take(&mut wire.acts) {
        let Out::Held { client, hold, .. } = act else {
            panic!("only held inputs, not {act:?}");
        };
        let out = wire.proxy.release(client, hold, wire.now);
        wire.deliver(out);
    }
    let refocus = wire.looks();
    assert_eq!(refocus.len(), 2, "one element focused again: {refocus:?}");
    assert_eq!(refocus[0]["params"]["objectId"], "A");
    wire.answer(&refocus[0], &json!({ "result": {} }));
    wire.client_says(1, &text(3, &a, "a"));
    // The other client's message, a key or not, waits for the burst.
    wire.client_says(
        2,
        &json!({ "id": 9, "sessionId": b, "method": "Runtime.evaluate" }),
    );
    assert_eq!(sent(&mut wire), ["Input.insertText", "Input.insertText"]);
    // Anything else from the typing client ends its turn, and the other's
    // element is focused again before its key.
    wire.client_says(
        1,
        &json!({ "id": 4, "sessionId": a, "method": "Runtime.evaluate" }),
    );
    let next = std::mem::take(&mut wire.to_page);
    let methods: Vec<&str> = next.iter().map(|m| m["method"].as_str().unwrap()).collect();
    assert_eq!(
        methods,
        [
            "Runtime.evaluate",
            "Runtime.callFunctionOn",
            "Runtime.releaseObject"
        ]
    );
    assert_eq!(next[1]["params"]["objectId"], "B");
    wire.answer(&next[1], &json!({ "result": {} }));
    assert_eq!(sent(&mut wire), ["Input.insertText", "Runtime.evaluate"]);

    // A client that stops typing and sends nothing else gives the
    // keyboard up after a pause.
    wire.client_says(
        1,
        &json!({ "id": 5, "sessionId": a, "method": "Runtime.evaluate" }),
    );
    assert!(wire.to_page.is_empty(), "it waits for the other's keys");
    assert_eq!(wire.proxy.next_ceiling(), Some(wire.now + PAUSE_MS));
    let due = wire.proxy.expire(wire.now + PAUSE_MS);
    wire.deliver(due);
    assert_eq!(sent(&mut wire), ["Runtime.evaluate"]);
}
