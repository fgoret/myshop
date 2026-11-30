# 09 — Storefront pages: home, products, product, search, media

Type: task
Status: open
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
