//! A shared canvas's files and the share server (ADR 0065): uploading an
//! image the canvas shows, and writing a file a peer named from the bytes
//! the server holds. One thread does the work, a job at a time, so the
//! window never waits on the network.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

use anyhow::anyhow;
use specular_interact::CanvasId;

use super::ShareLink;
use super::asset_disk::{self, MAX_ASSET_BYTES, Placed};
use super::publish;
use super::socket::{self, Redeem};

/// A connection token lasts an hour; one older than this is redeemed again.
const TOKEN_KEPT: Duration = Duration::from_mins(30);

/// One file to move between the space folder and the share server.
#[derive(Debug)]
pub(crate) struct Job {
    /// The canvas, for the answer.
    pub(crate) canvas: CanvasId,
    /// The canvas's edit link.
    pub(crate) link: ShareLink,
    /// The space folder.
    pub(crate) space: PathBuf,
    /// The file, relative to the folder.
    pub(crate) file: String,
    /// What to do with it.
    pub(crate) work: Work,
}

/// What a [`Job`] does.
#[derive(Debug)]
pub(crate) enum Work {
    /// Put the file's bytes on the server.
    Upload,
    /// Write the bytes of this hash, unless the folder holds the file.
    Fetch(String),
}

/// How a job went.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Answer {
    /// The server holds the file's bytes under `hash`; the folder too.
    Shared(String),
    /// The bytes of `hash` were written into the folder.
    Written(String),
    /// The folder holds `ours` where a peer named `theirs`; the server
    /// holds both.
    Conflict {
        /// What the peer named.
        theirs: String,
        /// What the folder holds.
        ours: String,
    },
    /// It failed, for this reason.
    Failed(String),
}

/// The way jobs go to the thread, and their answers come back.
type Channels = (Sender<Job>, Receiver<(Job, Answer)>);

/// The thread, started with the first job.
#[derive(Debug, Default)]
pub(crate) struct AssetWorker {
    running: Option<Channels>,
    /// Jobs handed in and not answered yet.
    pending: usize,
}

impl AssetWorker {
    /// Hands `job` to the thread.
    pub(crate) fn send(&mut self, job: Job) {
        if self.running.is_none() {
            self.running = start();
        }
        match &self.running {
            Some((jobs, _)) if jobs.send(job).is_ok() => self.pending += 1,
            _ => tracing::warn!("the share files thread has stopped; a file is not shared"),
        }
    }

    /// One job's answer, if one is ready.
    pub(crate) fn take(&mut self) -> Option<(Job, Answer)> {
        let answer = self.running.as_ref()?.1.try_recv().ok()?;
        self.pending = self.pending.saturating_sub(1);
        Some(answer)
    }

    /// Whether a job is still running.
    pub(crate) fn busy(&self) -> bool {
        self.pending > 0
    }
}

fn start() -> Option<Channels> {
    let (jobs, to_do) = mpsc::channel::<Job>();
    let (answers, answered) = mpsc::channel();
    let spawned = std::thread::Builder::new()
        .name("share-files".to_owned())
        .spawn(move || {
            let mut tokens = Tokens::default();
            for job in to_do {
                let answer = run(&job, &mut tokens).unwrap_or_else(|error| {
                    tracing::warn!(file = job.file, "a shared file did not move: {error:#}");
                    Answer::Failed(format!("{error:#}"))
                });
                if answers.send((job, answer)).is_err() {
                    return;
                }
            }
        });
    match spawned {
        Ok(_) => Some((jobs, answered)),
        Err(error) => {
            tracing::warn!("cannot start the share files thread: {error}");
            None
        }
    }
}

fn run(job: &Job, tokens: &mut Tokens) -> anyhow::Result<Answer> {
    let Job {
        link, space, file, ..
    } = job;
    match &job.work {
        Work::Upload => {
            let bytes = asset_disk::read(space, file)?;
            Ok(Answer::Shared(upload(link, tokens, file, &bytes)?))
        }
        Work::Fetch(hash) => {
            let placed = asset_disk::place(space, file, hash, || fetch(&link.server, hash))?;
            Ok(match placed {
                Placed::Held => Answer::Shared(hash.clone()),
                Placed::Written => Answer::Written(hash.clone()),
                Placed::Kept(ours) => Answer::Conflict {
                    theirs: hash.clone(),
                    ours: upload(link, tokens, file, &ours)?,
                },
            })
        }
    }
}

/// Puts `bytes` on the server, when it lacks them; their hash.
fn upload(
    link: &ShareLink,
    tokens: &mut Tokens,
    file: &str,
    bytes: &[u8],
) -> anyhow::Result<String> {
    let token = tokens.for_link(link)?;
    let kind = publish::content_type(file);
    let hash = publish::upload(&link.server, &link.doc, &token, bytes, kind)?;
    if hash != asset_disk::hash_of(bytes) {
        return Err(anyhow!("the share server named other bytes for {file}"));
    }
    Ok(hash)
}

/// The bytes the server holds under `hash`, no more than it takes.
fn fetch(server: &str, hash: &str) -> anyhow::Result<Vec<u8>> {
    let mut answer = publish::answered(ureq::get(format!("{server}/assets/{hash}")).call())?;
    Ok(answer
        .body_mut()
        .with_config()
        .limit(MAX_ASSET_BYTES)
        .read_to_vec()?)
}

/// The connection token of each link, while it lasts.
#[derive(Debug, Default)]
struct Tokens(HashMap<String, (String, Instant)>);

impl Tokens {
    fn for_link(&mut self, link: &ShareLink) -> anyhow::Result<String> {
        if let Some((token, at)) = self.0.get(&link.token)
            && at.elapsed() < TOKEN_KEPT
        {
            return Ok(token.clone());
        }
        let token = socket::redeem(link).map_err(|error| match error {
            Redeem::Refused(reason) => anyhow!(reason),
            Redeem::Failed(error) => error,
        })?;
        (self.0).insert(link.token.clone(), (token.clone(), Instant::now()));
        Ok(token)
    }
}
