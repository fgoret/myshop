# 01 — Upstream storefront semantics: cart, checkout, order, media, search

**Status**: resolved. Read-only research against `/home/fg/dev/tonkla/<upstream>`
(Scala/Postgres source; DDL source of record `app/src/test/resources/schema.sql`).
All paths below are relative to that tree. Answers the ticket's sub-questions
(a)–(f); port-relevant defaults are given where the source is ambiguous or
Stripe/S3-dependent.

## (a) Public cart semantics

- **Storage: browser `localStorage`, not a cookie and not the server.** Every
  storefront renderer uses `const cartKey='<upstream>-store-cart:'+slug`
  (`web/store-look/base-store.mjs:27`, `web/themes/engine/atelier/core.mjs:13`,
  `web/themes/engine/theme-store.mjs:56`, `web/store-look/checkout.mjs:25`;
  theme-preview stores use `'<upstream>-store-cart:preview:'+key`,
  `core.mjs:249`). The store slug in the key **is the store scoping**; switching
  store = different key.
- The ticket's hypothesis of a cookie `<upstream>.public-cart.v1` is only half
  right: the string `<upstream>.public-cart.v1` exists once, as the SHA-256 input of
  `PublicCart.scope(owner,store)` (`app/src/main/scala/com/<upstream>/PublicCart.scala:22`)
  — an *owner-scoped* quote scope for a server-side cart-quote helper, not a
  browser cookie. `PublicCart` is otherwise vestigial in the current source;
  only `PublicCart.price` is called, from `StoreLook.scala:161`
  (`app/src/main/scala/com/<upstream>/StoreLook.scala`).
- **Line structure**: `{id, qty}` where `id` is a product id
  (`^[1-9][0-9]{0,19}$`) and `qty` is an integer `>0` and `<100`
  (`web/store-look/variants.mjs:4-7`, `cleanLines`). Atelier themes additionally
  carry `{opt, v}` for product options/variants, with the option label capped at
  120 chars (`core.mjs:68`); variant ids match `^[a-z0-9]{6,16}$`
  (`variants.mjs:5`). Dedup key: product id (plus option label / variant) —
  "a product may appear only once" enforced server-side too (see (b)).
- **No TTL/expiry.** `localStorage` persists until the shopper clears storage or
  completes an order: on a successful order the cart is wiped
  (`writeCart([])` unless the payment state is failed — `base-store.mjs:214`
  `applyOrder`).
- **Quantity bounds**: add caps at `min(99, stock)` when stock is tracked, else 99
  (`base-store.mjs:41-53` `addToCart`; `core.mjs` `add()` `cap=min(99,src.stock)`);
  qty steppers clamp to the same bound; `qty=0` removes the line.
- **Totals (major vs minor)**: the server exposes each product's
  `price_minor` (integer minor units) in the storefront payload — converted from
  `products.price` `DECIMAL(15,2)` *major* units by `PublicCart.price`
  = `new BigDecimal(value).movePointRight(2).longValueExact()`, valid for
  `0 ≤ x ≤ 9007199254740991` (`PublicCart.scala:23`, used at `StoreLook.scala:161`,
  payload field `price_minor` at `StoreLook.scala:396`). The client computes the
  subtotal as `Σ qty*price_minor` in minor units
  (`base-store.mjs:154`, atelier `total()` `core.mjs` lines() area). The server
  recomputes the subtotal from **server re-derived** line prices at placement and
  trusts nothing the client sent (see (b)).

**Port-relevant default**: the cart lives in the OnDisk session, one cart per
store (lines `product_id` + `qty`), no TTL, qty 1–99, totals in minor units
derived from `products.price` major at read time.

## (b) Checkout → order creation

- **Endpoint**: `POST /sites/{slug}/api/orders` with an `Idempotency-Key`
  header; the storefront JS generates `st_<32 hex>` per distinct cart signature
  (`base-store.mjs:187-197`, `core.mjs placeOrder`). Server side:
  `StoreLookRoutes.scala:406` → `StoreLook.placeOrder`
  (`StoreLook.scala:529`). Idempotency is persisted in `<upstream>_business.commands`
  keyed by `(owner, scope="store-order:<sid>", command_key)` with a request
  fingerprint; a replay with a different cart → 409 `idempotency_conflict`
  (`StoreLook.scala:583-590`, `715-718`).
