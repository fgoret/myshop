//! Image manipulation utilities, ported from spider6 `misc.ImageUtils`.
//!
//! The source delegates its read/resize/write work to the JVM's
//! `javax.imageio.ImageIO` (`ImageIO.read` / `resizeBufferedImage` /
//! `ImageIO.write`). The faithful Rust analogue is to delegate to the
//! `image` crate (PNG + JPEG codecs) rather than hand-roll a codec: the
//! source never implements the pixel math itself, it just asks the platform
//! library to do it. This module mirrors the source `object ImageUtils`
//! 1:1 — `FormatName`, `resizeRawImage` / `resizeBufferedImage`,
//! `cropWhitespace`, `showImage`, `emptyImage`, `knownImageFormats`,
//! `imageToBytes` / `imageToPng` / `imageToJpg` / `imageToJpgWithQuality`.
//! One addition sits outside that mirror: `resize_to_fill`, the
//! product-media upload normaliser (product-media spec §2.3) — the source
//! has no crop-to-fill counterpart.
//!
//! `BufferedImage` maps to the crate's `image::DynamicImage` (a heap image of
//! any pixel format); a `java.awt.Color` maps to `image::Rgb<u8>`; a byte
//! array maps to `Vec<u8>`.
//!
//! Provenance: spider6 `common/src/main/scala/misc/ImageUtils.scala`.

use std::io::Cursor;

use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use image::{DynamicImage, ImageFormat, Rgb, RgbImage};

use crate::misc::content_type::ContentType;
use crate::misc::exception::DbException;

/// The source's image format names. Mirrors `enum FormatName`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormatName {
    /// `png`.
    Png,
    /// `jpg`.
    Jpg,
    /// `bmp`.
    Bmp,
    /// `gif`.
    Gif,
}

impl FormatName {
    /// The format name, matching the source's `FormatName.toString`
    /// (e.g. `"png"`). Mirrors the source enum's `toString`.
    pub fn name(&self) -> &'static str {
        match self {
            FormatName::Png => "png",
            FormatName::Jpg => "jpg",
            FormatName::Bmp => "bmp",
            FormatName::Gif => "gif",
        }
    }

    /// The crate codec for this format. Mirrors the source passing
    /// `formatName.toString` to `ImageIO.write`.
    fn to_image_format(self) -> ImageFormat {
        match self {
            FormatName::Png => ImageFormat::Png,
            FormatName::Jpg => ImageFormat::Jpeg,
            FormatName::Bmp => ImageFormat::Bmp,
            FormatName::Gif => ImageFormat::Gif,
        }
    }
}

impl std::fmt::Display for FormatName {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.name())
    }
}

/// Resizes a raw image byte array to ensure its largest dimension does not
/// exceed `max_dimension`. Supports JPEG and PNG formats; if the image is
/// already smaller than or equal to `max_dimension` it is returned unchanged
/// (re-encoded). Mirrors the source `def resizeRawImage`.
///
/// # Errors
/// `"Only jpeg or png images are supported"` when the bytes are not a
/// recognisable JPEG/PNG, and `"Too small desired image size"` when
/// `max_dimension < 10` (the source's two `require`s); decode/encode failures
/// propagate the crate's error text.
pub fn resize_raw_image(original_image: &[u8], max_dimension: i32) -> Result<Vec<u8>, DbException> {
    let ctype = ContentType::detect(original_image).unwrap_or(ContentType::Text);
    if !matches!(ctype, ContentType::Jpeg | ContentType::Png) {
        return Err(DbException::new("Only jpeg or png images are supported"));
    }
    if max_dimension < 10 {
        return Err(DbException::new("Too small desired image size"));
    }
    let img =
        image::load_from_memory(original_image).map_err(|e| DbException::new(e.to_string()))?;
    let scaled = resize_buffered_image(img, max_dimension);
    let out_format = match ctype {
        ContentType::Jpeg => ImageFormat::Jpeg,
        ContentType::Png => ImageFormat::Png,
        // Unreachable: the `require` above keeps only JPEG and PNG. The source
        // would write an "xxx" suffix here, but that is dead.
        _ => return Err(DbException::new("unreachable: non-image content type")),
    };
    let mut buf = Cursor::new(Vec::new());
    scaled
        .write_to(&mut buf, out_format)
        .map_err(|e| DbException::new(e.to_string()))?;
    Ok(buf.into_inner())
}

