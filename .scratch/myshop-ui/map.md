# MyShop UI — wayfinding map

## Destination

Small, user-facing UI polish and information-architecture improvements to the
shipped myshop storefront and office — tracked as self-contained `task`
tickets and worked via `/implement`. Follow-on to the `myshop-port` build/port
effort (spec at `.scratch/myshop-port/spec.md`); each ticket refines the
surface that effort shipped. One ticket at a time; scope grows as needed.

## Notes

- **Code location**: storefront views in `crates/app/src/shop/views.rs` (+
  `shop_controller.rs` dispatch, the `views::*_href` link seams, and
  `static/myshop.css`), spawn pins in `crates/app/tests/cgi_harness.rs`,
  Playwright e2e in `e2e/specs/myshop.spec.ts`.
- **Conventions**: spider7 true-CGI (one process per request); maud HTML
  fragments; EN/TH chrome via `t(lang,en,th)`; every storefront link carries
  `&s=<slug>`; hand-written `myshop.css` on the 35-token contract; gates =
  `cargo fmt --all -- --check` + `cargo clippy --all-targets -- -D warnings`
  + `cargo test --workspace`.
- **Ticket numbers** start at 01 in this effort.

## Decisions so far

<!-- one line per closed ticket: gist + link; the full Answer stays in issues/NN-*.md -->

- [01 — Tabbed store home (Featured | All products) + "continue shopping" → home](issues/01-home-products-tabs.md): the storefront `c=home` is now a two-tab page (server-side `&tab=`; "Featured" default = the first-8 launcher-card grid, "All products" = the full one-shot `myshop-table` via the kept `product_table` — the tab bar renders only when the store has products); the standalone `c=products` route is retired (a 302-forward to `c=home&tab=all`, `views::products`/`products_href` dropped, a new `home_catalog_href` seam added); the product-detail / product-404 "Back to products" links point at the All tab, and all four "Continue shopping" links (the new populated-cart ghost left of the Checkout CTA, `cart_empty`, `order`, `order_missing`) + the checkout empty-cart redirect point at the bare store home; new `.shop-tabs`/`.shop-tab`/`.shop-tab-active` component + the `.cart-actions` spaced-row/`.btn-ghost` treatment on the 35-token contract; pins + e2e updated, gates green.
- [02 — Header brand chip: "MyShop" links back to the app home](issues/02-brand-chip-home-link.md): the `.site-header` "MyShop" wordmark is now a compact home-link chip (the language-switcher's bordered-chip treatment) on every surface → the `m=home` landing / published-store directory (`?m=home&c=home&a=home`, a new framework `SITE_HOME_HREF` const alongside `SWITCH_LANG_HREF`); the large landing `.brand-wordmark` stays a div; spawn pin + e2e act 6, gates green.
- [03 — Header "View Cart (N)" chip + home banner tagline replaces currency](issues/03-view-cart-chip.md): the storefront `.site-header` gains a `fa-cart-shopping` "View Cart (N)" chip (the total item count, delisted lines included; 0 on the no-DB degrade; target `?m=shop&c=cart[&s=…]`) spliced **after** the language switcher via a new `render_page` `header_trailing` slot (storefront-only; office + landing pass `None`), in the `.brand`/`.lang-switch` bordered-chip treatment; the store-home banner's currency display line is replaced by the store's tagline (rendered only when non-empty; `.shop-currency` → `.shop-tagline`, a plain muted line; the currency still drives prices via `fmt_price`); pins + e2e updated, gates green.
