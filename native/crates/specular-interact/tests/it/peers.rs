//! Peer cursors (ADR 0066): where this app points goes to the live room at
//! a bounded rate, and the room's people show as cursors that never touch
//! the document or its undo.

use glam::{DVec2, Vec2};
use specular_core::{Modifiers, PointerEventKind};
use specular_doc::Rect;
use specular_interact::{
    Effect, Event, MAX_NAME_CHARS, PeerCursor, PeerPointer, PointerInput, RoomPeer, ShareEvent,
    peer_color, room_presence,
};
use specular_testkit::{TestApp, document, sticky};

fn pointer(app: &mut TestApp, kind: PointerEventKind, at: (f32, f32)) {
    app.send(Event::Pointer(PointerInput {
        kind,
        screen: Vec2::new(at.0, at.1),
        modifiers: Modifiers::default(),
    }));
}

fn sent(app: &mut TestApp) -> Vec<PeerPointer> {
    (app.take_effects().into_iter())
        .filter_map(|effect| match effect {
            Effect::SharePointer { pointer, .. } => Some(pointer),
            _ => None,
        })
        .collect()
}

fn at(name: &str, x: f64, y: f64) -> PeerPointer {
    PeerPointer {
        name: name.to_owned(),
        at: Some(DVec2::new(x, y)),
    }
}

fn shared_app() -> TestApp {
    let mut app = TestApp::from_document(document([sticky(
        "s1",
        Rect::new(0.0, 0.0, 200.0, 100.0),
        "one",
    )]));
    app.tick(1_000);
    app.send(Event::Share(ShareEvent::Start));
    app.take_effects();
    app
}

#[test]
fn the_pointer_goes_to_the_room_twenty_times_a_second_at_most_and_at_once_when_it_leaves() {
    let mut alone = TestApp::empty();
    pointer(&mut alone, PointerEventKind::Move, (10.0, 10.0));
    assert_eq!(sent(&mut alone).len(), 0, "an unshared canvas has no room");

    let mut app = shared_app();
    app.zoom(2.0);
    app.take_effects();
    let camera = app.session().camera;
    let canvas = |x: f32, y: f32| {
        let world = camera.screen_to_world(Vec2::new(x, y)).as_dvec2();
        at("Owner", world.x, world.y)
    };
    pointer(&mut app, PointerEventKind::Move, (100.0, 100.0));
    assert_eq!(
        sent(&mut app),
        vec![canvas(100.0, 100.0)],
        "in canvas space"
    );

    // Moves inside the gap wait; the newest goes once it has passed.
    pointer(&mut app, PointerEventKind::Move, (110.0, 100.0));
    pointer(&mut app, PointerEventKind::Move, (120.0, 100.0));
    app.tick(1_020);
    assert_eq!(sent(&mut app).len(), 0);
    app.tick(1_050);
    assert_eq!(sent(&mut app), vec![canvas(120.0, 100.0)]);

    // Leaving goes at once, inside the gap too.
    pointer(&mut app, PointerEventKind::Leave, (0.0, 0.0));
    assert_eq!(
        sent(&mut app),
        vec![PeerPointer {
            name: "Owner".to_owned(),
            at: None
        }]
    );

    // A resting pointer is sent again, so peers can drop one gone quiet.
    app.send(Event::Share(ShareEvent::Named("Ada".to_owned())));
    app.tick(2_000);
    pointer(&mut app, PointerEventKind::Move, (100.0, 100.0));
    assert_eq!(sent(&mut app).len(), 1);
    app.tick(11_999);
    assert_eq!(sent(&mut app).len(), 0);
    app.tick(12_000);
    assert_eq!(
        sent(&mut app),
        vec![{
            let mut ada = canvas(100.0, 100.0);
            ada.name = "Ada".to_owned();
            ada
        }]
    );

    // Stopping the share takes the pointer off the room it was in.
    app.send(Event::Share(ShareEvent::Stop));
    assert_eq!(sent(&mut app).last().and_then(|pointer| pointer.at), None);
}

#[test]
fn the_rooms_people_show_as_cursors_and_never_touch_the_document_or_undo() {
    let mut app = shared_app();
    app.drag((100.0, 50.0), (100.0, 250.0));
    app.take_effects();
    let document = app.document().clone();
    let could_undo = app.app().can_undo();
    let canvas = app.app().space().active().id.clone();
    let tell = |payload: &str| room_presence(canvas.clone(), payload.as_bytes());

    let events = [
        tell(r#"{"peer":"p1","name":"Ann","at":[40,50]}"#),
        tell(r#"{"peer":"p2","name":"Ben","at":null}"#),
        tell(r#"{"peer":"p3","name":"Cal","at":[1,2]}"#),
        tell(r#"{"peer":"p3","gone":true}"#),
    ];
    for event in events {
        app.send(Event::Share(event.expect("a presence frame")));
    }
    assert_eq!(
        app.app().peer_cursors(),
        vec![PeerCursor {
            at: DVec2::new(40.0, 50.0),
            name: "Ann".to_owned(),
            color: peer_color("p1"),
        }],
        "Ben is off the canvas and Cal has gone"
    );
    let shares = app.take_effects();
    assert!(
        !shares
            .iter()
            .any(|effect| matches!(effect, Effect::ShareSend { .. } | Effect::Save)),
        "{shares:?}"
    );
    assert_eq!(app.document(), &document);
    assert_eq!(app.app().can_undo(), could_undo);

    // A peer heard from lately stays; one quiet for 30 s is dropped.
    app.tick(20_000);
    app.send(Event::Share(ShareEvent::Peer {
        canvas: canvas.clone(),
        peer: RoomPeer {
            id: "p2".to_owned(),
            name: "Ben".to_owned(),
            at: Some(DVec2::new(5.0, 5.0)),
        },
    }));
    app.tick(31_000);
    let names: Vec<String> = (app.app().peer_cursors().into_iter())
        .map(|cursor| cursor.name)
        .collect();
    assert_eq!(names, ["Ben"]);

    // A dropped socket forgets everyone until the room says who is there.
    app.send(Event::Share(ShareEvent::Dropped { canvas }));
    assert_eq!(app.app().peer_cursors().len(), 0);
    assert_eq!(app.document(), &document);
    app.assert_undo_returns_to_start();
}

#[test]
fn a_presence_frame_round_trips_and_odd_ones_are_ignored() {
    let canvas = TestApp::empty().app().space().active().id.clone();
    let json = at("Ann", 1.5, -2.0).to_json();
    assert_eq!(json, r#"{"name":"Ann","at":[1.5,-2.0]}"#);
    // A name goes trimmed and cut to the room's 40 characters, so a long
    // one in any script still fits the room's frame.
    let long = format!("  {}  ", "名".repeat(80));
    let json: serde_json::Value = serde_json::from_str(&at(&long, 0.0, 0.0).to_json()).unwrap();
    assert_eq!(json["name"], "名".repeat(MAX_NAME_CHARS));
    for odd in [
        "",
        "[]",
        r#"{"peer":"p1"}"#,
        r#"{"peer":"p1","name":"A","at":[1]}"#,
    ] {
        assert_eq!(room_presence(canvas.clone(), odd.as_bytes()), None, "{odd}");
    }
}
