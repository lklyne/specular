//! What the canvas view is cut to, and what lies behind it: the layout's
//! rounded box round the canvas (`specular_interact::canvas_clip`) and the
//! layout root's `material`, which fills the window under everything.
//!
//! The canvas view keeps the window's size and place, so the canvas draws
//! in window coordinates as ever. Its superview, the clip, is moved to the
//! box and rounds its corners with `cornerRadius` and `masksToBounds`: a
//! rounded-rect clip the window server applies as it composites, with no
//! mask layer and no offscreen pass, and nothing for the canvas to do per
//! frame. The views are touched only when the box changes.
//!
//! A root material is a system view at the back of the content view,
//! behind the canvas, so it shows only where neither the canvas nor GPUI's
//! paint covers it. A block's material is GPUI's to place, over the canvas.
#![expect(
    clippy::multiple_unsafe_ops_per_block,
    reason = "AppKit calls come in runs on the same live objects; one SAFETY note covers a run"
)]

use std::cell::{Cell, RefCell};
use std::sync::OnceLock;

use anyhow::Context as _;
use objc2::runtime::{AnyClass, AnyObject, Bool, ClassBuilder, Sel};
use objc2::{class, msg_send, sel};
use objc2_foundation::{NSPoint, NSRect, NSSize};
use specular_interact::{Corners, Frame, Material};

use crate::native::{Id, NativeCanvas};

/// `NSViewWidthSizable | NSViewHeightSizable`: fixed margins.
const FILLS_SUPERVIEW: usize = 2 | 16;
/// `NSWindowBelow`.
const BELOW: isize = -1;
/// `kCALayerMinXMinYCorner` and the three others.
const MIN_X_MIN_Y: usize = 1;
const MAX_X_MIN_Y: usize = 2;
const MIN_X_MAX_Y: usize = 4;
const MAX_X_MAX_Y: usize = 8;

/// What was last applied: the box (`None` for the whole window) in a
/// content view of the size beside it.
type Applied = (Option<(Frame, Corners)>, (f64, f64));

thread_local! {
    static APPLIED: Cell<Option<Applied>> = const { Cell::new(None) };
    /// The root material's view and what it was made as.
    static BACKDROP: RefCell<Option<(Material, Id)>> = const { RefCell::new(None) };
}

extern "C-unwind" fn hit_test(_this: &AnyObject, _cmd: Sel, _point: NSPoint) -> Id {
    std::ptr::null_mut()
}

/// The class of the clip: an `NSView` the pointer never finds, as the
/// canvas view is not.
pub(crate) fn clip_view_class() -> anyhow::Result<&'static AnyClass> {
    static CLASS: OnceLock<Option<&'static AnyClass>> = OnceLock::new();
    CLASS
        .get_or_init(|| {
            let mut builder = ClassBuilder::new(c"SpecularCanvasClip", class!(NSView))?;
            // SAFETY: `NSView * (id, SEL, NSPoint)`, as `hitTest:` is.
            unsafe {
                builder.add_method(
                    sel!(hitTest:),
                    hit_test as extern "C-unwind" fn(_, _, _) -> _,
                );
            }
            Some(builder.register())
        })
        .context("the SpecularCanvasClip class is already registered by something else")
}

fn rect(x: f64, y: f64, width: f64, height: f64) -> NSRect {
    NSRect::new(NSPoint::new(x, y), NSSize::new(width, height))
}

