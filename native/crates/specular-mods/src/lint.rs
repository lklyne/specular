//! What `specular mod check` reports beyond a render: an icon name the app
//! has no glyph for, and an `api` lower than what the mod's source uses
//! ([`api`]). Neither stops a mod loading; an unknown icon draws an empty
//! box and an understated `api` only fails on an app too old for the mod.

mod api;
mod lex;
mod script;

use std::cell::RefCell;
use std::collections::BTreeSet;

use specular_interact::Icon;

pub use self::api::{least_api, understated_api};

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
}

/// Notes that a mod drew the icon `name`, which is no glyph.
pub(crate) fn note_unknown_icon(name: &str) {
    UNKNOWN.with(|names| {
        if !names.borrow().contains(name) {
            names.borrow_mut().insert(name.to_owned());
        }
    });
}

/// The unknown icon names drawn on this thread since the last call.
pub fn take_unknown_icons() -> BTreeSet<String> {
    UNKNOWN.with(|names| std::mem::take(&mut *names.borrow_mut()))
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
