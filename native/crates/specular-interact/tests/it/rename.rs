//! A canvas renamed in its sidebar row. Every route is the one rename: it
//! reveals the row wherever it is folded away, or changes nothing when no
//! sidebar can show it, and the field a shell is asked to give the keys
//! is the canvas's, for as long as the edit is that canvas's.

#![expect(
    clippy::panic,
    clippy::expect_used,
    reason = "a test fails by panicking"
)]

use serde_json::{Value, json};
use specular_core::Camera;
use specular_doc::Document;
use specular_interact::{
    Action, ApiCall, ApiRun, CanvasAction, CanvasId, ControlId, Effect, Event, Key, OpenedCanvas,
    OpenedSpace, Project, SidebarAction, SidebarSection, control_named, renaming_field, run_named,
    sidebar,
};
use specular_testkit::TestApp;

fn canvas(id: &str, name: &str) -> OpenedCanvas {
    OpenedCanvas {
        id: CanvasId::new(id),
        name: name.to_owned(),
        file: format!("{name}.canvas"),
        document: Document::default(),
        camera: Camera::default(),
        tabs: Vec::new(),
    }
}

fn project(path: &str, canvases: Vec<OpenedCanvas>) -> Box<OpenedSpace> {
    Box::new(OpenedSpace {
        project: Some(Project::folder(path)),
        canvases,
        active: None,
    })
}

/// Two projects under a shell that draws the chrome: `/work/site` with
/// Home and Two, `/work/notes` with Ideas. The sidebar is hidden.
fn two_projects() -> TestApp {
    let mut app = TestApp::empty();
    app.send(Event::SpaceOpened(project(
        "/work/site",
        vec![canvas("c1", "Home"), canvas("c2", "Two")],
    )));
    app.send(Event::ProjectOpened(project(
        "/work/notes",
        vec![canvas("c3", "Ideas")],
    )));
    app.send(Event::ShellChrome);
    app.take_effects();
    app
}

fn run(app: &mut TestApp, name: &str, args: &Value) {
    let run = run_named(app.app(), name, args).unwrap_or_else(|error| panic!("{name}: {error}"));
    app.send(run.into_event().expect("the app's own"));
}

fn begin(app: &mut TestApp, id: &str) {
    let canvas = Some(CanvasId::new(id));
    app.act(Action::Canvas(CanvasAction::BeginRename(canvas)));
}

/// The fields the shell was asked to give the keys since last asked.
fn asked(app: &mut TestApp) -> Vec<ControlId> {
    (app.take_effects().into_iter())
        .filter_map(|effect| match effect {
            Effect::EditField(id) => Some(id),
            _ => None,
        })
        .collect()
}

/// A way to begin renaming Two.
type Route = fn(&mut TestApp);

/// With the Canvases head and the row's project folded, every route
/// unfolds both (the app's own sidebar folds every canvas under the head
/// while section mods are drawn, a mod's under the project) and asks for
/// Two's field; a rename from the menu bar shows a hidden sidebar first.
#[test]
fn every_route_reveals_the_row_under_a_folded_head_and_project() {
    let field = ControlId::new("sidebar.canvas.2.name");
    let routes: [(&str, Route); 4] = [
        ("begin-rename", |app| begin(app, "c2")),
        ("sidebar hidden", |app| {
            app.act(Action::Sidebar(SidebarAction::Toggle));
            begin(app, "c2");
        }),
        ("name field", |app| {
            let field = control_named(app.app(), "sidebar.canvas.2.name").expect("named");
            app.send(Event::Control(field, specular_core::Modifiers::default()));
        }),
        ("menu", |app| {
            let at = json!({ "target": "canvas", "id": "c2", "at": [40, 120] });
            run(app, "menu.open", &at);
            run(
                app,
                "control.press",
                &json!({ "id": "sidebar.canvas.2.menu.rename" }),
            );
        }),
    ];
    for (route, rename) in routes {
        let mut app = two_projects();
        let site = Project::folder("/work/site").id;
        app.act(Action::Sidebar(SidebarAction::Toggle));
        app.act(Action::Sidebar(SidebarAction::Section(
            SidebarSection::Canvases,
        )));
        app.act(Action::Sidebar(SidebarAction::Project(site.clone())));
        app.take_effects();
        rename(&mut app);
        let model = sidebar(app.app());
        assert!(model.visible, "{route}: the sidebar is shown");
        assert!(!model.canvases_head.folded, "{route}: the head unfolds");
        let unfolded = (model.projects.iter()).all(|project| project.id != site || !project.folded);
        assert!(unfolded, "{route}: the project unfolds");
        assert_eq!(asked(&mut app), std::slice::from_ref(&field), "{route}");
        assert_eq!(renaming_field(app.app()), Some(field.clone()), "{route}");
        assert_eq!(app.editing_text(), "Two", "{route}");
        app.assert_undo_returns_to_start();
    }
}

