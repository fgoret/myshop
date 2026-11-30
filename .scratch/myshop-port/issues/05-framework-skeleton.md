# 05 — Framework skeleton: copy the spider7 framework into the myshop workspace

Type: task
Status: resolved
Blocked by:

## Question

Stand up the four-crate workspace (ADR-0002, spec §4.1–4.2) with the framework
layer copied from `/home/fg/dev/spider7` (read-only source; copy, never link):

- root `Cargo.toml` (members: `common`, `core`, `app`, `mock`; spider7's workspace
  lints incl. `unsafe_code = "forbid"`; identical `workspace.dependencies`) and
  `.cargo/config.toml` (`build.jobs = 1`, `RUST_TEST_THREADS = 1`)
- `crates/common/` — copied wholesale (database ORM, framework, misc, acctutils)
- `crates/core/` — scaffold: `coreutils` re-keyed for myshop (single-site registry
  for the local box, `MYSHOP_DB_NAME` / `MYSHOP_TEST_DB_NAME` overrides,
  `DbConfig` on the unix socket, user `fg`, empty password) and an empty
  `models/shop` placeholder (filled by ticket 06)
- `crates/app/` — binary `myshop`: copy spider7's `app` framework
  (`request`, `response`, `router`, `page`, `session_bag`, `selector`,
  `dynamic_table`, `i18n`, allocator) re-prefixed (`MYSHOP_*` env, `mshop` /
  `mshop_lang` cookies, sessions dir `/opt/www/myshop/sessions`); a minimal
  `home` module (landing placeholder: wordmark + links into the default store and
  the office, per spec §3.2); `main.rs` dispatching `m=home` with unknown `m` →
  404; drop bank/fo modules and their framework helpers
- `crates/app/static/` — copy spider7's asset tree (htmx min/unmin, Font Awesome,
  Inter + Noto Thai woff2, table-observer.js if the framework references it);
  CSS stays a placeholder until ticket 08
- `crates/mock/` — scaffold with an empty `MockMyshop` (filled by ticket 07)
- `CODING_STANDARDS.md` adapted from spider7's (port discipline, gates, cadence,
  `Mirrors the source <ident>` / provenance conventions)

Done when: `cargo build` green, spawn smoke green (absent `m`/`c`/`a` → 200
landing; `m=bogus` → 404 HTML with the stats trailer), `cargo fmt`/`clippy`/
`test` gates green.

## Answer

Workspace stood up in two commits (`d4a576b` feat + `190598e` test) and
closed in `docs(myshop-port): ticket 05 — coding standards, ticket close,
map entry` (this commit).

**Copied wholesale** (byte-identical to `/home/fg/dev/spider7`, verified by
`diff -rq`): `crates/common/` (ORM + framework + misc + acctutils, its
`tests/database_integration.rs` included — it defaults to the local `test`
schema via `SPIDER7_TEST_DB_NAME`, which exists on this box, so it runs
unmodified), `crates/app/tests/wire.rs` (the spawn-harness wire helpers),
the `crates/app/static/` asset tree (htmx min/unmin, `table-observer.js`,
Font Awesome css + webfonts, Inter woff2 + `inter.css`, Noto Thai woff2 +
`noto-thai.css`), and the framework unit-test bodies that travel with the
copied modules.

**Re-prefixed** (copy + the fixed mapping, each drift provenanced
in-tree): `crates/core/src/coreutils/` re-keyed for the single myshop site
(`myshop_site.rs` new: `MYSHOP_DB_NAME` / `MYSHOP_TEST_DB_NAME` env
overrides ahead of the site name, `test-myshop` test schema;
`db_configuration.rs` + `model_checker.rs` copied, `DbParams` on the local
socket, user `fg`, empty password); `crates/app/src/framework/` —
`request.rs` (`MYSHOP_SESSIONS_DIR`, `/opt/www/myshop/sessions`,
`mshop` / `mshop_lang` cookies, `MYSHOP_SEND_MINIFIED_LIBS`),
`response.rs`, `page.rs`, `i18n.rs`, `selector.rs`, `session_bag.rs`,
`dynamic_table.rs` (`bank-table*` → `myshop-table*` markers, `BARE_CGI`
moved here as `"myshop.cgi"`), `allocator.rs` (`MYSHOP_MEM_LIMIT`);
`static/table-observer.js` and `noto-thai.css`'s comment re-prefix their
markers / base-sheet name; `static/css/myshop.css` is a base-stack
placeholder; `MockMyshop` scaffold (unit struct, `#[derive(Default)]` +
`new()`, the spider7 production-guard opening of `generate`). The re-prefix
map: `SPIDER7_*` → `MYSHOP_*` env; `spd7` → `mshop`, `spd7_lang` →
`mshop_lang`; `/spider7/static/` → `/myshop/static/`; `spider7.cgi` →
`myshop.cgi`; `bank-table*` → `myshop-table*`; sessions dir
`/opt/www/spider4/sessions` → `/opt/www/myshop/sessions`.

**Dropped**: spider7's `flavor` / `access_utilities` /
`external_link` / `redchop_site` / `sales_selector` / `sub_module`
coreutils (single site, no flavors); the `bank` / `fo` app modules and
their framework helpers; the page shell's login/logout nav chrome,
`EYE_TOGGLE_SCRIPT`, and `SIDEBAR_ACCORDION_SCRIPT` (spec §4.5; the
8-option theme select + `THEME_SCRIPT` stay as ticket-08's reshape
surface — the landing renders through the shared shell until then).

**Acceptance, run exactly (all green, final tree):**

- `cargo build` → `Finished` in the dev profile, 0 warnings.
- Spawn smoke (pinned as `crates/app/tests/cgi_harness.rs`, 9 tests):
  absent `m`/`c`/`a` → `Status: 200` landing (wordmark + the
  `?m=shop&c=home` / `?m=office&c=home` links, full-page shell with the
  `/myshop/static/` head, minified-lib toggle both arms);
  `m=bogus` → `Status: 404` HTML with the final-line
  `<!-- stats: mem=… duration=… -->` trailer. Also pinned: `switch_lang`
  cookie + referer/landing bounce, the unknown-home-action 404.
- `cargo fmt --all -- --check` → clean.
- `cargo clippy --all-targets -- -D warnings` → clean.
- `cargo test --workspace` → 668 passed, 0 failed (includes
  `tests/memory_guard.rs`: `MYSHOP_MEM_LIMIT=1` → exit 101, exact
  `[CRITICAL]` line, symbolized `myshop::` frames; and
  `tests/static_tree.rs`: vendored-tree + Inter/Noto pins).
