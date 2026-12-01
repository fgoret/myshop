# 12 — Office: shell, store settings, and theme picker

Type: task
Status: resolved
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

## Answer

Implemented on `myshop-port` (`165c1f5` feat → `284d931` test →
`0a8afeb` the review pass); gates green at the final tree.

### Office action surface + wire shapes

`OfficeController::dispatch` routes `m=office` on `c` over the shared
`store_context` store dimension (`open_db` → `resolve_store`: absent /
unknown `s=` → the default store, no-DB → `None` degrade, never a 500;
`published_stores` builds the header's `storeSwitch` — the five census
stores, the current one server-rendered `selected="selected"`, the
ticket-08 IIFE's change handler re-scopes to `?m=office&c=home&s=<slug>`):

- `c=home` (absent / empty `c`): the landing — the current store card
  (name + slug/currency) + launcher cards into settings / themes /
  products (the products target takes the 404 arm until ticket 13;
  its href is the shared `views::office_c_href("products", …)` seam).
- `c=settings`: the `#settings-region` form card (page skin in
  `views::settings`, the region fragment `views::settings_region` —
  in-view `flash-message error` when a flash rides it, one `div.field`
  per input, `form method="post"` + the dual htmx wire). `a=do_save`
  (`save_settings`): trims the four params, `settings::validate` —
  all four non-empty, currency = exactly three ASCII uppercase
  letters (the `stores.currency varchar(3)` ISO-4217 shape; no
  registry per spec §3.3), `support_email` = ticket 11's
  `checkout::valid_email_shape` — errors join in field order; a clean
  pass whole-row-updates `stores` (`settings::save`, the unedited
  columns round-trip from the resolved record); no store → the
  shared `no_store_flash` arm without writing.
- `c=themes`: the `#themes-region` picker (six catalog keys, current
  pick marked `.is-active` + "Current"; the server renders `default`
  as current on the no-store / no-settings-row degrade). `a=do_select`
  (`select_theme`): the POST's `theme` key must be in the catalog
  (`themes::is_available`) — unknown key flashes, nothing writes; a
  valid key upserts the store's single `theme_settings` row
  (`themes::upsert`, the DDL's `UNIQUE(store_id)` — the update arm
  when the row stands, the create arm when it doesn't).

Both actions answer the ADR-0008 dual wire through
`OfficeEnv::{success, failure}` (the ticket-10/11 shape, research 03's
`banks_controller` reconciliation):

- **success** — the one-shot flash + the store-scoped screen: classic
  = `302` + `Location: ?m=office&c=<screen>&s=<slug>` + the exact
  `Set-Cookie: mshop=<id>; Path=/; HttpOnly`; htmx = `200`, the empty
  body, the same cookie, `HX-Redirect` to the same target.
- **failure** — classic = the same 302 + cookie (the joined errors
  ride the landed page's full-page flash hook); htmx = `200` + cookie
  + the region fragment alone (the in-view error box + the
  re-prefilled values / the re-marked swatch).
- The cookie literal lives in one place: `session_bag::session_cookie`
  (the shop's cart / checkout actions and the office's actions all
  format through it — the review pass extracted the literal).

### Theme-picker swatch rendering (the map's not-yet-specified note)

**CSS-variable swatches, decided**: each picker tile is
`<label class="theme-swatch" data-theme="<key>">` carrying the form's
radio + a mini card preview; `myshop.css` scopes each theme's own
token block to the tile through a `.theme-swatch[data-theme="…"]`
selector arm on the existing `html[data-theme]` blocks. Rationale:
single source of truth — the preview renders the real palette's CSS
variables with zero per-theme value duplication and no
iframe / thumbnail requests, and it degrades to the token contract the
storefront already pins. The current pick is marked server-side
(`.is-active` border + the localized "Current" tag + the radio's bare
`checked` attribute); the tile's label wraps the radio, so clicking a
swatch selects it, and the "Save theme" submit (classic POST + the
htmx dual wire above) persists it. Review adjudications: the switcher's
server-rendered mark was a stray `<selected></selected>` child element
and is now the option's `selected="selected"` attribute (the live pin
follows); radio + submit (rather than auto-submit on click) is the
research-03 `banks_controller` classic-POST shape the dual wire rides;
store-switching lands on `c=home` (ticket 08's IIFE mechanism) — the
ticket's "switching changes `s=`" is satisfied.

### Cross-surface visibility pin evidence

- `the_office_settings_do_save_validates_writes_and_flashes_both_wires`
  (live census, the `pepita` row + ORM restore): the four inputs
  prefill from `stores` (`&` maud-escaped); a valid `do_save` on both
  wires writes the row (the pre-row read-back delta) and the followed
  storefront home banner carries the saved `store_name`
  (`m=shop&c=home&s=pepita`); the classic failure 302s with the
  joined errors on the landed page's flash hook + the row standing;
  the htmx failure returns the fragment alone (the in-region box, the
  values re-prefilled, no navigation header).
- `the_office_theme_do_select_upserts_theme_settings_and_flashes`
  (live census, a throwaway `port12tmp` store deleted afterwards):
  the picker renders `default` current with no settings row; a valid
  `do_select=kinema` classic creates the row (`theme_settings` count
  0→1, the one-row invariant), the followed page marks kinema; the
  htmx arm's fragment re-marks without navigating; a second valid pick
  (`pepita`) updates the standing row (count stays 1, key flips) and
  the followed storefront home carries `data-theme="pepita"`; an
  unknown key flashes on both wires and writes nothing.
- `the_office_live_shell_pins_the_store_switcher_and_the_home_launcher`
  (live census): all five store slugs in `storeSwitch`, the default
  store marked `selected="selected"` on an absent `s=`, re-marked on
  `s=sundial`; the landing carries the store card + the three
  launcher cards (store-scoped hrefs).

### Acceptance

- `cargo fmt --all -- --check` — clean; `cargo clippy --all-targets --
  -D warnings` — clean; `cargo test --workspace` — green at the final
  tree (the app's 128 unit tests + the harness's 36 spawn tests incl.
  the three live-census office pins above — socket up, `test-myshop`
  census-seeded — + the core / common / mock suites).
- Seeding note (carried from ticket 11): a full `cargo test
  --workspace` re-seeds `test-myshop` last (the census integration);
  the live pins assert deltas, not absolutes, and re-run clean on the
  re-seeded census.

### Handoff — ticket 13 (office product CRUD)

- **Routing / validation / flash pattern to reuse**: add a
  `Some("products")` arm in `OfficeController::dispatch` (until then
  it takes the shared 404 arm — pinned by the no-DB dispatch test);
  model the actions on `save_settings` / `select_theme` — trimmed
  `ctx.req.params` getters, field-order-joined localized validation
  errors, the `ctx.success` / `ctx.failure` dual wire, the no-store
  `no_store_flash` arm, the redirect / `HX-Redirect` target through
  `views::office_c_href("products", ctx.store.as_ref())` (the seam is
  ready).
- **Settings-form card shape to mirror**: `views::settings` (page
  skin) + `views::settings_region` (`#settings-region` div → in-view
  `flash-message error` when flashing → `div.card` with the `h2` →
  `form method="post" action` + `hx-post` + `hx-target` /
  `hx-swap="outerHTML"` → one `div.field` (`label.lbl` + `input.field`)
  per field → `div.office-form-buttons` with the `btn-primary`
  submit). For the product *list*, research 03 recommends the
  `dynamic_table::{first_page, chunk, shell, add_foot_row}` contract
  (ticket 09 held that machinery for this screen; ~24 rows renders in
  one request) — `View<P>` only for a join-derived report.
- **Store-resolution entry point**: `OfficeEnv::new` — `ctx.db`
  (`Option<Database>`, the no-DB degrade), `ctx.store`
  (`Option<Store>` via `store_context::resolve_store`), `ctx.switcher`;
  writes take `ctx.db.as_mut().expect("the store resolved from this db")`.
- **Spawn pins that exist now**: the three live-census office pins
  (shell + switcher + landing; settings `do_save` both wires +
  cross-surface banner; theme `do_select` upsert + cross-surface
  `data-theme`) + the no-DB office controller unit tests (the `c`
  dispatch arms, the shell, the settings form / save shapes, the
  picker / select shapes). The theme pin's throwaway-store helpers
  (`theme_throwaway_store` / its cleanup, `cart_sessions_dir`) are the
  reusable write-test scaffolding; the `core`'s `product_image`
  generator (ticket 09's move) is where a `do_new` placeholder image
  row's bytes come from.
