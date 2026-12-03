Type: wayfinder:map

# MyShop port (upstream → Rust CGI) — wayfinding map

## Destination

A working `myshop.cgi` — a Rust true-CGI program built strictly on the spider7
conventions — that recreates the upstream core at two levels: a customer-facing
**storefront** (browse / cart / checkout / order lookup across five demo stores,
each pinned to one of five ported upstream themes, no visitor theme override) and a
no-auth **back office** (store settings, theme picker, product CRUD, light + dark).
MySQL `myshop` / `test-myshop` over the local socket; fully static ELF served by
local Apache at `/myshop/`; demo data from the mock crate. The single source of
truth for scope, routes, schema, theming, deploy, and tests is
`.scratch/myshop-port/spec.md`.

## Notes

- **Domain**: proof-of-concept port. Source app: `/home/fg/dev/tonkla/<upstream>`
  (Scala/Postgres, hand-rolled HTTP). Framework: `/home/fg/dev/spider7`
  (Rust true-CGI/MySQL). No code sharing between the projects — copy what is needed
  into this repo; the source trees stay read-only.
- **Spec**: read `.scratch/myshop-port/spec.md` before working any ticket; it is
  authoritative where this map is terse.
- **Skills**: `tdd` (spawn/live-DB pins with the feature), `code-review`,
  `domain-modeling` (the root `GLOSSARY.md` is live — use its terms), `research`,
  `prototype` (only if visual fidelity needs a fidelity check).
- **Standing preferences (locked in the charting grill, 2026-11-30)**:
  - **True CGI** (spider7 ADR-0001): env + stdin → `AppRequest` → `m`/`c`/`a` module
    routers → `AppResponse::{Html, Redirect, Binary}` → stdout; absent/empty
    `m`/`c`/`a` default to home; present-but-unknown `m` → 404 HTML; `<!-- stats: … -->`
    trailer; logging to stderr.
  - **Routing**: `m`/`c`/`a` + `s=<slug>` store param; storefront `m=shop`, back
    office `m=office`, landing `m=home` (spec §3.1–3.2).
  - **Crate shape**: four-crate mirror — `common` copied wholesale, `core` adapted
    (re-keyed coreutils + `models/shop`), `app` = the `myshop` binary
    (framework + home + shop + office + static), `mock` = `MockMyshop` (ADR-0002).
  - **DB**: MySQL over `/run/mysqld/mysqld.sock`, user `fg`, no password;
    `myshop` production / `test-myshop` test; `MYSHOP_DB_NAME` /
    `MYSHOP_TEST_DB_NAME` overrides; schema = ORM DDL from table descriptors, no
    migration framework (spec §5: the faithful 8-table port).
  - **Themes** (ADR-0001): storefront themes are store attributes pinned in
    `theme_settings` (five upstream Standard keys + `default` house fallback, no
    visitor select); the office offers light + dark, visitor-selectable via
    localStorage. One hand-written `myshop.css` on spider7's 35-token contract.
  - **Sessions**: OnDisk, cookies `mshop` / `mshop_lang`, dir
    `/opt/www/myshop/sessions` (`MYSHOP_SESSIONS_DIR`); cart only, no auth.
  - **HTML/JS**: maud fragments; vendored htmx + ADR-0008 htmx-aware responses;
    EN/TH chrome via `t(lang,en,th)`; demo content English-only.
  - **Delivery**: fully static unstripped ELF (spider7 ADR-0006 flag set) +
    `/opt/www/myshop/static/` via Apache `+ExecCGI`; `deploy-myshop` modeled on
    `deploy-app` with five smoke checks (spec §7).
  - **Tests**: `MockMyshop` census is the single source of test data (spider7
    ADR-0011); spawn harness pins wire bytes; live-DB tests skip gracefully when
    the socket is down; Playwright e2e in `e2e/` (`@playwright/test ~1.63`
    zero-download pin, serial) against the installed binary (spec §8).
  - **Gates**: `cargo fmt --check`, `clippy --all-targets -- -D warnings`,
    `cargo test`; `unsafe_code = "forbid"` except the binary's `allocator.rs`;
    commit cadence `feat(…)` → `test(…)` → `docs(…)` per ticket.
