//! Which app home `mod clone` writes into, and asking the app to show the
//! layout it pointed at the clone.
//!
//! A running app names its mods folder in `GET /mods`, and its home is the
//! folder that holds it, so a clone lands where the app the CLI talks to
//! will load it, whatever this process's environment says. With no app
//! running, the folder is found as the app finds it
//! (`SPECULAR_NATIVE_CONFIG_DIR`, else Application Support on macOS, else
//! the XDG config folder).

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{Value, json};

use crate::client::Client;

/// How long `--use` waits for the app to list a layout file it has not
/// read yet. The app looks at its layouts folder every half second.
const SWITCH_TRIES: u32 = 15;
const SWITCH_PAUSE: Duration = Duration::from_millis(200);

/// Where a clone goes.
pub(crate) struct Home {
    /// The app's data folder, which holds `mods/` and `layouts/`.
    pub(crate) folder: PathBuf,
    /// The running app whose folder this is, if one answered.
    pub(crate) app: Option<Client>,
    /// The folder `SPECULAR_NATIVE_CONFIG_DIR` named, when a running app
    /// keeps another.
    pub(crate) overridden: Option<PathBuf>,
}

/// The running app's home when one answers with its mods folder, else the
/// one this process's environment names.
pub(crate) fn find() -> Option<Home> {
    if let Some((client, folder)) = running_app() {
        let overridden = named_home().filter(|named| !same_folder(named, &folder));
        return Some(Home {
            folder,
            app: Some(client),
            overridden,
        });
    }
    Some(Home {
        folder: named_home().or_else(standard_home)?,
        app: None,
        overridden: None,
    })
}

/// A running app and its home: the folder holding the mods folder its
/// `GET /mods` names.
fn running_app() -> Option<(Client, PathBuf)> {
    let client = Client::new(None);
    let mods = client.get("/mods").ok()?;
    let folder = PathBuf::from(mods.get("folder")?.as_str()?);
    let home = folder.parent()?.to_path_buf();
    Some((client, home))
}

/// The home `SPECULAR_NATIVE_CONFIG_DIR` names.
fn named_home() -> Option<PathBuf> {
    std::env::var_os("SPECULAR_NATIVE_CONFIG_DIR")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

/// Where the app keeps its data when nothing says otherwise.
fn standard_home() -> Option<PathBuf> {
    let set = |name: &str| std::env::var_os(name).filter(|value| !value.is_empty());
    let home = set("HOME").map(PathBuf::from);
    if cfg!(target_os = "macos") {
        return Some(home?.join("Library/Application Support/Specular"));
    }
    let config = set("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| home.map(|home| home.join(".config")));
    Some(config?.join("Specular"))
}

/// Whether `a` and `b` name one folder, through links.
fn same_folder(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}

/// Asks `app` to show the layout `name` and reads back that it does. A
/// layout file just written is listed once the app has looked at its
/// folder again, so the switch is asked for until it shows or the tries
/// run out.
pub(crate) fn switch_layout(app: &Client, name: &str) -> Result<(), String> {
    let body = json!({ "name": "layout.switch", "args": { "name": name } });
    let mut last = String::new();
    for _ in 0..SWITCH_TRIES {
        app.post("/run", &body)
            .map_err(|error| format!("{error:#}"))?;
        let shown = app
            .get("/state?key=layout")
            .map_err(|error| format!("{error:#}"))?;
        let active = shown.get("name").and_then(Value::as_str).unwrap_or("");
        if active == name {
            return Ok(());
        }
        active.clone_into(&mut last);
        std::thread::sleep(SWITCH_PAUSE);
    }
    Err(format!("the app still shows the `{last}` layout"))
}
