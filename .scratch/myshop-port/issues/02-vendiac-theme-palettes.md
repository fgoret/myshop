# 02 — Vendiac Standard theme palettes: extract the design tokens

Type: research
Status: resolved

## Question

Extract the concrete design tokens of the five vendiac Standard store themes
(`altura`, `sundial`, `pepita`, `hedgerow`, `kinema`) so ticket 08 can build
`html[data-theme]` blocks in `myshop.css` that read like the originals.

Per theme, determine from
`/home/fg/dev/tonkla/vendiac-website/app/src/main/resources/web/themes/engine/atelier/`
(each theme's `.css` + `.mjs`), `…/engine/theme-store.css`, and
`…/web/themes/fonts/atelier/<key>.css`:

- accent/brand color and its usage (buttons, links, highlights)
- background and surface colors (page, card, header/footer)
- text colors (primary, muted)
- typography: font families/weights the theme requests (note which are
  vendiac-hosted fonts and what an Inter/Noto-only port should fall back to)
- border-radius, shadows, spacing or density signals
- header/footer treatment differences between themes

Output: a per-theme token table mapping each extracted value onto the nearest
spider7 35-token contract name (the token list is in
`/home/fg/dev/spider7/crates/app/static/css/spider7.css` `:root`), with gaps
flagged where a vendiac theme concept has no spider7 token. Keep it to values,
no code.

## Answer

All five are light, zero-shadow, hairline-bordered themes whose "accent" is mostly
ink: altura #000 (Inter Tight; radius 14/10, square photos), sundial #121212 with
cream #f3f3f3 (Albert Sans; radius 0), pepita #c2410c coral on warm #fbf8f4/#f3ece4
(Parkinsans; radius 11/12/10, dark ink footer), hedgerow #2b302a olive on paper
#efece7/#f8f6f2 (Instrument Sans + light **Fraunces 300** display; radius 7/6, the
only outlined-card theme), kinema #202020 ink + #ffe667 yellow buy button (Work
Sans; radius 4/10, borderless header). Shared: 1px line ≈ ink @10–12%, flat photo
hero scrim rgba(0,0,0,.56) with #1a1a1a fallback, #1d4ed8 focus ring, 44–52px
buttons, 48–72px section rhythm. Gaps the 35-token contract lacks: per-theme
display/wordmark face (5 distinct, incl. 2 serifs), secondary accent (coral /
yellow / blue badge / clay), pepita's 6-color product-stage pastel set, dark
announcement/newsletter band + pepita's dark footer, and a third text tier
(derive `--text-faint` at ~40% ink). Per-theme token tables with every value
mapped: full findings below.

Full findings: `.scratch/myshop-port/research/02-vendiac-theme-palettes.md`
