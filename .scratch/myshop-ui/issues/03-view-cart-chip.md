# 03 — Header "View Cart (N)" chip + home banner tagline replaces currency

Type: task
Status: claimed

## Question

Two storefront header / banner refinements. Amends the `myshop-port` header
chrome (spec §4.5) + the storefront home banner (spec §3.1 / §4.5). All nine
design decisions were settled in the grilling session (2026-12-04); the
spec below is authoritative — `/implement` does not re-litigate it.

**A. A "View Cart (N)" chip in the `.site-header`, after the language switcher**

A compact bordered chip — the same treatment as the `MyShop` brand chip
(ticket 02's `.brand`) and the `.lang-switch` chip — carrying a
`fa-solid fa-cart-shopping` icon + the label + the item count in
parentheses: `⟨cart⟩ View Cart (4)`.

- **Label (EN/TH)** — `t(lang, "View Cart", "ดูตะกร้า")`; the count renders in
  the **same muted color** as the label (no separate badge / accent):
  `View Cart (4)`.
- **Count = total quantity** — the sum of `qty` across **all** bag lines,
  **including unavailable / delisted lines** (it answers "how many items did
  you put in the cart," independent of current availability; the cart
  subtotal's resolvable-only rule does **not** apply here). Empty bag → `(0)`.
- **Shows on every storefront screen** — home, product, search, cart,
  checkout, order (all `m=shop` full-page renders through
  `ShopEnv::render`). On the cart page it self-references (harmless); on
  checkout it is a "back to the cart" escape. **Not** on the office or the
  landing.
- **Target** — the existing `views::cart_href(store)` = `?m=shop&c=cart` +
  `s_param(slug_of(store))`; a plain full-page link (like the lang chip).
  No-DB / no-store degrade: `?m=shop&c=cart` (no `s=`), count `(0)`.
- **Placement** — inside `.header-controls`, **after** the `.lang-switch`
  chip (the storefront's new rightmost control). The existing `header_extra`
  slot renders *before* the lang switch and carries the office store
  switcher, so this is a **new trailing slot**, not `header_extra`.

**Implementation seam (settled)**
- `framework/page.rs` — add a `header_trailing: Option<Pre>` parameter to
  `render_page`, spliced into `.header-controls` **after** the `.lang-switch`
  element (before the office theme `<select>`; the storefront passes the View
  Cart chip, the office + landing pass `None`). Every existing `render_page`
  call site gains a `None` for it.
- `shop/views.rs` — new `pub fn cart_header_button(lang: Language,
  store: Option<&Store>, count: usize) -> Pre`: the chip `a` (a new
  storefront class, `.cart-chip`, or a reused chip class — implementer's
  choice, but it must match the `.brand` / `.lang-switch` chip treatment),
  the `fa-cart-shopping` icon, `t(lang, "View Cart", "ดูตะกร้า")`, and the
  `({count})` parenthetical. `href` = `cart_href(store)`.
- `shop/shop_controller.rs` — `ShopEnv` gains a `&self` helper
  `cart_count() -> usize` (sum of `qty` over `cart::load_lines(req, &slug)`;
  `0` when the store is absent). `ShopEnv::render` computes `let count =
  self.cart_count();` and passes
  `Some(views::cart_header_button(self.lang(), self.store.as_ref(), count))`
  as the new `header_trailing` argument. The bag read is cheap + a fresh
  per-request value under true-CGI; re-reading on the cart / checkout
  screens that already call `ctx.bag()` is negligible.
- `static/css/myshop.css` — `.cart-chip`: the bordered-chip treatment
  (`.7rem`, `--field-bg`, `--border-c` 1px, `--field-radius`, small padding,
  hover accent on `--brand`), matching `.brand` / `.lang-switch`. No new
  tokens on the 35-token contract.

**B. The home banner: the currency line → the store's tagline**

In `views::home`'s `.shop-banner`, the `div.shop-currency { currency }` line
is replaced by the store's `tagline`:
- **Render the tagline only when non-empty** (`!s.tagline.is_empty()`); when
  empty the banner is just `store_name` (h1) + `business_name` (p) — no blank
  / placeholder line.
- **Styling** — a plain muted line matching the `business_name` `p` treatment
  (`rgba(255,255,255,.85)` on the banner, a small top margin), **not** the
  bold `.shop-currency` treatment (a tagline is descriptive, not a label).
  Rename the slot `.shop-currency` → `.shop-tagline` and drop the old rule.
- **The currency still drives prices** — `currency_of(store)` + `fmt_price`
  are unchanged (the `฿` / `$` symbols on the product cards + the cart
  subtotal); only the banner's display line changes. (Pepita's census
  tagline: "Stationery, paper, and print for the curious.")

**Pins / e2e (planned)**
- Spawn pins (`crates/app/tests/cgi_harness.rs`): a storefront-home pin that
  the header carries the View Cart chip (`fa-cart-shopping` + "View Cart" +
  the parenthetical count) linking to `?m=shop&c=cart&s=<slug>`, and that the
  banner shows the store's **tagline** (not the currency code); an
  empty-tagline store omits the tagline line. A count pin drives a seeded
  bag through the cart harness's `do_add`-then-GET flow (or a preset bag) and
  asserts the total-quantity count (including a delisted line, per the
  count rule).
- `page.rs` shell test: `render_page` with a non-`None` `header_trailing`
  `Pre` splices it into `.header-controls` **after** the lang chip.
- e2e: the storefront shows the View Cart chip; its `href` is the cart page;
  clicking it lands on the cart; and the banner shows the tagline, not "USD".

**Out of scope**: office / landing header chrome; htmx / client-side cart-
count auto-update (full-page only — the count is per-request); a separate
count badge or accent; the price currency anywhere except the banner display;
pruning delisted lines from the bag.

Gates green: `cargo fmt --all -- --check`,
`cargo clippy --all-targets -- -D warnings`, `cargo test --workspace`.
