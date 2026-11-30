# 11 — Checkout and order pages

Type: task
Status: open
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
