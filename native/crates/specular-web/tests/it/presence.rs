//! Live cursors in the browser (ADR 0066): every link's pointer goes to the
//! room once the canvas is live, never before, and the room's people show.

use glam::Vec2;
use specular_core::PointerEventKind;
use specular_web::Access;

use crate::edit::live;
use crate::support::NONE;

#[test]
fn every_link_sends_its_pointer_only_once_the_canvas_is_live() {
    for access in [Access::View, Access::Comment, Access::Edit] {
        let mut live = live(access, false);
        let viewer = &mut live.viewer;
        viewer.set_presence_name("Ada");
        viewer.pointer(PointerEventKind::Move, Vec2::new(300.0, 200.0), NONE);
        assert_eq!(
            viewer.take_presence(),
            None,
            "{access:?}: the published canvas"
        );

        // A pointer already on the canvas goes as soon as it is live.
        live.connect();
        let viewer = &mut live.viewer;
        let sent = viewer.take_presence();
        let world = viewer
            .app()
            .session()
            .camera
            .screen_to_world(Vec2::new(300.0, 200.0));
        let wanted = format!(
            r#"{{"name":"Ada","at":[{:?},{:?}]}}"#,
            f64::from(world.x),
            f64::from(world.y)
        );
        assert_eq!(sent.as_deref(), Some(wanted.as_str()), "{access:?}");

        viewer.pointer(PointerEventKind::Leave, Vec2::ZERO, NONE);
        let left = viewer.take_presence();
        assert_eq!(
            left.as_deref(),
            Some(r#"{"name":"Ada","at":null}"#),
            "{access:?}"
        );
    }
}

#[test]
fn the_rooms_people_show_until_the_socket_drops() {
    let mut live = live(Access::View, true);
    let viewer = &mut live.viewer;
    viewer.live_presence(br#"{"peer":"p1","name":"Ben","at":[800,200]}"#);
    let names: Vec<String> = (viewer.app().peer_cursors().into_iter())
        .map(|cursor| cursor.name)
        .collect();
    assert_eq!(names, ["Ben"]);
    viewer.live_dropped();
    assert_eq!(viewer.app().peer_cursors().len(), 0);
}
