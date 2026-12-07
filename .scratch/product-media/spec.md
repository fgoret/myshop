# Product media — specification

**Status**: approved in the grilling session (2026-12-07); the effort's tickets are cut
from this spec and carry it forward.
**Effort**: `product-media` (wayfinder map at `.scratch/product-media/map.md`)
**Decision record**: `docs/adr/0004-product-pictures-are-files-on-disk.md`

## 1. Destination

Products get real pictures. The store owner uploads a PNG picture for a product in the
office (create or edit, replace-only); the app saves it as a file under the media root
and shows it everywhere the product appears. A product without its own picture keeps
showing the deterministic generated placeholder, exactly as today.

## 2. Settled design

### 2.1 Storage layout

- One directory per store slug under the media root: `<media root>/<store-slug>/`.
- A picture file is named after its `storefront_media` row's `storage_key`: the
  `<slug>/<file>` taken out of the key (both existing shapes — the census's
  `media/<slug>/product-NN.png` and the office's `media/<slug>/office-<id>.png` — are
  `media/<slug>/<file>`). The file is `<media root>/<slug>/<file>`.
- A `storage_key` that is not `media/<slug>/<file>`-shaped never resolves to a file;
  it degrades to the generated placeholder.
- The media row stays the address: `products.image` = `storefront-media:<media id>`;
  every surface fetches through `?m=shop&c=media&id=<media id>`.

### 2.2 Media root

- `MYSHOP_MEDIA_DIR` env override; default `$HOME/myshop/media` (resolved from `HOME`).
- When neither resolves: uploads are rejected with a form error; the media route serves
  generated pictures only. No crash, no second hardcoded fallback.
- The slug directory is created on first upload (`create_dir_all`).

### 2.3 Upload

- The office product **create and edit** forms gain a picture field
  (`enctype="multipart/form-data"`, `<input type="file" name="picture">`).
  **Replace-only** — there is no revert-to-placeholder control; reverting is a manual
  file deletion (a possible later ticket).
- Validation, all as form errors on the existing error list (EN/TH via `t()`):
  - **PNG only**, detected by content (magic bytes via `ContentType::detect`), not by
    filename or the part's declared type.
  - **≤ 10 MB** per picture.
  - Decodable as an image (decode/resize failure → form error).
  - Media root resolvable (else form error).
- An empty file part (submitted without choosing a file) means "no picture": create →
  placeholder as today; edit → the existing picture stands untouched.
- On success: **center-crop-to-fill to exactly 640×480** (the placeholder's dimensions),
  re-encoded as PNG.
- Write order: resize → write the file (slug dir created if needed) → DB transaction
  updates the media row's pins (`sha256`, `byte_size`, `width`=640, `height`=480,
  `mime_type`=`image/png`, `original_name` = the client's file name; `alt_text` stays
  the product name). A failed transaction removes the written file — pins and disk
  never disagree.
- Any product can receive a picture, census-seeded ones included (the office lists
  them all). A new upload overwrites the product's previous picture file.

### 2.4 Display

- The `c=media` route becomes **disk-first**: the row's file exists → serve its bytes
  under the row's `mime_type`; absent (or unresolvable root / malformed key) →
  re-derive `product_image_bytes(&storage_key)` exactly as today.
- No view changes: the storefront home/listing/detail/cart and the office list all
  address the route; `<img>` width/height attributes keep coming from the row.
- The row's pins stay authoritative; the route keeps ignoring `deleted_at` (pinned URLs
  keep serving after a product delete).

### 2.5 Delete

- Product deletion keeps the picture file (soft-delete philosophy). Only the row's
  `deleted_at` is set, as today.

### 2.6 Census and deploy

- The census seed writes no files; seeded products show generated placeholders until
  an owner uploads.
- The `deploy-myshop` smoke and the Playwright e2e are unchanged (their generated-bytes
  pins remain valid: no file exists at seed time).

### 2.7 Tests

- Cargo-level only. Unit tests for the resize helper and the media-root resolution;
  `cgi_harness` acts for the upload path and the route behavior. Harness spawns pin
  `MYSHOP_MEDIA_DIR` to a throwaway dir (hermetic against the developer's real `$HOME`).

## 3. Implementation seams

| Concern | Seam |
| --- | --- |
| Crop-to-fill resize | `crates/common/src/misc/image_utils.rs` (new helper beside `resize_raw_image`; the `image` crate is already a dep) |
| Media root resolution | `crates/app/src/framework/request.rs` (`AppRequest` — a `media_root` field resolved in `from_env`, the `sessions_dir` / `MYSHOP_SESSIONS_DIR` pattern) + a small join helper (`media_file_path(root, storage_key) -> Option<PathBuf>`) |
| Upload validation + write | `crates/app/src/office/office_controller.rs` (`save_product` reads `ctx.req.files`), `crates/app/src/office/products.rs` (`create` / `update` pin contract), `crates/app/src/office/views.rs` (`product_form` / `product_form_region`: enctype + file input + the edit-form thumbnail) |
| Disk-first route | `crates/app/src/shop/shop_controller.rs` (`media_route`) |

The multipart machinery already exists: `AppRequest.files: HashMap<String, Part>`
(ported from spider7 bank 17), `Part::{file_name, content, content_type}`.
`spawn_cgi_post` hardcodes `application/x-www-form-urlencoded`; a raw-bytes multipart
spawn variant is needed for the pins.

## 4. Out of scope

- Revert-to-placeholder control on the edit form.
- JPEG (or other format) uploads; per-product galleries / multiple pictures; other
  `slot` values (`logo` / `cover` / `blog`).
- Cache headers on served pictures; image CDN / external storage.
- `deploy-myshop` smoke additions; Playwright e2e acts.
- Backup/migration tooling for the media root (recorded as an ADR consequence).

## 5. Success criteria

- The office create form accepts a PNG upload; the product's picture appears on every
  storefront surface (home, listing, detail, cart) and in the office list, served from
  disk with the row's pins matching.
- The office edit form replaces the picture (the old file overwritten, pins updated);
  saving an edit without a file leaves the picture untouched.
- Non-PNG content and >10 MB uploads are rejected with form errors; nothing is written.
- Products without a picture (including every seeded one) keep showing the generated
  placeholder, byte-identically to today.
- Census tests, the deploy smoke, and the existing pins pass unchanged; gates green:
  `cargo fmt --all -- --check`, `cargo clippy --all-targets -- -D warnings`,
  `cargo test --workspace`.