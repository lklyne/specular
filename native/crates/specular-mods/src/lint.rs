//! What `specular mod check` reports beyond a render: an icon name the app
//! has no glyph for, and an `api` lower than what the mod's source uses.
//! Neither stops a mod loading; an unknown icon draws an empty box and an
//! understated `api` only fails on an app too old for the mod.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::path::Path;

use specular_interact::Icon;
use specular_interact::mods::{ApiVersion, Feature, ModManifest, added_in};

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

/// Each feature in [`specular_interact::mods::ADDED`] that the mod in `dir`
/// uses past the `api` its manifest declares, as `declares api X, uses F
/// from Y`. It sees `mod.json`'s keys and, in each `.js` file of the
/// folder, the names imported from `specular` and the commands and keys
/// named by a literal in `run("…")` and `state("…")`.
pub fn understated_api(dir: &Path, manifest: &ModManifest) -> Vec<String> {
    let sources = scripts(dir);
    let mut used: Vec<Feature<'_>> = manifest.keys().into_iter().map(Feature::Manifest).collect();
    for source in &sources {
        used.extend(imports(source).map(Feature::Import));
        used.extend(literals(source, "run").map(Feature::Command));
        used.extend(literals(source, "state").map(Feature::Key));
    }
    let mut over: Vec<(ApiVersion, String)> = (used.into_iter())
        .filter_map(|feature| Some((added_in(feature)?, feature)))
        .filter(|(added, _)| *added > manifest.api)
        .map(|(added, feature)| (added, format!("uses {feature} from {added}")))
        .collect();
    over.sort_unstable_by(|a, b| b.cmp(a));
    over.dedup();
    let declared = manifest.api;
    (over.into_iter())
        .map(|(_, uses)| format!("declares api {declared}, {uses}"))
        .collect()
}

/// The text of each `.js` file under `dir`, but in `node_modules` or a
/// folder whose name starts with a dot.
fn scripts(dir: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return out;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if path.is_dir() {
            if !name.starts_with('.') && name != "node_modules" {
                out.extend(scripts(&path));
            }
        } else if path.extension().is_some_and(|ext| ext == "js")
            && let Ok(text) = std::fs::read_to_string(&path)
        {
            out.push(text);
        }
    }
    out
}

/// The names `source` imports from `specular`, by `import { a, b as c }
/// from "specular"`.
fn imports(source: &str) -> impl Iterator<Item = &str> {
    source.match_indices("import").flat_map(|(at, _)| {
        let rest = &source[at + "import".len()..];
        let names = rest
            .trim_start()
            .strip_prefix('{')
            .and_then(|rest| rest.split_once('}'))
            .filter(|(_, after)| {
                let after = after.trim_start();
                ["\"specular\"", "'specular'"].iter().any(|module| {
                    after
                        .strip_prefix("from")
                        .is_some_and(|from| from.trim_start().starts_with(module))
                })
            })
            .map_or("", |(names, _)| names);
        names
            .split(',')
            .map(|name| name.split(" as ").next().unwrap_or_default().trim())
            .filter(|name| !name.is_empty())
    })
}

/// The string literals `source` passes first to `function(`.
fn literals<'s>(source: &'s str, function: &str) -> impl Iterator<Item = &'s str> {
    let call = format!("{function}(");
    let starts: Vec<usize> = (source.match_indices(&call))
        .filter(|(at, _)| {
            source[..*at]
                .chars()
                .next_back()
                .is_none_or(|before| !(before.is_alphanumeric() || before == '_' || before == '.'))
        })
        .map(|(at, _)| at + call.len())
        .collect();
    starts.into_iter().filter_map(move |at| {
        let rest = source[at..].trim_start();
        let quote = rest
            .chars()
            .next()
            .filter(|c| matches!(c, '"' | '\'' | '`'))?;
        let body = &rest[1..];
        body.find(quote).map(|end| &body[..end])
    })
}
