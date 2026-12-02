import { defineConfig } from "@playwright/test";

// MyShop-port ticket 15 — the Playwright e2e suite (spec §8).
//
// Framework pin: @playwright/test ~1.63. This box's cached browser is
// chromium-1243, exactly 1.63.x's expected revision, so `npm install` is
// zero-download for browsers; a newer pin (1.65.x) would fetch a ~150 MB
// chromium and possibly new system deps. The pin itself lives in
// package.json (JSON has no header comments — it is recorded there in the
// `description` field as well).
//
// No `webServer:` directive: Apache is external infrastructure (the
// user-managed `myshop` vhost: `ServerName myshop` → 127.0.0.1,
// DocumentRoot /opt/www/myshop, `DirectoryIndex myshop.cgi`, `+ExecCGI`),
// not something Playwright starts or owns. A reachability probe in the
// spec skips the suite gracefully when Apache is down — or when the app
// is up but the production census is not seeded (the probe names the
// seed command in the skip reason) — the Rust live-DB graceful-skip
// convention.
//
// baseURL http://myshop is the host pin (spec §4.3's single-site
// registry: `HTTP_HOST: myshop` → `MyshopSite::Local` → schema `myshop`,
// the same pin as the deployed binary's own resolution). **URL form:
// the bare vhost path** — the spec addresses `http://myshop/?m=…`; the
// vhost's DirectoryIndex serves the installed myshop.cgi at that path
// (the explicit `http://myshop/myshop.cgi?m=…` form is equivalent — the
// in-page relative `?m=…` hrefs resolve against whichever document URL
// the page stands on). The pages' in-head asset refs carry the
// one-segment `/myshop/static/…` prefix, which the vhost's
// `Alias /myshop /opt/www/myshop` resolves to the installed static
// tree. Data prerequisite: the production `myshop` schema seeded with
// the MockMyshop census (`MYSHOP_SEED_PROD=1 cargo test -p mock --test
// seed_production`), and the binary installed with `./deploy-myshop
// --smoke` after any app-source change. It is set on the chromium
// project's `use` (spider7 verified empirically on 1.63.0 that the
// project-level form is what relative `page.goto` resolves against).
export default defineConfig({
  testDir: "./specs",
  // One-off local runs against shared infra (the app's shared sessions
  // dir, the local MySQL `myshop` schema): serial, no retries — keep runs
  // deterministic and failures honest.
  fullyParallel: false,
  workers: 1,
  retries: 0,
  timeout: 20_000,
  expect: {
    timeout: 5_000,
  },
  reporter: "list",
  projects: [
    {
      name: "chromium",
      use: {
        browserName: "chromium",
        baseURL: "http://myshop",
      },
    },
  ],
});
