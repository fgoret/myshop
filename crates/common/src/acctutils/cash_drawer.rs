//! A cashier's cash drawer, ported from spider6 `acctutils.CashDrawer`.
//!
//! The one stateful type in the `acctutils` package. It tallies bank-coin
//! counts and non-cash payment amounts for the shift, and can round-trip the
//! on-disk `code:value` drawer string (`new` parses, `encode` serializes).

use std::collections::HashMap;

use rust_decimal::Decimal;

use super::{BankCoins, MartPaymentMode};
use crate::misc::SpiderException;

/// A cashier's cash drawer. Mirrors the Scala
/// `case class CashDrawer(bankCoinsDetails: String)`.
#[derive(Debug, Default)]
pub struct CashDrawer {
    /// Coin counts keyed by denomination. Mirrors
    /// `bankCoins: mutable.Map[BankCoins, Int]` (default value 0).
    bank_coins: HashMap<BankCoins, i32>,
    /// Payment amounts keyed by mode, including the derived `Cash` line.
    /// Mirrors `payments: mutable.Map[MartPaymentMode, BigDecimal]`
    /// (default value 0).
    payments: HashMap<MartPaymentMode, Decimal>,
}

impl CashDrawer {
    /// Parse a `bankCoinsDetails` drawer string eagerly. Mirrors the source
    /// constructor, which calls `decode` immediately — the parse either
    /// succeeds or the drawer is useless, so no half-constructed state is
    /// exposed.
    pub fn new(details: &str) -> Result<Self, SpiderException> {
        let mut this = Self::default();
        this.decode(details)?;
        Ok(this)
    }

    /// Mirrors `decode`: split the input on whitespace, match each
    /// `code:value` token against `BankCoins` first (integer count) else
    /// `MartPaymentMode` (decimal amount), and finally recompute the derived
    /// `Cash` line from the coin totals.
    fn decode(&mut self, bank_coin_details: &str) -> Result<(), SpiderException> {
        self.clear_cashier();
        for elem in bank_coin_details.split_whitespace() {
            // The source filters tokens with the whole-match regex `.+:.+`;
            // that's equivalent to requiring a non-empty code and value on
            // either side of the first colon.
            let Some((drawer_code, amnt)) = elem.split_once(':') else {
                continue;
            };
            if drawer_code.is_empty() || amnt.is_empty() {
                continue;
            }
            if let Some(bc) = BankCoins::for_drawer_code(drawer_code) {
                // `amnt.toInt` in the source: parse the token's integer part.
                let count: i32 = amnt.parse().map_err(|_| {
                    SpiderException::new(format!("Invalid drawer coin count: {amnt}"))
                })?;
                self.bank_coins.insert(bc, count);
            } else if let Some(pm) = MartPaymentMode::for_drawer_code(drawer_code) {
                let amount: Decimal = amnt.parse().map_err(|_| {
                    SpiderException::new(format!("Invalid drawer payment amount: {amnt}"))
                })?;
                self.payments.insert(pm, amount);
            } else {
                return Err(SpiderException::new(format!(
                    "Invalid drawer payment code: {drawer_code}"
                )));
            }
        }
        self.update_cash_payments();
        Ok(())
    }

    /// Recompute the derived `Cash` line from the coin totals. Mirrors
    /// `updateCashPayments`.
    fn update_cash_payments(&mut self) {
        let cash: Decimal = BankCoins::ALL
            .iter()
            .map(|bc| bc.amount() * Decimal::from(self.count_bank_coins(*bc)))
            .sum();
        self.payments.insert(MartPaymentMode::Cash, cash);
    }

    /// Serialize the drawer back to its `code:value` string: coins first (in
    /// `BankCoins::ALL` order), then the non-cash payment modes (in
    /// `MartPaymentMode::ALL_CREDIT` order, excluding `Cash`), space-joined as
    /// `drawerCode:count` / `drawerCode:amount`. Mirrors `encode`.
    pub fn encode(&self) -> String {
        let coins = BankCoins::ALL
            .iter()
            .filter(|bc| self.bank_coins.contains_key(bc))
            .map(|bc| format!("{}:{}", bc.drawer_code(), self.count_bank_coins(*bc)))
            .collect::<Vec<_>>()
            .join(" ");
        let pay = MartPaymentMode::ALL_CREDIT
            .iter()
            .filter(|m| self.payments.contains_key(m))
            .map(|m| format!("{}:{}", m.drawer_code(), self.amount(*m)))
            .collect::<Vec<_>>()
            .join(" ");
        format!("{coins} {pay}")
    }

    /// Amount recorded for a payment mode (0 if unset). Mirrors `amount`.
    pub fn amount(&self, pay_mode: MartPaymentMode) -> Decimal {
        self.payments.get(&pay_mode).copied().unwrap_or_default()
    }

    /// Total across all payable modes. Mirrors `totalAmount`.
    pub fn total_amount(&self) -> Decimal {
        MartPaymentMode::ALL.iter().map(|m| self.amount(*m)).sum()
    }

    /// Count of a bank-coin denomination (0 if unset). Mirrors
    /// `countBankCoins`.
    pub fn count_bank_coins(&self, bc: BankCoins) -> i32 {
        self.bank_coins.get(&bc).copied().unwrap_or_default()
    }

