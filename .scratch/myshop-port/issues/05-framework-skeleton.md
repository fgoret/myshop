# 05 — Framework skeleton: copy the spider7 framework into the myshop workspace

Type: task
Status: open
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
