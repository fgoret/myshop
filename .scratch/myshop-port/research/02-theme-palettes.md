# 02 — upstream Standard theme palettes: extracted design tokens

Sources (all read-only, upstream tree at `/home/fg/dev/tonkla/<upstream>`):

- `app/src/main/resources/web/themes/engine/atelier/{altura,sundial,pepita,hedgerow,kinema}.css`
  (+ their `.mjs` builders, used only for pepita's `--stage` pastel palette)
- `app/src/main/resources/web/themes/fonts/atelier/{altura,sundial,pepita,hedgerow,kinema}.css`
- `app/src/main/resources/web/themes/engine/theme-store.css` (tx-* section engine, for shared
  variable usage; the five Standard themes use their own `.at-*`/`sd-*`/… namespaces and do
  NOT set the tx-* `--accent`/`--alt` variables)
- Token contract: `/home/fg/dev/spider7/crates/app/static/css/spider7.css` `:root`
  (35 tokens, listed once at the end of each table below).

**How to read the tables.** Every theme file has three layers: an original design, a
"1.00 reference pass" owner override (square corners, letter-spaced buttons), and — for
kinema only — a final "Spotlight" rewrite. CSS last-write-wins within a file, so the values
below are the *effective* (last-defined) ones, no `data-preset` set. Each theme also ships
presets `b`/`c` (a second and third neutral/accent variant, e.g. sundial `b` = warm
`#f8f5ef` bg, `c` = green-ink `#1d3328`); a port pinned to one theme per store can ignore
them unless a preset is wanted later.

## 1. altura

upstream concept → value (`altura.css`, last definitions):

- `--bg` #fff (page), `--ink` #000, `--mut` rgba(0,0,0,.62), `--line` rgba(0,0,0,.1),
  `--soft` #f4f4f4 (photo backgrounds, quick-add hover, cart summary panel)
- shape: `--std-r-btn` 14px, `--std-r-field` 10px, `--std-r-opt` 14px, `--std-r-sw` 10px;
  photo tiles square (0)
- body 15px/1.5, tracking −.005em; headings weight 500, hero h1 clamp(40→64px) tracking −.035em
- accent = ink #000 (monochrome, image-led; buttons ink-filled, hover is `color-mix(ink 84%,#fff)`)
- sale-now red `#b3261e`, low-stock amber `#8a4b00`, hero photo scrim rgba(0,0,0,.56),
  hero fallback #1a1a1a
- header: sticky, white, 1px rgba(0,0,0,.1) bottom rule, 56px mobile / 68px desktop;
  wordmark Syncopate 700 ("AL Mark") uppercase .24em tracking
- footer: 1px top rule, muted links, 2fr/1fr/1fr grid, 13px base row

Map onto spider7:

| spider7 token | value | note |
|---|---|---|
| `--bg-page` | `#fff` | |
| `--card-bg` | `#fff` | |
| `--border-c` | `rgba(0,0,0,.1)` | |
| `--text-primary` | `#000` | |
| `--text-muted` | `rgba(0,0,0,.62)` | |
| `--text-faint` | *(gap)* derive ~`rgba(0,0,0,.4)` | upstream has no third text tier |
| `--field-bg` | `#fff` | fields are white w/ ink border |
| `--chip-bg` | `#f4f4f4` | = upstream `--soft` |
| `--row-hover` | *(gap)* `#f4f4f4` | upstream hover = ink border/underline, no fill |
| `--header-bg` | `#fff` | |
| `--seg-bg` | transparent (ink-outlined) | filter buttons |
| `--seg-active-bg` | `#000` | `at-sz[aria-pressed]` |
| `--seg-active-text` | `#fff` | |
| `--progress-track` | *(gap)* `#f4f4f4` | no progress UI in altura |
| `--brand` | `#000` | accent = ink |
| `--hero-grad` | *(gap)* flat `#1a1a1a` or photo-scrim `rgba(0,0,0,.56)` over `#1a1a1a` | no gradients in upstream |
| `--status-keep` / `-bg` | *(gap)* none used | green tier unused |
| `--status-review` / `-bg` | `#8a4b00` / `rgba(138,75,0,.12)` | low-stock tier |
| `--status-stop` / `-bg` | `#b3261e` / `rgba(179,38,30,.12)` | sale price |
| `--chart-keep/review/stop` | *(gap)* copy of status trio | |
| `--chart-grid` / `--chart-label` | *(gap)* `rgba(0,0,0,.08)` / `#000`@.4 | |
| `--tooltip-bg` / `-text` / `-border` | `#fff` / `#000` / `rgba(0,0,0,.1)` | cart popover |
| `--card-radius` | `0` | photo tiles square |
| `--card-shadow` | `0` | no shadows |
| `--card-border-width` | `0` | |
| `--field-radius` | `10px` | |
| `--seg-radius` | `14px` | buttons/option buttons |
| `color-scheme` | `light` | |

## 2. sundial

upstream concept → value (`sundial.css`, last definitions):

- `--bg` #fff, `--ink` #121212, `--mut` rgba(18,18,18,.75), `--line` rgba(18,18,18,.12),
  `--cream` #f3f3f3 (photo bgs, service band, sheet menu footer), `--deep` #121212
- shape: radius **0 everywhere** (`--std-r-*`: 0), 1px ink outlines, inset-shadow "thickens on hover"
- body 15px (16px ≥750px)/1.8, tracking .04em; headings weight 400, h1 clamp(30→52px)
- accent = ink #121212; badge blue #334fb4; low-stock #8a4b00; banner scrim rgba(0,0,0,.56),
  banner fallback #1a1a1a, `is-type` banner on #f3f3f3
- header: sticky, white, 1px bottom rule, bar ≥64px, centered logo; wordmark Bodoni Moda 700
  ("SD Mark") uppercase; nav row centered under the bar, muted, underline on hover
- footer: 1px top rule, muted links, 2fr/1fr/1fr, 13px base
- sheet-menu hover fill #f6f6f6

Map onto spider7:

| spider7 token | value |
|---|---|
| `--bg-page` | `#fff` |
| `--card-bg` | `#fff` |
| `--border-c` | `rgba(18,18,18,.12)` |
| `--text-primary` | `#121212` |
| `--text-muted` | `rgba(18,18,18,.75)` |
| `--text-faint` | *(gap)* ~`rgba(18,18,18,.45)` |
| `--field-bg` | `#fff` |
| `--chip-bg` | `#f3f3f3` (upstream `--cream`) |
| `--row-hover` | `#f6f6f6` |
| `--header-bg` | `#fff` |
| `--seg-bg` | transparent |
| `--seg-active-bg` | `#121212` |
| `--seg-active-text` | `#fff` |
| `--progress-track` | *(gap)* `#f3f3f3` |
| `--brand` | `#121212` |
| `--hero-grad` | *(gap)* flat: photo scrim `rgba(0,0,0,.56)` / fallback `#1a1a1a`; `is-type` band `#f3f3f3` |
| `--status-keep` / `-bg` | *(gap)* none used |
| `--status-review` / `-bg` | `#8a4b00` / `rgba(138,75,0,.12)` |
| `--status-stop` / `-bg` | `#334fb4` / `rgba(51,79,180,.12)` (the blue badge — closest slot; flag: it is a badge accent, not an error) |
| `--chart-keep/review/stop` | *(gap)* |
| `--chart-grid` / `--chart-label` | *(gap)* |
| `--tooltip-bg` / `-text` / `-border` | `#fff` / `#121212` / `rgba(18,18,18,.12)` |
| `--card-radius` | `0` |
| `--card-shadow` | `0` |
| `--card-border-width` | `0` |
| `--field-radius` | `0` |
| `--seg-radius` | `0` |
| `color-scheme` | `light` |

## 3. pepita

upstream concept → value (`pepita.css` + `pepita.mjs`, last definitions):

- `--bg` #fbf8f4, `--ink` #1d1a19, `--mut` #5b5552, `--line` #e6dfd7, `--card` #fff,
  `--cream` #f3ece4, `--soft` #f4e2d8, `--coral` #c2410c, `--coral-d` #9a3412
- shape: `--std-r-btn` 11px, cards 12px, fields 10px
- body 16px/1.6; headings weight 500, h1 clamp(30→56px)
- after the 1.00 pass, buttons + announcement bar are ink; **coral survives** in cart-count
  pill, quick-add hover, and presets; hero is a rounded photo with an overlapping `--soft`
  pastel card; discount chip green `#1e4d00` on `#dcefd0`; low-stock `#8a3a00`
- **product stage**: `--stage` pastel assigned per product from
  `['#ffe2cc','#dcefd0','#dbe6fb','#fadcea','#fcefc0','#e4e0fa']` (`pepita.mjs:19`, default
  `#ffe2cc`) — no spider7 token
- cart meter: track `#f3ece4`, fill `#2f7a3d`
- header: sticky, page-bg, 1px bottom rule, centered uppercase store name (.12em), tools right
- footer: **dark ink footer** #1d1a19, white text, giant store name clamp(36→88px),
  base-row text #d9d0c8
- wordmark Bricolage Grotesque 800 ("PP Mark")

Map onto spider7:

| spider7 token | value |
|---|---|
| `--bg-page` | `#fbf8f4` |
| `--card-bg` | `#fff` |
| `--border-c` | `#e6dfd7` |
| `--text-primary` | `#1d1a19` |
| `--text-muted` | `#5b5552` |
| `--text-faint` | *(gap)* ~`#8a817a` |
| `--field-bg` | `#fff` |
| `--chip-bg` | `#f3ece4` |
| `--row-hover` | `#f3ece4` (icon-button hover) |
| `--header-bg` | `#fbf8f4` |
| `--seg-bg` | transparent |
| `--seg-active-bg` | `#1d1a19` |
| `--seg-active-text` | `#fff` |
| `--progress-track` | `#f3ece4` |
| `--brand` | `#c2410c` (coral — the one true chromatic accent; hover `#9a3412`) |
| `--hero-grad` | *(gap)* flat photo + pastel card `#f4e2d8`; fallback `#1a1a1a` |
| `--status-keep` / `-bg` | `#1e4d00` / `#dcefd0` (discount chip) |
| `--status-review` / `-bg` | `#8a3a00` / `rgba(138,58,0,.12)` |
| `--status-stop` / `-bg` | `#c2410c` / `rgba(194,65,12,.12)` (coral doubles as sale) |
| `--chart-*` | *(gap)* |
| `--tooltip-bg` / `-text` / `-border` | `#fff` / `#1d1a19` / `#e6dfd7` |
| `--card-radius` | `12px` |
| `--card-shadow` | `0` (quick-add used `0 1px 3px rgba(0,0,0,.12)`, removed in 1.00) |
| `--card-border-width` | `0` |
| `--field-radius` | `10px` |
| `--seg-radius` | `11px` |
| `color-scheme` | `light` |

## 4. hedgerow

upstream concept → value (`hedgerow.css`, last definitions):

- `--bg` #efece7 (page, warm grey), `--paper` #f8f6f2 (cards/fields), `--ink` #232622,
  `--mut` #5a5c57, `--line` #d5d0c7, `--olive` #2b302a (1.00 darkens it to near-ink;
  original #4a5a2c olive survives in presets/wordmark), `--olive-d` #121412,
  clay #9c4a2f (original sale color, kept in base `.hg-sale`)
- shape: `--std-r-btn` 7px, fields 6px, cards 6px (photo top corners 5px)
- body Instrument Sans 16px/1.65 tracking .01em; headings **Fraunces weight 300**
  (light serif), h1 clamp(30→64px)
- buttons: `#2b302a` fill, white text, hover `#121412`, 7px radius
- **dark announcement/util band** #2b302a, text #f3f1ec; **dark newsletter band** #2b302a
  in footer; sale/soonest badge: #2b302a bg white text
- product cards: outlined — `#f8f6f2` bg, **1px #d5d0c7 border**, 6px radius
- header: page-bg, centered serif store name, nav row 2 centered underline hover, 1px bottom rule;
  wordmark Cormorant Garamond 600 ("HG Mark") uppercase .08em
- footer: paper bg, **giant serif store name** clamp(44→150px) weight 300, uppercase 13px sans
  section labels
- sort/view tabs: quiet text tabs (no chip background) after 1.00

Map onto spider7:

| spider7 token | value |
|---|---|
| `--bg-page` | `#efece7` |
| `--card-bg` | `#f8f6f2` (upstream `--paper`) |
| `--border-c` | `#d5d0c7` |
| `--text-primary` | `#232622` |
| `--text-muted` | `#5a5c57` |
| `--text-faint` | *(gap)* ~`#8b8d85` |
| `--field-bg` | `#f8f6f2` |
| `--chip-bg` | `#f8f6f2` |
| `--row-hover` | *(gap)* `#f0ede6` (no fill hover in upstream; cards use border→ink) |
| `--header-bg` | `#efece7` |
| `--seg-bg` | transparent (quiet text tabs) |
| `--seg-active-bg` | transparent, underline |
| `--seg-active-text` | `#232622` |
| `--progress-track` | *(gap)* `#d5d0c7` |
| `--brand` | `#2b302a` (olive/dark; original olive `#4a5a2c` is the preset-c accent) |
| `--hero-grad` | *(gap)* flat collage tiles on #e2ded6; statement hero has no image |
| `--status-keep` / `-bg` | *(gap)* none used |
| `--status-review` / `-bg` | `#9c4a2f` / `rgba(156,74,47,.12)` (clay, low-stock) |
| `--status-stop` / `-bg` | `#2b302a` / `rgba(43,48,42,.12)` (sale badge) |
| `--chart-*` | *(gap)* |
| `--tooltip-bg` / `-text` / `-border` | `#f8f6f2` / `#232622` / `#d5d0c7` |
| `--card-radius` | `6px` |
| `--card-shadow` | `0` |
| `--card-border-width` | `1px` (the only outlined-card theme) |
| `--field-radius` | `6px` |
| `--seg-radius` | `7px` |
| `color-scheme` | `light` |

## 5. kinema

`kinema.css` has **three** layers; effective values are the final "Spotlight" block
(overrides the shared Sundial base and the 1.00 square pass):

- `--bg` #fff, `--ink` #202020, `--mut` #595959, `--line` #e8e8e8, `--soft` #f3f2f0,
  `--cream` #f6f5f2, `--deep` #121212, `--r` 4px (buttons), `--rc` 10px (photo tiles),
  `--max` 1100px
- body Work Sans 15px (16px ≥750px)/1.7 tracking .01em; headings weight 400, h1 clamp(28→40px)
  tracking −.03em
- **yellow accent**: add-to-cart `.km-btn.is-buy` #ffe667 (border #f3df64, hover #f4dc54,
  text #151515); all other buttons ink #202020; line button white + 1px #444 inset
- badge #232323 white text; brand-mark tile #151515
- header: **borderless**, tall (132px desktop), left-aligned wordmark, tools right;
  wordmark Archivo Black 400 ("KM Mark") uppercase −.055em
- story band: bordered, centered, giant KM Mark headline; footer: centered 12px muted links,
  no grid columns (unlike the other four)
- photo tiles 1:1, 10px radius, #f3f2f0 bg; mobile PDP gallery square, no radius

Map onto spider7:

| spider7 token | value |
|---|---|
| `--bg-page` | `#fff` |
| `--card-bg` | `#fff` |
| `--border-c` | `#e8e8e8` |
| `--text-primary` | `#202020` |
| `--text-muted` | `#595959` |
| `--text-faint` | *(gap)* ~`#989898` |
| `--field-bg` | `#fff` |
| `--chip-bg` | `#f3f2f0` |
| `--row-hover` | `#f6f5f2` (upstream `--cream`; base used #f2f2f2) |
| `--header-bg` | `#fff` |
| `--seg-bg` | transparent |
| `--seg-active-bg` | `#121212` (`--opt-on`) |
| `--seg-active-text` | `#fff` |
| `--progress-track` | *(gap)* `#f3f2f0` |
| `--brand` | `#202020` (ink; yellow #ffe667 = secondary accent, *(gap)* — see below) |
| `--hero-grad` | *(gap)* flat #1a1a1a fallback / story band borders on #fff |
| `--status-keep` / `-bg` | *(gap)* none used |
| `--status-review` / `-bg` | *(gap)* none used (no stock tiers in Spotlight pass) |
| `--status-stop` / `-bg` | `#232323` / `rgba(35,35,35,.1)` (badge) |
| `--chart-*` | *(gap)* |
| `--tooltip-bg` / `-text` / `-border` | `#fff` / `#202020` / `#e8e8e8` |
| `--card-radius` | `4px` (10px for photo tiles = `--rc`; pick per component) |
| `--card-shadow` | `0` |
| `--card-border-width` | `0` |
| `--field-radius` | `2px` (step control / lang select) |
| `--seg-radius` | `4px` |
| `color-scheme` | `light` |

## Typography (all five) — divergence from Inter/Noto

Every theme self-hosts its faces from `fonts/atelier/<key>.css` (woff2, `font-display:
swap`); all are OFL. Body + Thai + wordmark, effective after the 1.00 passes:

| theme | body face (weights) | Thai face | wordmark face (weight) |
|---|---|---|---|
| altura | Inter Tight (400/500) | IBM Plex Sans Thai (400/500) | Syncopate 700 |
| sundial | Albert Sans (400/500) | Anuphan (400/500) | Bodoni Moda 700 |
| pepita | Parkinsans (400/500) | Mitr (400/500) | Bricolage Grotesque 800 |
| hedgerow | Instrument Sans (400/500) + **Fraunces 300 display** | Taviraj | Cormorant Garamond 600 |
| kinema | Work Sans (400/500) | Noto Sans Thai (400/500) | Archivo Black 400 |

For an Inter/Noto-only port: body → Inter 400/500 (closest: altura is already Inter
Tight; sundial/kinema letter-spaced caps lose their character most). The big divergences
are (a) **hedgerow's light-weight serif display** (Fraunces 300 for h1/h2/product names —
Inter has no serif; Noto Serif would be the only fallback that reads right), and
(b) the **per-theme wordmark faces** (five distinct display faces incl. two serifs) —
spider7 has no display-font token, so either keep Inter bold + tracking or vendor one
display face. Thai: Inter has no Thai; Noto Sans Thai covers all five (upstream itself uses
four different Thai faces).

## Shared signal (what ticket 08 can factor out)

- All five are **light** (`color-scheme: light`), all use a 1px hairline
  (`--line` ≈ ink @ 10–12% alpha or a warm grey) and **zero shadows** on cards.
- Buttons: solid ink-family fill, white text, hover = darkened fill or thickened outline
  (sundial/kinema use inset box-shadow 1px→2px instead of border); min-height 44–52px.
- Focus ring: `2px #1d4ed8` outline offset 3px in all (upstream `--tick`).
- Hover fill for icon buttons/menus: neutral 4–6% grey (sundial/kinema #f2–f6…, altura
  #f4f4f4, pepita cream).
- Section rhythm: 48–72px vertical padding; product grid 2→3/4 columns, gap 8–24px.
- Hero/banners: flat photo + `rgba(0,0,0,.56)` scrim, white copy, `#1a1a1a` fallback;
  no gradient anywhere → `--hero-grad` must be synthesized per theme (flat brand or
  two-step darkened brand).
- Headers all sticky except kinema (borderless, tall); footers all hairline-top + muted
  13px links **except pepita (dark ink footer, giant name)** and **hedgerow (giant serif
  name + dark newsletter band)**.

## Gaps (upstream concept with no spider7 35-token slot)

1. **Display/wordmark face** per theme (5 distinct faces) — no font token at all in the
   35; Inter/Noto port diverges most on hedgerow (light serif).
2. **Secondary accent** — pepita coral #c2410c, kinema yellow #ffe667, sundial/kinema
   blue badge #334fb4, hedgerow clay #9c4a2f; spider7 has one `--brand`.
3. **Product stage pastels** — pepita's per-product `--stage` (6-color pastel set,
   default #ffe2cc); no spider7 token (closest: `--chip-bg`, but pepita uses it for
   neutral chips too).
4. **Hero scrim / fallback** — rgba(0,0,0,.56) over photos, #1a1a1a fallback; must ride
   on `--hero-grad` (e.g. `linear-gradient(rgba(0,0,0,.56),rgba(0,0,0,.56)), #1a1a1a` is
   not possible in one token — encode as flat `#1a1a1a`-ish grad).
5. **Dark band / inverse surface** — announcement bar (ink / white+rule / #2b302a) and
   pepita's dark footer; no spider7 token (could map to `--header-bg` only if header and
   band share a color; they don't in pepita).
6. **`--text-faint`** — upstream stops at a muted tier; derive per theme (≈ ink @ 35–45%).
7. **`--chart-*` and `--progress-track`** — storefront-only UI has little use; fill from
   the status trio / neutral hairline so the block stays self-contained.
8. **Per-theme button radius vs photo radius** (kinema 4px vs 10px, altura 14px vs 0,
   hedgerow 7px vs 5px/6px) — spider7's `--field-radius`/`--seg-radius`/`--card-radius`
   split approximates this, but some themes need a sixth radius (quick-add 40px@10px in
   altura) that will have to hard-code.
