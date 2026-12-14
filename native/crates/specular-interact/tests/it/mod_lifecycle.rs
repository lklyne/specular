//! A mod's life as the shell reports it to the app: its manifest read
//! again unchanged, its command replaced by a reload, its folder removed
//! while it runs, turned off twice, and the reset key back to the shipped
//! layout from one whose sidebar names a broken mod. Each name is
//! registered once or not at all, and undo returns to the start.

#![expect(clippy::expect_used, reason = "a test fails by panicking")]

use std::path::Path;

use serde_json::json;
use specular_core::Modifiers;
use specular_interact::mods::{InstalledMod, ModCatalog, ModManifest};
use specular_interact::{
    Action, Content, Effect, Event, Key, Layout, LayoutsRead, PaletteRun, Region, SettingAction,
    palette, run_named, state,
};
use specular_testkit::TestApp;

fn stamp(command: &str) -> InstalledMod {
    let manifest = format!(
        r#"{{ "api": "1.1", "title": "Stamp",
            "tools": [{{ "name": "pen", "title": "Stamp pen" }}],
            "commands": [{{ "name": "{command}", "title": "Stamp {command}" }}] }}"#
    );
    InstalledMod {
        name: "stamp".to_owned(),
        dir: "/mods/stamp".to_owned(),
        manifest: ModManifest::parse(&manifest, Path::new("mod.json")).expect("manifest"),
    }
}

fn toolbar() -> InstalledMod {
    InstalledMod {
        name: "toolbar".to_owned(),
        dir: "/mods/toolbar".to_owned(),
        manifest: ModManifest::parse(
            r#"{ "api": "1.2", "title": "Toolbar" }"#,
            Path::new("mod.json"),
        )
        .expect("manifest"),
    }
}

/// The shell's scan of the mods folder, as it reports one.
fn scan(app: &mut TestApp, mods: Vec<InstalledMod>) {
    app.send(Event::ModCatalog(ModCatalog { mods }));
}

/// The stamp mod's commands the palette lists.
fn listed(app: &TestApp) -> Vec<String> {
    (palette(app.app()).into_iter())
        .filter_map(|item| match item.run {
            PaletteRun::Named { name, .. } if name.starts_with("stamp/") => Some(name),
            PaletteRun::Named { .. } | PaletteRun::Action(_) | PaletteRun::Shell(_) => None,
        })
        .collect()
}

#[test]
fn a_reloaded_or_removed_mod_keeps_one_registration_of_each_name() {
    let mut app = TestApp::empty();
    scan(&mut app, vec![stamp("spin"), toolbar()]);
    assert_eq!(listed(&app), ["stamp/spin"]);

    // Read again unchanged: nothing moves.
    let before = state(app.app());
    scan(&mut app, vec![stamp("spin"), toolbar()]);
    assert_eq!(state(app.app()), before, "an unchanged scan changes no key");
    assert_eq!(listed(&app), ["stamp/spin"]);

    // Its command renamed by a save: the old name is gone, the new one runs.
    scan(&mut app, vec![stamp("twirl"), toolbar()]);
    assert_eq!(listed(&app), ["stamp/twirl"]);
    let refused = run_named(app.app(), "stamp/spin", &json!({}));
    assert!(refused.is_err(), "{refused:?}");
    let run = run_named(app.app(), "stamp/twirl", &json!({})).expect("the new name runs");
    app.send(run.into_event().expect("the app's"));
    assert_eq!(state(app.app())["call"]["command"], "stamp/twirl");

    // Its folder removed while it runs: its names go with it.
    scan(&mut app, vec![toolbar()]);
    assert_eq!(listed(&app), Vec::<String>::new());
    assert!(run_named(app.app(), "stamp/twirl", &json!({})).is_err());
    assert!(app.app().mod_catalog().tool_named("stamp/pen").is_none());

    // Turned off twice: the second changes and saves nothing.
    let turn_off = |app: &mut TestApp| {
        app.take_effects();
        app.act(Action::Setting(SettingAction::Mod(
            "toolbar".to_owned(),
            false,
        )));
        app.take_effects()
    };
    let first = turn_off(&mut app);
    assert!(
        first
            .iter()
            .any(|effect| matches!(effect, Effect::SaveSettings(_)))
    );
    let toolbar_content =
        (app.app().layout().node("toolbar")).and_then(|node| node.content.clone());
    assert_eq!(toolbar_content, Some(Content::Panel(Region::Toolbar)));
    let before = state(app.app());
    assert_eq!(turn_off(&mut app), [], "turning it off again does nothing");
    assert_eq!(state(app.app()), before);
    app.assert_undo_returns_to_start();
}

#[test]
fn the_reset_key_leaves_a_layout_that_names_a_broken_mod() {
    let mut app = TestApp::empty();
    let custom = Layout::parse(
        r#"{ "type": "row", "children": [
            { "id": "sidebar", "type": "block", "size": { "px": 256 }, "content": { "mod": "mine" } },
            { "id": "canvas", "type": "block", "content": "canvas" } ] }"#,
    )
    .expect("layout");
    app.send(Event::LayoutsLoaded(Box::new(LayoutsRead {
        layouts: [("custom".to_owned(), custom)].into(),
        active: Some("custom".to_owned()),
        ..LayoutsRead::default()
    })));
    let sidebar = |app: &TestApp| {
        (app.app().layout().node("sidebar")).and_then(|node| match &node.content {
            Some(Content::Mod { name, .. }) => Some(name.clone()),
            Some(Content::Canvas | Content::Panel(_)) | None => None,
        })
    };
    assert_eq!(app.app().layout_name(), "custom");
    assert_eq!(sidebar(&app).as_deref(), Some("mine"));

    app.take_effects();
    let reset = Modifiers {
        control: true,
        alt: true,
        shift: true,
        meta: false,
    };
    app.chord(reset, Key::Escape);
    assert!(app.take_effects().contains(&Effect::ResetLayout));
    assert_eq!(app.app().layout_name(), "default");
    assert_eq!(
        sidebar(&app).as_deref(),
        Some("sidebar"),
        "the shipped sidebar"
    );
    app.assert_undo_returns_to_start();
}
