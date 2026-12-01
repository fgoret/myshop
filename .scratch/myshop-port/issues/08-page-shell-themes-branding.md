# 08 — Page shell, theming, and MyShop branding

Type: task
Status: resolved
Blocked by: 05, 02

## Question

Build the visual shell per spec §4.5–4.7 and ADR-0001:

- **`static/css/myshop.css`** — adapt `/home/fg/dev/spider7/crates/app/static/css/spider7.css`:
  keep the 35-token contract and components (`.card`, `.btn-primary`, `.field`,
  list-table region, launcher grid); drop bank/fo-specific rules; add
  `html[data-theme]` blocks: `default` (spider7 light standard = MyShop house
  palette), `dark` (spider7 std-dark), and the five upstream palettes
  (`altura`, `sundial`, `pepita`, `hedgerow`, `kinema`) from ticket 02's token
  table; no Tailwind, no elaborate animation
- **`page.rs` shells** — storefront chrome: MyShop wordmark (Inter 600 +
  `fa-bag-shopping`), `en`/`th` switcher, store name as context label, **no theme
  select** (the store's theme arrives server-rendered as the `data-theme`
  attribute); office chrome: wordmark, **light/dark theme select**
  (localStorage, spider7's IIFE mechanism), `en`/`th` switcher, store switcher;
  landing (`m=home`): wordmark + links into the default store and the office
- **theme IIFE** — office: select persistence + pre-paint application;
  storefront: read the server-set attribute, no localStorage write for store
  themes (office theme preference must not leak into the storefront)
- **branding** — MyShop wordmark everywhere, a basic generated PNG mark
  (favicon + og image), `og:site_name` = "MyShop", zero source-app brand strings in
  crate sources or static assets
- **i18n** — all new copy as `t(lang, en, th)` pairs; Thai through the vendored
  Noto Sans Thai

Spawn pins: office light/dark data-theme rendering, storefront per-store theme
pin (`s=altura` renders the altura block; store without settings renders
`default`), lang switch round-trip, asset links resolve. Gates green.

## Answer

Everything landed on `myshop-port`; the acceptance gates are green
(`cargo fmt --all -- --check`, `cargo clippy --all-targets -- -D warnings`,
`cargo test --workspace`, and `the brand-string grep over crates/` → empty).

**`static/css/myshop.css` — the seven token blocks.** The spider7
`spider7.css` was re-shaped: the 35-token `:root` set survives verbatim, and
each theme is a self-contained `html[data-theme]` block that covers the whole
35-token set + `color-scheme`, so nothing is inherited across blocks —
`default` (a copy of `:root`, the house palette, so the storefront fallback
and the office light theme resolve against it explicitly), `dark`
(spider7's std-dark block verbatim, shared with the `.dark` family class via
`html[data-theme="dark"], .dark`), and the five upstream palettes
(`altura`/`sundial`/`pepita`/`hedgerow`/`kinema`) mapped off the research-02
per-theme tables. Token-gap resolutions (research 02 flagged the spider7
tokens with no source-theme equivalent; the faithful calls, documented in the
file header): `--text-faint` derived per theme at ~ink @ 35–45%;
`--status-keep`/`-bg` derived from the theme's ink where the source has no
green tier (hedgerow keeps its original olive #4a5a2c); `--hero-grad` is the
flat fallback colour where the source themes carry no gradients (#1a1a1a;
hedgerow #e2ded6); `--chart-*`/`--progress-track` copied off the status trio /
the theme's neutral hairline; sundial's `--status-stop` is its blue badge
#334fb4 (the badge accent riding the stop slot); hedgerow's `--seg-active-bg`
is transparent. Components kept: `.card`/`.card-title`, `.btn-primary`/
`.btn-ghost`, `.field` inputs, the whole `myshop-table*` list-table region
(sticky header/footer, sentinel pulse, add-btn, selector/filter-group/
date-triple/search-btn — pinned by the static-tree marker test), the launcher
grid, and the header chrome; bank/fo-specific rules dropped. The base font
stack is `Inter, "Noto Sans Thai"` (per-range `@font-face` — Thai glyphs
from Noto, everything else from Inter).

**Per-theme typography (the display-font decision).** Inter/Noto-only with
per-theme weight/tracking/size/leading tweaks scoped under the same
`html[data-theme]` selectors (altura 15px/-.005em body + 500-weight headings,
sundial 15px/1.8/.04em, pepita 16px/1.6, hedgerow 16px/1.65/.01em + 400
headings as the light Inter standing in for Fraunces 300, kinema 15px/1.7).
Rationale in `docs/adr/0003-typography-stays-on-inter-and-noto-sans-thai.md`
(the map's "Not yet specified" display-font item is closed).

**`page.rs` shells.** `render_page(lang, title, session, shell: &PageShell,
theme, header_extra, content)` now takes the surface via the `PageShell`
enum (`Storefront { store_name }` / `Office` / `Landing`) — the `brand` /
`header_title` params the ticket 05 copy carried are dropped. Storefront:
wordmark, the store name as the `div.header-title` context label
(`Pepita Paper & Print` HTML-escapes to `&amp;` — pinned), the lang switcher,
**no theme select / no IIFE** — the store's pinned theme arrives as the
server-rendered `<html data-theme>` attribute and nothing on the surface
touches `localStorage`. Office: wordmark, the light/dark `<select
id="themeSelect">`, the lang switcher, the store switcher in the
`header_extra` slot (rendered inside `.header-controls` **before** the lang
switcher, server-rendered `selected` off the request's `s=`). Landing:
wordmark + the entry links (the content fragment), the house `default`
theme.

**The office theme IIFE (`OFFICE_THEME_SCRIPT`).** Synchronous `<head>`
script, office pages only, the spider7 mechanism reshaped to the two office
slugs (`default`/`dark`): pre-paint it applies the stored `localStorage`
value (key `"theme"`) to `data-theme` + the `.dark` family class, and on a
first visit (no stored value) the system colour preference decides
(`matchMedia` dark → `dark`, else `default`) — the server-rendered
`default` attribute stays the no-JS baseline. On DOM-ready it wires
`#themeSelect` (value synced from the resolved slug; change → apply +
persist) and `#storeSwitch` (change → `location.search = "?m=office&c=home&s=…"`).
The storefront reads the server-set attribute only and never writes the key,
so the office preference cannot leak.

**Brand glue (`framework::store_context`).** New shared module: `open_db`
(spider7 `bank::open` shape — the `MYSHOP_DB_NAME` env override ahead of the
site's registered db name, `DbConfig::test` connect, every failure degrades
to the no-DB shape and never 500s), `resolve_store` (slug match on
`store_slug`; absent/empty/unknown → the default store, spec §3.1),
`theme_key` (the store's `theme_settings` key, the `default` house fallback
when the store has no row — `DEFAULT_THEME` const), and `published_stores`
(the office switcher's list). `Store` gained `find_by_slug` / `published` /
`default_store` (the spec §3.1/§3.2 lookups). The shop and office modules
each carry a thin `c`-dispatch shell (`c=home` → the placeholder card,
unknown `c` → a 404 on the same shell) until ticket 09 / 12 fill the
screens; both reuse `store_context` for the `s=` dimension.

**Branding.** The MyShop wordmark (Inter 600 + `fa-bag-shopping`) is the
`.brand` on every surface; `og:site_name` = "MyShop". The generated PNG mark
(`examples/gen_logo.rs` — a deterministic parametric draw: white
shopping-bag silhouette on a rounded tile in the house `--brand` teal
#0d9488) writes `static/logo/myshop-64.png` (favicon) + `myshop-512.png`
(og image), both committed; re-run with `cargo run --example gen_logo -p app`.
Zero source-app brand strings survive in `crates/` (the core model doc-comments
reworded to "the source app"; the gate mirrored by
`static_tree::no_source_branding_string_…` and by `the brand-string grep over crates/`
→ empty).

**i18n.** Every new chrome label is a `t(lang, en, th)` pair (the store
placeholder, the theme select's `aria-label` + Light/Dark options, the store
switcher's `aria-label`, the 404 copy, the landing/placeholder cards); Thai
serves through the vendored Noto Sans Thai.

**Spawn / static-tree pins (spec §8).** `cgi_harness`: the storefront no-DB
degrade (`data-theme="default"` + placeholder label, no select, no IIFE);
the office shell (light attribute + the Light/Dark select + the IIFE markers
incl. the `matchMedia` fallback + the `storeSwitch` wiring, no switcher in
the no-DB degrade); the landing default-theme + branding metas; the storefront
Thai lang round-trip (`<html lang="th">`, the opposite-language chip, the Thai
placeholder label); the office Thai theme-select labels; asset links resolve
(every `/myshop/static/…` ref in the landing exists non-empty on disk, ≥7
refs); and the **live census pin** — spawned against the seeded `test-myshop`
(the `MYSHOP_DB_NAME` override pointing the child at the test schema; graceful
skip when the socket is down) asserting each of the five stores'
`theme_settings` key renders server-side (`s=altura` → `data-theme="altura"`
+ the store-name label), the absent-`s=` default-store fallback, and the
no-settings arm (a throwaway published store renders `default`).
`static_tree`: the 35-token contract covered by every theme block, the
`myshop-table*` markers, the base font stack, the logo PNG dimensions
(magic + IHDR 64/512), and the no-source-branding gate.
