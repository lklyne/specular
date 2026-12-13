//! Where a shape's label sits: the clip its drawn text is cut to and the
//! box the editor lays it out in agree for every kind, and the kinds whose
//! silhouette is narrower than the rect keep their label boxes.

use glam::{DVec2, Vec2};
use specular_doc::{CustomShape, Entity, EntityId, JsonMap, Kind, Rect, Shape, ShapeKind};
use specular_interact::App;
use specular_scene::{Draw, ViewCache, view};
use specular_testkit::TestApp;

/// The editor pads a label 12 by 8 inside its box.
const PADDING: DVec2 = DVec2::new(12.0, 8.0);

/// The clip the drawn `label` is cut to.
fn drawn_box(app: &App, label: &str) -> Option<Rect> {
    let scene = view(app, Vec2::new(1600.0, 1000.0), &ViewCache::default());
    let item = (scene.items.iter())
        .find(|item| matches!(&item.draw, Draw::Text(run) if run.text == label))?;
    let clip = item.clip?;
    Some(Rect::new(
        f64::from(clip.x),
        f64::from(clip.y),
        f64::from(clip.width),
        f64::from(clip.height),
    ))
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
        let app = TestApp::with_entities([Entity::new(id.as_str(), rect, Kind::Shape(shape))]);

        let drawn = drawn_box(app.app(), &label).expect("the label is drawn clipped");
        let edited = editing_box(app.app(), &id).expect("the label has a wrapped, boxed frame");
        let close = |a: [f64; 4], b: [f64; 4]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-4);
        let (drawn, edited) = (percent(drawn, rect), percent(edited, rect));
        assert!(
            close(drawn, edited),
            "{kind:?}: drawn {drawn:?}, edited {edited:?}"
        );
        assert!(
            close(drawn, expected),
            "{kind:?}: {drawn:?}, want {expected:?}"
        );
    }
}
