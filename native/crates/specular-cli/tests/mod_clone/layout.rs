//! A clone, marked as one, and `--use` pointing the layout at it: where
//! it names the mod, or the mod's `place`, checked against the layout the
//! app reads back.

use serde_json::{Value, json};

use crate::fake_app::FakeApp;
use crate::{clone, clone_with, home, mods_in, read, routes, said, untouched};

#[test]
fn a_clone_is_marked_and_with_use_the_layout_names_it() {
    let home = home("use");
    let out = clone(&home, &["tabs", "--use"]);
    assert!(out.status.success(), "{out:?}");
    let stdout = String::from_utf8_lossy(&out.stdout);
    let copy = home.join("mods/my-tabs");
    assert!(
        stdout.contains(&copy.display().to_string()),
        "it says where: {stdout}"
    );
    assert_eq!(read(&copy.join("mod.json"))["cloned_from"], "tabs");
    assert_eq!(read(&copy.join("mod.json"))["title"], "Tab row");
    assert_eq!(
        std::fs::read_to_string(copy.join("main.js")).expect("main.js"),
        "// the tab row\n"
    );
    assert!(
        !copy.join("gpui-kit.d.ts").exists(),
        "what a load writes is left out"
    );
    let layout = read(&home.join("layouts/custom.json"));
    let tabs = &layout["children"][0]["content"];
    assert_eq!(tabs["mod"], "my-tabs", "the person's own layout");
    assert_eq!(tabs["props"], json!({ "hidden": [] }), "the rest is kept");
    let toolbar = &layout["children"][1]["children"][0]["content"];
    assert_eq!(toolbar["mod"], "toolbar");
    assert!(layout.get("my-tabs").is_none() && layout.get("tabs").is_none());
    assert!(
        stdout.contains("layout.switch"),
        "it says how to show it: {stdout}"
    );
    // A block in the tree, and an overlay at the top, are each found.
    for (from, at) in [
        (
            "toolbar",
            &["children", "1", "children", "0", "content"][..],
        ),
        ("toast", &["toast"][..]),
    ] {
        let out = clone(&home, &[from, "--use"]);
        assert!(out.status.success(), "{out:?}");
        let layout = read(&home.join("layouts/custom.json"));
        let node = at
            .iter()
            .fold(&layout, |node, key| match key.parse::<usize>() {
                Ok(index) => &node[index],
                Err(_) => &node[*key],
            });
        assert_eq!(node["mod"], format!("my-{from}"), "{layout}");
    }
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn a_clone_of_a_mod_the_layout_does_not_name_goes_in_its_place() {
    let home = home("place");
    let dock = home.join("mods/dock");
    std::fs::create_dir_all(&dock).expect("dock");
    let manifest = json!({ "api": 1, "title": "Dock", "place": "toolbar" });
    std::fs::write(dock.join("mod.json"), manifest.to_string()).expect("mod.json");
    let out = clone(&home, &["dock", "--use"]);
    assert!(out.status.success(), "{out:?}");
    let layout = read(&home.join("layouts/custom.json"));
    let toolbar = &layout["children"][1]["children"][0];
    let content = json!({ "mod": "my-dock", "props": { "hidden": [] } });
    assert_eq!(toolbar["content"], content, "{layout}");
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn a_clone_without_use_leaves_the_layout_and_refuses_what_it_cannot_do() {
    let home = home("plain");
    let before = std::fs::read_to_string(home.join("themes/default/layout.json")).expect("layout");
    let out = clone(&home, &["tabs", "row"]);
    assert!(out.status.success(), "{out:?}");
    assert_eq!(read(&home.join("mods/row/mod.json"))["cloned_from"], "tabs");
    let title = home.join("themes/retro/mods/title");
    std::fs::create_dir_all(&title).expect("a theme's own mod");
    std::fs::write(title.join("mod.json"), r#"{ "api": 1 }"#).expect("mod.json");
    let out = clone(&home, &["retro/title"]);
    assert!(out.status.success(), "{out:?}");
    assert_eq!(
        read(&home.join("mods/my-title/mod.json"))["cloned_from"],
        "retro/title",
        "a theme's own mod is cloned out of its theme"
    );
    assert_eq!(
        std::fs::read_to_string(home.join("themes/default/layout.json")).expect("layout"),
        before
    );
    for (args, why) in [
        (&["tabs", "row"][..], "is there already"),
        (&["nope"], "No mod `nope`"),
        (&["tabs", "../out"], "is not a mod name"),
        (&[], "usage: specular mod clone"),
    ] {
        let out = clone(&home, args);
        assert!(!out.status.success(), "{args:?} is refused");
        let said = said(&out);
        assert!(said.contains(why), "{args:?}: {said}");
    }
    let _ = std::fs::remove_dir_all(&home);
}

/// The layout an app shows with `tabs` and `toolbar` filled as given,
/// and the toast overlay.
fn shown(tabs: &Value, toolbar: &Value, toast: &str) -> Value {
    json!({
        "id": "root",
        "type": "column",
        "toast": { "mod": toast },
        "children": [
            { "id": "tabs", "type": "block", "content": tabs },
            { "id": "body", "type": "row", "children": [
                { "id": "toolbar", "type": "block", "content": toolbar },
                { "id": "canvas", "type": "block", "content": "canvas" },
            ] },
        ],
    })
}

#[test]
fn use_succeeds_only_when_the_shown_layout_binds_the_clone() {
    let scratch = home("bind");
    let vars = [("SPECULAR_DISCOVERY_FILE", scratch.join("app.json"))];
    let toolbar = json!({ "mod": "toolbar" });
    let tabs = |name: &str| json!({ "mod": name, "props": { "hidden": [] } });
    // What the app shows after the switch, the mod cloned, and whether
    // that binds the clone where custom.json was written to.
    let cases = [
        (
            "bound",
            shown(&tabs("my-tabs"), &toolbar, "toast"),
            "tabs",
            true,
        ),
        (
            "stale",
            shown(&tabs("tabs"), &toolbar, "toast"),
            "tabs",
            false,
        ),
        (
            "in another block",
            shown(&tabs("tabs"), &json!({ "mod": "my-tabs" }), "toast"),
            "tabs",
            false,
        ),
        (
            "in props",
            shown(
                &json!({ "mod": "tabs", "props": { "mod": "my-tabs" } }),
                &toolbar,
                "toast",
            ),
            "tabs",
            false,
        ),
        (
            "overlay bound",
            shown(&tabs("tabs"), &toolbar, "my-toast"),
            "toast",
            true,
        ),
        (
            "overlay in a block",
            shown(&tabs("tabs"), &json!({ "mod": "my-toast" }), "toast"),
            "toast",
            false,
        ),
    ];
    for (at, (case, layout, from, binds)) in cases.into_iter().enumerate() {
        let app_home = home(&format!("bind-{at}"));
        FakeApp::start(
            routes(mods_in(&app_home), &layout),
            &scratch.join("app.json"),
        );
        let out = clone_with(&scratch, &vars, &[from, "--use"]);
        let said = said(&out);
        assert_eq!(out.status.success(), binds, "{case}: {said}");
        let shows = format!("The app now shows the `custom` layout with `my-{from}`");
        assert_eq!(said.contains(&shows), binds, "{case}: {said}");
        if !binds {
            let missing = format!("does not name `my-{from}` in {from}");
            assert!(said.contains(&missing), "{case}: {said}");
        }
        let _ = std::fs::remove_dir_all(app_home);
    }
    let _ = std::fs::remove_dir_all(scratch);
}

/// Every region and overlay a layout in the five-region shape names: the
/// app reads such a file as the classic tree, so the clone shows where the
/// tree it publishes has it, a region's block or an overlay, and `--use`
/// looks for it there. The app's own reading is what the stand-in app
/// shows, so a change to it fails here.
#[test]
fn use_on_a_region_shaped_layout_checks_the_tree_the_app_reads() {
    let regions = specular_interact::Region::ALL.map(specular_interact::Region::name);
    let overlays = specular_interact::Overlay::ALL.map(specular_interact::Overlay::name);
    for from in regions.into_iter().chain(overlays) {
        let scratch = home(&format!("legacy-{from}"));
        let app_home = home(&format!("legacy-{from}-home"));
        let folder = app_home.join("mods").join(from);
        std::fs::create_dir_all(&folder).expect("a mod folder");
        std::fs::write(folder.join("mod.json"), r#"{ "api": 1 }"#).expect("mod.json");
        let legacy = |name: &str| json!({ from: { "mod": name } }).to_string();
        std::fs::write(app_home.join("layouts/custom.json"), legacy(from)).expect("layout");
        let read_as = specular_interact::chrome::Layout::parse(&legacy(&format!("my-{from}")))
            .expect("the app reads it");
        let shown: Value = serde_json::from_str(&read_as.to_text()).expect("JSON");
        FakeApp::start(
            routes(mods_in(&app_home), &shown),
            &scratch.join("app.json"),
        );
        let vars = [("SPECULAR_DISCOVERY_FILE", scratch.join("app.json"))];
        let out = clone_with(&scratch, &vars, &[from, "--use"]);
        let said = said(&out);
        assert!(out.status.success(), "{from}: {said}");
        assert!(
            said.contains(&format!("now shows the `custom` layout with `my-{from}`")),
            "{from}: {said}"
        );
        assert_eq!(
            read(&app_home.join("layouts/custom.json")),
            serde_json::from_str::<Value>(&legacy(&format!("my-{from}"))).expect("JSON"),
            "the file keeps its shape"
        );
        let _ = std::fs::remove_dir_all(scratch);
        let _ = std::fs::remove_dir_all(app_home);
    }
}

#[test]
fn a_linked_mods_or_layouts_folder_or_staging_file_is_refused() {
    for linked in ["mods", "layouts"] {
        let home = home(&format!("linked-{linked}"));
        let elsewhere = home.join("elsewhere");
        std::fs::rename(home.join(linked), &elsewhere).expect("moved away");
        std::os::unix::fs::symlink(&elsewhere, home.join(linked)).expect("a link");
        let before = std::fs::read_dir(&elsewhere).expect("elsewhere").count();
        let out = clone(&home, &["tabs", "--use"]);
        assert!(!out.status.success(), "{linked}: {out:?}");
        assert!(said(&out).contains("is a link"), "{linked}: {}", said(&out));
        let after = std::fs::read_dir(&elsewhere).expect("elsewhere").count();
        assert_eq!(after, before, "{linked}: nothing written through the link");
        let _ = std::fs::remove_dir_all(&home);
    }

    // A link left where the layout is staged: refused before the copy.
    let home = home("linked-staging");
    let outside = home.join("outside.txt");
    std::fs::write(&outside, "someone else's").expect("outside");
    std::os::unix::fs::symlink(&outside, home.join("layouts/custom.writing")).expect("a link");
    let out = clone(&home, &["tabs", "--use"]);
    assert!(!out.status.success(), "{out:?}");
    assert!(said(&out).contains("no plain file"), "{}", said(&out));
    assert_eq!(
        std::fs::read_to_string(&outside).expect("outside"),
        "someone else's"
    );
    assert!(untouched(&home), "no clone and no layout");
    let _ = std::fs::remove_dir_all(&home);
}
