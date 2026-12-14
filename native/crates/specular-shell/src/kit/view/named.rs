//! Where each model control is on screen, by the model's name for it.
//!
//! Every element that draws a model control holds a [`mark`]: a child that
//! paints nothing and notes its parent's bounds as GPUI lays the frame out.
//! A script then clicks `shape.color` wherever the Kit put it; a headless
//! run presses it by name from the models. The names are
//! the models' own, so a dropdown's trigger is the dropdown's name and a
//! stepper's two buttons are its `.dec` and `.inc`. A mod's button is
//! marked with [`mod_mark`], which also keeps a hitbox, so `control.press`
//! can tell whether something that blocks the mouse is in front of it
//! (not whether its own button takes the click: see [`mod_controls`]).
//!
//! The list is of the frame GPUI last laid out. A control scrolled out of
//! its list is not in it: a click at its centre would land on something
//! else.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

use glam::Vec2;
use gpui_kit::{
    Bounds, Hitbox, HitboxBehavior, IntoElement, Pixels, SharedString, Styled as _, Window, canvas,
    point, px,
};
use specular_interact::ControlId;

/// A marked control in the frame being laid out.
struct Marked {
    name: String,
    centre: Vec2,
    /// A mod's mark keeps the hitbox of its bounds, which takes no input,
    /// and the mod copy that drew it.
    by_mod: Option<(Hitbox, Option<SharedString>)>,
    /// Whether it was painted: what an invisible box holds is laid out
    /// and given hitboxes, but never painted.
    painted: bool,
}

/// A mod's mark a press at its middle reaches, as the window drew it:
/// what `control.press` clicks, and what tells it apart from another mark
/// of the same name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DrawnMark {
    /// The control name.
    pub(crate) id: ControlId,
    /// The mod copy whose view drew it, if it was drawn inside one.
    copy: Option<SharedString>,
    /// Which of the marks of this name it is, in paint order from 0.
    occurrence: usize,
    /// Its middle, in whole points from the window's content corner.
    at: (i32, i32),
}

impl DrawnMark {
    /// Where a press on it lands.
    pub(crate) fn at(&self) -> Vec2 {
        Vec2::new(self.at.0 as f32, self.at.1 as f32)
    }
}

thread_local! {
    /// The controls of the frame being laid out, in paint order.
    static SHOWN: RefCell<Vec<Marked>> = const { RefCell::new(Vec::new()) };
}

/// Forgets the last frame's controls. The root view calls it as it renders.
pub(crate) fn begin_frame() {
    SHOWN.with(|shown| shown.borrow_mut().clear());
}

fn centre(bounds: Bounds<Pixels>) -> Vec2 {
    let centre = bounds.center();
    Vec2::new(f32::from(centre.x), f32::from(centre.y))
}

/// The marking element, noting the bounds of what it is a child of.
fn marking(id: &ControlId, by_mod: bool) -> impl IntoElement + use<> {
    let name = id.as_str().to_owned();
    canvas(
        move |bounds, window, _| {
            // What an enclosing scroll list cuts off cannot be clicked.
            if !window.content_mask().bounds.contains(&bounds.center()) {
                return None;
            }
            let by_mod = by_mod.then(|| {
                let hitbox = window.insert_hitbox(bounds, HitboxBehavior::Normal);
                (hitbox, crate::mods::owner())
            });
            let centre = centre(bounds);
            SHOWN.with(|shown| {
                let mut shown = shown.borrow_mut();
                shown.push(Marked {
                    name,
                    centre,
                    by_mod,
                    painted: false,
                });
                Some(shown.len() - 1)
            })
        },
        |_, at: Option<usize>, _, _| {
            if let Some(at) = at {
                SHOWN.with(|shown| {
                    if let Some(marked) = shown.borrow_mut().get_mut(at) {
                        marked.painted = true;
                    }
                });
            }
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

/// An element that notes where the control named `id` is: the bounds of
/// what it is a child of.
pub(crate) fn mark(id: &ControlId) -> impl IntoElement + use<> {
    marking(id, false)
}

/// [`mark`] for a button a mod draws, which `control.press` may click.
pub(crate) fn mod_mark(id: &ControlId) -> impl IntoElement + use<> {
    marking(id, true)
}

/// The names of the Kit's controls on screen and the middle of each, in
/// points from the window's content corner, in paint order.
pub(crate) fn shown() -> Vec<(String, Vec2)> {
    SHOWN.with(|shown| {
        (shown.borrow().iter())
            .map(|marked| (marked.name.clone(), marked.centre))
            .collect()
    })
}

/// Whether a press at `at` reaches `hitbox`: nothing in front of it takes
/// the press.
fn reached(hitbox: &Hitbox, at: Vec2, window: &Window) -> bool {
    hitbox.is_hovered_at(point(px(at.x), px(at.y)), window)
}

/// The controls mods marked in the frame GPUI last drew that a press at
/// their middle reaches: painted (not inside an invisible box), in view,
/// and under nothing that blocks the mouse (a dialog's scrim, an open list,
/// a drag held). A name marked more than once is its frontmost such mark,
/// as a scripted `control NAME` clicks the frontmost. In the order their
/// marks were painted.
///
/// GPUI does not say which element a click at a point reaches, only
/// whether something blocking the mouse is in front: a mark under a
/// later sibling that takes clicks without blocking the mouse, or on a
/// glyph whose button has no click handler, is listed though its click
/// reaches another element or none.
pub(crate) fn mod_controls(window: &Window) -> Vec<DrawnMark> {
    SHOWN.with(|shown| {
        let shown = shown.borrow();
        let mut seen: HashMap<&str, usize> = HashMap::new();
        let marks: Vec<(&Marked, usize)> = (shown.iter())
            .filter(|marked| marked.by_mod.is_some() && marked.painted)
            .map(|marked| {
                let count = seen.entry(marked.name.as_str()).or_default();
                *count += 1;
                (marked, *count - 1)
            })
            .collect();
        // Front to back, one press test a mark until each name has one.
        let mut found: HashSet<&str> = HashSet::new();
        let mut drawn: Vec<DrawnMark> = Vec::new();
        for (marked, occurrence) in marks.into_iter().rev() {
            let Some((hitbox, copy)) = &marked.by_mod else {
                continue;
            };
            if found.contains(marked.name.as_str()) || !reached(hitbox, marked.centre, window) {
                continue;
            }
            found.insert(marked.name.as_str());
            drawn.push(DrawnMark {
                id: ControlId::from(marked.name.clone()),
                copy: copy.clone(),
                occurrence,
                at: (
                    marked.centre.x.round() as i32,
                    marked.centre.y.round() as i32,
                ),
            });
        }
        drawn.reverse();
        drawn
    })
}
