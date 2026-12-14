//! A canvas renamed in its own row of the sidebar mod, as the app's own
//! sidebar does: a double click asks the app to begin, the row then holds
//! the app's name field in place of its label, and the label is back once
//! the field closes, with the new name when one was kept.

use gpui::{Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, TestAppContext};
use serde_json::json;
use specular_core::Modifiers as Keys;
use specular_interact::{
    Action, CanvasAction, CanvasId, Effect, Event, Project, SidebarAction, control_named,
};
use specular_testkit::TestApp;

use crate::sidebar::app_with_projects;
use crate::support::{Loaded, grid};

const SIZE: (f32, f32) = (256.0, 600.0);
const FIELD: &str = "sidebar.canvas.2.name";

/// Double clicks at each of `points` in turn until the host has been asked
/// to run `wanted`. Returns every command it was asked to run.
fn double_click_until(loaded: &mut Loaded, wanted: &str) -> Vec<String> {
    for at in grid((256, 600), 4) {
        for clicks in [1, 2] {
            let (button, modifiers) = (MouseButton::Left, Modifiers::default());
            loaded.vcx.simulate_event(MouseDownEvent {
                button,
                position: at,
                modifiers,
                click_count: clicks,
                first_mouse: false,
            });
            loaded.vcx.simulate_event(MouseUpEvent {
                button,
                position: at,
                modifiers,
                click_count: clicks,
            });
        }
        loaded.vcx.run_until_parked();
        if loaded.runs().iter().any(|run| run == wanted) {
            break;
        }
    }
    loaded.runs()
}

/// The two projects of [`app_with_projects`], with the canvas the space
/// opened as the start the ending undo check compares with: a rename is
/// no edit of it.
fn projects() -> TestApp {
    let mut app = app_with_projects();
    let opened = app.document().clone();
    app.open(opened);
    app.take_effects();
    app
}

fn begin(app: &mut TestApp) {
    let canvas = Some(CanvasId::new("c2"));
    app.act(Action::Canvas(CanvasAction::BeginRename(canvas)));
}

/// A double click on a canvas's row asks the app to begin typing its name
/// in the row, and opens no dialog.
#[gpui::test]
fn a_double_click_on_a_canvas_begins_its_rename_in_the_row(cx: &mut TestAppContext) {
    let app = app_with_projects();
    let mut loaded = Loaded::new(&app, "sidebar", json!({}), SIZE, cx);
    let wanted = r#"canvas.begin-rename {"canvas":"c2"}"#;
    let runs = double_click_until(&mut loaded, wanted);
    assert!(runs.iter().any(|run| run == wanted), "{runs:?}");
    assert!(
        !runs.iter().any(|run| run.starts_with("overlay.open")),
        "no prompt: {runs:?}"
    );
}

/// While a canvas's name is typed its row holds the app's name field, not
/// its label; once the field closes the label is back, with the kept name
/// after Return and the old one after Escape.
#[gpui::test]
fn the_row_holds_the_name_field_until_it_closes(cx: &mut TestAppContext) {
    let mut app = projects();
    let mut loaded = Loaded::new(&app, "sidebar", json!({}), SIZE, cx);
    let at_rest = loaded.tree();
    assert!(!at_rest.contains(FIELD), "{at_rest}");

    // Escape: the field closes and nothing is asked for.
    begin(&mut app);
    assert_eq!(app.editing_text(), "Two", "the name is being typed");
    loaded.step(&app);
    let typing = loaded.tree();
    assert!(typing.contains(FIELD), "the row holds the field: {typing}");
    assert!(!typing.contains("\"Two\""), "and not its label: {typing}");
    app.send(Event::FieldClosed(FIELD.to_owned().into()));
    loaded.step(&app);
    let cancelled = loaded.tree();
    assert!(!cancelled.contains(FIELD), "{cancelled}");
    assert!(cancelled.contains("\"Two\""), "the old name: {cancelled}");

    // Return: the field closes and its text is sent as the rename.
    begin(&mut app);
    assert_eq!(app.editing_text(), "Two", "the name is being typed");
    loaded.step(&app);
    let typing = loaded.tree();
    assert!(typing.contains(FIELD), "the row holds the field: {typing}");
    app.send(Event::FieldClosed(FIELD.to_owned().into()));
    app.act(Action::Canvas(CanvasAction::Rename {
        canvas: Some(CanvasId::new("c2")),
        name: "Plans".to_owned(),
    }));
    loaded.step(&app);
    let kept = loaded.tree();
    assert!(!kept.contains(FIELD), "{kept}");
    assert!(kept.contains("\"Plans\""), "the new name: {kept}");
    app.assert_undo_returns_to_start();
}

/// A way to begin a rename.
type Route = fn(&mut TestApp);

/// Every route to a rename is the one rename: the row's name field pressed
/// by its name (`control.press`), as Rename and a double click begin it,
/// opens the section the row is folded away in, begins the edit, and asks
/// the window to give the row's field the keys.
#[gpui::test]
fn the_name_field_pressed_by_name_is_the_same_rename(cx: &mut TestAppContext) {
    let routes: [(&str, Route); 2] = [
        ("canvas.begin-rename", begin),
        ("control.press", |app| {
            let field = control_named(app.app(), FIELD).expect("the name field is a control");
            app.send(Event::Control(field, Keys::default()));
        }),
    ];
    for (route, rename) in routes {
        let mut app = projects();
        let project = Project::folder("/work/site").id;
        app.act(Action::Sidebar(SidebarAction::Project(project)));
        app.take_effects();
        rename(&mut app);
        let asked = app.take_effects();
        assert!(
            asked
                .iter()
                .any(|effect| matches!(effect, Effect::EditField(id) if id.as_str() == FIELD)),
            "{route}: the window is asked for the field: {asked:?}"
        );
        assert_eq!(
            app.editing_text(),
            "Two",
            "{route}: the name is being typed"
        );
        let mut loaded = Loaded::new(&app, "sidebar", json!({}), SIZE, cx);
        let drawn = loaded.tree();
        assert!(
            drawn.contains(FIELD),
            "{route}: the row, unfolded, holds the field: {drawn}"
        );
        app.assert_undo_returns_to_start();
    }
}
