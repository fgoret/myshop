# 03 — Spider7 office/back-office UI patterns: the reference for m=office

Type: research
Status: resolved

## Question

MyShop's office must "look and feel like spider7.cgi" — spider7's own modules
(bank/fo) are the reference for office-style list + form pages. From
`/home/fg/dev/spider7`, extract the patterns tickets 12–13 will mirror:

- **(a) List pages** — when spider7 uses the dynamic-table mechanism
  (`framework/dynamic_table.rs` + `framework/selector.rs`, ADR-0010
  `docs/adr/0010-dynamic-list-tables.md`) vs a plain table; the exact wire shape
  (shell, sticky `thead`, 50-row chunks, IntersectionObserver trigger) and what a
  modest-size list (≈24 rows) should use.
- **(b) Forms** — how module entry forms render (maud structure), where validation
  errors surface (flash bag vs inline), and how htmx (ADR-0008) shapes form
  submit responses in bank/fo.
- **(c) Module anatomy** — the shape of a module's `mod.rs` (c/a dispatch),
  controller files, `layout.rs`, `format.rs` responsibilities, and what a new
  module adds to `framework/router.rs` and `page.rs` chrome.
- **(d) Read-only views** — ADR-0003's `View<P>` descriptor: when a port should
  express a list as a view rather than ad-hoc SQL.

Output: a pattern guide with concrete file/function references (paths + item
names) per question, plus a one-line recommendation for myshop's product list and
settings forms.

## Answer

- **(a) Lists:** two wires (ADR-0010) — chunked CRUD lists on the shared
  `framework/dynamic_table.rs` (one URL: `first_page`/`shell`/`chunk`, ≤50
  rows per response, sticky `thead`, `table-observer.js` IntersectionObserver
  sentinel, session-persisted `framework/selector.rs` filters) vs full
  one-shot tables reserved for selector-bounded reports. A ~24-row list sits
  under `CHUNK_SIZE`, so `first_page` emits all rows + the end marker in one
  request — the dynamic table is the correct shape and costs nothing.
- **(b) Forms:** reference `bank/banks_controller.rs` — classic POST form;
  validation errors in-view (`flash-message error` box, re-render); success =
  one-shot `flash_notice` + 302 to the list; htmx (ADR-0008) shapes only
  list interactions / row-level cells (`rotate_status` answers the new cell
  fragment; navigation via `AppResponse::html_hx` + `HX-Redirect`).
- **(c) Anatomy:** `mod.rs` = gate-then-dispatch seam + flash consume; one
  `*_controller.rs` per screen family; `layout.rs` = sub-nav sidebar +
  `render_page` chrome; `format.rs` = cell formatters; plus
  `framework/<mod>.rs` plumbing. A new module adds one arm to
  `framework/router.rs` and reuses `framework/page.rs` chrome params.
- **(d) Views:** `View<P>` (ADR-0003) is for read-only join/derived sources;
  writable CRUD keeps plain table descriptors.
- **Recommendation:** the myshop product list mirrors `banks_controller::list`
  on `dynamic_table` (bare or single-search-field selector) and the office
  forms mirror `banks_controller::{edit,update,render_edit}` — classic POST +
  in-view error box + flash-and-redirect; htmx fragments and `View<P>` only
  where ADR-0008/0003 apply.

Full findings: `.scratch/myshop-port/research/03-spider7-office-patterns.md`
