# 17 — Landing store directory + the office tagline field

Type: task
Status: resolved
Blocked by: 16

## Question

Surface ticket 16's `tagline` where it belongs: the landing's store directory
(the primary change) and the office settings form.

**Landing (`m=home`, `home_controller.rs` + its view + `myshop.css`) — the
primary deliverable**
- The landing now opens the DB (`store_context::open_db`) and reads the
  published stores (`store_context::published_stores` — the same seam the office
  header switcher uses), in id order.
- The shop list becomes the page's primary content: a **bordered directory** —
  one full-width bordered row per published store, each row = `store_name`
  (primary) + `tagline` (muted subtitle), and the **whole row is a link** to
  that store's storefront home (`?m=shop&c=home&s=<slug>` — the existing
  `home_href` seam). No nested controls, no JS.
- Retire the "Storefront" launcher card (now subsumed by the directory's
  default-store row); keep "Office" as a compact secondary link (reuse
  `OFFICE_HREF`).
- Copy (en/th, the framework `t` helper): the directory heading "Choose a shop"
  / "เลือกร้าน"; the empty state "No shops available yet." / "ยังไม่มีร้านค้า"; the
  Office link reuses "Open the office" / "เข้าสำนักงาน".
- No-DB / empty degrade: **always render the directory section**; when the DB is
  down or no store is published, the section carries the single muted
  empty-state line; the Office link stays. Never a 500.
- CSS: a new token-only block in the landing section of `myshop.css`
  (`.home-directory` rows, hover affordance, the muted tagline) following the
  existing `.home-landing` conventions.

**Office settings (`c=settings`, ticket 12's form) — secondary**
- `SettingsValues` gains `tagline` (prefilled from the resolved store's
  `tagline`); the `settings_region` view adds the field.
- Validation: tagline is **optional** (empty allowed), length ≤ 160.
- `do_save` writes `tagline` with the other four fields (the whole-row update).
  Copy: "Tagline" / "คำโปรย".

**Spawn pins (`crates/app/tests/cgi_harness.rs`)**
- Landing: the live-census directory renders the five published rows in id
  order (each row's `store_name` + `tagline` + the `?m=shop&c=home&s=<slug>`
  link target); the heading + the Office link; the no-DB degrade arm (the
  empty-state line, the Office link present).
- Office: the settings form prefill carries the tagline; `do_save` writes it
  cross-surface (a saved tagline shows on the landing directory).

Gates green: fmt / clippy / test.

## Answer

**Landing** (`crates/app/src/home/home_controller.rs`,
`crates/app/static/css/myshop.css`, spec §4.5 "Landing"): `landing()` now
opens this request's DB through the shared
`store_context::open_db(&req.site_name)` seam (the office switcher's seam —
`open_db`'s own `eprintln!` logging, no new controller logging) and reads
`store_context::published_stores` (seed/`id` order). `None` / empty degrades
the directory to the muted empty-state line — never a 500; a pre-re-seed
13-column `stores` table degrades the same way (the missing `tagline` column
fails the `NamedRow`-by-name `Store::published` populate → `Err` → `None`).

- Markup: `.home-landing` renders the `.brand-wordmark` (unchanged) + the
  `.home-directory-block` — the `h2.group-title` heading ("Choose a shop" /
  "เลือกร้าน", reusing the office/storefront group-title rule), the
  `.home-directory` (one `.home-directory-row` anchor per store, the whole
  row linked through the shared `crate::shop::views::home_href` seam →
  `?m=shop&c=home&s=<slug>`, carrying the `.home-directory-name` + the
  `.home-directory-tagline` — the tagline div is omitted on an empty tagline,
  the column's `not null default ''` + the office's optional validation), the
  `.home-directory-empty` "No shops available yet." / "ยังไม่มีร้านค้า" line on
  the DB-down / no-published-store degrade, and the compact
  `.home-office-link` (`OFFICE_HREF` + the existing "Open the office" /
  "เข้าสำนักงาน" copy). The "Storefront" launcher card, the `STORE_HREF`
  const, and the `.home-lede` / `.home-landing .cards` CSS rules are
  retired.
- CSS: a new token-only `.home-directory*` / `.home-office-link` block in the
  landing section — the row skin on `var(--card-bg)` / `--border-c` /
  `--card-border-width` / `--card-radius`, the hover affordance on
  `var(--row-hover)`, the muted copy on `var(--text-muted)` — no hardcoded
  palette values.
- `shop::views` is now `pub(crate)` so the landing reuses the `home_href`
  seam (the reason is noted in `shop/mod.rs`).

**Office settings** (`crates/app/src/office/settings.rs`, `office/views.rs`,
`office_controller.rs`, spec §3.2): `SettingsValues` gains `tagline` (after
`store_name`, mirroring the column order; `of()` prefills it from
`Store.tagline`, empty on the no-store degrade). Validation: optional (empty
allowed), `chars().count() ≤ 160` — the `varchar(160)` width, character
semantics matching MySQL `utf8` and the census pin's `char_length`; error
"Tagline must be at most 160 characters." / "คำโปรยต้องไม่เกิน 160 ตัวอักษร".
`save()` writes the tagline with the other four fields (the whole-row update).
The settings form gains the tagline input directly below the store name
("Tagline" / "คำโปรย", `maxlength="160"`); `do_save` reads the trimmed
`tagline` param.

**Spawn pins** (`crates/app/tests/cgi_harness.rs`):
- `the_landing_no_db_degrade_carries_the_wordmark_directory_empty_state_and_the_office_link`
  (replaces the ticket-05 wordmark/links pin): on the `NO_DB_ENV` degrade the
  directory heading, the empty-state line, the office link, and the absence of
  any `?m=shop&c=home…` row link; the full-page chrome assertions (doctype /
  `site-header` / flash hook) are kept.
- `the_landing_directory_pins_the_live_census_stores_in_id_order` (new): on
  the live census — the five row links
  `href="?m=shop&c=home&s=<slug>"` in seed order (index-monotone), each
  row's `store_name` + the exact census tagline, the heading, the office
  link, and the retired launcher grid / lede absent.
- `the_office_settings_do_save_validates_writes_and_flashes_both_wires`
  (extended): the tagline input prefills from the `stores` row (positioned
  below the store-name field), both validation-failure POSTs carry
  `&tagline=` (empty → no new errors), the htmx re-prefill carries the
  tagline input, both valid-save POSTs write
  `tagline=Fresh papercraft and print` (classic + htmx) and the DB read-back
  pins it, a new cross-surface assertion — the landing directory's next
  render carries the saved tagline — and the ORM restore puts the census
  tagline back.

**Unit pins** (`office/settings.rs`): the validation pin gains the tagline
length arms (160 boundary passes, 161 fails, en + th) and the
empty-allowed clean pass; the prefill pin carries the tagline.

**Gates** (all green): `cargo fmt --all -- --check`;
`cargo clippy --all-targets -- -D warnings`; `cargo test --workspace` (incl.
the 63 spawn pins + the live-census suites). The two-axis code review
(Standards + Spec against `3bfff79`) is applied: the
`.home-directory-heading` rule dropped in favor of the shared `group-title`
(duplication), the empty-tagline ghost-row omission, and the unpaired
English placeholder dropped off the tagline input (spec §4.5 "all new copy as
`t` pairs" — the remaining input copy is language-neutral). Production
`myshop` re-seeded afterwards through the opt-in seam
(`MYSHOP_SEED_PROD=1 cargo test -p mock --test seed_production`) so the
deployed landing shows the directory with taglines.
