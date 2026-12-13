//! The files a live HTML page is published with: the HTML file and the
//! files it loads by relative URLs, followed through the stylesheets and
//! scripts it loads (`site_refs`). Only what a page names goes, so an HTML
//! file beside the owner's notes publishes none of them. The server serves
//! them as a website on a host of its own (`server/src/sites.ts`), and the
//! web viewer frames it where the page is.

use std::collections::{BTreeSet, VecDeque};
use std::path::Path;

use super::site_refs;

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

/// Whether a file a page names stays home anyway: one under a hidden
/// folder or hidden itself (the space's `.specular` among them), and
/// canvases.
fn stays_home(path: &str) -> bool {
    path.split('/')
        .any(|part| part.starts_with('.') || part.ends_with(".canvas"))
}

/// Whether the site file `name` is a script.
fn is_script(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(_, extension)| {
        extension.eq_ignore_ascii_case("js") || extension.eq_ignore_ascii_case("mjs")
    })
}

/// The size of the file at `path` beside the canvas in `folder` if a page
/// may bring it: a plain file, not a link, inside the folder once every
/// link above it is followed.
fn shareable_size(folder: &Path, path: &str) -> Option<u64> {
    let full = folder.join(path);
    let meta = std::fs::symlink_metadata(&full).ok()?;
    if !meta.is_file() {
        return None;
    }
    let real = full.canonicalize().ok()?;
    let home = folder.canonicalize().ok()?;
    real.starts_with(&home).then_some(meta.len())
}

/// The files the HTML files `pages` are published with, by their paths
/// beside the canvas in `folder`: each page, then the files they name,
/// nearest first. Past [`MOST_FILES`] or [`MOST_BYTES`] the rest are left
/// out, with a warning.
pub(super) fn files_of_pages(folder: &Path, pages: &[String]) -> BTreeSet<String> {
    let mut taken = Taken::default();
    let mut queue = VecDeque::new();
    for page in pages {
        let size = std::fs::metadata(folder.join(page)).map_or(0, |meta| meta.len());
        if taken.take(page.clone(), size) {
            queue.push_back(page.clone());
        }
    }
    while let Some(file) = queue.pop_front() {
        if !site_refs::can_reference(&file) {
            continue;
        }
        let Ok(bytes) = std::fs::read(folder.join(&file)) else {
            continue;
        };
        let text = String::from_utf8_lossy(&bytes);
        // A script's `fetch` resolves against the page that runs it, its
        // imports against the script, so either may be meant.
        let mut bases = vec![&file];
        if is_script(&file) {
            bases.extend(pages);
        }
        for reference in site_refs::references(&file, &text) {
            for base in &bases {
                let Some(path) = site_refs::resolve(base, &reference) else {
                    continue;
                };
                if stays_home(&path) || taken.files.contains(&path) {
                    continue;
                }
                let Some(size) = shareable_size(folder, &path) else {
                    continue;
                };
                if taken.take(path.clone(), size) {
                    queue.push_back(path);
                }
            }
        }
    }
    if taken.left_out > 0 {
        tracing::warn!(
            "{} files the canvas's HTML pages load are not shared: they pass \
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
    /// Takes the file `path` of `size` bytes, if it fits; whether it was
    /// taken now.
    fn take(&mut self, path: String, size: u64) -> bool {
        if self.files.contains(&path) {
            return false;
        }
        if size > LARGEST_FILE {
            tracing::warn!("{path} is not shared: it is larger than 25 MB");
            return false;
        }
        if self.files.len() >= MOST_FILES || self.bytes + size > MOST_BYTES {
            self.left_out += 1;
            return false;
        }
        self.bytes += size;
        self.files.insert(path)
    }
}

#[cfg(test)]
mod tests {
    use super::{files_of_pages, is_page};

    #[test]
    fn a_page_brings_what_it_names_but_not_hidden_files_canvases_or_links_out() {
        let folder = std::env::temp_dir().join(format!("specular-site-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        for (file, text) in [
            ("board.canvas", "{}"),
            ("elsewhere.png", "x"),
            (
                "demo/index.html",
                "<link href=style.css><script type=module src=js/app.js></script>\
                 <a href=.env>x</a><a href=.git/HEAD>x</a><a href=old.canvas>x</a>\
                 <a href=../board.canvas>x</a><a href=../../up.txt>x</a>\
                 <img src=out/secret.txt><a href=unused.json></a>",
            ),
            (
                "demo/style.css",
                "@import 'base.css'; a{background:url(img/bg.png)}",
            ),
            ("demo/base.css", ""),
            ("demo/img/bg.png", "x"),
            (
                "demo/js/app.js",
                "import './lib.js'; fetch('data/items.json')",
            ),
            ("demo/js/lib.js", ""),
            ("demo/data/items.json", "[]"),
            ("demo/data/other.json", "[]"),
            ("demo/.env", "SECRET=1"),
            ("demo/.git/HEAD", "ref"),
            ("demo/old.canvas", "{}"),
        ] {
            let path = folder.join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        // A linked folder inside the page's folder that points out of it.
        let outside = folder.with_extension("outside");
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(outside.join("secret.txt"), "s").unwrap();
        std::os::unix::fs::symlink(&outside, folder.join("demo/out")).unwrap();
        let files = files_of_pages(&folder, &["demo/index.html".to_owned()]);
        let _ = std::fs::remove_dir_all(&folder);
        let _ = std::fs::remove_dir_all(&outside);
        assert_eq!(
            files.into_iter().collect::<Vec<_>>(),
            [
                "demo/base.css",
                "demo/data/items.json",
                "demo/img/bg.png",
                "demo/index.html",
                "demo/js/app.js",
                "demo/js/lib.js",
                "demo/style.css"
            ]
        );
    }

    #[test]
    fn a_page_at_the_canvas_folder_brings_only_what_it_references() {
        let folder =
            std::env::temp_dir().join(format!("specular-site-root-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        for (file, text) in [
            (
                "demo.html",
                "<link rel=stylesheet href=style.css><script src=app.js></script>",
            ),
            ("style.css", "body{}"),
            ("app.js", ""),
            ("notes/plan.md", "# plan"),
            ("private/tax.pdf", "%PDF"),
        ] {
            let path = folder.join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        let files = files_of_pages(&folder, &["demo.html".to_owned()]);
        let _ = std::fs::remove_dir_all(&folder);
        assert_eq!(
            files.into_iter().collect::<Vec<_>>(),
            ["app.js", "demo.html", "style.css"]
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
