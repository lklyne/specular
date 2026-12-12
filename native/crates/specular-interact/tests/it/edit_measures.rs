//! How much text a Document being edited measures. Its layout is kept on
//! the edit: scrolling and moving the caret measure nothing, and a keystroke
//! measures only the source line it changed.

use specular_core::Modifiers;
use specular_doc::{Entity, FileRef, Kind, Rect};
use specular_interact::{Event, Key, NoteNotice, WheelInput};
use specular_testkit::TestApp;

const LINES: usize = 200;

/// A gesture, and how many texts it should lay out.
type Case = (&'static str, fn(&mut TestApp), usize);

/// A Document `n` showing `n.md`, with its file read and its source being
/// edited.
fn editing_a_long_note() -> TestApp {
    let file = FileRef {
        file: "n.md".to_owned(),
        ..FileRef::default()
    };
    let note = Entity::new("n", Rect::new(0.0, 0.0, 400.0, 300.0), Kind::File(file));
    let mut app = TestApp::with_entities([note]);
    let text = (0..LINES)
        .map(|line| format!("line {line}"))
        .collect::<Vec<_>>()
        .join("\n");
    app.send(Event::Note {
        file: "n.md".to_owned(),
        notice: NoteNotice::Text(text),
    });
    app.double_click((200.0, 150.0));
    assert!(app.app().text_edit().is_some(), "the note is being edited");
    app
}

fn wheel(app: &mut TestApp) {
    for _ in 0..20 {
        app.send(Event::Wheel(WheelInput {
            delta: glam::Vec2::new(0.0, -40.0),
            modifiers: Modifiers::default(),
        }));
    }
}

#[test]
fn an_edited_note_measures_only_what_changed() {
    let cases: [Case; 4] = [
        ("wheel", wheel, 0),
        (
            "arrow keys",
            |app| {
                app.key(Key::ArrowDown)
                    .key(Key::ArrowDown)
                    .key(Key::ArrowUp);
            },
            0,
        ),
        (
            "a click in the text",
            |app| {
                app.click((100.0, 60.0));
            },
            0,
        ),
        (
            "a keystroke",
            |app| {
                app.type_text("x");
            },
            1,
        ),
    ];
    for (name, gesture, expected) in cases {
        let mut app = editing_a_long_note();
        let before = app.measured();
        gesture(&mut app);
        assert_eq!(app.measured() - before, expected, "{name}");
    }
}

#[test]
fn the_wheel_scrolls_an_edited_note() {
    let mut app = editing_a_long_note();
    wheel(&mut app);
    assert_eq!(app.app().note_scroll(&"n".into()), 800.0);
}
