# 01 — Tabbed store home (Featured | All products) + "continue shopping" → home

Type: task
Status: claimed

## Question

Rework the storefront home into a two-tab page and point every "back to the
store" link at home. Amends the `myshop-port` storefront surface (spec
§3.1 / §4.7). Every storefront link stays store-scoped (`&s=<slug>`).

**A. Tabbed home (`m=shop&c=home`)**
- The home page gains a two-tab bar, server-side: a `&tab=` param read from
  `req.params` (absent / unknown value → **Featured**); full-page request per
  tab — no htmx / client JS in this ticket.
  - **Tab 1 "Featured"** / "สินค้าเด่น" (default) — the store banner (h1
    `store_name`, `business_name`, the store currency) + the first-8
    launcher-card grid (`FEATURED_COUNT`). The inner "Featured" `h2` is
    dropped in favor of the tab bar.
  - **Tab 2 "All products"** / "สินค้าทั้งหมด" (**new** i18n pair) — the
    store's full one-shot `myshop-table` product list (`product_table`, the
    fragment the retired `c=products` page rendered; same "Products arrive
    here" empty message as the retired page / `c=search`), ordered by
    `sort_order`.
- `home_page` already passes the full listing (`ctx.listings()`), and
  `views::home` already slices `&listings[..min(len, FEATURED_COUNT)]` for the
  featured cards — so the All tab needs **no new query**; it renders the
  same `listings` through `product_table`.
- The tab bar renders **only when the store has products**; an empty store
  shows the banner + the "Products arrive here" empty state (no tab bar) on
  either tab.
- New href seam: `views::home_catalog_href(store)` =
  `?m=shop&c=home&tab=all` + `s_param(slug_of(store))` (Tab 2's target). Keep
  `home_href` (bare → Featured default). `views::home` gains a
  tab/active argument; the controller parses `req.params.get("tab")`
  (`"all"` → All tab, otherwise → Featured).
- New CSS: a `.shop-tabs` / `.shop-tab` / `.shop-tab-active` storefront
  component in `static/myshop.css` on the 35-token contract (tab-bar look:
  secondary text tabs, the active tab accented with the store's theme tokens).

**B. Retire the standalone `c=products` route**
- `ShopController::dispatch`'s `Some("products")` arm becomes a **302
  redirect to `home_catalog_href(store)`** — old `c=products` URLs forward to
  the catalog tab (no "No such screen" 404). The `products_page` helper is
  dropped.
- `views::products` and the now-unused `views::products_href` are removed;
  `product_table` stays (used by the home All tab + `c=search`).
- Amend the `myshop-port` spec §3.1 `c=products` row to note it is absorbed
  into `c=home&tab=all` (cross-effort doc edit; keep it minimal).

**C. "Back to products" → the All products tab**
- `product_detail`'s "Back to products" and `product_missing`'s "Back to
  products" now point at `home_catalog_href` (was `products_href`). The copy
  stays "Back to products" / "กลับหน้าสินค้าทั้งหมด".

**D. "Continue shopping" → the store home (Featured)**
- All four "Continue shopping" buttons point at the bare `home_href` (was
  `products_href` for the three existing):
  1. **New** button in the populated cart's `.cart-actions` — secondary
     `btn-ghost`, immediately **left** of the `Checkout` CTA (Checkout stays
     primary, right); reuses "Continue shopping" / "เลือกซื้อต่อ", no icon.
  2. `cart_empty` (the empty-cart state).
  3. `order` (the order-confirmation `.shop-order-actions`).
  4. `order_missing` (the order-not-found 404).
- CSS: `.cart-actions` becomes a spaced row (flex, gap, right-aligned);
  `.btn-ghost` there gets the `width:auto` / `inline-flex` treatment the other
  action rows already use (`.shop-order-actions`, `.shop-cart .shop-empty`).

**E. Checkout empty-cart redirect → the store home**
- `empty_bag_back_to_store` now 302 → bare `home_href` (was `products_href`);
  both arms (`checkout_page` with an empty bag, `place_order_action` with an
  empty bag). The log line changes "→ the products screen" → "→ the store home
  screen".

**Pins / e2e** (`crates/app/tests/cgi_harness.rs`, `e2e/specs/myshop.spec.ts`)
- Home pins: the old "banner + Featured h2 + cards" body becomes "banner +
  `.shop-tabs` + cards"; assert both tab-bar `href`s (`home_href` and
  `home_catalog_href`) + the active-tab content.
- A new `c=home&tab=all` pin: the full products table on the All tab; and a
  `c=products` pin: the 302 to `c=home&tab=all`.
- The four "Continue shopping" `href`s move `c=products` → `c=home`; the two
  "Back to products" `href`s move `c=products` → `c=home&tab=all`.
- The two checkout empty-cart redirect pins move
  `?m=shop&c=products[&s=…]` → `?m=shop&c=home[&s=…]`.
- e2e: the storefront act's
  `#cart-region a.btn-primary[href*='c=checkout']` selector is unaffected;
  update any act that asserted the old home body, and add a Featured→All tab
  switch (or a catalog-tab assertion). Verify at implement time.

**Out of scope**: htmx in-place tab swapping (a later upgrade); the office
surface; anything beyond the storefront home / products / cart / order /
checkout links above.

Gates green: `cargo fmt --all -- --check`,
`cargo clippy --all-targets -- -D warnings`, `cargo test --workspace`.

## Answer

_(written at implement time: the exact view / controller / CSS edits, the new
`home_catalog_href` seam, the `.shop-tabs` component, the updated pin list,
and the gate results.)_
