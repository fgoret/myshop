# 16 — Store tagline: the `stores.tagline` column + the census copy

Type: task
Status: resolved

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

## Answer

**Schema + model** (`crates/core/src/models/shop/store.rs`, spec §5): a new
`tagline varchar(160) not null default ''` display column on `stores`, placed
**right after `store_name`** (grouping the store's display fields). It is
port-added — the source `external_stores` DDL has no such column — so the
module doc and a retyping note call out the port-addition rather than
presenting `tagline` as a kept source column. `Store` gains
`pub tagline: String` (`Default` → `String::new()`); `store_table()` gains a
`StringField` (`.varchar(true)`, `.default(Some(""))`) + the `TAGLINE` column
const; the `Model` impl has the `TAGLINE` `get_field` / `set_field` arms.

**Pins updated** (crates/core, `store.rs`): the DDL byte-pin gains the
`tagline varchar(160) not null default '',` line after `store_name`; the
column-count pin moves `13 → 14` with `"tagline"` inserted after `"store_name"`
in the name vec, the index-based downcasts re-indexed (setup_completed
`9 → 10`, published_at `10 → 11`, created_at `11 → 12`), and a new `fs[3]`
`TAGLINE` `StringField` downcast added; `get_set_field_round_trips_every_column`
and `defaults_match_the_source_ddl` cover the `tagline` column.

**Census** (`crates/mock/src/mock_myshop.rs`, spec §6): the five demo stores'
landing-directory taglines are seeded into `stores.tagline` via
`Store { tagline: spec.tagline.into(), … }` in `create_stores`. The product
descriptions' flavor copy previously lived in `StoreSpec.tagline`; it is split
into its own `StoreSpec.description_flavor` field so the seeded `tagline` is
the `stores` column value, not the description text — the product
descriptions stay byte-identical (the office edit-prefill harness pin
`"Table Lamp. Hand-finished home goods … A customer favorite."` in
`cgi_harness.rs` is untouched).

Seeded taglines (store → `stores.tagline`):
- `altura` (Altura Home Goods) → "Everyday essentials for a well-kept home."
- `sundial` (Sundial Coffee Roasters) → "Small-batch roasts, ground and shipped fresh."
- `pepita` (Pepita Paper & Print) → "Stationery, paper, and print for the curious."
- `hedgerow` (Hedgerow Garden Supply) → "Tools, soil, and plants for growing things."
- `kinema` (Kinema Cinema Kitsch) → "Retro film gear and pop-culture collectibles."

**Census invariants pin**: the static-spec test
(`the_census_specs_are_consistent`) asserts each store's seeded `tagline`
(exact value, non-empty, `chars().count() ≤ 160`); the live census test
(`generate_seeds_the_spec_6_census`) adds a `stores.tagline`
non-empty / `char_length ≤ 160` invariant + the exact per-store taglines in
seed order, and the determinism `snapshot` now includes the `tagline` column
in its `stores` column list (char-count matches MySQL `varchar(160)`
character semantics).

**Out of scope** (ticket 17): the landing store directory and the office
settings tagline field — not implemented here; ticket 17 reads `Store.tagline`
for the directory rows.

**Gates** (all green): `cargo fmt --all -- --check`;
`cargo clippy --all-targets -- -D warnings`; `cargo test --workspace`
(core 63 unit + 1 live round-trip; mock 2 unit + 3 live census; common
550 + 2; app 135 + 43 + 1 + 10; doctests 1). The `cargo fmt` run also picked up
two pre-existing unformatted hunks from the prior NULL-coverage commit
(`crates/common/src/database/field.rs`,
`crates/core/tests/shop_database_integration.rs`) — formatting-only, no
behaviour change.
