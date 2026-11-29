//! Keeps the window buttons where the app put them. `AppKit` lays the title
//! bar out again on its own (the window's title or edited dot set, a view
//! added to the window) and puts the buttons back at the system's place,
//! often in a layout pass no render follows. So a frame change of the
//! close button or its title bar container places them again at once,
//! inside that pass, before the window is drawn.

use std::cell::{Cell, RefCell};
use std::ptr::NonNull;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Bool};
use objc2::{class, msg_send};
use objc2_foundation::{NSPoint, NSRect, NSString};

/// How far, in points, a button or the container may sit from where it was
/// put and still count as there.
const SLACK: f64 = 0.5;

/// `NSWindowStyleMaskFullScreen`.
const FULL_SCREEN: usize = 1 << 14;

/// `NSViewFrameDidChangeNotification`, whose value is its name.
const FRAME_CHANGED: &str = "NSViewFrameDidChangeNotification";

/// `NSWindowDidUpdateNotification`, whose value is its name: posted as the
/// window is brought up to date each turn of the event loop, after its
/// layout. `AppKit` can move the buttons again later in the same layout
/// pass a frame change was answered in, so they are checked here too.
const DID_UPDATE: &str = "NSWindowDidUpdateNotification";

/// `NSWindowWillCloseNotification`, whose value is its name.
const WILL_CLOSE: &str = "NSWindowWillCloseNotification";

/// The views watched and the notification centre's tokens for them.
struct Watch {
    /// The window, not retained: the watch ends when it closes.
    window: *mut AnyObject,
    /// Its close button when the watch began.
    close: *mut AnyObject,
    /// The close button's title bar container then.
    container: *mut AnyObject,
    /// What `removeObserver:` takes to end the watch.
    tokens: Vec<Retained<AnyObject>>,
}

thread_local! {
    /// Where the close button's corner goes, or none while the buttons are
    /// hidden or nothing was asked yet.
    static WANTED: Cell<Option<(f32, f32)>> = const { Cell::new(None) };
    static WATCH: RefCell<Option<Watch>> = const { RefCell::new(None) };
    /// Set while the buttons are being placed, whose own frame changes
    /// come back through the watch.
    static PLACING: Cell<bool> = const { Cell::new(false) };
}

/// Keeps the buttons of `ns_window` with the close button's corner at
/// `lights`, in points from the window's top-left, or leaves them be for
/// `None`. Cheap when nothing changed: it only checks the watch is on the
/// window's current buttons.
pub(super) fn keep(ns_window: *mut AnyObject, lights: Option<(f32, f32)>) {
    WANTED.set(lights);
    if lights.is_some() {
        watch(ns_window);
    }
}

/// The window's close button and its title bar container, as GPUI places
/// them: the close button's superview's superview.
fn close_and_container(ns_window: *mut AnyObject) -> Option<(*mut AnyObject, *mut AnyObject)> {
    let close = button(ns_window, 0)?;
    let bar = superview(close)?;
    Some((close, superview(bar)?))
}

/// The window's standard button `kind` (`NSWindowCloseButton`,
/// `NSWindowMiniaturizeButton` or `NSWindowZoomButton`), if it has one.
fn button(ns_window: *mut AnyObject, kind: usize) -> Option<*mut AnyObject> {
    // SAFETY: `standardWindowButton:` with a button kind on a live window
    // answers its button or nil, on the main thread.
    let button: *mut AnyObject = unsafe { msg_send![ns_window, standardWindowButton: kind] };
    (!button.is_null()).then_some(button)
}

/// A live view's superview, if it has one.
fn superview(view: *mut AnyObject) -> Option<*mut AnyObject> {
    // SAFETY: `superview` on a live view, on the main thread.
    let superview: *mut AnyObject = unsafe { msg_send![view, superview] };
    (!superview.is_null()).then_some(superview)
}

/// The default notification centre.
fn center() -> *mut AnyObject {
    // SAFETY: a documented class method, on the main thread.
    unsafe { msg_send![class!(NSNotificationCenter), defaultCenter] }
}

