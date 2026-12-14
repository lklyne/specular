//! The sidebar mod against `panels/sidebar`: the projects, their canvases
//! and the cards they ask for, and the title row: the sidebar's own toggle, the
//! palette and Open project.

use gpui::TestAppContext;
use serde_json::{Value, json};
use specular_core::Camera;
use specular_doc::{Document, Rect};
use specular_interact::{
    Action, Caller, CanvasId, Event, OpenedCanvas, OpenedSpace, Project, ProjectAction, Run,
    SidebarAction, SidebarSection, run_named_by, state,
};
use specular_testkit::{TestApp, document, page, sticky};

use crate::support::{Fixture, Loaded, grid, timed_load};

const SIZE: (f32, f32) = (256.0, 600.0);

fn canvas(id: &str, name: &str, document: Document) -> OpenedCanvas {
    OpenedCanvas {
        id: CanvasId::new(id),
        name: name.to_owned(),
        file: format!("{name}.canvas"),
        document,
        camera: Camera::default(),
        tabs: Vec::new(),
    }
}

/// Two projects: a repo with two canvases and a site bound to it, and a
/// plain folder with one. The sidebar is open and holds
/// the window's top, so its own toggle is on it.
pub(crate) fn app_with_projects() -> TestApp {
    let repo = Project {
        repo: true,
        branch: Some("main".to_owned()),
        canvases: "/work/site/.specular".to_owned(),
        ..Project::folder("/work/site")
    };
    let id = repo.id.clone();
    let home = document([
        page("p1", Rect::new(100.0, 100.0, 400.0, 300.0)),
        sticky("n1", Rect::new(600.0, 100.0, 200.0, 200.0), "hi"),
    ]);
    let mut app = TestApp::empty();
    app.send(Event::SpaceOpened(Box::new(OpenedSpace {
        project: Some(repo),
        canvases: vec![
            canvas("c1", "Home", home),
            canvas("c2", "Two", Document::default()),
        ],
        active: None,
    })));
    app.send(Event::ProjectOpened(Box::new(OpenedSpace {
        project: Some(Project::folder("/work/notes")),
        canvases: vec![canvas("c3", "Ideas", Document::default())],
        active: None,
    })));
    app.send(Event::ShellChrome);
    app.send(Event::ChatPanel(true));
    app.act(Action::Sidebar(SidebarAction::Toggle));
    app.act(Action::Project(ProjectAction::Bind {
        project: id,
        origin: "http://localhost:3000".to_owned(),
    }));
    app.take_effects();
    app
}

/// Canvases in no folder: one Canvases section.
fn app_without_a_project() -> TestApp {
    let mut app = TestApp::with_pages(2);
    app.send(Event::ShellChrome);
    app.act(Action::Sidebar(SidebarAction::Toggle));
    app
}

/// Every control id the sidebar's model lists for the mod: each project's
/// head and its +, and its canvases; the Canvases head and its rows for
/// canvases in no folder; Open project, and the sidebar's own toggle while it
/// holds the top. The Notes and Pages sections are their section mods',
/// and a project's card controls are the `project` mod's (`project.rs`).
/// A project's `details` id is not drawn, as the native sidebar does not
/// draw it: pressed by name it opens the project's card, which resting the
/// pointer on the head or a right press opens in the mod.
fn listed_ids(sidebar: &Value) -> Vec<String> {
    let text = |value: &Value| value.as_str().map(str::to_owned);
    let mut ids: Vec<String> = Vec::new();
    for section in sidebar["sections"].as_array().into_iter().flatten() {
        match section["kind"].as_str() {
            Some("notes" | "pages") => continue,
            Some("project") => {
                ids.extend(
                    ["id", "add"]
                        .map(|key| text(&section[key]))
                        .into_iter()
                        .flatten(),
                );
            }
            _ => ids.extend(text(&section["id"])),
        }
        for row in section["rows"].as_array().into_iter().flatten() {
            ids.extend(text(&row["id"]));
        }
    }
    ids.extend(text(&sidebar["open"]));
    ids.extend(text(&sidebar["title"]["id"]));
    ids
}

