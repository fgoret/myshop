# 01 — Tabbed store home (Featured | All products) + "continue shopping" → home

Type: task
Status: resolved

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

**Tabbed home (part A)** — `crates/app/src/shop/views.rs`:
- New `pub enum HomeTab { Featured, All }` (`Debug/Clone/Copy/PartialEq/Eq`) —
  the controller's `&tab=` seam (absent / unknown → `Featured`, `"all"` → `All`).
- New `home_catalog_href(store)` = `?m=shop&c=home&tab=all` +
  `s_param(slug_of(store))` (Tab 2's target + the retired `c=products`
  302-forward + the "Back to products" links). `home_href` stays bare (the
  Featured default + the "Continue shopping" links).
- `views::home` gains an `active: HomeTab` argument. The "Featured" inner
  `h2.group-title` is dropped; the tab bar (`div.shop-tabs` → two `a.shop-tab`,
  the active one `shop-tab-active`) renders only when the store has products.
  `Featured` renders the first-8 launcher-card grid
  (`&listings[..min(len, FEATURED_COUNT)]` — no new query); `All` renders the
  full one-shot `product_table` (the retired `c=products` fragment, the "Products
  arrive here" empty message). An empty store shows the banner + "Products arrive
  here" empty state (no tab bar) on either tab.
- `views::products` is removed; `product_table` stays (home All tab + `c=search`).

**Retire `c=products` (part B)** — `shop_controller.rs`:
- `dispatch`'s `Some("products")` arm is a 302 → `views::home_catalog_href(store)`;
  the `products_page` helper is dropped (no "No such screen" 404).
- `mod.rs` / controller module docs updated to note the tab bar + the retired route.

**Back / continue links (parts C + D)** — `views.rs`:
- "Back to products" (`product_detail` + the `product_missing` 404) →
  `home_catalog_href` (the All tab). Copy unchanged.
- "Continue shopping" → bare `home_href` (Featured): the new ghost button in the
  populated cart's `.cart-actions` (immediately left of the primary Checkout CTA,
  no icon), `cart_empty`, `order` (`.shop-order-actions`), and `order_missing`.

**Checkout empty-cart redirect (part E)** — `shop_controller.rs`:
- `empty_bag_back_to_store` now 302 → `views::home_href` (was `products_href`),
  both arms (`checkout_page` + `place_order_action`); the log line reads "→ the
  store home screen".

**CSS (parts A + D)** — `static/css/myshop.css` (35-token contract intact; the
static-tree pin holds):
- New `.shop-tabs` / `.shop-tab` / `.shop-tab-active` storefront component: quiet
  text tabs (the hedgerow "quiet text tabs" note), the active tab accented with
  the store's `--brand` token as a 2px underline over the bar's 1px `--border-c`.
- `.cart-actions` is now a spaced flex row (`gap`, `justify-content:flex-end`)
  with the `.btn-ghost` `width:auto` / `inline-flex` treatment (the "Continue
  shopping" ghost left of the primary Checkout CTA).

**Pins** — `crates/app/tests/cgi_harness.rs`:
- `the_default_store_home_…` now pins the tab bar (both hrefs, the active Featured
  tab, and that the inner `group-title` is gone) + the first-8 cards.
- `the_home_all_tab_lists_all_twenty_four_visible_in_sort_order` (was the
  `c=products` pin) → `c=home&tab=all`: the 24-row one-shot table + the active All tab.
- New `the_retired_products_route_forwards_to_the_home_all_tab` → `c=products` 302
  (no-DB bare + the live store-scoped forward).
- Product-detail "Back to products" + the product-404 "Back to products" →
  `c=home&tab=all&s=…`.
- "Continue shopping" → `c=home&s=…`: the new populated-cart ghost (asserted left
  of the Checkout CTA), the empty-cart state, the order page, and the order-404.
- The checkout empty-cart redirects (no-DB + live) → `?m=shop&c=home[&s=…]`.
- The office CRUD cross-surface storefront checks (create / delist / re-list /
  delete) read the storefront through `c=home&tab=all&s=port12tmp`.
- The no-DB unit pin reworked: `c=search` keeps the table region + the miss empty
  state + the form; `c=home&tab=all` (no products) degrades to the banner + the
  empty state (no tab bar, no table); the `c=products` dispatch arm is a 302.

**e2e** — `e2e/specs/myshop.spec.ts` (verified against the freshly deployed static
binary; 5/5 acts green):
- Act 1 gains a Featured→All→Featured tab switch (the full-page `c=home&tab=all`
  request + the one-shot table, back to the card grid).
- Act 2's storefront checks read the "All products" tab (`c=home&tab=all`).
- Act 4's tab-bar copy assertion moves from the dropped `.group-title` to
  `.shop-tabs .shop-tab` (en "Featured" / th "สินค้าเด่น").

**Cross-effort doc** — `.scratch/myshop-port/spec.md` §3.1: the `c=home` row notes
the two-tab bar (`&tab=all` = the all-products list); the `c=products` row is
marked retired (absorbed into `c=home&tab=all`, old URLs 302-forward).

**Gates** — all green: `cargo fmt --all -- --check`;
`cargo clippy --all-targets -- -D warnings`; `cargo test --workspace`. Playwright
e2e: 5/5 acts pass against the freshly deployed static binary.

## Comments

- 2026-12-04 — Implemented + resolved via `/implement`. The tabbed home
  (Featured | All products), the retired `c=products` 302-forward, the
  "Back to products" → All-tab and "Continue shopping" → home re-pointing, and
  the checkout empty-cart → home redirect are all in; pins + e2e updated and
  verified against the deployed binary; gates green.
