//! Withholding tax (WHT) calculation, ported from spider6 `acctutils.WHT`.

use rust_decimal::Decimal;

use super::{dec, round_sig, D100, D10000};

/// WHT with a configurable rate. Mirrors `case class WHT(ratePC)`.
///
/// The rate is a percentage value (e.g. `3` means 3%).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WHT {
    /// The WHT rate as a percentage.
    pub rate_pc: Decimal,
}

impl WHT {
    /// Default WHT rate (3%). Mirrors `WHT.defaultRate`.
    pub const DEFAULT_RATE: Decimal = dec(3, 0);

    /// Create a `WHT` with the given rate. Mirrors `WHT(ratePC)`.
    pub fn new(rate_pc: Decimal) -> Self {
        Self { rate_pc }
    }

    /// The source's pre-built `WHT.computer` global.
    pub fn computer() -> Self {
        Self {
            rate_pc: Self::DEFAULT_RATE,
        }
    }

    /// Computes the WHT amount from an untaxed price.
    /// Formula: `(price * ratePC).rounded / 100`.
    /// Note: no zero-rate guard (unlike `VAT`). Mirrors `WHT.compute`.
    pub fn compute(&self, price: &Decimal) -> Decimal {
        let wht_amount = *price * self.rate_pc;
        round_sig(&wht_amount) / D100
    }

    /// Grosses up a taxed amount by the WHT.
    /// Formula: `(price * 10000 / (100 - ratePC)).rounded / 100`.
    /// Note: uses `(100 - rate)` in the denominator, unlike `VAT`/`ServiceCharge`.
    /// Mirrors `WHT.addBack`.
    pub fn add_back(&self, price: &Decimal) -> Decimal {
        let denom = D100 - self.rate_pc;
        let num = *price * D10000;
        round_sig(&(num / denom)) / D100
    }

    /// Computes the WHT amount embedded in a taxed price.
    /// Equivalent to `add_back(price) - price`. Mirrors `WHT.extract`.
    pub fn extract(&self, price: &Decimal) -> Decimal {
        self.add_back(price) - *price
    }

    /// Removes the WHT from a taxed amount.
    /// Equivalent to `price - compute(price)`. Mirrors `WHT.remove`.
    pub fn remove(&self, price: &Decimal) -> Decimal {
        *price - self.compute(price)
    }
}

impl Default for WHT {
    fn default() -> Self {
        Self::computer()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> Decimal {
        s.parse().unwrap()
    }

    #[test]
    fn default_rate_is_three() {
        assert_eq!(WHT::DEFAULT_RATE, Decimal::new(3, 0));
    }

    #[test]
    fn computer_uses_default_rate() {
        let wht = WHT::computer();
        assert_eq!(wht.rate_pc, Decimal::new(3, 0));
    }

    #[test]
    fn compute_basic() {
        let wht = WHT::default();
        // 100 * 3 / 100 = 3
        assert_eq!(wht.compute(&d("100")), d("3.00"));
    }

    #[test]
    fn add_back_gross_up() {
        let wht = WHT::default();
        // addBack(97) = (97 * 10000 / (100 - 3)) / 100
        //             = 970000 / 97 / 100
        //             = 10000 / 100
        //             = 100
        assert_eq!(wht.add_back(&d("97")), d("100"));
    }

    #[test]
    fn extract_embedded_wht() {
        let wht = WHT::default();
        // extract(97) = addBack(97) - 97 = 100 - 97 = 3
        assert_eq!(wht.extract(&d("97")), d("3"));
    }

    #[test]
    fn remove_wht() {
        let wht = WHT::default();
        // remove(100) = 100 - compute(100) = 100 - 3 = 97
        assert_eq!(wht.remove(&d("100")), d("97.00"));
    }

    #[test]
    fn round_trip_add_back_remove() {
        let wht = WHT::default();
        let x = d("100");
        let untaxed = wht.remove(&x);
        let back = wht.add_back(&untaxed);
        assert!(
            (back - x).abs() <= d("0.01"),
            "round-trip failed: x={x}, untaxed={untaxed}, back={back}"
        );
    }

    #[test]
    fn custom_rate() {
        let wht = WHT::new(d("5"));
        // 200 * 5 / 100 = 10
        assert_eq!(wht.compute(&d("200")), d("10.00"));
    }
}
