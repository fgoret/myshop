# 09 — Storefront pages: home, products, product, search, media

Type: task
Status: resolved
Blocked by: 01, 06, 07, 08

## Question

Implement the `shop` module's read surface per spec §3.1, following ticket 01's
extracted upstream semantics:

- **store resolution** — `s=<slug>` param; absent or unknown → the default store
  (first seeded, deterministic)
- **`c=home`** — store banner (name, description/business name, currency) +
  featured products grid (reuse the launcher-card pattern), approximating what
  the upstream home renders for a seeded store (ticket 01(e))
- **`c=products`** — all visible products, `sort_order`; simple list at census
  volume (dynamic-table only if ticket 03's pattern advice warrants it)
- **`c=search` + `q`** — `LIKE` over name + description, store-scoped, reusing the
  products view; case/diacritic handling per ticket 01(d)
- **`c=product` + `id`** — detail: image (via the media route URL resolved through
  `storefront_media`, per ticket 01(c)), name, description, price in the store's
  currency, add-to-cart CTA
- **`c=media` + `id`** — `AppResponse::Binary`: image bytes + `Content-Type` from
  the media row; unknown id → 404

Spawn pins per spec §8 (per-store home, products, search, product, media binary
bytes + headers, unknown product → 404). Gates green: fmt / clippy / test.

## Answer

The read surface landed on `myshop-port` in `shop` (controller + catalog +
views + format) with the storefront skin in `static/css/myshop.css`. All
gates green: `cargo fmt --all -- --check`, `cargo clippy --all-targets -- -D
warnings`, `cargo test --workspace` (103 app unit + 22 spawn, incl. the six
new ticket-09 live-census pins, all passing against the seeded
`test-myshop`).

**Routes (spec §3.1).** `m=shop` dispatch in
`shop/shop_controller.rs` resolves the request env once (DB open →
`framework::store_context::resolve_store` on `s=` — absent or unknown slug
→ the default store, `altura` — → the store's pinned `theme_key`), then:
`c=home` (and absent/empty `c`) renders the banner (store name / business
name / currency on the `--hero-grad` token) + the featured grid — the
launcher-card pattern, first 8 of the `sort_order` listing, the
"Products arrive here" empty state (research 01(e)); `c=products` renders
all visible listings; `c=search&` + `q` renders the store-scoped `LIKE`
results under the GET form (research 03(b) shape: bare-CGI action, hidden
`m`/`c`/`s` fields, the query echoed); `c=product` + `id` renders the detail
(image via the `c=media` URL, price in the store currency, the add-to-cart
CTA, back link) — unknown / hidden / other-store `id` → the 404 page;
`c=media` + `id` serves `AppResponse::Binary` (the row's `mime_type`, the
re-derived bytes) — unknown `id` → the binary 404 (`text/plain` body, no
chrome). Every inter-page link carries `&s=<slug>` so navigation on a
non-default store never falls back to it.

**Decision 1 — the generator seam moved to `core`.** The media bytes are a
pure function of `storage_key` (ticket 07's mock census generator). The
`c=media` route (app, prod) and ticket 13 (office product create, app) both
need it, and `mock` is an app *dev*-only dependency (ADR-0011) — so the
generator now lives at `core::models::shop::product_image`
(`product_image_bytes`, `PNG_WIDTH`/`PNG_HEIGHT`/`PNG_MIME`,
`sha256_hex`), byte-identical to the original `mock/src/image.rs`
(verified by diff against `git show HEAD:crates/mock/src/image.rs`;
`core` gains `image = { workspace = true }` — the spider7 precedent where
core carries image for `misc::ImageUtils`). `mock::image` re-exports it, so
ticket 07's paths and pins stay green. The spawn pin asserts the wire
bytes equal `product_image_bytes("media/altura/product-00.png")` and match
the stored `sha256`/`byte_size` census pins.

**Decision 2 — `c=products` is the simple one-shot list.** The kept
`myshop-table*` list-table region renders all 24 visible rows in a single
response — no chunking, no sentinel, no selector. Research 03's pattern
advice: a ~24-row set renders fully in one request against ADR-0010's
CHUNK_SIZE 50, so the one-shot arm is the legitimate one at census volume;
the dynamic-table machinery stays available for the office product list
(ticket 13), which is where the row set can grow. Pinned by the spawn test
(24 store-scoped detail hrefs, `sort_order` wire order, the
`myshop-table-grid` region).

**Decision 3 — search semantics.** One store-scoped join
(`store_products ⋈ products`, `is_visible = 1`, `sort_order` ordering, the
`storefront_media` left-join off the `storefront-media:<id>` reference in a
single round-trip that feeds every screen — `shop/catalog.rs`, the SQL
pinned byte-for-byte by the unit tests). Case + diacritic behaviour is the
schema's collation: the DDL's `character set utf8` defaults to
`utf8_general_ci`, which is case-**and**-diacritic-insensitive for `LIKE`
— the port's deliberate improvement over the source's client-side
diacritic-sensitive substring match (research 01(d)); the spec's "LIKE
over name + description" wins. The user `q` is a literal substring:
two-layer escaping in `like_pattern` — first the `LIKE`-pattern layer
(`%`/`_`/`\` backslash-prefixed under the MySQL default `ESCAPE`), then the
SQL-literal layer (the framework `qs` rules on the result), so a user
backslash lands as four backslashes in the SQL text. Pinned: `q=lamp` hits
exactly "Table Lamp", `q=LAMP` the same hit, `q=zzzz` the empty state,
`s=sundial&q=lamp` the empty state (store scoping), absent `q` the full
listing.

**Price + currency.** `shop/format.rs` shapes only: verbatim major
`Decimal` + the store currency's symbol (`฿` THB, `$` USD, else the code) —
"฿150.00" for the census Table Lamp.

**Review adjudications (two-axis pass vs `master`).**
- **Home banner content** — the spec §3.1 line reads "themed banner
  (store name, logo, description)". The §5 data model carries no store
  logo column and no store description column (the census seeds no
  `slot='logo'` media rows either), so the banner renders what the model
  backs: name + `business_name` (the ticket body's "description/business
  name" conflation) + the currency the ticket body adds. No fabricated
  logo element.
- **`c=media` serving** — the route serves any valid `storefront_media`
  row by id (the spec line prescribes only "unknown id → 404"); it does
  not re-check `store_id` / `deleted_at`, because the only consumers of
  these URLs are the already-store-scoped screens (the home grid, the
  detail page) and a soft-deleted row's product leaves the listings, so
  its URL disappears from the UI.
- **No-DB `c=product` degrade** — a missing store means no resolvable
  product, so the `c=product` screen answers its 404 arm (not the empty
  state) on the no-DB degrade; the list screens keep the 200 empty
  state. The "never a 500" rule holds throughout.
- **Spawn-pin exactness** — §8's "exact wire bytes pinned per route" is
  carried byte-exact by the media pin (the binary body vs the generator
  + the stored `sha256`/`byte_size`); the HTML route pins assert the
  content markers, row counts, and wire order (the HTML bodies carry the
  variable `<!-- stats: mem=… -->` trailer, so full-byte pins would be
  flake-prone — the spider7 harness convention).
- **Kept judgement calls** — the `lang` + `Option<&Store>` pair
  travelling into every view fn (the framework's view-function
  convention), and the `Listing.image` raw reference field (selected
  once, consumed by ticket 10's cart seam without a follow-up join).
