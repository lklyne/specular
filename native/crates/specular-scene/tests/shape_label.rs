//! Where a shape's label sits: the clip its drawn text is cut to and the
//! box the editor lays it out in agree for every kind, the selection and
//! the caret drawn while it is edited are cut to the same box, and the kinds
//! whose silhouette is narrower than the rect keep their label boxes.

use glam::{DVec2, Vec2};
use specular_doc::{CustomShape, Entity, EntityId, JsonMap, Kind, Rect, Shape, ShapeKind};
use specular_interact::App;
use specular_interact::Key;
use specular_scene::{Draw, Space, ViewCache, view};
use specular_testkit::{CMD, TestApp};

/// The editor pads a label 12 by 8 inside its box.
const PADDING: DVec2 = DVec2::new(12.0, 8.0);

fn canvas_rect(clip: specular_scene::Rect) -> Rect {
    Rect::new(
        f64::from(clip.x),
        f64::from(clip.y),
        f64::from(clip.width),
        f64::from(clip.height),
    )
}

/// The clip the drawn `label` is cut to.
fn drawn_box(app: &App, label: &str) -> Option<Rect> {
    let scene = view(app, Vec2::new(1600.0, 1000.0), &ViewCache::default());
    let item = (scene.items.iter())
        .find(|item| matches!(&item.draw, Draw::Text(run) if run.text == label))?;
    item.clip.map(canvas_rect)
}

/// The clips of the filled, unstroked rects drawn in `space`: the selection
/// behind edited text is drawn in canvas space and the caret over it in
/// screen space. The camera is at rest, so the two spaces agree.
fn fill_clips(app: &App, space: Space) -> Vec<Option<Rect>> {
    let scene = view(app, Vec2::new(1600.0, 1000.0), &ViewCache::default());
    (scene.items.iter())
        .filter(|item| item.space == space)
        .filter(
            |item| matches!(&item.draw, Draw::Rect(r) if r.fill.is_some() && r.stroke.is_none()),
        )
        .map(|item| item.clip.map(canvas_rect))
        .collect()
}

/// The box the editor lays the label of `id` out in, padding put back.
fn editing_box(app: &App, id: &str) -> Option<Rect> {
    let frame = app.text_frame(&EntityId::from(id))?;
    let origin = frame.origin - PADDING;
    let wrap = f64::from(frame.spec.wrap_width?);
    let height = f64::from(frame.box_height?);
    Some(Rect::new(
        origin.x,
        origin.y,
        wrap + PADDING.x * 2.0,
        height + PADDING.y * 2.0,
    ))
}

/// `within` as percentages of `rect`: x, y, width, height.
fn percent(within: Rect, rect: Rect) -> [f64; 4] {
    [
        (within.x - rect.x) / rect.width * 100.0,
        (within.y - rect.y) / rect.height * 100.0,
        within.width / rect.width * 100.0,
        within.height / rect.height * 100.0,
    ]
}

#[test]
fn a_shape_label_is_drawn_and_edited_in_the_same_box() {
    let outline = "M50,0 L100,100 Q50,70 0,100 Z";
    let custom = CustomShape::new("star/star", JsonMap::new(), outline).expect("an outline");
    let full = [0.0, 0.0, 100.0, 100.0];
    let rows = [
        (Shape::new(ShapeKind::Diamond), [25.0, 25.0, 50.0, 50.0]),
        (Shape::new(ShapeKind::Triangle), [20.0, 48.0, 60.0, 42.0]),
        (Shape::new(ShapeKind::Chevron), [5.0, 15.0, 60.0, 70.0]),
        (Shape::new(ShapeKind::Cylinder), [8.0, 28.0, 84.0, 58.0]),
        (Shape::new(ShapeKind::Rectangle), full),
        (Shape::new(ShapeKind::Ellipse), full),
        (Shape::custom(custom), full),
    ];
    for (index, (shape, expected)) in rows.into_iter().enumerate() {
        let kind = shape.shape;
        let id = format!("s{index}");
        let label = format!("label {index}");
        let rect = Rect::new(100.0, 100.0, 200.0, 100.0);
        let shape = Shape {
            text: label.clone(),
            ..shape
        };
        let mut app = TestApp::with_entities([Entity::new(id.as_str(), rect, Kind::Shape(shape))]);

        let within = drawn_box(app.app(), &label).expect("the label is drawn clipped");
        let edited = editing_box(app.app(), &id).expect("the label has a wrapped, boxed frame");
        let close = |a: [f64; 4], b: [f64; 4]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-4);
        let (drawn, edited) = (percent(within, rect), percent(edited, rect));
        assert!(
            close(drawn, edited),
            "{kind:?}: drawn {drawn:?}, edited {edited:?}"
        );
        assert!(
            close(drawn, expected),
            "{kind:?}: {drawn:?}, want {expected:?}"
        );

        app.double_click((200.0, 150.0));
        assert_eq!(app.editing_text(), label, "{kind:?}: the label is edited");
        app.chord(CMD, Key::Char('a'));
        let selection = fill_clips(app.app(), Space::Canvas);
        assert!(
            !selection.is_empty() && selection.iter().all(|clip| *clip == Some(within)),
            "{kind:?}: the selection is cut to {within:?}: {selection:?}"
        );
        app.key(Key::ArrowRight);
        let caret = fill_clips(app.app(), Space::Screen);
        assert!(
            !caret.is_empty() && caret.iter().all(|clip| *clip == Some(within)),
            "{kind:?}: the caret is cut to {within:?}: {caret:?}"
        );
    }
}
