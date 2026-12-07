# 01 — Crop-to-fill 640×480 resize helper

Type: task
Status: resolved

## Question

Settled in the 2026-12-07 grilling session (spec §2.3,
`.scratch/product-media/spec.md`); this ticket is authoritative — `/implement` does not
re-litigate it.

Add the picture resize helper to `crates/common/src/misc/image_utils.rs`, beside the
ported `resize_raw_image`: decode an image byte slice, **center-crop-to-fill** the
target aspect, resize to the **exact** target dimensions, and re-encode as **PNG** (the
office stores uploaded pictures as PNG; uploads normalize to the generated placeholder's
exact 640×480 box — settled decision Q3b).

Contract:

- New `pub fn`, e.g. `resize_to_fill(original_image: &[u8], width: u32, height: u32)
  -> Result<Vec<u8>, DbException>` (the name is the implementer's choice).
- Behavior: decode (`image::load_from_memory`); center-crop to the target aspect
  (`image::imageops::crop_imm`); resize to the exact WxH (`image::imageops::resize`,
  the `Triangle` filter — the module's `resize_buffered_image` convention); PNG-encode.
- The helper does **not** gate formats — the PNG-only content gate and the 10 MB cap are
  ticket 03's upload validation. Non-image input propagates the decode error.
- Errors are `DbException`, like the rest of the module.

Pins (unit tests in the module):

- Exact output dimensions for a landscape, a portrait, and an exact-4:3 input (all →
  640×480, decodable PNG).
- Center-crop: a distinctive input keeps its center content; the cropped edges are gone
  (a sampled-pixel assertion is enough).
- Determinism: the same input bytes yield the same output bytes.

**Out of scope**: the format gate, the size cap, file I/O, callers (tickets 03/04 wire
them).

Gates green: `cargo fmt --all -- --check`,
`cargo clippy --all-targets -- -D warnings`, `cargo test --workspace`.

## Answer

**Helper** — `crates/common/src/misc/image_utils.rs`, beside `resize_raw_image`:

- `pub fn resize_to_fill(original_image: &[u8], width: u32, height: u32)
  -> Result<Vec<u8>, DbException>` — decode (`image::load_from_memory`) →
  center-crop-to-fill the target aspect → resize to the exact `width`×`height` →
  re-encode as **PNG**. A private `crop_to_fill` carries the crop + resize step.
- The crop picks the largest centered rectangle of the target aspect with exact
  integer math (cross-multiplied aspect comparison; `image::imageops::crop_imm`
  centered via `(dim − crop_dim) / 2`); the resize is `resize_exact` with the
  module's `Triangle` filter (the `resize_buffered_image` convention).
- Errors are `DbException` carrying the crate's decode/encode error text, like the
  rest of the module. No format gate and no size cap — those are ticket 03's upload
  validation; non-image input propagates the decode error.
- The module header now notes `resize_to_fill` is the one addition sitting outside
  the module's 1:1 spider6 mirror (the source has no crop-to-fill counterpart).

**Pins** — unit tests in the module:

- Exact output dimensions for a landscape (800×400), a portrait (400×800), and an
  exact-4:3 (1280×960) input — all land on 640×480, decodable, PNG.
- Center-crop: a distinctive 800×400 input (green base, red/blue blocks hugging the
  left/right edges, a yellow square dead centre) keeps the yellow at the output's
  centre and the side edges sample the green base — the cropped edge blocks are gone.
- Determinism: the same input bytes yield identical output bytes.
- Non-image input (`b"this is not an image"`) → `DbException` (the decode error
  propagates).

**Gates** — all green: `cargo fmt --all -- --check`;
`cargo clippy --all-targets -- -D warnings`; `cargo test --workspace`.

## Comments

- 2026-12-07 — Implemented + resolved. `resize_to_fill` decodes, center-crop-fills to
  the target aspect, resizes to the exact box with the `Triangle` filter, and re-encodes
  as PNG; errors are `DbException`. The format gate and size cap stay out of the helper
  (ticket 03). Unit pins for the exact 640×480 box (landscape / portrait / exact-4:3),
  the center-crop keeping centre content, and determinism; gates green.
  Note: the live-MySQL census tests are sensitive to a concurrent `cargo test --workspace`
  on the shared MySQL server — they failed while a parallel run was active and failed
  identically on the base commit, but are green on a quiet machine.