//! The palette the page draws from the app's models (ADR 0065): what each
//! link is shown and may press, and the tool options, fields, context menu
//! and the server's comments driven through it.

use std::collections::BTreeSet;

use glam::Vec2;
use serde_json::{Value, json};
use specular_core::{PointerButton, PointerEventKind};
use specular_doc::{EdgeId, Kind, Rect, ShapeKind};
use specular_testkit::{connected, document, sticky};
use specular_web::{Access, GuestChange, Policy};

use crate::edit::{CMD, live, live_on, same};
use crate::support::{NONE, drag, key, published, remote_comment, screen};

/// Every control name in a palette or a part of one.
fn ids(model: &Value) -> BTreeSet<String> {
    fn walk(value: &Value, out: &mut BTreeSet<String>) {
        match value {
            Value::Object(fields) => {
                if let Some(Value::String(id)) = fields.get("id") {
                    out.insert(id.clone());
                }
                fields.values().for_each(|each| walk(each, out));
            }
            Value::Array(items) => items.iter().for_each(|each| walk(each, out)),
            Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) => {}
        }
    }
    let mut out = BTreeSet::new();
    walk(model, &mut out);
    out
}

fn right_press(viewer: &mut specular_web::Viewer, at: Vec2) {
    let button = PointerButton::Right;
    let down = PointerEventKind::Down {
        button,
        click_count: 1,
    };
    viewer.pointer(down, at, NONE);
    viewer.pointer(
        PointerEventKind::Up {
            button,
            click_count: 1,
        },
        at,
        NONE,
    );
}

#[test]
fn press_and_field_drive_the_tool_options() {
    let canvas = published(&connected(
        document([
            sticky("a", Rect::new(100.0, 100.0, 200.0, 200.0), "from"),
            sticky("b", Rect::new(700.0, 100.0, 200.0, 200.0), "to"),
        ]),
        "e1",
        "a",
        "b",
    ));
    let mut live = live_on(&canvas, Access::Edit, true);
    let start = live.viewer.app().document().clone();

    // The shape tool's options list the kinds; picking one makes the next
    // shape that kind.
    assert!(live.viewer.press("tool.shape"));
    let model = live.viewer.chrome_model();
    assert!(model["dock"].is_null(), "the options stand in for the dock");
    let Some(ellipse) = ids(&model["tool_options"])
        .into_iter()
        .find(|id| id.starts_with("shape.kind.") && id.ends_with("ellipse"))
    else {
        panic!("no ellipse among {:?}", ids(&model["tool_options"]));
    };
    assert!(live.viewer.press(&ellipse));
    let from = screen(&live.viewer, (300.0, 500.0));
    drag(&mut live.viewer, from, from + Vec2::new(120.0, 80.0));
    let made = (live.viewer.app().document().entities()).find(
        |entity| matches!(&entity.kind, Kind::Shape(shape) if shape.shape == ShapeKind::Ellipse),
    );
    assert!(made.is_some(), "the drag made an ellipse");

    // An edge's label is a field of its dock.
    assert!(
        live.viewer
            .run_command("edit.select", &json!({ "edges": ["e1"] }))
    );
    assert!(ids(&live.viewer.chrome_model()["dock"]).contains("edge.label"));
    live.viewer.submit_field("edge.label", "ships");
    let label = |live: &crate::edit::Live| {
        let document = live.viewer.app().document();
        document
            .edge(&EdgeId::new("e1"))
            .and_then(|edge| edge.label.clone())
    };
    assert_eq!(label(&live).as_deref(), Some("ships"));
    live.shuttle();
    live.assert_converged();

    for _ in 0..4 {
        key(&mut live.viewer, "KeyZ", "z", CMD);
    }
    live.shuttle();
    assert!(same(live.viewer.app().document(), &start), "undone");
    live.assert_converged();
}

