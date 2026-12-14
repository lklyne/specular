//! The command registry is well formed, running by name refuses what it
//! cannot run, and `control.press` reaches a control a mod drew only while
//! the window draws it.

use std::collections::HashSet;

use serde_json::{Value, json};
use specular_interact::{
    Action, Caller, ControlId, DrawnControls, Effect, Event, MAX_WAITING_CLICKS, MarkClick, Run,
    RunError, Tool, commands, run_named, run_named_by,
};
use specular_testkit::TestApp;

#[test]
fn every_command_is_named_once_in_dotted_lower_case_and_builds_bare_when_it_takes_nothing() {
    let mut seen = HashSet::new();
    for spec in commands() {
        let name = spec.name;
        assert!(seen.insert(name), "{name} is in the registry twice");
        let (area, verb) = name.split_once('.').unwrap_or_default();
        let word = |part: &str| {
            !part.is_empty()
                && part
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '.')
        };
        assert!(word(area) && word(verb), "{name} is not dotted lower case");
        assert!(!spec.about.is_empty(), "{name} has no about");
        if spec.args.is_empty() {
            assert!(
                (spec.build)(&Value::Null).is_ok(),
                "{name} takes nothing and does not build"
            );
        }
    }
}

#[test]
fn running_by_name_builds_with_args_and_refuses_what_it_cannot_run() {
    let app = TestApp::empty();
    let app = app.app();
    let rows: [(&str, Value, Result<Run, &str>); 7] = [
        (
            "tool.set",
            json!({ "tool": "draw" }),
            Ok(Run::Action(Action::SetTool(Tool::Draw))),
        ),
        (
            "view.zoom",
            json!({ "percent": 50 }),
            Ok(Run::Action(Action::ZoomTo(50))),
        ),
        (
            "tool.set",
            json!({ "tool": "hand" }),
            Err("`tool.set` takes {tool:"),
        ),
        (
            "item.add",
            json!({ "kind": "page", "x": 0, "y": 0 }),
            Err("`item.add` takes {kind: sticky|text|shape"),
        ),
        ("edit.undoo", Value::Null, Err("did you mean edit.undo")),
        ("edit.undo", Value::Null, Err("`edit.undo` cannot run now")),
        (
            "control.press",
            json!({ "id": "no.such" }),
            Err("no control `no.such`"),
        ),
    ];
    for (name, args, want) in rows {
        let got = run_named(app, name, &args);
        match want {
            Ok(run) => assert_eq!(got, Ok(run), "{name} {args}"),
            Err(text) => {
                let error = got
                    .err()
                    .map_or_else(String::new, |error: RunError| error.to_string());
                assert!(
                    error.contains(text),
                    "{name} {args}: {error:?} lacks {text:?}"
                );
            }
        }
    }
}

/// The window's word that it draws the marks `names`, as of `generation`.
fn drawn(generation: u64, names: &[&str]) -> Event {
    Event::ControlsDrawn(DrawnControls {
        generation,
        controls: (names.iter())
            .map(|id| ControlId::from((*id).to_owned()))
            .collect(),
    })
}

#[test]
fn control_press_clicks_a_mod_mark_only_while_drawn_and_a_model_control_comes_first() {
    let mut app = TestApp::empty();
    let press = |id: &str| json!({ "id": id });
    let refusal = |app: &TestApp, id: &str| {
        (run_named(app.app(), "control.press", &press(id)).err())
            .map_or_else(String::new, |error| error.to_string())
    };
    // Headless: nothing is drawn, so a mod's name is refused.
    let headless = refusal(&app, "probe.go");
    assert!(headless.starts_with("no control `probe.go` is shown; these are: "));
    assert!(!headless.contains("mods draw"), "{headless}");

    app.send(drawn(1, &["probe.go", "tool.select"]));
    let go = ControlId::from("probe.go".to_owned());
    assert_eq!(
        run_named(app.app(), "control.press", &press("probe.go")),
        Ok(Run::Action(Action::ClickMark(go.clone())))
    );
    let missing = refusal(&app, "probe.nothing");
    assert!(missing.ends_with("; mods draw: probe.go"), "{missing}");

    app.take_effects();
    app.act(Action::ClickMark(go.clone()));
    let click = MarkClick {
        id: go,
        generation: 1,
        ticket: 1,
    };
    assert_eq!(app.take_effects(), vec![Effect::ClickControl(click)]);

    // A model's control a mod also marks is pressed from the models.
    app.act(Action::SetTool(Tool::Draw));
    app.take_effects();
    let select = run_named(app.app(), "control.press", &press("tool.select"));
    let Ok(Run::Action(action)) = select else {
        panic!("tool.select: {select:?}");
    };
    app.act(action);
    assert_eq!(app.session().tool, Tool::Select);
    assert!(!(app.take_effects().iter()).any(|effect| matches!(effect, Effect::ClickControl(_))));

    app.send(drawn(2, &[]));
    assert!(refusal(&app, "probe.go").starts_with("no control `probe.go`"));
    app.assert_undo_returns_to_start();
}

