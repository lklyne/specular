//! Publishing a canvas to the share server: sign in once, make the canvas a
//! doc and the three links people open it with, then upload its pages'
//! snapshots, its file and the files it names, and record a version. The
//! links come first, so the person has one while the uploads go. It runs on
//! its own thread; the server's HTTP surface is the one
//! `server/scripts/share.ts` uses.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};

use anyhow::{Context as _, anyhow};
use sha2::{Digest as _, Sha256};
use specular_interact::ShareLinks;

use super::account::{Account, Published};
use super::site;

/// How long the publish waits for the runtime's next page snapshot.
const SNAPSHOT_WAIT: std::time::Duration = std::time::Duration::from_secs(30);

/// The server a share goes to when `SPECULAR_SHARE_SERVER` names none.
const DEFAULT_SERVER: &str = "https://share.specular.sh";

/// The server shares go to now.
pub(crate) fn server() -> String {
    std::env::var("SPECULAR_SHARE_SERVER")
        .ok()
        .filter(|server| !server.trim().is_empty())
        .unwrap_or_else(|| DEFAULT_SERVER.to_owned())
        .trim_end_matches('/')
        .to_owned()
}

/// One canvas to publish.
#[derive(Debug)]
pub(crate) struct Publish {
    /// The canvas file, just written.
    pub(crate) file: PathBuf,
    /// What the shared canvas is called.
    pub(crate) title: String,
    /// The server, `https://host` with no trailing slash.
    pub(crate) server: String,
    /// How many page snapshots are coming.
    pub(crate) page_count: usize,
    /// The page snapshots, one at a time as the runtime draws them, or
    /// `None` for a page it could not draw.
    pub(crate) pages: Receiver<Option<PageShot>>,
}

/// A page as the web viewer shows it: its last frame, as RGBA rows the
/// publish thread encodes.
#[derive(Debug, Clone)]
pub(crate) struct PageShot {
    /// The page's node id in the canvas.
    pub(crate) id: String,
    /// Its RGBA rows.
    pub(crate) rgba: Vec<u8>,
    /// Its width in pixels.
    pub(crate) width: u32,
    /// Its height in pixels.
    pub(crate) height: u32,
}

/// How a publish goes, as it goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Note {
    /// The links are made; the uploads follow.
    Links(ShareLinks),
    /// `sent` of `total` uploads are done.
    Progress {
        /// How many are done.
        sent: u32,
        /// How many there are.
        total: u32,
    },
    /// Published, with these links.
    Done(ShareLinks),
    /// It failed, for this reason.
    Failed(String),
}

/// Publishes on a thread of its own; how it goes comes on the receiver,
/// ending with [`Note::Done`] or [`Note::Failed`].
pub(crate) fn start(publish: Publish) -> Receiver<Note> {
    let (tell, told) = mpsc::channel();
    let spawned = std::thread::Builder::new()
        .name("share-publish".to_owned())
        .spawn({
            let tell = tell.clone();
            move || {
                let note = match run(&publish, &tell) {
                    Ok(links) => Note::Done(links),
                    Err(error) => Note::Failed(format!("{error:#}")),
                };
                let _ = tell.send(note);
            }
        });
    if let Err(error) = spawned {
        let _ = tell.send(Note::Failed(format!("cannot start publishing: {error}")));
    }
    told
}

