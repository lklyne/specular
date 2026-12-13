//! What the app writes into its mods folder on every start: the shipped
//! mods, replacing an older copy but never a person's clone, and a guide
//! and declarations that name the whole surface. And `specular mod check`'s
//! library half, over the shipped toolbar and over a mod that fails. A mod
//! the app stops shipping goes too, unless someone changed its folder. The
//! payloads the declarations type are the ones the app publishes: the
//! fixture `tests/types/payloads.js` is checked against `specular.d.ts` by
//! `tsc -p tests/types` and against the app here.

use std::collections::BTreeSet;
use std::path::PathBuf;

use gpui::{TestAppContext, VisualTestContext};
use serde_json::{Map, Value, json};
use specular_doc::{CustomShape, Entity, Kind, ModItem, Rect, Shape};
use specular_interact::{Icon, STATE_KEYS, command, commands, run_named, state_key};
use specular_mods::{HOST_COMPONENTS, check, fresh_state, shipped};
use specular_testkit::{
    TestApp, connected, document, drawing, file, group, inside, labelled, page, sticky, text,
};

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("specular-mods-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

#[test]
fn the_guide_and_the_declarations_name_every_command_key_and_component() {
    for (file, text) in [
        ("README.md", shipped::GUIDE),
        ("specular.d.ts", shipped::DECLARATIONS),
    ] {
        let names = (commands().iter().map(|spec| spec.name))
            .chain(STATE_KEYS)
            .chain(HOST_COMPONENTS);
        let missing: Vec<&str> = names
            .filter(|name| {
                !text.contains(&format!("`{name}`")) && !text.contains(&format!("\"{name}\""))
            })
            .collect();
        assert!(missing.is_empty(), "{file} does not name {missing:?}");
    }
}

/// The payloads `tests/types/payloads.js` holds: the JSON after
/// the line `const payloads = `, up to the `};` that starts a line.
fn typed_payloads() -> Option<Value> {
    let source = include_str!("types/payloads.js");
    let (_, json) = source.split_once("\nconst payloads = ")?;
    let (json, _) = json.split_once("\n};")?;
    serde_json::from_str(&format!("{json}\n}}")).ok()
}

/// The document the fixture describes: an item of every kind, a group
/// member, the mod shape `star` and an edge.
fn typed_document(star: CustomShape) -> TestApp {
    let at = |x: f64| Rect::new(x, 0.0, 100.0, 100.0);
    let props = Map::from_iter([("title".to_owned(), json!("Refs"))]);
    let entities = [
        Entity {
            label: Some("Home".to_owned()),
            ..page("p1", at(0.0))
        },
        sticky("s1", at(200.0), "Ship it"),
        labelled("r1", at(400.0), "Box"),
        Entity::new("c1", at(600.0), Kind::Shape(Shape::custom(star))),
        Entity::new("m1", at(800.0), Kind::Mod(ModItem::new("feed", props))),
        file("f1", at(1000.0)),
        drawing("d1", at(1200.0)),
        group("g1", at(1400.0)),
        inside("g1", text("t1", at(1400.0))),
    ];
    TestApp::from_document(connected(document(entities), "e1", "p1", "s1"))
}

/// Runs `edit.select` with `args` as a mod's `run` does: refused, or sent.
fn run_select(app: &mut TestApp, args: &Value) -> Result<(), String> {
    let run = run_named(app.app(), "edit.select", args).map_err(|error| error.to_string())?;
    app.send(
        run.into_event()
            .map_err(|_| "a window command".to_owned())?,
    );
    Ok(())
}

#[test]
fn the_typed_payloads_are_what_the_app_publishes() {
    let fixture = typed_payloads().expect("tests/types/payloads.js holds JSON");
    let params = Map::from_iter([("points".to_owned(), json!(5))]);
    let star = CustomShape::new("star/star", params, "M50 0 L100 100 L0 100 Z").expect("outline");
    let mut app = typed_document(star);
    let read = |app: &TestApp, key| state_key(app.app(), key).expect("a state key");
    run_select(&mut app, &fixture["edit.select"]).expect("the typed arguments run");
    for key in ["canvas/items", "selection"] {
        assert_eq!(
            read(&app, key),
            fixture[key],
            "`{key}` drifted from tests/types/payloads.js"
        );
    }
    // What the runtime does with the arguments the declarations refuse.
    for (args, refused) in [
        (json!({ "ids": "p1" }), Some("`ids` is a list of ids")),
        (json!({ "ids": [1] }), Some("`ids` is a list of ids")),
        (json!({ "id": "p1" }), None),
        (json!({ "ids": ["nothing"] }), None),
    ] {
        run_select(&mut app, &fixture["edit.select"]).expect("selected again");
        match (run_select(&mut app, &args), refused) {
            (Err(error), Some(reason)) => assert!(error.contains(reason), "{args}: {error}"),
            (Ok(()), None) => assert_eq!(
                read(&app, "selection"),
                json!({ "ids": [], "edges": [] }),
                "{args} empties the selection"
            ),
            (outcome, _) => panic!("{args}: {outcome:?}"),
        }
    }
}

/// The keys a command's `args` help names: `{ids?: [entity id], edges?:
/// [edge id]}` names `ids` and `edges`.
fn help_keys(help: &str) -> Vec<String> {
    let inner = help.trim().trim_start_matches('{').trim_end_matches('}');
    let mut keys = Vec::new();
    let mut depth = 0;
    let mut start = 0;
    for (at, c) in inner.char_indices() {
        match c {
            '[' | '{' => depth += 1,
            ']' | '}' => depth -= 1,
            ',' if depth == 0 => start = at + 1,
            ':' if depth == 0 => {
                keys.push(inner[start..at].trim().trim_end_matches('?').to_owned());
            }
            _ => {}
        }
    }
    keys
}

#[test]
fn the_edit_select_help_names_the_keys_its_parser_reads() {
    let spec = command("edit.select").expect("edit.select is a command");
    let mut named = help_keys(spec.args);
    named.sort();
    let fixture = typed_payloads().expect("tests/types/payloads.js holds JSON");
    let mut typed: Vec<String> = (fixture["edit.select"].as_object())
        .expect("typed arguments")
        .keys()
        .cloned()
        .collect();
    typed.sort();
    assert_eq!(
        named, typed,
        "the help `{}` and CommandArgs[\"edit.select\"] name different keys",
        spec.args
    );
    let mut app =
        typed_document(CustomShape::new("star/star", Map::new(), "M0 0 L1 1 Z").expect("outline"));
    for key in &named {
        let refused = run_select(&mut app, &json!({ key: "not a list" }));
        assert!(
            refused.is_err_and(|error| error.contains(&format!("`{key}`"))),
            "the parser does not read `{key}`, which the help names"
        );
    }
}

#[test]
fn a_start_replaces_shipped_mods_but_not_a_clone() {
    let mods = scratch("install");
    shipped::install(&mods).expect("first start");
    let main = mods.join("toolbar/main.js");
    let shipped_main = shipped::named("toolbar").expect("shipped").files[1].text;
    std::fs::write(&main, "// an edit").expect("edit");
    let second = shipped::install(&mods).expect("second start");
    assert_eq!(
        std::fs::read_to_string(&main).expect("main.js"),
        shipped_main,
        "an edit to a shipped mod is replaced"
    );
    assert_eq!(second.set_aside, [("toolbar", "toolbar-edited".to_owned())]);
    let edited = mods.join("toolbar-edited");
    assert_eq!(
        std::fs::read_to_string(edited.join("main.js")).expect("kept"),
        "// an edit",
        "the edit is kept beside it, as a clone"
    );
    assert!(shipped::is_clone(&edited));
    assert!(mods.join("README.md").is_file() && mods.join("specular.d.ts").is_file());

    std::fs::write(mods.join("toolbar/notes.md"), "left by an older release").expect("stray");
    std::fs::write(mods.join("toolbar/.shipped"), "main.js\t0000000000000000\n").expect("old");
    let again = shipped::install(&mods).expect("a start after an update");
    assert!(
        again.set_aside.is_empty() && edited.is_dir(),
        "a file holding what is about to be written is not an edit, nor is a file the app did not write, and a copy stays"
    );

    let manifest = r#"{ "api": 1, "title": "Mine", "cloned_from": "toolbar" }"#;
    std::fs::write(mods.join("toolbar/mod.json"), manifest).expect("clone");
    std::fs::write(&main, "// mine").expect("edit");
    let kept = shipped::install(&mods).expect("third start");
    assert_eq!(kept.kept, ["toolbar"]);
    assert_eq!(std::fs::read_to_string(&main).expect("main.js"), "// mine");
    let _ = std::fs::remove_dir_all(&mods);
}

#[test]
fn a_start_removes_a_mod_no_longer_shipped_unless_someone_changed_it() {
    let mods = scratch("retire");
    shipped::install(&mods).expect("first start");
    let copy = |name: &str| {
        let dir = mods.join(name);
        std::fs::create_dir_all(&dir).expect("folder");
        for entry in std::fs::read_dir(mods.join("star"))
            .expect("star")
            .flatten()
        {
            std::fs::copy(entry.path(), dir.join(entry.file_name())).expect("copy");
        }
        dir
    };
    let retired = copy("retired");
    std::fs::write(retired.join("jsconfig.json"), "{}").expect("written on load");
    std::fs::write(mods.join("retired.error"), "failed").expect("error file");
    let edited = copy("edited");
    std::fs::write(edited.join("main.js"), "// mine").expect("edit");
    let added = copy("added");
    std::fs::write(added.join("notes.md"), "mine").expect("add");
    let unmarked = copy("unmarked");
    std::fs::remove_file(unmarked.join(".shipped")).expect("unmark");
    std::fs::write(mods.join("gone.error"), "no mod.json").expect("stray error");
    std::fs::write(mods.join("unmarked.error"), "failed").expect("kept error");

    shipped::install(&mods).expect("second start");
    assert!(!retired.exists() && !mods.join("retired.error").exists());
    assert!(edited.is_dir() && added.is_dir() && unmarked.is_dir());
    assert!(
        !mods.join("gone.error").exists() && mods.join("unmarked.error").exists(),
        "an error file goes with its folder, and only then"
    );
    assert!(mods.join("star/main.js").is_file(), "a shipped mod stays");
    let _ = std::fs::remove_dir_all(&mods);
}

#[gpui::test]
fn a_check_prints_the_tree_or_fails_with_the_reason(cx: &mut TestAppContext) {
    let mods = scratch("check");
    shipped::install(&mods).expect("installed");
    let broken = mods.join("broken");
    std::fs::create_dir_all(&broken).expect("broken mod");
    std::fs::write(
        broken.join("mod.json"),
        r#"{ "api": 1, "title": "Broken" }"#,
    )
    .expect("manifest");
    std::fs::write(
        broken.join("main.js"),
        "import { View } from \"gpui-kit\";\nexport default class B extends View { render() { return nothing(); } }\n",
    )
    .expect("main.js");
    let fixture = fresh_state();
    let window = cx.add_window(|_, _| gpui::Empty);
    let mut vcx = VisualTestContext::from_window(*window, cx);
    let data = mods.join(".data");
    let report = vcx
        .update(|window, cx| check(&mods.join("toolbar"), &data, &fixture, window, cx))
        .expect("the shipped toolbar checks");
    assert!(
        report.tree.contains("Button \"tool.select\""),
        "{}",
        report.tree
    );
    // A thread block draws its snapshot from its thread's own key.
    let mut blocks = fixture.clone();
    let item = serde_json::json!([{ "id": "b1", "mod": "thread", "width": 380, "height": 520,
        "props": { "thread": "t1" } }]);
    let thread = serde_json::json!({ "id": "t1", "title": "Layouts", "messages": [
        { "id": "m1", "role": "user", "text": "Sketch three layouts" }] });
    blocks.insert("canvas/mod_items".to_owned(), item);
    blocks.insert("chat/thread/t1".to_owned(), thread);
    let report = vcx
        .update(|window, cx| check(&mods.join("thread"), &data, &blocks, window, cx))
        .expect("the shipped thread block checks");
    let drew = (report.runs.iter()).find(|run| run.starts_with("item.draw"));
    let drew = drew.expect("the block's snapshot is drawn");
    assert!(
        drew.contains("Layouts") && drew.contains("Sketch three layouts"),
        "{drew}"
    );
    let error = vcx
        .update(|window, cx| check(&broken, &data, &fixture, window, cx))
        .expect_err("a mod whose render throws fails its check");
    assert!(format!("{error:#}").contains("nothing"), "{error:#}");

    // One that renders but draws an icon with no glyph and declares a
    // lower api than it uses has a problem for each.
    let understated = mods.join("understated");
    std::fs::create_dir_all(&understated).expect("understated mod");
    std::fs::write(
        understated.join("mod.json"),
        r#"{ "api": "1.2", "title": "Understated" }"#,
    )
    .expect("manifest");
    std::fs::write(
        understated.join("main.js"),
        "import { View, div } from \"gpui-kit\";\nimport { corner, state, Icon } from \"specular\";\n\
         export default class U extends View { render() { state(\"projects\"); \
         return div().rounded(corner(4)).child(Icon.new(\"u.glyph\", { name: \"x\" })); } }\n",
    )
    .expect("main.js");
    let report = vcx
        .update(|window, cx| check(&understated, &data, &fixture, window, cx))
        .expect("it renders");
    assert_eq!(
        report.problems,
        [
            "no icon named `x`: did you mean `close`?",
            "declares api 1.2, uses `corner` from 1.14",
            "declares api 1.2, uses the `projects` key from 1.7",
        ],
        "{report:?}"
    );
    let _ = std::fs::remove_dir_all(&mods);
}

/// Every shipped mod, the themes' own too, names only icons the app has
/// and declares the api of the newest feature it uses, so an author copying
/// one copies a true manifest.
#[gpui::test]
fn every_shipped_mod_names_real_icons_and_its_true_api(cx: &mut TestAppContext) {
    let mods = scratch("honest");
    shipped::install(&mods).expect("installed");
    let mut dirs: Vec<PathBuf> = (shipped::MODS.iter())
        .map(|shipped| mods.join(shipped.name))
        .collect();
    for theme in specular_interact::SHIPPED_THEMES {
        let own: Vec<_> = (theme.mods.iter())
            .map(|own| {
                let files = (own.files.iter())
                    .map(|&(name, text)| shipped::File { name, text })
                    .collect();
                (own.name, files)
            })
            .collect();
        let folder = mods.join("themes").join(theme.name);
        shipped::install_theme_mods(&folder, &own).expect("theme mods");
        dirs.extend(theme.mods.iter().map(|own| folder.join(own.name)));
    }
    let fixture = fresh_state();
    let window = cx.add_window(|_, _| gpui::Empty);
    let mut vcx = VisualTestContext::from_window(*window, cx);
    let data = mods.join(".data");
    let mut problems = Vec::new();
    for dir in dirs {
        let name = dir.display();
        match vcx.update(|window, cx| check(&dir, &data, &fixture, window, cx)) {
            Ok(report) => problems
                .extend((report.problems.into_iter()).map(|problem| format!("{name}: {problem}"))),
            Err(error) => problems.push(format!("{name}: {error:#}")),
        }
    }
    assert!(problems.is_empty(), "{problems:#?}");
    let _ = std::fs::remove_dir_all(&mods);
}

/// The manual's list of icon names under `Icon` is the glyphs a mod can
/// name, and those are every glyph but a shape's: a new icon fails here
/// until it is listed and named.
#[test]
fn the_guide_lists_every_icon_by_name() {
    let source = include_str!("../../specular-interact/src/panel/icon.rs");
    let body = source
        .split_once("pub enum Icon {")
        .map_or("", |(_, body)| body);
    let body = body.split_once("\n}").map_or("", |(body, _)| body);
    let kebab = |name: &str| {
        name.chars()
            .enumerate()
            .fold(String::new(), |mut out, (i, c)| {
                if c.is_uppercase() && i > 0 {
                    out.push('-');
                }
                out.push(c.to_ascii_lowercase());
                out
            })
    };
    let variants: BTreeSet<String> = (body.lines().map(str::trim))
        .filter(|line| !line.is_empty() && !line.starts_with("//") && !line.contains('('))
        .map(|line| kebab(line.trim_end_matches(',')))
        .collect();
    let named: BTreeSet<String> = (Icon::NAMED.iter())
        .filter_map(|icon| serde_json::to_value(icon).ok()?.as_str().map(str::to_owned))
        .collect();
    assert_eq!(named, variants, "`Icon::NAMED` against the enum");
    let list = (shipped::GUIDE.split_once("- `Icon`, "))
        .and_then(|(_, rest)| rest.split_once("one of:"))
        .and_then(|(_, rest)| rest.split_once("{ shape"))
        .map_or("", |(list, _)| list);
    let listed: BTreeSet<String> = (list.split('`').skip(1).step_by(2))
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
        .collect();
    assert_eq!(listed, named, "the guide's icon names against the app's");
}
