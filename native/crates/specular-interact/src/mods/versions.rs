//! Which mod API revision added each feature a mod can be seen to use,
//! for `specular mod check`: the history behind the [`API`](super::API)
//! table, as data. Plain functions over names, no I/O.

use std::fmt;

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
    /// A state key read by its name; in [`ADDED`], one ending in `/` is
    /// every key under it.
    Key(&'a str),
    /// A key of `mod.json`, or of a tool in it (`tools[].group`).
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
            Self::Key(name) => write!(f, "the `{name}` key"),
            Self::Manifest(name) => write!(f, "`{name}` in mod.json"),
        }
    }
}

/// The revision of generation 1 that added each feature a mod's source
/// can be seen to name: the [`API`] table's functions, components,
/// commands, state keys and `mod.json` keys. What a feature does with
/// its arguments or fields (`item.add {kind: mod}`, `chat.send {thread}`,
/// `menu.open {target: canvas}`, `hoverColor` on `Icon`, `title` in
/// `panels/sidebar`, a block's `material`) is not in it.
pub const ADDED: &[(Feature<'static>, u32)] = &[
    (Feature::Manifest("items"), 1),
    (Feature::Manifest("tools"), 1),
    (Feature::Manifest("commands"), 1),
    (Feature::Key("canvas/mod_items"), 1),
    (Feature::Key("tool"), 1),
    (Feature::Key("call"), 1),
    (Feature::Command("item.add"), 1),
    (Feature::Command("item.set"), 1),
    (Feature::Command("item.draw"), 1),
    (Feature::Command("tool.preview"), 1),
    (Feature::Command("mods.install"), 1),
    (Feature::Command("layout.switch"), 2),
    (Feature::Command("overlay.open"), 2),
    (Feature::Command("overlay.close"), 2),
    (Feature::Command("chat."), 2),
    (Feature::Import("openOverlay"), 2),
    (Feature::Import("closeOverlay"), 2),
    (Feature::Import("Field"), 2),
    (Feature::Manifest("group"), 2),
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
    (Feature::Command("chat.new-thread"), 3),
    (Feature::Import("Composer"), 3),
    (Feature::Manifest("shapes"), 4),
    (Feature::Command("shape.set"), 4),
    (Feature::Key("agents"), 5),
    (Feature::Command("view.follow"), 5),
    (Feature::Manifest("stroke"), 6),
    (Feature::Command("tool.stroke"), 6),
    (Feature::Key("projects"), 7),
    (Feature::Command("project."), 7),
    (Feature::Manifest("section"), 8),
    (Feature::Manifest("starts_off"), 8),
    (Feature::Import("SidebarSections"), 8),
    (Feature::Command("overlay.hover"), 10),
    (Feature::Command("overlay.unhover"), 10),
    (Feature::Import("Tip"), 11),
    (Feature::Import("corner"), 14),
    (Feature::Command("chat.drop-draft"), 15),
];

/// The version that added `used`, or `None` when it was there from 1.0 or
/// [`ADDED`] does not list it. The latest match wins: `chat.new-thread` is
/// 1.3 though `chat.*` is 1.2.
pub fn added_in(used: Feature<'_>) -> Option<ApiVersion> {
    (ADDED.iter())
        .filter(|(known, _)| known.covers(used))
        .map(|(_, revision)| ApiVersion {
            generation: 1,
            revision: *revision,
        })
        .max()
}
