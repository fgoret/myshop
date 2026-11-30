# 02 — Vendiac Standard theme palettes: extract the design tokens

Type: research
Status: open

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