/// Center-crops an image to fill the target aspect, resizes it to the exact
/// `width`×`height` box, and re-encodes it as PNG. The product-media upload
/// normaliser (product-media spec §2.3, settled decision Q3b): uploaded
/// pictures are stored as PNG files, normalised to the generated
/// placeholder's exact 640×480 box.
///
/// This helper is a product-media addition — the spider6 source has no
/// crop-to-fill counterpart, so it sits outside the module's 1:1 mirror. It
/// does not gate formats or enforce size caps: those live in the upload
/// validation, and non-image input propagates the crate's decode error.
///
/// # Errors
/// Decode/encode failures propagate the crate's error text, like the rest of
/// the module.
pub fn resize_to_fill(
    original_image: &[u8],
    width: u32,
    height: u32,
) -> Result<Vec<u8>, DbException> {
    let img =
        image::load_from_memory(original_image).map_err(|e| DbException::new(e.to_string()))?;
    let filled = crop_to_fill(&img, width, height);
    let mut buf = Cursor::new(Vec::new());
    DynamicImage::ImageRgb8(filled)
        .write_to(&mut buf, ImageFormat::Png)
        .map_err(|e| DbException::new(e.to_string()))?;
    Ok(buf.into_inner())
}

/// The center-crop-to-fill step of [`resize_to_fill`]: the largest centered
/// rectangle of the target aspect that fits inside `img`, cropped with
/// `crop_imm` and resized to the exact `width`×`height` with the module's
/// `Triangle` filter (the `resize_buffered_image` convention).
fn crop_to_fill(img: &DynamicImage, width: u32, height: u32) -> RgbImage {
    let (w, h) = (img.width(), img.height());
    // Compare the aspects by cross multiplication (exact integer math): the
    // source is relatively wider when `w * height > width * h`.
    let (crop_w, crop_h, x, y) = if w as u64 * height as u64 > width as u64 * h as u64 {
        // Source relatively wider: crop the sides, keep the full height.
        let cw = (h as u64 * width as u64 / height as u64) as u32;
        (cw, h, (w - cw) / 2, 0)
    } else {
        // Source relatively taller (or equal): crop the top/bottom, keep the
        // full width.
        let ch = (w as u64 * height as u64 / width as u64) as u32;
        (w, ch, 0, (h - ch) / 2)
    };
    let cropped = image::imageops::crop_imm(img, x, y, crop_w, crop_h).to_image();
    DynamicImage::ImageRgba8(cropped)
        .resize_exact(width, height, FilterType::Triangle)
        .to_rgb8()
}

/// Resizes an image so that its largest dimension does not exceed
/// `max_dimension`, maintaining the aspect ratio. When the image is already
/// within the limit it is returned as-is. Mirrors the source `def
/// resizeBufferedImage` (`img.getScaledInstance` onto a fresh `TYPE_INT_RGB`
/// canvas).
///
/// The source's `Image.SCALE_DEFAULT` ("the fastest available scaling
/// algorithm") has no exact crate counterpart; this port delegates to the
/// crate's `Triangle` filter — a documented Rust-enabling choice, since the
/// source likewise just asks the platform for a fast, un-named algorithm.
pub fn resize_buffered_image(img: DynamicImage, max_dimension: i32) -> DynamicImage {
    let original_width = img.width();
    let original_height = img.height();

    // scale factor of the image: ratio of max(width, height) to max_dimension.
    let scale_factor = original_width.max(original_height) as f64 / max_dimension as f64;

    // Image is already smaller than max_dimension — don't resize it.
    if scale_factor <= 1.0 {
        return img;
    }
    // The source's `(originalWidth / scaleFactor).toInt` /
    // `(originalHeight / scaleFactor).toInt` integer division.
    let final_width = (original_width as f64 / scale_factor) as u32;
    let final_height = (original_height as f64 / scale_factor) as u32;
    // The source scales onto a fresh `TYPE_INT_RGB` (3-channel) canvas.
    let scaled = img.resize_exact(final_width, final_height, FilterType::Triangle);
    DynamicImage::ImageRgb8(scaled.to_rgb8())
}

