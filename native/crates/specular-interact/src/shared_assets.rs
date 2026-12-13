//! The files of a shared canvas (ADR 0065). The shared document names the
//! share server hash of each file's bytes ([`Document::asset`]), with no
//! undo step, so every peer can load what the canvas shows:
//!
//! - A shell with the space folder uploads each image the canvas shows
//!   that has no hash yet ([`Effect::ShareUploadAsset`]), except the ones
//!   a peer named: those are the peer's to upload, and the folder may hold
//!   a file of that name the person never meant to share.
//! - It asks about each hash a peer names ([`Effect::ShareFetchAsset`])
//!   once, so two shells that disagree about a file cannot answer each
//!   other forever, nor make a new conflict copy on every reconnect. Only a
//!   question never answered is asked again after a reconnect. The shell writes a file that
//!   is not there, and keeps one that holds other bytes: the folder's file
//!   is what the canvas names, and the peer's bytes go to a conflict copy
//!   shown beside it, as a Document's do.
//! - A shell without the folder finds a file's bytes by its hash, and
//!   loads an image again when its hash changes.
//!
//! Only images and markdown files inside the space folder, outside hidden
//! folders, are ever written for a peer.

use std::collections::{HashMap, HashSet};

use specular_doc::{Command, Document, Kind};

use crate::images::ImageState;
use crate::notes::NoteState;
use crate::space::CanvasId;
use crate::space_file::peer_may_write;
use crate::{App, Effect, edit, images, is_image_file, is_note_file};

/// What this shell has done about each shared canvas's files.
#[derive(Debug, Clone, Default)]
pub(crate) struct SharedAssets {
    canvases: HashMap<CanvasId, Known>,
}

#[derive(Debug, Clone, Default)]
struct Known {
    /// Every hash asked about or answered, by file.
    checked: HashMap<String, HashSet<String>>,
    /// The hashes in `checked` the shell answered for, by file.
    answered: HashMap<String, HashSet<String>>,
    /// The files whose upload was asked for.
    uploading: HashSet<String>,
    /// The files a peer's change first named, never uploaded or read into
    /// the shared document from here.
    peer_named: HashSet<String>,
    /// The hash each file had when last looked at, without the folder.
    seen: HashMap<String, String>,
}

impl Known {
    /// Notes `hash` of `file` as asked about. Whether it was new.
    fn check(&mut self, file: &str, hash: &str) -> bool {
        let hashes = self.checked.entry(file.to_owned()).or_default();
        hashes.insert(hash.to_owned())
    }

    /// Notes `hash` of `file` as answered: it is not asked about again.
    fn answer(&mut self, file: &str, hash: &str) {
        self.check(file, hash);
        let hashes = self.answered.entry(file.to_owned()).or_default();
        hashes.insert(hash.to_owned());
    }
}

/// After every event: what the active canvas's files need, while it is
/// shared.
pub(crate) fn settle(app: &mut App, effects: &mut Vec<Effect>) {
    if !app.history.is_shared() {
        return;
    }
    let canvas = app.space.active().id.clone();
    if app.caps.folder {
        fetch_named(app, &canvas, effects);
        upload_shown(app, &canvas, effects);
    } else {
        reload_changed(app, &canvas, effects);
    }
}

/// Asks the shell about each hash not asked about yet.
fn fetch_named(app: &mut App, canvas: &CanvasId, effects: &mut Vec<Effect>) {
    let known = app.assets.canvases.entry(canvas.clone()).or_default();
    for (file, hash) in app.document.assets() {
        if known
            .checked
            .get(file)
            .is_some_and(|seen| seen.contains(hash))
        {
            continue;
        }
        if peer_may_write(file) {
            known.check(file, hash);
            effects.push(Effect::ShareFetchAsset {
                canvas: canvas.clone(),
                file: file.to_owned(),
                hash: hash.to_owned(),
            });
        } else {
            known.answer(file, hash);
            tracing::warn!(file, "a peer named a file it may not write; not written");
        }
    }
}

/// Uploads each image the canvas shows, has read from the folder and has
/// no hash for.
fn upload_shown(app: &mut App, canvas: &CanvasId, effects: &mut Vec<Effect>) {
    let known = app.assets.canvases.entry(canvas.clone()).or_default();
    for file in images_shown(&app.document) {
        let loaded = (app.session.images.get(file))
            .is_some_and(|image| matches!(image.state, ImageState::Ready { .. }));
        let wanted = loaded
            && app.document.asset(file).is_none()
            && peer_may_write(file)
            && !known.peer_named.contains(file)
            && !known.uploading.contains(file);
        if wanted {
            known.uploading.insert(file.to_owned());
            effects.push(Effect::ShareUploadAsset {
                canvas: canvas.clone(),
                file: file.to_owned(),
            });
        }
    }
}

