# 17 — Landing store directory + the office tagline field

Type: task
Status: open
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
