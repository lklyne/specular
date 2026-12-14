//! `specular mod clone`: a copy of a mod the app never writes over, the
//! layout pointed at it with `--use`, and which home it goes into: the
//! running app's, the environment's with no app running, and none when
//! that is not certain.

#![expect(clippy::expect_used, reason = "a test fails by panicking")]

mod fake_app;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use fake_app::FakeApp;
use serde_json::{Value, json};

/// An app home holding shipped `tabs`, `toolbar` and `toast` mods and the
/// shipped layout.
fn home(name: &str) -> PathBuf {
    let home = std::env::temp_dir().join(format!("specular-clone-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    let tabs = home.join("mods/tabs");
    std::fs::create_dir_all(&tabs).expect("mods folder");
    std::fs::create_dir_all(home.join("layouts")).expect("layouts folder");
    std::fs::create_dir_all(home.join("themes/default")).expect("themes folder");
    let manifest = json!({ "api": 1, "title": "Tab row", "place": "tabs" });
    std::fs::write(tabs.join("mod.json"), manifest.to_string()).expect("mod.json");
    std::fs::write(tabs.join("main.js"), "// the tab row\n").expect("main.js");
    std::fs::write(tabs.join("gpui-kit.d.ts"), "// written on load\n").expect("d.ts");
    for name in ["toolbar", "toast"] {
        let folder = home.join("mods").join(name);
        std::fs::create_dir_all(&folder).expect("a mod folder");
        let manifest = json!({ "api": 1, "title": name });
        std::fs::write(folder.join("mod.json"), manifest.to_string()).expect("mod.json");
    }
    let layout = json!({
        "id": "root",
        "type": "column",
        "toast": { "mod": "toast" },
        "children": [
            { "id": "tabs", "type": "block",
              "content": { "mod": "tabs", "props": { "hidden": [] } } },
            { "id": "body", "type": "row", "children": [
                { "id": "toolbar", "type": "block",
                  "content": { "mod": "toolbar", "props": { "hidden": [] } } },
                { "id": "canvas", "type": "block", "content": "canvas" },
            ] },
        ],
    });
    std::fs::write(home.join("themes/default/layout.json"), layout.to_string()).expect("layout");
    home
}

/// Runs `mod clone` with nothing from this process's environment: `HOME`
/// and `TMPDIR` in `scratch`, a session id of its own so no session file
/// is written, and `vars` on top.
fn clone_with(scratch: &Path, vars: &[(&str, PathBuf)], args: &[&str]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_specular-cli"));
    command
        .args(["mod", "clone"])
        .args(args)
        .env_clear()
        .env("HOME", scratch.join("home"))
        .env("TMPDIR", scratch)
        .env("SPECULAR_SESSION_ID", "mod-clone-test");
    for (name, value) in vars {
        command.env(name, value);
    }
    command.output().expect("the CLI runs")
}

/// `mod clone` with `home` named in the environment and no app running.
fn clone(home: &Path, args: &[&str]) -> Output {
    let vars = [
        ("SPECULAR_NATIVE_CONFIG_DIR", home.to_path_buf()),
        ("SPECULAR_DISCOVERY_FILE", home.join("no-app.json")),
    ];
    clone_with(home, &vars, args)
}

/// What the CLI printed on both streams.
fn said(out: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

/// The routes of an app that answers `GET /mods` with `mods` and shows
/// `layout` under the name `custom`.
fn routes(mods: (u16, Value), layout: &Value) -> BTreeMap<String, (u16, Value)> {
    BTreeMap::from([
        ("/mods".to_owned(), mods),
        ("/run".to_owned(), (200, json!({ "ok": true }))),
        (
            "/state?key=layout".to_owned(),
            (200, json!({ "name": "custom", "file": layout })),
        ),
    ])
}

/// The answer to `GET /mods` from an app whose home is `home`.
fn mods_in(home: &Path) -> (u16, Value) {
    (200, json!({ "mods": [], "folder": home.join("mods") }))
}

/// Whether `home` holds no clone and no custom layout.
fn untouched(home: &Path) -> bool {
    !home.join("mods/my-tabs").exists() && !home.join("layouts/custom.json").exists()
}

fn read(path: &Path) -> Value {
    serde_json::from_str(&std::fs::read_to_string(path).expect("a file")).expect("JSON")
}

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

/// What makes a request find its session the way a person's shell does:
/// no id in the environment, and no `ps` to find an agent above it, which
/// the process running the tests may well have. A request would then write
/// `specular-session.id` into `TMPDIR`, the scratch folder.
fn no_session(scratch: &Path) -> [(&'static str, PathBuf); 2] {
    let no_tools = scratch.join("no-tools");
    std::fs::create_dir_all(&no_tools).expect("an empty PATH folder");
    [("SPECULAR_SESSION_ID", PathBuf::new()), ("PATH", no_tools)]
}

#[test]
fn with_no_app_running_a_clone_finds_no_session() {
    let home = home("session");
    let mut vars = vec![
        ("SPECULAR_NATIVE_CONFIG_DIR", home.clone()),
        ("SPECULAR_DISCOVERY_FILE", home.join("no-app.json")),
    ];
    vars.extend(no_session(&home));
    let out = clone_with(&home, &vars, &["tabs"]);
    assert!(out.status.success(), "{out:?}");
    assert!(!home.join("specular-session.id").exists());
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn a_clone_of_a_mod_the_layout_does_not_name_goes_in_its_place() {
    let home = home("place");
    let manifest = |place: &str| json!({ "api": 1, "title": "Dock", "place": place });
    let dock = home.join("mods/dock");
    std::fs::create_dir_all(&dock).expect("dock");
    std::fs::write(dock.join("mod.json"), manifest("toolbar").to_string()).expect("mod.json");
    let out = clone(&home, &["dock", "--use"]);
    assert!(out.status.success(), "{out:?}");
    let layout = read(&home.join("layouts/custom.json"));
    let toolbar = &layout["children"][1]["children"][0];
    let content = json!({ "mod": "my-dock", "props": { "hidden": [] } });
    assert_eq!(toolbar["content"], content, "{layout}");
    // In the canvas's place the app could not read the layout, so nothing
    // is written.
    let _ = std::fs::remove_dir_all(home.join("mods/my-dock"));
    let _ = std::fs::remove_file(home.join("layouts/custom.json"));
    std::fs::write(dock.join("mod.json"), manifest("canvas").to_string()).expect("mod.json");
    let out = clone(&home, &["dock", "--use"]);
    assert!(!out.status.success(), "{out:?}");
    assert!(said(&out).contains("The app cannot read"), "{}", said(&out));
    assert!(!home.join("mods/my-dock").exists() && untouched(&home));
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

#[test]
fn with_the_environment_naming_nothing_the_running_app_gets_the_clone() {
    let scratch = home("app");
    let app_home = home("app-home");
    let app = FakeApp::start(
        routes(mods_in(&app_home), &json!({})),
        &scratch.join("app.json"),
    );
    let vars = [("SPECULAR_DISCOVERY_FILE", scratch.join("app.json"))];
    let out = clone_with(&scratch, &vars, &["tabs"]);
    assert!(out.status.success(), "{out:?}");
    assert_eq!(
        read(&app_home.join("mods/my-tabs/mod.json"))["cloned_from"],
        "tabs"
    );
    assert!(untouched(&scratch), "the folder HOME implies is left alone");
    assert!(
        !scratch.join("home").exists(),
        "nothing under HOME: {}",
        said(&out)
    );
    assert_eq!(app.paths(), ["/mods"]);
    // A relative config folder made absolute keeps its `..`.
    let climbing = (
        200,
        json!({ "mods": [], "folder": app_home.join("themes/../mods") }),
    );
    FakeApp::start(routes(climbing, &json!({})), &scratch.join("app.json"));
    let out = clone_with(&scratch, &vars, &["tabs", "row"]);
    assert!(out.status.success(), "{out:?}");
    assert!(app_home.join("mods/row").is_dir(), "{}", said(&out));
    let _ = std::fs::remove_dir_all(&scratch);
    let _ = std::fs::remove_dir_all(&app_home);
}

#[test]
fn a_running_app_and_another_folder_in_the_environment_write_nothing() {
    let named = home("named");
    let app_home = home("named-app");
    let app = FakeApp::start(
        routes(mods_in(&app_home), &json!({})),
        &named.join("app.json"),
    );
    let vars = [
        ("SPECULAR_NATIVE_CONFIG_DIR", named.clone()),
        ("SPECULAR_DISCOVERY_FILE", named.join("app.json")),
    ];
    let out = clone_with(&named, &vars, &["tabs", "--use"]);
    assert!(!out.status.success(), "{out:?}");
    let said = said(&out);
    for want in [
        app_home.display().to_string(),
        named.display().to_string(),
        "Unset SPECULAR_NATIVE_CONFIG_DIR".to_owned(),
        "SPECULAR_DISCOVERY_FILE".to_owned(),
        "Nothing was written".to_owned(),
    ] {
        assert!(said.contains(&want), "it says {want}: {said}");
    }
    assert!(untouched(&app_home) && untouched(&named), "{said}");
    assert_eq!(app.paths(), ["/mods"], "nothing asked of the app");
    // Naming the app's own folder is no conflict.
    let vars = [
        ("SPECULAR_NATIVE_CONFIG_DIR", app_home.clone()),
        ("SPECULAR_DISCOVERY_FILE", named.join("app.json")),
    ];
    let out = clone_with(&named, &vars, &["tabs"]);
    assert!(out.status.success(), "{out:?}");
    assert!(app_home.join("mods/my-tabs").is_dir());
    let _ = std::fs::remove_dir_all(&named);
    let _ = std::fs::remove_dir_all(&app_home);
}

#[test]
fn an_app_that_does_not_say_where_its_mods_are_writes_nothing() {
    let home = home("unsaid");
    let elsewhere = home.join("elsewhere");
    std::fs::create_dir_all(elsewhere.join("mods")).expect("another folder");
    std::os::unix::fs::symlink(elsewhere.join("mods"), home.join("layouts/mods"))
        .expect("a linked mods folder");
    std::fs::create_dir_all(elsewhere.join("inner")).expect("a folder beside it");
    std::os::unix::fs::symlink(elsewhere.join("inner"), home.join("hop")).expect("a link");
    let folder = |path: PathBuf| (200, json!({ "mods": [], "folder": path }));
    let answers = [
        (500, json!({ "error": "broken" })),
        (200, json!({ "mods": [] })),
        (200, json!({ "mods": [], "folder": "relative/mods" })),
        folder(home.join("themes")),
        folder(home.join("missing/mods")),
        folder(home.join("layouts/mods")),
        // Read lexically this is the home's own mods folder, but the
        // link leads `..` to the other one.
        folder(home.join("hop/../mods")),
        folder(home.join("mods/tabs/mod.json")),
    ];
    for answer in answers {
        let app = FakeApp::start(routes(answer.clone(), &json!({})), &home.join("app.json"));
        let vars = [
            ("SPECULAR_NATIVE_CONFIG_DIR", home.clone()),
            ("SPECULAR_DISCOVERY_FILE", home.join("app.json")),
        ];
        let out = clone_with(&home, &vars, &["tabs"]);
        assert!(!out.status.success(), "{answer:?}: {out:?}");
        assert!(said(&out).contains("Nothing was written"), "{}", said(&out));
        assert!(
            untouched(&home) && !elsewhere.join("mods/my-tabs").exists(),
            "no fallback to the environment: {answer:?}"
        );
        assert_eq!(app.paths(), ["/mods"]);
    }
    std::fs::write(home.join("app.json"), "{ not json").expect("a broken file");
    let vars = [
        ("SPECULAR_NATIVE_CONFIG_DIR", home.clone()),
        ("SPECULAR_DISCOVERY_FILE", home.join("app.json")),
    ];
    let out = clone_with(&home, &vars, &["tabs"]);
    assert!(
        !out.status.success(),
        "a discovery file that cannot be read: {out:?}"
    );
    assert!(untouched(&home), "{}", said(&out));
    let _ = std::fs::remove_dir_all(&home);
}

/// A discovery file naming a port nothing listens on.
fn nobody_at(discovery: &Path) {
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .and_then(|listener| listener.local_addr())
        .expect("a port")
        .port();
    let file = json!({ "port": port, "secret": "s", "version": specular_api::VERSION });
    std::fs::write(discovery, file.to_string()).expect("discovery");
}

#[test]
fn nothing_listening_where_the_discovery_file_says_is_no_app() {
    let home = home("gone");
    nobody_at(&home.join("app.json"));
    let mut vars = vec![
        ("SPECULAR_NATIVE_CONFIG_DIR", home.clone()),
        ("SPECULAR_DISCOVERY_FILE", home.join("app.json")),
    ];
    vars.extend(no_session(&home));
    let out = clone_with(&home, &vars, &["tabs", "--use"]);
    assert!(out.status.success(), "{out:?}");
    assert!(home.join("mods/my-tabs").is_dir());
    assert!(
        said(&out).contains("The app is not running"),
        "{}",
        said(&out)
    );
    assert!(
        !home.join("specular-session.id").exists(),
        "asking an app that is not there finds no session"
    );
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn a_named_discovery_file_with_no_app_and_no_named_home_writes_nothing() {
    let scratch = home("named-gone");
    // HOME holds a shipped mod, so a fall back to the standard home would
    // find `tabs` there and write the clone.
    let standard = scratch.join("home/Library/Application Support/Specular");
    let xdg = scratch.join("home/.config/Specular");
    for folder in [&standard, &xdg] {
        let tabs = folder.join("mods/tabs");
        std::fs::create_dir_all(&tabs).expect("a standard home");
        std::fs::write(tabs.join("mod.json"), r#"{ "api": 1 }"#).expect("mod.json");
    }
    let listing = |folder: &Path| {
        let mut names: Vec<_> = walk(folder);
        names.sort();
        names
    };
    let before = listing(&scratch.join("home"));
    // Not started yet, then started and quit.
    let missing = scratch.join("not-yet.json");
    let quit = scratch.join("quit.json");
    nobody_at(&quit);
    for discovery in [missing, quit] {
        let mut vars = vec![("SPECULAR_DISCOVERY_FILE", discovery.clone())];
        vars.extend(no_session(&scratch));
        let out = clone_with(&scratch, &vars, &["tabs", "--use"]);
        assert!(!out.status.success(), "{discovery:?}: {out:?}");
        let said = said(&out);
        for want in ["Nothing was written", "SPECULAR_NATIVE_CONFIG_DIR"] {
            assert!(said.contains(want), "{discovery:?} says {want}: {said}");
        }
        assert_eq!(listing(&scratch.join("home")), before, "{said}");
        assert!(!scratch.join("specular-session.id").exists(), "{said}");
    }
    let _ = std::fs::remove_dir_all(&scratch);
}

/// Every path under `folder`, relative to it.
fn walk(folder: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = entry.path();
        found.push(path.strip_prefix(folder).expect("under").to_path_buf());
        if path.is_dir() {
            let inner = walk(&path)
                .into_iter()
                .map(|inner| path.strip_prefix(folder).expect("under").join(inner));
            found.extend(inner);
        }
    }
    found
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

#[test]
fn use_on_a_region_shaped_layout_checks_the_tree_the_app_reads() {
    // A layout in the five-region shape is read by the app as the classic
    // tree, so the clone shows in a block there, not at the file's top.
    for from in ["tabs", "toolbar", "toast"] {
        let scratch = home(&format!("legacy-{from}"));
        let app_home = home(&format!("legacy-{from}-home"));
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
