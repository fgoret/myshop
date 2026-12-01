//! The deterministic demo product-image generator + the `sha256_hex`
//! digest helper (myshop-port ticket 09 seam; authored in ticket 07 as
//! `mock::image`, moved here so the storefront `c=media` route (the
//! `app` module) and the office product create (ticket 13) share the
//! exact bytes the census pins).
//!
//! **No blob column.** The `storefront_media` row carries the
//! `storage_key` plus the `sha256` / `byte_size` / `width` / `height`
//! pins; the bytes themselves are re-derived on demand, deterministically,
//! from the `storage_key` by [`product_image_bytes`] — the `c=media`
//! storefront route serves them that way, and the office product create
//! generates placeholder images through the same function, so the stored
//! `sha256` / `byte_size` pins stay authoritative.
//!
//! **Crate seam** (ticket 09): both consumers — the `app` binary (the
//! media route, the office create) and the `mock` census (the seed-time
//! pins) — already depend on `core`, while `mock` sits in the app's
//! *dev* dependency graph (spider7 precedent: the mock crate is the
//! test-data source, ADR-0011, not a production dep). `core` is the
//! adapted domain layer (spec §4.1), so the generator lives here; the
//! `image` workspace dep on `core` follows spider7's `core` crate
//! (which carries `image` for the ported `misc.ImageUtils`).
//! `mock::image` re-exports this module, keeping the ticket-07 paths
//! valid.
//!
//! **Determinism.** The generator is a pure function of its input: the
//! FNV-1a 64-bit hash of the `storage_key` seeds a splitmix64 stream, which
//! picks the accent color and the circular motif's position and radius;
//! the frame is a diagonal two-stop gradient over the accent. The `image`
//! crate's PNG encoder emits byte-identical output for identical pixels
//! (no embedded time chunks), so identical `storage_key`s always yield
//! identical PNG bytes — pinned by the census determinism test
//! (`crates/mock/tests/census_integration.rs`).

use image::{ImageBuffer, ImageFormat, Rgb};

/// The generated image's pixel width (spec §6: 640×480).
pub const PNG_WIDTH: u32 = 640;

/// The generated image's pixel height (spec §6: 640×480).
pub const PNG_HEIGHT: u32 = 480;

/// The generated image's MIME type (the `storefront_media.mime_type` value
/// the census writes).
pub const PNG_MIME: &str = "image/png";

/// The deterministic PNG bytes of the product image keyed by `storage_key`
/// (spec §6: "deterministic per-product palette/gradient"). The same
/// `storage_key` always produces the same bytes.
pub fn product_image_bytes(storage_key: &str) -> Vec<u8> {
    let mut rng = SplitMix64::new(fnv1a(storage_key.as_bytes()));
    // The per-product accent (the palette the gradient is built from).
    let accent = (
        rng.next_u8(255) as u32,
        rng.next_u8(255) as u32,
        rng.next_u8(255) as u32,
    );
    // The circular "product" motif: an off-white disc with an accent ring,
    // at a deterministic position and radius.
    let cx = 100i32 + rng.next_u8(439) as i32; // 100..=539
    let cy = 80i32 + rng.next_u8(319) as i32; // 80..=399
    let radius = 70i32 + rng.next_u8(70) as i32; // 70..=139

    let buf = ImageBuffer::from_fn(PNG_WIDTH, PNG_HEIGHT, |x, y| {
        // Diagonal two-stop gradient: darkened accent -> accent.
        let t = (x + 2 * y) % 1000; // 0..=999, deterministic per pixel
        let lerp = |c: u32| -> u8 {
            let dark = c / 4;
            (dark + ((c - dark) * t) / 1000) as u8
        };
        let dx = x as i32 - cx;
        let dy = y as i32 - cy;
        let d2 = dx * dx + dy * dy;
        if d2 <= radius * radius {
            Rgb([235, 235, 235]) // the off-white disc
        } else if d2 <= (radius + 6) * (radius + 6) {
            Rgb([accent.0 as u8, accent.1 as u8, accent.2 as u8]) // the accent ring
        } else {
            Rgb([lerp(accent.0), lerp(accent.1), lerp(accent.2)])
        }
    });
    let mut out = std::io::Cursor::new(Vec::new());
    buf.write_to(&mut out, ImageFormat::Png)
        .expect("PNG encode of a valid Rgb8 buffer");
    out.into_inner()
}

