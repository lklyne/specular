//! A Document on a shared canvas (ADR 0065). The document holds each
//! Document's text, so it reaches peers through the shared document's
//! `notes` map (ADR 0048):
//!
//! - The working text of an edit goes into the document each time it is
//!   written to its file, a moment after typing stops, and before a peer's
//!   change lands, so peers see it as it is typed. Each time is an undo
//!   step of its own, holding only the span typed since the last, so an
//!   undo takes back this peer's typing and leaves a peer's, and two people
//!   typing in one Document both keep their typing.
//! - A peer's change to the text being edited is taken into the edit, with
//!   the caret kept on the text it was on.
//! - A shell with the space folder holds every Document's text it reads, so
//!   what peers see is the file, not an older copy of it. A file a peer
//!   named is the exception: it is never read into the shared document, and
//!   never read at all when it is outside the space folder.
//! - A text a peer changed is written to its file when the canvas shows
//!   the file and it is a markdown file inside the space folder. A file
//!   this app has not read is only ever made: when the shell finds one
//!   there and refuses the write, the folder's text is kept and the peer's
//!   goes to a conflict copy.

use std::ops::Range;

use specular_doc::Command;

use super::history::EditHistory;
use super::{note, segment};
use crate::notes::{self, NoteState};
use crate::{App, Effect, update};

/// Whether a Document's edit shares its text as it goes: on a shared
/// canvas. Elsewhere ending the edit is the one undo step.
pub(crate) fn shares(app: &App) -> bool {
    app.history.is_shared()
}

/// Makes the working text of the Document being edited an undo step, when
/// the canvas is shared and the text differs from what the document holds.
pub(crate) fn share_working_text(app: &mut App, effects: &mut Vec<Effect>) {
    if !shares(app) {
        return;
    }
    let Some(edit) = app.session.editing.as_ref() else {
        return;
    };
    let Some(save) = edit.note.as_ref() else {
        return;
    };
    let (file, text, origin) = (
        save.file.clone(),
        edit.text.clone(),
        edit.origin.text.clone(),
    );
    step_text(app, &file, text, &origin, effects);
}

/// Makes `text` the text of `file` as one undo step, when the document
/// holds another. A file the document holds no text for first holds
/// `origin`, the text the edit started from, for the undo to go back to.
pub(super) fn step_text(
    app: &mut App,
    file: &str,
    text: String,
    origin: &str,
    effects: &mut Vec<Effect>,
) {
    if app.document.note(file).is_none() {
        note::hold(app, file, origin);
    }
    if app.document.note(file) == Some(text.as_str()) {
        return;
    }
    let step = Command::SetNote {
        file: file.to_owned(),
        text: Some(text),
    };
    update::document_step(app, step, effects);
}

/// A peer changed the shared document: the Document being edited takes the
/// text the document now holds for its file. The editor's own undo is
/// forgotten, since its steps hold texts without the peer's change.
pub(crate) fn take_peer_text(app: &mut App) {
    let App {
        document, session, ..
    } = app;
    let Some(edit) = session.editing.as_mut() else {
        return;
    };
    let Some(theirs) = (edit.note.as_ref()).and_then(|save| document.note(&save.file)) else {
        return;
    };
    if theirs == edit.text {
        return;
    }
    let (start, removed, inserted) = specular_sync::changed_span(&edit.text, theirs);
    let range = start..start + removed;
    edit.composition = (edit.composition.take()).and_then(|it| shifted(it, &range, inserted.len()));
    edit.splice_around(range, inserted);
    edit.caret = segment::floor(&edit.text, edit.caret);
    edit.anchor = segment::floor(&edit.text, edit.anchor);
    edit.history = EditHistory::default();
}

/// `composition` after `range` was replaced by `inserted` bytes, or `None`
/// when the replaced text was part of it.
fn shifted(
    composition: Range<usize>,
    range: &Range<usize>,
    inserted: usize,
) -> Option<Range<usize>> {
    if composition.end <= range.start {
        Some(composition)
    } else if composition.start >= range.end {
        let by = |offset: usize| offset - range.len() + inserted;
        Some(by(composition.start)..by(composition.end))
    } else {
        None
    }
}

/// A peer's change landed: every file whose held text it changed is
/// written. A peer may name any path, so only markdown files inside the
/// space folder that the canvas shows are written.
pub(crate) fn write_received(
    app: &mut App,
    before: &[(String, String)],
    effects: &mut Vec<Effect>,
) {
    for (file, text) in note::held(app) {
        let same = before.iter().any(|(was, old)| *was == file && *old == text);
        if same {
            continue;
        }
        let allowed = crate::space_file::peer_may_write(&file)
            && crate::is_note_file(&file)
            && notes::shows(&app.document, &file);
        if !allowed {
            tracing::warn!(
                file,
                "a peer's Document names a file it may not write; not written"
            );
            continue;
        }
        let read = matches!(app.session.notes.get(&file), Some(NoteState::Ready(_)));
        if !read {
            app.session.notes.writing_unread(&file);
        }
        note::write(app, &file, &text, effects);
    }
}

/// Whether a read of `file` may go into the shared document: not when a
/// peer named it on a shared canvas.
pub(crate) fn may_hold(app: &App, file: &str) -> bool {
    !(app.history.is_shared() && crate::shared_assets::is_peer_named(app, file))
}

/// Whether `file` may be read at all: not when a peer named it outside the
/// space folder.
pub(crate) fn may_read(app: &App, file: &str) -> bool {
    crate::space_file::peer_may_write(file) || !crate::shared_assets::is_peer_named(app, file)
}

/// Whether the text read from `file` is to be held: on a shared canvas,
/// by a shell with the space folder, whose files are what peers should see.
pub(crate) fn holds_reads(app: &App) -> bool {
    app.caps.folder && app.history.is_shared()
}

/// Holds the text read for every Document the canvas shows, before it is
/// shared, when the shell has the space folder.
pub(crate) fn hold_read(app: &mut App) {
    if !app.caps.folder {
        return;
    }
    let read: Vec<(String, String)> = (app.document.entities())
        .filter_map(|entity| notes::note_file(&entity.kind))
        .filter_map(|file| match app.session.notes.get(file) {
            Some(NoteState::Ready(text)) => Some((file.to_owned(), text.to_string())),
            Some(NoteState::Loading | NoteState::Missing | NoteState::Failed) | None => None,
        })
        .collect();
    for (file, text) in read {
        note::hold(app, &file, &text);
    }
}
