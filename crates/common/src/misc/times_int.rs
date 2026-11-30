//! Integer loop helpers, ported from spider6 `misc.TimesInt`.
//!
//! Mirrors the `n.times { }` / `n.timesWithIndex { i => }` extensions.

/// Run `f` exactly `n` times (no-op when `n <= 0`). Mirrors `n.times`.
pub fn times(n: i32, mut f: impl FnMut()) {
    for _ in 1..=n {
        f();
    }
}

/// Run `f(i)` for `i = 1..=n`. Mirrors `n.timesWithIndex`.
pub fn times_with_index(n: i32, mut f: impl FnMut(i32)) {
    for i in 1..=n {
        f(i);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_runs_n() {
        let mut c = 0;
        times(3, || c += 1);
        assert_eq!(c, 3);
        let mut z = 0;
        times(0, || z += 1);
        assert_eq!(z, 0);
        let mut neg = 0;
        times(-2, || neg += 1);
        assert_eq!(neg, 0);
    }

    #[test]
    fn times_with_index_yields_1_to_n() {
        let mut acc = Vec::new();
        times_with_index(4, |i| acc.push(i));
        assert_eq!(acc, vec![1, 2, 3, 4]);
    }
}
