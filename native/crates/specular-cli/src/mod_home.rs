//! Which app home `mod clone` writes into, and asking the app to show the
//! layout it pointed at the clone.
//!
//! | Discovery file | App | `SPECULAR_NATIVE_CONFIG_DIR` | Home |
//! |---|---|---|---|
//! | any | answers with its mods folder | unset, or that app's home | the app's |
//! | any | answers with its mods folder | another folder | refused |
//! | any | answers without a usable mods folder | any | refused |
//! | unreadable or another API version | — | any | refused |
//! | the default one, missing | none | set | the one it names |
//! | the default one, missing | none | unset | Application Support (macOS), else the XDG config folder |
//! | the default one | not listening | as above | as above |
//! | named by `SPECULAR_DISCOVERY_FILE`, missing | none | set | the one it names |
//! | named by `SPECULAR_DISCOVERY_FILE`, missing | none | unset | refused |
//! | named by `SPECULAR_DISCOVERY_FILE` | not listening | set / unset | the one it names / refused |
//!
//! A discovery file named on purpose points at one app, perhaps a
//! disposable one still starting or just quit, so its absence is not "no
//! app": falling back to the standard home would write into the person's
//! real installation. Only `SPECULAR_NATIVE_CONFIG_DIR` says where to go
//! then. A running app's mods folder is checked before its parent is taken
//! as the home: an absolute, plain path to a real `mods` folder, not a link.

use std::path::{Component, Path, PathBuf};
use std::time::Duration;

use serde_json::{Value, json};

use crate::client::{self, Client};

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
}

/// The running app's home, else with no app running the one this
/// process's environment names. A destination that is not certain is the
/// reason nothing can be written.
pub(crate) fn find() -> Result<Home, String> {
    let named = named_home();
    let absent = match running_app()? {
        Running::App(client, folder) => {
            if let Some(named) = named.filter(|named| !same_folder(named, &folder)) {
                return Err(format!(
                    "The running app keeps its data in {}, but SPECULAR_NATIVE_CONFIG_DIR names {}. \
                     Nothing was written. Unset SPECULAR_NATIVE_CONFIG_DIR to clone into the running \
                     app, or set SPECULAR_DISCOVERY_FILE to the discovery file of the app that uses {}.",
                    folder.display(),
                    named.display(),
                    named.display()
                ));
            }
            return Ok(Home {
                folder,
                app: Some(*client),
            });
        }
        Running::None(absent) => absent,
    };
    if let Some(folder) = named {
        return Ok(Home { folder, app: None });
    }
    if client::discovery_is_named() {
        return Err(format!(
            "SPECULAR_DISCOVERY_FILE names an app, but {absent}: it may be starting or have \
             quit. Nothing was written. Start that app and retry, or set \
             SPECULAR_NATIVE_CONFIG_DIR to the home to clone into with no app running."
        ));
    }
    let folder = standard_home().ok_or_else(|| {
        "No home folder to find the app's mods in. Set SPECULAR_NATIVE_CONFIG_DIR.".to_owned()
    })?;
    Ok(Home { folder, app: None })
}

/// What the discovery file led to.
enum Running {
    /// An app answered, and this is its home.
    App(Box<Client>, PathBuf),
    /// No app is running there, and why that is known.
    None(String),
}

/// The app the discovery file names and its home, the folder holding the
/// mods folder its `GET /mods` names. The discovery file is read once, so
/// every later request goes to this app.
fn running_app() -> Result<Running, String> {
    let refused = |why: String| {
        format!(
            "{why}. Nothing was written. Quit that app, or set SPECULAR_DISCOVERY_FILE to the app to clone into."
        )
    };
    let discovery = match client::read_discovery() {
        Ok(Some(discovery)) => discovery,
        Ok(None) => {
            let path = client::discovery_path().map_or_else(
                || "no discovery file".to_owned(),
                |path| path.display().to_string(),
            );
            return Ok(Running::None(format!("there is no {path}")));
        }
        Err(error) => {
            return Err(refused(format!(
                "The discovery file cannot be used ({error:#})"
            )));
        }
    };
    let client = Client::pinned(discovery);
    let mods = match client.get("/mods") {
        Ok(mods) => mods,
        Err(error) if client::unreachable(&error) => {
            return Ok(Running::None(format!("{error:#}")));
        }
        Err(error) => {
            return Err(refused(format!(
                "The running app did not say where its mods are ({error:#})"
            )));
        }
    };
    let home = app_home(mods.get("folder").and_then(Value::as_str)).map_err(refused)?;
    Ok(Running::App(Box::new(client), home))
}

/// The home holding `folder`, the mods folder an app reported: an
/// absolute path of plain segments ending in `mods`, a folder there and
/// not a link, whose parent is then the home.
fn app_home(folder: Option<&str>) -> Result<PathBuf, String> {
    let Some(folder) = folder.map(Path::new) else {
        return Err("The running app named no mods folder in GET /mods".to_owned());
    };
    let plain = folder.is_absolute()
        && (folder.components())
            .all(|part| matches!(part, Component::RootDir | Component::Normal(_)));
    let named_mods = folder.file_name().is_some_and(|name| name == "mods");
    let real_folder = std::fs::symlink_metadata(folder).is_ok_and(|meta| meta.is_dir());
    match folder.parent() {
        Some(home) if plain && named_mods && real_folder => Ok(home.to_path_buf()),
        _ => Err(format!(
            "The running app named {} as its mods folder, which is not an absolute path to a \
             `mods` folder",
            folder.display()
        )),
    }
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

/// Whether `a` and `b` name one folder, through links. A relative path is
/// read from this process's working directory.
fn same_folder(a: &Path, b: &Path) -> bool {
    let resolve = |path: &Path| {
        path.canonicalize()
            .or_else(|_| std::path::absolute(path))
            .unwrap_or_else(|_| path.to_path_buf())
    };
    resolve(a) == resolve(b)
}

/// Asks `app` to show the layout `name` and reads back that the layout it
/// shows is `name` and binds the mod `binds`. A layout file just written
/// is read once the app has looked at its folder again, so the switch is
/// asked for until it shows or the tries run out. A theme of the same name
/// shows instead of the file, and a file the app cannot read leaves the
/// last one it read: neither binds the new mod.
pub(crate) fn switch_layout(app: &Client, name: &str, binds: &str) -> Result<(), String> {
    let body = json!({ "name": "layout.switch", "args": { "name": name } });
    let mut last = String::new();
    for _ in 0..SWITCH_TRIES {
        app.post("/run", &body)
            .map_err(|error| format!("{error:#}"))?;
        let shown = app
            .get("/state?key=layout")
            .map_err(|error| format!("{error:#}"))?;
        let active = shown.get("name").and_then(Value::as_str).unwrap_or("");
        if active != name {
            last = format!("The app still shows the `{active}` layout.");
        } else if names_mod(&shown["file"], binds) {
            return Ok(());
        } else {
            last = format!(
                "The app shows a `{name}` layout that does not name `{binds}`: a theme named \
                 `{name}` shows instead of the file, or the app could not read the file (see \
                 `{name}.error` beside it)."
            );
        }
        std::thread::sleep(SWITCH_PAUSE);
    }
    Err(last)
}

/// Whether some block or overlay in the layout `node` shows the mod `name`.
fn names_mod(node: &Value, name: &str) -> bool {
    match node {
        Value::Object(object) => {
            object.get("mod").and_then(Value::as_str) == Some(name)
                || object.values().any(|value| names_mod(value, name))
        }
        Value::Array(items) => items.iter().any(|value| names_mod(value, name)),
        _ => false,
    }
}
