# 06 — MyShop data model: the eight table descriptors (core/models/shop)

Type: task
Status: open
Blocked by: 05

## Question

Implement `models/shop` in `crates/core` per spec §5: the faithful minimal port of
the eight vendiac tables (`stores`, `products`, `store_products`,
`storefront_media`, `orders`, `order_items`, `checkout_sessions`,
`theme_settings`) as the common ORM's table descriptors + domain types,
re-typed for MySQL (sequences → `AUTO_INCREMENT`, `numeric(20,0)` → `BIGINT`,
`DECIMAL(15,2)` for `products.price`, `DATETIME` timestamps; unique constraints
kept). Vendoriac source of record:
`/home/fg/dev/tonkla/vendiac-website/app/src/test/resources/schema.sql`.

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
