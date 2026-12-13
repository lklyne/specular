//! Where a mod's source is and a fingerprint of it, which, when it moves,
//! is when [`ModSet`](super::ModSet) loads it again.

use std::hash::{DefaultHasher, Hash as _, Hasher as _};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// How deep under a mod's folder its source is looked for.
const SOURCE_DEPTH: usize = 4;
/// How often the source of the loaded mods is looked at. The window draws
/// far more often; once in this long is quick enough to feel like a save
/// took.
pub const SOURCE_POLL: Duration = Duration::from_millis(200);

/// A fingerprint of a mod's source: the path, size and modification time
/// of each of its files. Any of them moving moves it, an older file put
/// back included, which the newest time alone would miss.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SourceStamp(u64);

/// The fingerprint of the source of every mod in `folder` (`<app
/// home>/mods`) and of every theme's own mod beside it, for a window to
/// draw again when a mod needs loading again.
pub fn source_stamp(folder: &Path) -> SourceStamp {
    let mut hasher = DefaultHasher::new();
    fingerprint(folder, SOURCE_DEPTH + 1, &mut hasher);
    fingerprint(&themes_folder(folder), SOURCE_DEPTH + 3, &mut hasher);
    SourceStamp(hasher.finish())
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

/// The fingerprint of the source of the mod in `dir`: its manifest and its
/// scripts, not what its runtime writes into the folder on load.
pub(super) fn stamp(dir: &Path) -> SourceStamp {
    let mut hasher = DefaultHasher::new();
    fingerprint(dir, SOURCE_DEPTH, &mut hasher);
    SourceStamp(hasher.finish())
}

/// Adds each source file under `dir`, `depth` folders deep, to `hasher`,
/// in name order.
fn fingerprint(dir: &Path, depth: usize, hasher: &mut DefaultHasher) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<_> = entries.flatten().collect();
    entries.sort_by_key(std::fs::DirEntry::file_name);
    for entry in entries {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.starts_with('.') || name == "node_modules" {
            continue;
        }
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_dir() {
            if depth > 0 {
                name.hash(hasher);
                fingerprint(&entry.path(), depth - 1, hasher);
            }
        } else if is_source(&name)
            && let Ok(meta) = entry.metadata()
        {
            name.hash(hasher);
            meta.len().hash(hasher);
            meta.modified().ok().hash(hasher);
        }
    }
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
