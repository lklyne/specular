//! A shared canvas's file in the space folder, for a peer (ADR 0065): the
//! bytes a peer named are written only where nothing is, only inside the
//! folder, only as an image or a markdown file, and only when they hash to
//! what the peer named. A file that is there is never written over.

use std::fmt::Write as _;
use std::io::{ErrorKind, Write as _};
use std::path::{Component, Path, PathBuf};

use anyhow::{Context as _, anyhow, bail};
use sha2::{Digest as _, Sha256};

/// The largest file the share server takes (`server/src/assets.ts`).
pub(crate) const MAX_ASSET_BYTES: u64 = 25 * 1024 * 1024;

/// What the folder holds at a file a peer named bytes for.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Placed {
    /// The bytes were there already.
    Held,
    /// Nothing was there; the bytes were written.
    Written,
    /// Other bytes are there, and were kept.
    Kept(Vec<u8>),
}

/// The hex SHA-256 of `bytes`, as the share server names them.
pub(crate) fn hash_of(bytes: &[u8]) -> String {
    let mut hash = String::with_capacity(64);
    for byte in Sha256::digest(bytes) {
        let _ = write!(hash, "{byte:02x}");
    }
    hash
}

/// Where `file` is inside `space`, when a peer may name it.
pub(crate) fn inside(space: &Path, file: &str) -> anyhow::Result<PathBuf> {
    let relative = Path::new(file);
    let plain = (relative.components()).all(|part| matches!(part, Component::Normal(_)));
    if !plain || !specular_interact::peer_may_write(file) {
        bail!("{file} is not a file a peer may write in the space folder");
    }
    Ok(space.join(relative))
}

/// Refuses `path` unless what already exists of it, every link followed,
/// is inside `space`: a file or folder linked out of the space is neither
/// read nor made into.
fn stays_inside(space: &Path, path: &Path) -> anyhow::Result<()> {
    let space = space.canonicalize()?;
    let mut existing = path;
    loop {
        match existing.canonicalize() {
            Ok(real) if real.starts_with(&space) => return Ok(()),
            Ok(_) => bail!("{} leads outside the space folder", path.display()),
            Err(error) if error.kind() == ErrorKind::NotFound => {
                existing = (existing.parent())
                    .ok_or_else(|| anyhow!("{} is in no folder", path.display()))?;
            }
            Err(error) => return Err(error).context(format!("look at {}", path.display())),
        }
    }
}

/// The bytes of `file` in `space`, to upload.
pub(crate) fn read(space: &Path, file: &str) -> anyhow::Result<Vec<u8>> {
    let path = inside(space, file)?;
    stays_inside(space, &path)?;
    let size = std::fs::metadata(&path)
        .with_context(|| format!("read {file}"))?
        .len();
    if size > MAX_ASSET_BYTES {
        bail!("{file} is larger than the share server takes");
    }
    std::fs::read(&path).with_context(|| format!("read {file}"))
}

/// Puts the bytes of `hash` at `file` in `space` when nothing is there,
/// asking `fetch` for them only then.
pub(crate) fn place(
    space: &Path,
    file: &str,
    hash: &str,
    fetch: impl FnOnce() -> anyhow::Result<Vec<u8>>,
) -> anyhow::Result<Placed> {
    let path = inside(space, file)?;
    stays_inside(space, &path)?;
    if let Some(placed) = compare(&path, hash)? {
        return Ok(placed);
    }
    let bytes = fetch()?;
    if hash_of(&bytes) != hash {
        bail!("the share server's bytes for {file} are not the ones named");
    }
    let folder = path
        .parent()
        .ok_or_else(|| anyhow!("{file} has no folder"))?;
    // Checked again: a link may have been made while the bytes came.
    stays_inside(space, &path)?;
    std::fs::create_dir_all(folder).with_context(|| format!("make the folder of {file}"))?;
    let created = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path);
    match created {
        Ok(mut written) => {
            written.write_all(&bytes)?;
            Ok(Placed::Written)
        }
        // Made while the bytes were on their way: compared as it is.
        Err(error) if error.kind() == ErrorKind::AlreadyExists => {
            compare(&path, hash)?.ok_or_else(|| anyhow!("{file} came and went"))
        }
        Err(error) => Err(error).with_context(|| format!("write {file}")),
    }
}

