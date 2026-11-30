//! Thai banknote and coin denominations, ported from spider6 `acctutils.BankCoins`.

use rust_decimal::Decimal;

/// Thai banknote/coin denominations. Mirrors the Scala `BankCoins` enum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BankCoins {
    Thb1000,
    Thb500,
    Thb100,
    Thb50,
    Thb20,
    Thb10,
    Thb5,
    Thb2,
    Thb1,
    Thb050,
    Thb025,
}

impl BankCoins {
    /// All denominations in source order. Mirrors `BankCoins.values`.
    pub const ALL: [BankCoins; 11] = [
        BankCoins::Thb1000,
        BankCoins::Thb500,
        BankCoins::Thb100,
        BankCoins::Thb50,
        BankCoins::Thb20,
        BankCoins::Thb10,
        BankCoins::Thb5,
        BankCoins::Thb2,
        BankCoins::Thb1,
        BankCoins::Thb050,
        BankCoins::Thb025,
    ];

    /// All denominations as a `Vec`. Mirrors `BankCoins.all`.
    pub fn all() -> Vec<BankCoins> {
        Self::ALL.to_vec()
    }

    /// Human-readable label. Mirrors `description`.
    pub fn description(&self) -> &'static str {
        match self {
            Self::Thb1000 => "1000",
            Self::Thb500 => "500",
            Self::Thb100 => "100",
            Self::Thb50 => "50",
            Self::Thb20 => "20",
            Self::Thb10 => "10",
            Self::Thb5 => "5",
            Self::Thb2 => "2",
            Self::Thb1 => "1",
            Self::Thb050 => "0.5",
            Self::Thb025 => "0.25",
        }
    }

    /// Face value in baht. Mirrors `amount`.
    pub fn amount(&self) -> Decimal {
        match self {
            Self::Thb1000 => Decimal::new(1000, 0),
            Self::Thb500 => Decimal::new(500, 0),
            Self::Thb100 => Decimal::new(100, 0),
            Self::Thb50 => Decimal::new(50, 0),
            Self::Thb20 => Decimal::new(20, 0),
            Self::Thb10 => Decimal::new(10, 0),
            Self::Thb5 => Decimal::new(5, 0),
            Self::Thb2 => Decimal::new(2, 0),
            Self::Thb1 => Decimal::new(1, 0),
            Self::Thb050 => Decimal::new(5, 1),
            Self::Thb025 => Decimal::new(25, 2),
        }
    }

    /// On-disk drawer code (verbatim). Mirrors `drawerCode`.
    pub fn drawer_code(&self) -> &'static str {
        match self {
            Self::Thb1000 => "100000",
            Self::Thb500 => "50000",
            Self::Thb100 => "10000",
            Self::Thb50 => "5000",
            Self::Thb20 => "2000",
            Self::Thb10 => "1000",
            Self::Thb5 => "500",
            Self::Thb2 => "200",
            Self::Thb1 => "100",
            Self::Thb050 => "50",
            Self::Thb025 => "25",
        }
    }

    /// Look up a denomination by its drawer code. Mirrors `BankCoins.forDrawerCode`.
    pub fn for_drawer_code(drawer_code: &str) -> Option<BankCoins> {
        Self::ALL
            .iter()
            .find(|bc| bc.drawer_code() == drawer_code)
            .copied()
    }

    /// Build the space-joined `drawerCode:count` drawer string.
    /// Mirrors `BankCoins.buildDrawerBCD`.
    pub fn build_drawer_bcd(drawer_contents: &[(BankCoins, i32)]) -> String {
        drawer_contents
            .iter()
            .map(|(bc, count)| format!("{}:{}", bc.drawer_code(), count))
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// Sum `amount * count` over the contents. Mirrors `BankCoins.totalCash`.
    pub fn total_cash(drawer_contents: &[(BankCoins, i32)]) -> Decimal {
        drawer_contents
            .iter()
            .fold(Decimal::ZERO, |acc, (bc, count)| {
                acc + bc.amount() * Decimal::from(*count as i64)
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_has_eleven_denominations() {
        assert_eq!(BankCoins::all().len(), 11);
    }

    #[test]
    fn for_drawer_code_hit_and_miss() {
        assert_eq!(
            BankCoins::for_drawer_code("100000"),
            Some(BankCoins::Thb1000)
        );
        assert_eq!(BankCoins::for_drawer_code("25"), Some(BankCoins::Thb025));
        assert_eq!(BankCoins::for_drawer_code("999"), None);
    }

    #[test]
    fn build_drawer_bcd_formatting() {
        let contents = vec![(BankCoins::Thb100, 2), (BankCoins::Thb050, 5)];
        assert_eq!(BankCoins::build_drawer_bcd(&contents), "10000:2 50:5");
    }

    #[test]
    fn build_drawer_bcd_empty() {
        let contents: Vec<(BankCoins, i32)> = vec![];
        assert_eq!(BankCoins::build_drawer_bcd(&contents), "");
    }

    #[test]
    fn total_cash_sums_face_values() {
        let contents = vec![(BankCoins::Thb100, 2), (BankCoins::Thb025, 4)];
        // 100*2 + 0.25*4 = 200 + 1 = 201
        assert_eq!(BankCoins::total_cash(&contents), Decimal::new(201, 0));
    }

    #[test]
    fn total_cash_empty() {
        let contents: Vec<(BankCoins, i32)> = vec![];
        assert_eq!(BankCoins::total_cash(&contents), Decimal::ZERO);
    }

    #[test]
    fn amounts_match_source() {
        assert_eq!(BankCoins::Thb050.amount(), Decimal::new(5, 1));
        assert_eq!(BankCoins::Thb025.amount(), Decimal::new(25, 2));
    }

    #[test]
    fn descriptions_match_source() {
        assert_eq!(BankCoins::Thb050.description(), "0.5");
        assert_eq!(BankCoins::Thb025.description(), "0.25");
    }

    #[test]
    fn drawer_codes_match_source() {
        assert_eq!(BankCoins::Thb1000.drawer_code(), "100000");
        assert_eq!(BankCoins::Thb5.drawer_code(), "500");
        assert_eq!(BankCoins::Thb025.drawer_code(), "25");
    }
}
