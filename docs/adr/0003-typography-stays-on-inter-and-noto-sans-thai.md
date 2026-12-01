# Per-theme typography stays on Inter + Noto Sans Thai

All five upstream store themes self-host a distinct display/wordmark face
(research 02: Syncopate 700, Bodoni Moda 700, Bricolage Grotesque 800,
Cormorant Garamond 600, Archivo Black 400 — and hedgerow's light-weight
Fraunces 300 display). The port does **not** vendor any of them: every
surface runs on the two faces ticket 05 already vendored — Inter
(Latin body/display, 400–800) + Noto Sans Thai (Thai-range
`@font-face`), with per-theme identity expressed as weight /
letter-spacing / size / line-height tweaks scoped under each
`html[data-theme]` block in `myshop.css` (the blocks below the component
rules, sourced from research 02's typography table). The 35-token
contract has no font slot, so a display face would ride outside the
token system anyway; the per-theme typography is a documented
supplement, not a token.

The largest divergence is hedgerow: its quiet light-weight serif display
(Fraunces 300 on h1/h2/product names) stands in as Inter 400 with zero
negative tracking — noted in the CSS header comment as the faithful call.

**Considered options**: vendor the five display woff2s + Thai display
companions (heavier: ~5–10 binary assets, five more `@font-face`
plumbings, and a font channel the 35-token contract gives them no slot
in — rejected for the PoC; the palettes themselves carry the per-store
identity). Keep it decided here (ADR) rather than open in the map: the
spec's §4.5 shell and the ticket 02 gap flags are what this decision
closes; revisit when real storefront content screens (ticket 09+) make a
display face's cost visible.
