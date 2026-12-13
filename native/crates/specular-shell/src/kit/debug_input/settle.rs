//! Waiting after a step until the window shows what it did.
//!
//! A step's keys and clicks are posted to the application's queue, and
//! `AppKit` takes them from it when the run loop next gets there. What they
//! change reaches the screen when GPUI draws the frame after it is woken.
//! On a busy machine, or in a debug build, either can come later than a
//! fixed wait, and the next step would then read a field not yet focused
//! or right-press a menu already closed. So the wait ends when a sentinel
//! posted behind the step's events has been taken from the queue, the
//! files it loads are in, and GPUI has drawn since the app last changed.

use std::cell::Cell;
use std::ptr::NonNull;
use std::time::{Duration, Instant};

use block2::RcBlock;
use gpui_kit::AsyncApp;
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

/// Waits until the window shows what the step did, or the waits run out.
pub(super) async fn settle(cx: &AsyncApp) {
    cx.background_executor().timer(SETTLE).await;
    until(DRAW_WAIT, cx, || TAKEN.get() >= POSTED.get()).await;
    until(LOAD_WAIT, cx, || {
        canvas::with(|canvas| canvas.runtime.files_loaded()) != Some(false)
    })
    .await;
    until(DRAW_WAIT, cx, || {
        canvas::with(|canvas| canvas.drawn()) != Some(false)
    })
    .await;
}

async fn until(limit: Duration, cx: &AsyncApp, done: impl Fn() -> bool) {
    let deadline = Instant::now() + limit;
    while !done() && Instant::now() < deadline {
        cx.background_executor().timer(POLL).await;
    }
}