/// A mod's click handler that forwards its own id to `control.press` (the
/// shipped sidebar's rows) must not have the window click its button
/// again: a mod's press reaches the models' controls only.
#[test]
fn a_mods_press_never_clicks_a_mark() {
    let mut app = TestApp::empty();
    app.send(drawn(1, &["probe.self", "probe.other"]));
    let by_mod = |app: &TestApp, id: &str| {
        run_named_by(
            app.app(),
            "control.press",
            &json!({ "id": id }),
            Caller::Mod,
        )
    };
    for id in ["probe.self", "probe.other"] {
        let refused = by_mod(&app, id)
            .map(|_| ())
            .map_err(|error| error.to_string());
        let Err(why) = refused else {
            panic!("{id}: a mod's press reached a mark");
        };
        assert!(
            why.starts_with(&format!("no control `{id}` is shown"))
                && why.ends_with("reaches the panels' controls only, not a button a mod marked"),
            "{why}"
        );
    }
    // The same names from outside the mods are clicked, and a model's
    // control is still pressed from a mod.
    assert!(matches!(
        run_named(app.app(), "control.press", &json!({ "id": "probe.self" })),
        Ok(Run::Action(Action::ClickMark(_)))
    ));
    assert!(matches!(
        by_mod(&app, "tool.select"),
        Ok(Run::Action(Action::PressControl(_)))
    ));
    app.assert_undo_returns_to_start();
}

/// Presses taken before the window draws are each clicked, in order, bound
/// to the marks drawn then; past what the window holds a press is refused,
/// not lost, until the window answers one.
#[test]
fn clicks_on_marks_wait_in_order_and_a_press_past_the_queue_is_refused() {
    let mut app = TestApp::empty();
    app.send(drawn(7, &["probe.go"]));
    let press = |app: &TestApp| run_named(app.app(), "control.press", &json!({ "id": "probe.go" }));
    let mut tickets = Vec::new();
    for _ in 0..MAX_WAITING_CLICKS {
        let Ok(Run::Action(action)) = press(&app) else {
            panic!("a press while there is room: {:?}", press(&app));
        };
        app.act(action);
        for effect in app.take_effects() {
            if let Effect::ClickControl(click) = effect {
                assert_eq!((click.id.as_str(), click.generation), ("probe.go", 7));
                tickets.push(click.ticket);
            }
        }
    }
    assert!(
        tickets.is_sorted() && tickets.len() == MAX_WAITING_CLICKS,
        "{tickets:?}"
    );
    let full = press(&app).map(|_| ()).map_err(|error| error.to_string());
    assert!(
        matches!(&full, Err(why) if why.contains("clicks waiting")),
        "{full:?}"
    );
    app.send(Event::MarkClickDone(tickets[0]));
    assert!(matches!(press(&app), Ok(Run::Action(Action::ClickMark(_)))));
    app.assert_undo_returns_to_start();
}

/// Presses on two different marks are asked of the window in the order
/// they were taken, each with its own name, the marks drawn then and a
/// later ticket. (The window delivers them in that order:
/// `kit/mods/press/tests/queue.rs`.)
#[test]
fn presses_on_different_marks_are_asked_in_the_order_taken() {
    let mut app = TestApp::empty();
    app.send(drawn(3, &["probe.go", "probe.stop"]));
    let mut asked = Vec::new();
    for id in ["probe.stop", "probe.go"] {
        let pressed = run_named(app.app(), "control.press", &json!({ "id": id }));
        let Ok(Run::Action(action)) = pressed else {
            panic!("{id}: {pressed:?}");
        };
        app.act(action);
        for effect in app.take_effects() {
            if let Effect::ClickControl(click) = effect {
                asked.push((click.id.as_str().to_owned(), click.generation, click.ticket));
            }
        }
    }
    let names: Vec<&str> = asked.iter().map(|(id, ..)| id.as_str()).collect();
    assert_eq!(names, ["probe.stop", "probe.go"]);
    assert!(asked.iter().all(|(_, generation, _)| *generation == 3));
    assert!(asked[0].2 < asked[1].2, "{asked:?}");
    app.assert_undo_returns_to_start();
}