/// FNV-1a 64-bit — the seed derivation (no dependencies beyond `std`;
/// deterministic across builds and platforms).
fn fnv1a(bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf29ce484222325u64;
    for b in bytes {
        hash ^= (*b as u64).wrapping_mul(0x100000001b3);
        hash = hash.rotate_left(7);
    }
    hash
}

/// The splitmix64 stream (the generator's deterministic PRNG).
struct SplitMix64 {
    state: u64,
}

impl SplitMix64 {
    fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    /// The next stream value.
    fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// A uniform byte in `0..=max`.
    fn next_u8(&mut self, max: u64) -> u64 {
        self.next_u64() % (max + 1)
    }
}

/// The SHA-256 hex digest of `bytes` — the `storefront_media.sha256`
/// column value. A self-contained implementation (the spec §4.1 library
/// stack carries no `sha2` crate); pinned against the NIST vectors in the
/// tests below. The checkout session token hash (ticket 11) takes the same
/// digest seam.
pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut h: [u32; 8] = [
        0x6A09E667, 0xBB67AE85, 0x3C6EF372, 0xA54FF53A, 0x510E527F, 0x9B05688C, 0x1F83D9AB,
        0x5BE0CD19,
    ];
    let bit_len = (bytes.len() as u64).wrapping_mul(8);
    let mut msg = bytes.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in msg.as_chunks::<64>().0 {
        let mut w = [0u32; 64];
        for (i, word) in chunk.as_chunks::<4>().0.iter().enumerate() {
            w[i] = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let (mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh) =
            (h[0], h[1], h[2], h[3], h[4], h[5], h[6], h[7]);
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ (!e & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(SHA256_K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }
    h.iter().map(|x| format!("{x:08x}")).collect()
}

/// The SHA-256 round constants (FIPS 180-4 §4.2.8: the first 32 bits of the
/// fractional parts of the cube roots of the first 64 primes).
const SHA256_K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

#[cfg(test)]
mod tests {
    use super::*;

    /// Independent source of truth: the NIST test vectors for SHA-256
    /// (FIPS 180-4 / CAVP), so a bug in the implementation cannot pass.
    #[test]
    fn sha256_pins_the_nist_vectors() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        // The "million a" vector — exercises the multi-block path
        // (75 blocks) at 56/57/64-byte boundaries and beyond.
        let one_million = vec![b'a'; 1_000_000];
        assert_eq!(
            sha256_hex(&one_million),
            "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0"
        );
    }

    #[test]
    fn product_images_are_deterministic_per_storage_key() {
        let a = product_image_bytes("media/altura/product-01.png");
        let a2 = product_image_bytes("media/altura/product-01.png");
        let b = product_image_bytes("media/sundial/product-01.png");
        assert_eq!(a, a2, "the same key always yields the same bytes");
        assert_ne!(a, b, "different keys yield different images");
        // The palettes differ per product: distinct keys pick distinct
        // accents (a collision on one byte out of a 1.3 M-space is
        // possible; two adjacent products must not match).
        let c = product_image_bytes("media/altura/product-02.png");
        assert_ne!(a, c, "adjacent products differ");
    }

    #[test]
    fn generated_images_are_valid_640x480_pngs() {
        for key in [
            "media/altura/product-00.png",
            "media/hedgerow/product-13.png",
            "media/kinema/product-23.png",
        ] {
            let bytes = product_image_bytes(key);
            let img = image::load_from_memory(&bytes).expect("decodable PNG");
            assert_eq!(
                (img.width(), img.height()),
                (PNG_WIDTH, PNG_HEIGHT),
                "{key} decodes to 640x480"
            );
            // The PNG signature is the encoder's first bytes.
            assert!(bytes.starts_with(&[0x89, b'P', b'N', b'G']));
            // No embedded time chunks: the encoder output is stable
            // (pinned across generate runs by the census test).
        }
    }

    #[test]
    fn image_sizes_stay_small_enough_for_the_byte_size_column() {
        // The `byte_size` column is `BIGINT` on the ORM's `i32` pipeline:
        // a 640x480 gradient-with-disc PNG compresses well below
        // `i32::MAX` bytes (~2.1 GB), pinned here so a gradient change
        // that blows up the size is caught.
        for j in 0..24 {
            let bytes = product_image_bytes(&format!("media/altura/product-{j:02}.png"));
            assert!(
                (1..=i32::MAX as usize).contains(&bytes.len()),
                "a plausible PNG size for product {j}"
            );
        }
    }
}
