//! The generated MyShop mark (myshop-port ticket 08, spec §4.7: "a basic
//! generated PNG mark — favicon + og image").
//!
//! A deterministic parametric draw — a white shopping-bag silhouette
//! (body + handle) on a rounded-square tile in the house `--brand`
//! teal (`#0d9488`, the `:root`/`default` theme's brand token). Run
//! `cargo run --example gen_logo -p app` to regenerate the two committed
//! files: `static/logo/myshop-64.png` (favicon) and
//! `static/logo/myshop-512.png` (og image). The `static_tree` test pins
//! the magic + IHDR dimensions.

use image::{ImageBuffer, ImageFormat, Rgb};

/// The house brand tile colour (`#0d9488`, myshop.css `:root` `--brand`).
const TILE: [u8; 3] = [0x0d, 0x94, 0x88];

/// True when `(x, y)` is inside a rounded rectangle
/// `[x0, x1] × [y0, y1]` with corner radius `r` — the parametric shape
/// test behind every fill in this draw (the standard corner-circle
/// distance test: the signed inset from each capped edge must stay
/// within `r` in the corner cells, else the point is inside).
fn in_rounded_rect(x: f64, y: f64, x0: f64, x1: f64, y0: f64, y1: f64, r: f64) -> bool {
    if !(x0..=x1).contains(&x) || !(y0..=y1).contains(&y) {
        return false;
    }
    let dx = if x < x0 + r {
        x0 + r - x
    } else if x > x1 - r {
        x - (x1 - r)
    } else {
        0.0
    };
    let dy = if y < y0 + r {
        y0 + r - y
    } else if y > y1 - r {
        y - (y1 - r)
    } else {
        0.0
    };
    dx * dx + dy * dy <= r * r
}

/// The bag handle: the top half of a ring (centre `cx`, `cy`; radius
/// `rad`, band half-width `w`) — the arc above the bag body.
fn in_handle(x: f64, y: f64, cx: f64, cy: f64, rad: f64, w: f64) -> bool {
    if y > cy {
        return false;
    }
    let d = (x - cx).hypot(y - cy);
    d <= rad + w && d >= rad - w
}

/// Draw the mark at `size` pixels (opaque Rgb8 — the corners outside the
/// rounded tile carry the tile colour, so no alpha is needed).
fn draw(size: u32) -> ImageBuffer<Rgb<u8>, Vec<u8>> {
    ImageBuffer::from_fn(size, size, |x, y| {
        let s = size as f64;
        let px = (x as f64 + 0.5) / s;
        let py = (y as f64 + 0.5) / s;
        // Tile: rounded square at 0.20·S corner radius.
        let tile = in_rounded_rect(px, py, 0.0, 1.0, 0.0, 1.0, 0.20);
        // Bag body: rounded rect, 25%–75% wide, 0.38–0.80 tall,
        // 0.055·S corners.
        let body = in_rounded_rect(px, py, 0.25, 0.75, 0.38, 0.80, 0.055);
        // Handle: ring centred on the body's top edge (0.5, 0.38),
        // radius 0.125·S, band half-width 0.045·S, top half only.
        let handle = in_handle(px, py, 0.5, 0.38, 0.125, 0.045);
        let rgb = if body || handle {
            [255, 255, 255]
        } else if tile {
            [TILE[0], TILE[1], TILE[2]]
        } else {
            [0, 0, 0]
        };
        Rgb(rgb)
    })
}

fn main() {
    let out_dir = concat!(env!("CARGO_MANIFEST_DIR"), "/static/logo");
    std::fs::create_dir_all(out_dir).expect("create static/logo");
    for (name, size) in [("myshop-64.png", 64u32), ("myshop-512.png", 512u32)] {
        let path = format!("{out_dir}/{name}");
        let mut out = std::io::Cursor::new(Vec::new());
        draw(size)
            .write_to(&mut out, ImageFormat::Png)
            .unwrap_or_else(|e| panic!("encode {path}: {e}"));
        let bytes = out.into_inner();
        std::fs::write(&path, &bytes).unwrap_or_else(|e| panic!("write {path}: {e}"));
        println!("wrote {path} ({} bytes)", bytes.len());
    }
}
