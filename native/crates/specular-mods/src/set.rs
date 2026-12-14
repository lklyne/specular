//! [`ModSet`]: the copies of mods a window runs, loaded and kept in step.
//!
//! The window hands it every copy it runs each time it draws. It publishes
//! each copy's `props`, loads a copy the first time it is named, and loads
//! it again when its source changes: a good load takes the copy's place, a
//! bad one keeps the old build running. A copy that never loaded and drew
//! is loaded again when its source or its props change. Either way a load that fails
//! writes `<name>.error` beside the mod and a good one takes it away, so a
//! broken save says why on disk as a broken first load does. A sidebar
//! block whose mod fails its first load or its first render shows the
//! shipped sidebar until it loads and renders ([`stand_in`]). It renders a
//! mod again only when a key it read moved.

mod copy;
mod source;
mod stand_in;

pub use self::copy::ModCopy;
pub use self::source::{SOURCE_POLL, SourceStamp, mod_dir, source_stamp};
use self::source::{only_skin, stamp};
pub use self::stand_in::{Fallback, Trials};

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::Instant;

use gpui::{AnyView, App, Window};
use serde_json::{Value, json};

use crate::host::Hosting;
use crate::runner::Mod;
use crate::shipped;

enum Slot {
    /// The build running, and its source as it was loaded or last failed
    /// to load again.
    Ready {
        loaded: Box<Mod>,
        stamp: SourceStamp,
    },
    /// Why it did not load or first render, its source and the props it
    /// was handed then, with the shipped mod drawn in its place, if its
    /// block has one. Either moving loads it again.
    Failed {
        error: String,
        stamp: SourceStamp,
        props: Value,
        stand_in: Option<Box<Mod>>,
    },
    /// Loaded, in a block with a stand-in, and not yet drawn: the stand-in
    /// it had stays in its place, and it is drawn out of sight, until its
    /// first render says whether it draws ([`stand_in`]). `props` are the
    /// ones its next render is handed, the last published.
    Trial {
        loaded: Box<Mod>,
        stamp: SourceStamp,
        props: Value,
        stand_in: Option<Box<Mod>>,
    },
}

impl Slot {
    fn stamp(&self) -> SourceStamp {
        match self {
            Self::Ready { stamp, .. } | Self::Failed { stamp, .. } | Self::Trial { stamp, .. } => {
                *stamp
            }
        }
    }

    /// The mod its block draws.
    fn shown(&self) -> Option<&Mod> {
        match self {
            Self::Ready { loaded, .. }
            | Self::Trial {
                loaded,
                stand_in: None,
                ..
            }
            | Self::Failed {
                stand_in: Some(loaded),
                ..
            }
            | Self::Trial {
                stand_in: Some(loaded),
                ..
            } => Some(loaded),
            Self::Failed { stand_in: None, .. } => None,
        }
    }

    /// Every mod it runs: the one shown and one on trial.
    fn running(&self) -> impl Iterator<Item = &Mod> {
        let trial = match self {
            Self::Trial {
                loaded,
                stand_in: Some(_),
                ..
            } => Some(&**loaded),
            Self::Ready { .. } | Self::Failed { .. } | Self::Trial { .. } => None,
        };
        self.shown().into_iter().chain(trial)
    }

    /// The shipped mod drawn in its place, which a slot taking its place
    /// keeps.
    fn into_stand_in(self) -> Option<Box<Mod>> {
        match self {
            Self::Failed { stand_in, .. } | Self::Trial { stand_in, .. } => stand_in,
            Self::Ready { .. } => None,
        }
    }
}

/// What a block shows for the copy it names.
#[derive(Debug)]
pub enum Placed<'a> {
    /// The mod's view.
    View(AnyView),
    /// Why the mod did not load.
    Failed {
        /// The mod the copy is of.
        name: &'a str,
        /// Why.
        error: &'a str,
    },
}

/// A copy as loaded: the mod it is of and the shipped mod it falls back
/// to, which together say whether a copy named later is the same one.
struct Held {
    name: String,
    stand_in: Option<&'static str>,
    slot: Slot,
}

impl Held {
    fn holds(&self, copy: &ModCopy) -> bool {
        self.name == copy.name && self.stand_in == copy.fallback_name()
    }
}

/// The mods a layout names, by name.
pub struct ModSet {
    folder: PathBuf,
    hosting: Hosting,
    /// Each copy by its id.
    slots: BTreeMap<String, Held>,
    /// The state's clock when the mods were last brought in step.
    seen: Option<u64>,
    /// When the loaded mods' source was last looked at.
    looked: Option<Instant>,
    /// The icon names with no glyph already said in the log.
    warned: BTreeSet<String>,
}

