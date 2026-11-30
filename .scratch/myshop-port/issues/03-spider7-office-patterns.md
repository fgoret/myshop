# 03 — Spider7 office/back-office UI patterns: the reference for m=office

Type: research
Status: open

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
