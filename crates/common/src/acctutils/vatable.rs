//! A VAT split (no-vat / vat / inclusive) with component-wise addition.
//! Ported from spider6 `acctutils.Vatable`.

use rust_decimal::Decimal;
use std::ops::{Add, AddAssign};

/// The no-VAT / VAT / tax-inclusive split of an amount.
/// Mirrors `case class Vatable(noVat, vat, incVat)`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Vatable {
    /// The pre-tax (no-VAT) amount.
    pub no_vat: Decimal,
    /// The VAT amount.
    pub vat: Decimal,
    /// The tax-inclusive amount.
    pub inc_vat: Decimal,
}

impl Vatable {
    /// Zero `Vatable`. Mirrors `Vatable.zero`.
    pub const ZERO: Vatable = Vatable {
        no_vat: Decimal::ZERO,
        vat: Decimal::ZERO,
        inc_vat: Decimal::ZERO,
    };

    /// Component-wise sum over an iterator. Mirrors the source `total`
    /// extension method on `Seq[Vatable]`.
    pub fn total(vts: impl IntoIterator<Item = Vatable>) -> Vatable {
        vts.into_iter().fold(Self::ZERO, |acc, v| acc + v)
    }
}

impl Add for Vatable {
    type Output = Vatable;

    /// Component-wise addition. Mirrors the source `+` operator.
    fn add(self, other: Vatable) -> Vatable {
        Vatable {
            no_vat: self.no_vat + other.no_vat,
            vat: self.vat + other.vat,
            inc_vat: self.inc_vat + other.inc_vat,
        }
    }
}

impl AddAssign for Vatable {
    fn add_assign(&mut self, other: Vatable) {
        self.no_vat += other.no_vat;
        self.vat += other.vat;
        self.inc_vat += other.inc_vat;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> Decimal {
        s.parse().unwrap()
    }

    fn v(no_vat: &str, vat: &str, inc_vat: &str) -> Vatable {
        Vatable {
            no_vat: d(no_vat),
            vat: d(vat),
            inc_vat: d(inc_vat),
        }
    }

    #[test]
    fn zero_is_identity() {
        let a = v("10", "0.7", "10.70");
        assert_eq!(a + Vatable::ZERO, a);
        assert_eq!(Vatable::ZERO + a, a);
    }

    #[test]
    fn add_is_component_wise() {
        let a = v("10", "0.7", "10.70");
        let b = v("20", "1.4", "21.40");
        let c = a + b;
        assert_eq!(c.no_vat, d("30"));
        assert_eq!(c.vat, d("2.1"));
        assert_eq!(c.inc_vat, d("32.10"));
    }

    #[test]
    fn add_assign() {
        let mut a = v("10", "0.7", "10.70");
        a += v("5", "0.35", "5.35");
        assert_eq!(a.no_vat, d("15"));
        assert_eq!(a.vat, d("1.05"));
        assert_eq!(a.inc_vat, d("16.05"));
    }

    #[test]
    fn total_over_slice() {
        let items = [
            v("10", "0.7", "10.70"),
            v("20", "1.4", "21.40"),
            v("30", "2.1", "32.10"),
        ];
        let total = Vatable::total(items);
        assert_eq!(total.no_vat, d("60"));
        assert_eq!(total.vat, d("4.2"));
        assert_eq!(total.inc_vat, d("64.20"));
    }

    #[test]
    fn total_of_empty_is_zero() {
        let items: [Vatable; 0] = [];
        assert_eq!(Vatable::total(items), Vatable::ZERO);
    }
}
