# 15 — Playwright e2e suite against the installed binary

Type: task
Status: resolved
Blocked by: 14

## Question

Build the browser-level suite per spec §8, modeled on
`/home/fg/dev/spider7/e2e/` (config pins: `@playwright/test ~1.63` zero-download
against the cached chromium revision, serial, no retry, no `webServer`, reachability
probe that `test.skip`s when Apache is down; settle the `baseURL`/host pin for
`/myshop/myshop.cgi` here):

- **storefront happy path** — load the default store's themed home (assert the
  store's pinned `data-theme`), add a product to the cart (in-place swap),
  complete checkout (name + email), land on the order page with the
  *payment pending* banner and the right totals
- **office acts** — pick a different store theme in the office → the storefront
  re-renders in that theme; create a product in the office → it appears in the
  storefront `c=products`
- **office light/dark** — the theme select persists across navigation
  (localStorage)
- **en/th switch** — header switcher round-trips both surfaces
- **media** — product images load (natural width > 0, correct source URL)

Run after `deploy-myshop --smoke`; record the run result (acts green/skipped) in
the answer.

## Answer

The suite is `e2e/` (spider7 `e2e/`'s shape), 5 acts + a reachability probe,
driving the *installed* binary on the real local Apache. **Run result: 5/5
passed** (`cd e2e && npx playwright test`, Apache up, production `myshop`
census-seeded; the probe-skip did not fire).

**Host / baseURL pin** (the open "e2e host pin" item — settled here).
`baseURL` is **`http://myshop`** — spec §4.3's single site, served by the
user-managed `myshop` vhost (`ServerName myshop` → 127.0.0.1, DocumentRoot
`/opt/www/myshop`). Acts address the **bare vhost path form**
(`http://myshop/?m=…`): the vhost's `DirectoryIndex myshop.cgi` serves the
installed binary at that path, and its `Alias /myshop /opt/www/myshop`
resolves the in-head `/myshop/static/…` asset refs to the installed static
tree. Rationale: spec §4.3 names exactly one site and it already lives at
this host — no second form to support. No `webServer` directive: Apache is
external infrastructure (ticket 14), so Playwright must not own its
lifecycle.

**Zero-download pin.** `e2e/package.json` pins `@playwright/test: ~1.63`
(locks to 1.63.0, recorded in `package-lock.json`) — the revision whose
expected Chromium build is the installed `chromium-1243` cache, so
`npx playwright test` runs it without fetching a browser. Config: serial
(`fullyParallel: false`, `workers: 1`), `retries: 0`, 30 s test / 5 s expect
timeouts, a single `chromium` project with the `baseURL`.

**Seeding the production schema.** `crates/mock/tests/seed_production.rs`
— opt-in (`MYSHOP_SEED_PROD=1 cargo test -p mock --test seed_production`),
runs `MockMyshop::generate` against `DbConfig::test("myshop")` (the
non-production flag against the production schema name — the mock's
production guard is the only gate, per spec §6), and asserts the spec §6
post-state counts (5 stores / 5 theme_settings / 120 products / 120
storefront_media / 120 store_products / 5 orders). A plain `cargo test
--workspace` never opens the production schema; the live-DB tests stay on
`test-myshop` (which the census test re-seeds, untouched by this seam).
Re-seeding drops + recreates + re-seeds, so it resets `myshop` to the clean
census (any e2e-placed orders / office-created products are swept).

**Probe + skip policy.** `test.beforeAll` fetches
`http://myshop/?m=shop&c=home` and `test.skip`s the whole suite only on two
failure modes: Apache down (fetch throws / non-200 → "e2e skipped: …
(fetch failed / HTTP 503)") and app up but the census not seeded (200
without `data-theme="altura"` → the reason names the seed command). Both
modes were verified (apache2 stopped → skip; seeded + up → 5/5). The probe
stays HTTP-level; every other assertion is a data assertion. No
`test.skip` anywhere else.

**Acts** (`e2e/specs/myshop.spec.ts`):

1. **storefront happy path** — the default store's home carries the pinned
   `data-theme="altura"` (server-rendered, spec §4.6); product 1 is "Table
   Lamp" ฿150.00; the classic Add-to-cart CTA lands on the cart (line +
   total, `mshop` cookie HttpOnly); the stepper's in-place htmx swap updates
   `#cart-region` to qty 2 / ฿300.00 with no URL change; checkout fills
   `#checkout-name` / `#checkout-email`; Place order navigates to
   `?m=shop&c=order&num=ST-…` and the page shows the payment-pending banner
   + Status "Payment pending" + the right total.
