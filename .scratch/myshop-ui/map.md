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
- **In progress**: [01 — Tabbed store home (Featured | All products) + "continue shopping" → home](issues/01-home-products-tabs.md) — the storefront `c=home` becomes a two-tab page ("Featured" = the first-8 launcher-card grid, "All products" = the full one-shot products table); the standalone `c=products` route is retired (the catalog now lives at `c=home&tab=all`); the four "Continue shopping" links + the checkout empty-cart redirect point at the bare store home; the product-detail / product-404 "Back to products" links point at the All products tab.

## Decisions so far

<!-- one line per closed ticket: gist + link; the full Answer stays in issues/NN-*.md -->
