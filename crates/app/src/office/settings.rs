//! The office store settings — the validation + the `stores` write
//! (myshop-port ticket 12, spec §3.2 / §5).
//!
//! `do_save` captures the five editable `stores` columns
//! (`store_name`, `business_name`, `currency`, `support_email`,
//! `tagline` — ticket 17 adds the landing-directory tagline); the
//! slug / status / plan columns are the census's (the office has no
//! slug-rename or publish surface, spec §3.2).
//!
//! **Validation**: the four required fields non-empty; `currency` is
//! the three-letter uppercase code shape (`stores.currency` is
//! `varchar(3)`, ISO 4217); `support_email` is the ticket-11 email
//! shape check
//! ([`crate::shop::checkout::valid_email_shape`] — `support_email` is
//! the same `varchar(254)` width the checkout's `customer_email` is);
//! `tagline` is optional (empty allowed), at most 160 characters
//! (`stores.tagline` is `varchar(160)`). Errors are localized en/th
//! pairs (spec §4.5).
//!
//! **Save**: the ORM's whole-row update (`store_table().update`) — the
//! record arrives fully loaded from the request's store resolution
//! (spider7's `banks_controller` shape: load → apply → attempt save),
//! so the columns the form doesn't edit round-trip unchanged.

use chrono::NaiveDateTime;
use common::database::connection::Database;
use common::framework::language::Language;
use common::misc::DbException;
use core::models::shop::store::{store_table, Store};

use crate::framework::i18n::t;
use crate::shop::checkout::valid_email_shape;

/// The `stores` values the office settings form edits (spec §3.2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingsValues {
    pub store_name: String,
    pub tagline: String,
    pub business_name: String,
    pub currency: String,
    pub support_email: String,
}

impl SettingsValues {
    /// The form's prefill (the GET render): the resolved store's
    /// current values, empty strings on the no-store degrade.
    pub fn of(store: Option<&Store>) -> Self {
        match store {
            Some(s) => Self {
                store_name: s.store_name.clone(),
                tagline: s.tagline.clone(),
                business_name: s.business_name.clone(),
                currency: s.currency.clone(),
                support_email: s.support_email.clone(),
            },
            None => Self {
                store_name: String::new(),
                tagline: String::new(),
                business_name: String::new(),
                currency: String::new(),
                support_email: String::new(),
            },
        }
    }
}

/// The currency shape (ticket 12: "currency shape = 3-letter uppercase
/// code"): exactly three characters, all ASCII uppercase. No ISO 4217
/// table — the PoC carries no currency registry (spec §3.3).
pub fn valid_currency_code(code: &str) -> bool {
    code.len() == 3 && code.bytes().all(|b| b.is_ascii_uppercase())
}

/// The form's validation — the localized error list (empty = valid);
/// the caller trims the values. The error order follows the field order
/// (the joined flash reads top to bottom).
pub fn validate(lang: Language, v: &SettingsValues) -> Vec<String> {
    let mut errors = Vec::new();
    if v.store_name.is_empty() {
        errors.push(t(lang, "Store name is required.", "กรุณาระบุชื่อร้าน").to_string());
    }
    if v.business_name.is_empty() {
        errors.push(t(lang, "Business name is required.", "กรุณาระบุชื่อธุรกิจ").to_string());
    }
    if v.currency.is_empty() {
        errors.push(t(lang, "Currency is required.", "กรุณาระบุสกุลเงิน").to_string());
    } else if !valid_currency_code(&v.currency) {
        errors.push(
            t(
                lang,
                "Currency must be a three-letter uppercase code (e.g. THB).",
                "สกุลเงินต้องเป็นตัวอักษรพิมพ์ใหญ่สามตัวอักษร (เช่น THB)",
            )
            .to_string(),
        );
    }
    if v.support_email.is_empty() {
        errors.push(t(lang, "Support email is required.", "กรุณาระบุอีเมลติดต่อ").to_string());
    } else if !valid_email_shape(&v.support_email) {
        errors.push(
            t(
                lang,
                "Support email must be a valid email address.",
                "อีเมลติดต่อต้องเป็นรูปแบบที่ถูกต้อง",
            )
            .to_string(),
        );
    }
    // The tagline is optional (empty allowed) — the `stores.tagline`
    // `varchar(160)` width check (the character count, matching the
    // census pin's `char_length`).
    if v.tagline.chars().count() > 160 {
        errors.push(
            t(
                lang,
                "Tagline must be at most 160 characters.",
                "คำโปรยต้องไม่เกิน 160 ตัวอักษร",
            )
            .to_string(),
        );
    }
    errors
}

