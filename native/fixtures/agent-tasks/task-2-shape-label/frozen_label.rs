//! Frozen user-visible label geometry.
use glam::Vec2;
use specular_doc::{Entity, EntityId, Kind, Rect, Shape, ShapeKind};
use specular_interact::Key;
use specular_scene::{Draw, Point, Rect as Clip, Space, ViewCache, view};
use specular_testkit::TestApp;

#[test]
fn label_area() -> Result<(), &'static str> {
    let wide = Rect::new(100.0, 200.0, 400.0, 200.0);
    let tall = Rect::new(100.0, 200.0, 200.0, 400.0);
    for (kind, bounds, [x, y, w, h]) in [
        (ShapeKind::Ellipse, wide, [160.0, 230.0, 280.0, 140.0]),
        (ShapeKind::Ellipse, tall, [130.0, 260.0, 140.0, 280.0]),
        (ShapeKind::Diamond, wide, [200.0, 250.0, 200.0, 100.0]),
        (ShapeKind::Triangle, wide, [180.0, 296.0, 240.0, 84.0]),
        (ShapeKind::Chevron, wide, [120.0, 230.0, 240.0, 140.0]),
        (ShapeKind::Cylinder, wide, [132.0, 256.0, 336.0, 116.0]),
        (ShapeKind::Rectangle, wide, [100.0, 200.0, 400.0, 200.0]),
    ] {
        let mut shape = Shape::new(kind);
        shape.text = "Review this draft together".into();
        let item = Entity::new("s", bounds, Kind::Shape(shape));
        let mut app = TestApp::with_entities([item]);
        let size = Vec2::new(1200.0, 900.0);
        app.viewport(size).zoom(1.0);
        let clip = Clip::new(x, y, w, h);
        for editing in [false, true] {
            if editing {
                app.double_click((x + w / 2.0, y + h / 2.0));
            }
            let frame = if editing {
                app.app().edit_frame()
            } else {
                app.app().text_frame(&EntityId::from("s"))
            }
            .ok_or("missing label frame")?;
            let scene = view(app.app(), size, &ViewCache::default());
            let (item, run) = scene
                .items
                .iter()
                .find_map(|item| match &item.draw {
                    Draw::Text(run) if run.text == "Review this draft together" => {
                        Some((item, run))
                    }
                    _ => None,
                })
                .ok_or("missing drawn label")?;
            assert_eq!(item.space, Space::Canvas);
            assert_eq!(item.clip, Some(clip), "{kind:?}, editing={editing}");
            let origin = Point::new(x + 12.0, y + 8.0);
            assert_eq!(run.origin, origin);
            assert_eq!(run.wrap_width, Some(w - 24.0));
            assert_eq!(run.box_height, Some(h - 16.0));
            assert_eq!(frame.origin.as_vec2(), Vec2::new(origin.x, origin.y));
            assert_eq!(frame.spec.wrap_width, run.wrap_width);
            assert_eq!(frame.box_height, run.box_height);
        }
        app.key(Key::Escape);
        assert_eq!(app.rect("s"), bounds);
        app.assert_undo_returns_to_start();
    }
    Ok(())
}
