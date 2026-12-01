//! The major↔minor currency-unit conversion helpers (myshop-port ticket
//! 06), ported from the source's price guard: vendiac
//! `PublicCart.price(value: String): Option[Long]`
//! (`tonkla/vendiac-website/app/src/main/scala/com/vendiac/PublicCart.scala:21`):
//!
//! ```scala
//! def price(value: String): Option[Long] =
//!   try {
//!     val n = new BigDecimal(value).movePointRight(2).longValueExact()
//!     if (n >= 0 && n <= 9007199254740991L) Some(n) else None
//!   } catch { case _: NumberFormatException | _: ArithmeticException => None }
//! ```
//!
//! The port's semantics (pinned by the tests below — the unit test this
//! ticket requires):
//! - **Exact ×100 shift, no rounding**: `movePointRight(2)` relocates the
//!   decimal point; a value with more than two fractional digits is
//!   rejected (the source's `longValueExact()` throws `ArithmeticException`;
//!   here [`Decimal::to_i64`] returns `None` for a fractional value).
//! - **Non-negative**: `0` is valid; any negative input is rejected.
//! - **Ceiling**: the minor value must not exceed
//!   [`MAX_MINOR`] = 9007199254740991 (JS `Number.MAX_SAFE_INTEGER`, the
//!   source's literal bound — the values flow to browser money displays).
//!
//! This is the seam between `products.price` (major units, `DECIMAL(15,2)`)
//! and the order/line minor-unit columns (spec §5: the checkout converts at
//! order placement, ticket 10).
//!
//! Note: the helper mirrors the source's `Long` return, so its result is an
//! `i64` up to [`MAX_MINOR`]; the ORM's int value pipeline (`Value::Int`)
//! carries `i32`, so a minor value above `i32::MAX` (~2.1 B, ~$21.5 M in a
//! minor-unit currency) passes this guard but cannot round-trip the
//! `orders` / `order_items` columns — the checkout write path (ticket 10)
//! keeps totals within the `i32` range.

use rust_decimal::Decimal;

/// The source's minor-unit ceiling: `Number.MAX_SAFE_INTEGER`
/// (9007199254740991). A `major_to_minor` result above this is `None`.
pub const MAX_MINOR: i64 = 9_007_199_254_740_991;

/// Convert a **major**-unit price (e.g. `19.99`) to **minor** units
/// (`1999`). `Some(minor)` on the exact ×100 shift when the value is
/// non-negative, has at most two fractional digits, and the result is ≤
/// [`MAX_MINOR`]; `None` otherwise (the source's `None` arms).
pub fn major_to_minor(major: Decimal) -> Option<i64> {
    let shifted = major * Decimal::new(100, 0);
    // The source's `n >= 0` arm.
    if shifted < Decimal::ZERO {
        return None;
    }
    // The source's `longValueExact()` `ArithmeticException` arm: a value
    // with more than two decimal digits is not a whole minor count. A
    // shifted `Decimal` is integral iff its mantissa is a multiple of
    // `10^scale`.
    let mantissa = shifted.mantissa();
    let denom = 10i128.pow(shifted.scale());
    if mantissa % denom != 0 {
        return None;
    }
    let minor = (mantissa / denom).try_into().ok()?;
    // The source's `n <= 9007199254740991L` arm.
    (minor <= MAX_MINOR).then_some(minor)
}

/// Convert **minor** units (`1999`) back to the major-unit display value
/// (`19.99`). Inverse of [`major_to_minor`] for valid inputs.
pub fn minor_to_major(minor: i64) -> Decimal {
    Decimal::new(minor, 2)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::str::FromStr;

    fn major(s: &str) -> Decimal {
        Decimal::from_str(s).expect("test input parses")
    }

    #[test]
    fn major_to_minor_pins_the_source_conversion_semantics() {
        // Exact ×100 shift, no rounding.
        assert_eq!(major_to_minor(major("0.00")), Some(0));
        assert_eq!(major_to_minor(major("0.01")), Some(1));
        assert_eq!(major_to_minor(major("0.10")), Some(10));
        assert_eq!(major_to_minor(major("19.99")), Some(1999));
        assert_eq!(major_to_minor(major("1234")), Some(123400));
        // More than two fractional digits → the source's
        // `ArithmeticException` arm.
        assert_eq!(major_to_minor(major("0.005")), None);
        assert_eq!(major_to_minor(major("1.999")), None);
        // Negative → the source's `n >= 0` arm.
        assert_eq!(major_to_minor(major("-5.00")), None);
        // The source's `MAX_SAFE_INTEGER` ceiling: at it, above it.
        assert_eq!(major_to_minor(major("90071992547409.91")), Some(MAX_MINOR));
        assert_eq!(major_to_minor(major("90071992547409.92")), None);
        // Beyond the ceiling even though it fits an `i64`: 9×10¹⁵ major is
        // 9×10¹⁷ minor.
        assert_eq!(major_to_minor(major("9007199254740991")), None);
    }

    #[test]
    fn minor_to_major_is_the_inverse() {
        assert_eq!(minor_to_major(1999), major("19.99"));
        assert_eq!(minor_to_major(0), major("0.00"));
        assert_eq!(minor_to_major(10), major("0.10"));
        assert_eq!(minor_to_major(100000), major("1000.00"));
        // Round-trip: a valid major price survives minor → major.
        assert_eq!(
            minor_to_major(major_to_minor(major("19.99")).unwrap()),
            major("19.99")
        );
    }
}
