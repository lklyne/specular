//! What the typed declarations promise beside what the runtime does
//! (`specular.d.ts`, `tests/types/`): the names they declare are the
//! registry's; a call the types cannot refuse is refused at `run` with why,
//! a command that cannot run now included; `{ok: true}` is a command
//! accepted, which the next turn applies and, for work outside the app,
//! a key later reports done; and a mod written for each older revision
//! still loads and is dated to that revision.
#![expect(clippy::expect_used, reason = "a test fails by panicking")]

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::rc::Rc;

use gpui::{TestAppContext, VisualTestContext};
use serde_json::{Value, json};
use specular_interact::{
    Effect, Event, STATE_KEYS, ShareEvent, ShareLinks, commands, run_named, state_key,
};
use specular_mods::{
    API, HOST_COMPONENTS, Hosting, Mod, ModHost, RunError, check, fresh_state, least_api,
    read_manifest, shipped,
};
use specular_testkit::TestApp;

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("specular-contract-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("scratch folder");
    dir
}

/// The string literals of the union `export type <name> =` in the
/// declarations, up to its `;`.
fn union(name: &str) -> BTreeSet<String> {
    let head = format!("export type {name} =");
    let body = (shipped::DECLARATIONS.split_once(&head))
        .and_then(|(_, rest)| rest.split_once(';'))
        .map_or("", |(body, _)| body);
    (body.split('|').map(str::trim))
        .filter_map(|member| member.strip_prefix('"')?.strip_suffix('"'))
        .map(str::to_owned)
        .collect()
}

#[test]
fn the_declared_names_are_the_registrys() {
    let registry: BTreeSet<String> = commands().iter().map(|spec| spec.name.to_owned()).collect();
    assert_eq!(
        union("CommandName"),
        registry,
        "`CommandName` against the registry"
    );
    let keys: BTreeSet<String> = STATE_KEYS.iter().map(|&key| key.to_owned()).collect();
    assert_eq!(union("StateKey"), keys, "`StateKey` against `STATE_KEYS`");
    let components: BTreeSet<String> = (shipped::DECLARATIONS.lines())
        .filter_map(|line| line.strip_prefix("export const "))
        .filter_map(|rest| rest.split_once(": HostComponent"))
        .map(|(name, _)| name.to_owned())
        .collect();
    let hosted: BTreeSet<String> = HOST_COMPONENTS.iter().map(|&n| n.to_owned()).collect();
    assert_eq!(
        components, hosted,
        "host components against `HOST_COMPONENTS`"
    );
}

/// A host over an app, as the window's is: a command the registry refuses
/// is refused with why, and one it takes is accepted and not yet run.
struct Over(RefCell<TestApp>);

impl ModHost for Over {
    fn run(&self, name: &str, args: &Value) -> Result<Value, RunError> {
        run_named(self.0.borrow().app(), name, args)
            .map(|_| json!({ "ok": true, "name": name }))
            .map_err(|error| RunError(error.to_string()))
    }
    fn commands(&self) -> Value {
        json!([])
    }
    fn notify(&self, _: &str, _: &str) {}
}

/// A mod, untyped JavaScript with calls the declarations refuse, that runs
/// each of `ROWS` once and shows what `run` answered or threw.
const PROBE: &str = r#"import { View, div } from "gpui-kit";
import { run, setShared } from "specular";
const ROWS = __ROWS__;
let done = false;
export default class Probe extends View {
  render() {
    if (!done) {
      done = true;
      setShared("probe", ROWS.map(([name, args]) => {
        try { return "answered " + JSON.stringify(run(name, args)); }
        catch (error) { return "threw " + String(error && error.message || error); }
      }));
    }
    return div();
  }
}
"#;

