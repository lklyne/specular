//! The shipped mod a block shows while its own mod has never loaded and
//! drawn.
//!
//! The block whose id is `sidebar` fills the sidebar region (ADR 0059,
//! `Layout::fill`): Command+B shows and hides it, and with its mod turned
//! off it shows the app's own sidebar. When the mod it names fails its
//! first load, throws on its first render, or is not there at all, it
//! shows the shipped `sidebar` mod instead, loaded from this build's own
//! copy of it (`mods/.pristine`, written afresh and read back each time,
//! never through a link) and handed the shipped layout's props for it, not
//! the broken mod's, so a person who broke the shipped folder in place, or
//! a damaged install, still gets the canvas list. The broken mod's
//! `.error` is written as for any copy and the window names it in a notice
//! ([`ModSet::stand_ins`]). A save that fixes it, or new props from the
//! layout, loads it on trial: drawn out of sight, the stand-in and the
//! notice kept, until its first render builds without throwing; one that
//! throws goes back to the stand-in with why in `.error`. Once a mod has
//! drawn in its block it has no stand-in: a save that does not load keeps
//! its last good build, as every copy does, and one that loads but throws
//! in `render` shows that error in the block.

use std::sync::OnceLock;

use gpui::{AnyView, App, Window};
use serde_json::{Map, Value};
use specular_interact::mods::StandIn;
use specular_interact::{Layout, Region};

use super::{Held, ModCopy, ModSet, Slot, clear_error, mod_dir, write_error};
use crate::runner::Mod;
use crate::shipped;

/// The shipped sidebar mod.
const SIDEBAR: &str = "sidebar";

/// The shipped mod a copy falls back to, and what that one is handed.
#[derive(Debug, Clone, PartialEq)]
pub struct Fallback {
    /// The shipped mod's name.
    pub name: &'static str,
    /// Its props: the shipped layout's for it, with the block's own
    /// `material` and `background`.
    pub props: Value,
}

/// The shipped mod the layout block `id` shows while its own has never
/// loaded and drawn: the sidebar for the block that fills the sidebar
/// region, else none, and such a block shows why its mod did not load.
/// `block` is the block's own `material` and `background`.
pub(super) fn for_block(id: &str, block: Map<String, Value>) -> Option<Fallback> {
    (id == Region::Sidebar.name()).then(|| {
        let mut props = shipped_props().clone();
        props.extend(block);
        Fallback {
            name: SIDEBAR,
            props: Value::Object(props),
        }
    })
}

/// The props the shipped layout gives its sidebar block.
fn shipped_props() -> &'static Map<String, Value> {
    static SHIPPED: OnceLock<Map<String, Value>> = OnceLock::new();
    SHIPPED.get_or_init(|| {
        let layout = Layout::shipped();
        (layout.mods().into_iter())
            .find(|(id, name, _)| id == Region::Sidebar.name() && *name == SIDEBAR)
            .map_or_else(Map::new, |(_, _, props)| props.clone())
    })
}

/// The copies on trial when the window last brought the set in step.
#[derive(Clone)]
pub struct Trials(Vec<AnyView>);

impl std::fmt::Debug for Trials {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("Trials").field(&self.0.len()).finish()
    }
}

impl Trials {
    /// Whether one of them has rendered, so a sync now settles it.
    pub fn rendered(&self, cx: &App) -> bool {
        (self.0.iter()).any(|view| crate::runner::first_render(view.clone(), cx).is_some())
    }
}

/// The id the stand-in for the copy `id` goes by: its own props and reads,
/// apart from those of the mod it stands in for.
pub(super) fn id(copy: &str) -> String {
    format!("{copy}.stand-in")
}

