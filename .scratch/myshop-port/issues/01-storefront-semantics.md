# 01 — upstream storefront semantics: cart, checkout, order, media, search

Type: research
Status: resolved

## Question

Extract how the upstream storefront implements the in-scope flows, so tickets 09–11
port them faithfully. Answer each sub-question with file:line evidence from
`/home/fg/dev/tonkla/<upstream>` (start at `app/src/main/scala/com/<upstream>/`
and `app/src/test/resources/schema.sql`):

- **(a) Public cart semantics** — structure of a cart line, where it is stored
  (cookie `<upstream>.public-cart.v1` vs server), store scoping, TTL/expiry, quantity
  bounds, how totals are derived (major vs minor).
- **(b) Checkout → order creation** — the `order_number` generation algorithm and
  exact format (`ST-XXXXXXXXXXXX`), `status`/`payment_status`/`delivery_status`
  values set on placement, the `checkout_sessions` lifecycle (provider values,
  `public_token_hash` purpose, `expires_at`), and where prices convert major → minor.
- **(c) Product image resolution** — how `products.image` relates to
  `storefront_media` rows (is `image` a storage_key?), `slot` values in use,
  and which server-side photo machinery (srcset, first-photo preloading) a
  server-rendered port keeps vs drops.
- **(d) Search** — which fields are matched, case/diacritic sensitivity (the
  `source_case_accent_insensitive` collation), scoping to the store, result ordering.
- **(e) Home composition** — what a seeded demo store's home actually renders
  (which StoreBlocks appear and in what order), so the port's home layout
  approximates the source.
- **(f) Order lookup page** — what `/order/{num}` displays, how the order is
  validated/authorized, error states for unknown orders.

Output: a findings document answering (a)–(f) in order; where the source behavior
is ambiguous or S3/Stripe-dependent, say so and give the port-relevant default.

## Answer

Digest of the key answers (all evidence at `app/src/...` and
`web/store-look/...` paths relative to the upstream tree):

- **(a)** The storefront cart is browser **localStorage**, key
  `<upstream>-store-cart:<slug>` (slug = store scoping), lines `{id, qty}`
  (qty 1–99, capped by stock), **no TTL**; totals are client-side
  `Σ qty·price_minor` in integer minor units. `<upstream>.public-cart.v1` is only
  a SHA-256 scope input in vestigial server code, not a cookie.
- **(b)** Order number = `"ST-" + 6 random bytes as 12 uppercase hex`
  (randomHex(6).toUpperCase), enforced everywhere as `ST-[0-9A-F]{12}`;
  placed orders start `status='pending'`, `payment_status='unpaid'`,
  `delivery_status='pending'`; `checkout_sessions` is legacy in the current
  source (DDL: provider default `'stripe'`, status `'created'`, unique
  `public_token_hash`/`order_id`, `expires_at` = now+1h per the Stripe call);
  major→minor conversion happens once, at storefront-payload build time, and
  is re-verified at placement (409 `cart_changed` on any drift). Shopper-
  facing display numbers are a separate per-store sequence (`#1001`, …).
- **(c)** `products.image` holds `storefront-media:<media row id>` of the
  primary photo (not the storage_key, which is a separate random 64-hex S3
  key); slots in use: `product`, `logo`, `cover`, `blog`. Served at
  `/sites/<slug>/media/p/<product>/<media>[/w240|w480|w800]` (webp resize,
  never upscaled). Port keeps single-image resolution via the media row;
  drops w*-variants/srcset/hero-preload.
- **(d)** No server-side search: the whole store product list ships in the
  page payload and themes filter in memory (case-insensitive substring over
  name+description+tags for Standard themes). The
  `source_case_accent_insensitive` ICU collation (level 1, case+accent
  insensitive) applies to *equality* lookups (slug, order_number), not search.
- **(e)** Seeded Standard-theme home = hero banner (store name/intro, hero
  photo falls back to the first product photo) + featured products grid
  (first 8, photo-first); StoreBlocks starter sections are seeded for new
  stores but are JS-engine content the spec drops.
- **(f)** `/order/{num}` validates `ST-[0-9A-F]{12}`, looks up by
  store+number only (unguessable key = the whole authorization), 404 "Order
  not found." for unknown; the page shows display number, status/payment
  pills, total, delivery and contact; pending orders poll for payment (drop
  → static "payment pending" banner).

Full findings: `.scratch/myshop-port/research/01-storefront-semantics.md`