pub(crate) fn shows(tree: &str, id: &str) -> bool {
    tree.contains(&format!("Button \"{id}\""))
}

/// The control marks in the tree, by which a scripted window clicks a
/// control.
fn marks(tree: &str) -> impl Iterator<Item = &str> {
    const MARK: &str = r#"("control", Str(""#;
    tree.match_indices(MARK).filter_map(|(at, _)| {
        let rest = &tree[at + MARK.len()..];
        rest.find("\"))").map(|end| &rest[..end])
    })
}

/// The control marks inside `id`'s button, leaving out the buttons of the
/// other `listed` controls inside it: a project's head holds its +.
fn marks_in<'t>(tree: &'t str, id: &str, listed: &[String]) -> Vec<&'t str> {
    let depth = |line: &str| line.len() - line.trim_start().len();
    let opens = |line: &str, id: &str| line.trim_start().starts_with(&format!("Button \"{id}\""));
    let mut lines = tree.lines().skip_while(|line| !opens(line, id));
    let Some(head) = lines.next() else {
        return Vec::new();
    };
    let mut inner = None;
    let mut found = Vec::new();
    for line in lines.take_while(|line| depth(line) > depth(head)) {
        if inner.is_some_and(|at| depth(line) > at) {
            continue;
        }
        inner = (listed.iter())
            .any(|other| other != id && opens(line, other))
            .then(|| depth(line));
        if inner.is_none() {
            found.extend(marks(line));
        }
    }
    found
}

#[gpui::test]
fn the_sidebar_shows_every_control_the_model_lists_but_those_hidden(cx: &mut TestAppContext) {
    let fixtures: [(&str, Fixture, &[&str]); 2] = [
        (
            "two projects",
            app_with_projects,
            &[
                "sidebar.project.1",
                "sidebar.project.1.add",
                "sidebar.canvas.1",
                "sidebar.canvas.2",
                "sidebar.project.2",
                "sidebar.canvas.3",
                "sidebar.open",
                "sidebar.toggle",
            ],
        ),
        (
            "no project",
            app_without_a_project,
            &["sidebar.head.canvases", "sidebar.canvas.1", "sidebar.open"],
        ),
    ];
    for (name, app, expected) in fixtures {
        let app = app();
        let listed = listed_ids(&state(app.app())["panels/sidebar"]);
        for id in expected {
            assert!(
                listed.contains(&(*id).to_owned()),
                "{name}: `{id}` in {listed:?}"
            );
        }
        // The mod hides a row, a whole section by its head, or Open project.
        for hidden in [
            &[][..],
            &["sidebar.canvas.1", "sidebar.open"],
            &["sidebar.project.2", "sidebar.head.canvases"],
        ] {
            let tree = Loaded::new(&app, "sidebar", json!({ "hidden": hidden }), SIZE, cx).tree();
            let add = name == "no project" && !hidden.contains(&"sidebar.head.canvases");
            let mut controls = listed.clone();
            controls.push("sidebar.add".to_owned());
            for id in &controls {
                let hide = if id == "sidebar.add" {
                    !add
                } else {
                    hidden.contains(&id.as_str())
                        || section_of(&app, id).is_some_and(|head| hidden.contains(&head.as_str()))
                };
                // Each control's own button holds its mark and no other's,
                // and the mark is nowhere else.
                let (own, everywhere) = if hide {
                    (Vec::new(), 0)
                } else {
                    (vec![id.as_str()], 1)
                };
                assert_eq!(
                    (
                        shows(&tree, id),
                        marks_in(&tree, id, &controls),
                        marks(&tree).filter(|mark| mark == id).count()
                    ),
                    (!hide, own, everywhere),
                    "{name}: `{id}` with {hidden:?} hidden:\n{tree}"
                );
            }
        }
    }
}