#[gpui::test]
fn run_refuses_with_why_what_the_types_cannot(cx: &mut TestAppContext) {
    // Each call, and what a mod is answered: thrown with why, or accepted.
    let rows = [
        (
            json!(["edit.undo", null]),
            "threw `specular.run`: edit.undo: `edit.undo` cannot run now",
        ),
        (
            json!(["edit.select", { "ids": "p1" }]),
            "threw `specular.run`: edit.select: `edit.select` takes",
        ),
        (
            json!(["edit.nudge", { "dx": "1", "dy": 0 }]),
            "threw `specular.run`: edit.nudge: `edit.nudge` takes",
        ),
        (
            json!(["canvas.switch", {}]),
            "threw `specular.run`: canvas.switch: `canvas.switch` takes",
        ),
        (
            json!(["edit.selectt", {}]),
            "threw `specular.run`: edit.selectt: no command `edit.selectt`; did you mean edit.select",
        ),
        (
            json!(["mine/spin", {}]),
            "threw `specular.run`: mine/spin: no command `mine/spin`",
        ),
        (
            json!(["edit.select", { "ids": ["p1"] }]),
            "answered {\"ok\":true,\"name\":\"edit.select\"}",
        ),
    ];
    let calls: Vec<Value> = rows.iter().map(|(call, _)| call.clone()).collect();
    let dir = scratch("probe").join("probe");
    std::fs::create_dir_all(&dir).expect("probe");
    std::fs::write(dir.join("mod.json"), r#"{ "api": 1, "title": "Probe" }"#).expect("mod.json");
    let main = PROBE.replace("__ROWS__", &Value::from(calls).to_string());
    std::fs::write(dir.join("main.js"), main).expect("main.js");

    let app = TestApp::with_pages(1);
    let before = app.document().clone();
    let host = Rc::new(Over(RefCell::new(app)));
    let hosting = Hosting::new(host.clone());
    let window = cx.add_window(|_, _| gpui::Empty);
    let mut vcx = VisualTestContext::from_window(*window, cx);
    let data = dir.with_file_name(".data");
    vcx.update(|window, cx| Mod::check("probe", &dir, &data, &hosting, window, cx))
        .expect("a mod the declarations refuse still loads and renders");
    let said = hosting.revisions.borrow().get("shared/probe").cloned();
    let said: Vec<String> = serde_json::from_value(said.expect("the probe ran")).expect("lines");
    assert_eq!(said.len(), rows.len());
    for ((call, answer), said) in rows.iter().zip(&said) {
        assert!(said.starts_with(answer), "{call}: {said}");
    }
    assert_eq!(
        host.0.borrow().document(),
        &before,
        "an accepted command has not run"
    );
    let _ = std::fs::remove_dir_all(dir.parent().expect("scratch"));
}

/// `{ok: true}` is a command accepted: `run_named` reads the app and
/// changes nothing. The turn after applies it. Work the app hands out
/// (here a publish to the share server) is done when a key says so, which
/// is when the shell reports back.
#[test]
fn a_command_is_accepted_then_applied_then_reported_done() {
    let mut app = TestApp::with_pages(1);
    app.send(Event::ShellChrome);
    let share = |app: &TestApp| state_key(app.app(), "panels/share").expect("panels/share");

    let run = run_named(app.app(), "edit.select", &json!({ "ids": ["p1"] })).expect("accepted");
    assert_eq!(
        app.selected_ids(),
        Vec::<&str>::new(),
        "accepted, not applied"
    );
    app.send(run.into_event().expect("the app's"));
    assert_eq!(
        app.selected_ids(),
        ["p1"],
        "applied, and done: it is the app's own work"
    );

    let run = run_named(app.app(), "share.generate", &json!({})).expect("accepted");
    assert_eq!(share(&app)["busy"], false, "accepted, not applied");
    app.take_effects();
    app.send(run.into_event().expect("the app's"));
    assert_eq!(
        share(&app)["busy"],
        true,
        "applied: the publish is under way"
    );
    assert!(
        (app.take_effects().iter()).any(|effect| matches!(effect, Effect::SharePublish { .. })),
        "handed to the shell"
    );
    let canvas = app.app().space().active().id.clone();
    let links = ShareLinks {
        edit: "https://share.example/e".to_owned(),
        comment: "https://share.example/c".to_owned(),
        view: "https://share.example/v".to_owned(),
    };
    app.send(Event::Share(ShareEvent::Published { canvas, links }));
    assert_eq!(share(&app)["busy"], false, "reported done");
    assert!(share(&app)["link"].is_string(), "{}", share(&app));
    app.assert_undo_returns_to_start();
}

/// The bodies of `tests/types/versions.js`, by revision: the text between
/// a line `  "1.N": () => {` and the next line `  },`.
fn version_bodies() -> Vec<(String, String)> {
    let source = include_str!("types/versions.js");
    let mut bodies = Vec::new();
    let mut open: Option<(String, String)> = None;
    for line in source.lines() {
        if let Some(version) =
            (line.strip_prefix("  \"")).and_then(|r| r.strip_suffix("\": () => {"))
        {
            open = Some((version.to_owned(), String::new()));
        } else if line == "  }," {
            bodies.extend(open.take());
        } else if let Some((_, body)) = &mut open {
            body.push_str(line);
            body.push('\n');
        }
    }
    bodies
}

/// The names `versions.js` imports from `specular` that `body` uses.
fn imports_of(body: &str) -> Vec<&'static str> {
    const IMPORTED: [&str; 14] = [
        "colors",
        "commands",
        "corner",
        "look",
        "notify",
        "openOverlay",
        "props",
        "run",
        "setShared",
        "shared",
        "state",
        "SidebarSections",
        "Spinner",
        "Tip",
    ];
    let words: BTreeSet<&str> = body.split(|c: char| !c.is_alphanumeric()).collect();
    IMPORTED
        .into_iter()
        .filter(|name| words.contains(name))
        .collect()
}

