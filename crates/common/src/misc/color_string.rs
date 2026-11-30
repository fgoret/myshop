//! ANSI color string wrappers, ported from spider6 `misc.ColorString`.
//!
//! Mirrors `scala.io.AnsiColor` code points: each method wraps the input in the
//! color/bold escape and the reset sequence.

const RESET: &str = "\u{1b}[0m";
const RED: &str = "\u{1b}[31m";
const GREEN: &str = "\u{1b}[32m";
const YELLOW: &str = "\u{1b}[33m";
const BOLD: &str = "\u{1b}[1m";

/// Wrap in red. Mirrors the `String.red` extension.
pub fn red(s: &str) -> String {
    format!("{RED}{s}{RESET}")
}

/// Wrap in green. Mirrors the `String.green` extension.
pub fn green(s: &str) -> String {
    format!("{GREEN}{s}{RESET}")
}

/// Wrap in yellow. Mirrors the `String.yellow` extension.
pub fn yellow(s: &str) -> String {
    format!("{YELLOW}{s}{RESET}")
}

/// Wrap in bold. Mirrors the `String.bold` extension.
pub fn bold(s: &str) -> String {
    format!("{BOLD}{s}{RESET}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wraps_with_escape_and_reset() {
        assert_eq!(red("hi"), "\u{1b}[31mhi\u{1b}[0m");
        assert_eq!(green("hi"), "\u{1b}[32mhi\u{1b}[0m");
        assert_eq!(yellow("hi"), "\u{1b}[33mhi\u{1b}[0m");
        assert_eq!(bold("hi"), "\u{1b}[1mhi\u{1b}[0m");
    }
}
