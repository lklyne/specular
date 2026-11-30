//! The hold: an agent's input that begins a gesture waits for its cursor,
//! and the rest of the gesture goes at once with the cursor following.
//!
//! The change that breaks it: holding a drag's moves or its release, a
//! message overtaking the input held before it, a lookup per typed
//! character, a frame's input placed in the page's coordinates as they
//! are, or a hold that outlives its ceiling or its client.
#![expect(
    clippy::panic,
    reason = "a helper panics to fail the test it is called from"
)]

use glam::DVec2;
use serde_json::{Value, json};
use specular_api::cdp::{HOLD_CEILING_MS, LOOK_ID_BASE, Out, PAUSE_MS};
use specular_interact::AgentInput;

use super::Wire;

impl Wire {
    /// The questions the proxy asked the page since the last call. Fails
    /// if anything else reached the page.
    fn looks(&mut self) -> Vec<Value> {
        let sent = std::mem::take(&mut self.to_page);
        for message in &sent {
            assert!(
                message["id"].as_i64() >= Some(i64::from(LOOK_ID_BASE)),
                "{message}"
            );
        }
        sent
    }

    /// The page answers the question `look` with `result`.
    fn answer(&mut self, look: &Value, result: &Value) {
        self.page_says(&json!({ "id": look["id"], "result": result }));
    }
}

fn input(id: i64, session: &str, method: &str, params: &Value) -> Value {
    json!({ "id": id, "sessionId": session, "method": method, "params": params })
}

fn mouse(id: i64, session: &str, kind: &str, (x, y): (f64, f64), buttons: i64) -> Value {
    let params = json!({ "type": kind, "x": x, "y": y, "button": "left", "buttons": buttons });
    input(id, session, "Input.dispatchMouseEvent", &params)
}

fn touch(id: i64, session: &str, kind: &str, points: &[(f64, f64)]) -> Value {
    let points: Vec<Value> = (points.iter())
        .map(|(x, y)| json!({ "x": x, "y": y }))
        .collect();
    let params = json!({ "type": kind, "touchPoints": points });
    input(id, session, "Input.dispatchTouchEvent", &params)
}

fn key(id: i64, session: &str, kind: &str) -> Value {
    let params = json!({ "type": kind, "key": "a", "text": "a" });
    input(id, session, "Input.dispatchKeyEvent", &params)
}

/// The answer to the proxy's view script.
fn view(scroll: (f64, f64), focus: Option<(f64, f64)>) -> Value {
    let focus = focus.map_or(Value::Null, |(x, y)| json!([x, y]));
    json!({ "result": { "type": "object",
        "value": { "sx": scroll.0, "sy": scroll.1, "focus": focus } } })
}

/// What the inputs that reached the page were, as `method type`.
fn sent(wire: &mut Wire) -> Vec<String> {
    (wire.to_page.drain(..))
        .map(|message| {
            let method = message["method"].as_str().unwrap_or_default().to_owned();
            let kind = message["params"]["type"].as_str().unwrap_or_default();
            format!("{method} {kind}").trim().to_owned()
        })
        .collect()
}

/// The one input held, by the hold it is released with.
fn held(wire: &mut Wire) -> (u64, AgentInput, DVec2, Option<DVec2>) {
    let acts = std::mem::take(&mut wire.acts);
    match acts.as_slice() {
        [
            Out::Held {
                hold,
                input,
                at,
                scroll,
                ..
            },
        ] => (*hold, *input, *at, *scroll),
        other => panic!("one input held, not {other:?}"),
    }
}

fn passed(wire: &mut Wire) -> Vec<(AgentInput, DVec2)> {
    (wire.acts.drain(..))
        .map(|act| match act {
            Out::Passed { input, at, .. } => (input, at),
            other => panic!("only passed inputs, not {other:?}"),
        })
        .collect()
}

fn release(wire: &mut Wire, hold: u64) {
    let out = wire.proxy.release(1, hold, wire.now);
    wire.deliver(out);
}

/// A gesture's name, its events on a session, and the order they reach
/// the page in.
type Row = (&'static str, fn(&str) -> Vec<Value>, Vec<&'static str>);

