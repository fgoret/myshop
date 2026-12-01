# 10 — Cart: session-based, htmx-aware

Type: task
Status: claimed
Blocked by: 09

## Question

Implement the cart per spec §3.1, with upstream semantics where ticket 01(a) found
them (otherwise: store-scoped lines, quantity 1–99, no server-side TTL beyond the
session):

- cart lines live in the OnDisk session bag, **scoped per store** — switching
  `s=` shows that store's lines; adding a product upserts its line
- **`c=cart`** — lines (image, name, unit price, qty +/- controls, remove),
  totals in minor units with the store's currency formatting, checkout CTA,
  empty-cart state
- **`do_add` / `do_remove`** (POST) — htmx-aware per ADR-0008: in-place fragment
  swap of the cart region; classic wire identical for no-JS; `set_cookie` carries
  the session write-back
- validation: product exists, is visible, belongs to the current store; unknown
  product → flash, no line created

Spawn pins: add → line appears (classic + htmx shapes), qty bounds, remove,
store-scoping (add in store A, view store B), totals math (minor units, currency
symbol). Live-DB test against the census. Gates green.
