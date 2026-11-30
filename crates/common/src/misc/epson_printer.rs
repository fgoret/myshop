//! ESC/POS thermal-receipt printer client, ported from spider6
//! `misc.EpsonPrinter`.
//!
//! The source writes to an injected `java.io.Writer`; this port writes raw
//! bytes to an injected [`std::io::Write`]. The control-byte behaviour, style
//! codes and configuration flags are preserved; the dry-run fallback for
//! [`EpsonPrinter::form_feed`] (a line of dashes) is kept as well.
//!
//! See the ESC/POS command reference in the source file for the byte layouts.

use std::io::Write;

/// Form feed — eject the current page. Mirrors `EpsonPrinter.FF`.
pub const FF: u8 = 12;
/// Carriage return. Mirrors `EpsonPrinter.CR`.
pub const CR: u8 = 13;
/// Line feed. Mirrors `EpsonPrinter.LF`.
pub const LF: u8 = 10;
/// Escape (0x1B) — prefix for most ESC/POS commands. Mirrors `EpsonPrinter.ESC`.
pub const ESC: u8 = 27;

/// ESC/POS printer client. Mirrors the `EpsonPrinter` class. Generic over the
/// injected writer (the source takes a `java.io.Writer`).
pub struct EpsonPrinter<W: Write> {
    wrt: W,
    add_carriage_return: bool,
    use_printer_control_bytes: bool,
    enable_reset_printer: bool,
}

impl<W: Write> EpsonPrinter<W> {
    /// Wrap a writer. Mirrors the class constructor.
    pub fn new(wrt: W) -> Self {
        Self {
            wrt,
            add_carriage_return: true,
            use_printer_control_bytes: true,
            enable_reset_printer: true,
        }
    }

    /// Print one or more strings without a line terminator. Mirrors `print`.
    pub fn print(&mut self, strs: &[&str]) {
        for s in strs {
            let _ = self.wrt.write_all(s.as_bytes());
        }
    }

    /// Print one or more strings, then CR (if enabled) + LF. Mirrors `println`.
    pub fn println(&mut self, strs: &[&str]) {
        self.print(strs);
        if self.add_carriage_return {
            let _ = self.wrt.write(&[CR]);
        }
        let _ = self.wrt.write(&[LF]);
    }

    /// Feed and cut: skip 7 blank lines, then ESC i (partial cut). Mirrors
    /// `cutPaperMart`.
    pub fn cut_paper_mart(&mut self) {
        self.skip_lines(7);
        if self.use_printer_control_bytes {
            let _ = self.wrt.write_all(&[ESC, b'i']);
        }
    }

    /// One form-feed pulse. Falls back to a 30-dash line in dry-run mode.
    /// Mirrors `formFeed`.
    pub fn form_feed(&mut self) {
        if self.use_printer_control_bytes {
            let _ = self.wrt.write(&[FF]);
        } else {
            let _ = self.wrt.write_all("=".repeat(30).as_bytes());
        }
    }

    /// Open the cash drawer: ESC p 0 1 1 (pulses pin 2). Mirrors `openDrawer`.
    pub fn open_drawer(&mut self) {
        if self.use_printer_control_bytes {
            self.print_ints([ESC, b'p', b'0', b'1', b'1']);
        }
    }

    /// Set lines per page: ESC C n. Mirrors `setLinePerPage`.
    pub fn set_line_per_page(&mut self, l: u8) {
        if self.use_printer_control_bytes {
            self.print_ints([ESC, 0x43, l]);
        }
    }

    /// Set form length in inches: ESC C 0 pL pH. Mirrors `setFormLength`.
    pub fn set_form_length(&mut self, inches: u8) {
        if self.use_printer_control_bytes {
            self.print_ints([ESC, 0x43, 0, inches]);
        }
    }

    /// Initialize the printer: ESC @ (no-op unless reset is enabled).
    /// Mirrors `resetPrinter`.
    pub fn reset_printer(&mut self) {
        if self.use_printer_control_bytes && self.enable_reset_printer {
            let _ = self.wrt.write_all(&[ESC, b'@']);
        }
    }

    /// Select printer (legacy ESC 17). Mirrors `selectPrinter`.
    pub fn select_printer(&mut self) {
        if self.use_printer_control_bytes {
            self.print_ints([17]);
        }
    }

    /// Font A (proportional). Mirrors `setFontA`.
    pub fn set_font_a(&mut self) {
        self.set_font(0)
    }

    /// Font B (condensed). Mirrors `setFontB`.
    pub fn set_font_b(&mut self) {
        self.set_font(1)
    }

    /// Font C. Mirrors `setFontC`.
    pub fn set_font_c(&mut self) {
        self.set_font(2)
    }

    /// Font D. Mirrors `setFontD`.
    pub fn set_font_d(&mut self) {
        self.set_font(3)
    }

    /// Font E. Mirrors `setFontE`.
    pub fn set_font_e(&mut self) {
        self.set_font(4)
    }

    /// Select character font: ESC m n. Mirrors the source's `ESC m n`.
    fn set_font(&mut self, n: u8) {
        if self.use_printer_control_bytes {
            self.print_ints([ESC, 0x6d, n]);
        }
    }