#[test]
fn a_gesture_waits_at_its_start_and_its_rest_keeps_order_and_is_followed() {
    let rows: [Row; 2] = [
        (
            "mouse",
            |s| {
                vec![
                    mouse(2, s, "mouseMoved", (100.0, 50.0), 0),
                    mouse(3, s, "mousePressed", (100.0, 50.0), 1),
                    mouse(4, s, "mouseMoved", (220.0, 80.0), 1),
                    mouse(5, s, "mouseReleased", (220.0, 80.0), 0),
                ]
            },
            vec![
                "Input.dispatchMouseEvent mouseMoved",
                "Input.dispatchMouseEvent mousePressed",
                "Input.dispatchMouseEvent mouseMoved",
                "Input.dispatchMouseEvent mouseReleased",
            ],
        ),
        (
            "touch",
            |s| {
                vec![
                    touch(2, s, "touchStart", &[(100.0, 50.0)]),
                    touch(3, s, "touchMove", &[(220.0, 80.0)]),
                    touch(4, s, "touchEnd", &[]),
                ]
            },
            vec![
                "Input.dispatchTouchEvent touchStart",
                "Input.dispatchTouchEvent touchMove",
                "Input.dispatchTouchEvent touchEnd",
            ],
        ),
    ];
    for (name, gesture, order) in rows {
        let mut wire = Wire::new("p1");
        let session = wire.attach_as(1, true);
        let events = gesture(&session);
        wire.client_says(1, &events[0]);
        let looks = wire.looks();
        assert_eq!(looks.len(), 1, "{name}: one question, for the scroll");
        assert_eq!(looks[0]["method"], "Runtime.evaluate", "{name}");
        // Sent before the cursor is there: it waits behind the held start.
        for event in &events[1..] {
            wire.client_says(1, event);
        }
        assert!(wire.to_page.is_empty() && wire.acts.is_empty(), "{name}");

        wire.answer(&looks[0], &view((0.0, 300.0), None));
        let (hold, kind, at, scroll) = held(&mut wire);
        assert_eq!(kind, AgentInput::Press, "{name}");
        assert_eq!(at, DVec2::new(100.0, 50.0), "{name}");
        assert_eq!(scroll, Some(DVec2::new(0.0, 300.0)), "{name}");
        assert!(wire.to_page.is_empty(), "{name}: held until released");

        release(&mut wire, hold);
        assert_eq!(sent(&mut wire), order, "{name}: in the order sent");
        assert_eq!(
            passed(&mut wire),
            [(AgentInput::Drag, DVec2::new(220.0, 80.0))],
            "{name}: the cursor follows the drag"
        );
        // A second release of the same hold does nothing.
        release(&mut wire, hold);
        assert!(wire.to_page.is_empty(), "{name}");
    }
}

#[test]
fn a_drag_after_its_press_goes_at_once_and_a_client_with_no_cursor_is_never_held() {
    let mut wire = Wire::new("p1");
    let session = wire.attach_as(1, true);
    wire.client_says(1, &mouse(2, &session, "mousePressed", (10.0, 10.0), 1));
    let looks = wire.looks();
    wire.answer(&looks[0], &view((0.0, 0.0), None));
    let (hold, ..) = held(&mut wire);
    release(&mut wire, hold);
    wire.to_page.clear();
    for (id, x) in [(3, 40.0), (4, 80.0)] {
        wire.client_says(1, &mouse(id, &session, "mouseMoved", (x, 10.0), 1));
    }
    wire.client_says(1, &mouse(5, &session, "mouseReleased", (80.0, 10.0), 0));
    assert_eq!(sent(&mut wire).len(), 3, "nothing of the drag waits");
    let followed: Vec<f64> = passed(&mut wire).iter().map(|(_, at)| at.x).collect();
    assert_eq!(followed, [40.0, 80.0]);

    let other = wire.attach(2);
    wire.client_says(2, &mouse(2, &other, "mouseMoved", (300.0, 300.0), 0));
    assert_eq!(sent(&mut wire), ["Input.dispatchMouseEvent mouseMoved"]);
    assert_eq!(wire.acts, [] as [Out; 0]);
}

#[test]
fn a_burst_of_keys_asks_for_the_focus_once_and_a_body_focus_goes_at_once() {
    let mut wire = Wire::new("p1");
    let session = wire.attach_as(1, true);
    wire.client_says(1, &key(2, &session, "keyDown"));
    let looks = wire.looks();
    assert_eq!(looks.len(), 1);
    let expression = looks[0]["params"]["expression"].as_str().unwrap();
    assert!(expression.ends_with("(true)"), "it asks for the focus");
    wire.client_says(1, &key(3, &session, "keyUp"));
    wire.answer(&looks[0], &view((0.0, 0.0), Some((50.0, 20.0))));
    let (hold, kind, at, _) = held(&mut wire);
    assert_eq!((kind, at), (AgentInput::Key, DVec2::new(50.0, 20.0)));
    release(&mut wire, hold);
    assert_eq!(sent(&mut wire).len(), 2);

    // The rest of the burst: a hundred characters, no question.
    for n in 0..100 {
        wire.now += 5;
        wire.client_says(1, &key(10 + n, &session, "keyDown"));
        let text = json!({ "text": "a" });
        wire.client_says(1, &input(200 + n, &session, "Input.insertText", &text));
    }
    assert_eq!(wire.to_page.len(), 200);
    assert_eq!(wire.acts, [] as [Out; 0]);
    wire.to_page.clear();

    // After a pause, with only the body focused, the key goes at once.
    wire.now += PAUSE_MS;
    wire.client_says(1, &key(400, &session, "rawKeyDown"));
    let looks = wire.looks();
    wire.answer(&looks[0], &view((0.0, 0.0), None));
    assert_eq!(sent(&mut wire), ["Input.dispatchKeyEvent rawKeyDown"]);
    assert_eq!(wire.acts, [] as [Out; 0], "the cursor stays where it is");
}

