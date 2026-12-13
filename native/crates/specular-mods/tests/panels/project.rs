//! The `project` mod: the card a project's head opens beside the sidebar,
//! with every control the model lists for the project.

use gpui::TestAppContext;
use serde_json::{Value, json};
use specular_interact::{run_named, state};

use crate::sidebar::{app_with_projects, shows};
use crate::support::{Loaded, grid};

/// Every control id the model lists for a project's card: Show in Finder,
/// Close project, the git choice and each bound site's buttons.
fn card_ids(section: &Value) -> Vec<String> {
    let text = |value: &Value| value.as_str().map(str::to_owned);
    let mut ids: Vec<String> = Vec::new();
    ids.extend(text(&section["reveal"]));
    ids.extend(text(&section["close"]));
    ids.extend(text(&section["git"]["commit"]));
    ids.extend(text(&section["git"]["ignore"]));
    for origin in section["origins"].as_array().into_iter().flatten() {
        ids.extend(text(&origin["auto"]));
        ids.extend(text(&origin["remove"]));
    }
    ids
}

/// The project card shows every control the model lists for it, opened
/// by the project's `details` id as by a right press on its head, and a
/// press on one of its buttons reaches the host.
#[gpui::test]
fn the_project_card_shows_every_control_the_model_lists_and_presses_them(cx: &mut TestAppContext) {
    let mut app = app_with_projects();
    let sidebar = state(app.app())["panels/sidebar"].clone();
    let section = &sidebar["sections"][0];
    let project = section["project"].as_str().unwrap_or_default();
    let listed = card_ids(section);
    for id in [
        "sidebar.project.1.reveal",
        "sidebar.project.1.close",
        "sidebar.project.1.git.commit",
        "sidebar.project.1.git.ignore",
        "sidebar.project.1.origin.1.auto",
        "sidebar.project.1.origin.1.remove",
    ] {
        assert!(listed.contains(&id.to_owned()), "`{id}` in {listed:?}");
    }

    let details = json!({ "id": "sidebar.project.1.details" });
    let opened = run_named(app.app(), "control.press", &details).expect("a named control");
    app.send(opened.into_event().expect("the app's"));
    let overlays = state(app.app())["overlays"].clone();
    assert_eq!(overlays[0]["mod"], "project", "{overlays}");
    assert_eq!(overlays[0]["kind"], "popup", "{overlays}");
    assert_eq!(overlays[0]["props"]["project"], project, "{overlays}");

    let props = json!({ "project": project, "overlay": "project" });
    let card = (300, 260);
    let size = (card.0 as f32, card.1 as f32);
    let tree = Loaded::new(&app, "project", props.clone(), size, cx).tree();
    for id in listed
        .iter()
        .map(String::as_str)
        .chain(["sidebar.project.1.bind"])
    {
        assert!(shows(&tree, id), "`{id}`:\n{tree}");
    }
    assert!(tree.contains("site"), "the project's name: {tree}");
    let press = |id: &str| format!(r#"control.press {{"id":"sidebar.project.1.{id}"}}"#);
    for (id, wanted) in [
        ("reveal", press("reveal")),
        ("git.commit", press("git.commit")),
        ("origin.1.remove", press("origin.1.remove")),
        ("bind", r#""command":"project.bind""#.to_owned()),
    ] {
        let mut loaded = Loaded::new(&app, "project", props.clone(), size, cx);
        let runs = loaded.click_until_run(grid(card, 4), |run| run.contains(wanted.as_str()));
        assert!(
            runs.iter().any(|run| run.contains(wanted.as_str())),
            "{id}: {runs:?}"
        );
    }
}
