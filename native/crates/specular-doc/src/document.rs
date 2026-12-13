//! [`Document`]: everything a `.canvas` file holds.

mod apply;
#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::{
    Annotation, AnnotationId, Edge, EdgeId, Entity, EntityId, ItemId, JsonMap, Kind, ModNeed,
};

/// A canvas: entities and edges in one stack order, plus annotations.
///
/// Reads are plain accessors. Writes go through
/// [`apply`](Self::apply), except [`extra_mut`](Self::extra_mut), which holds
/// view state that is not undoable.
///
/// References between items are ids and may dangle: a file written by
/// another tool can name a missing group or page, and loading must keep it.
/// Accessors that follow a reference return `None` or skip when it dangles.
#[derive(Debug, Clone)]
pub struct Document {
    entities: HashMap<EntityId, Entity>,
    edges: HashMap<EdgeId, Edge>,
    order: Vec<ItemId>,
    annotations: Vec<Annotation>,
    extra: JsonMap,
    /// The text of markdown files that have been edited, by the `file` path
    /// file entities name them with. Not saved: see [`Document::note`].
    notes: HashMap<String, String>,
    /// Which bytes each file holds on the share server, by the `file` path
    /// file entities name it with. Not saved: see [`Document::asset`].
    assets: HashMap<String, String>,
    /// See [`Document::stamp`]. Left out of equality.
    stamp: u64,
}

impl Default for Document {
    fn default() -> Self {
        Self {
            entities: HashMap::new(),
            edges: HashMap::new(),
            order: Vec::new(),
            annotations: Vec::new(),
            extra: JsonMap::new(),
            notes: HashMap::new(),
            assets: HashMap::new(),
            stamp: fresh_stamp(),
        }
    }
}

impl PartialEq for Document {
    fn eq(&self, other: &Self) -> bool {
        self.entities == other.entities
            && self.edges == other.edges
            && self.order == other.order
            && self.annotations == other.annotations
            && self.extra == other.extra
            && self.notes == other.notes
            && self.assets == other.assets
    }
}

/// A number no document has had yet.
pub(super) fn fresh_stamp() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

impl Document {
    /// An empty document.
    pub fn new() -> Self {
        Self::default()
    }

    /// The entity with this id.
    pub fn entity(&self, id: &EntityId) -> Option<&Entity> {
        self.entities.get(id)
    }

    /// The edge with this id.
    pub fn edge(&self, id: &EdgeId) -> Option<&Edge> {
        self.edges.get(id)
    }

    /// The annotation with this id.
    pub fn annotation(&self, id: &AnnotationId) -> Option<&Annotation> {
        self.annotations
            .iter()
            .find(|annotation| annotation.id == *id)
    }

    /// The text the document holds for the markdown file `file`: what its
    /// latest edit left, or what an undo or a redo put back. `None` for a
    /// file never edited here. The file on disk is the source of truth and
    /// this is never written to the `.canvas` (ADR 0023).
    pub fn note(&self, file: &str) -> Option<&str> {
        self.notes.get(file).map(String::as_str)
    }

    /// Every markdown file the document holds a text for, with the text.
    pub fn notes(&self) -> impl Iterator<Item = (&str, &str)> {
        (self.notes.iter()).map(|(file, text)| (file.as_str(), text.as_str()))
    }

    /// The hash the share server keeps the bytes of the file `file` under,
    /// when a peer of the shared canvas has told it (ADR 0065). The file in
    /// the space folder is the source of truth and this is never written to
    /// the `.canvas`; it is how a peer without the folder finds the bytes.
    pub fn asset(&self, file: &str) -> Option<&str> {
        self.assets.get(file).map(String::as_str)
    }

    /// Every file the document holds a share server hash for, with the hash.
    pub fn assets(&self) -> impl Iterator<Item = (&str, &str)> {
        (self.assets.iter()).map(|(file, hash)| (file.as_str(), hash.as_str()))
    }

    /// The stack order, back-to-front. Every entity and edge has one slot.
    pub fn order(&self) -> &[ItemId] {
        &self.order
    }

    /// Number of slots in the stack order: the index that inserts in front.
    pub fn stack_len(&self) -> usize {
        self.order.len()
    }

