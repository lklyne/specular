//! Guest comments: the share server's comments shown on a shared canvas.
//! They never reach the room and are no undo step.

use specular_doc::{Annotation, AnnotationAnchor, AnnotationStatus, Rect};
use specular_interact::{Action, Effect, Event, ShareEvent};
use specular_testkit::{TestApp, comment, document, sticky, with_comment};

fn sent(app: &mut TestApp) -> Vec<Vec<u8>> {
    (app.take_effects().into_iter())
        .filter_map(|effect| match effect {
            Effect::ShareSend { update, .. } => Some(update),
            _ => None,
        })
        .collect()
}

/// Delivers everything `from` sent to `to`.
fn deliver(from: &mut TestApp, to: &mut TestApp) {
    for update in sent(from) {
        let canvas = to.app().space().active().id.clone();
        to.send(Event::Share(ShareEvent::Receive { canvas, update }));
    }
}

fn at(x: f64) -> AnnotationAnchor {
    AnnotationAnchor::Canvas {
        canvas_x: x,
        canvas_y: 500.0,
    }
}

fn texts(app: &TestApp) -> Vec<(String, String)> {
    (app.document().annotations().iter())
        .map(|each| (each.id.as_str().to_owned(), each.text.clone()))
        .collect()
}

#[test]
fn server_comments_neither_reach_the_room_nor_clear_undo() {
    let own = comment("d1", at(0.0), "from the desktop");
    let start = with_comment(
        document([sticky("s1", Rect::new(0.0, 0.0, 200.0, 100.0), "one")]),
        own.clone(),
    );
    let mut a = TestApp::from_document(start);
    a.send(Event::Share(ShareEvent::Start));
    let state = sent(&mut a).remove(0);
    let mut b = TestApp::empty();
    b.send(Event::Share(ShareEvent::Join(state)));
    b.take_effects();

    a.drag((100.0, 50.0), (100.0, 250.0));
    let moved = a.rect("s1");
    let resolved = Annotation {
        status: AnnotationStatus::Resolved,
        text: "resolved on the server".to_owned(),
        ..own
    };
    let guests = vec![comment("g1", at(300.0), "from Dana"), resolved];
    a.send(Event::GuestComments(guests));
    deliver(&mut a, &mut b);

    assert_eq!(
        texts(&a),
        [
            ("d1".to_owned(), "resolved on the server".to_owned()),
            ("g1".to_owned(), "from Dana".to_owned()),
        ],
        "a guest shows in place of the canvas's own comment of its id"
    );
    assert_eq!(b.rect("s1"), moved);
    assert_eq!(
        texts(&b),
        [("d1".to_owned(), "from the desktop".to_owned())],
        "the room got the move and no guest"
    );

    // The peer resolves the covered comment; that shows once the guest goes.
    b.act(Action::ResolveComment(Some("d1".into())));
    deliver(&mut b, &mut a);
    assert_eq!(texts(&a)[0].1, "resolved on the server");

    assert!(a.app().can_undo(), "showing guests kept the undo steps");
    a.act(Action::Undo);
    deliver(&mut a, &mut b);
    assert_eq!(b.rect("s1"), Rect::new(0.0, 0.0, 200.0, 100.0));
    assert_eq!(texts(&a).len(), 2, "undo leaves the guests");

    a.send(Event::GuestComments(Vec::new()));
    assert_eq!(
        texts(&a),
        [("d1".to_owned(), "from the desktop".to_owned())]
    );
    assert_eq!(
        a.document().annotations()[0].status,
        AnnotationStatus::Resolved,
        "the room's copy comes back"
    );
    assert_eq!(sent(&mut a), Vec::<Vec<u8>>::new());
    b.act(Action::Undo);
    deliver(&mut b, &mut a);
    a.assert_undo_returns_to_start();
}