- **This effort carries execution into the map**: the `task` tickets are
  build/port steps, worked via `/implement ticket NN in myshop-port`.
- **New scope (tickets 16–17, cut 2026-12-04)**: the landing (`m=home`) becomes
  a bordered directory of the published stores (each a whole-row link to that
  store's storefront home, showing `store_name` + `tagline`); a `stores.tagline`
  column (`varchar(160) not null default ''`) is added and seeded in the census;
  the office `c=settings` form gains the tagline field. Ticket 16 is the schema
  + census foundation; ticket 17 is the landing directory + the office field
  (blocked by 16).

## Decisions so far

<!-- one line per closed ticket: gist + link; research tickets 01–03 resolve on
     throwaway research/<name> branches, pointers land here as their findings merge -->

- [01 — upstream storefront semantics: cart, checkout, order, media, search](issues/01-storefront-semantics.md): cart is browser localStorage keyed per slug (no TTL, qty 1–99, minor-unit totals); order numbers are `ST-` + 12 random uppercase hex chars, fresh orders `pending`/`unpaid`/`pending`; `checkout_sessions` is legacy (provider default `stripe`, 1 h expiry); major→minor conversion happens at payload build and is re-verified at placement; `products.image` references the media row id (not storage_key), slots `product`/`logo`/`cover`/`blog`, w240/480/800 variants droppable; search is client-side substring over the shipped product list; home = hero banner + first-8 featured grid; order lookup authenticates by the unguessable ST- key alone.
- [02 — upstream Standard theme palettes: extract the design tokens](issues/02-theme-palettes.md): all five are light, zero-shadow, ink-accented (only pepita is chromatic, coral #c2410c); per-theme 35-token tables extracted with flags for gaps (no display-font, secondary-accent, product-stage, or dark-band token in spider7).
- [03 — Spider7 office/back-office UI patterns: the reference for m=office](issues/03-spider7-office-patterns.md): product list on the shared `dynamic_table` chunk contract (a ~24-row set renders fully in one request) and office forms on the `banks_controller` shape — classic POST, in-view error box, one-shot flash + redirect; htmx/`View<P>` only where ADR-0008/0003 apply.
- [04 — Provision the databases and Apache deployment target](issues/04-databases-and-apache.md): `myshop` / `test-myshop` databases exist as `fg` over the socket (empty — no tables); `/opt/www/myshop/{,sessions,static}` exist, `fg`-owned, with a proof-only `static/placeholder.txt`; Apache target is the user-provided dedicated vhost `sites-enabled/myshop.conf` (`ServerName myshop` → 127.0.0.1, `DocumentRoot /opt/www/myshop`, `+ExecCGI` + `AddHandler cgi-script .cgi`) — placeholder serves 200 and a throwaway CGI probe confirmed execution; `spider6.conf` is unmodified; e2e host pin (ticket 15) follows `http://myshop/`.
- [05 — Framework skeleton: copy the spider7 framework into the myshop workspace](issues/05-framework-skeleton.md): the four-crate workspace is live — `common` copied wholesale (ORM: `RegularTable`/`View`/`DbConfig::test`, entry point `common::database`); `core`'s `coreutils` re-keyed to the single site (`MyshopSite::Local`, `MYSHOP_DB_NAME`/`MYSHOP_TEST_DB_NAME` env overrides ahead of the site name); `app` is the re-prefixed spider7 framework (`mshop`/`mshop_lang` cookies, `/myshop/static/`, `myshop-table*` markers, sessions at `/opt/www/myshop/sessions`) with the bank/fo modules dropped and a minimal `home` landing (wordmark + store/office links) — the re-prefix contract is pinned by 9 spawn tests + the memory guard + the static-tree guard, and the landing renders through the shared `render_page` shell (8-option theme select, placeholder `myshop.css`) that ticket 08 reshapes.
- [06 — MyShop data model: the eight table descriptors (core/models/shop)](issues/06-data-model.md): `models/shop` implements all eight spec §5 tables (one module each: `*_table()` descriptor + domain type + byte-for-byte DDL pin), dropping exactly the six out-of-scope reference columns; typing resolved spec-authoritative — `numeric(20,0)`/source `bigint` → new `BigIntField` (`BIGINT` DDL on the ORM's `i32` `Value::Int` pipeline, matching `decode_row`'s live-bigint mapping) while source plain `integer` stays `INT` (`products.id`, `store_products.product_id`, `order_items.product_id`); source composite uniques on `store_products` are app-level via `StoreProduct::validate` (`has_duplicates`, the spider7 bank pattern); `products.image` carries `storefront-media:<media row id>` (spec §5 note over the ticket body's stale `storage_key` line; seam: `product::image_reference`/`image_reference_id`); `checkout_sessions.provider` default re-keyed `'stripe'`→`'manual'` and `theme_settings.theme_key` default `'<upstream>-default'`→`'default'`; major↔minor price conversion in `price.rs` (upstream `PublicCart.price` semantics: exact ×100, no rounding, ceiling `MAX_MINOR = 9007199254740991`, `Option<i64>` while the ORM pipeline is `i32`); `ShopDatabase` registry = spec §4.3 single site (`myshop`, production-gated) + the 8 tables; live-DB `create_all_tables`/`drop_all_tables` round-trip verified on `test-myshop` (empty afterwards); full Answer in the ticket.
- [07 — MockMyshop: the demo census (ADR-0011 single source of test data)](issues/07-mock-census.md): `MockMyshop::generate` (crates/mock, spider7 shape: production guard → drop → DDL → transactional census) seeds the spec §6 demo data on any open non-production schema — `test-myshop` is left **seeded** afterwards (the live-test pre-state for 09–13): 5 published stores (slug = theme key, THB×3/USD×2 mixed; the first seeded, `altura`, is the default store per §3.1), 120 products (24/store, clean two-decimal majors = exact ×100 minors) each with a `product`-slot media row + listing, 5 orders (`ST-`+12 uppercase hex, 3-unpaid/2-paid, `status` always `'pending'` — source vocabulary, payment flips `payment_status` alone), one manual `checkout_sessions` row per order. **No blob column**: the 640×480 demo PNG is a pure function of `storage_key` — `mock::image::product_image_bytes` (FNV-1a → splitmix64 accent + disc over a gradient; self-contained NIST-pinned `sha256_hex`) — the stored `sha256`/`byte_size` pins stay authoritative; tickets 09 (`c=media` route) and 13 (office product create) reuse that generator. Census is byte-identical across `generate` runs (drop + recreate resets ids; no `Utc::now()`), pinned by `crates/mock/tests/census_integration.rs` (graceful skip when the socket is down).
- [08 — Page shell, theming, and MyShop branding](issues/08-page-shell-themes-branding.md): `myshop.css` carries seven self-contained `html[data-theme]` blocks over the 35-token contract (`default` = spider7 light standard = house palette, `dark` = spider7 std-dark, the five upstream palettes off the research-02 tables; the token-gap calls are documented in the file header) + the kept components incl. the `myshop-table*` list-table region; `render_page` reshaped to a per-surface `PageShell` (`Storefront { store_name }` / `Office` / `Landing`) with the store's pinned theme server-rendered as `data-theme` (no select/IIFE on the storefront) and the office light/dark select + the spider7-mechanism head IIFE (localStorage persistence, pre-paint application, first-visit `matchMedia` fallback, `storeSwitch` wiring); `framework::store_context` holds the shared `s=` glue (`open_db`/`resolve_store`/`theme_key`/`published_stores`, `Store::find_by_slug`/`published`/`default_store` added); thin shop/office `c=home` shells + 404 arms until 09/12; MyShop wordmark + generated PNG mark (favicon 64 / og 512, `examples/gen_logo.rs`) + `og:site_name`, zero source-app brand strings; display font decided Inter/Noto-only with per-theme weight/tracking tweaks (ADR-0003; the token-gap calls and the full reasoning are in the ticket's Answer); pinned by 7 spawn tests (incl. the live per-store `test-myshop` theme pin with graceful socket skip) + the static-tree token/marker/PNG/gate tests.

- [09 — Storefront pages: home, products, product, search, media](issues/09-storefront-pages.md): the `shop` read surface per §3.1 — `s=` absent/unknown → the default store (`altura`), every inter-page link carries `&s=<slug>`; `c=home` banner + first-8 featured launcher-card grid (empty-state degrade); `c=products` the simple **one-shot** `myshop-table*` list (research-03: 24 rows < ADR-0010 CHUNK_SIZE 50; dynamic-table machinery held for the office product list, ticket 13); `c=search` one store-scoped `store_products ⋈ products ⋈ storefront_media` round-trip, `LIKE` over name+description with two-layer escaping (`LIKE`-pattern layer then the framework `qs` SQL-literal layer) — the schema `utf8_general_ci` collation makes it case- and diacritic-insensitive, the deliberate improvement over the source's client-side match (research 01(d)); `c=product` detail with the store-currency price (`shop/format.rs`, symbol-prefixed verbatim major) and the add-to-cart CTA targeting `?m=shop&c=cart&a=do_add&id=<pid>&s=<slug>` (ticket 10 reads the same params); `c=media` serves `AppResponse::Binary` (row `mime_type` + the re-derived bytes; unknown id → the binary 404) — **the ticket-07 generator moved to `core::models::shop::product_image`** (byte-identical; `mock::image` re-exports it; `core` gains `image = { workspace = true }`, the spider7 core-carries-image precedent; ADR-0011 keeps mock app dev-only) so prod + ticket 13 reach it without the mock; pinned by six live-census spawn pins (home default/per-store/unknown-s fallback, products 24-row order, search hit/case/miss/scope, product detail + 404 arms, media bytes == `product_image_bytes("media/altura/product-00.png")` == the stored `sha256`/`byte_size`) + the catalog SQL byte-pins + the no-DB degrade unit tests.
- [10 — Cart: session-based, htmx-aware](issues/10-cart.md): the cart lives in the OnDisk session bag, module `"shop"`, **one key per resolved store slug** — `cart_<slug>` = `pid:qty,…` (no TTL; guest session on first write; no write-time prune, a delisted line renders the "no longer available" shape and stays out of the totals; first-occurrence dedup on parse) — with `do_add` (GET pinned CTA unchanged + POST steppers: absent `qty` increments capped 99, present clamps 1–99 upserts; unknown product → flash, no line) and `do_remove` (id-only: absent/`≤0` `qty` drops, positive sets-if-present); the ADR-0008 wire = htmx 200 + exact `Set-Cookie: mshop=<id>; Path=/; HttpOnly` + the `#cart-region` fragment alone vs classic 302 `?m=shop&c=cart&s=<slug>` + same Set-Cookie; money math is the single `cart::line_minor` seam (`major_to_minor × qty`) feeding row cells + `cart::subtotal_minor`, displayed via the store-currency `fmt_price`; the checkout CTA targets `?m=shop&c=checkout&s=<slug>` (ticket 11); pinned by six live-census spawn pins (classic add wire + followed page, htmx fragment swap, qty bounds/cap/remove, USD minor totals, per-store scoping + foreign-add flash, unknown-product flash) + the cart module's unit pins.
- [11 — Checkout and order pages](issues/11-checkout-and-orders.md): the storefront's only write surface — `do_place` is **one `Database::transaction` across `orders` + `order_items` + `checkout_sessions`**: the major→minor unit prices re-derived at placement from the *current* catalog (research 01(b)), the `order_number` = `ST-` + 12 uppercase hex (a splitmix64 stream seeded from system-time nanos XOR pid — no dep beyond `std`, unguessable per the `UNIQUE(order_number)` constraint; `core::models::shop::order::random_order_number`), spec §9.12 fresh statuses `pending`/`unpaid`/`pending` + the store currency + the minor-unit `subtotal_minor = total_minor` (no payment, spec §3.3), the delisted lines snapshot "No longer available" at zero price with the bag's `product_id` + the DDL-default `one-time` billing, and the `checkout_sessions` row `provider='manual'` / `status='created'` / `public_token_hash = sha256_hex("myshop:token:<order_number>")` (the census seed's shape) / `expires_at = now + 1 h` (research 01(b)); amounts out of the ORM's i32 pipeline or a transaction error → the failure flash with **no rows written, the cart stands**; on success the cart clears (the bag key → `""`) + 302 to `c=order&num=<ST-…>`. Validation = non-empty name + the email shape check (≤ 254 chars, one `@`, dotted domain — `checkout::valid_email_shape`), errors via the one-shot flash + the htmx-aware `#checkout-region` re-render (the ticket-10 wire: fragment on the hx wire, classic 302 otherwise, exact Set-Cookie both); empty cart → 302 back to the store (the no-DB arm lands the same redirect before the validation). `c=order` + `num` authenticates **by the ST- key alone** (the `s=` param is inert — the ticket's "no leakage across stores" parenthetical traded for shareable order links, research 01(f)); the page's store context re-resolves to the order's own store (`ShopEnv::use_store` — theme + header + store-scoped links follow it); the screen = the number, the Status row (`Paid`/`Payment pending`) + the *payment pending* banner on unpaid orders, the customer name/email + placed date, the itemized snapshot lines, the total; unknown/absent `num` → the friendly 404. Pinned by the checkout module's unit pins (email shape, the item snapshots, the unconvertible-price error, the no-DB placement) + the extended no-DB dispatch arms + five live-census spawn pins (empty-cart arms incl. the no-DB `do_place`, the form/preview page, the full three-table placement + cart clear + followed order page, the validation failures' flash + cart retention on both wires, the ST-key-alone lookup + order-store context + 404).
- [12 — Office: shell, store settings, and theme picker](issues/12-office-settings-and-themes.md): the `m=office` surface on the shared `store_context` store dimension — `c=home` launcher cards, `c=settings` + `do_save` (four-`stores`-column validation: non-empty, the three-uppercase-letter currency, ticket 11's email shape → whole-row update), `c=themes` + `do_select` (six-key catalog → the `theme_settings` one-row-per-store upsert); both actions ride the ADR-0008 dual wire (success = classic 302 / htmx empty-body + `HX-Redirect`, failure = region-fragment-only in-view error box + re-prefill), the cookie literal extracted to `session_bag::session_cookie` and the store-scoped link seam to `store_context::{s_param,slug_of}` + `office_c_href`; **swatch decision** (closes the not-yet-specified note): CSS-variable previews — each tile scopes the theme's own token block via the `.theme-swatch[data-theme="…"]` selector arm in `myshop.css` (single source of truth, no value duplication, no thumbnail requests); cross-surface visibility pinned live (settings → the storefront banner copy, theme → `data-theme`).
- [13 — Office: product management (list / create / edit / delete)](issues/13-office-product-crud.md): the office product CRUD over the shared `store_context` store dimension — `c=products` renders the `store_products ⋈ products` listings (thumb via the `storefront_media` join off the `image` reference, `deleted_at` excluded; `order by sp.sort_order, sp.id`) on the **shared `framework::dynamic_table` ADR-0010 chunk contract** (research-03: the ~24-row census set renders fully in one first-page request; shell / 50-chunk arms for the longer sets; 5 columns; the sticky "Add product" footer; the storefront `c=products` stays the ticket-09 one-shot list — two surfaces, one chunk engine); `a=do_new` the `#product-region` create / prefill form; `a=do_save` the validated write (name non-empty, major-unit price ≥ 0, field-ordered en/th flash; `is_visible` from the checkbox presence) — **create is one `Database::transaction` across `products` + `storefront_media` + `store_products`** (the census billing shape `one-time` written explicitly, `external_slug` NULL, the seo denormalizations) with the placeholder image **generated through the shared `core::models::shop::product_image` seam (ticket 09), not duplicated** — bytes / sha256 / byte_size derived from the storage key `media/<slug>/office-<pid>.png` (the census `NN` space unoccupied, `varchar(64)` UNIQUE intact), `products.image` = `storefront-media:<media id>`; update touches product + listing only; `a=do_delete` the transaction — the media row's `deleted_at` soft delete first (**the already-pinned `c=media` URLs keep serving the re-derived bytes — the media route does not read `deleted_at`**), then the listing + product hard-removed (order items safe: they denormalize the name); all three answers ride ticket 12's ADR-0008 dual wire (`OfficeEnv::{success, failure}` — success classic 302 / htmx 200+`HX-Redirect` empty body; failure classic 302 flash / htmx region fragment, the delete's `hx-target` the `#product-list` container); pinned by seven live-census spawn pins (the ADR-0010 first page + shell + chunk-0 + past-end, the form prefills, create / edit / delete vs the throwaway store incl. the media row pins + the cross-surface storefront visibility — created shown, delisted dropped, re-listed returned, deleted gone, the post-delete media URL still serving — and the validation no-write arms) + `office::products`'s unit pins; the harness sweep gains the office product deltas (`delete_office_products`, the stray-clear arm).
- [14 — deploy-myshop: static build, install, five-check smoke](issues/14-deploy-myshop-smoke.md): the repo-root `deploy-myshop` mirrors spider7's `deploy-app` (ADR-0006 `cargo rustc` static flag set on `-p app --bin myshop`, the `file`/`ldd`/not-stripped verify, install to `/opt/www/myshop/myshop.cgi` + `rsync -a --delete` of `crates/app/static/` + the sessions dir) with spec §7's five checks (all green against the installed binary): no-DB `m=bogus` 404 proven over an absent-schema env; the storefront/office heads' `/myshop/static/…` refs (incl. the `MYSHOP_SEND_MINIFIED_LIBS=1` arm, 10 distinct) resolve in the installed tree + serve 200 at `http://myshop/static/…`; `c=media&id=1`'s bytes (142813 B, sha `72f9c5aa…`) == the census row's stored `sha256`/`byte_size` for `media/altura/product-00.png` (the pin is independent of the in-app generator — body split off the exact header length, not a binary pattern match); live office `do_select` upsert + cross-surface storefront re-render + the followed-page flash (the kinema census pin restored) and storefront `do_add`→`do_place` with the `orders`/`order_items`/`checkout_sessions` rows + the followed order page verified; `MYSHOP_MEM_LIMIT=1` → exit 101 + the exact `[CRITICAL]` line + a symbolized `myshop::` frame (first-line equality, stricter than the model's grep). The ticket's Answer carries the full check log; the ticket-15 URL-surface/DB notes are under "Ticket 14 (deploy) handoff notes".
- [15 — Playwright e2e suite against the installed binary](issues/15-playwright-e2e.md): **e2e host pin settled** — `baseURL` `http://myshop`, acts on the bare vhost path form (`http://myshop/?m=…` — the vhost's `DirectoryIndex myshop.cgi` serves the installed binary; its `Alias /myshop` resolves the in-head `/myshop/static/…` refs; no second form, no `webServer` — Apache is external infra). `e2e/`: `playwright.config.ts` (serial, no retry, 30 s/5 s, one chromium project) + `specs/myshop.spec.ts` (5 acts + a `beforeAll` reachability probe that `test.skip`s only on Apache-down or census-unseeded, the two failure modes with distinct reasons; every other assertion is a data assertion) + `package.json`/`package-lock.json` pinning `@playwright/test ~1.63` (1.63.0) — the revision whose Chromium is the installed `chromium-1243` cache, zero-download. Production census seed: `crates/mock/tests/seed_production.rs` (opt-in `MYSHOP_SEED_PROD=1 cargo test -p mock --test seed_production` — `MockMyshop::generate` through the non-production `DbConfig` flag against the production schema name, the mock's production guard the only gate; asserts the spec §6 post-state counts; re-seedable). Acts green (5/5): storefront happy path (pinned `data-theme="altura"`, classic add + the stepper's in-place htmx swap, checkout + the HX-Redirect to the order page with the payment-pending banner), office acts (theme pin cross-surface re-render + product create/delete on the storefront), office light/dark (localStorage persistence across navigation, no storefront leak), en/th round-trip both surfaces, media (`naturalWidth > 0`, 142813-byte pin). App fix surfaced: `place_order_action`'s htmx arm now `html_hx` + `HX-Redirect` on the empty body (was a bare 302 htmx nested the order document into `#checkout-region`); re-deployed. Test-infra fix: 9 no-DB-degrade unit tests gained a process-env `NoDbEnv` guard (`open_db` reads the process env, not the request env — the census on production `myshop` exposed it; the ninth and final one, the office `c`-dispatch test, was found on the re-run: its `do_delete&id=1` products arm clobbered the production census on every `cargo test`, so the suite's acts 1 + 5 now require a re-seed after a gate run unless that guard is in place).

## Not yet specified

- **Office UI pattern choice**: dynamic table (spider7 ADR-0010) vs plain list for
  the product list, and the htmx interaction patterns for office forms — sharpens
  as ticket 03's findings land. **Settled by tickets 12–13** (see the decision
  lines above): the product list on the shared ADR-0010 `dynamic_table` chunk
  contract; the office forms on the ADR-0008 dual wire with region fragments.
- **e2e host pin**: which `HTTP_HOST`/`baseURL` the installed binary is pinned to
  (spider7 pins a host → site key). **Settled by ticket 15**: `baseURL`
  `http://myshop` — acts on the bare vhost path form
  (`http://myshop/?m=…`): the user vhost's `DirectoryIndex myshop.cgi` serves
  the installed binary at that path and its `Alias /myshop /opt/www/myshop`
  resolves the in-head `/myshop/static/…` asset refs to the installed static
  tree (the prefix-404 hazard ticket 14's handoff flagged is a non-issue
  under the user vhost — `Alias` is in `sites-enabled/myshop.conf`). The
  full pin + the probe/skip policy + the zero-download `~1.63` rationale are
  in ticket 15's Answer.

## Ticket 14 (deploy) handoff notes

- Installed: `/opt/www/myshop/myshop.cgi` (static unstripped ELF) +
  `/opt/www/myshop/static/` (rsync `--delete` from `crates/app/static/`,
  ticket-04's `placeholder.txt` swept) + `/opt/www/myshop/sessions/` (empty;
  OnDisk sessions, cookie `mshop`). Apache vhost is user-managed (`ServerName
  myshop` → 127.0.0.1, `DocumentRoot /opt/www/myshop`,
  `DirectoryIndex myshop.cgi`, `+ExecCGI`) — the app URL surface is
  `http://myshop/?m=…` (SCRIPT_NAME `/myshop.cgi`, HTTP_HOST `myshop`).
- The deployed binary sees the production `myshop` schema by default —
  **census-seeded as of ticket 15** (the opt-in seam
  `MYSHOP_SEED_PROD=1 cargo test -p mock --test seed_production`;
  re-running it resets `myshop` to the clean census, sweeping any
  e2e-placed orders / office-created products). While empty it renders the
  graceful degrade (200 pages, `data-theme="default"`, placeholder store
  label — never a 500). The census also lives in **`test-myshop`**
  (re-seeded by every `cargo test --workspace`; the last deploy smoke added
  one `Smoke Buyer` order and round-tripped kinema's theme pin back to
  `kinema`).
- `deploy-myshop --smoke` is the re-deploy + acceptance gate; its five checks
  are spec §7's, all green at the installed binary.
- **Glossary growth**: office/storefront vocabulary sharpens as tickets 12–13
  land (`domain-modeling`).

## Out of scope

- All authentication (platform, Google, shopper accounts) and all payments
  (Stripe elements/webhooks, subscriptions, manual) — spec §3.3.
- upstream platform/landing pages; owner-console surfaces beyond the settings
  office (dashboard, profile, store builder, billing); translations service;
  email campaigns.
- Collections, gift cards, blog, policies, custom pages, product reviews, QR table
  ordering, newsletter, analytics/visit, shipping (`external_order_shipping`).
- spider7's `api` (JSON CGI) product, `spider-mock` CLI crate, bank/fo domain
  modules; the source app's JS theme engine (StoreBlocks), view-transition/spring
  animation CSS, premium/core theme sets.
