//! Which home a clone goes into: the running app's, the environment's
//! with no app running, and none when that is not certain.

use std::path::{Path, PathBuf};

use serde_json::json;

use crate::fake_app::FakeApp;
use crate::{clone_with, home, mods_in, read, routes, said, untouched};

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
