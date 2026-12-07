# 02 — Media root resolution (MYSHOP_MEDIA_DIR / $HOME default)

Type: task
Status: ready-for-agent

## Question

Settled in the 2026-12-07 grilling session (spec §2.1–§2.2,
`.scratch/product-media/spec.md`); this ticket is authoritative — `/implement` does not
re-litigate it.

Give the app a resolvable **media root** — the directory holding one subdirectory per
store slug with the product picture files — following the `MYSHOP_SESSIONS_DIR`
precedent:

- Resolution: the `MYSHOP_MEDIA_DIR` env override; else `$HOME/myshop/media` from the
  `HOME` env; else **unresolvable** (`None`). No second hardcoded fallback, no crash.
- Seam: `crates/app/src/framework/request.rs` — a new
  `pub const MEDIA_DIR_ENV: &str = "MYSHOP_MEDIA_DIR"` beside `SESSIONS_DIR_ENV`;
  `AppRequest` gains a `media_root: Option<String>` field resolved in `from_env` (the
  `sessions_dir` pattern).
- Join helper (same module or a small sibling):
  `media_file_path(root: &str, storage_key: &str) -> Option<PathBuf>` — parses the
  `storage_key` as `media/<slug>/<file>` (the leading `media/` segment + exactly two
  remaining non-empty segments, no separators inside them) and returns
  `<root>/<slug>/<file>`. A malformed key → `None` (callers degrade to the generated
  placeholder).
- The picture directory itself is **not** created here; the upload path (ticket 03)
  `create_dir_all`s on first write.

Pins (unit tests):

- Resolution: env set → the env value; env unset + `HOME` set → `$HOME/myshop/media`;
  both unset → `None`. (Drive `from_env` with a controlled iterator — no real-env
  mutation.)
- Join: well-formed keys (`media/altura/product-05.png`, `media/altura/office-234.png`)
  → `<root>/altura/<file>`; malformed (`product-05.png`, `media/altura/sub/x.png`,
  `media//x.png`, empty) → `None`.

**Out of scope**: the consumers (tickets 03/04 wire the office + the route), directory
creation, file I/O.

## Answer

(to be filled by `/implement`)

## Comments