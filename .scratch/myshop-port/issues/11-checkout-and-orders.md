# 11 — Checkout and order pages

Type: task
Status: resolved
Blocked by: 10

## Question

Implement checkout and order lookup per spec §3.1, following ticket 01(b)/(f):

- **`c=checkout`** — form: name, email (validation: non-empty, email shape;
  errors via flash, htmx-aware re-render of the form card); shows the cart lines
  and totals; empty cart → back to the store
- **`do_place`** (POST) — in one transaction: major→minor price conversion
  (ticket 06's helper) at the *current* catalog prices, `order_number` generated
  in the upstream `ST-XXXXXXXXXXXX` shape (ticket 01(b)), insert `orders`
  (`status`/`payment_status`/`delivery_status` per ticket 01(b), defaults
  pending/unpaid), `order_items` (denormalized product name + unit price),
  `checkout_sessions` (`provider = 'manual'`, `public_token_hash` per ticket
  01(b)); clear the cart; redirect to `c=order&num=…`
- **`c=order` + `num`** — confirmation/lookup: order number, status +
  *payment pending* banner, customer name/email, itemized lines, totals; unknown
  number → friendly 404 (no order leakage across stores — check per ticket 01(f))

Spawn pins (no-DB arms: validation failures, empty cart) + live-DB tests against
the census: place → rows in all three tables with correct amounts → order page
renders → cart empty. Gates green.

## Answer

Committed on `myshop-port` (feat `aceb526`, test `d0fbca8`, review fixes
`a6c34fd`). The storefront's only write surface (spec §3.1 / §5): the
checkout form + the one-transaction placement + the order confirmation /
lookup.

### Placement flow (`do_place`)

- **Validation** (the form's name + email — no auth, no payment, spec §3.3):
  name non-empty; email non-empty + the shape check
  (`checkout::valid_email_shape`: ≤ 254 chars — the `customer_email` column
  width — no whitespace, exactly one `@`, non-empty local part, ≥ 2
  non-empty dot-separated domain labels). A failure keeps the cart, lands
  the joined errors in the one-shot framework flash, and re-renders the
  form card htmx-aware: the `#checkout-region` fragment alone (the
  in-region `flash-message error` + the re-prefilled values) on the htmx
  wire; the classic 302 back to `c=checkout` (the flash rides the
  full-page hook) otherwise; both carry the exact
  `Set-Cookie: mshop=<id>; Path=/; HttpOnly` session write-back.
- **Empty cart** → back to the store: the 302 to the store-scoped
  `c=products` (the no-DB / no-store degrade takes the same arm — the bag
  is keyed by the resolved store's slug, so no store → no bag → this arm
  fires before the validation).
- **The transaction**: one `Database::transaction` (the common
  connection's start → block → commit / rollback-rethrow; the same shape
  the mock census seeder uses) across the three inserts:
  - `orders` — the spec §9.12 fresh statuses (`pending` / `unpaid` /
    `pending`, the `Order::default`), the store's currency, the customer
    name/email, `subtotal_minor = total_minor` (the no-payment port, spec
    §3.3) at the minor values.
  - `order_items` — one row per cart line: the *current*-catalog
    major→minor unit price re-derived at placement (research 01(b): the
    server trusts nothing the client sent), the denormalized product
    name + the catalog `billing_type` (absent → the DDL default
    `one-time`), the quantity + line total. Delisted lines stay in the
    order at zero price, snapshotting the "No longer available" display
    copy + the bag's `product_id` — they contribute 0 through the
    existing `cart::subtotal_minor` seam.
  - `checkout_sessions` — one row per order: `provider = 'manual'`,
    `status = 'created'`, `public_token_hash` = `sha256_hex(
    "myshop:token:<order_number>")` (the census seed's shape — a 64-hex
    UNIQUE value per unique order number), `expires_at = now + 1 h`
    (research 01(b)'s Stripe-session lifetime).
- **The order number**: `random_order_number()` — `ST-` + 12 uppercase
  hex, a splitmix64 stream seeded from system-time nanos XOR the process
  id (the framework session `IdGen` shape; no dep beyond `std`; unguessable
  by the `UNIQUE(order_number)` constraint). Pinned by shape + 1000-draw
  uniqueness.
- **Amounts in the i32 pipeline**: `subtotal_minor` is `i64` at the cart
  seam, the ORM value pipeline is `i32` — a cart whose lines don't fit
  answers `PlaceError::AmountTooLarge` (and a transaction error answers
  `PlaceError::Db`) **before any row is written**: the failure flash, the
  cart stands.
- **On success**: the cart clears (the bag key rewritten to `""` — the
  ticket-10 clear seam) and the response is the 302 to
  `c=order&num=<ST-…>` + `Set-Cookie`.

### Order page semantics (`c=order` + `num`)

- **The lookup authenticates by the unguessable `ST-` key alone** — no
  store scoping (the `s=` param is inert; the ticket's "no order leakage
  across stores" parenthetical is traded for shareable order links, per
  research 01(f)'s key-authenticated confirmation). Unknown / absent
  `num` → the friendly 404 ("Order not found." + the continue-shopping
  link), no order leakage.
- **The page's store context is the order's own store**: the controller
  re-resolves the store off the order's `store_id` (+ its pinned theme),
  so the header label, the theme, and the store-scoped links all follow
  the order even on another store's storefront.
- The screen: the order number (h1), the **Status** row (`Paid` /
  `Payment pending` — the spec §3.1 "status, items, totals" line; the
  *payment pending* banner stands additionally on unpaid orders), the
  customer name/email + the placed date, the itemized lines (the
  denormalized snapshots; the delisted lines' "No longer available" copy
  stands unstyled — the styling no longer proxies on the zero price), and
  the total in the order's currency.

### Acceptance

Gates green: `cargo fmt --all -- --check`, `cargo clippy --all-targets --
-D warnings`, `cargo test --workspace` — app bin 121 unit (incl. the
checkout module's email-shape / item-snapshot / unconvertible-price /
no-DB-placement pins + the extended no-DB dispatch arms), cgi_harness 33
spawn tests incl. the **five live-census pins** (graceful skip when the
socket is down):

- `the_checkout_empty_cart_arm_renders_back_to_the_store` — the no-DB
  `c=checkout` **and** no-DB `do_place` POST 302 to the bare products
  screen; the live empty-bag 302 to the store-scoped products.
- `the_checkout_page_pins_the_form_and_the_order_preview` — the altura
  theme; the `#checkout-region` form card (the `do_place` action + the
  `hx-post` / `hx-target` wire, the name/email fields); the preview lines
  at the current catalog prices; the minor-unit total (2 × ฿150.00 + 1 ×
  ฿174.00 = ฿474.00).
- `do_place_places_the_order_wires_all_three_tables_and_clears_the_cart`
  — the POST (name/email in the form body, routing in the query) 302s to
  `c=order&num=ST-<12hex>` + the cleared-cart `Set-Cookie`; the
  `orders` row (pending/unpaid/pending, THB, 47400/47400, the customer
  capture), the two `order_items` snapshots (the current-catalog minors,
  the catalog billing, the line totals), the one `checkout_sessions` row
  (manual/created, the census-shaped token hash, the 1 h expiry); the
  session bag `"cart_altura":""`; the followed order page in the order's
  store.
- `do_place_validation_failures_flash_and_keep_the_cart` — the classic
  failure: the 302 + `Set-Cookie`, no order row (the count delta), the
  cart stands (`"cart_altura":"1:2,3:1"`), the followed page's flash hook
  carries both errors; the htmx arm: the 200 fragment alone (the in-region
  errors, the email re-prefilled, no navigation header).
- `the_order_lookup_pins_the_st_key_alone_the_order_store_context_and_the_404`
  — the unpaid census order on the default storefront **and** on another
  store's (`s=` inert), in the order's own theme, with the status row +
  banner + customer + lines + total; the paid census order with the status
  row and no banner; unknown / absent `num` the friendly 404.

The pins are re-runnable on the working schema: the order-count
pre-states are delta assertions (the census stays the read pre-state, the
placed rows the asserted delta). `seed_altura_cart` round-trips the
guest-session cookie across its three `do_add` spawns; `spawn_cgi_post`
delivers Apache's classic form-POST wire (`REQUEST_METHOD=POST` + the
form-encoded body on piped stdin).

**Seeding note**: `core`'s `shop_database_integration` round-trip drops
the whole `test-myshop` schema; a `-p core`-only test run leaves it
empty. Re-seed with `cargo test -p mock --test census_integration` before
the live app spawn pins (a full `cargo test --workspace` re-seeds last).

### Handoff

- **Tickets 12/13 (office)**: the storefront's write surface is complete
  as of this ticket — the office writes (`settings` / `products`
  management) remain the sole remaining write surface. The `catalog`
  `Listing` carries the `billing_type` snapshot field (the office's
  product form will be its author).
- **Ticket 14 (smoke)**: a live `do_place` check against `test-myshop`
  needs `MYSHOP_DB_NAME=test-myshop` + a throwaway `MYSHOP_SESSIONS_DIR`
  (the session files live there — a shared dir would let the smoke's
  placement clobber a real cart). Seed the bag with classic
  `do_add&…&s=altura` GETs (round-tripping the `Set-Cookie`), then POST
  `m=shop&c=checkout&a=do_place` with `name=` / `email=` in the
  form-encoded body (`spawn_cgi_post`'s shape is the reference); expect
  the 302 to `c=order&num=ST-…` + the `orders` / `order_items` /
  `checkout_sessions` rows.
