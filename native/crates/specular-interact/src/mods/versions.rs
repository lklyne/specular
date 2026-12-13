//! Which mod API revision added each feature a mod can be seen to use,
//! for `specular mod check`: the history behind the [`API`](super::API)
//! table, as data. Plain functions over names and parsed JSON, no I/O.

use std::fmt;

use serde_json::Value;

use super::manifest::ApiVersion;

/// Something a mod's source names that the mod API added after 1.0, as
/// `specular mod check` finds it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Feature<'a> {
    /// A name imported from the `specular` module.
    Import(&'a str),
    /// A command run by its name; in [`ADDED`], one ending in `.` is every
    /// command under it.
    Command(&'a str),
    /// An argument of a command, by its key, written in an object literal:
    /// in [`ADDED`], with `Some(value)` only that string value of it.
    Arg(&'a str, &'a str, Option<&'a str>),
    /// A command run with every argument written out, none of them this
    /// key: the version that let the argument be left out.
    Without(&'a str, &'a str),
    /// A state key read by its name; in [`ADDED`], one ending in `/` is
    /// every key under it.
    Key(&'a str),
    /// A key present in `mod.json`, as a path: `tools`, `tools[].group`,
    /// `items.web`.
    Manifest(&'a str),
}

impl Feature<'_> {
    /// Whether `used`, a name as a mod's source writes it, is this feature.
    fn covers(self, used: Feature<'_>) -> bool {
        let under = |whole: &str, name: &str, sep: char| {
            if whole.ends_with(sep) {
                name.starts_with(whole)
            } else {
                name == whole
            }
        };
        match (self, used) {
            (Self::Import(whole), Feature::Import(name))
            | (Self::Manifest(whole), Feature::Manifest(name)) => whole == name,
            (Self::Command(whole), Feature::Command(name)) => under(whole, name, '.'),
            (Self::Arg(command, key, value), Feature::Arg(used, used_key, used_value)) => {
                command == used && key == used_key && (value.is_none() || value == used_value)
            }
            (Self::Without(command, key), Feature::Without(used, used_key)) => {
                command == used && key == used_key
            }
            (Self::Key(whole), Feature::Key(name)) => under(whole, name, '/'),
            _ => false,
        }
    }
}

impl fmt::Display for Feature<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Command(name) if name.ends_with('.') => write!(f, "the `{name}*` commands"),
            Self::Import(name) | Self::Command(name) => write!(f, "`{name}`"),
            Self::Arg(command, key, Some(value)) => {
                write!(f, "`{command}` with `{key}: \"{value}\"`")
            }
            Self::Arg(command, key, None) => write!(f, "`{command}` with `{key}`"),
            Self::Without(command, key) => write!(f, "`{command}` without `{key}`"),
            Self::Key(name) => write!(f, "the `{name}` key"),
            Self::Manifest(name) => write!(f, "`{name}` in mod.json"),
        }
    }
}