/// Crops whitespace (white or near-white pixels) from around the edges of an
/// image. Uses a tolerance threshold where any pixel with an RGB component
/// less than 250 is considered content; if the image contains no content the
/// original is returned unchanged. Mirrors the source `def cropWhitespace`.
pub fn crop_whitespace(img: &DynamicImage) -> DynamicImage {
    let width = img.width();
    let height = img.height();
    let rgba = img.to_rgba8();

    let mut min_x = width as i32;
    let mut min_y = height as i32;
    let mut max_x = 0;
    let mut max_y = 0;

    // Scan pixels to find the content bounding box.
    for y in 0..height {
        for x in 0..width {
            let p = rgba.get_pixel(x, y);
            let (r, g, b) = (p[0], p[1], p[2]);
            // If the pixel is not white (with a small tolerance for artifacts).
            if r < 250 || g < 250 || b < 250 {
                let xi = x as i32;
                let yi = y as i32;
                if xi < min_x {
                    min_x = xi;
                }
                if xi > max_x {
                    max_x = xi;
                }
                if yi < min_y {
                    min_y = yi;
                }
                if yi > max_y {
                    max_y = yi;
                }
            }
        }
    }

    // If the image is entirely white, return original to avoid errors.
    if max_x < min_x || max_y < min_y {
        img.clone()
    } else {
        // The source's `img.getSubimage(minX, minY, w, h)` — the sub-rectangle,
        // copied onto a fresh 3-channel buffer (the source's `TYPE_INT_RGB`).
        let rgb = img.to_rgb8();
        let w = (max_x - min_x + 1) as u32;
        let h = (max_y - min_y + 1) as u32;
        let cropped = RgbImage::from_fn(w, h, |x, y| {
            *rgb.get_pixel(x + min_x as u32, y + min_y as u32)
        });
        DynamicImage::ImageRgb8(cropped)
    }
}

/// Displays an image to the user. Mirrors the source `def showImage`, which
/// opens a modal Swing dialog. The headless CLI port has no windowing system,
/// so — as a documented Rust-enabling divergence — it logs the title and the
/// image's dimensions instead of blocking on a dialog.
pub fn show_image(title: &str, image: &DynamicImage) {
    crate::framework::logger::Logger::log(&format!(
        "showImage: \"{title}\" ({}x{})",
        image.width(),
        image.height()
    ));
}

/// Creates a new empty image filled with the specified color. Mirrors the
/// source `def emptyImage` — note the source's quirk that the `size`
/// parameter is declared but the canvas is always `100 × 100`.
pub fn empty_image(_size: i32, color: Rgb<u8>) -> DynamicImage {
    let mut empty = RgbImage::new(100, 100);
    for p in empty.pixels_mut() {
        *p = color;
    }
    DynamicImage::ImageRgb8(empty)
}

/// Returns the supported image format names available in the current
/// environment. Mirrors the source `def knownImageFormats`
/// (`ImageIO.getWriterFormatNames` — the writer codecs enabled in the
/// environment).
///
/// This port enables the `image` crate's `png` + `jpeg` features, so those two
/// are the known writers. Fidelity note: the JVM reports writer names in upper
/// case (`"PNG"`, `"JPEG"`); the crate's `ImageFormat::name()` reports them in
/// lower case (`"png"`, `"jpeg"`).
pub fn known_image_formats() -> Vec<String> {
    vec!["png".to_string(), "jpeg".to_string()]
}

