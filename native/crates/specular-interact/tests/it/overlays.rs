//! Mod overlays (ADR 0059): what `overlay.open` opens is in the `overlays`
//! key with its id in its props, Escape closes the top dialog but not a
//! window, and `overlay.close` closes one by its id. A hover card opens and
//! closes by where the pointer rests.

#![expect(
    clippy::panic,
    clippy::expect_used,
    reason = "a test fails by panicking"
)]

use serde_json::{Value, json};
use specular_interact::{Action, Key, OverlayAction, run_named, state};
use specular_testkit::TestApp;

fn run(app: &mut TestApp, name: &str, args: &Value) {
    let run = run_named(app.app(), name, args).unwrap_or_else(|error| panic!("{name}: {error}"));
    app.send(run.into_event().expect("the app's own"));
}

fn open_ids(app: &TestApp) -> Vec<String> {
    let open = state(app.app())["overlays"].clone();
    (open.as_array().expect("a list").iter())
        .map(|overlay| overlay["id"].as_str().expect("an id").to_owned())
        .collect()
}

#[test]
fn escape_closes_the_top_dialog_and_close_names_the_rest() {
    let mut app = TestApp::empty();
    let pinned = json!({ "mod": "notes", "kind": "window", "at": [40, 40] });
    run(&mut app, "overlay.open", &pinned);
    let ask = json!({ "mod": "confirm", "id": "ask", "props": { "title": "Delete?" } });
    run(&mut app, "overlay.open", &ask);
    assert_eq!(open_ids(&app), ["notes", "ask"]);
    let top = &state(app.app())["overlays"][1];
    assert_eq!(top["kind"], "dialog", "a dialog unless it says");
    assert_eq!(top["props"]["title"], "Delete?");

    app.key(Key::Escape);
    assert_eq!(open_ids(&app), ["notes"], "Escape closes the dialog");
    app.key(Key::Escape);
    assert_eq!(open_ids(&app), ["notes"], "but leaves a window");
    run(&mut app, "overlay.close", &json!({ "id": "notes" }));
    assert_eq!(open_ids(&app), Vec::<String>::new());
    assert!(run_named(app.app(), "overlay.open", &json!({ "kind": "popup" })).is_err());
}

#[test]
fn a_hover_card_opens_on_a_rest_swaps_between_anchors_and_closes_once_the_pointer_has_left_both() {
    let card = |project: &str| json!({ "mod": "project", "at": [260, 40], "props": { "project": project } });
    let shows = |app: &TestApp| -> Option<String> {
        let open = state(app.app())["overlays"].clone();
        let top = open.as_array().expect("a list").last()?.clone();
        assert_eq!(top["kind"], "hover");
        Some(
            top["props"]["project"]
                .as_str()
                .expect("a project")
                .to_owned(),
        )
    };
    let mut app = TestApp::empty();
    let start = 1_000_000;
    app.tick(start);
    run(&mut app, "overlay.hover", &card("a"));
    app.tick(start + 200);
    assert_eq!(shows(&app), None, "not before the pointer has rested");
    app.tick(start + 400);
    assert_eq!(shows(&app).as_deref(), Some("a"));

    run(&mut app, "overlay.unhover", &json!({}));
    run(&mut app, "overlay.hover", &card("b"));
    assert_eq!(
        shows(&app).as_deref(),
        Some("b"),
        "another head swaps it at once"
    );

    run(&mut app, "overlay.unhover", &json!({}));
    app.tick(start + 500);
    app.act(Action::Overlay(OverlayAction::Card(true)));
    app.tick(start + 1_000);
    assert_eq!(
        shows(&app).as_deref(),
        Some("b"),
        "the gap is crossed into the card"
    );
    app.act(Action::Overlay(OverlayAction::Card(false)));
    app.tick(start + 1_100);
    assert_eq!(shows(&app).as_deref(), Some("b"), "a moment's grace");
    app.tick(start + 1_300);
    assert_eq!(shows(&app), None, "gone once the pointer left both");

    run(&mut app, "overlay.hover", &card("a"));
    app.tick(start + 2_000);
    app.click((600.0, 400.0));
    assert_eq!(shows(&app), None, "a press on the canvas closes it");

    let ask = json!({ "mod": "confirm", "id": "ask" });
    run(&mut app, "overlay.open", &ask);
    run(&mut app, "overlay.hover", &card("a"));
    app.tick(start + 3_000);
    assert_eq!(open_ids(&app), ["ask"], "not over another overlay");
}
