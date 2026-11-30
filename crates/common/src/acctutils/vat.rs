//! VAT (Value Added Tax) calculation, ported from spider6 `acctutils.VAT`.

use rust_decimal::Decimal;

use super::{dec, round_sig, D100, D10000};

/// VAT calculation with a configurable rate. Mirrors `case class VAT(ratePC)`.
///
/// The rate is a percentage value (e.g. `7` means 7%).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VAT {
    /// The VAT rate as a percentage.
    pub rate_pc: Decimal,
}

impl VAT {
    /// Default VAT rate (7%). Mirrors `VAT.defaultRate`.
    pub const DEFAULT_RATE: Decimal = dec(7, 0);

    /// Create a `VAT` with the default rate (7%). Mirrors `VAT()`.
    pub fn new() -> Self {
        Self {
            rate_pc: Self::DEFAULT_RATE,
        }
    }

    /// Create a `VAT` with a custom rate. Mirrors `VAT(ratePC)`.
    pub fn with_rate(rate_pc: Decimal) -> Self {
        Self { rate_pc }
    }

    /// Computes the VAT amount from a pre-tax price.
    /// Formula: `(price * ratePC).rounded / 100`. Returns 0 if rate is 0.
    /// Mirrors `VAT.compute`.
    pub fn compute(&self, price: &Decimal) -> Decimal {
        if self.rate_pc.is_zero() {
            Decimal::ZERO
        } else {
            let vat_amount = *price * self.rate_pc;
            round_sig(&vat_amount) / D100
        }
    }

    /// Removes VAT from a tax-inclusive price, returning the pre-tax amount.
    /// Formula: `(price * 10000 / (ratePC + 100)).rounded / 100`.
    /// Returns the price unchanged if rate is 0.
    /// Mirrors `VAT.removeVAT`.
    pub fn remove_vat(&self, price: &Decimal) -> Decimal {
        if self.rate_pc.is_zero() {
            *price
        } else {
            let denom = D100 + self.rate_pc;
            let num = *price * D10000;
            round_sig(&(num / denom)) / D100
        }
    }

    /// Computes the VAT amount embedded in a tax-inclusive price.
    /// Equivalent to `price - remove_vat(price)`. Mirrors `VAT.extract`.
    pub fn extract(&self, price: &Decimal) -> Decimal {
        *price - self.remove_vat(price)
    }

    /// Adds VAT to a pre-tax price, returning the tax-inclusive amount.
    /// Equivalent to `price + compute(price)`. Mirrors `VAT.addVAT`.
    pub fn add_vat(&self, price: &Decimal) -> Decimal {
        *price + self.compute(price)
    }
}

impl Default for VAT {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> Decimal {
        s.parse().unwrap()
    }

    #[test]
    fn default_rate_is_seven() {
        assert_eq!(VAT::DEFAULT_RATE, Decimal::new(7, 0));
    }

    #[test]
    fn new_uses_default_rate() {
        let vat = VAT::new();
        assert_eq!(vat.rate_pc, Decimal::new(7, 0));
    }

    #[test]
    fn with_rate_custom() {
        let vat = VAT::with_rate(Decimal::new(10, 0));
        assert_eq!(vat.rate_pc, Decimal::new(10, 0));
    }

    #[test]
    fn compute_default_rate() {
        let vat = VAT::new();
        assert_eq!(vat.compute(&d("100")), d("7.00"));
    }

    #[test]
    fn compute_custom_rate() {
        let vat = VAT::with_rate(Decimal::new(10, 0));
        assert_eq!(vat.compute(&d("200")), d("20.00"));
    }

    #[test]
    fn compute_zero_rate() {
        let vat = VAT::with_rate(Decimal::ZERO);
        assert_eq!(vat.compute(&d("100")), Decimal::ZERO);
    }

    #[test]
    fn compute_fractional_amount() {
        let vat = VAT::new();
        assert_eq!(vat.compute(&d("50.50")), d("3.535"));
    }

    #[test]
    fn remove_vat_default_rate() {
        let vat = VAT::new();
        assert_eq!(vat.remove_vat(&d("107")), d("100.00"));
    }

    #[test]
    fn remove_vat_custom_rate() {
        let vat = VAT::with_rate(Decimal::new(10, 0));
        assert_eq!(vat.remove_vat(&d("110")), d("100.00"));
    }

    #[test]
    fn remove_vat_zero_rate() {
        let vat = VAT::with_rate(Decimal::ZERO);
        assert_eq!(vat.remove_vat(&d("100")), d("100"));
    }

    #[test]
    fn remove_vat_fractional() {
        let vat = VAT::new();
        assert_eq!(vat.remove_vat(&d("107.00")), d("100.00"));
    }

    #[test]
    fn extract_default() {
        let vat = VAT::new();
        assert_eq!(vat.extract(&d("107")), d("7.00"));
    }

    #[test]
    fn extract_custom_rate() {
        let vat = VAT::with_rate(Decimal::new(10, 0));
        assert_eq!(vat.extract(&d("110")), d("10.00"));
    }

    #[test]
    fn extract_zero_price() {
        let vat = VAT::new();
        assert_eq!(vat.extract(&Decimal::ZERO), Decimal::ZERO);
    }

    #[test]
    fn add_vat_default() {
        let vat = VAT::new();
        assert_eq!(vat.add_vat(&d("100")), d("107.00"));
    }

    #[test]
    fn add_vat_custom_rate() {
        let vat = VAT::with_rate(Decimal::new(10, 0));
        assert_eq!(vat.add_vat(&d("200")), d("220.00"));
    }

    #[test]
    fn add_vat_zero_rate() {
        let vat = VAT::with_rate(Decimal::ZERO);
        assert_eq!(vat.add_vat(&d("100")), d("100"));
    }

    #[test]
    fn round_trip_add_then_remove() {
        let vat = VAT::new();
        let original = d("100.00");
        let taxed = vat.add_vat(&original);
        let untaxed = vat.remove_vat(&taxed);
        assert!(
            (untaxed - original).abs() <= d("0.01"),
            "round-trip failed: original={original}, taxed={taxed}, untaxed={untaxed}"
        );
    }

    #[test]
    fn round_trip_remove_then_add() {
        let vat = VAT::new();
        let taxed_price = d("107.00");
        let untaxed = vat.remove_vat(&taxed_price);
        let back = vat.add_vat(&untaxed);
        assert!(
            (back - taxed_price).abs() <= d("0.01"),
            "round-trip failed: taxed={taxed_price}, untaxed={untaxed}, back={back}"
        );
    }

    #[test]
    fn compute_zero_price() {
        let vat = VAT::new();
        assert_eq!(vat.compute(&Decimal::ZERO), Decimal::ZERO);
    }

    #[test]
    fn remove_vat_zero_price() {
        let vat = VAT::new();
        assert_eq!(vat.remove_vat(&Decimal::ZERO), Decimal::ZERO);
    }

    #[test]
    fn add_vat_zero_price() {
        let vat = VAT::new();
        assert_eq!(vat.add_vat(&Decimal::ZERO), Decimal::ZERO);
    }
}