/// Cuts the canvas to `cut` (in points from the window's top-left), or
/// lets it fill the window for `None`, and says whether it moved a view.
/// Does nothing when neither the box nor the window's size changed.
pub(crate) fn cut(native: &NativeCanvas, cut: Option<(Frame, Corners)>) -> bool {
    let (view, clip) = native.views();
    // SAFETY: the clip is our live view in the window's content view, on
    // the main thread, where GPUI renders.
    let content: NSRect = unsafe {
        let content: Id = msg_send![clip, superview];
        if content.is_null() {
            return false;
        }
        msg_send![content, bounds]
    };
    let (width, height) = (content.size.width, content.size.height);
    let wanted = (cut, (width, height));
    if APPLIED.get() == Some(wanted) {
        return false;
    }
    APPLIED.set(Some(wanted));
    let (frame, corners) = cut.unwrap_or((
        Frame::sized(width as f32, height as f32),
        Corners::default(),
    ));
    let (x, top) = (f64::from(frame.x), f64::from(frame.y));
    let (w, h) = (f64::from(frame.width), f64::from(frame.height));
    // AppKit measures from the bottom left.
    let y = height - top - h;
    let radius = (corners.top_left)
        .max(corners.top_right)
        .max(corners.bottom_right)
        .max(corners.bottom_left);
    // SAFETY: both views are ours and live, the clip is layer-backed, and
    // every message is a documented AppKit or QuartzCore one, on the main
    // thread.
    unsafe {
        let _: () = msg_send![clip, setFrame: rect(x, y, w, h)];
        let _: () = msg_send![view, setFrame: rect(-x, -y, width, height)];
        let layer: Id = msg_send![clip, layer];
        if layer.is_null() {
            return true;
        }
        // The layer's Y axis may point down on screen, and its corners are
        // named by it.
        let down: Bool = msg_send![layer, contentsAreFlipped];
        let (top_mask, bottom_mask) = if down.as_bool() {
            ((MIN_X_MIN_Y, MAX_X_MIN_Y), (MIN_X_MAX_Y, MAX_X_MAX_Y))
        } else {
            ((MIN_X_MAX_Y, MAX_X_MAX_Y), (MIN_X_MIN_Y, MAX_X_MIN_Y))
        };
        let mask = [
            (corners.top_left > 0.0, top_mask.0),
            (corners.top_right > 0.0, top_mask.1),
            (corners.bottom_left > 0.0, bottom_mask.0),
            (corners.bottom_right > 0.0, bottom_mask.1),
        ]
        .into_iter()
        .filter(|(on, _)| *on)
        .fold(0, |mask, (_, bit)| mask | bit);
        let _: () = msg_send![layer, setCornerRadius: f64::from(radius)];
        let _: () = msg_send![layer, setMaskedCorners: mask];
        let _: () = msg_send![layer, setMasksToBounds: radius > 0.0];
    }
    true
}

/// Puts `material` behind everything in the window, the canvas too, or
/// takes it away for `None`, and says whether that changed the views.
pub(crate) fn backdrop(native: &NativeCanvas, material: Option<Material>) -> bool {
    BACKDROP.with_borrow_mut(|held| {
        if held.map(|(kind, _)| kind) == material {
            return false;
        }
        if let Some((_, view)) = held.take() {
            // SAFETY: our own view, made by `make` and retained since.
            unsafe {
                let _: () = msg_send![view, removeFromSuperview];
                let _: () = msg_send![view, release];
            }
        }
        let Some(material) = material else {
            return true;
        };
        let (_, clip) = native.views();
        let view = super::view::make_material(material, 0.0);
        if view.is_null() {
            return true;
        }
        // SAFETY: the clip is our live view in the content view; `view` is
        // a new NSView in no hierarchy, put at the very back, on the main
        // thread.
        unsafe {
            let content: Id = msg_send![clip, superview];
            if content.is_null() {
                let _: () = msg_send![view, release];
                return true;
            }
            let bounds: NSRect = msg_send![content, bounds];
            let _: () = msg_send![view, setFrame: bounds];
            let _: () = msg_send![view, setAutoresizingMask: FILLS_SUPERVIEW];
            let nil: Id = std::ptr::null_mut();
            let _: () = msg_send![content, addSubview: view, positioned: BELOW, relativeTo: nil];
        }
        *held = Some((material, view));
        true
    })
}