2. **office acts** — on `kinema` the store-switcher shows the current pin
   active; picking `pepita` (the theme select's swatch card, htmx
   `do_select`) re-renders the storefront `data-theme="pepita"` cross-surface
   (the office's pin, spec §4.6), then the pin is restored; creating a
   product (the office `#new-product-form` via `do_save`) makes it appear on
   the storefront `c=products`, and the act deletes it (`do_delete`) so the
   schema ends census-shaped.
3. **office light/dark** — the office theme select (`#themeSelect`) switches
   to dark; the choice persists across an office navigation (the localStorage
   seam, spec §4.7 — dark re-applies on the settings page) without leaking to
   the storefront (still `altura`); restored to light.
4. **en/th switch** — the header language switcher round-trips `en` → `th` →
   `en` on both surfaces (storefront + office), asserting the `mshop_lang`
   cookie and the rendered strings.
5. **media** — the storefront product image loads (`naturalWidth > 0`) with
   source `?m=shop&c=media&id=1`; a direct fetch of that URL returns
   `image/png` and exactly 142 813 bytes (the census `media/altura/product-00.png`,
   the same pin the deploy-smoke check 3 asserts).

**App fix surfaced by the suite.** `place_order_action`'s success arm
returned a bare 302 on the htmx wire — htmx followed it and nested the full
order document inside `#checkout-region` (double `.site-header`). Now:
`ctx.req.hx_request` → `html_hx("", Some(cookie), Some(target))` (200 +
`Set-Cookie` + `HX-Redirect` on the empty body, spec §2 / ADR-0008), else
the classic redirect (wire bytes unchanged). Extended the htmx arm's wire
test in `crates/app/tests/cgi_harness.rs` and re-ran `./deploy-myshop
--smoke` (all five checks green, incl. check 5's byte-identical classic
wire).

**Test-infra fix surfaced by the seed.** With the production `myshop`
census-seeded, no-DB-degrade unit tests (shop + office) that set
`MYSHOP_DB_NAME` in the *request* env began opening the real DB — `open_db`
reads the *process* env, so the tests needed a process-env guard. Added a
`NoDbEnv` (`set_var`/`remove_var` scoped to the test) to those tests; they
degrade deterministically whether or not a live `myshop` schema exists.
The last one found: the office `c`-dispatch test (`the_c_dispatch_…`, which
covers the products write arms including `do_delete&id=1`) — unguarded, its
`do_delete&id=1` arm deleted listing 1 → product 1 → media 1 on the
production schema on *every* `cargo test` run (visible as act 1's first home
card flipping to "Floor Mirror" after a gate run). One guard at the test's
top covers all its arms — the read arms (`c=products`, `do_new`,
home / settings / themes) are not mutating, but the test's stated intent is
the no-DB arm, so they ride the same sentinel.

**Run history:** 5/5 green on a fresh census (the final run: re-seed via the
seam, then the full suite — 4.6 s, no probe skip). Post-state as designed:
the census intact + act 1's `E2e Buyer` order (the intended demo activity) +
act 2's create-then-delete trace (office media row soft-deleted, catalog back
to the 120-row census).

One earlier green run was invalidated by an out-of-band write that deleted
catalog product 1 on the production schema (visible as act 1's first home
card flipping to "Floor Mirror" with no suite `do_delete` in the Apache log
for it). Root cause (found on the orchestrator's re-run): the office
`c`-dispatch unit test — the one no-DB-degrade test **without** the
`NoDbEnv` process-env guard — ran its `do_delete&id=1` products arm against
the census-seeded production `myshop` on **every** `cargo test` (before the
ticket, production was empty so the no-DB and empty-DB arms were
indistinguishable to its status assertions). Fix: the test's `NoDbEnv`
guard (the ninth and final one; no app-handler change). Re-verified in the
reproducibility order: re-seed (`MIN(id)=1`, 120 products) →
`cargo test --workspace` green **with `MIN(id)=1` still after** →
`npx playwright test` **5/5** (5.0 s) → a second consecutive
`npx playwright test` **5/5** (5.2 s), `MIN(id)=1` / 120 rows after each —
the only deltas are the expected act-1 order + act-2 create/delete traces.
The suite's own writes are all self-contained (act 2 deletes exactly the
product it creates).

**Left in place:** production `myshop` census-seeded (the suite's data
prerequisite; re-seed with the command above), `/opt/www/myshop/` installed
(re-deployed after the app fix), Apache active. `git status` clean.