impl ModSet {
    /// The stand-in for `copy`, whose load or first render just failed:
    /// `shown`, the one it already shows, else its shipped mod loaded
    /// afresh, else none. The second value is whether one was loaded now.
    pub(super) fn stand_in(
        &mut self,
        copy: &ModCopy,
        shown: Option<Box<Mod>>,
        window: &mut Window,
        cx: &mut App,
    ) -> (Option<Box<Mod>>, bool) {
        if shown.is_some() {
            return (shown, false);
        }
        let Some(name) = copy.fallback_name() else {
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
        match Mod::load(&id(&copy.id), &dir, &data, &self.hosting, window, cx) {
            Ok(loaded) => (Some(Box::new(loaded)), true),
            Err(error) => {
                tracing::warn!("the shipped `{name}` did not load either: {error:#}");
                (None, false)
            }
        }
    }

    /// Settles `copy` if it is on trial and has rendered: one that built
    /// takes its block, its `.error` taken away; one that threw is let go,
    /// why written to its `.error` with the props it rendered with, and the
    /// stand-in is drawn again (loaded now if it had none). One not yet
    /// rendered takes the props just published, which its render will be
    /// handed. Returns whether the copy changed.
    pub(super) fn settle(&mut self, copy: &ModCopy, window: &mut Window, cx: &mut App) -> bool {
        let rendered = match self.slots.get_mut(&copy.id) {
            Some(Held {
                slot: Slot::Trial { loaded, props, .. },
                ..
            }) => {
                let rendered = loaded.first_render(cx);
                if rendered.is_none() {
                    props.clone_from(&copy.props);
                }
                rendered
            }
            Some(_) | None => None,
        };
        let Some(rendered) = rendered else {
            return false;
        };
        let Some(Held {
            name,
            stand_in: fallback,
            slot:
                Slot::Trial {
                    loaded,
                    stamp,
                    props,
                    stand_in,
                },
        }) = self.slots.remove(&copy.id)
        else {
            return false;
        };
        let dir = mod_dir(&self.folder, &name);
        let slot = match rendered {
            Ok(()) => {
                clear_error(&name, &dir);
                Slot::Ready { loaded, stamp }
            }
            Err(error) => {
                let error = format!("rendering mod `{name}`: {error}");
                tracing::warn!("mod `{name}` did not draw: {error}");
                write_error(&name, &dir, &error);
                drop(loaded);
                self.hosting.reads.borrow_mut().forget(&copy.id);
                let (stand_in, _) = self.stand_in(copy, stand_in, window, cx);
                Slot::Failed {
                    error,
                    stamp,
                    props,
                    stand_in,
                }
            }
        };
        let held = Held {
            name,
            stand_in: fallback,
            slot,
        };
        self.slots.insert(copy.id.clone(), held);
        true
    }

    /// The copies on trial behind a stand-in, for the window to draw out of
    /// sight so their first render runs.
    pub fn trials(&self, cx: &App) -> Vec<AnyView> {
        (self.slots.values())
            .filter_map(|held| match &held.slot {
                Slot::Trial {
                    loaded,
                    stand_in: Some(_),
                    ..
                } => Some(loaded.view(cx)),
                Slot::Ready { .. } | Slot::Failed { .. } | Slot::Trial { .. } => None,
            })
            .collect()
    }

    /// Every copy on trial, drawn in its block or out of sight, or `None`
    /// when there is none: once a frame has drawn, [`Trials::rendered`]
    /// says whether the next sync has one to settle. A trial in a block
    /// that is not drawn renders only once it is, so the window asks after
    /// each frame rather than drawing again until it settles.
    pub fn on_trial(&self, cx: &App) -> Option<Trials> {
        let views: Vec<AnyView> = (self.slots.values())
            .filter_map(|held| match &held.slot {
                Slot::Trial { loaded, .. } => Some(loaded.view(cx)),
                Slot::Ready { .. } | Slot::Failed { .. } => None,
            })
            .collect();
        (!views.is_empty()).then_some(Trials(views))
    }

    /// The blocks drawn with a shipped mod because their own has never
    /// loaded and drawn, in id order, for the window to name in a notice.
    pub fn stand_ins(&self) -> Vec<StandIn> {
        (self.slots.iter())
            .filter_map(|(id, Held { name, slot, .. })| match slot {
                Slot::Failed {
                    stand_in: Some(shown),
                    ..
                }
                | Slot::Trial {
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
                Slot::Ready { .. } | Slot::Failed { .. } | Slot::Trial { .. } => None,
            })
            .collect()
    }
}
