//! Ctrl-C (`SIGINT`) handling (`signal` feature).
//!
//! clig.dev: "If a user hits Ctrl-C (the INT signal), exit as soon as possible.
//! Say something immediately, before you start clean-up."
//!
//! The handler performs only async-signal-safe operations (`write`, `_exit`), so it
//! does not run any clean-up code. If clean-up is needed, the caller must handle it
//! separately (crash-only design).
//!
//! ```no_run
//! # #[cfg(feature = "signal")] {
//! wrcli::signal::install("^C interrupted\n");
//! # }
//! ```

use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicUsize, Ordering};

static MESSAGE_PTR: AtomicPtr<u8> = AtomicPtr::new(std::ptr::null_mut());
static MESSAGE_LEN: AtomicUsize = AtomicUsize::new(0);
static INSTALLED: AtomicBool = AtomicBool::new(false);
const DEFAULT_MESSAGE: &str = "Interrupted.\n";

/// Sets the message to print when Ctrl-C is received.
pub fn set_message(message: &'static str) {
    // Store the byte pointer/len before publishing them to the handler.
    MESSAGE_PTR.store(message.as_ptr() as *mut u8, Ordering::SeqCst);
    MESSAGE_LEN.store(message.len(), Ordering::SeqCst);
}

/// Installs the `SIGINT` handler. Repeated calls are ignored (the message is still updated).
///
/// The handler `write`s the message to stderr, then exits the process immediately
/// with exit code `130` (128 + SIGINT).
pub fn install(message: &'static str) {
    set_message(message);
    if INSTALLED.swap(true, Ordering::SeqCst) {
        return;
    }
    #[cfg(unix)]
    unsafe {
        // SAFETY: registers an async-signal-safe handler via sigaction.
        let mut action: libc::sigaction = std::mem::zeroed();
        action.sa_sigaction = handle_sigint as *const () as libc::sighandler_t;
        libc::sigemptyset(&mut action.sa_mask);
        action.sa_flags = 0;
        libc::sigaction(libc::SIGINT, &action, std::ptr::null_mut());
    }
}

#[cfg(unix)]
unsafe extern "C" fn handle_sigint(_sig: libc::c_int) {
    // SAFETY: only atomic loads, write, and _exit are used in the handler.
    unsafe {
        let ptr = MESSAGE_PTR.load(Ordering::SeqCst) as *const u8;
        let len = MESSAGE_LEN.load(Ordering::SeqCst);
        let (msg_ptr, msg_len) = if ptr.is_null() || len == 0 {
            (DEFAULT_MESSAGE.as_ptr(), DEFAULT_MESSAGE.len())
        } else {
            (ptr, len)
        };
        libc::write(2, msg_ptr as *const libc::c_void, msg_len);
        libc::_exit(130);
    }
}