/// Save the values to the store's `stores` row (spec §5: the office
/// writes `stores`): the whole-row ORM update; `updated_at` takes the
/// caller's single clock read.
pub fn save(
    db: &mut Database,
    store: &mut Store,
    v: &SettingsValues,
    now: NaiveDateTime,
) -> Result<(), DbException> {
    store.store_name = v.store_name.clone();
    store.tagline = v.tagline.clone();
    store.business_name = v.business_name.clone();
    store.currency = v.currency.clone();
    store.support_email = v.support_email.clone();
    store.updated_at = now;
    store_table().update(db, store)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn values(
        name: &str,
        business: &str,
        currency: &str,
        email: &str,
        tagline: &str,
    ) -> SettingsValues {
        SettingsValues {
            store_name: name.into(),
            business_name: business.into(),
            currency: currency.into(),
            support_email: email.into(),
            tagline: tagline.into(),
        }
    }

    /// The currency shape arms (spec §3.2: three-letter uppercase code):
    /// the length, the case, the non-letter.
    #[test]
    fn the_currency_shape_pins_the_three_uppercase_letter_arms() {
        assert!(valid_currency_code("THB"));
        assert!(valid_currency_code("USD"));
        assert!(!valid_currency_code(""), "empty");
        assert!(!valid_currency_code("TH"), "two letters");
        assert!(!valid_currency_code("THBB"), "four letters");
        assert!(!valid_currency_code("thb"), "lowercase");
        assert!(!valid_currency_code("ThB"), "mixed case");
        assert!(!valid_currency_code("TH1"), "a digit");
        assert!(!valid_currency_code("T H"), "a space");
    }

    /// The validation arms: every field's required error, the currency
    /// shape error, the email shape error, the tagline length error —
    /// and the clean pass.
    #[test]
    fn the_validation_pins_each_field_error_and_the_clean_pass() {
        assert!(
            validate(Language::En, &values("A", "B", "THB", "a@b.co", "")).is_empty(),
            "the tagline is optional (empty allowed)"
        );
        assert!(validate(
            Language::En,
            &values(
                "A",
                "B",
                "THB",
                "a@b.co",
                "Everyday essentials for a well-kept home."
            )
        )
        .is_empty());
        // Every required arm (the en half — the optional tagline's empty
        // carries no error).
        let errs = validate(Language::En, &values("", "", "", "", ""));
        assert_eq!(
            errs,
            vec![
                "Store name is required.",
                "Business name is required.",
                "Currency is required.",
                "Support email is required.",
            ],
            "the field order is the error order: {errs:?}"
        );
        // The shape arms (valid neighbors, one bad field each).
        assert_eq!(
            validate(Language::En, &values("", "B", "THB", "a@b.co", "")),
            vec!["Store name is required."]
        );
        assert_eq!(
            validate(Language::En, &values("A", "", "THB", "a@b.co", "")),
            vec!["Business name is required."]
        );
        assert_eq!(
            validate(Language::En, &values("A", "B", "thb", "a@b.co", "")),
            vec!["Currency must be a three-letter uppercase code (e.g. THB)."]
        );
        assert_eq!(
            validate(Language::En, &values("A", "B", "THB", "not-an-email", "")),
            vec!["Support email must be a valid email address."]
        );
        // The tagline length arms: the column's `varchar(160)` width —
        // 160 chars pass, the 161st fails.
        assert!(
            validate(
                Language::En,
                &values("A", "B", "THB", "a@b.co", &"x".repeat(160))
            )
            .is_empty(),
            "the column-width boundary passes"
        );
        let too_long = "x".repeat(161);
        assert_eq!(
            validate(Language::En, &values("A", "B", "THB", "a@b.co", &too_long)),
            vec!["Tagline must be at most 160 characters."]
        );
        // The th half.
        assert_eq!(
            validate(Language::Th, &values("", "B", "THB", "a@b.co", "")),
            vec!["กรุณาระบุชื่อร้าน"]
        );
        assert_eq!(
            validate(Language::Th, &values("A", "B", "thb", "a@b.co", "")),
            vec!["สกุลเงินต้องเป็นตัวอักษรพิมพ์ใหญ่สามตัวอักษร (เช่น THB)"]
        );
        assert_eq!(
            validate(Language::Th, &values("A", "B", "THB", "a@b.co", &too_long)),
            vec!["คำโปรยต้องไม่เกิน 160 ตัวอักษร"]
        );
    }

    /// The prefill: the store's current values (incl. the tagline), the
    /// empty shapes on the no-store degrade.
    #[test]
    fn the_prefill_reads_the_store_or_degrades_empty() {
        let store = Store {
            id: 1,
            store_name: "Altura Home Goods".into(),
            tagline: "Everyday essentials for a well-kept home.".into(),
            business_name: "Altura Goods Co.".into(),
            currency: "THB".into(),
            support_email: "hello@altura.example.com".into(),
            ..Store::default()
        };
        assert_eq!(
            SettingsValues::of(Some(&store)),
            values(
                "Altura Home Goods",
                "Altura Goods Co.",
                "THB",
                "hello@altura.example.com",
                "Everyday essentials for a well-kept home."
            )
        );
        assert_eq!(SettingsValues::of(None), values("", "", "", "", ""));
    }
}