/// What is at `path` against the bytes of `hash`; `None` when nothing is.
fn compare(path: &Path, hash: &str) -> anyhow::Result<Option<Placed>> {
    match std::fs::read(path) {
        Ok(bytes) if hash_of(&bytes) == hash => Ok(Some(Placed::Held)),
        Ok(bytes) => Ok(Some(Placed::Kept(bytes))),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error).with_context(|| format!("read {}", path.display())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A fresh folder under the system temp dir, removed on drop.
    struct Space(PathBuf);

    impl Space {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir()
                .join(format!("specular-asset-disk-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }
    }

    impl Drop for Space {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn served(bytes: &'static [u8]) -> impl FnOnce() -> anyhow::Result<Vec<u8>> {
        move || Ok(bytes.to_vec())
    }

    fn never() -> anyhow::Result<Vec<u8>> {
        panic!("nothing is fetched for a file that is there")
    }

    #[test]
    fn a_peers_file_is_written_only_where_nothing_is() {
        let space = Space::new("place");
        let peer = b"peer bytes";
        let hash = hash_of(peer);

        let placed = place(&space.0, "assets/a.png", &hash, served(peer)).unwrap();
        assert_eq!(placed, Placed::Written);
        assert_eq!(std::fs::read(space.0.join("assets/a.png")).unwrap(), peer);
        let again = place(&space.0, "assets/a.png", &hash, never).unwrap();
        assert_eq!(again, Placed::Held);

        std::fs::write(space.0.join("b.png"), b"mine").unwrap();
        let kept = place(&space.0, "b.png", &hash, never).unwrap();
        assert_eq!(kept, Placed::Kept(b"mine".to_vec()));
        assert_eq!(std::fs::read(space.0.join("b.png")).unwrap(), b"mine");
    }

    #[test]
    fn a_peer_cannot_write_outside_the_folder_or_other_kinds_or_wrong_bytes() {
        let space = Space::new("refuse");
        let peer = b"peer bytes";
        let hash = hash_of(peer);
        for file in [
            "../out.png",
            "/tmp/out.png",
            "a/../../out.png",
            ".git/hooks/pre-commit",
            ".hidden/a.png",
            "board.canvas",
            "page.html",
        ] {
            let refused = place(&space.0, file, &hash, served(peer));
            assert!(refused.is_err(), "{file} was written");
        }
        let forged = place(&space.0, "c.png", &hash, served(b"other bytes"));
        assert!(forged.is_err(), "bytes that are not the hash were written");
        assert!(!space.0.join("c.png").exists());
        assert!(!space.0.parent().unwrap().join("out.png").exists());
    }

    #[test]
    fn a_folder_linked_out_of_the_space_is_neither_read_nor_made_into() {
        let space = Space::new("linked");
        let outside = Space::new("linked-outside");
        std::fs::write(outside.0.join("b.png"), b"not shared").unwrap();
        std::os::unix::fs::symlink(&outside.0, space.0.join("linked")).unwrap();
        let peer = b"peer bytes";
        let hash = hash_of(peer);

        let made = place(&space.0, "linked/sub/a.png", &hash, served(peer));
        assert!(made.is_err(), "a file was written through the link");
        assert!(
            !outside.0.join("sub").exists(),
            "a folder was made through the link"
        );
        let there = place(&space.0, "linked/b.png", &hash, never);
        assert!(
            there.is_err(),
            "a file through the link was read: {there:?}"
        );
        assert!(read(&space.0, "linked/b.png").is_err());
    }
}