    /// Normal style (12 CPI): ESC ! 1. Mirrors `styleNormal`.
    pub fn style_normal(&mut self) {
        self.style(1)
    }
    /// Pica style (10 CPI): ESC ! 0. Mirrors `stylePica`.
    pub fn style_pica(&mut self) {
        self.style(0)
    }
    /// Pica + emphasized: ESC ! 8. Mirrors `stylePicaEmphasized`.
    pub fn style_pica_emphasized(&mut self) {
        self.style(8)
    }
    /// Double-height: ESC ! 16. Mirrors `styleDoubleHeight`.
    pub fn style_double_height(&mut self) {
        self.style(16)
    }
    /// Double-width: ESC ! 32. Mirrors `styleDoubleWidth`.
    pub fn style_double_width(&mut self) {
        self.style(32)
    }
    /// Underline (normal): ESC ! 129. Mirrors `styleUnderLine`.
    pub fn style_underline(&mut self) {
        self.style(129)
    }
    /// Pica + underline: ESC ! 128. Mirrors `stylePicaUnderLine`.
    pub fn style_pica_underline(&mut self) {
        self.style(128)
    }
    /// Emphasized + underline: ESC ! 137. Mirrors `styleEmphasizedUnderLine`.
    pub fn style_emphasized_underline(&mut self) {
        self.style(137)
    }
    /// Double-width + underline: ESC ! 169. Mirrors `styleDoubleWidthUnderLine`.
    pub fn style_double_width_underline(&mut self) {
        self.style(169)
    }

    /// Set text style: ESC ! n. Mirrors the source's `ESC ! n` calls.
    fn style(&mut self, n: u8) {
        if self.use_printer_control_bytes {
            self.print_ints([ESC, 0x21, n]);
        }
    }

    /// Red ink: ESC r 1. Mirrors `red_color`.
    pub fn red_color(&mut self) {
        if self.use_printer_control_bytes {
            self.print_ints([ESC, 0x72, 1]);
        }
    }

    /// Normal (black) ink: ESC r 0. Mirrors `normal_color`.
    pub fn normal_color(&mut self) {
        if self.use_printer_control_bytes {
            self.print_ints([ESC, 0x72, 0]);
        }
    }

    /// Toggle automatic CR+LF after `println`. Mirrors `setAddCariageReturn`.
    pub fn set_add_carriage_return(&mut self, add: bool) {
        self.add_carriage_return = add;
    }

    /// Toggle raw ESC/POS output vs. plain-text fallback. Mirrors
    /// `setUsePrinterControlBytes`.
    pub fn set_use_printer_control_bytes(&mut self, on: bool) {
        self.use_printer_control_bytes = on;
    }

    /// Enable/disable the reset command. Mirrors `setEnableResetPrinter`.
    pub fn set_enable_reset_printer(&mut self, on: bool) {
        self.enable_reset_printer = on;
    }

    /// Write a sequence of raw bytes. Mirrors `printInts`.
    fn print_ints(&mut self, bytes: impl IntoIterator<Item = u8>) {
        for b in bytes {
            let _ = self.wrt.write(&[b]);
        }
    }

    /// Write raw character codes as bytes. Mirrors `printChars`.
    pub fn print_chars(&mut self, chars: &[u8]) {
        let _ = self.wrt.write_all(chars);
    }

    /// Advance the paper by printing `num_lines` blank lines. Mirrors
    /// `skipLines`.
    fn skip_lines(&mut self, num_lines: i32) {
        for _ in 0..num_lines {
            self.println(&[]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Run `f` against a printer that captures into a scratch buffer; return
    /// the buffer. The printer is scoped so the buffer is readable afterwards.
    fn capture(f: impl FnOnce(&mut EpsonPrinter<CaptureWriter<'_>>)) -> Vec<u8> {
        let mut out: Vec<u8> = Vec::new();
        {
            let mut p: EpsonPrinter<CaptureWriter<'_>> =
                EpsonPrinter::new(CaptureWriter::new(&mut out));
            f(&mut p);
        }
        out
    }

    #[test]
    fn form_feed_control_and_dry() {
        assert_eq!(capture(|p| p.form_feed()), [FF]);
        // Dry-run emits 30 dashes instead of the FF byte.
        let out = capture(|p| {
            p.set_use_printer_control_bytes(false);
            p.form_feed();
        });
        assert_eq!(out, vec![b'='; 30]);
    }

    #[test]
    fn reset_printer_bytes() {
        assert_eq!(capture(|p| p.reset_printer()), [ESC, b'@']);
        // Disabling reset makes it a no-op.
        assert!(capture(|p| {
            p.set_enable_reset_printer(false);
            p.reset_printer();
        })
        .is_empty());
    }

    #[test]
    fn cut_paper_mart() {
        let out = capture(|p| p.cut_paper_mart());
        // 7 blank printlns (CR+LF each) then ESC i.
        let expected: Vec<u8> = (0..7).flat_map(|_| [CR, LF]).chain([ESC, b'i']).collect();
        assert_eq!(out, expected);
    }

    #[test]
    fn open_drawer() {
        assert_eq!(capture(|p| p.open_drawer()), [ESC, b'p', b'0', b'1', b'1']);
    }

    #[test]
    fn style_and_font_bytes() {
        assert_eq!(capture(|p| p.style_double_height()), [ESC, 0x21, 16]);
        assert_eq!(capture(|p| p.set_font_b()), [ESC, 0x6d, 1]);
    }

    #[test]
    fn line_per_page_and_form_length() {
        assert_eq!(capture(|p| p.set_line_per_page(25)), [ESC, 0x43, 25]);
        assert_eq!(capture(|p| p.set_form_length(3)), [ESC, 0x43, 0, 3]);
    }

    /// A `Write` that captures into a `&mut Vec<u8>` (test-only).
    struct CaptureWriter<'a>(&'a mut Vec<u8>);
    impl<'a> CaptureWriter<'a> {
        fn new(b: &'a mut Vec<u8>) -> Self {
            Self(b)
        }
    }
    impl Write for CaptureWriter<'_> {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0.extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
}
