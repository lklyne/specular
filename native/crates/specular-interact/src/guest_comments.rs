//! Guest comments: comments shown on the canvas that are kept somewhere
//! else, such as the share server's comment list a web viewer polls. They
//! sit in the document so marks, focus and reveal work on them, but they
//! are no undo step, and a shared canvas never sends them to its room.
//!
//! A guest with the id of one of the canvas's own comments shows in its
//! place, and the canvas's own comes back when the guest goes.

use std::borrow::Cow;
use std::collections::HashSet;

use specular_doc::{Annotation, AnnotationId, Command, Document};

use crate::App;

/// The guest comments of the active canvas.
#[derive(Debug, Clone, Default)]
pub(crate) struct Guests {
    comments: Vec<Annotation>,
    /// The canvas's own comments that a guest of the same id covers.
    covered: Vec<Annotation>,
}

/// Shows exactly `comments` as the guests, in place of the ones before.
pub(crate) fn show(app: &mut App, comments: Vec<Annotation>) {
    app.history.guests_changing(&app.document);
    take_out(app);
    app.guests.comments = comments;
    put_in(app);
    let ids = app.guests.ids();
    app.history.set_guests(ids, &mut app.document);
    let focused = app.session.focused_comment.as_ref();
    if focused.is_some_and(|id| app.document.annotation(id).is_none()) {
        app.session.focused_comment = None;
    }
}

/// Puts the guests back into a document that was just replaced, such as
/// the room's canvas a web viewer joined.
pub(crate) fn reopen(app: &mut App) {
    if app.guests.comments.is_empty() {
        return;
    }
    app.guests.covered.clear();
    app.history.guests_changing(&app.document);
    put_in(app);
    let ids = app.guests.ids();
    app.history.set_guests(ids, &mut app.document);
}

impl Guests {
    fn ids(&self) -> HashSet<AnnotationId> {
        self.comments.iter().map(|each| each.id.clone()).collect()
    }
}

/// The ids of the guest comments.
pub(crate) fn ids(app: &App) -> HashSet<AnnotationId> {
    app.guests.ids()
}

/// The document as it is shared: without the guests, and with the
/// canvas's own comments they cover.
pub(crate) fn shareable(app: &App) -> Cow<'_, Document> {
    if app.guests.comments.is_empty() {
        return Cow::Borrowed(&app.document);
    }
    let mut document = app.document.clone();
    for guest in &app.guests.comments {
        let own = app.guests.covered.iter().find(|each| each.id == guest.id);
        let command = match own {
            Some(own) => Command::ReplaceAnnotation(Box::new(own.clone())),
            None => Command::RemoveAnnotation(guest.id.clone()),
        };
        quietly(&mut document, command);
    }
    Cow::Owned(document)
}

/// Takes the guests out of the document. On a shared canvas the shared
/// document says what comes back in their place.
fn take_out(app: &mut App) {
    let shared = app.history.is_shared();
    let covered = std::mem::take(&mut app.guests.covered);
    for guest in std::mem::take(&mut app.guests.comments) {
        let own = covered.iter().find(|each| each.id == guest.id);
        let command = match own {
            Some(own) if !shared => Command::ReplaceAnnotation(Box::new(own.clone())),
            Some(_) | None => Command::RemoveAnnotation(guest.id),
        };
        quietly(&mut app.document, command);
    }
}

fn put_in(app: &mut App) {
    for guest in &app.guests.comments {
        let command = match app.document.annotation(&guest.id) {
            Some(own) => {
                app.guests.covered.push(own.clone());
                Command::ReplaceAnnotation(Box::new(guest.clone()))
            }
            None => Command::InsertAnnotation {
                annotation: Box::new(guest.clone()),
                at: app.document.annotations().len(),
            },
        };
        quietly(&mut app.document, command);
    }
}

/// Applies `command` with no undo step.
fn quietly(document: &mut Document, command: Command) {
    if let Err(error) = document.apply(command) {
        tracing::warn!("a guest comment was not shown: {error}");
    }
}