    /// Wipe all state. Mirrors `clearCashier`.
    pub fn clear_cashier(&mut self) {
        self.payments.clear();
        self.bank_coins.clear();
    }

    /// Add a bank-coin count and recompute the derived `Cash` line. Mirrors
    /// the `addAmount(BankCoins, Int)` overload.
    pub fn add_coins(&mut self, bc: BankCoins, count: i32) {
        *self.bank_coins.entry(bc).or_insert(0) += count;
        self.update_cash_payments();
    }

    /// Add a non-cash payment amount. Mirrors the
    /// `addAmount(MartPaymentMode, BigDecimal)` overload (no `Cash` recompute).
    pub fn add_payment(&mut self, pay_mode: MartPaymentMode, amount: Decimal) {
        *self.payments.entry(pay_mode).or_insert(Decimal::ZERO) += amount;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> Decimal {
        s.parse().unwrap()
    }

    // ── port of spider6 CashDrawerTest ──

    #[test]
    fn decode_drawer() {
        // there's a bug in spider4: an extra blank between bank notes and other
        // payments — this input carries that double space.
        let contents = concat!(
            "100000:7 50000:1 10000:30 5000:1 2000:63 1000:1 100:4",
            "  -7:0 -3:0 -4:496.00 -5:0 -10:0 -1:0 -6:2255.00 -2:0"
        );
        let drawer = CashDrawer::new(contents).unwrap();
        assert_eq!(drawer.count_bank_coins(BankCoins::Thb1000), 7);
        assert_eq!(drawer.amount(MartPaymentMode::Cash), d("11824"));
        assert_eq!(drawer.total_amount(), d("14575"));
    }

    #[test]
    fn encode_drawer() {
        let mut drawer = CashDrawer::default();
        drawer.add_coins(BankCoins::Thb1000, 5);
        assert_eq!(drawer.amount(MartPaymentMode::Cash), d("5000"));
        drawer.add_payment(MartPaymentMode::Master, d("2450.22"));
        assert_eq!(drawer.amount(MartPaymentMode::Master), d("2450.22"));
        let d1 = CashDrawer::new(&drawer.encode()).unwrap();
        assert_eq!(d1.amount(MartPaymentMode::Cash), d("5000"));
        assert_eq!(d1.amount(MartPaymentMode::Master), d("2450.22"));
    }

    // ── Default / empty drawer ──

    #[test]
    fn default_is_empty() {
        let drawer = CashDrawer::default();
        assert_eq!(drawer.count_bank_coins(BankCoins::Thb100), 0);
        assert_eq!(drawer.amount(MartPaymentMode::Visa), Decimal::ZERO);
        assert_eq!(drawer.total_amount(), Decimal::ZERO);
    }

    #[test]
    fn new_empty_string_is_empty() {
        let drawer = CashDrawer::new("").unwrap();
        assert_eq!(drawer.total_amount(), Decimal::ZERO);
        // Coins empty, Cash excluded from the pay block → a single space.
        assert_eq!(drawer.encode(), " ");
    }

    // ── add_coins / add_payment ──

    #[test]
    fn add_coins_recomputes_cash() {
        let mut drawer = CashDrawer::default();
        drawer.add_coins(BankCoins::Thb500, 2);
        assert_eq!(drawer.count_bank_coins(BankCoins::Thb500), 2);
        assert_eq!(drawer.amount(MartPaymentMode::Cash), d("1000"));
        drawer.add_coins(BankCoins::Thb500, 3);
        assert_eq!(drawer.count_bank_coins(BankCoins::Thb500), 5);
        assert_eq!(drawer.amount(MartPaymentMode::Cash), d("2500"));
    }

    #[test]
    fn add_payment_does_not_recompute_cash() {
        let mut drawer = CashDrawer::default();
        drawer.add_coins(BankCoins::Thb10, 3); // Cash = 30
        drawer.add_payment(MartPaymentMode::Visa, d("20"));
        assert_eq!(drawer.amount(MartPaymentMode::Visa), d("20"));
        // Cash is untouched by the payment add.
        assert_eq!(drawer.amount(MartPaymentMode::Cash), d("30"));
        assert_eq!(drawer.total_amount(), d("50"));
    }

    // ── error paths ──

    #[test]
    fn invalid_code_is_rejected() {
        let err = CashDrawer::new("99:1").unwrap_err();
        assert_eq!(err.msg, "Invalid drawer payment code: 99");
    }

    #[test]
    fn total_amount_sums_all_modes() {
        let mut drawer = CashDrawer::default();
        drawer.add_coins(BankCoins::Thb100, 2); // Cash = 200
        drawer.add_payment(MartPaymentMode::Amex, d("50.5"));
        assert_eq!(drawer.total_amount(), d("250.5"));
    }

    // ── round-trip ──

    #[test]
    fn encode_new_roundtrip_preserves_amounts() {
        let contents = "100000:7 50000:1 100:4 -4:496.00 -6:2255.00";
        let original = CashDrawer::new(contents).unwrap();
        let encoded = original.encode();
        let decoded = CashDrawer::new(&encoded).unwrap();
        assert_eq!(decoded.encode(), encoded);
        assert_eq!(decoded.total_amount(), original.total_amount());
        assert_eq!(
            decoded.amount(MartPaymentMode::Cash),
            original.amount(MartPaymentMode::Cash)
        );
    }
}