#[test]
fn input_on_a_frame_is_placed_by_the_frames_offset_or_goes_at_once() {
    let mut wire = Wire::new("p1");
    wire.attach_as(1, true);
    let attached = json!({ "method": "Target.attachedToTarget", "params": {
        "sessionId": "FRAME", "targetInfo": { "targetId": "F1", "type": "iframe" } } });
    wire.page_says(&attached);
    wire.heard(1);
    wire.client_says(1, &mouse(2, "FRAME", "mousePressed", (10.0, 10.0), 1));
    let looks = wire.looks();
    let owner = looks
        .iter()
        .find(|look| look["method"] == "DOM.getFrameOwner");
    let owner = owner.unwrap().clone();
    assert_eq!(owner["params"]["frameId"], "F1");
    let scroll = looks
        .iter()
        .find(|look| look["method"] == "Runtime.evaluate");
    wire.answer(&scroll.unwrap().clone(), &view((0.0, 0.0), None));
    wire.answer(&owner, &json!({ "backendNodeId": 42, "frameId": "F1" }));
    let model = wire.looks();
    assert_eq!(model[0]["method"], "DOM.getBoxModel");
    assert_eq!(model[0]["params"]["backendNodeId"], 42);
    let content = [300.0, 200.0, 700.0, 200.0, 700.0, 500.0, 300.0, 500.0];
    wire.answer(&model[0], &json!({ "model": { "content": content } }));
    let (hold, _, at, _) = held(&mut wire);
    assert_eq!(at, DVec2::new(310.0, 210.0));
    release(&mut wire, hold);
    assert_eq!(wire.to_page[0]["sessionId"], "FRAME");
    wire.to_page.clear();
    wire.client_says(1, &mouse(3, "FRAME", "mouseMoved", (20.0, 10.0), 1));
    assert_eq!(
        passed(&mut wire),
        [(AgentInput::Drag, DVec2::new(320.0, 210.0))]
    );
    wire.client_says(1, &mouse(4, "FRAME", "mouseReleased", (20.0, 10.0), 0));
    wire.to_page.clear();

    // A frame whose place cannot be read gets its input at once.
    wire.now += PAUSE_MS;
    wire.client_says(1, &mouse(5, "FRAME", "mousePressed", (60.0, 10.0), 1));
    let looks = wire.looks();
    for look in &looks {
        wire.page_says(&json!({ "id": look["id"],
            "error": { "code": -32000, "message": "Frame with the given id was not found." } }));
    }
    assert_eq!(sent(&mut wire), ["Input.dispatchMouseEvent mousePressed"]);
    assert_eq!(wire.acts, [] as [Out; 0]);
    wire.client_says(1, &mouse(6, "UNKNOWN", "mouseMoved", (5.0, 5.0), 0));
    assert_eq!(sent(&mut wire), ["Input.dispatchMouseEvent mouseMoved"]);
    assert_eq!(wire.acts, [] as [Out; 0]);
}

#[test]
fn a_hold_ends_at_its_ceiling_and_a_client_that_leaves_drops_it() {
    let mut wire = Wire::new("p1");
    let session = wire.attach_as(1, true);
    let start = wire.now;
    wire.client_says(1, &mouse(2, &session, "mouseMoved", (100.0, 50.0), 0));
    let looks = wire.looks();
    assert_eq!(wire.proxy.next_ceiling(), Some(start + HOLD_CEILING_MS));
    let early = wire.proxy.expire(start + HOLD_CEILING_MS - 1);
    assert_eq!(early, [] as [Out; 0]);
    // The page never answers, and the cursor never arrives.
    let due = wire.proxy.expire(start + HOLD_CEILING_MS);
    wire.deliver(due);
    assert_eq!(sent(&mut wire), ["Input.dispatchMouseEvent mouseMoved"]);
    assert_eq!(wire.proxy.next_ceiling(), None);
    wire.answer(&looks[0], &view((0.0, 0.0), None));
    assert_eq!(wire.acts, [] as [Out; 0], "a late answer names nothing");

    wire.now += PAUSE_MS;
    wire.client_says(1, &mouse(3, &session, "mouseMoved", (400.0, 50.0), 0));
    wire.client_says(1, &mouse(4, &session, "mousePressed", (400.0, 50.0), 1));
    let looks = wire.looks();
    wire.proxy.disconnect(1);
    wire.answer(&looks[0], &view((0.0, 0.0), None));
    let due = wire.proxy.expire(wire.now + HOLD_CEILING_MS);
    wire.deliver(due);
    assert!(wire.to_page.is_empty() && wire.acts.is_empty());
    assert_eq!(wire.proxy.next_ceiling(), None);
}