/// Loads again each image whose hash changed, or that was missing.
fn reload_changed(app: &mut App, canvas: &CanvasId, effects: &mut Vec<Effect>) {
    let known = app.assets.canvases.entry(canvas.clone()).or_default();
    let mut changed = Vec::new();
    for (file, hash) in app.document.assets() {
        if known.seen.get(file).map(String::as_str) == Some(hash) {
            continue;
        }
        let before = known.seen.insert(file.to_owned(), hash.to_owned());
        let missing = (app.session.images.get(file))
            .is_some_and(|image| matches!(image.state, ImageState::Missing | ImageState::Failed));
        if before.is_some() || missing {
            changed.push(file.to_owned());
        }
    }
    for file in changed {
        images::reload(app, &file, effects);
    }
}

/// The image files the document's entities show.
fn images_shown(document: &Document) -> impl Iterator<Item = &str> {
    files_shown(document).filter(|file| is_image_file(file))
}

/// The files the document's entities show.
fn files_shown(document: &Document) -> impl Iterator<Item = &str> {
    document.entities().filter_map(|entity| {
        let Kind::File(file) = &entity.kind else {
            return None;
        };
        Some(file.file.as_str())
    })
}

/// The files `document`'s entities show, before a peer's change.
pub(crate) fn named_files(document: &Document) -> HashSet<String> {
    files_shown(document).map(str::to_owned).collect()
}

/// A peer's change to `canvas` landed, and it shows `document`: the files
/// it named first are the peer's.
pub(crate) fn peer_named(
    assets: &mut SharedAssets,
    canvas: &CanvasId,
    before: &HashSet<String>,
    document: &Document,
) {
    let known = assets.canvases.entry(canvas.clone()).or_default();
    for file in files_shown(document) {
        if !before.contains(file) {
            known.peer_named.insert(file.to_owned());
        }
    }
}

/// Whether a peer's change first named `file` on the active canvas.
pub(crate) fn is_peer_named(app: &App, file: &str) -> bool {
    let known = app.assets.canvases.get(&app.space.active().id);
    known.is_some_and(|known| known.peer_named.contains(file))
}

/// The canvas was connected again or stopped being shared: what was asked
/// and never answered is asked again, in case its answer was lost.
pub(crate) fn forget(app: &mut App, canvas: &CanvasId) {
    if let Some(known) = app.assets.canvases.get_mut(canvas) {
        known.checked = known.answered.clone();
        known.uploading.clear();
    }
}

/// The share server holds `file`'s bytes under `hash`.
pub(crate) fn shared(app: &mut App, canvas: &CanvasId, file: String, hash: String) {
    let known = app.assets.canvases.entry(canvas.clone()).or_default();
    known.answer(&file, &hash);
    known.seen.insert(file.clone(), hash.clone());
    name_hash(app, canvas, file, hash);
}

/// The shell wrote `file` from the share server: it is shown from disk.
pub(crate) fn written(
    app: &mut App,
    canvas: &CanvasId,
    file: &str,
    hash: &str,
    effects: &mut Vec<Effect>,
) {
    let known = app.assets.canvases.entry(canvas.clone()).or_default();
    known.answer(file, hash);
    if *canvas != app.space.active().id {
        return;
    }
    if is_image_file(file) {
        images::reload(app, file, effects);
    } else if is_note_file(file) {
        let read = app.session.notes.get(file);
        if matches!(read, Some(NoteState::Missing | NoteState::Failed)) {
            effects.push(Effect::LoadNote {
                file: file.to_owned(),
            });
        }
    }
}

/// A peer named `theirs` for `file`, which holds `ours` in the folder.
pub(crate) fn conflict(
    app: &mut App,
    canvas: &CanvasId,
    file: &str,
    (theirs, ours): (String, String),
    effects: &mut Vec<Effect>,
) {
    let known = app.assets.canvases.entry(canvas.clone()).or_default();
    known.answer(file, &theirs);
    known.answer(file, &ours);
    name_hash(app, canvas, file.to_owned(), ours);
    let tag = app.fresh_id();
    let copy = edit::note::conflict_name(file, tag.get(..6).unwrap_or(&tag));
    let known = app.assets.canvases.entry(canvas.clone()).or_default();
    known.check(&copy, &theirs);
    known.peer_named.insert(copy.clone());
    effects.push(Effect::ShareFetchAsset {
        canvas: canvas.clone(),
        file: copy.clone(),
        hash: theirs.clone(),
    });
    name_hash(app, canvas, copy.clone(), theirs);
    let shown = *canvas == app.space.active().id
        && edit::note::show_beside(app, file, copy.clone(), effects);
    if !shown {
        tracing::warn!("{file} holds other bytes than a peer's; theirs are in {copy}");
    }
}

/// Makes `hash` the hash the canvas names for `file`, with no undo step.
fn name_hash(app: &mut App, canvas: &CanvasId, file: String, hash: String) {
    let document = if *canvas == app.space.active().id {
        &mut app.document
    } else if let Some(parked) = app.space.parked_mut(canvas) {
        &mut parked.document
    } else {
        return;
    };
    if document.asset(&file) == Some(hash.as_str()) {
        return;
    }
    let command = Command::SetAsset {
        file,
        hash: Some(hash),
    };
    if let Err(error) = document.apply(command) {
        tracing::warn!("a file's hash was refused: {error}");
    }
}
