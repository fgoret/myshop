//! Integer → English words and Thai baht amount spelling, ported from spider6
//! `misc.NumberSpelling`.

use rust_decimal::prelude::ToPrimitive;
use rust_decimal::{Decimal, RoundingStrategy};

const VALUES: [i64; 31] = [
    1_000_000_000,
    1_000_000,
    1000,
    100,
    90,
    80,
    70,
    60,
    50,
    40,
    30,
    20,
    19,
    18,
    17,
    16,
    15,
    14,
    13,
    12,
    11,
    10,
    9,
    8,
    7,
    6,
    5,
    4,
    3,
    2,
    1,
];

const WORDS: [&str; 31] = [
    "Billion",
    "Million",
    "Thousand",
    "Hundred",
    "Ninety",
    "Eighty",
    "Seventy",
    "Sixty",
    "Fifty",
    "Forty",
    "Thirty",
    "Twenty",
    "Nineteen",
    "Eighteen",
    "Seventeen",
    "Sixteen",
    "Fifteen",
    "Fourteen",
    "Thirteen",
    "Twelve",
    "Eleven",
    "Ten",
    "Nine",
    "Eight",
    "Seven",
    "Six",
    "Five",
    "Four",
    "Three",
    "Two",
    "One",
];

/// Recursive spelling core. Mirrors `convertToWordsRec`.
fn convert_to_words_rec(n: i64) -> String {
    for (value, word) in VALUES.iter().zip(WORDS.iter()) {
        if n >= *value {
            let mut res = String::new();
            if n >= 100 {
                res.push_str(&format!("{} ", convert_to_words_rec(n / value)));
            }
            res.push_str(word);
            if n % value > 0 {
                res.push_str(&format!(" {}", convert_to_words_rec(n % value)));
            }
            return res;
        }
    }
    String::new()
}

/// Spell a non-negative-or-negative integer in English. Mirrors `spell`.
pub fn spell(n: i64) -> String {
    if n < 0 {
        format!("Minus {}", spell(-n))
    } else if n == 0 {
        "Zero".to_string()
    } else {
        convert_to_words_rec(n)
    }
}

/// Spell a Thai baht amount as `"… THB … ST"` (or `"… THB"` when the satang
/// part is zero). Mirrors `spellTHBAmount`.
pub fn spell_thb_amount(amnt: Decimal) -> String {
    if amnt < Decimal::ZERO {
        return format!("Minus {}", spell_thb_amount(-amnt));
    }
    // Bahts truncate toward zero; satang (2dp) rounds half-up, matching the
    // source's `setScale(0, RoundingMode.DOWN)` / `setScale(0)`.
    let bahts = amnt.round_dp_with_strategy(0, RoundingStrategy::ToZero);
    let satang = ((amnt - bahts) * Decimal::new(100, 0)).round_dp(0);
    let bahts_i = bahts.to_i64().unwrap_or(0);
    let satang_i = satang.to_i64().unwrap_or(0);
    if amnt - bahts != Decimal::ZERO {
        format!("{} THB {} ST", spell(bahts_i), spell(satang_i))
    } else {
        format!("{} THB", spell(bahts_i))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> Decimal {
        s.parse().unwrap()
    }

    #[test]
    fn spell_small_and_edge() {
        assert_eq!(spell(0), "Zero");
        assert_eq!(spell(5), "Five");
        assert_eq!(spell(10), "Ten");
        assert_eq!(spell(13), "Thirteen");
        assert_eq!(spell(20), "Twenty");
        assert_eq!(spell(34), "Thirty Four");
        assert_eq!(spell(100), "One Hundred");
        assert_eq!(spell(-3), "Minus Three");
    }

    #[test]
    fn spell_compound() {
        assert_eq!(spell(1234), "One Thousand Two Hundred Thirty Four");
        assert_eq!(spell(1_000_000), "One Million");
        assert_eq!(spell(1_000_000_000), "One Billion");
    }

    #[test]
    fn spell_thb() {
        assert_eq!(spell_thb_amount(d("0")), "Zero THB");
        assert_eq!(
            spell_thb_amount(d("1234.56")),
            "One Thousand Two Hundred Thirty Four THB Fifty Six ST"
        );
        assert_eq!(spell_thb_amount(d("100")), "One Hundred THB");
        assert_eq!(
            spell_thb_amount(d("-100.50")),
            "Minus One Hundred THB Fifty ST"
        );
    }
}
