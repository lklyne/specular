//! The JSON files a clone reads and writes. Each is written whole through
//! a staging file beside it that the clone makes itself, so a link or
//! another file's second name left at that place is never written
//! through; and a layout is replaced only while it still holds what was
//! read from it.

use std::io::Write as _;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

/// The JSON object in `bytes`, read from `path`.
fn parse(path: &Path, bytes: &[u8]) -> Result<Map<String, Value>, String> {
    match serde_json::from_slice(bytes) {
        Ok(Value::Object(object)) => Ok(object),
        Ok(_) => Err(format!("{} is not a JSON object", path.display())),
        Err(error) => Err(format!("{}: {error}", path.display())),
    }
}

/// The bytes at `path`, or `None` when nothing is there.
fn bytes_at(path: &Path) -> Result<Option<Vec<u8>>, String> {
    match std::fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!("reading {}: {error}", path.display())),
    }
}

/// Reads a JSON object from `path`.
pub(super) fn read_object(path: &Path) -> Result<Map<String, Value>, String> {
    read_with_bytes(path).map(|(object, _)| object)
}

/// Reads a JSON object from `path`, with the bytes it was read from.
pub(super) fn read_with_bytes(path: &Path) -> Result<(Map<String, Value>, Vec<u8>), String> {
    let bytes =
        std::fs::read(path).map_err(|error| format!("reading {}: {error}", path.display()))?;
    Ok((parse(path, &bytes)?, bytes))
}

/// Where `path` is written before it takes its name.
fn staging(path: &Path) -> PathBuf {
    path.with_extension("writing")
}

/// Takes away a staging file an earlier write left behind for `path`, as
/// long as it is a plain file: removing it leaves any other name it has
/// as it was. Anything else there (a link, a folder) is refused.
pub(super) fn clear_staging(path: &Path) -> Result<(), String> {
    let staged = staging(path);
    match std::fs::symlink_metadata(&staged) {
        Ok(meta) if meta.is_file() => std::fs::remove_file(&staged)
            .map_err(|error| format!("removing {}: {error}", staged.display())),
        Ok(_) => Err(format!(
            "{} is there and is no plain file, so {} was not written. Move it away and try again.",
            staged.display(),
            path.display()
        )),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(format!("reading {}: {error}", staged.display())),
    }
}

/// Writes `object` to `path` whole, as the app writes its files: into a
/// staging file made new for it, then moved over `path`.
pub(super) fn write_object(path: &Path, object: Map<String, Value>) -> Result<(), String> {
    let mut text =
        serde_json::to_string_pretty(&Value::Object(object)).map_err(|error| error.to_string())?;
    text.push('\n');
    clear_staging(path)?;
    let staged = staging(path);
    (std::fs::OpenOptions::new().write(true).create_new(true))
        .open(&staged)
        .and_then(|mut out| out.write_all(text.as_bytes()))
        .and_then(|()| std::fs::rename(&staged, path))
        .map_err(|error| format!("writing {}: {error}", path.display()))
}

/// Writes `object` over `path` when `path` still holds `before` (nothing,
/// for `None`); otherwise leaves it as someone else left it and says so.
pub(super) fn replace_object(
    path: &Path,
    object: Map<String, Value>,
    before: Option<&[u8]>,
) -> Result<(), String> {
    if bytes_at(path)?.as_deref() != before {
        return Err(format!(
            "{} changed while the mod was copied, so it was left as it is now.",
            path.display()
        ));
    }
    write_object(path, object)
}

#[cfg(test)]
mod tests;
