//! Theme folders on disk (ADR 0063): `<app home>/themes/<name>/` with
//! `layout.json`, `colors.json` when the theme has its own colours, and
//! `mods/<mod>/` for the skin mods only it draws with.
//!
//! - A folder with a `layout.json` is a theme. It wins over a layout file
//!   of its name in `layouts/`, and its colours over a theme file of its
//!   name in `themes/`.
//! - A save that does not read writes the reason to `layout.error` or
//!   `colors.error` beside it and leaves the last good one in force.
//! - The shipped themes are written again on every start, as the shipped
//!   layouts were. Their own mods are written with the mods
//!   (`mods_run.rs`), which keeps a person's edits as the mods folder does.

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::Path;

use specular_interact::{Layout, LayoutFile, SHIPPED_THEMES, ThemeBundle, ThemeFile};

use super::layout_run::{Listing, remove, warn_on};
use crate::persist::write_atomic;

/// A theme folder's layout file.
const LAYOUT: &str = "layout.json";
/// A theme folder's colours.
const COLORS: &str = "colors.json";
/// The folder of a theme's own mods.
const MODS: &str = "mods";

/// Every theme folder in `themes` and what was last seen of it: its
/// layout's and its colours' sizes and times of change, and its mods.
pub(super) fn listing(themes: &Path) -> Listing {
    let mut out = Listing::new();
    for name in folders(themes) {
        let dir = themes.join(&name);
        for file in [LAYOUT, COLORS] {
            if let Ok(meta) = std::fs::metadata(dir.join(file)) {
                out.push((format!("{name}/{file}"), meta.len(), meta.modified().ok()));
            }
        }
        for mod_ in own_mods(&dir) {
            out.push((format!("{name}/{MODS}/{mod_}"), 0, None));
        }
    }
    out
}

/// The names of the folders in `dir` that do not start with a dot, sorted.
fn folders(dir: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out: Vec<String> = (entries.flatten())
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .filter_map(|entry| entry.file_name().to_str().map(str::to_owned))
        .filter(|name| !name.starts_with('.'))
        .collect();
    out.sort();
    out
}

/// The theme in `dir`'s own mods: each folder of its `mods/` with a
/// `mod.json`.
fn own_mods(dir: &Path) -> BTreeSet<String> {
    let mods = dir.join(MODS);
    (folders(&mods).into_iter())
        .filter(|name| {
            mods.join(name)
                .join(specular_interact::mods::FILE)
                .is_file()
        })
        .collect()
}

/// Reads every theme folder in `themes` into `layouts` and `colors`, over
/// what has its name there. `files` keeps each layout's last good read.
pub(super) fn read(
    themes: &Path,
    files: &mut BTreeMap<String, LayoutFile>,
    layouts: &mut BTreeMap<String, Layout>,
    colors: &mut BTreeMap<String, ThemeFile>,
) {
    for name in folders(themes) {
        let dir = themes.join(&name);
        let Ok(text) = std::fs::read_to_string(dir.join(LAYOUT)) else {
            continue;
        };
        let key = format!("themes/{name}");
        let known = files.contains_key(&key);
        let file = (files.entry(key.clone())).or_insert_with(|| LayoutFile::new(Layout::classic()));
        let error = file.read(&text).map(ToString::to_string);
        report(&dir.join("layout.error"), error.as_deref());
        if error.is_some() && !known {
            files.remove(&key);
            continue;
        }
        let Some(file) = files.get(&key) else {
            continue;
        };
        let bundle = ThemeBundle {
            layout: file.layout().clone(),
            colors: read_colors(&dir),
            mods: own_mods(&dir),
        };
        bundle.merge_into(&name, layouts, colors);
    }
}

/// The colours in `dir/colors.json`, writing why beside it when they do
/// not read.
fn read_colors(dir: &Path) -> Option<ThemeFile> {
    let text = std::fs::read_to_string(dir.join(COLORS)).ok()?;
    let read = serde_json::from_str::<ThemeFile>(&text);
    let error = read.as_ref().err().map(ToString::to_string);
    report(&dir.join("colors.error"), error.as_deref());
    read.ok()
}

/// Writes `error` to `path`, or takes away an error written there.
fn report(path: &Path, error: Option<&str>) {
    match error {
        Some(error) => {
            tracing::warn!(path = %path.display(), "theme not read: {error}");
            warn_on(write_atomic(path, &format!("{error}\n")));
        }
        None => remove(path),
    }
}

/// Writes the shipped themes' layouts and colours into `themes`. A
/// shipped theme with no colours of its own has none on disk either.
pub(super) fn write_shipped(themes: &Path) -> io::Result<()> {
    for theme in SHIPPED_THEMES {
        let dir = themes.join(theme.name);
        std::fs::create_dir_all(&dir)?;
        write_atomic(&dir.join(LAYOUT), theme.layout)?;
        match theme.colors {
            Some(text) => write_atomic(&dir.join(COLORS), text)?,
            None => remove(&dir.join(COLORS)),
        }
    }
    Ok(())
}
