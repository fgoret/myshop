# 12 — Office: shell, store settings, and theme picker

Type: task
Status: claimed
Blocked by: 03, 08

## Question

Implement the `office` module per spec §3.2, mirroring spider7's module patterns
as ticket 03 extracted them:

- **`m=office` shell** — light/dark select (ticket 08's IIFE), `en`/`th` switcher,
  **store switcher** (the five census stores; switching changes `s=`)
- **`c=home`** — office landing: current store, links to settings / themes /
  products
- **`c=settings`** — form for `store_name`, `business_name`, `currency`,
  `support_email`; **`do_save`** (POST) — validate (non-empty, currency shape,
  email shape), save to `stores`, flash on success, htmx-aware per ADR-0008
- **`c=themes`** — the available store themes (the five upstream keys + `default`)
  as palette swatches (CSS-variable preview; rendering approach decided here per
  the map's Not-yet-specified note) with the store's current pick marked;
  selecting one upserts `theme_settings` for the store and flashes
- office writes must be visible to the storefront on its next render (theme pick
  changes `data-theme`; settings save changes the banner copy)

Spawn pins: settings form render + save (valid/invalid), theme pick persist to
`theme_settings`, office light/dark render. Live-DB test against the census.
Gates green.
