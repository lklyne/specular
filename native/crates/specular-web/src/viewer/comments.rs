//! Comments to view or comment: the server's shown as guests, the ones
//! made here sent on, and any other change input made put back.

use std::collections::{HashMap, HashSet};

use specular_doc::{Annotation, AnnotationId};
use specular_interact::{Action, Event};

use super::Viewer;

impl Viewer {
    /// Gives the comment `id` the focus, or with `None` takes it away.
    pub fn focus_comment(&mut self, id: Option<AnnotationId>) {
        self.act(Action::FocusComment(id));
    }

    /// Brings the comment `id` into view and gives it the focus.
    pub fn reveal_comment(&mut self, id: AnnotationId) {
        self.act(Action::RevealComment(id));
    }

    /// The comment that has the focus.
    pub fn focused_comment(&self) -> Option<&AnnotationId> {
        self.app.focused_comment()
    }

    /// The comments the server holds now, oldest first. They replace the
    /// ones shown, once no comment is being written.
    pub fn set_comments(&mut self, comments: Vec<Annotation>) {
        let listed: HashSet<&AnnotationId> = comments.iter().map(|each| &each.id).collect();
        self.posted.retain(|each| !listed.contains(&each.id));
        self.remote = comments;
        self.comments_waiting = true;
        if self.app.comment_draft().is_none() {
            self.show_comments();
        }
    }

    /// The comments made here since the last call, for the page to send.
    pub fn take_new_comments(&mut self) -> Vec<Annotation> {
        std::mem::take(&mut self.outbox)
    }

    /// Shows the server's comments and the ones made here that it has yet
    /// to list, as guests over the canvas's own.
    pub(super) fn show_comments(&mut self) {
        self.comments_waiting = false;
        let guests = self.remote.iter().chain(&self.posted).cloned().collect();
        self.send(Event::GuestComments(guests));
        self.accept();
    }

    /// Puts back whatever input changed. A new comment the link allows
    /// goes to the server and stays shown as a guest.
    pub(super) fn hold(&mut self) {
        let document = self.app.document();
        let canvas_kept = document.entities().eq(self.accepted.entities())
            && document.edges().eq(self.accepted.edges())
            && document.order() == self.accepted.order();
        let before: HashMap<&AnnotationId, &Annotation> = (self.accepted.annotations().iter())
            .map(|each| (&each.id, each))
            .collect();
        let now: HashSet<&AnnotationId> =
            document.annotations().iter().map(|each| &each.id).collect();
        let kept = before
            .iter()
            .all(|(id, was)| document.annotation(id) == Some(*was) && now.contains(id));
        let new: Vec<Annotation> = (document.annotations().iter())
            .filter(|each| !before.contains_key(&each.id))
            .cloned()
            .collect();
        if canvas_kept && kept && new.is_empty() {
            return;
        }
        if !(canvas_kept && kept && self.can_comment()) {
            tracing::debug!("put back a change a viewer cannot make");
        }
        if self.can_comment() {
            self.posted.extend(new.iter().cloned());
            self.outbox.extend(new);
        }
        let focused = self.app.focused_comment().cloned();
        self.send(Event::DocumentOpened(Box::new(self.accepted.clone())));
        self.show_comments();
        if focused.is_some() {
            self.act(Action::FocusComment(focused));
        }
    }
}