impl std::fmt::Debug for ModSet {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ModSet")
            .field("folder", &self.folder)
            .field("mods", &self.slots.keys().collect::<Vec<_>>())
            .finish_non_exhaustive()
    }
}

impl ModSet {
    /// The mods in `folder` (`<app home>/mods`), reaching the app through
    /// `hosting`. Their own data is kept under `folder/.data/<name>`.
    pub fn new(folder: PathBuf, hosting: Hosting) -> Self {
        Self {
            folder,
            hosting,
            slots: BTreeMap::new(),
            seen: None,
            looked: None,
            warned: BTreeSet::new(),
        }
    }

    /// What every mod shares.
    pub fn hosting(&self) -> &Hosting {
        &self.hosting
    }

    /// Brings the mods in step with `copies`, every copy the window runs
    /// now: publishes each copy's props, loads what is newly named or was
    /// fixed since it failed, settles a copy on trial by its first render,
    /// and lets go of what is no longer named. Returns whether the set of
    /// copies loaded changed.
    pub fn sync(&mut self, copies: &[ModCopy], window: &mut Window, cx: &mut App) -> bool {
        for copy in copies {
            let mut revisions = self.hosting.revisions.borrow_mut();
            revisions.publish(&format!("mods/{}/props", copy.id), copy.props.clone());
            if let Some(fallback) = &copy.stand_in {
                let id = stand_in::id(&copy.id);
                revisions.publish(&format!("mods/{id}/props"), fallback.props.clone());
            }
        }
        let before = self.slots.len();
        let reads = self.hosting.reads.clone();
        self.slots.retain(|id, held| {
            let keep = copies.iter().any(|copy| copy.id == *id && held.holds(copy));
            if !keep {
                reads.borrow_mut().forget(id);
            }
            keep
        });
        let mut changed = self.slots.len() != before;
        let look = (self.looked).is_none_or(|at| at.elapsed() >= SOURCE_POLL);
        if look {
            self.looked = Some(Instant::now());
        }
        for copy in copies {
            changed |= self.settle(copy, window, cx);
            let dir = mod_dir(&self.folder, &copy.name);
            let slot = self.slots.get(&copy.id).map(|held| &held.slot);
            let known = slot.map(Slot::stamp);
            // A copy that failed with props that have since changed may
            // load and draw with the new ones, its source the same.
            let props_moved =
                matches!(slot, Some(Slot::Failed { props, .. }) if *props != copy.props);
            if known.is_some() && !look && !props_moved {
                continue;
            }
            let now = stamp(&dir);
            if known == Some(now) && !props_moved {
                continue;
            }
            let old = self.slots.remove(&copy.id).map(|held| held.slot);
            let slot = match (self.load(&copy.id, &copy.name, &dir, window, cx), old) {
                // A reload that fails keeps the build that runs, which
                // renders again to read what it reads afresh.
                (Err(_), Some(Slot::Ready { loaded, .. })) => {
                    self.hosting.reads.borrow_mut().forget(&copy.id);
                    self.seen = None;
                    Slot::Ready { loaded, stamp: now }
                }
                (Err(error), old) => {
                    let shown = old.and_then(Slot::into_stand_in);
                    let (stand_in, fresh) = self.stand_in(copy, shown, window, cx);
                    changed |= fresh;
                    Slot::Failed {
                        error,
                        stamp: now,
                        props: copy.props.clone(),
                        stand_in,
                    }
                }
                // In a block with a stand-in, it takes the stand-in's place
                // only once it has drawn.
                (Ok(loaded), old)
                    if copy.stand_in.is_some() && !matches!(old, Some(Slot::Ready { .. })) =>
                {
                    changed = true;
                    Slot::Trial {
                        loaded: Box::new(loaded),
                        stamp: now,
                        props: copy.props.clone(),
                        stand_in: old.and_then(Slot::into_stand_in),
                    }
                }
                (Ok(loaded), _) => {
                    changed = true;
                    clear_error(&copy.name, &dir);
                    Slot::Ready {
                        loaded: Box::new(loaded),
                        stamp: now,
                    }
                }
            };
            let held = Held {
                name: copy.name.clone(),
                stand_in: copy.fallback_name(),
                slot,
            };
            self.slots.insert(copy.id.clone(), held);
        }
        changed
    }

