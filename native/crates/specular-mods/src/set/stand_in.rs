//! The shipped mod a block shows while its own mod has never loaded.
//!
//! The block whose id is `sidebar` fills the sidebar region (ADR 0059,
//! `Layout::fill`): Command+B shows and hides it, and with its mod turned
//! off it shows the app's own sidebar. When the mod it names fails its
//! first load, or is not there at all, it shows the shipped `sidebar` mod
//! instead, loaded from this build's own copy of it (`mods/.pristine`,
//! written afresh and read back each time, never through a link), so a
//! person who broke the shipped folder in place, or a damaged install,
//! still gets the canvas list. The broken mod's `.error` is written as for
//! any copy, a save that fixes it swaps it in, and the window names it in a
//! notice ([`ModSet::stand_ins`]). A mod that loaded once and then broke
//! keeps its last good build instead, as every copy does.

use gpui::{App, Window};
use specular_interact::Region;
use specular_interact::mods::StandIn;

use super::{Held, ModCopy, ModSet, Slot, mod_dir};
use crate::runner::Mod;
use crate::shipped;

/// The shipped sidebar mod.
const SIDEBAR: &str = "sidebar";

/// The shipped mod the layout block `id` shows while its own has never
/// loaded: the sidebar for the block that fills the sidebar region, else
/// none, and such a block shows why its mod did not load.
pub(super) fn for_block(id: &str) -> Option<&'static str> {
    (id == Region::Sidebar.name()).then_some(SIDEBAR)
}

impl ModSet {
    /// The stand-in for `copy`, whose load just failed and which held
    /// `old`: the one it already shows, else its shipped mod loaded
    /// afresh, else none. The second value is whether one was loaded now.
    pub(super) fn stand_in(
        &mut self,
        copy: &ModCopy,
        old: Option<Slot>,
        window: &mut Window,
        cx: &mut App,
    ) -> (Option<Box<Mod>>, bool) {
        if let Some(Slot::Failed {
            stand_in: Some(shown),
            ..
        }) = old
        {
            // The failed load began the copy's reads afresh; the stand-in
            // renders again to read what it reads.
            self.hosting.reads.borrow_mut().forget(&copy.id);
            self.seen = None;
            return (Some(shown), false);
        }
        let Some(name) = copy.stand_in else {
            return (None, false);
        };
        let dir = match shipped::write_pristine(&self.folder, name) {
            Some(Ok(dir)) => dir,
            Some(Err(error)) => {
                tracing::warn!("the shipped `{name}` for `{}`: {error}", copy.id);
                return (None, false);
            }
            None => return (None, false),
        };
        let data = self.folder.join(".data").join(name);
        match Mod::load(&copy.id, &dir, &data, &self.hosting, window, cx) {
            Ok(loaded) => (Some(Box::new(loaded)), true),
            Err(error) => {
                tracing::warn!("the shipped `{name}` did not load either: {error:#}");
                (None, false)
            }
        }
    }

    /// The blocks drawn with a shipped mod because their own has never
    /// loaded, in id order, for the window to name in a notice.
    pub fn stand_ins(&self) -> Vec<StandIn> {
        (self.slots.iter())
            .filter_map(|(id, Held { name, slot, .. })| match slot {
                Slot::Failed {
                    stand_in: Some(shown),
                    ..
                } => Some(StandIn {
                    block: id.clone(),
                    name: name.clone(),
                    shown: (shown.dir().file_name())
                        .map_or_else(String::new, |shown| shown.to_string_lossy().into_owned()),
                    error_file: (shipped::error_file(&mod_dir(&self.folder, name)))
                        .display()
                        .to_string(),
                }),
                Slot::Ready { .. } | Slot::Failed { .. } => None,
            })
            .collect()
    }
}
