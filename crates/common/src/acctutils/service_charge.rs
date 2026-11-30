//! Service charge calculation, ported from spider6 `acctutils.ServiceCharge`.

use rust_decimal::Decimal;

use super::{dec, round_sig, D100, D10000};

/// Service charge with a configurable rate.
/// Mirrors `case class ServiceCharge(servicePC)`.
///
/// The rate is a percentage value (e.g. `10` means 10%).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ServiceCharge {
    /// The service-charge rate as a percentage.
    pub service_pc: Decimal,
}

impl ServiceCharge {
    /// Port-level default rate for convenience. The source `ServiceCharge`
    /// always requires an explicit rate; this constant mirrors the sibling
    /// `VAT`/`WHT` API shape.
    pub const DEFAULT_RATE: Decimal = dec(10, 0);

    /// Create a `ServiceCharge` with the given rate. Mirrors
    /// `ServiceCharge(servicePC)`.
    pub fn new(service_pc: Decimal) -> Self {
        Self { service_pc }
    }

    /// Computes the charge from an amount.
    /// Formula: `(price * servicePC).rounded / 100`. Returns 0 if rate is 0.
    /// Mirrors `ServiceCharge.compute`.
    pub fn compute(&self, price: &Decimal) -> Decimal {
        if self.service_pc.is_zero() {
            Decimal::ZERO
        } else {
            let charge = *price * self.service_pc;
            round_sig(&charge) / D100
        }
    }

    /// Removes the service charge from an amount.
    /// Formula: `(price * 10000 / (servicePC + 100)).rounded / 100`.
    /// Returns the price unchanged if rate is 0.
    /// Mirrors `ServiceCharge.removeService`.
    pub fn remove_service(&self, price: &Decimal) -> Decimal {
        if self.service_pc.is_zero() {
            *price
        } else {
            let denom = D100 + self.service_pc;
            let num = *price * D10000;
            round_sig(&(num / denom)) / D100
        }
    }

    /// Computes the service charge embedded in an amount.
    /// Equivalent to `price - remove_service(price)`.
    /// Mirrors `ServiceCharge.extract`.
    pub fn extract(&self, price: &Decimal) -> Decimal {
        *price - self.remove_service(price)
    }

    /// Adds the service charge to an amount.
    /// Equivalent to `price + compute(price)`.
    /// Mirrors `ServiceCharge.addService`.
    pub fn add_service(&self, price: &Decimal) -> Decimal {
        *price + self.compute(price)
    }
}

impl Default for ServiceCharge {
    fn default() -> Self {
        Self {
            service_pc: Self::DEFAULT_RATE,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> Decimal {
        s.parse().unwrap()
    }

    #[test]
    fn compute_basic() {
        let sc = ServiceCharge::new(d("10"));
        assert_eq!(sc.compute(&d("100")), d("10.00"));
    }

    #[test]
    fn compute_zero_rate() {
        let sc = ServiceCharge::new(Decimal::ZERO);
        assert_eq!(sc.compute(&d("100")), Decimal::ZERO);
    }

    #[test]
    fn remove_service_round_trip() {
        let sc = ServiceCharge::new(d("10"));
        // 110 includes 10% service → base is 100
        assert_eq!(sc.remove_service(&d("110")), d("100.00"));
    }

    #[test]
    fn remove_service_zero_rate() {
        let sc = ServiceCharge::new(Decimal::ZERO);
        assert_eq!(sc.remove_service(&d("100")), d("100"));
    }

    #[test]
    fn extract_service() {
        let sc = ServiceCharge::new(d("10"));
        assert_eq!(sc.extract(&d("110")), d("10.00"));
    }

    #[test]
    fn add_service() {
        let sc = ServiceCharge::new(d("10"));
        assert_eq!(sc.add_service(&d("100")), d("110.00"));
    }

    #[test]
    fn add_service_zero_rate() {
        let sc = ServiceCharge::new(Decimal::ZERO);
        assert_eq!(sc.add_service(&d("100")), d("100"));
    }
}
