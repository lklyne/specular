//! Starting the resize ledger ([`specular_core::ledger`]) when
//! `SPECULAR_RESIZE_TRACE` names a file, writing it there, and the one
//! entry only the shell can make: how long each turn of the main run loop
//! was busy.

use std::ffi::c_void;
use std::path::PathBuf;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};

use objc2_core_foundation::{
    CFRunLoop, CFRunLoopActivity, CFRunLoopObserver, kCFRunLoopCommonModes,
};
use specular_core::ledger::{self, Entry};

/// The environment variable naming the file the ledger is written to.
const TRACE_ENV: &str = "SPECULAR_RESIZE_TRACE";

/// Where [`flush`] writes the ledger, once [`start`] has found it.
static PATH: OnceLock<PathBuf> = OnceLock::new();

/// When the run loop last woke, in ledger time plus one. Zero while it
/// sleeps.
static WOKE_AT: AtomicU64 = AtomicU64::new(0);

unsafe extern "C-unwind" fn observe(
    _observer: *mut CFRunLoopObserver,
    activity: CFRunLoopActivity,
    _info: *mut c_void,
) {
    if activity == CFRunLoopActivity::AfterWaiting {
        WOKE_AT.store(ledger::now_us() + 1, Ordering::Relaxed);
        return;
    }
    let woke = WOKE_AT.swap(0, Ordering::Relaxed);
    if woke != 0 {
        ledger::record(Entry::Loop((ledger::now_us() + 1).saturating_sub(woke)));
    }
}

/// Turns the ledger on if [`TRACE_ENV`] names a file, and then watches the
/// main run loop in the common modes, which the live-resize loop's
/// tracking mode is one of. Call once, on the main thread.
pub(crate) fn start() {
    let Some(path) = std::env::var_os(TRACE_ENV).filter(|path| !path.is_empty()) else {
        return;
    };
    let _ = PATH.set(PathBuf::from(path));
    ledger::start();
    if !ledger::enabled() {
        return;
    }
    let activities = CFRunLoopActivity::AfterWaiting | CFRunLoopActivity::BeforeWaiting;
    // SAFETY: the callout matches `CFRunLoopObserverCallBack` and uses no
    // context, so a null context pointer is valid.
    let observer = unsafe {
        CFRunLoopObserver::new(
            None,
            activities.0,
            true,
            0,
            Some(observe),
            std::ptr::null_mut(),
        )
    };
    let (Some(observer), Some(run_loop)) = (observer, CFRunLoop::main()) else {
        return;
    };
    // SAFETY: reading an immutable CoreFoundation constant.
    let common_modes = unsafe { kCFRunLoopCommonModes };
    // The run loop keeps the observer for the rest of the run.
    run_loop.add_observer(Some(&observer), common_modes);
}

/// Writes the ledger to its file. Does nothing while the ledger is off, and
/// may be called again: each call writes everything held.
pub(crate) fn flush() {
    let (Some(path), Some(text)) = (PATH.get(), ledger::text()) else {
        return;
    };
    if let Err(error) = std::fs::write(path, text) {
        eprintln!(
            "specular: writing the resize ledger to {}: {error}",
            path.display()
        );
    }
}
