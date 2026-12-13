//! Guest annotations: comments shown on this peer's canvas that live
//! somewhere else, such as a share server's comment list, and so never go
//! into the shared document.

use std::collections::HashSet;

use specular_doc::{AnnotationId, Document};

use super::{CanvasSync, lock};

impl<S: Clone + Default> CanvasSync<S> {
    /// Holds the annotations `guests` out of the shared document from now
    /// on: changes to them are not shared, and a peer's change to an
    /// annotation of the same id is not applied.
    ///
    /// Call [`reconcile`](Self::reconcile) before the document's guests
    /// change and this once they have, so the guests are the only change in
    /// between. An annotation that stops being a guest is taken from the
    /// shared document, when it holds one by that id.
    pub fn set_guests(&mut self, guests: HashSet<AnnotationId>, document: &mut Document) {
        let leaving: Vec<String> = (self.shadow.guests().difference(&guests))
            .map(|id| id.as_str().to_owned())
            .collect();
        self.shadow.set_guests(guests);
        if !leaving.is_empty() {
            let mut dirty = lock(&self.dirty);
            dirty.annotations.extend(leaving);
            dirty.annotation_order = true;
        }
        self.project(document);
    }
}
