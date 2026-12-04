# MyShop PoC — port specification

**Status**: approved in the charting grill (2026-11-30); the effort's tickets are cut
from this spec and carry it forward.
**Effort**: `myshop-port` (wayfinder map to follow at `.scratch/myshop-port/map.md`)

## 1. Destination

A working `myshop.cgi` — a Rust true-CGI web program in this repo, built strictly on the
spider7 framework conventions — that recreates the core of the upstream application
(a Scala multi-tenant store-builder SaaS) on MySQL, as a proof of concept, at two levels:

- **Storefront** (customer-visible): five demo stores in one database, each rendering
  one of the five upstream "Standard" store themes (pinned per store, not visitor-
  selectable). Browse (home, all products, product detail, search), cart, checkout
  with no real payment (orders land as pending / unpaid), and order lookup.
- **Back office** (shop-owner level): store settings (info + the store's theme picked
  from the available list), product management (list / create / edit / delete), all in
  one spider7-style UI with **light and dark** themes, visitor-switchable. No
  authentication at either level.
- Looks and behaves like `spider7.cgi` (same shell, same routing convention, same
  static-asset and delivery model), branded **MyShop**, with simplified styling.
- Served by local Apache at `/myshop/myshop.cgi`; fully static ELF binary; local
  MySQL over the unix socket; demo data seeded by the mock crate.

**Success criteria**: e2e happy paths pass against the installed binary — storefront
(load themed home → add to cart → checkout → order confirmation) and back office
(change store theme → storefront re-renders in that theme; create product → it appears
in the shop); spawn/live-DB suites green; `deploy-myshop --smoke` passes; zero
source-app brand strings in the repo.

## 2. Evidence base

### Source app (`/home/fg/dev/tonkla/<upstream>`)

- Hand-rolled Scala 3.3.8 / Java 21 on the JDK `com.sun.net.httpserver`; Postgres +
  HikariCP; Stripe; S3. Not a framework app.
- Multi-tenant SaaS: platform/landing + owner console ("My Business") + public
  storefront per store at `/sites/{slug}` (`StoreLookRoutes.scala`).
- Storefront is a client-side JS theme engine: two HTML shells
  (`base-store.html` / `theme-store.html`) with store JSON inlined; a JS engine renders
  StoreBlocks layouts. 5 "Standard" themes (`altura`, `sundial`, `pepita`, `hedgerow`,
  `kinema` — `StoreLook.scala:885-904`), each a CSS + `.mjs` pair under
  `src/main/resources/web/themes/engine/atelier/`.
- Core catalog/order data: `public.external_*` + `products`; authoritative DDL in
  `app/src/test/resources/schema.sql`.
- Auth (browser sessions, Google OAuth, per-store shopper accounts) and payments
  (Stripe webhooks/Elements) are all out of the PoC (see §3.3).
- Order numbers have the shape `ST-XXXXXXXXXXXX`.

### Target framework (`/home/fg/dev/spider7`)

- Rust workspace, sync `mysql = "28"` over unix socket `/run/mysqld/mysqld.sock`;
  ORM in `crates/common/src/database/` (field descriptors → DDL, `RegularTable`/`View`,
  `create_all_tables`/`drop_all_tables`; **no migration framework**).
- True CGI (ADR-0001): env + stdin → `AppRequest` → module routers on `m`/`c`/`a`
  params (ADR-0005) → `AppResponse::{Html, Redirect, Binary}` → stdout; unknown `m` →
  404 HTML; trailing `<!-- stats: … -->` comment; logging to stderr.
- Htmx-aware responses (ADR-0008): fragments for in-place swap,
  `200 + Set-Cookie + HX-Redirect` for navigation; classic wire byte-identical.
- Page shell: `crates/app/src/framework/page.rs` (maud) — `.site-header` with brand,
  8-theme `html[data-theme]` token system in a single hand-written
  `static/css/spider7.css` (35-token contract), vendored htmx 2.0.11, Font Awesome
  6.5.1, Inter + Noto Sans Thai, theme IIFE, `spd7_lang` switcher, flash hook.
