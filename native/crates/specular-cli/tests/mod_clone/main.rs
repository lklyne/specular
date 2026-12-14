//! `specular mod clone`: a copy of a mod the app never writes over, the
//! layout pointed at it with `--use` ([`layout`]), and which home it goes
//! into ([`which_home`]): the running app's, the environment's with no app
//! running, and none when that is not certain.

#![expect(clippy::expect_used, reason = "a test fails by panicking")]

mod fake_app;
mod layout;
mod which_home;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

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
