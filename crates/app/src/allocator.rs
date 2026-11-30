//! Process-level memory guard for the `app` true-CGI binary (ADR-0001).
//!
//! A counting wrapper around [`System`] that trips when live heap usage
//! crosses the limit: one stderr dump (limit, attempted size, running total,
//! backtrace) + `process::exit(101)`; Apache then serves its own 500 page and
//! the dump is the input for finding the runaway allocation.
//!
//! Port of the `api` guard (`crates/api/src/allocator.rs`) — ticket 09 of the
//! wayfinder `debug` effort — behaviorally identical apart from crate naming:
//! the corrections settled by the wayfinder tickets 01–02 are already baked
//! into the ported shape.
//!
//! - **Re-entrancy guard** ([`TRIPPING`]): the dump's own allocations
//!   (backtrace frames, `eprintln!` buffers) would otherwise re-enter the
//!   cap check and hang in `futex_wait` instead of `exit(101)`.
//! - **`Backtrace::force_capture()`**: plain `capture()` is a no-op unless
//!   `RUST_BACKTRACE` is set — never set in Apache's CGI environment — so
//!   the trip would print `disabled backtrace`.
//! - **`Relaxed` ordering**: the counter is bookkeeping, and `app` is
//!   single-threaded end-to-end (synchronous `mysql` driver, no spawned
//!   threads).
//!
//! Limit: [`DEFAULT_LIMIT`] (4 GiB live peak). The per-process override
//! [`LIMIT_ENV`] env var (bytes) is read once at the top of `main` by
//! [`init_limit`] so the `alloc`/`dealloc` hot path never touches env.
//!
//! Note: the guard counts *heap* allocations — the compiler may elide
//! allocations that provably fit on the stack, so the counter is a lower
//! bound on true process memory (the server-level backstop remains the
//! second line).
//!
//! `unsafe_code` carve-out: the workspace forbids hand-rolled `unsafe`;
//! this module's `unsafe impl GlobalAlloc` is the exception. The `app`
//! package downgrades the lint to `deny` (see `Cargo.toml`) precisely so
//! this module-level allow works — a command-line `forbid` (-F) cannot be
//! overridden in source (E0453).
#![allow(unsafe_code)]

use std::alloc::{GlobalAlloc, Layout, System};
use std::process;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

/// 4 GiB in bytes — the per-request-process live-peak limit. True CGI
/// (ADR-0001) means one process per request, so the counter resets each
/// request.
pub const DEFAULT_LIMIT: usize = 4 * 1024 * 1024 * 1024;

/// Env var holding a per-process override of [`DEFAULT_LIMIT`], in bytes
/// (e.g. `MYSHOP_MEM_LIMIT=1048576` for a 1 MiB limit in smoke checks).
pub const LIMIT_ENV: &str = "MYSHOP_MEM_LIMIT";

static LIMIT: AtomicUsize = AtomicUsize::new(DEFAULT_LIMIT);
static CURRENT_USAGE: AtomicUsize = AtomicUsize::new(0);
/// High-water mark of the post-alloc running total — the peak heap this process
/// ever held. Only ever raised (in `alloc`), never lowered in `dealloc`, so
/// it reports the transient peak (freed intermediates included), not the live
/// total. Reported in the `<!-- stats: … -->` comment (ticket 09).
static PEAK_USAGE: AtomicUsize = AtomicUsize::new(0);
/// Re-entrancy guard, set once the trip dump starts; while set,
/// `alloc`/`dealloc` bypass the cap check and delegate straight to
/// `System`. Never cleared — the process exits mid-dump.
static TRIPPING: AtomicBool = AtomicBool::new(false);

/// Set the live limit from [`LIMIT_ENV`] if present. Called once at the
/// very top of `main`, before the first real allocation; unset or invalid
/// values keep [`DEFAULT_LIMIT`] (invalid values log on stderr).
pub fn init_limit() {
    if let Ok(raw) = std::env::var(LIMIT_ENV) {
        match parse_limit(raw.trim()) {
            Some(n) => LIMIT.store(n, Ordering::Relaxed),
            None => eprintln!("myshop: {LIMIT_ENV}={raw:?} is not a positive byte count; using default {DEFAULT_LIMIT}"),
        }
    }
}

