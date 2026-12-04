# 03 — Header "View Cart (N)" chip + home banner tagline replaces currency

Type: task
Status: resolved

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

## Answer

**A. The "View Cart (N)" chip**
- `crates/app/src/framework/page.rs`: `render_page` gains a
  `header_trailing: Option<Pre>` param — the 8th arg, so the settled-design
  `#[allow(clippy::too_many_arguments)]` — spliced into `.header-controls`
  **after** the `.lang-switch` element and **before** the office theme
  `<select>`. Office (`office_controller`) + landing (`home_controller`) pass
  `None`; every prior call site (incl. the `page.rs` shell tests) gains a
  `None`. New shell test
  `render_page_header_trailing_sits_after_the_lang_switch_in_the_header_controls`
  pins the after-the-lang-chip placement.
- `crates/app/src/shop/views.rs`: new `pub fn
  cart_header_button(lang, store, count) -> Pre` — the `.cart-chip` link
  (`href` = `cart_href(store)`), the `fa-cart-shopping` mark,
  `t(lang, "View Cart", "ดูตะกร้า")`, and the `({count})` parenthetical in the
  same muted color as the label (no separate badge / accent).
- `crates/app/src/shop/shop_controller.rs`: `ShopEnv::cart_count() -> usize`
  (sum of `qty` over `cart::load_lines(req, &slug)`; `0` when the store is
  absent) — the total-quantity rule, **including** the unavailable / delisted
  lines. `ShopEnv::render` passes
  `Some(views::cart_header_button(self.lang(), self.store.as_ref(), self.cart_count()))`
  as `header_trailing`, so the chip rides every `m=shop` full-page render
  (home / product / search / cart / checkout / order + the storefront 404
  arms), not the office or the landing.
- `crates/app/static/css/myshop.css`: `.cart-chip` = the `.brand` /
  `.lang-switch` bordered-chip treatment (`.7rem` / `--field-bg` /
  `--border-c` 1px / `--field-radius` / small padding + the hover accent on
  `--brand` + the `--brand`-coloured mark); no new tokens on the 35-token
  contract.

**B. The home banner: currency → tagline**
- `crates/app/src/shop/views.rs` `views::home`: the banner's
  `div.shop-currency { currency }` line is replaced by the store's tagline,
  rendered **only when non-empty** (`!s.tagline.is_empty()`) — an
  empty-tagline banner is just `store_name` (h1) + `business_name` (p), no
  blank / placeholder line. The currency still drives prices
  (`currency_of` + `fmt_price` untouched — the card / product / cart / order
  symbols are unchanged).
- `crates/app/static/css/myshop.css`: `.shop-currency` renamed →
  `.shop-tagline`; the old bold treatment dropped for a plain muted line
  matching the `business_name` `p` (`rgba(255,255,255,.85)`, small top
  margin).

**Pins** — `crates/app/tests/cgi_harness.rs`:
- `the_storefront_header_carries_the_view_cart_chip_after_the_lang_switch`
  (no-DB degrade: the chip after the lang switch, `(0)`, target drops `s=`).
- `the_storefront_view_cart_chip_is_store_scoped_on_the_live_census` (the
  live census's target is `?m=shop&c=cart&s=altura`).
- `the_view_cart_chip_is_storefront_only_not_on_office_or_landing`.
- `the_view_cart_count_is_the_total_quantity_including_the_delisted_lines`
  (drives a two-line bag through the `do_add` wire — total qty 5 — delists
  product 1 via the census, and pins the header count at `(5)` with the
  region's "No longer available" line; the census visibility is restored).
- `the_empty_tagline_home_banner_omits_the_tagline_line` (empties the census
  tagline through the ORM + restores; the banner is name + business name
  only).
- `the_default_store_home_pins_the_banner_and_the_first_eight_cards` re-pinned
  to the tagline (`class="shop-tagline">Everyday essentials…`), not the
  `THB` currency.
- `the_office_settings_do_save_validates_writes_and_flashes_both_wires`
  cross-surface check re-pinned to the tagline
  (`class="shop-tagline">Fresh papercraft and print`), not the `EUR`
  currency.

**e2e** — `e2e/specs/myshop.spec.ts` act 1: the banner's display line is the
tagline (not the currency code); the "View Cart (0)" chip's store-scoped
`href` + the click-through to the (empty) cart; and the per-request "View
Cart (1)" after the classic add-to-cart's full-page load.

**Gates** — all green: `cargo fmt --all -- --check`;
`cargo clippy --all-targets -- -D warnings`; `cargo test --workspace`.
`./deploy-myshop --smoke` 5/5 + Playwright e2e 6/6 against the freshly
deployed static binary.

## Comments

- 2026-12-04 — Implemented + resolved via `/implement`. Part A: the
  storefront header's "View Cart (N)" chip (the total-quantity count,
  including delisted lines, → `?m=shop&c=cart[&s=…]`) spliced **after** the
  language switcher via a new `render_page` `header_trailing` slot
  (storefront-only; office + landing pass `None`). Part B: the home
  banner's currency line replaced by the store's `tagline` (rendered only
  when non-empty; `.shop-currency` → `.shop-tagline`; the currency still
  drives prices). Two-axis `/code-review`: Spec — no findings; Standards —
  no hard violations (one doc-prose duplication trimmed). Pins + e2e
  updated and verified against the deployed binary; gates green.
