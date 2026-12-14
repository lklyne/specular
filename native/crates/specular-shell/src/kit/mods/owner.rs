//! Which loaded mod drew the element being built, so a control mark can
//! say which instance drew it.
//!
//! [`owned`] wraps a copy's view in an element that takes the view's own
//! layout and sets the copy, and the loaded instance behind it, as the
//! owner while the view is laid out and painted. A mod's view builds its
//! elements as GPUI lays it out, so a mark takes its owner as it is built
//! (and, built outside any, as it is laid out): what a mod draws through
//! `deferred`, laid out after and outside the wrapper, keeps the owner of
//! the view that built it.
//!
//! The instance is the GPUI entity of the view. Loading a mod's script
//! again, or switching a block to a clone, makes a new view, so the same
//! copy in the same place is a different owner afterwards. A view drawn
//! out of sight (a background mod, a copy on trial) has no owner.

use std::cell::RefCell;

use gpui_kit::{
    AnyElement, App, Bounds, Element, ElementId, GlobalElementId, InspectorElementId, IntoElement,
    LayoutId, Pixels, SharedString, Window,
};

/// The loaded mod a view belongs to: the layout's copy and the instance
/// loaded for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Owner {
    /// The copy, as the layout names it.
    pub(crate) copy: SharedString,
    /// The view loaded for it, which a reload or a switch replaces.
    pub(crate) instance: u64,
}

thread_local! {
    /// The loaded mod whose view is being laid out or painted.
    static OWNER: RefCell<Option<Owner>> = const { RefCell::new(None) };
}

/// The loaded mod whose view is being laid out or painted now, if any.
pub(crate) fn owner() -> Option<Owner> {
    OWNER.with_borrow(Clone::clone)
}

/// `view` as the copy `copy` draws it, for the loaded view `instance`.
pub(super) fn owned(copy: &str, instance: u64, view: AnyElement) -> AnyElement {
    Owned {
        owner: Owner {
            copy: SharedString::from(copy.to_owned()),
            instance,
        },
        child: Some(view),
    }
    .into_any_element()
}

/// Runs `f` with `owner` as the owner, then puts the one before back.
fn as_owner<T>(owner: &Owner, f: impl FnOnce() -> T) -> T {
    let before = OWNER.with_borrow_mut(|held| held.replace(owner.clone()));
    let out = f();
    OWNER.with_borrow_mut(|held| *held = before);
    out
}

struct Owned {
    owner: Owner,
    child: Option<AnyElement>,
}

impl Element for Owned {
    type RequestLayoutState = Option<AnyElement>;
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let mut child = self.child.take();
        let layout = match child.as_mut() {
            Some(child) => as_owner(&self.owner, || child.request_layout(window, cx)),
            None => window.request_layout(gpui_kit::Style::default(), [], cx),
        };
        (layout, child)
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        child: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) {
        if let Some(child) = child.as_mut() {
            as_owner(&self.owner, || {
                child.prepaint(window, cx);
            });
        }
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        child: &mut Self::RequestLayoutState,
        (): &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        if let Some(child) = child.as_mut() {
            as_owner(&self.owner, || child.paint(window, cx));
        }
    }
}
