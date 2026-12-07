# 03 — Office picture upload: create + edit

Type: task
Status: ready-for-agent
Blocked by: 01, 02

## Question

Settled in the 2026-12-07 grilling session (spec §2.3, §3,
`.scratch/product-media/spec.md`); this ticket is authoritative — `/implement` does not
re-litigate it.

Give the office product forms a picture upload — create and edit, replace-only (no
revert control, Q8) — saving a validated PNG picture as a file under the media root and
keeping the `storefront_media` row's pins authoritative.

**Form** (`crates/app/src/office/views.rs` — `product_form` / `product_form_region`):

- `enctype="multipart/form-data"` + `<input type="file" name="picture"
  accept="image/png">` on both the create and the edit forms.
- The edit form shows the product's current picture (the existing `office_media_href`
  thumbnail) beside the replace input.
- Validation errors join the form's existing error list (EN/TH via `t()`).

**Controller** (`office_controller.rs` — `save_product`; `products.rs` — `create` /
`update`):

- Read the picture part from `ctx.req.files` (`Part::content()` bytes,
  `Part::file_name()`); an **empty part** (submitted without choosing a file) means "no
  picture" — create → the placeholder as today; edit → the media row stands untouched.
- Validation, each a form error (nothing is written on failure):
  - **PNG only, by content detection** — `ContentType::detect(bytes) ==
    ContentType::Png` (magic bytes; not the filename, not the part's declared type).
  - **≤ 10 MB** (a new constant, e.g. `MAX_PICTURE_BYTES`).
  - Decodable / resizable (ticket 01's helper error → form error).
  - Media root resolvable (`AppRequest::media_root`; `None` → form error).
- Write order (pins and disk never disagree): resize via ticket 01's helper →
  `create_dir_all(<root>/<slug>)` → write `<root>/<slug>/<file from storage_key>` → DB
  transaction; a failed transaction **unlinks** the written file.
- Media row pins on upload: `sha256` / `byte_size` of the stored file's bytes,
  `width`=640, `height`=480, `mime_type`=`image/png`, `original_name` = the client's
  file name; `alt_text` stays the product name; `storage_key` unchanged (census rows
  keep `product-NN.png`, office rows keep `office-<id>.png`).
- Create: the placeholder row `products::create` writes today becomes an uploaded-bytes
  row when a picture is present (the same row shape, the uploaded pins). Edit: the
  existing row's pins update + the file is overwritten (the product's previous picture
  file is replaced).
- Any product can receive a picture, census-seeded ones included.

**Harness** (`crates/app/tests/cgi_harness.rs`): `spawn_cgi_post` hardcodes
`CONTENT_TYPE=application/x-www-form-urlencoded` — add a raw-bytes multipart spawn
variant (`CONTENT_TYPE: multipart/form-data; boundary=…`, a binary body). Every upload
act pins `MYSHOP_MEDIA_DIR` to a throwaway temp dir (hermetic).

**Pins (cgi_harness acts)**:

- Upload-at-create: the product appears with its picture — the file on disk at
  `<tmp>/<slug>/<office key's file>`, the row's pins = the stored bytes
  (sha256/byte_size/dimensions), `original_name` = the client's file name.
- Upload-at-edit: the file is overwritten + the pins updated; a save **without** a file
  part leaves row and file untouched.
- Rejections: JPEG bytes (a valid image, wrong format) → form error, nothing written;
  >10 MB → form error, nothing written; the no-media-root arm → form error (resolution
  is unit-pinned in 02; here pin the controller's error arm with `MYSHOP_MEDIA_DIR`
  pointed at a non-creatable path).
- Empty file part → the placeholder / untouched (no file written).

**Out of scope**: the revert-to-placeholder control; JPEG acceptance; the route's
serving leg (ticket 04); deploy/e2e changes.

## Answer

(to be filled by `/implement`)

## Comments