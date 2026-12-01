//! The storefront's cell formatters (myshop-port ticket 09, spec §3.1) —
//! language-agnostic string shaping only (the research-03 `format.rs`
//! role: screens call them; no logic beyond shaping).
//!
//! **Price display**: `products.price` is the major-unit
//! `DECIMAL(15,2)` value (spec §5); the page shows it verbatim prefixed
//! with the store currency's symbol (the census carries `THB` / `USD` —
//! the spec §3.1 "format per the store" examples `฿` / `$`; any other
//! ISO code shows the code itself). The minor-unit pipeline
//! (`core::models::shop::price`) stays the checkout's concern
//! (ticket 10/11) — the storefront display is the major value.

use rust_decimal::Decimal;

/// The currency symbol the storefront displays for the store's currency
/// code (spec §3.1: "the currency symbols come from the store's
/// currency … e.g. ฿ / $").
pub fn currency_symbol(currency: &str) -> &str {
    match currency {
        "THB" => "฿",
        "USD" => "$",
        other => other,
    }
}

/// The price cell: the symbol-prefixed major value (`฿150.00`, `$8.99`),
/// or a dash for an absent price (the census always carries one; the
/// office's product create validation is the price-required seam).
pub fn fmt_price(price: Option<Decimal>, currency: &str) -> String {
    match price {
        Some(p) => format!("{}{}", currency_symbol(currency), p),
        None => "–".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::str::FromStr;

    /// The census currencies take their symbols; any other ISO code
    /// passes through as its own display (no invented symbols).
    #[test]
    fn the_currency_symbols_follow_the_store_currency() {
        assert_eq!(currency_symbol("THB"), "฿");
        assert_eq!(currency_symbol("USD"), "$");
        assert_eq!(currency_symbol("EUR"), "EUR");
        assert_eq!(currency_symbol(""), "");
    }

    /// The major-unit display is the verbatim `DECIMAL(15,2)` value with
    /// the symbol prefix (the census's clean two-decimal majors —
    /// `150.00` / `8.99`).
    #[test]
    fn the_price_format_pins_the_symbol_prefixed_major_value() {
        assert_eq!(
            fmt_price(Some(Decimal::from_str("150.00").unwrap()), "THB"),
            "฿150.00"
        );
        assert_eq!(
            fmt_price(Some(Decimal::from_str("8.99").unwrap()), "USD"),
            "$8.99"
        );
        assert_eq!(
            fmt_price(Some(Decimal::from_str("426").unwrap()), "THB"),
            "฿426"
        );
        assert_eq!(fmt_price(None, "THB"), "–", "an absent price is a dash");
    }
}