/// With the sidebar's region hidden by the layout no view can show the
/// row: the rename changes nothing and asks for no field.
#[test]
fn a_rename_no_sidebar_can_show_is_refused() {
    let mut app = two_projects();
    run(&mut app, "ui.hide", &json!({ "id": "sidebar" }));
    app.take_effects();
    let before = app.session().sidebar.clone();
    begin(&mut app, "c2");
    assert_eq!(asked(&mut app), Vec::<ControlId>::new());
    assert_eq!(renaming_field(app.app()), None);
    assert!(app.app().text_edit().is_none());
    assert_eq!(app.session().sidebar, before);
    app.assert_undo_returns_to_start();
}

/// An edit that ends before the shell drew the field (Escape on the
/// canvas, or the field closed) leaves no request behind to take the keys
/// later.
#[test]
fn an_ended_rename_leaves_no_field_to_focus() {
    let ends: [(&str, Route); 2] = [
        ("escape", |app| {
            app.key(Key::Escape);
        }),
        ("closed", |app| {
            app.send(Event::FieldClosed(ControlId::new("sidebar.canvas.2.name")));
        }),
    ];
    for (end, ended) in ends {
        let mut app = two_projects();
        begin(&mut app, "c2");
        assert!(renaming_field(app.app()).is_some(), "{end}");
        ended(&mut app);
        assert_eq!(renaming_field(app.app()), None, "{end}");
        assert!(app.app().text_edit().is_none(), "{end}");
        app.assert_undo_returns_to_start();
    }
}

/// The rows move between the request and the draw: an agent adds a
/// canvas to the project before the one renamed, so the place the edit
/// began on now holds the new canvas, whose field is not the one asked for.
#[test]
fn a_rename_never_reaches_the_canvas_that_took_its_rows_place() {
    let mut app = two_projects();
    begin(&mut app, "c3");
    assert_eq!(
        renaming_field(app.app()),
        Some(ControlId::new("sidebar.canvas.3.name"))
    );
    app.send(Event::Api(ApiCall {
        ticket: 1,
        canvas: None,
        thread: None,
        run: ApiRun::NewCanvas {
            name: "Later".to_owned(),
            project: Some("/work/site".to_owned()),
        },
    }));
    let model = sidebar(app.app());
    let names: Vec<&str> = (model.canvases.iter())
        .map(|row| row.label.as_str())
        .collect();
    assert_eq!(
        names,
        ["Home", "Two", "Later", "Ideas"],
        "Later is in the third row"
    );
    let edited = app.app().text_edit().map(|edit| edit.entity().as_str());
    assert_eq!(edited, Some("sidebar.canvas.3.name"), "the edit's place");
    assert_eq!(
        renaming_field(app.app()),
        None,
        "Later's field is not asked for"
    );
    // A shell already typing in that field ends it as Escape does.
    app.send(Event::FieldClosed(ControlId::new("sidebar.canvas.3.name")));
    assert!(app.app().text_edit().is_none(), "the edit ended");
    let names: Vec<String> = (sidebar(app.app()).canvases.iter())
        .map(|row| row.label.clone())
        .collect();
    assert_eq!(names, ["Home", "Two", "Later", "Ideas"], "no name changed");
    app.assert_undo_returns_to_start();
}
