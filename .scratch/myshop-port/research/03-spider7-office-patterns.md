# 03 — Spider7 office/back-office UI patterns (read-only research, 2026-11-30)

Source tree: `/home/fg/dev/spider7` (READ-ONLY). This is the reference for
myshop's `m=office`; tickets 12–13 mirror these patterns.

## (a) List pages: dynamic table vs plain

**The dynamic-table mechanism** is `crates/app/src/framework/dynamic_table.rs`
(+ `framework/selector.rs` + `static/table-observer.js`), ADR-0010
(`docs/adr/0010-dynamic-list-tables.md` incl. the 2026-11-23/24 amendments):

- One URL, three renderings, dispatched on `req.hx_request` / `offset`
  param (the canonical reference screen is `bank/probe.rs::list` —
  "the ADR-0010 framework reference … every real `c=list` screen reuses"):
  - **first page** (`dynamic_table::first_page`): full document —
    container div + selector form + `.bank-table-scroll` region + sticky
    `thead` + **chunk-0 rows server-rendered** (≤ `CHUNK_SIZE` = 50) +
    continuing sentinel (`&offset=50`) or the end marker
    (`bank-sentinel-end`).
  - **shell** (`dynamic_table::shell`): htmx fragment (no doctype) answering
    a selector-form submit — empty `<tbody>`, offset-0 sentinel; the form's
    `hx-target` is the container so the table is replaced in place.
  - **chunk** (`dynamic_table::chunk`): htmx fragment for
    `HX-Request + offset` — rows + next sentinel/end marker. The request
    carries **only `offset`** (`dynamic_table::offset_of`); filter state
    lives in the session-persisted selector (`selector::Spec` /
    `selector::Selector::resolve` / `auto_conditions().finish()` —
    `<selector>_<field>` session-bag keys).
- Sentinel: `tr#bank-table-sentinel` with `hx-get="…&offset=N"`
  `hx-trigger="intersect"` `hx-target="#bank-table-sentinel"`
  `hx-swap="outerHTML"`; the vendored `static/table-observer.js`
  `IntersectionObserver` (500px rootMargin, rooted on the scroll region)
  dispatches `intersect` on scroll proximity and re-attaches on
  `htmx:afterSwap`. A short chunk ends the series (no extra fetch).
- Sticky header: `thead.bank-table-head` pinned inside the
  `.bank-table-scroll` flex region (marker-scoped CSS in
  `static/css/spider7.css`); table is `table.bank-table-grid`
  (`width:100%; min-width:max-content`); sticky footer add-row is
  `dynamic_table::add_foot_row` (persists across chunk swaps).
