# 16 — Store tagline: the `stores.tagline` column + the census copy

Type: task
Status: open

## Question

Add a `tagline` display column to `stores` and seed it in the census — the
foundation for the landing store directory (ticket 17).

**Schema + model (`crates/core`, spec §5)**
- `stores.tagline varchar(160) not null default ''`, placed right after
  `store_name` (grouping the store's display fields).
- The `Store` struct gains `tagline: String`; `Default` sets `String::new()`.
- `store_table()`: a new `StringField` (`.varchar(true)`, `.default(Some(""))`)
  + the `TAGLINE` column const.
- The `Model` impl: `get_field` / `set_field` for `TAGLINE`.
- Byte-pin the updated `stores` DDL; the column-count pin moves `13 → 14`.

**Census (`crates/mock`, spec §6)**
- Seed the five demo stores' taglines:
  - `altura` (Altura Home Goods) → "Everyday essentials for a well-kept home."
  - `sundial` (Sundial Coffee Roasters) → "Small-batch roasts, ground and shipped fresh."
  - `pepita` (Pepita Paper & Print) → "Stationery, paper, and print for the curious."
  - `hedgerow` (Hedgerow Garden Supply) → "Tools, soil, and plants for growing things."
  - `kinema` (Kinema Cinema Kitsch) → "Retro film gear and pop-culture collectibles."
- The census invariants pin gains the taglines (seeded, non-empty, ≤ 160 chars).

Gates green: `cargo fmt --all -- --check`, `cargo clippy --all-targets -- -D
warnings`, `cargo test --workspace`.
