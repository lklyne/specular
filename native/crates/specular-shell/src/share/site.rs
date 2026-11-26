//! The files a live HTML page is published with: the HTML file and the
//! folder around it, which the page may load by relative URLs. The server
//! serves them as a website on a host of its own (`server/src/sites.ts`),
//! and the web viewer frames it where the page is.

use std::collections::{BTreeSet, HashSet, VecDeque};
use std::path::Path;

/// The most files the pages of one canvas bring, together.
const MOST_FILES: usize = 500;
/// The most bytes they bring, together.
const MOST_BYTES: u64 = 50 * 1024 * 1024;
/// The largest file the server takes (`MAX_ASSET_BYTES` in
/// `server/src/assets.ts`).
const LARGEST_FILE: u64 = 25 * 1024 * 1024;

/// Whether the canvas's file `name` is published as a live page: an HTML
/// file inside the canvas's folder, which a site URL can name.
pub(super) fn is_page(name: &str) -> bool {
    let html = (name.rsplit_once('.')).is_some_and(|(_, extension)| {
        extension.eq_ignore_ascii_case("html") || extension.eq_ignore_ascii_case("htm")
    });
    let inside = !name.starts_with('/') && name.split('/').all(|part| part != "..");
    html && inside
}

/// Whether a file or folder named `name` stays home: hidden ones (the
/// space's `.specular` among them), canvases and installed packages.
fn stays_home(name: &str) -> bool {
    name.starts_with('.') || name.ends_with(".canvas") || name == "node_modules"
}

/// The files the HTML files `pages` are published with, by their paths
/// beside the canvas in `folder`: each page, then its folder's files,
/// nearest first. Past [`MOST_FILES`] or [`MOST_BYTES`] the rest are left
/// out, with a warning.
pub(super) fn files_of_pages(folder: &Path, pages: &[String]) -> BTreeSet<String> {
    let mut taken = Taken::default();
    for page in pages {
        let size = std::fs::metadata(folder.join(page)).map_or(0, |meta| meta.len());
        taken.take(page.clone(), size);
    }
    let mut walked = HashSet::new();
    for page in pages {
        let home = page.rsplit_once('/').map_or("", |(dir, _)| dir).to_owned();
        let mut dirs = VecDeque::from([home]);
        while let Some(dir) = dirs.pop_front() {
            if !walked.insert(dir.clone()) {
                continue;
            }
            let Ok(entries) = std::fs::read_dir(folder.join(&dir)) else {
                continue;
            };
            let mut entries: Vec<_> = entries.flatten().collect();
            entries.sort_by_key(std::fs::DirEntry::file_name);
            for entry in entries {
                let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
                    continue;
                };
                let Ok(kind) = entry.file_type() else {
                    continue;
                };
                if stays_home(&name) {
                    continue;
                }
                let path = if dir.is_empty() {
                    name
                } else {
                    format!("{dir}/{name}")
                };
                // Links are not followed, so nothing outside the folder goes.
                if kind.is_dir() {
                    dirs.push_back(path);
                } else if kind.is_file() {
                    let size = entry.metadata().map_or(0, |meta| meta.len());
                    taken.take(path, size);
                }
            }
        }
    }
    if taken.left_out > 0 {
        tracing::warn!(
            "{} files beside the canvas's HTML pages are not shared: they pass \
             {MOST_FILES} files or {} MB",
            taken.left_out,
            MOST_BYTES / 1024 / 1024
        );
    }
    taken.files
}

/// The files chosen so far.
#[derive(Debug, Default)]
struct Taken {
    files: BTreeSet<String>,
    bytes: u64,
    left_out: usize,
}

impl Taken {
    fn take(&mut self, path: String, size: u64) {
        if self.files.contains(&path) {
            return;
        }
        if size > LARGEST_FILE {
            tracing::warn!("{path} is not shared: it is larger than 25 MB");
            return;
        }
        if self.files.len() >= MOST_FILES || self.bytes + size > MOST_BYTES {
            self.left_out += 1;
            return;
        }
        self.bytes += size;
        self.files.insert(path);
    }
}

#[cfg(test)]
mod tests {
    use super::{files_of_pages, is_page};

    #[test]
    fn a_page_brings_its_folder_but_not_hidden_files_canvases_or_packages() {
        let folder = std::env::temp_dir().join(format!("specular-site-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        for (file, text) in [
            ("board.canvas", "{}"),
            ("elsewhere.png", "x"),
            ("demo/index.html", "<link href=style.css>"),
            ("demo/style.css", "body{}"),
            ("demo/data/items.json", "[]"),
            ("demo/.env", "SECRET=1"),
            ("demo/.git/HEAD", "ref"),
            ("demo/old.canvas", "{}"),
            ("demo/node_modules/x/index.js", ""),
        ] {
            let path = folder.join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        let files = files_of_pages(&folder, &["demo/index.html".to_owned()]);
        let _ = std::fs::remove_dir_all(&folder);
        assert_eq!(
            files.into_iter().collect::<Vec<_>>(),
            ["demo/data/items.json", "demo/index.html", "demo/style.css"]
        );
    }

    #[test]
    fn only_an_html_file_inside_the_canvas_folder_is_a_page() {
        let pages: Vec<bool> = ["a/b.html", "c.HTM", "d.md", "../e.html", "/f.html"]
            .into_iter()
            .map(is_page)
            .collect();
        assert_eq!(pages, [true, true, false, false, false]);
    }
}