- OnDisk sessions (cookie `spd7`, `SPIDER7_SESSIONS_DIR`), env prefix `SPIDER7_*`.
- `deploy-app`: fully static unstripped ELF (`-static`, DWARF kept for the memory
  guard's symbolized backtrace, ADR-0006) + rsync of `static/` + 5-check smoke.
- Test data: mock crate is the single source (ADR-0011) — `generate()` = production
  guard → drop-all → DDL → census seed; spawn-based CGI harness pins wire bytes;
  live-DB tests skip gracefully when the socket is down; Playwright e2e
  (`@playwright/test ~1.63`, cached chromium, serial) against real Apache.
- Gates: `cargo fmt --check`, `clippy --all-targets -- -D warnings`, `cargo test`;
  `unsafe_code = "forbid"` (exception: the binary's `allocator.rs`).
- Prior art: `.scratch/web-port/map.md` (built `app.cgi` from the same framework; its
  standing preferences are the convention list myshop inherits, re-prefixed).

### Environment (verified on this box)

- rustc/cargo 1.99.1.
- MySQL 8.0.46: unix user `fg` over socket, no password (`root` is denied);
  `myshop` / `test-myshop` databases to be created.
- Apache running; `spider6.conf` (enabled) carries `ExecCGI`; `/opt/www/{spider4,
  spider6, spider7}` exist — `myshop` will slot alongside.

## 3. Scope

### 3.1 Storefront routes (`m=shop`; store selected by `s=<slug>`)

| c / a | Page / action |
|---|---|
| `c=home` (default) | Store home: themed banner (store name, logo, description) + the two-tab bar (myshop-ui 01) — the default (absent / unknown `&tab=`) is the featured products grid; `&tab=all` is the one-shot all-products list |
| `c=products` | *(retired, myshop-ui 01)* absorbed into the store home's "All products" tab (`c=home&tab=all`) — old URLs 302-forward there. (Was: all products, visible, by sort_order; the simple one-shot list — dynamic-table chunking per ADR-0010 if volume warrants.) |
| `c=product` + `id` | Product detail: image, name, description, price, add-to-cart |
| `c=search` + `q` | Search: SQL `LIKE` over name + description within the store, reuses the products view |
| `c=cart` | Cart view: lines, qty +/-, remove, totals, checkout CTA |
| `c=cart` + `do_add` / `do_remove` | POST actions, htmx-aware (ADR-0008) — cart mutates in place |
| `c=checkout` | Checkout form: name, email (no auth). **No payment step** |
| `c=checkout` + `do_place` | POST: validate, create `orders` + `order_items` (+ `checkout_sessions`), clear cart, redirect to `c=order` |
| `c=order` + `num` | Order confirmation / lookup by order number: status, items, totals, *payment pending* banner |
| `c=media` + `id` | `Binary` CGI response: product image bytes (`Content-Type` from media row) |

Store selection: `s=<slug>`; absent or unknown → the **default store** (first seeded,
deterministic). A store with no theme-settings row falls back to the `default` palette.

### 3.2 Back-office routes (`m=office`; same `s=<slug>` store selector + switcher)

| c / a | Page / action |
|---|---|
| `c=home` (default) | Office landing: store switcher, links to settings and products |
| `c=settings` | Store settings form: store name, tagline, business name, currency, support email |
| `c=settings` + `do_save` | POST: validate, save, flash |
| `c=themes` | Theme picker: the available store themes with palette swatches; selecting one saves `theme_settings` for the store |
| `c=products` | Product list for the store (image, name, price, visibility, sort order) |
| `c=products` + `do_new` / `do_save` / `do_delete` | Product create / edit / delete (create also generates its placeholder image row in `storefront_media`) |

Framework defaults: absent `m`/`c`/`a` → `m=home` landing (MyShop wordmark, links into
the default store's storefront and the office); unknown `m` → 404 HTML page.

### 3.3 Out (explicit)

- Collections, gift cards, blog, policies, custom pages, product reviews, QR table
  ordering, newsletter signup, analytics/visit endpoints.
- All authentication: platform login/signup, Google OAuth, owner sessions, per-store
  shopper accounts. The OnDisk session exists **only** to carry the cart.
- All payments: Stripe (elements, webhooks, manual payments), subscription/billing
  machinery. Orders are placed directly with `payment_status = 'unpaid'`
  (source fidelity per research 01).
- Platform/landing pages (the source app's marketing site), the rest of the owner console
  (dashboard, profile, store builder, billing), translations service, email campaigns.
- Shipping: `external_order_shipping` is not ported; checkout captures name + email
  only.
- The `api` (JSON CGI) product, `spider-mock` CLI crate, and spider7's bank/fo domain
  modules.
- the source app's JS theme engine (StoreBlocks), view-transition/spring animation CSS,
  premium/core theme sets.

## 4. Architecture

### 4.1 Repo layout (four-crate mirror of spider7, ADR-0002)

```
/
├── Cargo.toml            # workspace: common, core, app, mock (+ spider7-style lints)
├── .cargo/config.toml    # build.jobs = 1, RUST_TEST_THREADS=1 (spider7 parity)
├── CODING_STANDARDS.md   # adapted from spider7 (port discipline, gates, cadence)
├── crates/
│   ├── common/           # copied wholesale from spider7 (database ORM, framework,
│   │                     #   misc — the whole "basic libraries" layer)
│   ├── core/             # adapted: coreutils (site/DB resolution re-keyed to myshop)
│   │                     #   + models/shop (the §5 table descriptors & domain types,
│   │                     #   storefront and office)
│   ├── app/              # the myshop.cgi binary: framework/ (spider7's app-framework,
│   │   ├── src/          #   re-prefixed), home/ (landing), shop/ (storefront),
│   │   │                 #   office/ (back office), main.rs, allocator.rs
│   │   └── static/       # css/myshop.css, htmx(.min).js, fontawesome/, fonts/
│   │                     #   (inter + noto-thai), logo assets
│   └── mock/             # MockMyshop: ADR-0011 single source of demo data
├── e2e/                  # Playwright (gitignore pattern already in place)
├── deploy-myshop         # build + verify-static + install + smoke (modeled on deploy-app)
└── docs/                 # agents/ (done), adr/ (grows as decisions land), porting notes
```

No code sharing with spider7: everything is copied into this repo; spider7 stays
untouched. Library stack is identical (workspace deps: serde, chrono, regex,
indexmap, rust_decimal, base64, md5, mysql 28, image 0.25, maud 0.27 in `app`).

### 4.2 CGI execution model (inherited, re-prefixed)

- One process per request; `REQUEST_METHOD`/`QUERY_STRING`/`CONTENT_*` from env, body
  from stdin; headers + body to stdout; logging to stderr; `<!-- stats: … -->` trailer.
- Routing on `m`/`c`/`a` (+ `s` for store, per §3.1–3.2). Absent or empty params
  default to home (web-port ticket 08 behavior); present-but-unknown `m` → 404 HTML.
- `AppResponse::{Html{status,body,set_cookie,hx_redirect}, Redirect, Binary}` —
  `Binary` is what the media route uses.
- Htmx contract (ADR-0008) applies to cart actions and office forms; classic wire
  stays identical for no-JS.
- Env prefix `MYSHOP_*` throughout: `MYSHOP_DB_NAME`, `MYSHOP_TEST_DB_NAME`,
  `MYSHOP_SESSIONS_DIR`, `MYSHOP_SEND_MINIFIED_LIBS`.

### 4.3 Site / DB resolution

- Single site: the local box. `HTTP_HOST` resolution reduced to one site entry
  (production db `myshop`); `MYSHOP_TEST_DB_NAME` / `MYSHOP_DB_NAME` env overrides
  ahead of the site name (spider7 `DbConfig::test` pattern).
- Socket `/run/mysqld/mysqld.sock`, user `fg`, empty password (local
  `auth_socket`); `production` flag gates drop/recreate.

### 4.4 Sessions

- OnDisk store, cookie `mshop` (lang cookie `mshop_lang`), default dir
  `/opt/www/myshop/sessions` (created by deploy), override `MYSHOP_SESSIONS_DIR`.
- Session content: cart lines only. No auth; flash messages use the framework `flash`
  bag. Office theme preference (light/dark) is **browser-local** (localStorage,
  spider7 mechanism), not session state.

### 4.5 Page shell & rendering

- maud fragments spliced into the adapted `page.rs` shell, with per-surface chrome:
  - **Storefront**: MyShop wordmark (typographic: Inter 600 + Font Awesome
    `fa-bag-shopping`), `en`/`th` switcher, store name as the current-context label.
    No theme select (the store's theme is fixed — see §4.6).
  - **Office**: MyShop wordmark, **light/dark theme select** (localStorage,
    spider7's theme IIFE mechanism), `en`/`th` switcher, store switcher.
  - **Landing** (`m=home`): the wordmark + a bordered directory of the published
    stores (each a whole-row link to that store's storefront home, showing
    `store_name` + `tagline`) + a link into the office; the no-DB / empty
    degrade is the directory's empty-state line (ticket 17).
  - The `.site-header` wordmark is a compact home-link chip (myshop-ui 02;
    the language-switcher's bordered-chip treatment) → the app's home
    (`?m=home&c=home&a=home`), on every surface.
- Login/logout chrome dropped. Bank/fo-specific shell parts (sidebar accordion,
  module launcher) dropped; the launcher-card grid pattern is reused for the home
  featured-products section.
- All new copy exists as `t(lang, en, th)` pairs; Thai renders through the vendored
  Noto Sans Thai.

### 4.6 Themes (ADR-0001)

- Mechanism: `html[data-theme]` token blocks in one hand-written `myshop.css`
  (spider7's 35-token contract), plus the theme IIFE (localStorage persistence,
  applied pre-paint) where a surface offers a choice.
- **Storefront themes** — pinned per store from `theme_settings.theme_key`, no visitor
  override. Blocks: the five upstream Standard keys — **altura, sundial, pepita,
  hedgerow, kinema** — each derived from the accent palette in
  `<upstream>/…/web/themes/engine/atelier/<key>.css` (tokens extracted by
  research ticket 02), plus a `default` house palette (spider7's light standard set)
  as the fallback for a store with no settings row.
- **Office themes** — two: `default` (light) and `dark` (spider7's std-dark token
  set), visitor-switchable via the office header select.
- the source app's JS StoreBlocks engine, per-theme font CDN machinery, and the
  premium/core theme sets are dropped.

### 4.7 Styling

- One hand-written `static/css/myshop.css` (adapted from `spider7.css`): keep the
  token contract, `.card`, `.btn-primary`, `.field`, list-table region, launcher grid;
  drop bank/fo-specific rules; no Tailwind; no elaborate animation.
- Vendored assets: htmx 2.0.11 (min/unmin + `MYSHOP_SEND_MINIFIED_LIBS`), Font
  Awesome 6.5.1, Inter + Noto Sans Thai woff2. Logo: typographic wordmark in the
  header + a basic generated PNG mark (favicon + og image). No source-app brand assets.

## 5. Data model — MySQL `myshop` (test: `test-myshop`)

Faithful minimal port of the eight upstream core tables (DDL source of record:
`schema.sql`), re-typed for MySQL via the ORM's table descriptors. Renamed by
dropping the `external_` / `public.` artifacts; columns referencing out-of-scope
tables are dropped (flagged ↓). Column types: `numeric(20,0)` → `BIGINT`,
`numeric(15,2)` → `DECIMAL(15,2)`, `varchar(n)` → `VARCHAR(n)`, `text` → `TEXT`,
`timestamp` → `DATETIME`, sequences → `AUTO_INCREMENT`, unique constraints kept.

| table (MyShop) | upstream source | columns kept | dropped ↓ |
|---|---|---|---|
| `stores` | `external_stores` | id, store_name, tagline, store_slug (UNIQUE), business_name, support_email, currency, status, plan_key, subscription_status, setup_completed, published_at, created_at, updated_at | owner_user_id (→ `users`) |
| `products` | `products` | id, product_id, name, description, price `DECIMAL(15,2)`, billing, image, file, created_at, updated_at | seller_id (→ `users`) |
| `store_products` | `external_store_products` | id, store_id, product_id, is_visible, sort_order, external_slug, seo_title, seo_description, created_at, updated_at; UNIQUE(store_id, product_id), UNIQUE(store_id, external_slug) | — |
| `storefront_media` | `external_storefront_media` | id, store_id, slot, storage_key (UNIQUE), original_name, mime_type, byte_size, width, height, sha256, alt_text, deleted_at, created_at, updated_at | — |
| `orders` | `external_orders` | id, store_id, order_number (UNIQUE), status, payment_status, delivery_status, currency, subtotal_minor, total_minor, customer_email, customer_name, paid_at, created_at, updated_at | customer_id (→ `external_customers`), stripe_payment_intent_id |
| `order_items` | `external_order_items` | id, order_id, product_id, product_name, billing_type, quantity, unit_price_minor, line_total_minor, delivery_file_key, created_at | — |
| `checkout_sessions` | `external_checkout_sessions` | id, store_id, order_id (UNIQUE), provider (default `'manual'`), public_token_hash (UNIQUE), status, expires_at, created_at, updated_at | provider_session_id, provider_payment_id (+ their uniques) |
| `theme_settings` | `external_theme_settings` | id, store_id (UNIQUE), theme_key, design_status, settings_json, sections_json, created_at, updated_at | — |

Write paths: **storefront** inserts `orders`, `order_items`, `checkout_sessions`;
**office** writes `stores`, `products`, `store_products`, `storefront_media`,
`theme_settings`. Everything is read at both surfaces.

Notes:

- **Price units**: upstream keeps `products.price` in major units
  (`DECIMAL(15,2)`) but all order amounts in minor units. The port keeps that
  split and converts at checkout (faithful quirk, pinned by a unit test).
- **Product → image link**: `products.image` carries
  `storefront-media:<media row id>` (source semantics per research 01, not the
  `storage_key`; one media row per product, `slot = 'product'`); the detail page
  resolves the row id via `storefront_media` and renders the `c=media` route URL.
- `orders`/`order_items` are seeded read-only; the app only inserts.
- `theme_settings.settings_json`/`sections_json` are ported but unused by the
  server (kept for faithfulness; seed NULL or `{}`).

## 6. Demo data (MockMyshop, ADR-0011)

`MockMyshop::generate(&mut db)` = production guard → `drop_all_tables` → DDL →
census, on any open non-production schema:

- **5 stores**, one per Standard theme; slug = theme key
  (`altura`, `sundial`, `pepita`, `hedgerow`, `kinema`), demo store names, mixed
  `THB`/`USD` currencies, `status = 'published'`; each with a `theme_settings` row
  pinning its theme.
- **~24 products per store**: deterministic names/descriptions/price ranges
  (en copy), each with one `storefront_media` row whose **image bytes are generated
  PNGs** (the `image` crate: deterministic per-product palette/gradient, 640×480),
  `mime_type = image/png`.
- **5 seeded orders** (varied `order_number`s, `payment_status` unpaid/paid mix)
  so the order-lookup page is demoable without a fresh checkout.
- Order numbers: `ST-` + 12 random uppercase hex chars (the exact source format,
  research 01 — it is format, not branding).

## 7. Deployment & environment

- Databases: `CREATE DATABASE myshop; CREATE DATABASE test-myshop;` (socket, user
  `fg`) — one-time, task ticket 04.
- Apache: `/opt/www/myshop/{myshop.cgi, static/}`; a `myshop` dir block with
  `+ExecCGI` on the existing vhost conf (spider7's block is the template).
- `deploy-myshop`: `cargo rustc --release -p app --bin myshop` with the
  ADR-0006 static flag set (`+crt-static`, `relocation-model=static`,
  `link-args=-static`, `debuginfo=2`, `strip=none`); verify "not a dynamic
  executable" via `file`; install binary + rsync `static/` (delete); create sessions
  dir; `--smoke` with five checks adapted from `deploy-app`:
  1. no-DB 404 for `m=bogus`
  2. storefront home + office pages' asset links resolve against the installed static tree
  3. media route returns the seeded PNG bytes + correct `Content-Type`
  4. live office theme-save and storefront `do_place` checkout against `test-myshop` via the socket (throwaway `MYSHOP_SESSIONS_DIR`)
  5. memory-guard trip → exit 101 with a symbolized `myshop` frame

## 8. Test strategy (spider7 conventions, re-prefixed)

- **Unit**: table-descriptor DDL pins, price major→minor conversion, order-number
  generation, cart invariants (qty bounds, totals), search SQL, office validation.
- **Spawn harness**: built binary as a subprocess with synthetic env; exact wire
  bytes pinned per route — landing, storefront home (default store + per-store),
  products, product, search, cart add/remove (classic + htmx shapes), checkout
  place, order, media (binary), lang switch, store theme pin, office light/dark pin,
  settings save, theme pick, product create/edit/delete, unknown-`m` 404,
  absent-param home defaulting.
- **Live-DB**: against `test-myshop` (MockMyshop seed); graceful skip when the
  socket is down.
- **Playwright e2e** (`e2e/`): `@playwright/test ~1.63` zero-download pin, serial /
  no retry / no webServer; specs run against the **installed** binary via local
  Apache after `deploy-myshop --smoke`; reachability probe `test.skip`s when Apache
  is down. Spec acts: storefront happy path (themed home → add to cart → checkout →
  order page), office acts (theme pick → storefront re-renders in the new theme;
  product create → appears in the shop), light/dark office toggle persistence,
  en/th switch, media image visible.
- **Gate**: `cargo fmt --all -- --check`, `cargo clippy --all-targets -- -D
  warnings`, `cargo test --workspace` (pre-commit guardrail, spider7 parity);
  commit cadence `feat(…)` → `test(…)` → `docs(…)` per ticket.

## 9. Resolved decisions (charting grill)

1. **Destination shape** — the map carries execution into it: decision *and* task
   tickets; task tickets are worked via `/implement ticket NN in myshop-port`.
2. **Storefront scope** — home, products, product detail, search, cart, checkout
   (pending), order lookup; everything else out (§3.3).
3. **Multi-store + routing** — 5 seeded demo stores, `s=<slug>` param with a
   deterministic default store; spider7-style `m`/`c`/`a` param routing.
4. **Theme model** — two-level: storefront themes are store attributes, pinned in
   the back office from the copied list (5 upstream Standard + `default` fallback),
   no visitor override; the office offers light + dark, visitor-selectable
   (localStorage). ADR-0001.
5. **Schema** — faithful minimal port of the 8 core tables (§5); `external_`
   prefixes dropped; out-of-scope FK columns dropped.
6. **Checkout fields** — name + email only (no shipping table).
7. **Language** — EN/TH chrome at both surfaces (switcher ships with the copied
   framework); demo content English-only.
8. **Delivery** — fully static `myshop.cgi` ELF + Apache-served `static/` tree under
   `/opt/www/myshop`; `deploy-myshop` modeled on `deploy-app`.
9. **Crate shape** — four-crate mirror of spider7 (common/core/app/mock). ADR-0002.
10. **Back office** — full settings office: store settings + theme picker +
    product CRUD; no auth; unauthenticated direct access via `m=office`.
11. **Product images** — mock/office-generated deterministic PNGs in
    `storefront_media` (no uploads, no new dependencies).
12. **Fresh-order statuses** — `status='pending'`, `payment_status='unpaid'`,
    `delivery_status='pending'` (source values per research 01).
13. **Product → image reference** — `products.image` =
    `storefront-media:<media row id>` (source semantics per research 01).
14. **Cart storage** — the source keeps the cart in per-slug browser localStorage;
    the port deliberately carries it in the server-side OnDisk session instead
    (spec §4.4) — a conscious deviation pinned by the research findings.
