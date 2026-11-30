# Coding standards

The reviewer (`/code-review` Standards axis) checks a diff against these, on top of
the Fowler smell baseline the skill carries. This repo is a **faithful port** of
spider7's Rust framework conventions (the source tree is at
`/home/fg/dev/spider7`, read-only), so the porting standards are the main body.
The authoritative spec is `.scratch/myshop-port/spec.md` — this file is the
terse review checklist.

## Porting standards

A port diff must stay a faithful mirror of the spider7 source:

- **The source is truth** — copied behaviour, quirks and magic strings pinned in
  tests; no added/dropped side effects. The `common` crate is copied wholesale
  (no re-prefixing); the `core`/`app`/`mock` crates are copy + re-prefix.
- **Re-prefix only, never redesign** — the fixed mapping: `SPIDER7_*` →
  `MYSHOP_*` env vars; `spd7` → `mshop` / `spd7_lang` → `mshop_lang` cookies;
  `/spider7/static/` → `/myshop/static/` asset paths; `Spider7` → `MyShop`
  brand; `spider7.cgi` → `myshop.cgi`; `bank-table*` CSS markers →
  `myshop-table*`; sessions dir `/opt/www/spider4/sessions` →
  `/opt/www/myshop/sessions`. A copied identifier that survives un-prefixed
  outside `common` is a finding.
- **Doc discipline** — every ported file carries a provenance line naming the
  source path (`Copied from spider7's …`, `Mirrors the source …`); every item
  whose name or behaviour drifts from the source (a rename, a moved const, a
  trimmed test pin) carries a `Mirrors the source <ident>` doc plus the reason
  for the drift.
- **No scope creep** — nothing beyond the spec (`.scratch/myshop-port/spec.md`)
  and the ticket's stated deliverables; a dropped source module or helper must
  be named with its consuming ticket (the dead-code `#[allow]`s carry those
  comments).
- **Gates are the contract** — `cargo build`, `cargo fmt --all -- --check`,
  `cargo clippy --all-targets -- -D warnings`, and `cargo test --workspace`
  must be green; spawn-harness tests pin the wire (`Status:`/`Location:`/
  `Set-Cookie:`/stats trailer) exactly as spider7's do.

## Repo-wide

- **Guardrail** — run the full gate set (`fmt --check` + `clippy -D warnings`
  + `test --workspace`) before committing a ticket's work.
- **Commit cadence for a ticket** — `feat(…)` (the change) → `test(…)` (its
  integration/spawn pins) → `docs(…)` (the ticket close + map entry).
