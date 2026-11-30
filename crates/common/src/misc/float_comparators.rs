//! Floating-point tolerance helpers, ported from spider6
//! `misc.FloatComparators` (batch 4 of the rust-port effort).
//!
//! The source defines the epsilons and `==~` / `!=~` / `zeroed` extension
//! methods on `Float` / `Double`; Rust exposes them as free functions.

/// `Float` epsilon. Mirrors `FloatComparators.fEps`.
pub const F_EPS: f32 = 0.00001;
/// `Double` epsilon. Mirrors `FloatComparators.dEps`.
pub const D_EPS: f64 = 0.00001;

/// Mirrors the `Float ==~` extension.
pub fn f_eq_approx(a: f32, b: f32) -> bool {
    (a - b).abs() < F_EPS
}

/// Mirrors the `Float !=~` extension.
pub fn f_ne_approx(a: f32, b: f32) -> bool {
    (a - b).abs() >= F_EPS
}

/// Mirrors the `Float.zeroed` extension.
pub fn f_zeroed(a: f32) -> f32 {
    if a.abs() < F_EPS {
        0.0
    } else {
        a
    }
}

/// Mirrors the `Double ==~` extension.
pub fn d_eq_approx(a: f64, b: f64) -> bool {
    (a - b).abs() < D_EPS
}

/// Mirrors the `Double !=~` extension.
pub fn d_ne_approx(a: f64, b: f64) -> bool {
    (a - b).abs() >= D_EPS
}

/// Mirrors the `Double.zeroed` extension.
pub fn d_zeroed(a: f64) -> f64 {
    if a.abs() < D_EPS {
        0.0
    } else {
        a
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn epsilons() {
        assert_eq!(F_EPS, 0.00001f32);
        assert_eq!(D_EPS, 0.00001f64);
    }

    #[test]
    fn approx_equality() {
        assert!(d_eq_approx(1.0, 1.000001));
        assert!(!d_eq_approx(1.0, 1.001));
        assert!(d_ne_approx(1.0, 1.001));
        assert!(!d_ne_approx(1.0, 1.000001));
    }

    #[test]
    fn zeroed() {
        assert_eq!(d_zeroed(0.000005), 0.0);
        assert_eq!(d_zeroed(0.5), 0.5);
        assert_eq!(f_zeroed(0.000005f32), 0.0f32);
    }
}