/// The id of the section `id` is a row or a control of.
fn section_of(app: &TestApp, id: &str) -> Option<String> {
    let sidebar = &state(app.app())["panels/sidebar"];
    (sidebar["sections"].as_array().into_iter().flatten())
        .find(|section| {
            (section["rows"].as_array().into_iter().flatten()).any(|row| row["id"] == id)
                || section["id"]
                    .as_str()
                    .is_some_and(|head| id.starts_with(&format!("{head}.")))
        })
        .and_then(|section| section["id"].as_str().map(str::to_owned))
}

#[gpui::test]
fn a_click_on_a_row_or_a_button_presses_it_through_the_host(cx: &mut TestAppContext) {
    let app = app_with_projects();
    for id in [
        "sidebar.canvas.2",
        "sidebar.canvas.3",
        "sidebar.project.2",
        "sidebar.open",
        "sidebar.toggle",
    ] {
        let mut loaded = Loaded::new(&app, "sidebar", json!({}), SIZE, cx);
        let wanted = format!(r#"control.press {{"id":"{id}"}}"#);
        let runs = loaded.click_until(grid((256, 600), 4), &wanted);
        assert!(runs.contains(&wanted), "{id}: {runs:?}");
    }
    let mut loaded = Loaded::new(&app, "sidebar", json!({}), SIZE, cx);
    let palette = |run: &str| run.starts_with("app.command-palette");
    let runs = loaded.click_until_run(grid((256, 600), 4), palette);
    assert!(runs.iter().any(|run| palette(run)), "the palette: {runs:?}");
}

/// In a project layout the Canvases head folds nothing: folded through the
/// model (`sidebar.head.canvases`), each project's rows are still drawn,
/// and the press a row's click sends, which comes from the mod, reaches
/// the models and switches the canvas.
#[gpui::test]
fn a_row_still_switches_after_the_canvases_head_folds(cx: &mut TestAppContext) {
    let mut app = app_with_projects();
    app.act(Action::Sidebar(SidebarAction::Section(
        SidebarSection::Canvases,
    )));
    let mut loaded = Loaded::new(&app, "sidebar", json!({}), SIZE, cx);
    let wanted = r#"control.press {"id":"sidebar.canvas.2"}"#;
    let runs = loaded.click_until(grid((256, 600), 4), wanted);
    assert!(runs.iter().any(|run| run == wanted), "{runs:?}");
    let press = json!({ "id": "sidebar.canvas.2" });
    let run = run_named_by(app.app(), "control.press", &press, Caller::Mod);
    let Ok(Run::Action(action)) = run else {
        panic!("the row's press from the mod: {run:?}");
    };
    app.act(action);
    let row = &state(app.app())["panels/sidebar"]["sections"][0]["rows"][1];
    assert_eq!(
        (&row["id"], &row["active"]),
        (&json!("sidebar.canvas.2"), &json!(true))
    );
    assert!(!app.app().can_undo(), "a fold and a switch are no edit");
    app.assert_undo_returns_to_start();
}

#[gpui::test]
fn a_right_press_opens_a_canvas_menu_or_a_project_card_through_the_host(cx: &mut TestAppContext) {
    let app = app_with_projects();
    let sidebar = state(app.app())["panels/sidebar"].clone();
    let project = sidebar["sections"][0]["project"]
        .as_str()
        .unwrap_or_default();
    let rows: [(&str, Vec<String>); 3] = [
        (
            "canvas c2",
            vec![
                "menu.open {".into(),
                r#""target":"canvas""#.into(),
                r#""id":"c2""#.into(),
            ],
        ),
        (
            "canvas c3",
            vec!["menu.open {".into(), r#""id":"c3""#.into()],
        ),
        (
            "project",
            vec![
                "overlay.open {".into(),
                r#""mod":"project""#.into(),
                r#""kind":"popup""#.into(),
                format!(r#""project":"{project}""#),
            ],
        ),
    ];
    for (name, parts) in rows {
        let mut loaded = Loaded::new(&app, "sidebar", json!({}), SIZE, cx);
        let wanted = |run: &str| {
            parts.iter().all(|part| run.contains(part.as_str())) && run.contains(r#""at":["#)
        };
        let runs = loaded.right_press_until_run(grid((256, 600), 4), wanted);
        assert!(runs.iter().any(|run| wanted(run)), "{name}: {runs:?}");
    }
}

/// Resting the pointer on a project's head asks for its card as a hover
/// card beside the head, and leaving the head says so.
#[gpui::test]
fn the_pointer_on_a_project_head_asks_for_its_hover_card(cx: &mut TestAppContext) {
    let app = app_with_projects();
    let sidebar = state(app.app())["panels/sidebar"].clone();
    let project = sidebar["sections"][0]["project"]
        .as_str()
        .unwrap_or_default();
    let mut loaded = Loaded::new(&app, "sidebar", json!({}), SIZE, cx);
    let asks = |run: &str| {
        run.starts_with("overlay.hover {")
            && run.contains(r#""mod":"project""#)
            && run.contains(&format!(r#""project":"{project}""#))
            && run.contains(r#""at":["#)
    };
    let runs = loaded.move_until_run(grid((256, 600), 4), asks);
    assert!(runs.iter().any(|run| asks(run)), "{runs:?}");
    let runs = loaded.move_until_run(grid((256, 600), 4), |run| {
        run.starts_with("overlay.unhover")
    });
    assert!(
        runs.iter().any(|run| run.starts_with("overlay.unhover")),
        "{runs:?}"
    );
}

#[gpui::test]
fn the_sidebar_renders_on_change_only_and_inside_a_frame(cx: &mut TestAppContext) {
    let mut app = app_with_projects();
    let mut loaded = timed_load(&app, "sidebar", json!({}), SIZE, cx);
    assert_eq!(
        loaded.reads("sidebar"),
        ["keys", "look", "mods/sidebar/props", "panels/sidebar"]
    );
    assert_eq!(loaded.idle_renders(), 0, "no script render while idle");
    assert_eq!(
        loaded.hover_renders(crate::support::along(19.0, (2, 256), 2)),
        0,
        "the pointer along the title row recolours its toggle with no script render"
    );
    loaded.assert_camera_moves_nothing(&mut app);
    crate::support::assert_renders_inside_a_frame(
        &mut loaded,
        &mut app,
        "sidebar",
        300,
        |app, i| {
            // A selection marks a row of the Notes or Pages section, which is
            // in the key the mod reads.
            app.select(&[if i % 2 == 0 { "n1" } else { "p1" }]);
        },
    );
}

/// The active row's rim is half the divider and a row at rest is `text` at
/// its own alpha, whichever hex form the look writes them in. A drawn
/// colour takes no `#rgba`, so `text` (drawn as is on the active row) has
/// the other three.
#[gpui::test]
fn the_row_colours_take_every_hex_form(cx: &mut TestAppContext) {
    let app = app_with_projects();
    for (divider, rim, text) in [
        ("#abc", "#aabbcc80", "#abc"),
        ("#abc8", "#aabbcc44", "#abc"),
        ("#aabbcc", "#aabbcc80", "#aabbcc"),
        ("#aabbcc88", "#aabbcc44", "#aabbcc88"),
    ] {
        let mut loaded = Loaded::new(&app, "sidebar", json!({}), SIZE, cx);
        let mut look = state(app.app())["look"].clone();
        look["colors"] = json!({ "divider": divider, "text": text });
        loaded.hosting.revisions.borrow_mut().publish("look", look);
        let (panel, hosting) = (&loaded.panel, &loaded.hosting);
        loaded
            .vcx
            .update(|_, cx| panel.refresh_if_stale(hosting, cx));
        let tree = loaded.tree();
        assert!(tree.contains(rim), "{divider}: no `{rim}` rim in\n{tree}");
        let rest = "#aabbccc8";
        assert!(tree.contains(rest), "{text}: no `{rest}` row in\n{tree}");
    }
}
