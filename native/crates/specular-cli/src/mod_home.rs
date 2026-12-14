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
//! as the home: an absolute path to a real `mods` folder, not a link.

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
/// absolute path ending in `mods`, a folder there and not a link, whose
/// parent is then the home. The app reports a relative config folder made
/// absolute but not resolved, so `..` may be in it: it is taken away
/// lexically, and only when the folder that leaves is the one the file
/// system reaches, so no `..` steps back out of a link.
fn app_home(folder: Option<&str>) -> Result<PathBuf, String> {
    let Some(reported) = folder.map(Path::new) else {
        return Err("The running app named no mods folder in GET /mods".to_owned());
    };
    let folder = lexical(reported);
    let through_links = |path: &Path| path.canonicalize().ok();
    let plain = reported.is_absolute()
        && folder.as_ref().is_some_and(|folder| {
            through_links(folder).is_some() && through_links(folder) == through_links(reported)
        });
    let folder = folder.unwrap_or_else(|| reported.to_path_buf());
    let named_mods = folder.file_name().is_some_and(|name| name == "mods");
    let real_folder = std::fs::symlink_metadata(&folder).is_ok_and(|meta| meta.is_dir());
    match folder.parent() {
        Some(home) if plain && named_mods && real_folder => Ok(home.to_path_buf()),
        _ => Err(format!(
            "The running app named {} as its mods folder, which is not an absolute path to a \
             `mods` folder",
            reported.display()
        )),
    }
}

/// `path` with each `.` dropped and each `..` taking away the segment
/// before it, or `None` when a `..` would climb above the root.
fn lexical(path: &Path) -> Option<PathBuf> {
    let mut plain = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                if !plain.pop() || plain.as_os_str().is_empty() {
                    return None;
                }
            }
            Component::Prefix(_) | Component::RootDir | Component::Normal(_) => plain.push(part),
        }
    }
    Some(plain)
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

/// Where a layout names a mod: an overlay at its top level by name, a
/// block of its tree by id, or a block with no id by its place in the
/// tree (the index in each `children` on the way down).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Binding {
    Overlay(String),
    Block(String),
    Unnamed(Vec<usize>),
}

impl std::fmt::Display for Binding {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Overlay(name) | Self::Block(name) => f.write_str(name),
            Self::Unnamed(path) => {
                f.write_str("the block at ")?;
                path.iter().try_for_each(|at| write!(f, "/children/{at}"))
            }
        }
    }
}

impl Binding {
    /// The mod the layout `file` shows here, if any.
    fn shown<'a>(&self, file: &'a Value) -> Option<&'a str> {
        let node = match self {
            Self::Overlay(name) => return file.get(name)?.get("mod")?.as_str(),
            Self::Block(id) => block(file, id)?,
            Self::Unnamed(path) => {
                (path.iter()).try_fold(file, |node, at| node.get("children")?.get(*at))?
            }
        };
        node.get("content")?.get("mod")?.as_str()
    }
}

/// Every place the layout `file` shows the mod `name`: its overlays by
/// name, then the blocks of its tree, by id or else by place.
pub(crate) fn bindings_of(file: &Value, name: &str) -> Vec<Binding> {
    let mut found: Vec<Binding> = (file.as_object().into_iter().flatten())
        .filter(|(_, node)| node.get("mod").and_then(Value::as_str) == Some(name))
        .map(|(key, _)| Binding::Overlay(key.clone()))
        .collect();
    blocks_showing(file, name, &mut Vec::new(), &mut found);
    found
}

/// Adds each block under `node`, which is at `path`, that shows `name`.
fn blocks_showing(node: &Value, name: &str, path: &mut Vec<usize>, found: &mut Vec<Binding>) {
    if node
        .get("content")
        .and_then(|content| content.get("mod"))
        .and_then(Value::as_str)
        == Some(name)
    {
        let id = node.get("id").and_then(Value::as_str);
        found.push(id.map_or_else(
            || Binding::Unnamed(path.clone()),
            |id| Binding::Block(id.to_owned()),
        ));
    }
    let children = node.get("children").and_then(Value::as_array);
    for (at, child) in children.into_iter().flatten().enumerate() {
        path.push(at);
        blocks_showing(child, name, path, found);
        path.pop();
    }
}

/// The node with the id `id` in the tree under `node`.
fn block<'a>(node: &'a Value, id: &str) -> Option<&'a Value> {
    if node.get("id").and_then(Value::as_str) == Some(id) {
        return Some(node);
    }
    let children = node.get("children")?.as_array()?;
    children.iter().find_map(|child| block(child, id))
}

/// Asks `app` to show the layout `name` and reads back that the layout it
/// shows is `name` and that each of `bindings` there shows the mod
/// `binds`: the blocks and overlays the file was written to point at it,
/// as the app read them. A layout file just written is read once the app
/// has looked at its folder again, so the switch is asked for until it
/// shows or the tries run out. A theme of the same name shows instead of
/// the file, and a file the app cannot read leaves the last one it read:
/// neither binds the new mod there.
pub(crate) fn switch_layout(
    app: &Client,
    name: &str,
    binds: &str,
    bindings: &[Binding],
) -> Result<(), String> {
    let body = json!({ "name": "layout.switch", "args": { "name": name } });
    let mut last = String::new();
    for _ in 0..SWITCH_TRIES {
        app.post("/run", &body)
            .map_err(|error| format!("{error:#}"))?;
        let shown = app
            .get("/state?key=layout")
            .map_err(|error| format!("{error:#}"))?;
        let active = shown.get("name").and_then(Value::as_str).unwrap_or("");
        let unbound: Vec<String> = (bindings.iter())
            .filter(|binding| binding.shown(&shown["file"]) != Some(binds))
            .map(ToString::to_string)
            .collect();
        if active != name {
            last = format!("The app still shows the `{active}` layout.");
        } else if unbound.is_empty() && !bindings.is_empty() {
            return Ok(());
        } else {
            last = format!(
                "The app shows a `{name}` layout that does not name `{binds}` in {}: a theme \
                 named `{name}` shows instead of the file, or the app could not read the file \
                 (see `{name}.error` beside it).",
                unbound.join(", ")
            );
        }
        std::thread::sleep(SWITCH_PAUSE);
    }
    Err(last)
}