/// The revision of generation 1 that added each feature a mod's source
/// can be seen to name, by the revision in force when it landed. A
/// command's argument is here only where the version added it to a
/// command that was there before, and an argument left out only where a
/// version made it optional. What a version added to a value
/// (`tool.set {tool: "<mod>/<tool>"}`, `ui.hide {id: <layout node id>}`)
/// or to a key's fields (`title` in `panels/sidebar`, `draft` in
/// `chat/context`) is not in it.
pub const ADDED: &[(Feature<'static>, u32)] = &[
    (Feature::Manifest("items"), 1),
    (Feature::Manifest("tools"), 1),
    (Feature::Manifest("commands"), 1),
    (Feature::Key("canvas/mod_items"), 1),
    (Feature::Key("tool"), 1),
    (Feature::Key("call"), 1),
    (Feature::Arg("item.add", "kind", Some("mod")), 1),
    (Feature::Arg("item.add", "mod", None), 1),
    (Feature::Arg("item.add", "props", None), 1),
    (Feature::Arg("item.add", "width", None), 1),
    (Feature::Arg("item.add", "height", None), 1),
    (Feature::Command("item.set"), 1),
    (Feature::Command("item.draw"), 1),
    (Feature::Command("tool.preview"), 1),
    (Feature::Command("mods.install"), 1),
    (Feature::Command("layout.switch"), 2),
    (Feature::Command("overlay.open"), 2),
    (Feature::Command("overlay.close"), 2),
    (Feature::Command("chat."), 2),
    (Feature::Without("item.add", "x"), 2),
    (Feature::Without("item.add", "y"), 2),
    (Feature::Command("window.close"), 2),
    (Feature::Command("window.zoom"), 2),
    (Feature::Import("openOverlay"), 2),
    (Feature::Import("closeOverlay"), 2),
    (Feature::Import("look"), 2),
    (Feature::Import("Field"), 2),
    (Feature::Import("Pattern"), 2),
    (Feature::Import("Swatch"), 2),
    (Feature::Manifest("tools[].group"), 2),
    (Feature::Key("layouts"), 2),
    (Feature::Key("look"), 2),
    (Feature::Key("overlays"), 2),
    (Feature::Key("panels/sidebar"), 2),
    (Feature::Key("panels/chat"), 2),
    (Feature::Key("selection"), 2),
    (Feature::Key("canvas/items"), 2),
    (Feature::Key("canvas/info"), 2),
    (Feature::Key("chat/threads"), 3),
    (Feature::Key("chat/context"), 3),
    (Feature::Key("chat/thread/"), 3),
    (Feature::Arg("chat.new-thread", "id", None), 3),
    (Feature::Arg("chat.new-thread", "open", None), 3),
    (Feature::Arg("chat.send", "thread", None), 3),
    (Feature::Arg("chat.send", "images", None), 3),
    (Feature::Arg("chat.stop", "thread", None), 3),
    (Feature::Import("Composer"), 3),
    (Feature::Import("Popover"), 3),
    (Feature::Manifest("commands[].chat"), 3),
    (Feature::Manifest("shapes"), 4),
    (Feature::Command("shape.set"), 4),
    (Feature::Arg("item.add", "shape", None), 4),
    (Feature::Key("agents"), 5),
    (Feature::Command("view.follow"), 5),
    (Feature::Import("Material"), 5),
    (Feature::Manifest("tools[].stroke"), 6),
    (Feature::Command("tool.stroke"), 6),
    (Feature::Key("projects"), 7),
    (Feature::Command("project."), 7),
    (Feature::Arg("canvas.new", "project", None), 7),
    (Feature::Manifest("section"), 8),
    (Feature::Manifest("starts_off"), 8),
    (Feature::Import("SidebarSections"), 8),
    (Feature::Command("menu.open"), 9),
    (Feature::Command("overlay.hover"), 10),
    (Feature::Command("overlay.unhover"), 10),
    (Feature::Import("Tip"), 11),
    (Feature::Import("corner"), 14),
    (Feature::Command("chat.drop-draft"), 15),
    (Feature::Arg("overlay.open", "dismiss", None), 15),
    (Feature::Command("share.generate"), 15),
    (Feature::Import("Spinner"), 15),
];

/// The version that added `used`, or `None` when it was there from 1.0 or
/// [`ADDED`] does not list it. The latest match wins: `chat.drop-draft` is
/// 1.15 though `chat.*` is 1.2.
pub fn added_in(used: Feature<'_>) -> Option<ApiVersion> {
    (ADDED.iter())
        .filter(|(known, _)| known.covers(used))
        .map(|(_, revision)| ApiVersion {
            generation: 1,
            revision: *revision,
        })
        .max()
}

/// Every key present in a `mod.json`, as [`Feature::Manifest`] paths: its
/// own keys, and those of each of its `tools`, `commands` and `shapes` and
/// of its `items`. A key is there however empty or false its value: an
/// app older than the key refuses the file for having it at all.
pub fn manifest_keys(manifest: &Value) -> Vec<String> {
    let Some(top) = manifest.as_object() else {
        return Vec::new();
    };
    let mut keys: Vec<String> = top.keys().cloned().collect();
    for list in ["tools", "commands", "shapes"] {
        let entries = (top.get(list).and_then(Value::as_array).into_iter()).flatten();
        let inner = entries
            .filter_map(Value::as_object)
            .flat_map(|entry| entry.keys());
        keys.extend(inner.map(|key| format!("{list}[].{key}")));
    }
    let items =
        (top.get("items").and_then(Value::as_object).into_iter()).flat_map(|items| items.keys());
    keys.extend(items.map(|key| format!("items.{key}")));
    keys.sort_unstable();
    keys.dedup();
    keys
}

/// The keys of a command's arguments as written, each with its value when
/// that is a string.
pub type ArgKeys = Vec<(String, Option<String>)>;

/// The commands a `mod.json`'s `palette` runs, each with its `args`' keys.
pub fn palette_runs(manifest: &Value) -> Vec<(String, ArgKeys)> {
    let entries = (manifest
        .get("palette")
        .and_then(Value::as_array)
        .into_iter())
    .flatten();
    entries
        .filter_map(|entry| {
            let run = entry.get("run")?.as_str()?.to_owned();
            let args = (entry.get("args").and_then(Value::as_object).into_iter()).flatten();
            let args = args
                .map(|(key, value)| (key.clone(), value.as_str().map(str::to_owned)))
                .collect();
            Some((run, args))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{Feature, added_in, manifest_keys};

    fn revision(feature: Feature<'_>) -> Option<u32> {
        added_in(feature).map(|version| version.revision)
    }

    #[test]
    fn a_command_is_dated_apart_from_the_arguments_added_later() {
        assert_eq!(revision(Feature::Command("item.add")), None);
        assert_eq!(
            revision(Feature::Arg("item.add", "kind", Some("sticky"))),
            None
        );
        assert_eq!(
            revision(Feature::Arg("item.add", "kind", Some("mod"))),
            Some(1)
        );
        assert_eq!(revision(Feature::Command("chat.new-thread")), Some(2));
        assert_eq!(
            revision(Feature::Arg("chat.new-thread", "id", None)),
            Some(3)
        );
        assert_eq!(revision(Feature::Command("chat.drop-draft")), Some(15));
        assert_eq!(revision(Feature::Key("chat/thread/t1")), Some(3));
    }

    #[test]
    fn a_manifest_key_counts_however_empty() {
        let manifest = json!({ "api": 1, "title": "T", "starts_off": false, "tools": [],
            "commands": [{ "name": "c", "title": "C", "chat": false }], "items": { "web": "a.html" } });
        assert_eq!(
            manifest_keys(&manifest),
            [
                "api",
                "commands",
                "commands[].chat",
                "commands[].name",
                "commands[].title",
                "items",
                "items.web",
                "starts_off",
                "title",
                "tools"
            ]
        );
    }
}
