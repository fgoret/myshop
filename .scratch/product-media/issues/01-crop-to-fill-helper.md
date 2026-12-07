# 01 — Crop-to-fill 640×480 resize helper

Type: task
Status: ready-for-agent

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

(to be filled by `/implement`)

## Comments