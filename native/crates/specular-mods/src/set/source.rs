//! Where a mod's source is and when it last changed, which is when
//! [`ModSet`](super::ModSet) loads it again.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// How deep under a mod's folder its source is looked for.
const SOURCE_DEPTH: usize = 4;
/// How often the source of the loaded mods is looked at. The window draws
/// far more often; once in this long is quick enough to feel like a save
/// took.
pub const SOURCE_POLL: Duration = Duration::from_millis(200);

/// When the source of any mod in `folder` (`<app home>/mods`), or of any
/// theme's own mod beside it, last changed, for a window to draw again
/// when a mod needs loading again.
pub fn source_stamp(folder: &Path) -> Option<SystemTime> {
    let themes = newest_source(&themes_folder(folder), SOURCE_DEPTH + 3);
    newest_source(folder, SOURCE_DEPTH + 1).max(themes)
}

/// The themes folder beside the mods folder `folder`: `<app home>/themes`.
fn themes_folder(folder: &Path) -> PathBuf {
    folder.with_file_name("themes")
}

/// The folder of the mod `name` (ADR 0063): a theme's own mod,
/// `<theme>/<mod>`, is `<app home>/themes/<theme>/mods/<mod>`; any other
/// is `folder/<name>`, `folder` being `<app home>/mods`.
pub fn mod_dir(folder: &Path, name: &str) -> PathBuf {
    match specular_interact::split_private(name) {
        Some((theme, name)) => themes_folder(folder).join(theme).join("mods").join(name),
        None => folder.join(name),
    }
}

/// A theme's own mod draws a region and nothing else: tools, items,
/// commands, shapes and sections run in every theme, so they belong to a
/// mod of the mods folder.
pub(super) fn only_skin(name: &str, dir: &Path) -> anyhow::Result<()> {
    if specular_interact::split_private(name).is_none() {
        return Ok(());
    }
    let Ok(manifest) = crate::read_manifest(dir) else {
        return Ok(());
    };
    if manifest.runs_unplaced() {
        anyhow::bail!(
            "a theme's own mod only draws what its layout places it in; move its tools, \
             items, commands, shapes or section to a mod in the mods folder"
        );
    }
    Ok(())
}

/// When the source of the mod in `dir` last changed: its manifest and its
/// scripts, not what its runtime writes into the folder on load.
pub(super) fn stamp(dir: &Path) -> Option<SystemTime> {
    newest_source(dir, SOURCE_DEPTH)
}

fn newest_source(dir: &Path, depth: usize) -> Option<SystemTime> {
    let mut newest = None;
    for entry in std::fs::read_dir(dir).ok()?.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.starts_with('.') || name == "node_modules" {
            continue;
        }
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        let changed = if kind.is_dir() {
            (depth > 0)
                .then(|| newest_source(&entry.path(), depth - 1))
                .flatten()
        } else if is_source(&name) {
            entry.metadata().and_then(|meta| meta.modified()).ok()
        } else {
            None
        };
        newest = newest.max(changed);
    }
    newest
}

/// Whether a file in a mod's folder is source a load reads.
fn is_source(name: &str) -> bool {
    if name == crate::MANIFEST_FILE {
        return true;
    }
    !name.ends_with(".d.ts")
        && (name.rsplit_once('.'))
            .is_some_and(|(_, extension)| matches!(extension, "js" | "mjs" | "ts" | "tsx" | "jsx"))
}
