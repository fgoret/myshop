# 07 — MockMyshop: the demo census (ADR-0011 single source of test data)

Type: task
Status: open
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
