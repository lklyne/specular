//! Documents with an edit link (ADR 0065): the browser makes one and types
//! in it, the desktop writes what reaches it into its space folder, and
//! the two type in one Document at once.

use glam::Vec2;
use specular_core::{PointerButton, PointerEventKind};
use specular_doc::{Document, Kind, Rect};
use specular_interact::{Action, Effect, Event, Key, NoteNotice, NoteState, is_note_file};
use specular_testkit::{TestApp, document};
use specular_web::{Access, Viewer};

use crate::edit::{CMD, live, live_from, same};
use crate::support::{NONE, click, key, note, published, screen, type_text};

const T0: u64 = 1_761_500_000_000;

/// The markdown files the document's entities show.
fn note_files(document: &Document) -> Vec<String> {
    (document.entities())
        .filter_map(|entity| match &entity.kind {
            Kind::File(file) => Some(file.file.clone()),
            _ => None,
        })
        .collect()
}

fn double_click(viewer: &mut Viewer, at: Vec2) {
    viewer.pointer(PointerEventKind::Move, at, NONE);
    for click_count in [1, 2] {
        let button = PointerButton::Left;
        viewer.pointer(
            PointerEventKind::Down {
                button,
                click_count,
            },
            at,
            NONE,
        );
        viewer.pointer(
            PointerEventKind::Up {
                button,
                click_count,
            },
            at,
            NONE,
        );
    }
}

fn editing(viewer: &Viewer) -> &str {
    match viewer.app().text_edit() {
        Some(edit) => edit.text(),
        None => panic!("the viewer is not editing"),
    }
}

/// The last text the desktop wrote to `file`.
fn written(effects: &[Effect], file: &str) -> Option<String> {
    effects.iter().rev().find_map(|effect| match effect {
        Effect::WriteNote { file: to, text } if to == file => Some(text.clone()),
        _ => None,
    })
}

#[test]
fn a_document_made_in_the_browser_is_written_on_the_desktop() {
    let mut live = live(Access::Edit, true);
    let start = live.viewer.app().document().clone();
    assert!(
        live.viewer.press("tool.document"),
        "the browser offers Documents"
    );
    let at = screen(&live.viewer, (200.0, 600.0));
    click(&mut live.viewer, at);
    let [file] = note_files(live.viewer.app().document())
        .try_into()
        .unwrap_or_else(|files| {
            panic!("one Document was made: {files:?}");
        });
    assert!(
        is_note_file(&file) && file.starts_with("Untitled Note "),
        "{file}"
    );
    type_text(&mut live.viewer, "hi");
    // The text goes out a moment after typing stops.
    live.viewer.tick(T0 + 1_000);
    live.shuttle();

    live.assert_converged();
    assert_eq!(live.desktop.document().note(&file), Some("hi"));
    assert_eq!(written(&live.desktop_effects, &file).as_deref(), Some("hi"));
    let write = live
        .desktop_effects
        .iter()
        .position(|it| matches!(it, Effect::WriteNote { .. }));
    let load = (live.desktop_effects.iter())
        .position(|it| matches!(it, Effect::LoadNote { file: asked } if *asked == file));
    assert!(
        load > write,
        "the desktop watches the file it wrote, after writing it"
    );
    // The desktop's shell reads back what it wrote.
    let notice = NoteNotice::Text("hi".to_owned());
    let read = Event::Note {
        file: file.clone(),
        notice,
    };
    live.desktop.send(read);

    type_text(&mut live.viewer, " there");
    key(&mut live.viewer, "Escape", "Escape", NONE);
    live.shuttle();
    live.assert_converged();
    assert_eq!(
        written(&live.desktop_effects, &file).as_deref(),
        Some("hi there")
    );
    let shown = Some(NoteState::Ready("hi there".into()));
    assert_eq!(live.desktop.app().note(&file), shown.as_ref());

    // The browser's undo takes back its typing and the Document.
    while live.viewer.app().can_undo() {
        key(&mut live.viewer, "KeyZ", "z", CMD);
    }
    live.shuttle();
    live.assert_converged();
    assert!(same(live.viewer.app().document(), &start));
}

#[test]
fn the_desktop_and_a_browser_type_in_one_document_at_once() {
    let canvas = published(&document([note(
        "n1",
        Rect::new(100.0, 500.0, 400.0, 300.0),
        "plan.md",
    )]));
    let mut desktop = TestApp::from_canvas(&canvas);
    let notice = NoteNotice::Text("one two".to_owned());
    desktop.send(Event::Note {
        file: "plan.md".to_owned(),
        notice,
    });
    let mut live = live_from(desktop, &canvas, Access::Edit, false);
    // The published file is older than the desktop's; the room's text wins.
    live.viewer.add_file("plan.md", b"an older copy".to_vec());
    live.viewer.files_complete();
    live.connect();
    let shown = Some(NoteState::Ready("one two".into()));
    assert_eq!(live.viewer.app().note("plan.md"), shown.as_ref());

    live.desktop
        .double_click((300.0, 650.0))
        .key(Key::End)
        .type_text(" three");
    let on_note = screen(&live.viewer, (300.0, 650.0));
    double_click(&mut live.viewer, on_note);
    key(&mut live.viewer, "Home", "Home", NONE);
    type_text(&mut live.viewer, "zero ");
    live.desktop.tick(T0 + 1_000);
    live.viewer.tick(T0 + 1_000);
    live.shuttle();
    assert_eq!(live.desktop.editing_text(), "zero one two three");
    assert_eq!(editing(&live.viewer), "zero one two three");
    let end = live.desktop.editing_text().len();
    assert_eq!(
        live.desktop.caret(),
        (end, end),
        "the caret stays after its typing"
    );

    // The desktop is still typing when the browser's next words land.
    live.desktop.type_text(" four");
    type_text(&mut live.viewer, "and ");
    live.viewer.tick(T0 + 2_000);
    live.shuttle();
    assert_eq!(live.desktop.editing_text(), "zero and one two three four");
    live.desktop.key(Key::Escape);
    key(&mut live.viewer, "Escape", "Escape", NONE);
    live.shuttle();
    live.assert_converged();
    let both = Some("zero and one two three four");
    assert_eq!(live.viewer.app().document().note("plan.md"), both);
    assert_eq!(written(&live.desktop_effects, "plan.md").as_deref(), both);

    // Each undo takes back its own typing only.
    while live.viewer.app().can_undo() {
        key(&mut live.viewer, "KeyZ", "z", CMD);
    }
    live.shuttle();
    assert_eq!(
        live.desktop.document().note("plan.md"),
        Some("one two three four")
    );
    assert_eq!(
        written(&live.desktop_effects, "plan.md").as_deref(),
        Some("one two three four")
    );
    while live.desktop.app().can_undo() {
        live.desktop.act(Action::Undo);
    }
    live.shuttle();
    live.assert_converged();
    assert_eq!(
        live.viewer.app().document().note("plan.md"),
        Some("one two")
    );
    live.desktop.assert_undo_returns_to_start();
}
