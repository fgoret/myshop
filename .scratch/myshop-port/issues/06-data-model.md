# 06 — MyShop data model: the eight table descriptors (core/models/shop)

Type: task
Status: resolved
Blocked by: 05

## Question

Implement `models/shop` in `crates/core` per spec §5: the faithful minimal port of
the eight upstream tables (`stores`, `products`, `store_products`,
`storefront_media`, `orders`, `order_items`, `checkout_sessions`,
`theme_settings`) as the common ORM's table descriptors + domain types,
re-typed for MySQL (sequences → `AUTO_INCREMENT`, `numeric(20,0)` → `BIGINT`,
`DECIMAL(15,2)` for `products.price`, `DATETIME` timestamps; unique constraints
kept). Vendoriac source of record:
`/home/fg/dev/tonkla/<upstream>/app/src/test/resources/schema.sql`.

- drop exactly the out-of-scope reference columns spec §5 flags
  (`owner_user_id`, `seller_id`, `customer_id`, `stripe_payment_intent_id`,
  `provider_session_id`, `provider_payment_id`); keep everything else including
  the unused `settings_json`/`sections_json`
- price-unit split: `products.price` major (`DECIMAL(15,2)`) vs order amounts
  minor — include the major↔minor conversion helper used at checkout, with a
  unit test pinning the conversion
- `products.image` carries the media `storage_key` (one media row per product,
  `slot = 'product'`)
- DDL pin unit tests (the generated `CREATE TABLE` statements), and a live-DB
  test that `create_all_tables` / `drop_all_tables` round-trips on `test-myshop`
  (graceful skip when the socket is down)

Gates green: fmt / clippy / test.

## Answer

All eight spec §5 tables land as `crates/core/src/models/shop/*` — one module
per table (descriptor `*_table()` + domain type + byte-for-byte DDL pin +
field-set pin + get/set round-trip), plus `price.rs`, `shop_database.rs`, and
`bigint_field.rs`.

Per table (spec §5 keep/drop authority; DDL source of record
`tonkla/<upstream>/…/schema.sql`):
- **`stores`**: 13 cols; `owner_user_id` dropped; `store_slug` UNIQUE kept; source
  defaults (`'basic'`, `'USD'`, `'draft'`, `'not_started'`, `setup_completed=false`).
- **`products`**: 10 cols; `seller_id` dropped; `price DECIMAL(15,2)` major units;
  nullable `varchar` cols as `OptStringField`; `description` as `TextField`.
- **`store_products`**: 10 cols; the two source composite uniques
  (`UNIQUE(store_id, product_id)`, `UNIQUE(store_id, external_slug)`) can't be
  expressed by the ORM's single-column index fragments, so the DDL carries plain
  `index`es and `StoreProduct::validate` enforces both composites via
  `has_duplicates` (the spider7 bank `validate` pattern); `external_slug` nullable.
- **`storefront_media`**: 14 cols; `storage_key` UNIQUE kept; `slot` carries the
  `'product'` value (`SLOT_PRODUCT` const).
- **`orders`**: 14 cols; `customer_id` + `stripe_payment_intent_id` (and its
  unique) dropped; `order_number` UNIQUE kept; minor-unit `subtotal_minor` /
  `total_minor`; fresh statuses `pending`/`unpaid`/`pending` (spec §9.12, source
  defaults); `Order::find_by_number` lookup helper; `ORDER_NUMBER_PREFIX = "ST-"`.
- **`order_items`**: 10 cols; denormalized item snapshot (`product_name` /
  `billing_type 'one-time'` / `quantity 1` / `delivery_file_key`);
  `unit_price_minor` / `line_total_minor` minor units.
- **`checkout_sessions`**: 9 cols; `provider_session_id` / `provider_payment_id`
  (and their composites) dropped; kept uniques: `order_id`,
  `public_token_hash`; `provider` re-keyed source `'stripe'` → spec `'manual'`
  (spec §3.3, no payment provider in the PoC); `status` source default `'created'`.