#[gpui::test]
fn a_mod_of_each_older_revision_loads_and_is_dated_to_it(cx: &mut TestAppContext) {
    let bodies = version_bodies();
    let revisions: Vec<String> = bodies.iter().map(|(version, _)| version.clone()).collect();
    let every: Vec<String> = (0..=API.revision).map(|n| format!("1.{n}")).collect();
    assert_eq!(
        revisions, every,
        "versions.js has a body for each revision, in order"
    );
    let mods = scratch("versions");
    let window = cx.add_window(|_, _| gpui::Empty);
    let mut vcx = VisualTestContext::from_window(*window, cx);
    let fixture = fresh_state();
    let data = mods.join(".data");
    let write = |name: &str, api: &str, body: &str| {
        let dir = mods.join(name);
        std::fs::create_dir_all(&dir).expect("mod folder");
        let manifest = json!({ "api": api, "title": name });
        std::fs::write(dir.join("mod.json"), manifest.to_string()).expect("mod.json");
        let main = format!(
            "import {{ View, div }} from \"gpui-kit\";\nimport {{ {} }} from \"specular\";\n\
             export default class V extends View {{ render() {{\n{body}return div(); }} }}\n",
            imports_of(body).join(", ")
        );
        std::fs::write(dir.join("main.js"), main).expect("main.js");
        dir
    };
    for (version, body) in &bodies {
        let dir = write(&format!("v{}", version.replace('.', "-")), version, body);
        let report = vcx.update(|window, cx| check(&dir, &data, &fixture, window, cx));
        let report = report.unwrap_or_else(|error| panic!("{version}: {error:#}"));
        assert_eq!(report.problems, Vec::<String>::new(), "{version}");
        let declared = read_manifest(&dir).expect("manifest").api;
        let least = least_api(&dir);
        // 1.12 and 1.13 added only values and props, which nothing dates.
        let dated = (specular_interact::mods::ADDED.iter())
            .any(|(_, revision)| declared.revision == *revision);
        assert!(least <= declared, "{version}: uses {least}");
        assert!(!dated || least == declared, "{version}: dated to {least}");
    }
    // A revision newer than the app's, or another generation, is refused.
    let newer = format!("1.{}", API.revision + 1);
    for api in [newer.as_str(), "2"] {
        let dir = write("ahead", api, "state(\"theme\");\n");
        let refused = vcx.update(|window, cx| check(&dir, &data, &fixture, window, cx));
        let error = format!("{:#}", refused.expect_err("refused"));
        assert!(error.contains("update Specular"), "{api}: {error}");
    }
    let _ = std::fs::remove_dir_all(&mods);
}