- **Input validation of lines**: 1–50 lines; each line has exactly
  `product_id` (id regex), `quantity` integer **1..99**, `price_minor` integer
  **0..9007199254740991**, optional `variant_id`
  (`StoreLook.scala:557-563`); duplicates on `(product_id, variant)` → 422
  `invalid_cart` (`StoreLook.scala:564`).
- **Order number**: `val number="ST-"+ImageUpload.randomHex(6).toUpperCase`
  (`StoreLook.scala:633`). `randomHex(n)` = `n` random bytes, two lowercase hex
  chars each (`ImageUpload.scala:13`), so the format is `ST-` + **12 uppercase
  hex chars**, i.e. `ST-[0-9A-F]{12}` — the same regex enforced by the routes
  (`StoreLookRoutes.scala:19` store-page pattern; `:323` `cancelled=` param),
  `orderStatus` (`StoreLook.scala:852`), and the client router
  (`base-store.mjs:57`). Not sequential; unguessable; globally unique by
  `UNIQUE(order_number)` (`schema.sql` `external_orders__uq_external_order_number`).
- **Statuses on placement**: `INSERT INTO external_orders(... status,
  payment_status, delivery_status ...) VALUES(..., 'pending','unpaid','pending',
  ...)` (`StoreLook.scala:634-635`); DDL defaults are the same
  (`schema.sql`: `status` default `'pending'`, `payment_status` default `'unpaid'`,
  `delivery_status` default `'pending'`). When an order is paid instantly
  (gift card covers the total), it is flipped to `payment_status='paid'` with
  `paid_at` in the same transaction (`StoreLook.scala:~688`). Stripe outcomes
  later move it to `'paid'` (with `paid_at`,
  `stripe_payment_intent_id`) or `'cancelled'`
  (`SellerPayments.settle`, `app/src/main/scala/com/<upstream>/SellerPayments.scala`
  settle block). `order_items` are inserted with `billing_type='one-time'`,
  `unit_price_minor`, `line_total_minor = unit*qty`
  (`StoreLook.scala:~700-706`); amounts are `DECIMAL(20,0)`-style minor units,
  all `≥ 0` and `subtotal_minor`/`total_minor` capped at 9007199254740991
  (`StoreLook.scala:594`, `:615`).
- **Re-validation of prices (major → minor point)**: the client's
  `price_minor` per line is re-derived server-side from the locked product row:
  `price(r).get != p` → 409 `cart_changed`
  (`StoreLook.scala:592-594`, where `price(r)` = `PublicCart.price` on the
  major-unit `products.price`). This is the only conversion site:
  **products carry major (`DECIMAL(15,2)`); orders carry minor** — the same
  split the myshop spec keeps.
- **Gatekeeping**: store must be loadable by slug (`store_slug=? AND
  status<>'archived'`, `StoreLook.scala:355`); `ordersReady()` requires the
  runtime role to have INSERT on `external_orders`/`external_order_items`
  (503 `ordering_unavailable`, `StoreLook.scala:505-508`); currency must be
  unchanged since the quote (409 `cart_changed`); stock decremented under `FOR
  UPDATE` locks (`changeStock`, `StoreLook.scala:~490`). Rate limit: fewer than
  60 `ST-%` orders in the last minute per store, else 429 `rate_limited`
  (`StoreLook.scala:628-631`, with `order_number COLLATE "C"`).
- **Shopper-facing display number**: separate from the ST- key.
  `StoreGeneral.assignNumber` (`app/src/main/scala/com/<upstream>/StoreGeneral.scala:173-176`)
  computes `seq = COALESCE(max(seq),1000)+1` in `public.store_order_numbers` and
  renders `prefix+seq+suffix` via `orderPreview`
  (`StoreGeneral.scala:58`); defaults are `"#"` prefix / `""` suffix → `#1001`,
  `#1002`, … (`StoreGeneral.scala:66`). The ST- reference stays the private
  link key; the UI shows the `#…` number when available
  (`StoreLook.scala:735`, comment at `:734`; `base-store.mjs:210` `shownNumber`).
