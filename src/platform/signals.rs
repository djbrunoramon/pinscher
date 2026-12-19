//! Turns SIGTERM, SIGINT and SIGHUP into a normal quit, so `applicationWillTerminate:` runs and
//! releases any held menu-bar restriction. macOS also drops the restriction when the process
//! dies, so this is belt and braces.

use objc2::MainThreadMarker;
use objc2_app_kit::NSApplication;
use std::ffi::{c_int, c_void};

const SIGHUP: c_int = 1;
const SIGINT: c_int = 2;
const SIGTERM: c_int = 15;
/// `SIG_IGN` from `<sys/signal.h>`.
const SIG_IGN: usize = 1;

unsafe extern "C" {
    fn signal(signal: c_int, handler: usize) -> usize;
    static _dispatch_main_q: c_void;
    static _dispatch_source_type_signal: c_void;
    fn dispatch_source_create(
        kind: *const c_void,
        handle: usize,
        mask: usize,
        queue: *const c_void,
    ) -> *mut c_void;
    fn dispatch_source_set_event_handler_f(
        source: *mut c_void,
        handler: extern "C" fn(*mut c_void),
    );
    fn dispatch_resume(object: *mut c_void);
}

/// Installs the handlers. Call once, on the main thread, after the app delegate is set.
pub fn install() {
    for number in [SIGTERM, SIGINT, SIGHUP] {
        // Ignoring the signal stops the default action (exit); the dispatch source still
        // observes it through kqueue. The source is never released, so it lives as long as
        // the process.
        // SAFETY: valid signal number, process-lifetime main queue, plain function handler,
        // source resumed exactly once.
        unsafe {
            let source = dispatch_source_create(
                &raw const _dispatch_source_type_signal,
                usize::try_from(number).unwrap_or_default(),
                0,
                &raw const _dispatch_main_q,
            );
            if source.is_null() {
                continue;
            }
            signal(number, SIG_IGN);
            dispatch_source_set_event_handler_f(source, quit);
            dispatch_resume(source);
        }
    }
}

/// Runs on the main queue.
extern "C" fn quit(_context: *mut c_void) {
    tracing::info!("termination signal");
    if let Some(mtm) = MainThreadMarker::new() {
        NSApplication::sharedApplication(mtm).terminate(None);
    }
}
