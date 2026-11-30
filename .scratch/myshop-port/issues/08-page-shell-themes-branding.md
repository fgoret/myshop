# 08 — Page shell, theming, and MyShop branding

Type: task
Status: open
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
