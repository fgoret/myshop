# 07 — MockMyshop: the demo census (ADR-0011 single source of test data)

Type: task
Status: resolved
Blocked by: 06

## Question

Implement `MockMyshop::generate(&mut db)` in `crates/mock` per spec §6, following
the spider7 mock pattern (`/home/fg/dev/spider7/crates/mock/` — production guard →
`drop_all_tables` → DDL → census):

- 5 stores, slug = theme key (`altura`, `sundial`, `pepita`, `hedgerow`,
  `kinema`), demo store names, mixed `THB`/`USD` currencies,
  `status = 'published'`; each store with a `theme_settings` row pinning its own
  theme key
- ~24 products per store: deterministic names/descriptions/price ranges
  (English copy, store-appropriate flavor), each with one `storefront_media` row
  whose image bytes are generated PNGs via the `image` crate (deterministic
  per-product palette/gradient, 640×480, `mime_type = image/png`,
  `sha256`/`width`/`height`/`byte_size` filled, `slot = 'product'`,
  `products.image` = the `storage_key`)
- 5 seeded orders with items across the stores (varied
  `order_number`s in the `ST-XXXXXXXXXXXX` shape per ticket 01's findings,
  `payment_status` pending/paid mix) so order lookup is demoable
- re-running `generate()` is idempotent (drop + recreate); a live-DB test asserts
  the census (counts, determinism of image bytes across runs) with graceful skip
  when the socket is down

Gates green: fmt / clippy / test.

## Answer

**Census** (seeded on any open non-production schema; `test-myshop` left
seeded after the tests as the live-test pre-state for tickets 09–13):

- **5 stores** — `slug` = theme key, seed order `altura` (THB, home goods) →
  `sundial` (THB, coffee roasters) → `pepita` (USD, paper & print) →
  `hedgerow` (USD, garden supply) → `kinema` (THB, cinema kitsch); all
  `status = 'published'`, mixed THB×3 / USD×2; the first seeded store
  (`altura`) is the default store (spec §3.1). Each has a `theme_settings`
  row pinning its own key (`settings_json` / `sections_json` seeded `{}`,
  spec §5).
- **120 products** (24/store), deterministic English names + tagline/tail
  descriptions; prices are clean two-decimal majors: THB stores
  `15.00 + j*1.20` (15.00–42.48), USD stores `8.99 + j*3.37` (8.99–87.69) —
  exact ×100 minors, no rounding (the `price` conversions). Each product
  has one `store_products` listing (visible, sorted, slugged) and one
  `product`-slot `storefront_media` row.
- **Images** — no blob column: the media row carries `storage_key`
  (`media/<slug>/product-NN.png`) + `sha256` / `byte_size` / `width` /
  `height` pins; the bytes are re-derived on demand from the
  `storage_key` by `mock::image::product_image_bytes`
  (`crates/mock/src/image.rs`: FNV-1a → splitmix64 picks accent RGB +
  disc position/radius; diagonal two-stop gradient + off-white disc; the
  `image` crate's PNG encoder is byte-identical for identical pixels).
  `sha256_hex` is self-contained (spec §4.1's stack has no `sha2`),
  NIST-vector-pinned including the multi-block million-`a` case.
  **Tickets 09 (`c=media` route) and 13 (office product create) share this
  generator** — the stored pins stay authoritative.
- **5 orders** — numbers `ST-` + 12 uppercase hex (the exact source format,
  spec §6); one per store, two items each; `payment_status` 3-unpaid /
  2-paid, `paid_at` on the paid ones; order 4 also `fulfilled`; **`status`
  stays `'pending'` on all** — the source `external_orders.status`
  vocabulary is `pending` / `cancelled` only, payment flips
  `payment_status` alone (spec §9.12, verified against the source). Amounts
  are minors consistent with the catalog: item `unit_price_minor` = the
  product's major price ×100 (exact), `line_total_minor` = unit × qty,
  order `subtotal_minor` / `total_minor` = Σ lines; `product_name` /
  `billing_type` snapshots denormalized from the catalog.
- **5 `checkout_sessions`** — one per order (the schema's `order_id`
  UNIQUE), `provider = 'manual'` (spec §5 re-key), `status = 'created'`,
  `expires_at` = +1h (the source's expiry), unique 64-hex
  `public_token_hash`.

**Determinism / idempotence** — `generate` = production guard →
`drop_all_tables` → `create_all_tables` → census in one transaction; the
drop + recreate resets auto-increment ids, so the census is byte-identical
across runs. No `Utc::now()` anywhere — fixed `NaiveDateTime` literals
(2026-11-15 stores, 2026-11-16 catalog, 2026-11-20 orders +k h).

**Acceptance** — `crates/mock/tests/census_integration.rs` on live MySQL
(graceful skip when the socket is down): asserts all counts above, the
slug = theme-key seed order, published/mixed-currency stores, theme rows
pinning own keys, every media row a 640×480 PNG with a 64-hex sha pin,
`products.image` = `storefront-media:<media row id>` (spec §5 note — the
question's `storage_key` line is stale) resolving to the listing's store,
the re-derived bytes matching the stored `sha256` / `byte_size` for all
120 media rows, the ST- shape + currency-follows-store +
amounts-consistent order invariants, one manual session per order with
unique token hashes — and runs `generate` twice, comparing id-keyed
snapshots of all eight tables (identical). A third test proves three
consecutive runs are identical. The production-guard test lives in the
integration file against the flagged test schema (the spider7 mock
convention — `mock_bank_integration.rs`).

**Gates** (all green): `cargo fmt --all -- --check`;
`cargo clippy --all-targets -- -D warnings`; `cargo test --workspace`
(app 87+9+1+6, common 545+2, core 57+1, mock 6 unit + 3 live
(~81 s census), doctests 1).