    /// An item's index in the stack order.
    pub fn stack_index(&self, item: &ItemId) -> Option<usize> {
        self.order.iter().position(|slot| slot == item)
    }

    /// Entities, back-to-front.
    pub fn entities(&self) -> impl DoubleEndedIterator<Item = &Entity> {
        self.order.iter().filter_map(|slot| match slot {
            ItemId::Entity(id) => self.entities.get(id),
            ItemId::Edge(_) => None,
        })
    }

    /// Edges, back-to-front.
    pub fn edges(&self) -> impl DoubleEndedIterator<Item = &Edge> {
        self.order.iter().filter_map(|slot| match slot {
            ItemId::Edge(id) => self.edges.get(id),
            ItemId::Entity(_) => None,
        })
    }

    /// Annotations, in file order.
    pub fn annotations(&self) -> &[Annotation] {
        &self.annotations
    }

    /// The entities whose `parent` is `group`, back-to-front.
    pub fn children(&self, group: &EntityId) -> impl Iterator<Item = &Entity> {
        self.entities()
            .filter(move |entity| entity.parent.as_ref() == Some(group))
    }

    /// The groups containing `id`, innermost first. Stops at a missing
    /// parent, and at a cycle a hand-edited file could contain.
    pub fn ancestors(&self, id: &EntityId) -> impl Iterator<Item = &Entity> {
        let mut next = self
            .entities
            .get(id)
            .and_then(|entity| entity.parent.as_ref());
        let mut remaining = self.entities.len();
        std::iter::from_fn(move || {
            remaining = remaining.checked_sub(1)?;
            let group = self.entities.get(next?)?;
            next = group.parent.as_ref();
            Some(group)
        })
    }

    /// The edges that start or end at `id`, back-to-front.
    pub fn edges_touching(&self, id: &EntityId) -> impl Iterator<Item = &Edge> {
        self.edges().filter(move |edge| edge.touches(id))
    }

    /// A number that changes whenever a command changes the document, and
    /// that no other document has unless it is an unchanged clone of this
    /// one. A caller that remembers it can tell that nothing changed
    /// without comparing. [`extra_mut`](Self::extra_mut) leaves it alone.
    pub fn stamp(&self) -> u64 {
        self.stamp
    }

    /// Unmodeled top-level fields of the file, such as `appState`.
    pub fn extra(&self) -> &JsonMap {
        &self.extra
    }

    /// Mutable access to the unmodeled top-level fields. These are outside
    /// the command system, so changing them is not an undo step.
    pub fn extra_mut(&mut self) -> &mut JsonMap {
        &mut self.extra
    }

    /// Gives the mod item `id` the display list it last drew. Not an undo
    /// step: a snapshot follows the item's props, which are. Returns whether
    /// anything changed; a change moves the [`stamp`](Self::stamp), so it is
    /// saved.
    pub fn set_mod_snapshot(&mut self, id: &EntityId, draws: Vec<crate::ModDraw>) -> bool {
        let Some(Entity {
            kind: Kind::Mod(item),
            ..
        }) = self.entities.get_mut(id)
        else {
            return false;
        };
        if item.snapshot.as_ref() == Some(&draws) {
            return false;
        }
        item.snapshot = Some(draws);
        self.stamp = fresh_stamp();
        true
    }

    /// The mods the canvas's items use, each once, in stacking order: what
    /// `specular.mods` lists.
    pub fn mod_needs(&self) -> Vec<ModNeed> {
        let mut needs: Vec<ModNeed> = Vec::new();
        for entity in self.entities() {
            if let Kind::Mod(item) = &entity.kind
                && !needs.iter().any(|need| need.name == item.name)
            {
                needs.push(item.need());
            }
        }
        needs
    }

    /// Whether an entity or edge already uses this id.
    fn stack_id_taken(&self, id: &str) -> bool {
        self.order.iter().any(|slot| slot.as_str() == id)
    }

    fn is_group(&self, id: &EntityId) -> bool {
        matches!(
            self.entities.get(id),
            Some(Entity {
                kind: Kind::Group(_),
                ..
            })
        )
    }
}