- Row source: chunk-shaped SQL — `FindAllOpts { order, offset: Some(n),
  count: Some(50) }` + `table().find_all` (pinned: `banks_controller::fetch_chunk`,
  probe's `fetch_chunk`; "never fetch-all-then-slice").

**When spider7 uses a plain (full, one-shot) table instead**: only on
*one-shot screens* bounded by their selector — the bank reports
(`operations` book / balances / daily_accounts / monthly_charges) and
`users` `show_access` (ADR-0010: "render fully in one response; they are
not chunked"). One exception shape: a screen whose *computation* needs the
full set may fetch full server-side yet still wire-chunk
(`loans_controller::fetch_list_rows` — view fetch + derived per-row cells +
full-set totals row; the wire invariant of ≤ 50 rows/response holds
everywhere).

**A ~24-row list**: under `CHUNK_SIZE`, so `first_page` server-renders all
24 rows + the end marker — zero further requests, byte-identical
appearance to a plain table, and it degrades correctly the moment the set
grows past 50. The dynamic-table helpers are the right shape for a CRUD
list; the one-shot arm is for bounded reports. (If myshop's office product
list is guaranteed bounded by design, a bare full render in
`layout::render` chrome is also ADR-legitimate — but the `first_page`
helper costs nothing at 24 rows.)

## (b) Forms: rendering, validation, flash, htmx

The canonical screen-controller form shape is
`bank/banks_controller.rs` (`list`/`edit`/`update`; its module doc says it
is "the screen-controller shape every later screen ticket (08–18) copies"):

- **Render** (`render_edit`): `div.card.bank-edit` → `h1` (New/Editing
  title via `t(lang, en, th)`) → **in-view error box**
  (`div.flash-message.error` with `ul > li` per message) when errors are
  non-empty → `form method="post" action=?m=bank&c=banks&a=update&id=N`
  with one `div.field` per input (`label.lbl` + `input.field`, optional
  `div.hint`) → `div.bank-form-buttons` (`button.btn-primary` submit +
  `a.bank-cancel` "Abort" plain link back to the list).
- **Record load** (`load` / `id_param`): `id` parsed `> 0` else blank
  record; missing row / unreachable DB → blank record, never a 500.
- **Submit** (`update` → `apply_params` → `attempt_save`): assign only the
  present `<model>[<field>]` params; read-only refusal (`can_write ==
  false`) short-circuits **before** validation; model
  `validate(&db)` failure → re-render edit with the in-view error box
  (200, no redirect); success → **one-shot flash** + 302 redirect to the
  list.
- **Flash** (`framework/bank.rs`, mirrored in `framework/fo.rs`):
  `flash_notice(req, msg)` writes under the page template's pinned
  `page::FLASH_TAG` ("flash") into the session; the `page::render_page`
  template shows it in `div.flash-message` inside `<main>` on the *next*
  full-page render; `consume_flash` (called once at the module routing
  seam in `mod.rs::route`) clears it after display unless the request
  re-wrote it (gap G1). Fragments (chunks) and redirects never display it.
- **htmx form shaping** (ADR-0008,
  `docs/adr/0008-htmx-aware-app-cgi-responses.md`; detection:
  `AppRequest.hx_request` from `HTTP_HX_REQUEST`,
  `framework/request.rs`): htmx requests get htmx-shaped responses, classic
  otherwise:
  - failure re-render → `200` carrying **only the target fragment** (no
    doctype); the form's `hx-swap="outerHTML"` swaps card-for-card
    (login: `home/login_view.rs` `hx-post` to `do_login` +
    `hx-target="#login-card"`; answer in `home_controller::login_error_page`).
  - success/navigation → `200 + Set-Cookie + HX-Redirect` on an empty body
    (`AppResponse::html_hx(body, set_cookie, hx_redirect)` in
    `framework/response.rs`); classic arm is the 302.
  - row-level interactions answer **the re-rendered cell fragment only**
    (`operations_controller::status_cell` + `rotate_status`:
    `hx-post`/`hx-trigger="click"`/`hx-target="this"`/`hx-swap="outerHTML"`).
  - bank/fo **CRUD entry forms themselves are classic POST forms** — htmx
    appears at the list (selector `hx-get`, chunk `hx-get` sentinel), the
    login, and row-level cells, not at the form submit.

**GET-form routing convention** (bank 41, pinned on
`framework/bank.rs::BARE_CGI` + `layout.rs::company_switcher` docs): a
same-path GET submit drops the `action` query string, so every
`method="get"` form targets the bare `app.cgi` and carries the routing in
the **body** (hidden `m`/`c`/`a` fields) or, for htmx selector forms, in
the `hx-get` attribute. POST forms keep the full `?m=…` action.

## (c) Module anatomy

Per module (bank / fo) the layout is fixed:

- **`mod.rs`** — the routing seam. `route(req)` = `dispatch(req)` followed
  by the module framework's `consume_flash` (gap G1). `dispatch`:
  (1) no session → 302 to `?m=home&c=home&a=login`; (2) `c` absent →
  default controller; (3) `controller_task(c)` — a static table mapping
  every `c` to its permission task — and `Access::for_request(req)` +
  `access.gate(req, task)` run **before** the controller body (gate fail =
  flash + 302 to module home; gate pass yields `can_write`); (4) per-`c`
  match to `foo_controller::dispatch(req, &access, can_write)`; (5)
  unknown `c` / unknown `a` → shared `not_found_page(req, subject)` 404
  full page.
- **`<c>_controller.rs`** — one file per screen family. `dispatch` matches
  `req.action`; list screens own the three ADR-0010 renderings;
  entry forms own `edit`/`update` per (b); every screen fetches through
  the module's `open(req)` DB helper and degrades gracefully
  (`eprintln!`, never 500).
- **`layout.rs`** — module chrome. A two-column `<div class="<mod>-layout">`
  with a sticky `nav.<mod>-subnav` sidebar (`<details>`/`<summary>`
  exclusive accordions, task-gated groups, `.is-active` item-level mark on
  the exact current `(c, a, kind)` screen via `layout::Screen::of`) + a
  `.bank-content` column. `layout::render(req, access, task, title, body)`
  wraps the body into `framework::page::render_page(lang, title, session,
  header_extra, brand, header_title, content)`; `brand(lang)` overrides
  the site-header brand with the module name; module-global controls (the
  bank company-kind switcher) ride `header_extra` in
  `.header-controls`.
- **`format.rs`** — cell formatters only (language-aware
  `fmt_date`/`fmt_datetime`/`fmt_month` with the BE-year half,
  `fmt_currency` thousands-grouped on exact `Decimal` cents, spider4
  source). Screens call them; no logic beyond string shaping.
- **`framework/<mod>.rs`** — per-module plumbing (mirror of
  `framework/bank.rs`): the session-bag key const (`BANK`/`FO`), the
  permission-`Access` type + `gate`, the `open(req)` DB helper with an
  env override, `url_for(c, a, id, extra)` (Ruby-`CGI.escape` semantics),
  `flash_notice`/`consume_flash`, `BARE_CGI`, the gate-redirect target.

**What a new module (`office`) adds to the shared framework**:
- `framework/router.rs` — one match arm `Some("office") => office::route(req)`
  + the `use crate::office;` import (unknown `m` already 404s).
- `framework/page.rs` — nothing structural: chrome is parameterized
  (`brand`, `header_title`, `header_extra`, `content`); the shared
  `.flash-message` hook, the 8-theme `select#themeSelect` +
  `THEME_SCRIPT` localStorage IIFE, the language switcher, htmx +
  `table-observer.js` script tags, and `render_page` are reused as-is.
  The sidebar-accordion IIFE (`SIDEBAR_ACCORDION_SCRIPT`) already covers
  any new `nav` via a class check if the office sub-nav wants the exclusive
  accordion (add its class the way `fo-subnav` was added, or accept
  independent accordions without JS).
- A `framework/office.rs` plumbing file + the module directory
  (`mod.rs`, `layout.rs`, `format.rs`, controllers) + per-screen spawn
  wire-byte tests (`crates/app/tests/`).

## (d) `View<P>` read-only descriptors (ADR-0003)

`docs/adr/0003-read-only-view-descriptor.md` +
`crates/common/src/database/table.rs` (`pub struct View<P: DBModel>`,
`View::new(name, db_fields, view_ddl, factory)`): a concrete descriptor for
read-only SQL **views** — projected `db_fields`, source-verbatim
`CREATE [OR REPLACE] VIEW` DDL, record factory; registered with the DB and
created via `create_sql_view`; no insert/update/delete DDL, no
auto-increment PK. `View::find_all` supports the same `FindAllOpts`
(conditions/order/offset/count) as tables. Usage in the office:
`loans_controller::fetch_list_rows` lists off
`core::models::bank::…loans_view` (`loans_view_table().find_all(…)` with the
selector's conditions), then joins to the owning records for derived
cells. Many view descriptors exist under `crates/core/src/models/*/…_view.rs`
(each `pub fn foo_view_table() -> View<FooView>`).

**When it applies to the port**: use `View<P>` for list/report sources
that are *multi-table joins or derived projections with no writable single
table* (e.g. a "recent orders" office report). Use a plain
`RegularTable` descriptor for single-table CRUD the office *writes through*
(products, store settings) — a view's DDL/PK semantics don't fit, and that
is exactly the distinction ADR-0003 exists to keep.

## Recommendation for myshop

Product list: mirror `bank/banks_controller.rs::list` +
`framework/dynamic_table::{first_page, chunk, shell, add_foot_row}` with a
single-name-search `selector::Spec` (or bare, like banks) — at ~24 rows
`first_page` emits every row + the end marker on one request, so it looks
and costs exactly like a plain table and stays ADR-0010-correct past 50.
Settings/forms: mirror `banks_controller::{edit, update, render_edit,
attempt_save}` — classic POST form, in-view `flash-message error` box on
validation failure, `flash_notice` + 302-to-list on success, htmx
fragments/`HX-Redirect` (ADR-0008) reserved for list interactions and
row-level cells, `View<P>` only if an office report needs a join source.