    /// Loads the copy `id` of the mod `name`. A load that fails writes why
    /// beside the mod.
    fn load(
        &self,
        id: &str,
        name: &str,
        dir: &Path,
        window: &mut Window,
        cx: &mut App,
    ) -> Result<Mod, String> {
        let data = self.folder.join(".data").join(name);
        let loaded = only_skin(name, dir)
            .and_then(|()| Mod::load(id, dir, &data, &self.hosting, window, cx));
        loaded.map_err(|error| {
            let error = format!("{error:#}");
            tracing::warn!("mod `{name}` did not load: {error}");
            write_error(name, dir, &error);
            error
        })
    }

    /// Says the mods' source changed, as a watcher saw: the next
    /// [`sync`](Self::sync) looks at it, however soon after the last look.
    pub fn source_changed(&mut self) {
        self.looked = None;
    }

    /// Lets go of the copy `id`, so the next [`sync`](Self::sync) that
    /// names it loads it afresh: a new instance, its constructor run
    /// again. An overlay starts this way each time it opens.
    pub fn restart(&mut self, id: &str) {
        if self.slots.remove(id).is_some() {
            self.hosting.reads.borrow_mut().forget(id);
        }
    }

    /// Renders again each mod that read a key which moved since the last
    /// call. Cheap when nothing moved, so it may be called on every draw.
    pub fn refresh(&mut self, cx: &mut App) {
        // A mod's icon with no glyph draws an empty box; the warning is
        // said once, as `specular mod check` reports it.
        for name in crate::lint::take_unknown_icons() {
            if let Some(problem) = crate::lint::unknown_icon(&name)
                && self.warned.insert(name)
            {
                self.hosting.host.notify("warning", &problem);
            }
        }
        let clock = self.hosting.revisions.borrow().clock();
        if self.seen == Some(clock) {
            return;
        }
        self.seen = Some(clock);
        for held in self.slots.values() {
            for loaded in held.slot.running() {
                loaded.refresh_if_stale(&self.hosting, cx);
            }
        }
    }

    /// What the copy `id` shows, or `None` when no copy by that id is
    /// loaded or failing.
    pub fn placed(&self, id: &str, cx: &App) -> Option<Placed<'_>> {
        let Held { name, slot, .. } = self.slots.get(id)?;
        if let Some(shown) = slot.shown() {
            return Some(Placed::View(shown.view(cx)));
        }
        match slot {
            Slot::Failed { error, .. } => Some(Placed::Failed { name, error }),
            Slot::Ready { .. } | Slot::Trial { .. } => None,
        }
    }

    /// The views of the loaded copies among `ids`, to draw out of sight so
    /// their scripts run.
    pub fn views(&self, ids: &[String], cx: &App) -> Vec<AnyView> {
        (ids.iter())
            .filter_map(|id| Some(self.slots.get(id)?.slot.shown()?.view(cx)))
            .collect()
    }

    /// Every mod loaded: the copies, the stand-ins and the copies on trial.
    pub fn loaded(&self) -> impl Iterator<Item = &Mod> {
        self.slots.values().flat_map(|held| held.slot.running())
    }

    /// What each loaded mod has cost, `GET /mods`'s body: renders, the mean
    /// and slowest script render in milliseconds, and the keys it read.
    pub fn stats(&self) -> Value {
        let reads = self.hosting.reads.borrow();
        let mods: Vec<Value> = (self.loaded())
            .map(|loaded| {
                let stats = loaded.stats();
                let mean = if stats.renders == 0 {
                    0.0
                } else {
                    stats.render_time.as_secs_f64() * 1000.0 / stats.renders as f64
                };
                json!({
                    "id": loaded.id(),
                    "renders": stats.renders,
                    "meanMs": (mean * 1000.0).round() / 1000.0,
                    "slowestMs": (stats.slowest.as_secs_f64() * 1e6).round() / 1000.0,
                    "reads": reads.read_by(loaded.id()),
                })
            })
            .collect();
        json!({ "mods": mods })
    }
}

/// Writes why the mod `name` in `dir` did not load or draw.
fn write_error(name: &str, dir: &Path, error: &str) {
    if let Err(write) = shipped::write_error(dir, error) {
        tracing::warn!("mod `{name}`: writing its error: {write}");
    }
}

/// Takes away why the mod `name` in `dir` did not load, now that it does.
fn clear_error(name: &str, dir: &Path) {
    if let Err(error) = shipped::clear_error(dir) {
        tracing::warn!("mod `{name}`: {error}");
    }
}
