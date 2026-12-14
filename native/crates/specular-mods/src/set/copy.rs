//! [`ModCopy`]: one copy of a mod the window runs, as a layout places it.

use serde_json::{Map, Value};

use super::stand_in::{self, Fallback};

/// One copy of a mod the window runs: in a block (its id is the block's),
/// an overlay, or out of sight (its id is the mod's name).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ModCopy {
    /// The name the copy goes by, which keys its props and its reads.
    pub id: String,
    /// The mod it is a copy of.
    pub name: String,
    /// What it is handed, as `props()`.
    pub props: Value,
    /// The shipped mod drawn in its place while its own has never loaded
    /// and drawn, and what that one is handed.
    pub stand_in: Option<Fallback>,
}

impl ModCopy {
    /// Every copy `layout` places, in its blocks and its overlays. A copy
    /// in a block with a `material` or a `background` has it in its props
    /// too, unless the layout set one, so the mod knows to leave its fill
    /// off: the material shows, or the block paints the fill (rounded where
    /// the layout rounds it).
    pub fn of_layout(layout: &specular_interact::Layout) -> Vec<Self> {
        (layout.mods().into_iter())
            .map(|(id, name, props)| {
                let node = layout.node(&id);
                let mut block = Map::new();
                let material = node.and_then(|node| node.material);
                if let Some(material) = material.and_then(|kind| serde_json::to_value(kind).ok()) {
                    block.insert("material".to_owned(), material);
                }
                if let Some(background) = node.and_then(|node| node.background.clone()) {
                    block.insert("background".to_owned(), background);
                }
                let mut props = props.clone();
                for (key, value) in &block {
                    props.entry(key).or_insert_with(|| value.clone());
                }
                Self {
                    stand_in: node.and_then(|_| stand_in::for_block(&id, block)),
                    id,
                    name: name.to_owned(),
                    props: Value::Object(props),
                }
            })
            .collect()
    }

    /// A copy of the mod `name` run out of sight, for its canvas items,
    /// tools and commands.
    pub fn background(name: &str) -> Self {
        Self {
            id: name.to_owned(),
            name: name.to_owned(),
            ..Self::default()
        }
    }

    /// The name of the shipped mod it falls back to.
    pub(super) fn fallback_name(&self) -> Option<&'static str> {
        self.stand_in.as_ref().map(|fallback| fallback.name)
    }
}