/// Watches the frames of the window's close button and title bar
/// container, unless that is already being done, and places the buttons
/// once on a new watch.
fn watch(ns_window: *mut AnyObject) {
    let Some((close, container)) = close_and_container(ns_window) else {
        return;
    };
    let watched = WATCH.with_borrow(|watch| {
        watch.as_ref().is_some_and(|watch| {
            (watch.window, watch.close, watch.container) == (ns_window, close, container)
        })
    });
    if watched {
        return;
    }
    unwatch();
    // A block that captures nothing, so the centre holding it holds nothing
    // of ours.
    let moved = RcBlock::new(|note: NonNull<AnyObject>| {
        // SAFETY: `object` on the posted `NSNotification`.
        let view: *mut AnyObject = unsafe { msg_send![note.as_ptr(), object] };
        place(view);
    });
    let closing = RcBlock::new(|_: NonNull<AnyObject>| unwatch());
    let changed = NSString::from_str(FRAME_CHANGED);
    let will_close = NSString::from_str(WILL_CLOSE);
    let did_update = NSString::from_str(DID_UPDATE);
    let updated = RcBlock::new(|_: NonNull<AnyObject>| place(std::ptr::null_mut()));
    let mut tokens = Vec::with_capacity(4);
    let center = center();
    for (name, object, block) in [
        (&*changed, close, &*moved),
        (&*changed, container, &*moved),
        (&*did_update, ns_window, &*updated),
        (&*will_close, ns_window, &*closing),
    ] {
        // SAFETY: a documented call on the default centre, on the main
        // thread. The block takes an `NSNotification`, as the API asks, and
        // is copied by the centre; a nil queue runs it where the
        // notification is posted, inside `AppKit`'s layout. The token is
        // retained here and handed back to `removeObserver:`.
        let token: Option<Retained<AnyObject>> = unsafe {
            msg_send![
                center,
                addObserverForName: name,
                object: object,
                queue: std::ptr::null_mut::<AnyObject>(),
                usingBlock: block
            ]
        };
        tokens.extend(token);
    }
    for view in [close, container] {
        // SAFETY: a documented setter on a live view, on the main thread.
        let _: () = unsafe { msg_send![view, setPostsFrameChangedNotifications: Bool::YES] };
    }
    WATCH.set(Some(Watch {
        window: ns_window,
        close,
        container,
        tokens,
    }));
    place(std::ptr::null_mut());
}

/// Puts the buttons where they are wanted, if they are not there.
pub(super) fn settle() {
    place(std::ptr::null_mut());
}

/// Ends the watch, as the window closes or its buttons are replaced.
fn unwatch() {
    let Some(watch) = WATCH.take() else {
        return;
    };
    let center = center();
    for token in &watch.tokens {
        // SAFETY: `removeObserver:` on the default centre with a token it
        // gave, on the main thread.
        let _: () = unsafe { msg_send![center, removeObserver: &**token] };
    }
}

/// A view's frame.
fn frame(view: *mut AnyObject) -> NSRect {
    // SAFETY: `frame` on a live view, on the main thread.
    unsafe { msg_send![view, frame] }
}

/// Puts the buttons where they are wanted when they are not there, as
/// GPUI's `move_traffic_light` does: the title bar container as tall as a
/// button with the inset above and below it, at the window's top, and the
/// buttons along it at the inset. `moved` is the view whose frame changed,
/// for the log, or null. Not in full screen, where macOS has the buttons
/// and GPUI places them again on the way out.
fn place(moved: *mut AnyObject) {
    if PLACING.get() {
        return;
    }
    let Some((x, y)) = WANTED.get() else {
        return;
    };
    let Some(window) = WATCH.with_borrow(|watch| watch.as_ref().map(|watch| watch.window)) else {
        return;
    };
    // SAFETY: `styleMask` on the live window watched, on the main thread.
    let mask: usize = unsafe { msg_send![window, styleMask] };
    if mask & FULL_SCREEN != 0 {
        return;
    }
    let Some((close, container)) = close_and_container(window) else {
        return;
    };
    let (Some(minimize), Some(zoom)) = (button(window, 1), button(window, 2)) else {
        return;
    };
    // SAFETY: `window` on a live view, on the main thread.
    let holder: *mut AnyObject = unsafe { msg_send![close, window] };
    // In full screen the buttons are in another window.
    if holder != window {
        return;
    }
    let (x, y) = (f64::from(x), f64::from(y));
    let close_frame = frame(close);
    let width = close_frame.size.width;
    let gap = frame(minimize).origin.x - close_frame.origin.x - width;
    let height = close_frame.size.height + 2.0 * y;
    let top = frame(window).size.height - height;
    let buttons = [close, minimize, zoom];
    let xs = [x, x + width + gap, x + 2.0 * (width + gap)];
    let mut bar = frame(container);
    let near = |a: f64, b: f64| (a - b).abs() <= SLACK;
    let there = near(bar.size.height, height)
        && near(bar.origin.y, top)
        && (buttons.iter().zip(xs)).all(|(&button, x)| {
            let origin = frame(button).origin;
            near(origin.x, x) && near(origin.y, y)
        });
    if there {
        return;
    }
    tracing::debug!(
        target: "specular_shell::kit::window_buttons",
        moved = if moved == close { "close button" } else if moved == container { "title bar" } else { "none" },
        close = ?(close_frame.origin.x, close_frame.origin.y),
        bar = ?(bar.origin.y, bar.size.height),
        wanted = ?(x, y),
        "placing the window buttons again"
    );
    bar.size.height = height;
    bar.origin.y = top;
    PLACING.set(true);
    // SAFETY: documented setters on the window's live title bar views, on
    // the main thread.
    let _: () = unsafe { msg_send![container, setFrame: bar] };
    for (button, x) in buttons.into_iter().zip(xs) {
        // SAFETY: as above.
        let _: () = unsafe { msg_send![button, setFrameOrigin: NSPoint::new(x, y)] };
    }
    for view in [container, close, minimize, zoom] {
        // SAFETY: as above.
        let _: () = unsafe { msg_send![view, updateTrackingAreas] };
    }
    PLACING.set(false);
}
