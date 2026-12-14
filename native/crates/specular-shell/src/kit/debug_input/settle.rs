//! Waiting after a step until the window shows what it did.
//!
//! A step's keys and clicks are posted to the application's queue, and
//! `AppKit` takes them from it when the run loop next gets there. What they
//! change reaches the screen when GPUI draws the frame after it is woken.
//! On a busy machine, or in a debug build, either can come later than a
//! fixed wait, and the next step would then read a field not yet focused
//! or right-press a menu already closed.
//!
//! When [`settle`] returns `Ok`, three things hold, in order:
//!
//! 1. Every event the step posted has been taken from the queue and
//!    handled: a sentinel posted behind them has been taken.
//! 2. The canvas's images and Documents the step asked for have loaded.
//! 3. A frame that GPUI began after (1) has been painted, and it was drawn
//!    from the models as the app last left them, with nothing asked of the
//!    window still waiting. The window is asked for that frame, so an
//!    input that changed only the Kit's own state (a field's focus, its
//!    text) or nothing at all still gets one.
//!
//! It does not establish that work the step set off elsewhere has ended:
//! a page answering, a file written, an agent or the CLI, or an animation
//! still running in a later frame. A wait that runs out is returned as
//! `Err` naming it; the run reports it and goes on (see
//! [`super::run_from_env`]).

use std::cell::Cell;
use std::ptr::NonNull;
use std::time::{Duration, Instant};

use block2::RcBlock;
use gpui_kit::{AnyWindowHandle, AsyncApp};
use objc2::runtime::AnyObject;
use objc2::{class, msg_send};
use objc2_foundation::NSPoint;

use super::events;
use crate::canvas;
use crate::native::Id;

/// The least a step is given: the models are read again ten times a
/// second at most, and a list a click opened is laid out a frame or two
/// after it is drawn.
const SETTLE: Duration = Duration::from_millis(160);

/// How long a step's images and Documents are waited for.
const LOAD_WAIT: Duration = Duration::from_secs(3);

/// How long the queue is given to reach the sentinel, and GPUI to draw.
const DRAW_WAIT: Duration = Duration::from_secs(2);

const POLL: Duration = Duration::from_millis(20);

/// `NSEventTypeApplicationDefined`, and the subtype that says an event is
/// a script's sentinel.
const APP_DEFINED: usize = 15;
const SENTINEL: i16 = 0x5350;

thread_local! {
    /// The number of the last sentinel posted, and of the last one taken.
    static POSTED: Cell<isize> = const { Cell::new(0) };
    static TAKEN: Cell<isize> = const { Cell::new(0) };
}

/// Watches the queue for the sentinels, which go no further than this.
pub(super) fn watch() {
    let block = RcBlock::new(|event: NonNull<AnyObject>| -> Id {
        let event = event.as_ptr();
        // SAFETY: `event` is the live application-defined event AppKit
        // hands the monitor; both are its documented accessors.
        let (subtype, number): (i16, isize) =
            unsafe { (msg_send![event, subtype], msg_send![event, data1]) };
        if subtype != SENTINEL {
            return event;
        }
        TAKEN.set(number);
        std::ptr::null_mut()
    });
    // SAFETY: the block takes and returns an `NSEvent`, or nil to drop it,
    // as the API asks, and AppKit copies it. The token is dropped on
    // purpose: the monitor lives as long as the run.
    let _: Id = unsafe {
        msg_send![
            class!(NSEvent),
            addLocalMonitorForEventsMatchingMask: 1u64 << APP_DEFINED,
            handler: &*block
        ]
    };
}

/// Posts a sentinel behind the events a step posted.
pub(super) fn post_sentinel() {
    let number = POSTED.get() + 1;
    POSTED.set(number);
    let nil: Id = std::ptr::null_mut();
    // SAFETY: a documented `NSEvent` constructor with valid arguments.
    let event: Id = unsafe {
        msg_send![class!(NSEvent),
            otherEventWithType: APP_DEFINED,
            location: NSPoint::new(0.0, 0.0),
            modifierFlags: 0usize,
            timestamp: 0.0f64,
            windowNumber: 0isize,
            context: nil,
            subtype: SENTINEL,
            data1: number,
            data2: 0isize]
    };
    events::post(event);
}

/// Waits until the window shows what the step did, as the module says.
/// `Err` names each wait that ran out first.
pub(super) async fn settle(window: AnyWindowHandle, cx: &mut AsyncApp) -> Result<(), String> {
    cx.background_executor().timer(SETTLE).await;
    let mut missed = Vec::new();
    if !until(DRAW_WAIT, cx, || TAKEN.get() >= POSTED.get()).await {
        missed.push("the step's events were not all taken from the queue");
    }
    // A frame numbered above this began after the step's input was taken.
    let taken = canvas::with(|canvas| canvas.began());
    if window.update(cx, |_, window, _| window.refresh()).is_err() {
        missed.push("the window was gone");
    }
    if !until(LOAD_WAIT, cx, || {
        canvas::with(|canvas| canvas.runtime.files_loaded()) == Some(true)
    })
    .await
    {
        missed.push("the canvas's files did not load");
    }
    let shown = || {
        canvas::with(|canvas| {
            canvas.drawn() && taken.is_some_and(|taken| canvas.last_painted() > taken)
        }) == Some(true)
    };
    if !until(DRAW_WAIT, cx, shown).await {
        missed.push("no frame begun after the input was painted");
    }
    if missed.is_empty() {
        Ok(())
    } else {
        Err(missed.join("; "))
    }
}

/// Polls `done` until it holds or `limit` runs out; whether it held.
async fn until(limit: Duration, cx: &AsyncApp, done: impl Fn() -> bool) -> bool {
    let deadline = Instant::now() + limit;
    loop {
        if done() {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        cx.background_executor().timer(POLL).await;
    }
}
