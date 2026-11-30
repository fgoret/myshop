//! Monetary rounding modes, ported from spider6 `acctutils.AmountRounding`.
//!
//! Splits an amount into a "rounded" part and a "remainder". `Bath` rounds to
//! whole baht (HALF_UP); `Satang` rounds to the nearest quarter-baht by scaling
//! by 4, rounding to whole baht, then dividing back by 4.

use rust_decimal::{Decimal, RoundingStrategy};

/// Rounding modes. `Bath` is the default, preserving the source misspelling.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    NoRounding,
    Bath,
    Satang,
}

/// Ported from spider6 `acctutils.AmountRounding`.
///
/// Mirrors the Scala `object AmountRounding` — a stateless utility object.
pub struct AmountRounding;

impl AmountRounding {
    /// `compute` with the default mode (`Bath`). Mirrors the source default
    /// parameter `mode: Mode = Bath`.
    pub fn compute(amount: &Decimal) -> (Decimal, Decimal) {
        Self::compute_with_mode(amount, Mode::Bath)
    }

    /// Splits `amount` into `(rounded, remainder)` per `mode`.
    /// Mirrors `AmountRounding.compute(amount, mode)`.
    pub fn compute_with_mode(amount: &Decimal, mode: Mode) -> (Decimal, Decimal) {
        match mode {
            Mode::NoRounding => (*amount, Decimal::ZERO),
            Mode::Bath => {
                let rounded =
                    amount.round_dp_with_strategy(0, RoundingStrategy::MidpointAwayFromZero);
                let remainder = amount - rounded;
                (rounded, remainder)
            }
            Mode::Satang => {
                let four = Decimal::new(4, 0);
                let scaled = *amount * four;
                let (a, b) = Self::compute_with_mode(&scaled, Mode::Bath);
                (a / four, b / four)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> Decimal {
        s.parse().unwrap()
    }

    // -- NoRounding mode --

    #[test]
    fn no_rounding_returns_amount_unchanged() {
        let (rounded, remainder) = AmountRounding::compute_with_mode(&d("10.50"), Mode::NoRounding);
        assert_eq!(rounded, d("10.50"));
        assert_eq!(remainder, Decimal::ZERO);
    }

    #[test]
    fn no_rounding_remainder_always_zero() {
        let (_, remainder) = AmountRounding::compute_with_mode(&d("99.99"), Mode::NoRounding);
        assert_eq!(remainder, Decimal::ZERO);
    }

    #[test]
    fn no_rounding_with_integer_amount() {
        let (rounded, remainder) =
            AmountRounding::compute_with_mode(&Decimal::new(42, 0), Mode::NoRounding);
        assert_eq!(rounded, Decimal::new(42, 0));
        assert_eq!(remainder, Decimal::ZERO);
    }

    // -- Bath mode (default) --

    #[test]
    fn bath_is_default_mode() {
        let result1 = AmountRounding::compute(&d("10.50"));
        let result2 = AmountRounding::compute_with_mode(&d("10.50"), Mode::Bath);
        assert_eq!(result1, result2);
    }

    #[test]
    fn bath_rounds_up_at_half_baht() {
        let (rounded, remainder) = AmountRounding::compute(&d("10.50"));
        assert_eq!(rounded, Decimal::new(11, 0));
        assert_eq!(remainder, d("-0.50"));
    }

    #[test]
    fn bath_rounds_down_below_half() {
        let (rounded, remainder) = AmountRounding::compute(&d("10.49"));
        assert_eq!(rounded, Decimal::new(10, 0));
        assert_eq!(remainder, d("0.49"));
    }

    #[test]
    fn bath_with_integer_amount_zero_remainder() {
        let (rounded, remainder) = AmountRounding::compute(&Decimal::new(10, 0));
        assert_eq!(rounded, Decimal::new(10, 0));
        assert_eq!(remainder, Decimal::ZERO);
    }

    #[test]
    fn bath_rounds_down_just_below_half() {
        let (rounded, _) = AmountRounding::compute(&d("10.499"));
        assert_eq!(rounded, Decimal::new(10, 0));
    }

    #[test]
    fn bath_remainder_plus_rounded_equals_original() {
        let original = d("23.75");
        let (rounded, remainder) = AmountRounding::compute(&original);
        assert_eq!(rounded + remainder, original);
    }

    // -- Satang mode --

    #[test]
    fn satang_rounds_to_quarter_baht() {
        let (rounded, remainder) = AmountRounding::compute_with_mode(&d("10.25"), Mode::Satang);
        assert_eq!(rounded, d("10.25"));
        assert_eq!(remainder, Decimal::ZERO);
    }

    #[test]
    fn satang_small_fractional() {
        let (rounded, remainder) = AmountRounding::compute_with_mode(&d("10.0625"), Mode::Satang);
        assert_eq!(rounded, Decimal::new(10, 0));
        assert_eq!(remainder, d("0.0625"));
    }

    #[test]
    fn satang_rounds_up_at_boundary() {
        let (rounded, remainder) = AmountRounding::compute_with_mode(&d("10.3125"), Mode::Satang);
        assert_eq!(rounded, d("10.25"));
        assert_eq!(remainder, d("0.0625"));
    }

    #[test]
    fn satang_remainder_plus_rounded_equals_original() {
        let original = d("7.87");
        let (rounded, remainder) = AmountRounding::compute_with_mode(&original, Mode::Satang);
        assert_eq!(rounded + remainder, original);
    }

    // -- Edge cases across all modes --

    #[test]
    fn all_modes_handle_zero() {
        for mode in [Mode::NoRounding, Mode::Bath, Mode::Satang] {
            let (rounded, remainder) = AmountRounding::compute_with_mode(&Decimal::ZERO, mode);
            assert_eq!(rounded, Decimal::ZERO, "zero rounded for {mode:?}");
            assert_eq!(remainder, Decimal::ZERO, "zero remainder for {mode:?}");
        }
    }

    #[test]
    fn bath_handles_negative() {
        let (rounded, remainder) = AmountRounding::compute(&d("-10.50"));
        assert_eq!(rounded, Decimal::new(-11, 0));
        assert_eq!(remainder, d("0.50"));
    }

    #[test]
    fn satang_handles_negative() {
        let (rounded, remainder) = AmountRounding::compute_with_mode(&d("-10.25"), Mode::Satang);
        assert_eq!(rounded, d("-10.25"));
        assert_eq!(remainder, Decimal::ZERO);
    }

    #[test]
    fn no_rounding_handles_negative() {
        let (rounded, remainder) = AmountRounding::compute_with_mode(&d("-3.14"), Mode::NoRounding);
        assert_eq!(rounded, d("-3.14"));
        assert_eq!(remainder, Decimal::ZERO);
    }
}
