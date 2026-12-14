//! What `specular mod check` reports beyond a render: an icon name the app
//! has no glyph for, and an `api` lower than what the mod's source uses
//! ([`api`]). Neither stops a mod loading; an unknown icon draws an empty
//! box and an understated `api` only fails on an app too old for the mod.

mod api;
mod lex;
mod names;
mod script;

use std::cell::RefCell;
use std::collections::BTreeSet;

use serde_json::Value;
use specular_interact::Icon;

pub use self::api::{least_api, understated_api};
pub use self::names::{Names, names_used};

/// Names some other icon set uses for one of ours.
const ALIASES: [(&str, &str); 5] = [
    ("x", "close"),
    ("cross", "close"),
    ("add", "plus"),
    ("delete", "trash"),
    ("remove", "trash"),
];

thread_local! {
    /// The icon names drawn on this thread that are no glyph, until taken.
    static UNKNOWN: RefCell<BTreeSet<String>> = const { RefCell::new(BTreeSet::new()) };
    /// The icons drawn on this thread that are no name at all, as JSON,
    /// until taken.
    static MALFORMED: RefCell<BTreeSet<String>> = const { RefCell::new(BTreeSet::new()) };
}

/// The most malformed icons kept untaken: the app's own window never takes
/// them, so a mod drawing a new one each frame cannot grow the set.
const MALFORMED_KEPT: usize = 16;

/// Notes that a mod drew the icon `name`, which is no glyph: a name none
/// of the glyphs has, or a value that is no name (`{"shape": "blob"}`,
/// `3`). A null is no icon given.
pub(crate) fn note_bad_icon(name: &Value) {
    let keep = |names: &RefCell<BTreeSet<String>>, text: String, most: usize| {
        let mut names = names.borrow_mut();
        if names.len() < most {
            names.insert(text);
        }
    };
    match name {
        Value::Null => {}
        Value::String(name) => UNKNOWN.with(|names| {
            if !names.borrow().contains(name) {
                keep(names, name.clone(), usize::MAX);
            }
        }),
        other => MALFORMED.with(|values| keep(values, other.to_string(), MALFORMED_KEPT)),
    }
}

/// The unknown icon names drawn on this thread since the last call.
pub fn take_unknown_icons() -> BTreeSet<String> {
    UNKNOWN.with(|names| std::mem::take(&mut *names.borrow_mut()))
}

/// What is wrong with each icon drawn on this thread since the last call
/// that is no name at all.
pub(crate) fn take_malformed_icons() -> Vec<String> {
    let values = MALFORMED.with(|values| std::mem::take(&mut *values.borrow_mut()));
    (values.into_iter())
        .map(|json| {
            format!(
                "no icon `{json}`: an icon is a name such as `close`, or `{{\"shape\": …}}` \
                 with one of the shape tool's shapes"
            )
        })
        .collect()
}

/// Why `name` is no icon, with the closest names there are; `None` when it
/// is one.
pub fn unknown_icon(name: &str) -> Option<String> {
    let names: Vec<String> = (Icon::NAMED.iter())
        .filter_map(|icon| serde_json::to_value(icon).ok())
        .filter_map(|value| value.as_str().map(str::to_owned))
        .collect();
    if names.iter().any(|known| known == name) {
        return None;
    }
    let mut near: Vec<(usize, &str)> = (names.iter())
        .map(|known| (distance(name, known), known.as_str()))
        .filter(|(far, known)| *far <= known.len().min(name.len()) / 2 + 1)
        .collect();
    near.sort_unstable();
    let aliased = (ALIASES.iter()).filter_map(|(alias, known)| (*alias == name).then_some(*known));
    let closest: Vec<String> = (aliased.chain(near.into_iter().map(|(_, known)| known)))
        .take(3)
        .map(|known| format!("`{known}`"))
        .collect();
    let hint = if closest.is_empty() {
        "the names are under `Icon` in the mod manual".to_owned()
    } else {
        format!("did you mean {}?", closest.join(", "))
    };
    Some(format!("no icon named `{name}`: {hint}"))
}

/// Edits between `a` and `b`, a character each.
fn distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.chars().enumerate() {
        let mut diagonal = row[0];
        row[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let above = row[j + 1];
            row[j + 1] = (diagonal + usize::from(x != *y))
                .min(above + 1)
                .min(row[j] + 1);
            diagonal = above;
        }
    }
    row[b.len()]
}
