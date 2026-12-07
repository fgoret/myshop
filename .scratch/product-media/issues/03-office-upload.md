# 03 — Office picture upload: create + edit

Type: task
Status: resolved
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

Implemented across the office seam + the harness (commits `a2b3bc7` feat,
`b1ad211` test; merged with ticket 04's route at `56d0098`, gates green on the
merged tree).

**Form** (`crates/app/src/office/views.rs` — `product_form_region`): the create
+ the edit forms are now `enctype="multipart/form-data"` and carry a
`<input type="file" name="picture" accept="image/png">` in a `Picture` field
(EN/TH via `t()`). The edit arm shows the product's current picture — the
existing `office_media_href` thumbnail (`img.office-product-thumb`, 48×36) —
beside the replace input; the create arm carries none. Replace-only, no revert
control (Q8). The thumbnail's source is a new `ProductValues::media_id`
(`Option<i32>`, not a form field — a render-context value) that
`ProductValues::of` resolves from the product's `storefront-media:` reference;
the failure re-render resolves it too so the thumbnail survives a failed save.

**Controller** (`crates/app/src/office/office_controller.rs` — `save_product` +
a new `picture_upload`): reads the `picture` part from `ctx.req.files`. An
absent part **or an empty file part** (the browser's no-file shape) is "no
picture" → `Ok(None)` (create keeps the placeholder; the edit's media row stands
untouched). Each failure is a form error joining the existing error list, and
**nothing is written** on failure:
- **PNG only by content detection** — `ContentType::detect(bytes) == Png` (magic
  bytes; not the file name, not the part's declared type).
- **≤ `MAX_PICTURE_BYTES`** (10 MB, a new constant).
- Decodable / resizable — ticket 01's `resize_to_fill` to the exact 640×480
  (its decode error → a form error).
- Media root resolvable — `AppRequest::media_root` (`None` → form error).

Upload validation runs only when the fields pass. On success the validated +
normalized `products::PictureUpload` (`bytes` = the 640×480 PNG re-encode,
`original_name` = the client's file name, `media_root`) is passed to
`create` / `update`.

**Write order** (`crates/app/src/office/products.rs`): resize → file write → DB
transaction; the pins and the disk never disagree.
- **Create**: the product id is fresh, so the storage key — and the file's path —
  is only known inside the transaction; the resized bytes land at
  `<root>/<slug>/<office key's file>` (`create_dir_all` the slug dir on first
  write), tracked as `written: Option<PathBuf>`; a failed transaction **unlinks**
  the written file. The placeholder media row becomes the uploaded-bytes row (the
  same row shape): `sha256` / `byte_size` = the stored file's bytes,
  `width`=640, `height`=480, `mime_type`=`image/png`, `original_name` = the
  client's file name; `alt_text` stays the product name; `storage_key` unchanged.
- **Edit**: `upload_picture_path` resolves the product's media reference →
  `storage_key` → the file path under the media root; the controller writes the
  file **before** the transaction and `update` refreshes the existing row's pins
  to the stored bytes (the `storage_key` unchanged — the previous picture file is
  overwritten in place). A failed write or transaction **unlinks** the written
  file; an upload without a resolvable media row is a write error (the caller
  unlinks).
- Any product can receive a picture, census-seeded ones included.

**`request.rs`**: the three `#[allow(dead_code)]` markers ticket 02 left
(`media_root`, `files`, `media_file_path`) are removed — the office upload is
their consumer (the doc comments name ticket 03; ticket 04's `c=media` route —
merged alongside — consumes the media root + join helper too).

**Harness** (`crates/app/tests/cgi_harness.rs`): a raw-bytes multipart spawn
variant `spawn_cgi_multipart` (`CONTENT_TYPE: multipart/form-data;
boundary=…`, a binary body — the file part's bytes need not be UTF-8) beside
`multipart_text` / `multipart_file` / `multipart_body` builders. Every upload
act pins `MYSHOP_MEDIA_DIR` to a throwaway temp dir (`media_root_dir`) —
hermetic. Test inputs: `solid_picture_png` (a 100×100 solid PNG) and
`picture_jpeg` (a valid JPEG — the wrong-format pin).

**Pins** — five spawn acts, all hermetic:
- *Upload-at-create*: the product appears with its picture — the file on disk at
  `<tmp>/<slug>/<office key's file>` (the exact 640×480 PNG box), the row's pins
  = the stored bytes (`sha256` / `byte_size` / dimensions), `original_name` = the
  client's file name, `alt_text` the product name.
- *Upload-at-edit*: the file is overwritten + the pins updated (`storage_key`
  unchanged); a save **without** a file part leaves the row + the file untouched.
- *Rejections*: a valid JPEG (the wrong format — content detection, not the file
  name, is the gate) → form error, nothing written; a >10 MB payload (the PNG
  magic passes detection; the size cap rejects) → form error, nothing written;
  the no-media-root arm (no `MYSHOP_MEDIA_DIR`, no `HOME`) → form error; a
  non-creatable media root (`create_dir_all` fails under a regular file) → the
  generic write-failure arm. Each flashes its error and writes nothing (no rows,
  no file).
- *Empty file part* → the placeholder / untouched (no file written).
- *The form*: the create + the edit forms carry the enctype + the file input; the
  edit form shows the current thumbnail, the create form carries none.

**Gates** — all green on the merged tree: `cargo fmt --all -- --check`;
`cargo clippy --all-targets -- -D warnings`; `cargo test --workspace` (the
harness at 59 pins — ticket 03's five + ticket 04's three media-route acts +
the prior suite).

## Comments

- 2026-12-07 — Implemented + resolved. The office product forms (create + edit,
  replace-only) carry a multipart `picture` file input; the controller validates
  PNG-only by content detection, ≤ 10 MB, decodable / resizable, media root
  resolvable, and nothing is written on failure. Write order is resize → file
  write → DB transaction with the pins authoritative (a failed transaction
  unlinks the file). The media row's `sha256` / `byte_size` / dimensions /
  `original_name` pins update on upload; `alt_text` stays the product name and
  `storage_key` is unchanged. The harness gains a raw-bytes multipart spawn
  variant + five hermetic upload pins (every act pins `MYSHOP_MEDIA_DIR` to a
  throwaway dir). Ticket 02's three `#[allow(dead_code)]` markers are removed
  (the office upload is their consumer). Merged with ticket 04's disk-first
  route; gates green on the merged tree.