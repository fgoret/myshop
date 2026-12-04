# 02 — Header brand chip: "MyShop" links back to the app home

Type: task
Status: resolved

## Question

The top-left "MyShop" wordmark in the `.site-header` is a static
`<div>`. Make it a compact home-link button — styled like the language
switcher chip — that navigates back to the application's home (the
`m=home` landing / published-store directory). The chip appears on every
surface (storefront, office, landing); on the landing it is a self-link.
Amends the `myshop-port` header chrome (spec §4.5).

- **Markup** — the `.site-header` brand becomes `<a class="brand"
  href="?m=home&c=home&a=home">` (a new framework `SITE_HOME_HREF` const,
  the canonical landing URL, matching `HOME_HREF` / `SWITCH_LANG_HREF`),
  keeping the `fa-bag-shopping` mark + "MyShop" text.
- **CSS** — `.brand` adopts the language-switcher's bordered-chip
  treatment (`.7rem`, `--field-bg` background, `--border-c` 1px border,
  `--field-radius`, small padding + a hover accent on `--brand`); no new
  tokens on the 35-token contract.
- **Language** — the chip's target carries no `&lang=`; the landing
  renders in the current `mshop_lang` cookie language.

**Pins / e2e**
- A new spawn pin: the header brand chip is a `?m=home&c=home&a=home`
  link on the storefront, the office, and the landing (no-DB).
- The framework `page.rs` landing test re-pins the header as the
  `a.brand` home link.
- e2e act 6: from a storefront page the chip's `href` is the landing;
  clicking it lands on the published-store directory.

**Out of scope**: any change to the store-scoped home (`m=shop&c=home`),
the office surface, or the landing's own body wordmark (the large
`.brand-wordmark` stays a `<div>`).

Gates green: `cargo fmt --all -- --check`,
`cargo clippy --all-targets -- -D warnings`, `cargo test --workspace`.

## Answer

**Markup** — `crates/app/src/framework/page.rs`:
- New `pub const SITE_HOME_HREF: &str = "?m=home&c=home&a=home";` (the
  canonical landing URL, alongside `SWITCH_LANG_HREF`).
- The `.site-header` brand is now `a class="brand" href=(SITE_HOME_HREF)`
  (was `div class="brand"`); the `fa-bag-shopping` mark + "MyShop" text
  are unchanged. Every surface's header carries the chip; on the landing
  it is a self-link to `?m=home&c=home&a=home`.
- The module + `render` doc notes the wordmark is a home-link chip.

**CSS** — `crates/app/static/css/myshop.css`:
- `.brand` takes the language-switcher's bordered-chip treatment
  (`.7rem` / `--field-bg` / `--border-c` / `--field-radius` / small
  padding + the hover accent on `--brand`); `.brand i` stays
  `--brand`-coloured. No new tokens.

**Pins** — `crates/app/tests/cgi_harness.rs`:
- New `the_header_brand_chip_links_back_to_the_app_home`: the chip's
  `href` is `?m=home&c=home&a=home` on the storefront, the office, and
  the landing (no-DB spawn).
- `crates/app/src/framework/page.rs` landing test: the header brand is
  the `a.brand` home link (the `>MyShop</div>` pin becomes
  `class="brand" href="?m=home&c=home&a=home"` + `>MyShop</a>`).

**e2e** — `e2e/specs/myshop.spec.ts` act 6: from the storefront home the
chip's `href` is the landing and clicking it lands on the published-store
directory (`.home-directory`).

**Cross-effort doc** — `.scratch/myshop-port/spec.md` §4.5: the header
MyShop wordmark is noted as a compact home-link chip.

**Gates** — all green: `cargo fmt --all -- --check`;
`cargo clippy --all-targets -- -D warnings`; `cargo test --workspace`.
Playwright e2e: act 6 passes against the freshly deployed static binary.

## Comments

- 2026-12-04 — Implemented + resolved via `/implement`. The header "MyShop"
  wordmark is now a language-switcher-style chip linking to the app home
  (`?m=home&c=home&a=home`) on every surface; pins + e2e updated; gates
  green.
