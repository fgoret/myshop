# 02 — Media root resolution (MYSHOP_MEDIA_DIR / $HOME default)

Type: task
Status: resolved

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

Implemented in `crates/app/src/framework/request.rs` (commit `23de3c6`).

- **Field**: `AppRequest::media_root: Option<String>`, resolved in `from_env`
  following the `sessions_dir` pattern. New `pub const MEDIA_DIR_ENV: &str =
  "MYSHOP_MEDIA_DIR"` beside `SESSIONS_DIR_ENV`.
- **Resolution order**: the `MYSHOP_MEDIA_DIR` env value → else
  `$HOME/myshop/media` built from the `HOME` env → else `None`
  (unresolvable). No second hardcoded fallback, no crash. An empty env value
  reads as absent (the `get` rule), so an empty override falls through to
  `HOME`.
- **Join helper**: `pub fn media_file_path(root: &str, storage_key: &str) ->
  Option<PathBuf>` — a free function in the same module. Parses the key as
  `media/<slug>/<file>` (leading `media/` segment plus exactly two remaining
  non-empty segments) and returns `<root>/<slug>/<file>`; a malformed key
  (wrong prefix, extra or empty segments, empty key) → `None` — callers
  degrade to the generated placeholder.
- No directory creation and no file I/O here — ticket 03 `create_dir_all`s
  the slug dir on first write. Tickets 03/04 call `req.media_root` and
  `media_file_path(root, &row.storage_key)`; both carry
  `#[allow(dead_code)]` naming those consumers until then.

Five unit pins in the module's test block (driven by the controlled env
iterator — no real-env mutation): the three resolution arms (env wins over
`HOME`; `HOME` default; both absent → `None`) and the join pins (the two
well-formed census shapes; `product-05.png`, `media/altura/sub/x.png`,
`media//x.png`, and the empty key → `None`). Gates green: `fmt --check`,
`clippy --all-targets -D warnings`, `test --workspace`.

## Comments