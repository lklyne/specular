//! Taking a published canvas's links away: every link the server made for
//! its doc is revoked, so none opens it any more. The doc itself stays, so
//! sharing the canvas again makes new links for it.

use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};

use anyhow::anyhow;

use super::account::Account;
use super::publish::{answered, json, session};

/// Revokes the links of the canvas at `file` on `server`, on a thread of
/// its own; the answer comes on the receiver.
pub(crate) fn start(file: PathBuf, server: String) -> Receiver<Result<(), String>> {
    let (answer, answered_rx) = mpsc::channel();
    let spawned = std::thread::Builder::new()
        .name("share-revoke".to_owned())
        .spawn({
            let answer = answer.clone();
            move || {
                let result = run(&file, &server).map_err(|error| format!("{error:#}"));
                let _ = answer.send(result);
            }
        });
    if let Err(error) = spawned {
        let _ = answer.send(Err(format!("cannot start revoking: {error}")));
    }
    answered_rx
}

fn run(file: &std::path::Path, server: &str) -> anyhow::Result<()> {
    let mut account = Account::load();
    let key = file.to_string_lossy().into_owned();
    let doc = (account.canvases.get(&key))
        .filter(|known| known.server == server)
        .map(|known| known.doc_id.clone())
        .ok_or_else(|| anyhow!("this canvas was not published from here"))?;
    let cookie = session(&mut account, server)?;
    let listed = json(
        ureq::get(format!("{server}/docs/{doc}/links"))
            .header("cookie", &cookie)
            .header("origin", server)
            .call(),
    )?;
    let grants = (listed.get("links").and_then(serde_json::Value::as_array))
        .into_iter()
        .flatten()
        .filter_map(|link| link.get("grantId")?.as_str());
    for grant in grants {
        answered(
            ureq::delete(format!("{server}/docs/{doc}/links/{grant}"))
                .header("cookie", &cookie)
                .header("origin", server)
                .call(),
        )?;
    }
    Ok(())
}