/// Pure parse of the override value: positive byte count, else `None`
/// (0 and negatives — via underflow on `-1` — do not count).
fn parse_limit(raw: &str) -> Option<usize> {
    raw.parse::<usize>().ok().filter(|&n| n > 0)
}

/// The peak heap this process ever held, in bytes — the high-water mark of the
/// post-alloc running total (ticket 09). Only raised in `alloc`; `dealloc`
/// leaves it unchanged. Read by `main`'s stats injection.
pub fn peak_usage() -> usize {
    PEAK_USAGE.load(Ordering::Relaxed)
}

/// The counting allocator; installed at the crate root (`main.rs`) with
/// `#[global_allocator]`.
pub struct TrackingAllocator;

// `GlobalAlloc` requires `unsafe fn`s (allowed at the module level above);
// every call is a direct pass-through to `System` with atomic
// bookkeeping around it.
unsafe impl GlobalAlloc for TrackingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let size = layout.size();

        // While the trip dump is running (Backtrace capture + eprintln both
        // allocate), let nested allocations pass straight through to System
        // so the outer trip completes exactly once and exits 101.
        if !TRIPPING.load(Ordering::Acquire) {
            let prev = CURRENT_USAGE.fetch_add(size, Ordering::Relaxed);
            let next = prev + size;
            // High-water mark of the post-alloc running total: record it the
            // same way `CURRENT_USAGE` is counted, so the trip-dump's own
            // allocations stay transparent to it too.
            PEAK_USAGE.fetch_max(next, Ordering::Relaxed);
            let limit = LIMIT.load(Ordering::Relaxed);
            if next > limit {
                // Revert so the running-total printout stays accurate.
                CURRENT_USAGE.fetch_sub(size, Ordering::Relaxed);
                TRIPPING.store(true, Ordering::Release);

                eprintln!("[CRITICAL] Memory limit of {limit} bytes exceeded!");
                eprintln!("Attempted allocation size: {size} bytes");
                eprintln!("Current total before allocation: {prev} bytes");

                // force_capture: a real backtrace even when RUST_BACKTRACE
                // is unset (always, in Apache's CGI environment).
                let backtrace = std::backtrace::Backtrace::force_capture();
                eprintln!("\nStack Trace:\n{backtrace}");

                process::exit(101);
            }
        }

        System.alloc(layout)
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        System.dealloc(ptr, layout);
        // Trip-dump allocations (TRIPPING set) were never counted, so skip
        // the counter for them to keep it accurate.
        if !TRIPPING.load(Ordering::Acquire) {
            CURRENT_USAGE.fetch_sub(layout.size(), Ordering::Relaxed);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{parse_limit, peak_usage};

    #[test]
    fn limit_parse_rejects_non_positive_and_garbage() {
        assert_eq!(parse_limit("1048576"), Some(1048576));
        assert_eq!(parse_limit("4"), Some(4));
        assert_eq!(parse_limit("0"), None);
        assert_eq!(parse_limit("-1"), None);
        assert_eq!(parse_limit(""), None);
        assert_eq!(parse_limit("4gb"), None);
        assert_eq!(parse_limit("4096 "), None); // trim happens at the caller
    }

    #[test]
    fn peak_usage_is_a_monotonic_high_water_mark() {
        // The peak is the high-water mark of the post-alloc running total, not
        // the live total: a large allocation raises it, freeing it does not
        // lower it, and a later smaller allocation leaves it unchanged.
        let p0 = peak_usage();

        let big = vec![0u8; 4 << 20]; // 4 MiB through the global allocator
        let p1 = peak_usage();
        assert!(p1 > p0, "large alloc must raise the peak: p0={p0} p1={p1}");

        drop(big);
        let p2 = peak_usage();
        assert!(p2 >= p1, "dealloc must not lower the peak: p1={p1} p2={p2}");

        let _small = vec![0u8; 1024]; // 1 KiB — well below the recorded peak
        let p3 = peak_usage();
        assert_eq!(
            p3, p2,
            "a later smaller alloc leaves the peak unchanged: p2={p2} p3={p3}"
        );
    }
}