fn run(publish: &Publish, tell: &Sender<Note>) -> anyhow::Result<ShareLinks> {
    let Publish {
        file,
        title,
        server,
        page_count,
        pages,
    } = publish;
    let key = file.to_string_lossy().into_owned();
    let mut account = Account::load();
    let cookie = session(&mut account, server)?;
    let known = (account.canvases.get(&key)).filter(|known| known.server == *server);
    let doc = if let Some(known) = known {
        known.doc_id.clone()
    } else {
        let created = json(post(&format!("{server}/docs"), &cookie, server).send_empty())?;
        let doc = text_field(&created, "docId")?;
        account.canvases.insert(
            key.clone(),
            Published {
                server: server.clone(),
                doc_id: doc.clone(),
                title: Some(title.clone()),
            },
        );
        account.save().context("keep the share")?;
        doc
    };
    let link = |scope: &str| -> anyhow::Result<String> {
        let body = serde_json::json!({ "scope": scope }).to_string();
        let made = post(&format!("{server}/docs/{doc}/links"), &cookie, server)
            .content_type("application/json")
            .send(body.as_str());
        Ok(format!("{server}{}", text_field(&json(made)?, "url")?))
    };
    let links = ShareLinks {
        edit: link("edit")?,
        comment: link("comment")?,
        view: link("view")?,
    };
    let _ = tell.send(Note::Links(links.clone()));

    let connect = post(&format!("{server}/docs/{doc}/connect"), &cookie, server).send_empty();
    let token = text_field(&json(connect)?, "token")?;

    let text = std::fs::read(file).with_context(|| format!("read {}", file.display()))?;
    let canvas: serde_json::Value = serde_json::from_slice(&text).context("read the canvas")?;
    let folder = file.parent().unwrap_or(Path::new("."));
    let (html, names): (Vec<String>, Vec<String>) = files_of(&canvas)
        .into_iter()
        .partition(|name| site::is_page(name));
    let site_files = site::files_of_pages(folder, &html);
    let total = u32::try_from(page_count + names.len() + site_files.len() + 1).unwrap_or(u32::MAX);
    let mut sent = 0;
    let mut sent_one = || {
        sent += 1;
        let _ = tell.send(Note::Progress { sent, total });
    };
    let _ = tell.send(Note::Progress { sent: 0, total });
    let shots = upload_shots(server, (&doc, &token), (*page_count, pages), &mut sent_one)?;
    let share = |name: String, into: &mut serde_json::Map<_, _>| -> anyhow::Result<()> {
        match std::fs::read(folder.join(&name)) {
            Ok(bytes) => {
                let asset = upload(server, &doc, &token, &bytes, content_type(&name))?;
                into.insert(name, asset.into());
            }
            Err(error) => tracing::warn!("{name} is not shared: {error}"),
        }
        Ok(())
    };
    let mut files = serde_json::Map::new();
    for name in names {
        share(name, &mut files)?;
        sent_one();
    }
    let mut sites = serde_json::Map::new();
    for name in site_files {
        share(name, &mut sites)?;
        sent_one();
    }
    let manifest = serde_json::json!({
        "format": 1,
        "title": title,
        "publishedAt": now_iso(),
        "canvas": upload(server, &doc, &token, &text, "application/json")?,
        "pages": shots,
        "files": files,
        "sites": sites,
    });
    sent_one();
    let versions = ureq::post(format!("{server}/docs/{doc}/versions"))
        .header("authorization", format!("Bearer {token}"))
        .content_type("application/json")
        .send(manifest.to_string().as_str());
    answered(versions)?;
    Ok(links)
}

/// Uploads the `count` page snapshots the runtime sends on `pages`, as the
/// manifest's `pages`, calling `sent_one` after each.
fn upload_shots(
    server: &str,
    (doc, token): (&str, &str),
    (count, pages): (usize, &Receiver<Option<PageShot>>),
    sent_one: &mut impl FnMut(),
) -> anyhow::Result<serde_json::Map<String, serde_json::Value>> {
    let mut shots = serde_json::Map::new();
    for _ in 0..count {
        // A runtime that stopped drawing them ends the pages early.
        let Ok(page) = pages.recv_timeout(SNAPSHOT_WAIT) else {
            break;
        };
        if let Some(page) = page {
            let png = crate::offscreen::encode_png(&page.rgba, page.width, page.height)?;
            let asset = upload(server, doc, token, &png, "image/png")?;
            let shot =
                serde_json::json!({ "asset": asset, "width": page.width, "height": page.height });
            shots.insert(page.id, shot);
        }
        sent_one();
    }
    Ok(shots)
}

pub(super) type Request = ureq::RequestBuilder<ureq::typestate::WithBody>;
pub(super) type Answer = Result<ureq::http::Response<ureq::Body>, ureq::Error>;