- **`theme_settings`**: 8 cols; `store_id` UNIQUE kept; `theme_key` default
  re-keyed source `'<upstream>-default'` → `'default'` (zero source-app brand strings;
  tickets 08/12 resolve keys against the ported theme catalog);
  `settings_json` / `sections_json` kept (ported-but-unused, spec §5 note) as
  `TextField` (source-nullable text → non-null text, `NULL` reads `""`);
  `ThemeSettings::find_by_store` lookup helper (the ticket-08 theme seam).

Typing (spec §5 authoritative; resolution notes):
- `numeric(20,0)` / source `bigint` → `BIGINT` via a new `BigIntField`
  (`models/shop/bigint_field.rs`): emits `bigint … [primary key]
  auto_increment` DDL on the ORM's single `Value::Int` (`i32`) value pipeline —
  the framework's own `decode_row` classifies a live `bigint` column onto that
  same pipeline, so this is DDL-faithful without a new value type. Affected:
  all `id`s except `products.id`, all `store_id`/`order_id`, the order/line
  minor amounts, `sort_order`, `quantity`, `byte_size`/`width`/`height`.
- Source plain `integer` stays `INT` (stock `IntField`) where the spec's typing
  table has no `integer → …` rule: `products.id` (its sequence is `bigint`, but
  the column is `integer`; "sequences → AUTO_INCREMENT" drops the sequence
  type), `store_products.product_id`, `order_items.product_id` (nullable in the
  source; no `OptIntField` in the ORM → `default 0` + the `0`-sentinel,
  documented).
- `timestamp` → `DATETIME` (`DateTimeField` / `OptDateTimeField`);
  sequences → `AUTO_INCREMENT`; unique constraints kept (single-column) or
  app-level (composites, above).

`products.image` decision: the ticket body says "carries the media
`storage_key`" but spec §5 (the authority) pins the source semantics from
research 01 — `products.image` carries `storefront-media:<media row id>`
(**not** the storage_key; one media row per product, `slot='product'`). Followed
the spec; the seam is `product::IMAGE_MEDIA_PREFIX` + `image_reference(media_id)`
+ `image_reference_id(image)` (ticket 09 resolves the id against
`storefront_media`, ticket 13 writes the reference).

Price conversion helper (`price.rs`, ported from upstream `PublicCart.price`,
`app/src/main/scala/com/<upstream>/PublicCart.scala:21`): `major_to_minor(Decimal)
-> Option<i64>` is the exact ×100 shift with **no rounding** — rejects
>2 fractional digits (the source `longValueExact()` `ArithmeticException` arm),
negatives, and values above the source ceiling `MAX_MINOR =
9_007_199_254_740_991` (`Number.MAX_SAFE_INTEGER`); `minor_to_major(i64) ->
Decimal` is the inverse. Pinned by unit tests on hand-computed literals
(`19.99 → 1999`, `0.005 → None`, `90071992547409.91 → MAX_MINOR`,
`90071992547409.92 → None`, …). Note (documented in `price.rs`): the helper
returns `i64` (source `Long`) while the ORM int pipeline carries `i32` — the
checkout write path (ticket 10) keeps totals inside the `i32` range.

Registry: `ShopDatabase` mirrors spider7's `BankDatabase` shape — the spec §4.3
single site (`"myshop"` → db `myshop`, `production: true`) + the eight model
tables in spec §5 order; no views, no ignored tables.

Acceptance outcomes (all ran, not skipped — the local MySQL socket was up):
- `cargo fmt --all -- --check` — clean
- `cargo clippy --all-targets -- -D warnings` — clean
- `cargo test --workspace` — green: 57 core unit tests (byte-for-byte DDL pins
  for all eight tables + field-set/downcast pins + get/set round-trips + the
  conversion pins + registry pins) and the live-DB
  `create_all_tables → (verify the eight-table set + save/find smoke on real
  rows: DECIMAL price, image reference, DDL-defaults survival, auto-increment
  write-back) → drop_all_tables → empty schema` round-trip on `test-myshop`
  (`crates/core/tests/shop_database_integration.rs`; graceful skip when the
  socket is down; serialised via the in-process lock; `test-myshop` verified
  empty afterwards).