#[test]
fn each_link_is_offered_only_what_it_may_do() {
    let rows = [
        ("view", Access::View, false, Policy::View),
        ("comment", Access::Comment, true, Policy::Comment),
        (
            "edit, room not answered",
            Access::Edit,
            false,
            Policy::Comment,
        ),
        ("edit, live", Access::Edit, true, Policy::Edit),
    ];
    for (link, access, connect, policy) in rows {
        let mut live = live(access, connect);
        assert_eq!(live.viewer.policy(), policy, "{link}");
        let edits = policy == Policy::Edit;
        let model = live.viewer.chrome_model();
        let tools = ids(&model["toolbar"]);
        let looking: BTreeSet<String> = match policy {
            Policy::View => ["tool.select"].map(String::from).into(),
            Policy::Comment | Policy::Edit => {
                ["tool.comment", "tool.select"].map(String::from).into()
            }
        };
        if edits {
            assert!(
                tools.is_superset(&looking) && tools.contains("tool.shape"),
                "{link}"
            );
        } else {
            assert_eq!(tools, looking, "{link}: the tools");
        }
        assert!(
            !tools.contains("tool.page"),
            "{link}: a browser hosts no page"
        );
        assert_eq!(
            live.viewer.press("tool.shape"),
            edits,
            "{link}: the shape tool"
        );
        assert_eq!(
            live.viewer.run_command("edit.select-all", &Value::Null),
            edits,
            "{link}: select all"
        );
        assert!(
            live.viewer.run_command("view.zoom-in", &Value::Null),
            "{link}"
        );
        assert!(live.viewer.press("tool.select"), "{link}");

        // A right press on the sticky opens its menu where the link edits.
        let on_sticky = screen(&live.viewer, (800.0, 200.0));
        right_press(&mut live.viewer, on_sticky);
        let menu = &live.viewer.chrome_model()["menu"];
        assert_eq!(!menu.is_null(), edits, "{link}: the context menu");
        assert!(
            !ids(menu).contains("menu.cut"),
            "{link}: no cut without a clipboard"
        );
        assert!(!live.viewer.press("menu.cut"), "{link}");
        assert_eq!(live.viewer.press("menu.delete"), edits, "{link}");
        let gone = live.viewer.app().document().entity(&"s1".into()).is_none();
        assert_eq!(gone, edits, "{link}: the menu deletes");
        if edits {
            key(&mut live.viewer, "KeyZ", "z", CMD);
            live.shuttle();
            live.assert_converged();
            assert!(live.viewer.app().document().entity(&"s1".into()).is_some());
        }
    }
}

#[test]
fn an_edit_link_resolves_and_deletes_the_servers_comments_there() {
    let mut live = live(Access::Edit, true);
    let start = live.room.document.clone();
    live.viewer.set_comments(vec![
        remote_comment("c1", (600.0, 600.0), "tighten"),
        remote_comment("c2", (640.0, 600.0), "and this"),
    ]);
    assert!(
        live.viewer
            .run_command("comment.resolve", &json!({ "id": "c1" }))
    );
    assert!(
        live.viewer
            .run_command("comment.delete", &json!({ "id": "c2" }))
    );
    let changes = live.viewer.take_guest_changes();
    assert_eq!(
        changes,
        [
            GuestChange::Status {
                id: "c1".to_owned(),
                status: specular_doc::AnnotationStatus::Resolved,
            },
            GuestChange::Deleted {
                id: "c2".to_owned(),
            },
        ]
    );
    live.shuttle();
    assert!(
        same(&live.room.document, &start),
        "the server's comments stay out of the room"
    );
}

#[test]
fn zoom_to_fit_keeps_the_canvas_clear_of_the_floating_palette() {
    let live = live(Access::Edit, true);
    let camera = live.viewer.app().session().camera;
    // The ribbon floats 8 px in, 38 px tall; the dock as far from the top.
    let clear = 8.0 + 38.0;
    for entity in live.viewer.app().document().entities() {
        let rect = entity.rect;
        let top = camera.world_to_screen(Vec2::new(rect.x as f32, rect.y as f32));
        let bottom = camera.world_to_screen(Vec2::new(
            (rect.x + rect.width) as f32,
            (rect.y + rect.height) as f32,
        ));
        assert!(
            top.y >= clear && bottom.y <= 800.0 - clear,
            "{} is under the palette",
            entity.id.as_str()
        );
    }
}
