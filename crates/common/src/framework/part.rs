//! Multipart form part, ported from spider6 `framework.Part`.
//!
//! Parses a single part out of a raw multipart request body: extracts the
//! `Content-Disposition` (name / filename) and `Content-Type` headers, then
//! the binary content. The heavy `ContentType`/`Logger` pieces live in
//! `crate::misc` / `crate::framework::logger`.

use regex::Regex;

use crate::framework::logger::Logger;
use crate::misc::ContentType;

/// A single multipart form part. Mirrors the `Part` case class.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Part {
    name: String,
    content_type: ContentType,
    file_name: String,
    content: Vec<u8>,
}

impl Part {
    /// Build a part directly. Mirrors the source `Part` case-class
    /// constructor (`Part(name, contentType, fileName, content)`), which
    /// model ports use when synthesising a part (e.g. the `Document` PDF
    /// attachment read from the filesystem).
    pub fn new(
        name: impl Into<String>,
        content_type: ContentType,
        file_name: impl Into<String>,
        content: Vec<u8>,
    ) -> Self {
        Self {
            name: name.into(),
            content_type,
            file_name: file_name.into(),
            content,
        }
    }

    /// Parse a part out of `buffer[start..end]`. Mirrors `Part.parse`.
    pub fn parse(buffer: &[u8], start: usize, end: usize) -> Self {
        let mut p = Self::default();
        p.parse_inner(buffer, start, end);
        p
    }

    fn parse_inner(&mut self, buffer: &[u8], start: usize, end: usize) {
        const CRLF: [u8; 2] = [13, 10];
        let mut header_lines: Vec<String> = Vec::new();
        let mut pos = start;
        let mut finished = false;
        while !finished && pos < end {
            match find_slice(buffer, &CRLF, pos) {
                Some(eol) if eol == pos || eol > end => finished = true,
                Some(eol) => {
                    let line = String::from_utf8_lossy(&buffer[pos..eol]).into_owned();
                    header_lines.push(line.trim().to_string());
                    pos = eol + 2;
                }
                None => finished = true,
            }
        }
        if finished {
            let from = (pos + 2).min(end);
            self.content = buffer[from..end].to_vec();
        }

        let re_dispo2 =
            Regex::new(r#"Content-Disposition: form-data; name="([^"]*)"; filename="([^"]*)""#)
                .unwrap();
        let re_dispo = Regex::new(r#"Content-Disposition: form-data; name="([^"]*)""#).unwrap();
        let re_type = Regex::new(r#"Content-Type: (.*)"#).unwrap();
        for line in &header_lines {
            if let Some(c) = re_dispo2.captures(line) {
                self.name = c[1].to_string();
                self.file_name = c[2].to_string();
            } else if let Some(c) = re_dispo.captures(line) {
                self.name = c[1].to_string();
            } else if let Some(c) = re_type.captures(line) {
                let ct = c[1].trim();
                self.content_type = ContentType::for_mime(ct).unwrap_or(ContentType::Text);
            } else {
                Logger::log(&format!("Parse multiform - Unknown header kind {line}"));
            }
        }
    }

    /// The text value of the content. Mirrors `stringValue`.
    pub fn string_value(&self) -> String {
        String::from_utf8_lossy(&self.content).into_owned()
    }

    /// True for text-like parts. Mirrors `isText`.
    pub fn is_text(&self) -> bool {
        matches!(self.content_type, ContentType::Text | ContentType::Html)
    }

    /// The part's field name. Mirrors the `name` field.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The uploaded file name (empty for non-file parts). Mirrors `fileName`.
    pub fn file_name(&self) -> &str {
        &self.file_name
    }

    /// The detected content type. Mirrors `contentType`.
    pub fn content_type(&self) -> ContentType {
        self.content_type
    }

    /// The raw part body. Mirrors `content`.
    pub fn content(&self) -> &[u8] {
        &self.content
    }
}

impl std::fmt::Display for Part {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "Multipart name: {}, contents: {} {} bytes, fname: {}",
            self.name,
            self.content_type.name(),
            self.content.len(),
            self.file_name
        )
    }
}

/// Find a byte slice inside `hay` at index >= `from` (the source's
/// `indexOfSlice`). Returns the start index or `None`. Shared by `request`'s
/// multipart scanner, which uses the same primitive.
pub(crate) fn find_slice(hay: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    if from >= hay.len() || from + needle.len() > hay.len() {
        return None;
    }
    hay.windows(needle.len())
        .enumerate()
        .skip(from)
        .find(|(_, w)| *w == needle)
        .map(|(i, _)| i)
}

#[cfg(test)]
mod tests {
    use super::*;

    // A minimal multipart body: two text fields, one file.
    fn multipart_body(boundary: &str) -> Vec<u8> {
        let mut b = Vec::new();
        b.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
        b.extend_from_slice(b"Content-Disposition: form-data; name=\"user\"\r\n");
        b.extend_from_slice(b"\r\nAda\r\n");
        b.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
        b.extend_from_slice(
            b"Content-Disposition: form-data; name=\"file\"; filename=\"a.txt\"\r\n",
        );
        b.extend_from_slice(b"Content-Type: text/plain\r\n");
        b.extend_from_slice(b"\r\nhello world\r\n");
        b.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
        b.extend_from_slice(b"Content-Disposition: form-data; name=\"admin\"\r\n");
        b.extend_from_slice(b"\r\ntrue\r\n");
        b.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
        b
    }

    #[test]
    fn parse_single_text_field() {
        let body = multipart_body("B");
        // Find the boundary positions.
        let needle = b"--B";
        let mut idxs = Vec::new();
        let mut i = 0;
        while let Some(p) = find_slice(&body, needle, i) {
            idxs.push(p);
            i = p + needle.len();
        }
        let part = Part::parse(&body, idxs[0] + needle.len() + 2, idxs[1] - 2);
        assert_eq!(part.name(), "user");
        assert_eq!(part.string_value(), "Ada");
        assert!(part.is_text());
    }

    #[test]
    fn parse_file_field_with_filename() {
        let body = multipart_body("B");
        let needle = b"--B";
        let mut idxs = Vec::new();
        let mut i = 0;
        while let Some(p) = find_slice(&body, needle, i) {
            idxs.push(p);
            i = p + needle.len();
        }
        let part = Part::parse(&body, idxs[1] + needle.len() + 2, idxs[2] - 2);
        assert_eq!(part.name(), "file");
        assert_eq!(part.file_name(), "a.txt");
        assert_eq!(part.content_type(), ContentType::Text);
        // text/plain is a text part.
        assert!(part.is_text());
        assert_eq!(part.string_value(), "hello world");
    }

    #[test]
    fn find_slice_basic() {
        let hay = b"xx--BB--BBxx";
        assert_eq!(find_slice(hay, b"--BB", 0), Some(2));
        assert_eq!(find_slice(hay, b"--BB", 3), Some(6));
        assert_eq!(find_slice(hay, b"--BB", 7), None);
    }
}
