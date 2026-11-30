//! Accounting helpers ported from spider6 `common/src/main/scala/acctutils`.
//!
//! One file per source symbol. The eight stateless value types (ticket 09)
//! and the stateful `CashDrawer` (ticket 10) live here. Amounts use
//! `rust_decimal::Decimal` throughout (the source's `BigDecimal`), and
//! [`round_sig`] reproduces the source's `BigDecimal.rounded` — 34 significant
//! digits, HALF_EVEN (a no-op for realistic money, kept for fidelity).

pub mod amount_rounding;
pub mod bank_coins;
pub mod cash_drawer;
pub mod hotel_kpi;
pub mod mart_payment_mode;
pub mod service_charge;
pub mod vat;
pub mod vatable;
pub mod wht;

pub use amount_rounding::{AmountRounding, Mode};
pub use bank_coins::BankCoins;
pub use cash_drawer::CashDrawer;
pub use hotel_kpi::{DailyResult, HotelKPI};
pub use mart_payment_mode::MartPaymentMode;
pub use service_charge::ServiceCharge;
pub use vat::VAT;
pub use vatable::Vatable;
pub use wht::WHT;

use rust_decimal::{Decimal, RoundingStrategy};

/// Reproduce spider6 `BigDecimal.rounded`: round to the value's own
/// `MathContext` (DECIMAL128 = 34 significant digits, HALF_EVEN). A no-op for
/// money-sized values, but applied at exactly the places the source applies
/// `.rounded` so the port stays faithful.
fn round_sig(d: &Decimal) -> Decimal {
    d.round_sf_with_strategy(34, RoundingStrategy::MidpointNearestEven)
        .expect("rounding a money value to 34 significant figures")
}

/// Const-friendly `Decimal` constructor for small fixed constants.
///
/// `Decimal::new` is not `const` in this rust_decimal version, so the fixed
/// rate/divisor constants in this module are built here via the const
/// `from_parts` (sign-magnitude) constructor. `num` is the scaled integer
/// mantissa (`value * 10^scale`); it must fit in an `i64`, which every constant
/// in this module does.
const fn dec(num: i64, scale: u32) -> Decimal {
    if num < 0 {
        dec_parts((-num) as i128, scale, true)
    } else {
        dec_parts(num as i128, scale, false)
    }
}

const fn dec_parts(mantissa: i128, scale: u32, negative: bool) -> Decimal {
    Decimal::from_parts(
        (mantissa & 0xFFFF_FFFF) as u32,
        ((mantissa >> 32) & 0xFFFF_FFFF) as u32,
        (mantissa >> 64) as u32,
        negative,
        scale,
    )
}

/// Shared decimal constants used by the tax/charge formulas.
const D100: Decimal = dec(100, 0);
const D10000: Decimal = dec(10_000, 0);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_sig_is_noop_for_money() {
        let d = Decimal::new(5050, 2); // 50.50
        assert_eq!(round_sig(&d), d);
    }
}
