//! Where each model control is on screen, by the model's name for it.
//!
//! Every element that draws a model control holds a [`mark`]: a child that
//! paints nothing and notes its parent's bounds as GPUI lays the frame out.
//! A script then clicks `shape.color` wherever the Kit put it; a headless
//! run presses it by name from the models. The names are
//! the models' own, so a dropdown's trigger is the dropdown's name and a
//! stepper's two buttons are its `.dec` and `.inc`. A mod's button is
//! marked with [`mod_mark`], which also keeps a hitbox, so `control.press`
//! can tell whether something in front of it would take the click.
//!
//! The list is of the frame GPUI last laid out. A control scrolled out of
//! its list is not in it: a click at its centre would land on something
//! else.

use std::cell::RefCell;

use glam::Vec2;
use gpui_kit::{
    Bounds, Hitbox, HitboxBehavior, IntoElement, Pixels, Styled as _, Window, canvas, point, px,
};
use specular_interact::ControlId;

/// A marked control in the frame being laid out.
struct Marked {
    name: String,
    centre: Vec2,
    /// A mod's mark keeps the hitbox of its bounds, which takes no input.
    by_mod: Option<Hitbox>,
}

thread_local! {
    /// The controls of the frame being laid out, in paint order.
    static SHOWN: RefCell<Vec<Marked>> = const { RefCell::new(Vec::new()) };
}

/// Forgets the last frame's controls. The root view calls it as it renders.
pub(super) fn begin_frame() {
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
            if window.content_mask().bounds.contains(&bounds.center()) {
                let by_mod = by_mod.then(|| window.insert_hitbox(bounds, HitboxBehavior::Normal));
                let centre = centre(bounds);
                SHOWN.with(|shown| {
                    (shown.borrow_mut()).push(Marked {
                        name,
                        centre,
                        by_mod,
                    });
                });
            }
        },
        |_, (), _, _| {},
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
/// their middle reaches: in view, and under nothing that takes the press
/// (a dialog's scrim, an open list, a drag held). In paint order, each name
/// once.
pub(crate) fn mod_controls(window: &Window) -> Vec<ControlId> {
    SHOWN.with(|shown| {
        let mut names: Vec<ControlId> = Vec::new();
        for marked in shown.borrow().iter() {
            let pressable = (marked.by_mod.as_ref())
                .is_some_and(|hitbox| reached(hitbox, marked.centre, window));
            if pressable && !names.iter().any(|name| name.as_str() == marked.name) {
                names.push(ControlId::from(marked.name.clone()));
            }
        }
        names
    })
}

/// Where a press on the mod's control `name` lands: the middle of its
/// frontmost mark, if a press there reaches it.
pub(crate) fn mod_control_at(name: &str, window: &Window) -> Result<Vec2, String> {
    SHOWN.with(|shown| {
        let shown = shown.borrow();
        let marked = (shown.iter().rev())
            .find(|marked| marked.name == name && marked.by_mod.is_some())
            .ok_or_else(|| format!("no mod draws `{name}` now"))?;
        match &marked.by_mod {
            Some(hitbox) if reached(hitbox, marked.centre, window) => Ok(marked.centre),
            _ => Err(format!("something in front of `{name}` takes the press")),
        }
    })
}
