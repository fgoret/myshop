# 01 — upstream storefront semantics: cart, checkout, order, media, search

Type: research
Status: open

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
