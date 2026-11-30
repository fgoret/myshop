//! Deterministic resource close, ported from spider6 `misc.UsingResource`.
//!
//! Mirrors `using(resource)(f)`: run `f` on the resource and guarantee
//! `close()` runs afterwards, even if `f` panics (Rust's `try/finally`).

/// A resource that can be closed. Mirrors `java.lang.AutoCloseable`.
pub trait Closeable {
    fn close(&mut self);
}

/// Run `f` with `resource` and close it in a guaranteed-after (panic-safe)
/// manner. Mirrors `UsingResource.using`.
pub fn using<C: Closeable, T>(resource: &mut C, f: impl FnOnce(&mut C) -> T) -> T {
    struct Guard<'a, C: Closeable>(&'a mut C);
    impl<'a, C: Closeable> Drop for Guard<'a, C> {
        fn drop(&mut self) {
            self.0.close();
        }
    }
    let guard = Guard(resource);
    f(guard.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A resource that records close calls.
    #[derive(Default)]
    struct Rec {
        closed: bool,
        panics: bool,
    }

    impl Closeable for Rec {
        fn close(&mut self) {
            self.closed = true;
        }
    }

    #[test]
    fn closes_after_use() {
        let mut r = Rec::default();
        let v = using(&mut r, |x| {
            assert!(!x.closed);
            42
        });
        assert_eq!(v, 42);
        assert!(r.closed);
    }

    #[test]
    fn closes_even_on_panic() {
        let mut r = Rec::default();
        let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            using(&mut r, |x| {
                x.panics = true;
                panic!("boom");
            });
        }));
        assert!(res.is_err());
        assert!(r.closed);
    }
}