/// Converts an image into a byte array using the specified format. Mirrors
/// the source `def imageToBytes`.
///
/// # Errors
/// `"Unsupported image format: …"` when the codec is not enabled, listing the
/// available formats (the source's thrown `IllegalArgumentException`).
pub fn image_to_bytes(
    image: &DynamicImage,
    format_name: &FormatName,
) -> Result<Vec<u8>, DbException> {
    let mut stream = Cursor::new(Vec::new());
    let written = image.write_to(&mut stream, format_name.to_image_format());
    match written {
        Ok(()) => Ok(stream.into_inner()),
        Err(_) => {
            let known = known_image_formats().join(", ");
            Err(DbException::new(format!(
                "Unsupported image format: {format_name}, known formats: {known}"
            )))
        }
    }
}

/// Converts an image into a PNG formatted byte array. Mirrors the source
/// `def imageToPng`.
pub fn image_to_png(image: &DynamicImage) -> Result<Vec<u8>, DbException> {
    image_to_bytes(image, &FormatName::Png)
}

/// Converts an image into a JPEG formatted byte array using default
/// compression settings. Mirrors the source `def imageToJpg`.
pub fn image_to_jpg(image: &DynamicImage) -> Result<Vec<u8>, DbException> {
    image_to_bytes(image, &FormatName::Jpg)
}

