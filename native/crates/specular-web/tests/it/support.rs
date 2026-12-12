//! What the viewer tests share: a published canvas, a viewer of it, and
//! the browser's input.

use glam::Vec2;
use specular_core::{Modifiers, PointerButton, PointerEventKind};
use specular_doc::{Annotation, AnnotationAnchor, AnnotationId, Document, Rect};
use specular_doc::{Entity, FileRef, Kind};
use specular_testkit::{document, page, sticky};
use specular_web::{Access, Viewer, key_input};

pub(crate) const NONE: Modifiers = Modifiers {
    shift: false,
    control: false,
    alt: false,
    meta: false,
};

/// A Document `id` at `rect`, showing the markdown file `path`.
pub(crate) fn note(id: &str, rect: Rect, path: &str) -> Entity {
    let file = FileRef {
        file: path.to_owned(),
        ..FileRef::default()
    };
    Entity::new(id, rect, Kind::File(file))
}

/// A page `p1` at (100, 100) and a sticky `s1` at (700, 100), published.
pub(crate) fn canvas() -> String {
    let document = document([
        page("p1", Rect::new(100.0, 100.0, 400.0, 300.0)),
        sticky("s1", Rect::new(700.0, 100.0, 200.0, 200.0), "ship it"),
    ]);
    published(&document)
}

#[track_caller]
pub(crate) fn published(document: &Document) -> String {
    match document.to_canvas_string() {
        Ok(text) => text,
        Err(error) => panic!("the canvas could not be written: {error:?}"),
    }
}

#[track_caller]
pub(crate) fn open(canvas: &str, access: Access, seed: u64) -> Viewer {
    match Viewer::new(canvas, access, seed) {
        Ok(viewer) => viewer,
        Err(error) => panic!("{error}"),
    }
}

pub(crate) fn viewer(access: Access) -> Viewer {
    viewer_of(&canvas(), access)
}

/// A viewer of the published canvas `published`, 1200 by 800.
pub(crate) fn viewer_of(published: &str, access: Access) -> Viewer {
    let mut viewer = open(published, access, 7);
    viewer.tick(1_761_500_000_000);
    viewer.resize(Vec2::new(1200.0, 800.0), 1.0);
    viewer
}

/// Where the canvas point `world` is on screen now.
pub(crate) fn screen(viewer: &Viewer, world: (f32, f32)) -> Vec2 {
    viewer
        .app()
        .session()
        .camera
        .world_to_screen(Vec2::new(world.0, world.1))
}

pub(crate) fn press(viewer: &mut Viewer, at: Vec2) {
    let kind = PointerEventKind::Down {
        button: PointerButton::Left,
        click_count: 1,
    };
    viewer.pointer(kind, at, NONE);
}

pub(crate) fn release(viewer: &mut Viewer, at: Vec2) {
    let kind = PointerEventKind::Up {
        button: PointerButton::Left,
        click_count: 1,
    };
    viewer.pointer(kind, at, NONE);
}

pub(crate) fn drag(viewer: &mut Viewer, from: Vec2, to: Vec2) {
    press(viewer, from);
    viewer.pointer(PointerEventKind::Move, (from + to) / 2.0, NONE);
    viewer.pointer(PointerEventKind::Move, to, NONE);
    release(viewer, to);
}

pub(crate) fn click(viewer: &mut Viewer, at: Vec2) {
    viewer.pointer(PointerEventKind::Move, at, NONE);
    press(viewer, at);
    release(viewer, at);
}

pub(crate) fn key(viewer: &mut Viewer, code: &str, key: &str, modifiers: Modifiers) -> bool {
    let used = viewer.key(key_input(code, key, true, false, modifiers));
    viewer.key(key_input(code, key, false, false, modifiers));
    used
}

pub(crate) fn type_text(viewer: &mut Viewer, text: &str) {
    for character in text.chars() {
        let code = match character {
            ' ' => "Space".to_owned(),
            letter => format!("Key{}", letter.to_ascii_uppercase()),
        };
        key(viewer, &code, &character.to_string(), NONE);
    }
}

pub(crate) fn rect_of(viewer: &Viewer, id: &str) -> Option<Rect> {
    let entity = viewer
        .app()
        .document()
        .entity(&specular_doc::EntityId::new(id))?;
    Some(entity.rect)
}

/// A comment from the server on the canvas point `at`.
pub(crate) fn remote_comment(id: &str, at: (f64, f64), text: &str) -> Annotation {
    let mut comment = Annotation::new(
        AnnotationId::new(id),
        AnnotationAnchor::Canvas {
            canvas_x: at.0,
            canvas_y: at.1,
        },
        "2026-10-27T01:00:00.000Z".to_owned(),
    );
    text.clone_into(&mut comment.text);
    comment
}