- **`checkout_sessions` lifecycle** (`schema.sql` `external_checkout_sessions`):
  `provider` default `'stripe'` (varchar(24)); `status` default `'created'`
  (varchar(24)); `public_token_hash` varchar(64) NOT NULL, `UNIQUE` — a hashed
  public reference token so the session is addressable without exposing the
  provider session id; `order_id` UNIQUE (one session per order); `expires_at`
  NOT NULL; `provider_session_id`/`provider_payment_id` UNIQUE pairs. In the
  current main source the table is **legacy/vestigial** — it is only counted
  (`BusinessCatalog.scala:296`, `SellerPayments.scala:527`); live session state
  is read back from the connected Stripe account. The Stripe Checkout session
  is created with `expires_at = now + 3600 s` (1 hour) and success/cancel URLs
  `/sites/{slug}/order/{number}?session={CHECKOUT_SESSION_ID}` and
  `/sites/{slug}/checkout?cancelled={number}`
  (`SellerPayments.scala` `checkout(...)` block, ~lines 552-562).

**Port-relevant default** (spec: no real payment, `provider='manual'`): insert
one `checkout_sessions` row per placed order with `provider='manual'`,
`status='created'`, `public_token_hash` = SHA-256 of a random 24-byte hex token
(hash-only, mirrors the DDL's 64-char unique column), `expires_at = placed_at +
1 hour`. Orders land `status='pending'`, `payment_status` as the spec says
(`'pending'` — note the source uses `'unpaid'` for the fresh state; the spec's
choice is a deliberate simplification, see spec §5/§3.3), `delivery_status='pending'`.

## (c) Product image resolution

- **`products.image` is NOT a storage_key.** It holds
  `"storefront-media:<external_storefront_media.id>"` — the numeric media row
  **id** of the primary photo
  (`BusinessCatalog.scala:257` `UPDATE products SET image=?` with
  `"storefront-media:"+mid`; same at `:163`, `:268`, `:279`; parsed back at
  `StoreLook.scala:170-173` `imageIds` and `ExternalCatalog.scala:176`).
  A gallery of up to 8 more ids lives in product metadata
  (`gallery_asset_ids`; `imageIds` = primary + gallery, `take(8)`,
  `StoreLook.scala:171-173`; "gallery_full" cap 8, `BusinessCatalog.scala:234`).
  The **storage_key** is a separate random value: `ImageUpload.randomHex(32)`
  (64 hex chars) used as the S3 object key
  `storefront_media/<store_id>/<storage_key>.<ext>`
  (`BusinessCatalog.scala:243`, `StoreLook.scala:949`).
- **Slots in use**: `'product'` (product photos, `BusinessCatalog.scala:254`),
  `'blog'` (`StoreBlog.scala:241`), `'logo'` / `'cover'` (store branding,
  `StoreLook.scala:954-955`, kind validated at `StoreLook.scala:60`).
- **Delivery URL shape**: `/sites/<slug>/media/p/<productId>/<mediaId>[/w240|w480|w800]`
  (`StoreLookRoutes.scala:389-392` route → `StoreLook.publicImage`
  `StoreLook.scala:426-456`). Authorization: the media id must be one of the
  product's `imageIds` on a *shown* product, mime must be an image
  (`{image/jpeg,image/png,image/webp}`, `ProductMedia.scala:5`), and the whole
  check is re-run after the bytes are fetched (guard against swap-in,
  `StoreLook.scala:453`). Cache headers: product photos `private,
  max-age=3600`, everything else `private, no-store`
  (`StoreLookRoutes.scala:392`).
- **Width variants**: `w240|w480|w800` are server-resized WebP renditions,
  resized once per variant and cached, **never upscaled**; if the resize runtime
  is busy/unavailable the original is served (404 never, fall back)
  (`StoreLook.scala:426-442`; allowed set
  `ResizeWidths=Set(240,480,800)`, `ProductVideoTranscoder.scala:167`).
- **srcset / first-photo preloading**: for the five Standard themes the server
  injects a boot block (`standardBoot`, `StoreLookRoutes.scala:86-121`) that
  preloads the hero photo (store `cover_url`, else the first product photo,
  `standardHero` `:118-124`) with `imagesrcset` candidates `/w240 /w480 /w800`
  capped at the stored original width (`heroSrcset` `:126-130`; per-theme
  `sizes` expressions, `StandardSizes` `:86-92`). Client-side `srcsetOf`
  builds the same candidate list from `image_sizes` (`std-kit.mjs`,
  `core.mjs:136-137`).

**Port-relevant default**: `products.image` = the media row's identifier
(spec: `storage_key`, which is a defensible choice — in the source it is the
media **id** instead); resolve through `storefront_media` for mime/width/height
and serve `c=media` with the row's `mime_type`; drop `w240/w480/w800` resizing,
srcset, and the hero `<link rel=preload>` block (single image, `width`/`height`
attributes from the media row are the kept part of that machinery).

## (d) Search

- **There is no server-side search.** The storefront payload contains *all*
  sellable products for the store (up to 500, `StoreLook.scala:361` `shown()`,
  ordered `ORDER BY m.sort_order, p.id DESC` `:153`, re-ordered client-side by
  an optional owner `product_order` list `:130-137`), and each page filters it
  in memory:
  - Base store: `search(q)` — whitespace-split the query, lowercase, and **every
    word** must be a substring of the name (`pname + name + name_th`);
    description/tags are *not* matched (`base-store.mjs:136`).
  - Standard/atelier themes: `find(q,sort)` — lowercase substring match over
    `name + ' ' + description + ' ' + tags.join(' ')`; sorts: default keeps
    catalog order ("Featured"), `'low'`/`'high'` sort by `price_minor`
    (`core.mjs` `find` ~line 185; sort widgets in `altura.mjs:74`,
    `sundial.mjs:75`).
- Query param contract: the only allowed store-page query keys are
  `q` (≤120 chars), `sort ∈ {newest,low,high}`, `lang`, plus page-specific ones
  (`StoreLookRoutes.scala:320-322`).
- **`source_case_accent_insensitive`** is a Postgres ICU collation
  (`locale='und-u-ks-level1', deterministic=false` — strength level 1: case-
  and accent-insensitive base-letter comparison; non-deterministic) applied to
  *every varchar column* of the migrated tables (`schema.sql:5` and all column
  definitions). It affects **equality lookups**, not search: store lookup by
  slug (`StoreLook.scala:355`), order lookup by `order_number`
  (`StoreLook.scala:727`), customer email uniqueness, etc. The one byte-wise
  comparison is the rate-limit `order_number COLLATE "C" LIKE 'ST-%'`
  (`StoreLook.scala:629`).
- Store scoping is therefore by construction: the search runs over that
  store's `shown()` list only.

**Port-relevant default**: spec §3.1's server-side `LIKE` over `name` +
`description` within the store is the reasonable port — it matches the
atelier/Standard-theme semantics (which is what the five demo stores use),
case-insensitive; the source's client-side match is diacritic-*sensitive*
(lowercase includes), so a diacritic-insensitive DB collation is a deliberate,
documented improvement (MySQL's `utf8mb4_0900_ai_ci` gives exactly that).

## (e) Home composition

- **Base look** home is driven by `store.sections` (server default
  `Vector("announcement","cover","hero","products","footer")`,
  `StoreLook.scala:88`; client fallback identical, `base-store.mjs:47`):
  announcement bar (page chrome, `base-store.mjs:434`), store `cover_url` band,
  hero (`headline`/`intro`), then the "All products" section — full sellable
  grid plus collection pills (`base-store.mjs:122-133`).
- **Standard themes** (what the five demo stores actually use) each have their
  own `home()`, and all follow the same skeleton:
  1. **Hero/banner**: headline (else `store.name`) + intro + CTA to `/shop`;
     hero photo = store `cover_url`, else the first product with a photo
     (`std-kit.mjs` `heroImg`; `StoreLookRoutes.standardHero` `:118-124`).
     Example: `altura.mjs:55-58`, `sundial.mjs:58-60`.
  2. **Featured products grid**: the first 8 products, photo-first ordering
     (`withPhotos(...).slice(0,8)` — `altura.mjs:55` `feat`, `sundial.mjs:59-64`,
     pepita/hedgerow/kinema analogous; `withPhotos` in `std-kit.mjs`).
  3. **Merchant sections slot** (`[data-std-blocks]`, `StoreBlocks`):
     a store that has just been given a Standard theme is seeded with
     `StoreBlocks.starter(theme)` — in order **slideshow, image_text,
     testimonials, multicolumn, newsletter, collage**
     (`StoreBlocks.scala` `starter()`, seeded in `StoreLook.save`
     `:285-286`), rendered by `std-sections.mjs`.
  4. Theme-specific extras: collection columns (first 3, `altura.mjs:63-66`),
     about/split section using `intro` (`altura.mjs:67-69`,
     `sundial.mjs:64-66`), services block (`sundial.mjs` `services()`).
  With no products at all, themes show an empty-state ("Products arrive here")
  instead of a grid.

**Port-relevant default**: a seeded demo store's home = themed banner
(store name/logo/description, no cover → first product photo stands in) +
featured-products grid (first 8, spec §3.1), i.e. steps 1–2; the starter
blocks (step 3) are StoreBlocks-engine content the spec drops
(spec §3.3/§4.6), so nothing of them is expected in the port.

## (f) Order lookup page

- **Route**: `/sites/<slug>/order/ST-[0-9A-F]{12}`
  (`StoreLookRoutes.scala:19`; client router `base-store.mjs:57`; the Standard
  themes hand `/order/…` off to `base-store.mjs` for rendering,
  `core.mjs` `render()` ~line 242). Data: `GET /api/orders/<number>` →
  `StoreLook.orderStatus` (`StoreLook.scala:851-854`) → `summary()`
  (`StoreLook.scala:726-752`).
- **Validation/authorization**: the number must match `ST-[0-9A-F]{12}`
  (`StoreLook.scala:852`, else 404 `order_not_found`); lookup is
  `store_id = ? AND order_number = ?` (collation-insensitive, `schema.sql`) —
  the order must belong to *that* store (`StoreLook.scala:727`). There is **no
  credential check**: anyone with the unguessable ST- number can view the
  order; the optional shopper session token only controls review eligibility
  (`is_buyer`, `StoreLook.scala:730-733`).
- **Unknown order** → 404 `order_not_found`, message "Order not found."
  (`StoreLook.scala:728`); the client shows "We couldn't find this order."
  with a continue-shopping button (`base-store.mjs:229-231`,
  `T.orderMissing` `:23`). A cancelled / payment-failed order shows "Not paid
  / This payment was not completed." (`base-store.mjs:234`, `T.notPaid`).
- **What it displays**: displayed order number (`display_number` `#…` else the
  ST- key, `base-store.mjs:210`), status + payment status pill (Paid /
  Payment processing / Waiting for payment), order total, plus discount/tax/
  gift-card rows, delivery method + fulfillment state, custom checkout-field
  answers, and the store's `support_email` as the contact line
  (`base-store.mjs:236-245` `orderView`, data from `summary()`
  `StoreLook.scala:745-752`). While the order is still `pending`/`unpaid` the
  page re-checks payment every 400 ms and subscribes to a payment EventSource
  (`base-store.mjs:218-228`) — pure payment plumbing the port can drop in
  favour of a static "payment pending" banner (spec §3.1).
- The `cancelled=<ST-…>` query on the cart/checkout page renders
  "Payment was cancelled. Nothing was charged."
  (`base-store.mjs:167-169`, `StoreLookRoutes.scala:323`).

## Cross-cutting notes for tickets 09–11

- Product visibility: only `is_visible=1`, `product_status='active'`,
  `billing` in `{one-time, free, ''}`, exactly one store, and a valid price are
  shown/sellable (`StoreLook.scala:167-170` `sellable`); hidden ids and
  `LIMIT 500` apply (`:361`).
- Store resolution is by slug with `status<>'archived'` (`:355`); unknown →
  404 "This store is not open yet." (`:19`/`missing()` `:19-20`).
- All money math is integer minor units; the 9007199254740991 (Number.MAX_SAFE_INTEGER)
  cap is applied to line prices, subtotals and totals (`:561`, `:594`, `:615`).
