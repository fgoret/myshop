//! The office theme picker — the available store themes + the
//! `theme_settings` upsert (myshop-port ticket 12, spec §3.2 / §4.6).
//!
//! **The catalog**: the six keys `myshop.css` carries store-palette
//! blocks for — the five ported Standard keys + the `default`
//! house palette (spec §4.6; the office's own light/dark is a separate
//! browser-local mechanism and never enters this catalog). Each swatch
//! tile previews its theme by scoping the block's own CSS variables to
//! the tile (the `.theme-swatch[data-theme="…"]` selector arm on the
//! token blocks — the map's "theme-picker swatch rendering" note,
//! decided in this ticket: CSS-variable swatches, single source of
//! truth, no per-theme value duplication).
//!
//! **Selection**: the POST's `theme` param is the picked key; an
//! unknown key flashes, nothing is written. A valid key upserts the
//! resolved store's single `theme_settings` row (the DDL's
//! `UNIQUE(store_id)` — one row per store): the update when the row
//! stands, the create when it doesn't (a never-picked store renders
//! the `default` fallback, spec §4.6). The storefront resolves its
//! `data-theme` from this table fresh per request — the pick is
//! visible to the storefront on its next render (no cache).

use std::collections::HashSet;

use chrono::NaiveDateTime;
use common::database::connection::Database;
use common::framework::language::Language;
use common::misc::DbException;
use core::models::shop::theme_settings::{theme_settings_table, ThemeSettings};

use crate::framework::i18n::t;

/// One picker catalog entry: the `theme_settings` key + the display
/// label (the en/th pair, spec §4.5 — the five Standard names are
/// proper nouns, shared between the halves; `default` localizes).
pub struct Theme {
    pub key: &'static str,
    pub en: &'static str,
    pub th: &'static str,
}

/// The six available store themes, picker order: the `default` house
/// palette first, then the five Standard keys in census seed order.
pub const THEMES: &[Theme] = &[
    Theme {
        key: "default",
        en: "Default",
        th: "ค่าเริ่มต้น",
    },
    Theme {
        key: "altura",
        en: "Altura",
        th: "Altura",
    },
    Theme {
        key: "sundial",
        en: "Sundial",
        th: "Sundial",
    },
    Theme {
        key: "pepita",
        en: "Pepita",
        th: "Pepita",
    },
    Theme {
        key: "hedgerow",
        en: "Hedgerow",
        th: "Hedgerow",
    },
    Theme {
        key: "kinema",
        en: "Kinema",
        th: "Kinema",
    },
];

/// Catalog membership (the POST `theme` param's validation).
pub fn is_available(key: &str) -> bool {
    THEMES.iter().any(|t| t.key == key)
}

/// The label of a catalog key (`default` for a key outside the
/// catalog — the picker only offers the catalog's keys, so this is the
/// flash-copy seam for a picked key).
pub fn label(key: &str, lang: Language) -> &'static str {
    THEMES
        .iter()
        .find(|t| t.key == key)
        .map(|theme| t(lang, theme.en, theme.th))
        .unwrap_or_else(|| t(lang, "Default", "ค่าเริ่มต้น"))
}

/// Upsert the store's theme row (spec §5's `UNIQUE(store_id)`): the
/// update when the row stands, the create when it doesn't; `created_at`
/// / `updated_at` take the caller's single clock read.
pub fn upsert(
    db: &mut Database,
    store_id: i32,
    key: &str,
    now: NaiveDateTime,
) -> Result<(), DbException> {
    match ThemeSettings::find_by_store(db, store_id, &HashSet::new())? {
        Some(mut ts) => {
            ts.theme_key = key.to_string();
            ts.updated_at = now;
            theme_settings_table().update(db, &mut ts)
        }
        None => {
            let mut ts = ThemeSettings {
                store_id,
                theme_key: key.to_string(),
                created_at: now,
                updated_at: now,
                ..ThemeSettings::default()
            };
            theme_settings_table().create(db, &mut ts)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The catalog is exactly the six keys `myshop.css` carries
    /// store-palette blocks for (the five Standard keys + `default` —
    /// spec §4.6), in picker order.
    #[test]
    fn the_catalog_pins_the_six_store_theme_keys() {
        assert_eq!(
            THEMES.iter().map(|t| t.key).collect::<Vec<_>>(),
            vec!["default", "altura", "sundial", "pepita", "hedgerow", "kinema"]
        );
        assert!(THEMES.iter().all(|t| is_available(t.key)));
        assert!(
            !is_available("dark"),
            "the office dark key is not a store theme"
        );
        assert!(
            !is_available("source-default"),
            "the re-keyed source default is gone"
        );
        assert!(!is_available(""));
    }

    /// The labels: the localized `default`, the shared proper nouns;
    /// the out-of-catalog seam answers the `default` label.
    #[test]
    fn the_labels_localize_the_default_key_and_share_the_proper_nouns() {
        assert_eq!(label("default", Language::En), "Default");
        assert_eq!(label("default", Language::Th), "ค่าเริ่มต้น");
        assert_eq!(label("kinema", Language::Th), "Kinema");
        assert_eq!(label("nosuch", Language::En), "Default");
    }
}