/// A request the owner's session makes, from the server's own origin as
/// the server's auth asks.
pub(super) fn post(url: &str, cookie: &str, server: &str) -> Request {
    ureq::post(url)
        .header("cookie", cookie)
        .header("origin", server)
}

/// The owner's session cookie on `server`, signing in anonymously once.
pub(super) fn session(account: &mut Account, server: &str) -> anyhow::Result<String> {
    if let Some(cookie) = account.sessions.get(server) {
        return Ok(cookie.clone());
    }
    let signed = ureq::post(format!("{server}/api/auth/sign-in/anonymous"))
        .header("origin", server)
        .content_type("application/json")
        .send("{}");
    let signed = answered(signed)?;
    let cookie = (signed.headers().get_all("set-cookie").iter())
        .filter_map(|value| value.to_str().ok())
        .filter_map(|value| value.split(';').next())
        .collect::<Vec<_>>()
        .join("; ");
    if cookie.is_empty() {
        return Err(anyhow!("the server gave no session"));
    }
    account.sessions.insert(server.to_owned(), cookie.clone());
    account.save().context("keep the session")?;
    Ok(cookie)
}

/// Uploads `bytes` unless the server has them already; their asset id.
pub(super) fn upload(
    server: &str,
    doc: &str,
    token: &str,
    bytes: &[u8],
    content_type: &str,
) -> anyhow::Result<String> {
    let mut hash = String::with_capacity(64);
    for byte in Sha256::digest(bytes) {
        let _ = write!(hash, "{byte:02x}");
    }
    if ureq::head(format!("{server}/assets/{hash}")).call().is_ok() {
        return Ok(hash);
    }
    let sent = ureq::post(format!("{server}/docs/{doc}/assets"))
        .header("authorization", format!("Bearer {token}"))
        .content_type(content_type)
        .send(bytes);
    text_field(&json(sent)?, "assetId")
}

pub(super) fn answered(answer: Answer) -> anyhow::Result<ureq::http::Response<ureq::Body>> {
    answer.map_err(|error| match error {
        ureq::Error::StatusCode(code) => anyhow!("the share server answered {code}"),
        error => anyhow!("cannot reach the share server: {error}"),
    })
}

pub(super) fn json(answer: Answer) -> anyhow::Result<serde_json::Value> {
    let mut answer = answered(answer)?;
    let text = answer.body_mut().read_to_string()?;
    Ok(serde_json::from_str(&text)?)
}

fn text_field(value: &serde_json::Value, field: &str) -> anyhow::Result<String> {
    (value.get(field).and_then(serde_json::Value::as_str))
        .map(str::to_owned)
        .ok_or_else(|| anyhow!("the share server gave no {field}"))
}

/// The files a canvas names that live on disk: images and Documents.
fn files_of(canvas: &serde_json::Value) -> Vec<String> {
    let nodes = (canvas.get("nodes").and_then(serde_json::Value::as_array)).into_iter();
    let mut files: Vec<String> = (nodes.flatten())
        .filter_map(|node| node.get("file")?.as_str())
        .filter(|file| !file.contains("://"))
        .map(str::to_owned)
        .collect();
    files.sort();
    files.dedup();
    files
}

pub(super) fn content_type(file: &str) -> &'static str {
    let extension = file.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    match extension.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "svg" => "image/svg+xml",
        "md" | "markdown" => "text/markdown; charset=utf-8",
        _ => "application/octet-stream",
    }
}

/// Now as an ISO 8601 UTC time.
fn now_iso() -> String {
    let ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| {
            u64::try_from(since.as_millis()).unwrap_or(u64::MAX)
        });
    specular_interact::iso8601(ms)
}

#[cfg(test)]
mod tests {
    use super::files_of;

    #[test]
    fn a_canvas_names_its_local_files_once() {
        let canvas = serde_json::json!({ "nodes": [
            { "type": "file", "file": "b.png" },
            { "type": "file", "file": "a.md" },
            { "type": "file", "file": "b.png" },
            { "type": "file", "file": "https://x/c.png" },
            { "type": "link", "url": "https://x" },
        ]});
        assert_eq!(files_of(&canvas), ["a.md", "b.png"]);
    }
}
