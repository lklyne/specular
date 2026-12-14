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

/// How much of a fingerprint's files is read and hashed whole: the first
/// files in name order up to this many bytes, the rest by size and time
/// alone. A mod's own fingerprint is taken on the window's thread, so it
/// reads little; the whole folder's off it.
const MOD_CONTENT: u64 = 256 * 1024;
const FOLDER_CONTENT: u64 = 4 * 1024 * 1024;

/// A fingerprint of a mod's source: the path, size and modification time
/// of each of its files, and the bytes of the first of them up to a
/// budget. Any of them moving moves it, an older file put back included,
/// which the newest time alone would miss, and an edit that keeps a small
/// file's size and time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SourceStamp(u64);

/// The fingerprint of the source of every mod in `folder` (`<app
/// home>/mods`) and of every theme's own mod beside it, for a window to
/// draw again when a mod needs loading again.
pub fn source_stamp(folder: &Path) -> SourceStamp {
    let mut hasher = DefaultHasher::new();
    let mut budget = FOLDER_CONTENT;
    fingerprint(folder, SOURCE_DEPTH + 1, &mut budget, &mut hasher);
    fingerprint(
        &themes_folder(folder),
        SOURCE_DEPTH + 3,
        &mut budget,
        &mut hasher,
    );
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
    let mut budget = MOD_CONTENT;
    fingerprint(dir, SOURCE_DEPTH, &mut budget, &mut hasher);
    SourceStamp(hasher.finish())
}

/// Adds each source file under `dir`, `depth` folders deep, to `hasher`,
/// in name order, each by its path from `dir`, so a file moved between
/// folders moves the fingerprint. A regular file is read whole when it
/// fits in what is left of `budget`; a link is taken by the size and time
/// of what it names and never opened, and anything else (a pipe, a socket)
/// by its name alone, so a look never waits on one.
fn fingerprint(dir: &Path, depth: usize, budget: &mut u64, hasher: &mut DefaultHasher) {
    walk(dir, Path::new(""), depth, budget, hasher);
}

fn walk(dir: &Path, at: &Path, depth: usize, budget: &mut u64, hasher: &mut DefaultHasher) {
    let Ok(entries) = std::fs::read_dir(dir.join(at)) else {
        return;
    };
    let mut entries: Vec<_> = entries.flatten().collect();
    entries.sort_by_key(std::fs::DirEntry::file_name);
    for entry in entries {
        let name = entry.file_name();
        let shown = name.to_string_lossy();
        if shown.starts_with('.') || shown == "node_modules" {
            continue;
        }
        let path = at.join(&name);
        let Ok(meta) = std::fs::symlink_metadata(entry.path()) else {
            continue;
        };
        if meta.is_dir() {
            if depth > 0 {
                (0_u8, &path).hash(hasher);
                walk(dir, &path, depth - 1, budget, hasher);
            }
            continue;
        }
        if !is_source(&shown) {
            continue;
        }
        (1_u8, &path).hash(hasher);
        let file = meta.file_type();
        let meta = if file.is_symlink() {
            std::fs::metadata(entry.path()).ok()
        } else {
            Some(meta)
        };
        let Some(meta) = meta else {
            continue;
        };
        meta.len().hash(hasher);
        meta.modified().ok().hash(hasher);
        if file.is_file() && meta.len() <= *budget {
            read_into(&entry.path(), budget, hasher);
        }
    }
}

/// Hashes the bytes of the regular file at `path`, at most `budget` of
/// them, and takes what was read from `budget`. A file that turned into a
/// link or a pipe since it was looked at is not read.
fn read_into(path: &Path, budget: &mut u64, hasher: &mut DefaultHasher) {
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::custom_flags(
        &mut options,
        libc::O_NOFOLLOW | libc::O_NONBLOCK,
    );
    let Ok(file) = options.open(path) else {
        return;
    };
    if !file.metadata().is_ok_and(|meta| meta.is_file()) {
        return;
    }
    let mut bytes = Vec::new();
    if std::io::Read::read_to_end(&mut std::io::Read::take(file, *budget), &mut bytes).is_ok() {
        *budget -= bytes.len() as u64;
        bytes.hash(hasher);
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
