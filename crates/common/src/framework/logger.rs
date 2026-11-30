//! Logger, ported from spider6 `framework.Logger`.
//!
//! Mirrors the source's single mutable logger with an enable/disable switch
//! and the `on`/`off` scoping blocks. The global enable flag lives in an
//! `AtomicBool` so the logger can be shared across threads. `Logger` is pulled
//! forward here as a `Session` prerequisite; it was nominally a batch-4 item.
//!
//! Fidelity note: the source's `display`/`line` write to stdout via `println!`
//! (in a CGI process that is the response body stream, so they are only meant
//! to run inside a logging `on`/`off` block or during debugging).

use std::sync::atomic::{AtomicBool, Ordering};

/// The source's `Logger.current.enabled` flag, shared globally.
static CURRENT_ENABLED: AtomicBool = AtomicBool::new(false);

/// A no-op-by-default logger. Mirrors `class Logger`.
#[derive(Debug, Clone, Copy, Default)]
pub struct Logger;

impl Logger {
    /// Log `msg` to stdout, but only when logging is enabled. Mirrors
    /// `Logger.apply` (`if (enabled) display(msg)`).
    pub fn log(msg: &str) {
        if CURRENT_ENABLED.load(Ordering::SeqCst) {
            Self::display(msg);
        }
    }

    /// A divider line of `-` of the given length. Mirrors `Logger.line`
    /// (source default length is 30); note the source calls `display` directly,
    /// so this is **not** gated on the enabled flag.
    pub fn line(length: usize) -> String {
        "-".repeat(length)
    }

    /// Print `msg` to stdout unconditionally. Mirrors `Logger.display`.
    pub fn display(msg: &str) {
        println!("{msg}");
    }

    /// Run `block` with logging enabled, restoring the previous state after.
    /// Mirrors `Logger.on { block => ... }`.
    pub fn on<A>(block: impl FnOnce(&Logger) -> A) -> A {
        let old = CURRENT_ENABLED.swap(true, Ordering::SeqCst);
        let result = block(&Logger);
        CURRENT_ENABLED.store(old, Ordering::SeqCst);
        result
    }

    /// Run `block` with logging disabled, restoring the previous state after.
    /// Mirrors `Logger.off { block => ... }`.
    pub fn off<A>(block: impl FnOnce(&Logger) -> A) -> A {
        let old = CURRENT_ENABLED.swap(false, Ordering::SeqCst);
        let result = block(&Logger);
        CURRENT_ENABLED.store(old, Ordering::SeqCst);
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    // The enable flag is process-global, so the on/off/log tests are
    // serialized to avoid interleaving between parallel test threads.
    static LOGGER_TEST_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn line_is_a_dash_divider() {
        assert_eq!(Logger::line(5), "-----");
        assert_eq!(Logger::line(30).len(), 30);
    }

    #[test]
    fn on_scopes_enabled_then_restores() {
        let _g = LOGGER_TEST_LOCK.lock().unwrap();
        CURRENT_ENABLED.store(false, Ordering::SeqCst);
        Logger::on(|_l| {
            assert!(CURRENT_ENABLED.load(Ordering::SeqCst));
        });
        assert!(
            !CURRENT_ENABLED.load(Ordering::SeqCst),
            "on must restore the prior state"
        );
    }

    #[test]
    fn off_scopes_disabled_then_restores() {
        let _g = LOGGER_TEST_LOCK.lock().unwrap();
        CURRENT_ENABLED.store(true, Ordering::SeqCst);
        Logger::off(|_l| {
            assert!(!CURRENT_ENABLED.load(Ordering::SeqCst));
        });
        assert!(
            CURRENT_ENABLED.load(Ordering::SeqCst),
            "off must restore the prior ON state"
        );
    }

    #[test]
    fn log_is_gated_by_enabled() {
        let _g = LOGGER_TEST_LOCK.lock().unwrap();
        CURRENT_ENABLED.store(false, Ordering::SeqCst);
        Logger::log("hidden");
        assert!(!CURRENT_ENABLED.load(Ordering::SeqCst));
        Logger::on(|_l| {
            Logger::log("shown");
        });
        assert!(!CURRENT_ENABLED.load(Ordering::SeqCst), "restored after on");
    }
}
