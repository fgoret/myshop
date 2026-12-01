# 10 — Cart: session-based, htmx-aware

Type: task
Status: resolved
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

## Answer

Committed on `myshop-port` (feat `3da73a7`, test `a6186cb`, review fixes
`1440c69`). The cart lives in the OnDisk session bag, scoped per store; the
`c=cart` surface and its two actions are htmx-aware per ADR-0008.

### Session layout

- Module `"shop"`; **one key per resolved store slug**: `cart_<slug>` (a
  request with no `s=` or an unknown `s=` resolves to the default store, so its
  bag is `cart_altura`). Value = `pid:qty,pid:qty,…` in insertion order (empty
  cart = `""`), parsed with first-occurrence-wins dedup on the product id
  (research 01(a)'s dedup key) and malformed-segment degradation.
- No TTL beyond the session; lines live until an explicit `do_remove` or the
  ticket-11 checkout clears the bag (delisted lines are **not** pruned on
  write — they render the row's "no longer available" shape and stay out of
  the totals).
- First write on a session-less request creates a guest session (the
  framework `SessionStore::create` seam under standing "guest" placeholders —
  spec §3.3, no auth; the bag carries the cart, nothing identity-shaped is
  read back).

### Action surface + semantics

- **`do_add`** — GET (the ticket-09 pinned product-page CTA
  `?m=shop&c=cart&a=do_add&id=<pid>&s=<slug>`, unchanged) and POST (the
  steppers). Validates the product: exists, visible, belongs to the resolved
  store (the join-free `catalog::listing_for_product` seam) — unknown →
  localized flash, no line. Absent `qty` upserts by increment (new line at 1,
  existing +1 capped at 99 — the source's `addToCart`); present `qty` clamps to
  1–99 and upserts (the stepper's set-to-target).
- **`do_remove`** — POST only; the line is addressed by `id` alone (never
  validates the catalog — the bag is what stands). Absent `qty` (or `qty ≤ 0`)
  drops the line; positive `qty` clamps to 1–99 and sets the line only if it is
  in the bag.

### Wire shapes (ADR-0008)

- **htmx** (`HX-Request: true`, `AppRequest.hx_request`): 200 + the exact
  `Set-Cookie: mshop=<id>; Path=/; HttpOnly` session write-back + the
  `#cart-region` fragment **alone** (no doctype, no shell, no `HX-Redirect`) —
  the in-place `outerHTML` swap.
- **classic** (no-JS POST / the GET CTA): 302 `Location: ?m=shop&c=cart&s=<slug>`
  + the same `Set-Cookie`; the flash rides the one-shot framework flash bag
  into the redirected page's render hook.

### `c=cart` view

`div#cart-region`: the optional flash message; the empty state (localized
message + "Continue shopping" → `c=products`); otherwise the `.card` with the
`cart-table` rows (product image + name link via the `c=product` URL, unit
price in the store currency, the qty stepper — `do_remove`/`do_add`
set-to-target forms with the up arm `disabled` at the 99 cap, exact
`<button class="qty-btn" type="submit" disabled` byte-sequence pinned — and
the remove control, the line total, and the "No longer available" row shape
for unresolvable lines) + the minor-unit total row + the checkout CTA
(`?m=shop&c=checkout&s=<slug>` — ticket 11's target). Money math: one seam,
`cart::line_minor` (exact `major_to_minor(price) × qty` off
`core::models::shop::price::major_to_minor`) feeding both the row cells and
`cart::subtotal_minor`; display via the store-currency `fmt_price`.

### Acceptance

Gates green: `cargo fmt --all -- --check`, `cargo clippy --all-targets --
-D warnings`, `cargo test --workspace` — app bin 117 unit (incl. the cart
module's serialization / parse-degrade / dedup / clamp / per-store-bag /
guest-session / flash-one-shot / no-DB-resolve / minor-math pins), cgi_harness
28 spawn tests incl. the **six live-census pins** (graceful skip when the
socket is down):

- `do_add_classic_wires_the_session_and_the_line_lands_on_the_cart_page` —
  the 302 + `Location` + 16-char `mshop` cookie; the session file holds
  `"cart_altura":"1:1"`; the followed page carries the region, the media img,
  the name link, the stepper `a=do_add&id=1&qty=2` / `a=do_remove&id=1&qty=0`
  actions, the remove action, `qty-value">1`, `class="cart-total">฿150.00`,
  and the `?m=shop&c=checkout&s=altura` CTA.
- `do_add_htmx_swaps_the_cart_region_fragment_and_increments_the_line` — 200,
  exact Set-Cookie line, no `HX-Redirect`, the body **starts**
  `<div id="cart-region">` (no DOCTYPE / site header), qty 2, `฿300.00`, the
  file holds `"cart_altura":"1:2"`.
- `the_qty_bounds_pin_the_clamps_the_cap_and_the_remove` — `qty=100` lands at
  99 with the up form's `action="…do_add&id=1&qty=100…"` + the disabled button
  + `฿14850.00`; the capped increment holds; `do_remove&qty=2` clamps to 2 /
  `฿300.00`; the absent-qty remove empties the cart (`"cart_altura":""`); the
  second remove is idempotent.
- `the_totals_are_minor_units_in_the_store_currency` — pepita (USD): two
  classic adds (49 twice, 50 once), then the followed page's
  `class="cart-total">$30.34` (2 × $8.99 + 1 × $12.36, minors exact), the
  line cells `>$17.98` / `>$12.36`, the unit price `>$8.99`, and the file's
  `"cart_pepita":"49:2,50:1"`.
- `the_cart_is_scoped_per_store_in_the_session` — one session file carries
  `"cart_altura":"1:1"` **and** `"cart_sundial":"25:1"`; each store's page
  shows only its own lines + its own checkout CTA; a foreign `do_add`
  (`id=25&s=altura`, htmx) flashes "That product is no longer available.",
  leaves the fragment's qty at 1, and leaves the file's `cart_altura` key
  untouched.
- `do_add_unknown_product_flashes_and_creates_no_line` — the 302 + cookie, the
  file holds `"cart_altura":""` with the flash, the redirected page shows the
  `<div class="flash-message">` + the empty cart.

### Decisions (review adjudications, `1440c69`)

- **No write-time prune** (dropped as scope creep): stale lines render the
  unavailable shape on reads and are excluded from the totals; the bag is
  cleared by explicit `do_remove` / the ticket-11 checkout only.
- **Single money seam**: `cart::line_minor` + `cart::subtotal_minor` — the
  views derive both the row totals and the cart total from it (no duplicated
  `major_to_minor × qty` math).
- **Dedup on parse**: first occurrence of a product id wins (the value is
  shopper-writable only through the actions; a hand-edited duplicate degrades
  to the first entry).
- **CSS kept-component tweak**: the ticket-10 cart block in `myshop.css` is
  token-only (design tokens, no layout system); the `.shop-empty`
  muted/center rule is shared by the `.shop-home` and `.shop-cart` scopes.
- **maud note**: the qty-form `disabled` arm collapses to one `html!` block
  via `@match` — maud 0.27 has no attribute-position `@raw`, and the
  workspace `core` crate shadows `core::compile_error!` on the macro's
  fallback path.

Ticket-11 handoff: the bag layout above (key `cart_<slug>`, value
`pid:qty,…`; read via `cart::load_lines(req, slug)` + `cart::resolve_lines(db,
store_id, &lines)`; clear by rewriting the key to `""` or dropping the key in
the session update), the totals entry points (`cart::subtotal_minor` /
`cart::line_minor`), and the checkout CTA target `?m=shop&c=checkout&s=<slug>`.
