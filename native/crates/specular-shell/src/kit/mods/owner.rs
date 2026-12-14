//! Which mod copy the element being laid out or painted belongs to, so a
//! control mark can say which copy drew it.
//!
//! [`owned`] wraps a copy's view in an element that takes the view's own
//! layout and sets the copy as the owner while the view's elements are
//! laid out and painted. What a mod draws through `deferred` is painted
//! after, outside it, and has no owner.

use std::cell::RefCell;

use gpui_kit::{
    AnyElement, App, Bounds, Element, ElementId, GlobalElementId, InspectorElementId, IntoElement,
    LayoutId, Pixels, SharedString, Window,
};

thread_local! {
    /// The copy whose view is being laid out or painted.
    static OWNER: RefCell<Option<SharedString>> = const { RefCell::new(None) };
}

/// The mod copy whose view is being laid out or painted now, if any.
pub(crate) fn owner() -> Option<SharedString> {
    OWNER.with_borrow(Clone::clone)
}

/// `view` as the copy `copy` draws it.
pub(super) fn owned(copy: &str, view: AnyElement) -> AnyElement {
    Owned {
        copy: SharedString::from(copy.to_owned()),
        child: Some(view),
    }
    .into_any_element()
}

/// Runs `f` with `copy` as the owner, then puts the one before back.
fn as_owner<T>(copy: &SharedString, f: impl FnOnce() -> T) -> T {
    let before = OWNER.with_borrow_mut(|owner| owner.replace(copy.clone()));
    let out = f();
    OWNER.with_borrow_mut(|owner| *owner = before);
    out
}

struct Owned {
    copy: SharedString,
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
            Some(child) => as_owner(&self.copy, || child.request_layout(window, cx)),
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
            as_owner(&self.copy, || {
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
            as_owner(&self.copy, || child.paint(window, cx));
        }
    }
}
