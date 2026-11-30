//! One-shot timing helper, ported from spider6 `misc.Benchmark`.
//!
//! Measures wall-clock time of an arbitrary block and prints it in
//! milliseconds.

use std::time::Instant;

use rust_decimal::Decimal;

use crate::framework::stuff;

/// Run `block` and print its elapsed wall-clock duration in ms. Mirrors
/// `Benchmark.timer(msg)(block)`.
pub fn timer<R>(msg: &str, block: impl FnOnce() -> R) -> R {
    let t0 = Instant::now();
    let result = block();
    let t1 = Instant::now();
    let diff_ms = Decimal::from(t1.duration_since(t0).as_nanos()) / Decimal::from(1_000_000);
    println!("{msg} {} ms", stuff::fqty(&diff_ms, false));
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn returns_block_result() {
        let r = timer("test", || 42);
        assert_eq!(r, 42);
        // A longer block still returns its result.
        let s: String = timer("s", || "hello".to_string());
        assert_eq!(s, "hello");
    }
}
