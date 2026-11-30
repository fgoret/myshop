//! Content type classification, ported from spider6 `misc.ContentType`.
//!
//! A fixed enum of the content types spider6 knows about, each with its MIME
//! string, the magic start-bytes used for detection, and whether it renders
//! inline.

/// Mirrors the `ContentType` enum.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContentType {
    Jpeg,
    Pdf,
    Png,
    Html,
    Text,
}

impl Default for ContentType {
    /// The source's default content type is `TEXT`.
    fn default() -> Self {
        ContentType::Text
    }
}

impl ContentType {
    /// The enum case name, matching the source's `ContentType` `toString`
    /// (e.g. "JPEG"). Used by `Part`'s `Display`.
    pub fn name(&self) -> &'static str {
        match self {
            ContentType::Jpeg => "JPEG",
            ContentType::Pdf => "PDF",
            ContentType::Png => "PNG",
            ContentType::Html => "HTML",
            ContentType::Text => "TEXT",
        }
    }

    /// The MIME string. Mirrors `mimeString`.
    pub fn mime_string(&self) -> &'static str {
        match self {
            ContentType::Jpeg => "image/jpeg",
            ContentType::Pdf => "application/pdf",
            ContentType::Png => "image/png",
            ContentType::Html => "text/html",
            ContentType::Text => "text/plain",
        }
    }

    /// Magic start-bytes used by [`ContentType::detect`]. Mirrors `startVals`.
    fn start_vals(&self) -> &'static [&'static [u8]] {
        match self {
            ContentType::Jpeg => &[&[0xFF, 0xD8]],
            ContentType::Pdf => &[b"%PDF"],
            ContentType::Png => &[&[0x89, 0x50, 0x4E, 0x47]],
            ContentType::Html => &[b"<!DOCTYPE html>", b"<!doctype html>"],
            ContentType::Text => &[],
        }
    }

    /// True when this type renders inline. Mirrors `renderInLine`.
    pub fn render_in_line(&self) -> bool {
        matches!(
            self,
            ContentType::Jpeg | ContentType::Png | ContentType::Html | ContentType::Text
        )
    }

    /// Look up a content type by its MIME string. Mirrors `ContentType.forMime`.
    pub fn for_mime(mime: &str) -> Option<ContentType> {
        [
            ContentType::Jpeg,
            ContentType::Pdf,
            ContentType::Png,
            ContentType::Html,
            ContentType::Text,
        ]
        .into_iter()
        .find(|ct| ct.mime_string() == mime)
    }

    /// Detect a content type from a byte prefix. Mirrors `ContentType.detect`.
    pub fn detect(data: &[u8]) -> Option<ContentType> {
        [
            ContentType::Jpeg,
            ContentType::Pdf,
            ContentType::Png,
            ContentType::Html,
            ContentType::Text,
        ]
        .into_iter()
        .find(|ct| {
            let vals = ct.start_vals();
            !vals.is_empty() && vals.iter().any(|sv| data.starts_with(sv))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mime_strings() {
        assert_eq!(ContentType::Jpeg.mime_string(), "image/jpeg");
        assert_eq!(ContentType::Pdf.mime_string(), "application/pdf");
        assert_eq!(ContentType::Png.mime_string(), "image/png");
        assert_eq!(ContentType::Html.mime_string(), "text/html");
        assert_eq!(ContentType::Text.mime_string(), "text/plain");
    }

    #[test]
    fn for_mime_lookup() {
        assert_eq!(
            ContentType::for_mime("application/pdf"),
            Some(ContentType::Pdf)
        );
        assert_eq!(ContentType::for_mime("image/png"), Some(ContentType::Png));
        assert_eq!(ContentType::for_mime("application/x-unknown"), None);
    }

    #[test]
    fn detect_from_magic_bytes() {
        assert_eq!(
            ContentType::detect(&[0xFF, 0xD8, 0xFF]),
            Some(ContentType::Jpeg)
        );
        assert_eq!(ContentType::detect(b"%PDF-1.4"), Some(ContentType::Pdf));
        assert_eq!(
            ContentType::detect(&[0x89, 0x50, 0x4E, 0x47, 0x0D]),
            Some(ContentType::Png)
        );
        assert_eq!(
            ContentType::detect(b"<!DOCTYPE html><html>"),
            Some(ContentType::Html)
        );
        assert_eq!(
            ContentType::detect(b"<!doctype html><html>"),
            Some(ContentType::Html)
        );
        assert_eq!(ContentType::detect(b"plain body"), None);
        assert_eq!(ContentType::detect(&[]), None);
    }

    #[test]
    fn render_in_line() {
        assert!(ContentType::Text.render_in_line());
        assert!(!ContentType::Pdf.render_in_line());
    }
}