/// Converts an image into a JPEG formatted byte array with a specific
/// compression quality (0.0 lowest … 1.0 highest; the source default is
/// 0.75). Mirrors the source `def imageToJpgWithQuality`.
///
/// # Errors
/// The source's `IllegalArgumentException` on a missing JPEG writer, plus the
/// crate's encode error text.
pub fn image_to_jpg_with_quality(
    image: &DynamicImage,
    quality: f32,
) -> Result<Vec<u8>, DbException> {
    // The source passes a 0.0f–1.0f quality; the crate wants 0–100.
    let q = ((quality * 100.0).clamp(0.0, 100.0)).round() as u8;
    let mut stream = Cursor::new(Vec::new());
    let encoder = JpegEncoder::new_with_quality(&mut stream, q);
    image
        .write_with_encoder(encoder)
        .map_err(|e| DbException::new(e.to_string()))?;
    Ok(stream.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::RgbImage;

    /// A small solid-colour image encoded as PNG bytes (a known JPEG/PNG that
    /// `resize_raw_image` can decode).
    fn png_bytes(width: u32, height: u32) -> Vec<u8> {
        let img = RgbImage::from_pixel(width, height, Rgb([120, 20, 200]));
        let mut buf = Cursor::new(Vec::new());
        image::DynamicImage::ImageRgb8(img)
            .write_to(&mut buf, ImageFormat::Png)
            .expect("encode png");
        buf.into_inner()
    }

    #[test]
    fn format_name_strings_match_source() {
        assert_eq!(FormatName::Png.name(), "png");
        assert_eq!(FormatName::Jpg.name(), "jpg");
        assert_eq!(FormatName::Bmp.name(), "bmp");
        assert_eq!(FormatName::Gif.name(), "gif");
        assert_eq!(FormatName::Jpg.to_string(), "jpg");
    }

    #[test]
    fn resize_raw_image_rejects_non_jpeg_or_png() {
        let err = resize_raw_image(b"this is not an image", 320).unwrap_err();
        assert_eq!(err.msg, "Only jpeg or png images are supported");
    }

    #[test]
    fn resize_raw_image_rejects_a_tiny_max_dimension() {
        let bytes = png_bytes(16, 16);
        let err = resize_raw_image(&bytes, 5).unwrap_err();
        assert_eq!(err.msg, "Too small desired image size");
    }

    #[test]
    fn resize_raw_image_scales_down_and_keeps_the_format() {
        // A 400×200 image; the largest dimension (400) must drop to ≤ 200,
        // i.e. an exact 2× scale-down → 200×100.
        let big = png_bytes(400, 200);
        let out = resize_raw_image(&big, 200).expect("resize");
        let decoded = image::load_from_memory(&out).expect("decode output");
        assert_eq!((decoded.width(), decoded.height()), (200, 100));
        // The source re-encodes PNG input as PNG.
        assert_eq!(ContentType::detect(&out), Some(ContentType::Png));
    }

    #[test]
    fn resize_raw_image_leaves_small_images_within_the_limit() {
        // A 50×30 image with max_dimension 320 is already within the limit;
        // the source returns it unchanged (re-encoded at the same size).
        let small = png_bytes(50, 30);
        let out = resize_raw_image(&small, 320).expect("resize");
        let decoded = image::load_from_memory(&out).expect("decode output");
        assert_eq!((decoded.width(), decoded.height()), (50, 30));
    }

    #[test]
    fn crop_whitespace_trims_the_borders() {
        // A 40×40 white canvas with a 10×10 dark block centred at (15,15);
        // cropping yields the 10×10 block.
        let mut img = RgbImage::new(40, 40);
        for p in img.pixels_mut() {
            *p = Rgb([255, 255, 255]);
        }
        for y in 15..25 {
            for x in 15..25 {
                *img.get_pixel_mut(x, y) = Rgb([10, 10, 10]);
            }
        }
        let cropped = crop_whitespace(&DynamicImage::ImageRgb8(img));
        assert_eq!((cropped.width(), cropped.height()), (10, 10));
    }

    #[test]
    fn crop_whitespace_on_a_solid_white_image_returns_it_unchanged() {
        let img = RgbImage::from_pixel(8, 8, Rgb([255, 255, 255]));
        let cropped = crop_whitespace(&DynamicImage::ImageRgb8(img));
        assert_eq!((cropped.width(), cropped.height()), (8, 8));
    }

    #[test]
    fn image_to_png_and_jpg_round_trip() {
        let img = DynamicImage::ImageRgb8(RgbImage::from_pixel(4, 4, Rgb([1, 2, 3])));
        let png = image_to_png(&img).expect("png");
        assert_eq!(ContentType::detect(&png), Some(ContentType::Png));
        let jpg = image_to_jpg(&img).expect("jpg");
        assert_eq!(ContentType::detect(&jpg), Some(ContentType::Jpeg));
    }

    #[test]
    fn image_to_bytes_reports_an_unsupported_format() {
        // With only png+jpeg enabled, BMP has no writer in the crate.
        let img = DynamicImage::ImageRgb8(RgbImage::from_pixel(2, 2, Rgb([9, 9, 9])));
        let err = image_to_bytes(&img, &FormatName::Bmp).unwrap_err();
        assert!(err.msg.starts_with("Unsupported image format: bmp"));
        assert!(err.msg.contains("known formats:"));
    }

    #[test]
    fn image_to_jpg_with_quality_produces_a_smaller_or_equal_file() {
        let big = RgbImage::from_fn(64, 64, |x, y| Rgb([(x as u8), (y as u8), 128]));
        let img = DynamicImage::ImageRgb8(big);
        let hi = image_to_jpg_with_quality(&img, 1.0).expect("hi quality");
        let lo = image_to_jpg_with_quality(&img, 0.1).expect("lo quality");
        // Lower quality → at most as large.
        assert!(lo.len() <= hi.len());
        assert_eq!(ContentType::detect(&hi), Some(ContentType::Jpeg));
    }

    #[test]
    fn empty_image_ignores_size_and_fills_100x100() {
        // The source declares a `size` param but always builds 100×100.
        let img = empty_image(7, Rgb([11, 22, 33]));
        assert_eq!((img.width(), img.height()), (100, 100));
    }

    #[test]
    fn known_formats_list_the_enabled_codecs() {
        let known = known_image_formats();
        assert!(known.iter().any(|n| n.to_lowercase() == "png"));
        assert!(known.iter().any(|n| n.to_lowercase() == "jpeg"));
    }

    /// Encode an RGB image as PNG bytes (a test-input helper).
    fn rgb_png_bytes(img: &RgbImage) -> Vec<u8> {
        let mut buf = Cursor::new(Vec::new());
        DynamicImage::ImageRgb8(img.clone())
            .write_to(&mut buf, ImageFormat::Png)
            .expect("encode png");
        buf.into_inner()
    }

    /// A distinctive landscape input for the crop-to-fill pin: a green base,
    /// red/blue blocks hugging the left/right edges, and a yellow square
    /// dead centre — a centre crop keeps the yellow and loses the edges.
    fn crop_pin_landscape() -> Vec<u8> {
        let mut img = RgbImage::new(800, 400);
        for p in img.pixels_mut() {
            *p = Rgb([0, 200, 0]);
        }
        for y in 0..400 {
            for x in 0..120 {
                *img.get_pixel_mut(x, y) = Rgb([200, 0, 0]);
            }
            for x in 680..800 {
                *img.get_pixel_mut(x, y) = Rgb([0, 0, 200]);
            }
        }
        for y in 180..220 {
            for x in 380..420 {
                *img.get_pixel_mut(x, y) = Rgb([255, 255, 0]);
            }
        }
        rgb_png_bytes(&img)
    }

    #[test]
    fn resize_to_fill_landscape_input_lands_on_the_exact_target_box() {
        // 800×400 landscape (2:1) → the exact 640×480 box, decodable PNG.
        let out = resize_to_fill(&png_bytes(800, 400), 640, 480).expect("resize");
        let decoded = image::load_from_memory(&out).expect("decode output");
        assert_eq!((decoded.width(), decoded.height()), (640, 480));
        assert_eq!(ContentType::detect(&out), Some(ContentType::Png));
    }

    #[test]
    fn resize_to_fill_portrait_input_lands_on_the_exact_target_box() {
        let out = resize_to_fill(&png_bytes(400, 800), 640, 480).expect("resize");
        let decoded = image::load_from_memory(&out).expect("decode output");
        assert_eq!((decoded.width(), decoded.height()), (640, 480));
        assert_eq!(ContentType::detect(&out), Some(ContentType::Png));
    }

    #[test]
    fn resize_to_fill_exact_aspect_input_lands_on_the_exact_target_box() {
        // 1280×960 is already 4:3 — a pure resize, no crop.
        let out = resize_to_fill(&png_bytes(1280, 960), 640, 480).expect("resize");
        let decoded = image::load_from_memory(&out).expect("decode output");
        assert_eq!((decoded.width(), decoded.height()), (640, 480));
        assert_eq!(ContentType::detect(&out), Some(ContentType::Png));
    }

    #[test]
    fn resize_to_fill_center_crops_and_keeps_the_centre_content() {
        let out = resize_to_fill(&crop_pin_landscape(), 640, 480).expect("resize");
        let decoded = image::load_from_memory(&out).expect("decode output");
        let rgb = decoded.to_rgb8();
        // The yellow centre square survives at the output's centre…
        let centre = rgb.get_pixel(320, 240);
        assert_eq!((centre[0], centre[1], centre[2]), (255, 255, 0));
        // …and the cropped edge blocks are gone: the side edges sample the
        // green base, not red/blue.
        let left = rgb.get_pixel(0, 240);
        assert_eq!((left[0], left[1], left[2]), (0, 200, 0));
        let right = rgb.get_pixel(639, 240);
        assert_eq!((right[0], right[1], right[2]), (0, 200, 0));
    }

    #[test]
    fn resize_to_fill_is_deterministic() {
        let input = png_bytes(800, 400);
        let a = resize_to_fill(&input, 640, 480).expect("resize");
        let b = resize_to_fill(&input, 640, 480).expect("resize");
        assert_eq!(a, b);
    }

    #[test]
    fn resize_to_fill_propagates_the_decode_error() {
        // Non-image input: the crate's decode error, like the rest of the
        // module (the format gate itself is ticket 03's).
        let err = resize_to_fill(b"this is not an image", 640, 480).unwrap_err();
        assert!(!err.msg.is_empty());
    }
}
