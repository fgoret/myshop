# Product media — wayfinding map

## Destination

Products get real pictures: the store owner uploads PNG pictures in the office
(create + edit, replace-only); the app saves them as files under the media root
(`MYSHOP_MEDIA_DIR`, default `$HOME/myshop/media`) and shows them on every product
surface; a product without its own picture keeps the deterministic generated
placeholder. Settled in the 2026-12-07 grilling session — the spec
(`.scratch/product-media/spec.md`) is authoritative and `/implement` does not
re-litigate it. Follow-on to `myshop-port` (its spec §5 `storefront_media` / §3.2
office); the disk-vs-blob decision is recorded in
`docs/adr/0004-product-pictures-are-files-on-disk.md`. One ticket at a time.

## Notes

- **Code location**: resize helper → `crates/common/src/misc/image_utils.rs`; media
  root → `crates/app/src/framework/request.rs` (+ the join helper); upload →
  `crates/app/src/office/{office_controller,products,views}.rs`; route →
  `crates/app/src/shop/shop_controller.rs` (`media_route`); the generator →
  `crates/core/src/models/shop/product_image.rs` (unchanged — the fallback); spawn
  pins → `crates/app/tests/cgi_harness.rs`.
- **Conventions**: spider7 true-CGI (one process per request); maud forms; EN/TH chrome
  via `t(lang,en,th)`; the multipart machinery is already ported (`AppRequest.files`,
  `Part`); gates = `cargo fmt --all -- --check` +
  `cargo clippy --all-targets -- -D warnings` + `cargo test --workspace`.
- **Ticket numbers** start at 01 in this effort.

## Decisions so far

<!-- the 2026-12-07 grill settled the whole design; one line per ticket carrying its
     settled decisions (Q-numbers = the grill session's questions) -->

- [01 — Crop-to-fill 640×480 resize helper](issues/01-crop-to-fill-helper.md): uploads
  normalize to the placeholder's exact box — center-crop-to-fill, exact 640×480 PNG out
  (Q3b). Shipped as `image_utils::resize_to_fill` (decode → `crop_imm` centre crop →
  `resize_exact` with the `Triangle` filter → PNG; `DbException` errors; no format gate
  or size cap — ticket 03 owns those); unit pins for the exact box (landscape /
  portrait / exact-4:3), the centre crop, and determinism; gates green.
- [02 — Media root resolution](issues/02-media-root.md): `MYSHOP_MEDIA_DIR` →
  `$HOME/myshop/media` → unresolvable; a picture's path = `<root>/<slug>/<file>` taken
  from the row's `storage_key`; a malformed key degrades to the generated placeholder
  (Q2, Q7a).
- [03 — Office picture upload](issues/03-office-upload.md): create + edit, replace-only;
  PNG-only by content detection, ≤ 10 MB; file first, then the pins transaction (a
  rollback unlinks the file); any product, census-seeded included (Q4, Q5, Q8).
- [04 — Disk-first media route](issues/04-media-route.md): file present → disk bytes;
  absent / unresolvable / malformed → the generated placeholder as today; product
  deletion keeps the file; census + deploy smoke untouched (Q1a, Q6, Q9).