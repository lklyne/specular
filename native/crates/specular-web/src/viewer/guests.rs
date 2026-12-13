//! An edit link resolving or deleting one of the server's comments (ADR
//! 0065). The comment is a guest on the canvas: the change is made there
//! as for any comment, then goes to the server's comment routes, since the
//! room never holds it and the next list would put it back.

use serde::Serialize;
use specular_doc::AnnotationStatus;

use super::Viewer;

/// A change made here to a comment the server holds, for the page to send
/// to its comment routes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "change", rename_all = "lowercase")]
pub enum GuestChange {
    /// Its status changed: `PATCH /docs/:id/comments/:cid`.
    Status {
        /// The comment.
        id: String,
        /// What it is now.
        status: AnnotationStatus,
    },
    /// It was deleted: `DELETE /docs/:id/comments/:cid`.
    Deleted {
        /// The comment.
        id: String,
    },
}

impl Viewer {
    /// The changes made here to the server's comments since the last call.
    pub fn take_guest_changes(&mut self) -> Vec<GuestChange> {
        std::mem::take(&mut self.guest_out)
    }

    /// Notes what input did to the server's comments: one gone from the
    /// canvas was deleted, one whose status moved was resolved or opened
    /// again. They are held as changed until the server lists them anew.
    pub(super) fn note_guest_changes(&mut self) {
        let document = self.app.document();
        let out = &mut self.guest_out;
        self.remote
            .retain_mut(|guest| match document.annotation(&guest.id) {
                None => {
                    out.push(GuestChange::Deleted {
                        id: guest.id.as_str().to_owned(),
                    });
                    false
                }
                Some(now) if now.status != guest.status => {
                    guest.status = now.status;
                    out.push(GuestChange::Status {
                        id: guest.id.as_str().to_owned(),
                        status: now.status,
                    });
                    true
                }
                Some(_) => true,
            });
    }
}
