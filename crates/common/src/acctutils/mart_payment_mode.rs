//! Mart payment-mode enum, ported from spider6 `acctutils.MartPaymentMode`.
//!
//! Twelve variants covering every payment method the mart API recognises.
//! `DrawerCode` values are the on-disk format used by `CashDrawer`
//! (ticket 10).

use crate::misc::SpiderException;
use rust_decimal::{Decimal, RoundingStrategy};
use std::fmt;

/// Mart payment modes. Mirrors the Scala `enum MartPaymentMode`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MartPaymentMode {
    Empty,
    Cash,
    Visa,
    Master,
    Amex,
    Diners,
    Voucher,
    UnionPay,
    WeChat,
    AliPay,
    QRCode,
    Other,
}

impl MartPaymentMode {
    /// All card-type modes (where `is_card` is true), in declaration order.
    /// Mirrors `MartPaymentMode.allCredit`.
    pub const ALL_CREDIT: [Self; 10] = [
        Self::Visa,
        Self::Master,
        Self::Amex,
        Self::Diners,
        Self::Voucher,
        Self::UnionPay,
        Self::WeChat,
        Self::AliPay,
        Self::QRCode,
        Self::Other,
    ];

    /// All payable modes: `Cash` + all card types.
    /// Mirrors `MartPaymentMode.all = Cash +: allCredit`.
    pub const ALL: [Self; 11] = [
        Self::Cash,
        Self::Visa,
        Self::Master,
        Self::Amex,
        Self::Diners,
        Self::Voucher,
        Self::UnionPay,
        Self::WeChat,
        Self::AliPay,
        Self::QRCode,
        Self::Other,
    ];

    /// Voucher-type modes. Mirrors `MartPaymentMode.vouchers`.
    pub fn vouchers() -> Vec<Self> {
        Self::ALL
            .iter()
            .filter(|m| m.is_voucher())
            .cloned()
            .collect()
    }

    /// `true` if this code is a known payment mode. Mirrors `exists`.
    pub fn exists(cde: &str) -> bool {
        Self::try_from_cde(cde).is_ok()
    }

    /// Look up by CDE code; panics on an unknown code.
    /// Mirrors `MartPaymentMode.apply` (which throws `SpiderException`).
    pub fn apply(cde: &str) -> Self {
        Self::try_from_cde(cde).unwrap_or_else(|e| panic!("{e}"))
    }

    /// Look up by CDE code; returns `Err` on an unknown code.
    /// Mirrors the graceful path of `MartPaymentMode.apply`.
    pub fn try_from_cde(cde: &str) -> Result<Self, SpiderException> {
        Ok(match cde {
            "" => Self::Empty,
            "CASH" => Self::Cash,
            "VISA" => Self::Visa,
            "MASTER" => Self::Master,
            "AMEX" => Self::Amex,
            "DINERS" => Self::Diners,
            "PREPAID" => Self::Voucher,
            "UNION_PAY" => Self::UnionPay,
            "WECHAT" => Self::WeChat,
            "ALIPAY" => Self::AliPay,
            "QR" => Self::QRCode,
            "OTHER" => Self::Other,
            _ => {
                return Err(SpiderException::new(format!(
                    "Invalid mart payment mode code: {cde}"
                )))
            }
        })
    }

    /// Look up by drawer code; searches `ALL_CREDIT` only (so `Cash`,
    /// whose drawer code is `"0"`, is **not** found).
    /// Mirrors `MartPaymentMode.forDrawerCode`.
    pub fn for_drawer_code(drawer_code: &str) -> Option<Self> {
        Self::ALL_CREDIT
            .iter()
            .find(|m| m.drawer_code() == drawer_code)
            .copied()
    }

    /// Whether a cash amount has only 0, 25, 50, or 75 satangs and so can be
    /// paid with bank coins. Mirrors `MartPaymentMode.validCash`.
    pub fn valid_cash(cash: &Decimal) -> bool {
        let int_part = cash.round_dp_with_strategy(0, RoundingStrategy::ToZero);
        let decimals = *cash - int_part;
        let pennies = if decimals < Decimal::ZERO {
            decimals + Decimal::new(1, 0)
        } else {
            decimals
        };
        let coins: [Decimal; 4] = [
            Decimal::ZERO,
            Decimal::new(25, 2),
            Decimal::new(50, 2),
            Decimal::new(75, 2),
        ];
        coins.contains(&pennies)
    }

