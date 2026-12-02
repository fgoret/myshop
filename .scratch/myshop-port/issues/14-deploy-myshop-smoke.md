# 14 — deploy-myshop: static build, install, five smoke checks

Type: task
Status: resolved
Blocked by: 04, 11, 13

## Question

Write `deploy-myshop` (repo root, modeled on
`/home/fg/dev/spider7/deploy-app`) and run it end-to-end:

- `cargo rustc --release -p app --bin myshop` with the spider7 ADR-0006 flag set
  (`-C target-feature=+crt-static -C relocation-model=static -C link-args=-static
  -C debuginfo=2 -C strip=none`)
- verify "not a dynamic executable" via `file` before installing
- install `/opt/www/myshop/myshop.cgi` + `rsync -a --delete` of
  `crates/app/static/` → `/opt/www/myshop/static/`; ensure the sessions dir
  exists
- `--smoke` with the five checks in spec §7 (no-DB 404 for `m=bogus`; storefront
  home + office asset links resolve; media route returns census PNG bytes +
  `Content-Type`; live office theme-save + storefront `do_place` against
  `test-myshop` via the socket with a throwaway `MYSHOP_SESSIONS_DIR`;
  memory-guard trip → exit 101 with a symbolized `myshop` frame)

Record in the answer: the script's structure, each smoke check's result, and the
installed paths.

## Answer

`deploy-myshop` (repo root, executable) mirrors spider7's `deploy-app` with the
myshop re-prefix; no `--svr6` (local box only).

**Structure**

1. **Build** — `cargo rustc --release -p app --bin myshop` with the ADR-0006 flag
   set (`-C target-feature=+crt-static -C relocation-model=static
   -C link-args=-static -C debuginfo=2 -C strip=none`). `-p app --bin myshop`
   because the package is `app` and the binary target `myshop`.
2. **Verify** — `file -b` must say `statically linked` + `not stripped` and `ldd`
   must say `not a dynamic executable` (unstripped is load-bearing for check 5).
3. **Install** — `cp` + `chmod 0755` to `-t/--target` (default
   `/opt/www/myshop/myshop.cgi`), `rsync -a --delete crates/app/static/ →
   <dirname>/static/`, `mkdir -p <dirname>/sessions/`. `--no-install` builds +
   verifies only; `--smoke` runs the checks against the installed binary.
4. **Smoke** — the five spec §7 checks, each `[n …] ok` / `[n …] FAIL:
   expected vs actual` (the fail diagnostics name the wire or the db row); a
   clean `env -i` CGI spawn (`SCRIPT_NAME=/myshop.cgi`, `HTTP_HOST=myshop`) and a
   `db_row` helper over `/run/mysqld/mysqld.sock` user `fg`; an EXIT trap sweeps
   the scratch targets (media temps, the throwaway sessions dir) on any exit.

**Smoke results** (run end-to-end, build → verify → install → smoke, all green):

1. no-DB unknown-m 404 — **ok**: `MYSHOP_DB_NAME=myshop-smoke-nodb` (absent
   schema, so the 404 proves the router fires before any connect) →
   `Status: 404` + `Content-Type: text/html`.
2. asset links — **ok**: storefront home + office home + the
   `MYSHOP_SEND_MINIFIED_LIBS=1` storefront home (both lib flavors' refs)
   yielded **10 distinct** `/myshop/static/…` refs, each present non-empty in
   the installed tree **and** 200 from the vhost at `http://myshop/static/…`
   (the installed tree IS the vhost's DocumentRoot, so the ref's `/myshop`
   site prefix strips one segment; the vhost probe is default-install only).
3. media bytes — **ok**: `c=media&id=1` on `test-myshop` → `Status: 200` +
   `Content-Type: image/png`; the body (split off the exact 40-byte header —
   the Binary wire is `Status/Content-Type/blank`, so header lines are parsed
   as text and the length computed, binary-safe) is **142813 B**, sha256
   `72f9c5aa…939d5` == the **stored** `sha256`/`byte_size` of the census row
   `media/altura/product-00.png` (the pin is independent of the in-app
   generator).
4. live writes (throwaway `MYSHOP_SESSIONS_DIR=/tmp/myshop-smoke-sessions`) —
   **ok**:
   - 4a office theme-save: `do_select&s=kinema theme=hedgerow` → classic 302
     back to `?m=office&c=themes&s=kinema` + `Set-Cookie: mshop=…`; the
     `theme_settings` row now `hedgerow`; the storefront `s=kinema` re-renders
     `data-theme="hedgerow"` cross-surface; the followed page carries the
     "Theme set to Hedgerow" flash; the census pin is restored (kinema→kinema,
     re-verified in the DB + the storefront render).
   - 4b storefront do_place: classic GET `do_add&id=1&s=altura` seeded the
     cart (302 + `mshop` cookie), then POST `do_place&s=altura`
     `name=Smoke Buyer&email=smoke@example.com` → 302
     `?m=shop&c=order&num=ST-E86DCCAD86FF&s=altura` + the cleared-cart
     write-back; the `orders` row (`pending/unpaid/pending`, name + email),
     the `order_items` row (`Table Lamp`, qty 1, 15000/15000 minor) and the
     `checkout_sessions` row (`manual/created`) all verified against the DB;
     the followed order page is 200 and carries the number + the
     payment-pending banner. (Each smoke run adds one order to `test-myshop`;
     the spawn pins are targeted reads, and a `cargo test` re-seed resets it.)
5. mem-guard trip — **ok**: `MYSHOP_MEM_LIMIT=1` → exit **101**, first stderr
   line exactly `[CRITICAL] Memory limit of 1 bytes exceeded!`, a symbolized
   `myshop::` frame present (stricter than the model's `grep -qxF`: the
   first-line equality is asserted).

**Installed paths** (in place for ticket 15): `/opt/www/myshop/myshop.cgi`
(17 494 952 B, static unstripped ELF), `/opt/www/myshop/static/` (rsynced, the
ticket-04 `placeholder.txt` swept), `/opt/www/myshop/sessions/` (empty).
Apache serves the app at `http://myshop/` (vhost `DirectoryIndex myshop.cgi`)
— verified 200; with the empty production `myshop` schema it renders the
graceful-degrade home (`data-theme="default"`, placeholder store label),
never a 500. Gates green after the run: fmt / clippy / `cargo test
--workspace` (which leaves `test-myshop` census-seeded again).
