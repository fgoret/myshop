# 15 — Playwright e2e suite against the installed binary

Type: task
Status: open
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