    /// 0-based declaration order. Mirrors `order`.
    pub fn order(&self) -> i32 {
        match self {
            Self::Empty => 0,
            Self::Cash => 1,
            Self::Visa => 2,
            Self::Master => 3,
            Self::Amex => 4,
            Self::Diners => 5,
            Self::Voucher => 6,
            Self::UnionPay => 7,
            Self::WeChat => 8,
            Self::AliPay => 9,
            Self::QRCode => 10,
            Self::Other => 11,
        }
    }

    /// The CDE code used in the API. Mirrors `cde`.
    pub fn cde(&self) -> &'static str {
        match self {
            Self::Empty => "",
            Self::Cash => "CASH",
            Self::Visa => "VISA",
            Self::Master => "MASTER",
            Self::Amex => "AMEX",
            Self::Diners => "DINERS",
            Self::Voucher => "PREPAID",
            Self::UnionPay => "UNION_PAY",
            Self::WeChat => "WECHAT",
            Self::AliPay => "ALIPAY",
            Self::QRCode => "QR",
            Self::Other => "OTHER",
        }
    }

    /// The on-disk drawer code. Mirrors `drawerCode`.
    pub fn drawer_code(&self) -> &'static str {
        match self {
            Self::Empty => "0",
            Self::Cash => "0",
            Self::Visa => "-1",
            Self::Master => "-2",
            Self::Amex => "-8",
            Self::Diners => "-9",
            Self::Voucher => "-3",
            Self::UnionPay => "-4",
            Self::WeChat => "-5",
            Self::AliPay => "-6",
            Self::QRCode => "-7",
            Self::Other => "-10",
        }
    }

    /// Human-readable description. Mirrors `description`.
    pub fn description(&self) -> &'static str {
        match self {
            Self::Empty => "---",
            Self::Cash => "Cash",
            Self::Visa => "Visa",
            Self::Master => "Master",
            Self::Amex => "Amex",
            Self::Diners => "Diners",
            Self::Voucher => "Voucher",
            Self::UnionPay => "UnionPay",
            Self::WeChat => "WeChat",
            Self::AliPay => "AliPay",
            Self::QRCode => "QR Code",
            Self::Other => "Other",
        }
    }

    /// Whether this is a voucher-type payment. Mirrors `isVoucher`.
    pub fn is_voucher(&self) -> bool {
        matches!(self, Self::Voucher)
    }

    /// Whether this is a card-type payment. `Empty` and `Cash` are not
    /// card types; all others are. Mirrors `isCard`.
    pub fn is_card(&self) -> bool {
        !matches!(self, Self::Empty | Self::Cash)
    }
}

/// Mirrors the source's `override def toString = cde`.
impl fmt::Display for MartPaymentMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.cde())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> Decimal {
        s.parse().unwrap()
    }

    // ── collections ──

    #[test]
    fn all_and_all_credit_counts() {
        assert_eq!(MartPaymentMode::ALL.len(), 11);
        assert_eq!(MartPaymentMode::ALL_CREDIT.len(), 10);
    }

    #[test]
    fn vouchers_contains_only_voucher() {
        let v = MartPaymentMode::vouchers();
        assert_eq!(v.len(), 1);
        assert_eq!(v[0], MartPaymentMode::Voucher);
    }

    // ── exists / apply / try_from_cde ──

    #[test]
    fn exists_hit_and_miss() {
        assert!(MartPaymentMode::exists("CASH"));
        assert!(MartPaymentMode::exists("OTHER"));
        assert!(MartPaymentMode::exists(""));
        assert!(!MartPaymentMode::exists("BOGUS"));
    }

    #[test]
    fn apply_returns_correct_variant() {
        assert_eq!(MartPaymentMode::apply("CASH"), MartPaymentMode::Cash);
        assert_eq!(MartPaymentMode::apply("VISA"), MartPaymentMode::Visa);
        assert_eq!(MartPaymentMode::apply("QR"), MartPaymentMode::QRCode);
        assert_eq!(MartPaymentMode::apply("PREPAID"), MartPaymentMode::Voucher);
        assert_eq!(MartPaymentMode::apply(""), MartPaymentMode::Empty);
    }

    #[test]
    #[should_panic(expected = "Invalid mart payment mode code")]
    fn apply_unknown_panics() {
        let _ = MartPaymentMode::apply("BOGUS");
    }

    #[test]
    fn try_from_cde_hit() {
        assert_eq!(
            MartPaymentMode::try_from_cde("ALIPAY"),
            Ok(MartPaymentMode::AliPay)
        );
    }

    #[test]
    fn try_from_cde_err() {
        let err = MartPaymentMode::try_from_cde("BOGUS").unwrap_err();
        assert_eq!(err.msg, "Invalid mart payment mode code: BOGUS");
    }

    // ── for_drawer_code ──

    #[test]
    fn for_drawer_code_hit() {
        assert_eq!(
            MartPaymentMode::for_drawer_code("-1"),
            Some(MartPaymentMode::Visa)
        );
        assert_eq!(
            MartPaymentMode::for_drawer_code("-3"),
            Some(MartPaymentMode::Voucher)
        );
        assert_eq!(
            MartPaymentMode::for_drawer_code("-10"),
            Some(MartPaymentMode::Other)
        );
    }

    #[test]
    fn for_drawer_code_cash_not_in_all_credit() {
        // Cash has drawer code "0" but is not in ALL_CREDIT, so for_drawer_code
        // must NOT find it.
        assert_eq!(MartPaymentMode::for_drawer_code("0"), None);
    }

    #[test]
    fn for_drawer_code_miss() {
        assert_eq!(MartPaymentMode::for_drawer_code("99"), None);
    }

    // ── valid_cash ──

    #[test]
    fn valid_cash_satangs() {
        assert!(MartPaymentMode::valid_cash(&d("0")));
        assert!(MartPaymentMode::valid_cash(&d("0.25")));
        assert!(MartPaymentMode::valid_cash(&d("0.50")));
        assert!(MartPaymentMode::valid_cash(&d("0.75")));
        assert!(MartPaymentMode::valid_cash(&d("2.75")));
    }

    #[test]
    fn valid_cash_rejects_invalid_satangs() {
        assert!(!MartPaymentMode::valid_cash(&d("0.125")));
        assert!(!MartPaymentMode::valid_cash(&d("0.375")));
        assert!(!MartPaymentMode::valid_cash(&d("1.10")));
    }

    #[test]
    fn valid_cash_negative() {
        // -0.25 → decimals = -0.25, pennies = 0.75 → valid
        assert!(MartPaymentMode::valid_cash(&d("-0.25")));
        // -0.125 → decimals = -0.125, pennies = 0.875 → invalid
        assert!(!MartPaymentMode::valid_cash(&d("-0.125")));
    }

    // ── accessors ──

    #[test]
    fn order_values() {
        assert_eq!(MartPaymentMode::Empty.order(), 0);
        assert_eq!(MartPaymentMode::Cash.order(), 1);
        assert_eq!(MartPaymentMode::Other.order(), 11);
    }

    #[test]
    fn cde_values() {
        assert_eq!(MartPaymentMode::Cash.cde(), "CASH");
        assert_eq!(MartPaymentMode::Voucher.cde(), "PREPAID");
        assert_eq!(MartPaymentMode::QRCode.cde(), "QR");
        assert_eq!(MartPaymentMode::Empty.cde(), "");
    }

    #[test]
    fn drawer_code_values() {
        assert_eq!(MartPaymentMode::Cash.drawer_code(), "0");
        assert_eq!(MartPaymentMode::Visa.drawer_code(), "-1");
        assert_eq!(MartPaymentMode::Other.drawer_code(), "-10");
    }

    #[test]
    fn is_card_flags() {
        assert!(!MartPaymentMode::Empty.is_card());
        assert!(!MartPaymentMode::Cash.is_card());
        assert!(MartPaymentMode::Visa.is_card());
        assert!(MartPaymentMode::Voucher.is_card());
    }

    #[test]
    fn is_voucher_flags() {
        assert!(MartPaymentMode::Voucher.is_voucher());
        assert!(!MartPaymentMode::Visa.is_voucher());
        assert!(!MartPaymentMode::Cash.is_voucher());
    }

    // ── Display ──

    #[test]
    fn display_returns_cde() {
        assert_eq!(format!("{}", MartPaymentMode::Cash), "CASH");
        assert_eq!(format!("{}", MartPaymentMode::Visa), "VISA");
        assert_eq!(format!("{}", MartPaymentMode::Empty), "");
        assert_eq!(format!("{}", MartPaymentMode::QRCode), "QR");
    }
}
