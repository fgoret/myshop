//! Event-milestone timing log, ported from spider6 `misc.Timer`.
//!
//! Records elapsed wall-clock time since construction at each milestone; the
//! `Display` impl reproduces the source's `toString`, showing per-event elapsed
//! and the delta from the previous event via `Stuff.fqty4`.

use std::fmt;

use chrono::{DateTime, Utc};
use rust_decimal::Decimal;

use crate::framework::stuff;

/// A recorded milestone. Mirrors the nested `Timer.Event`.
#[derive(Debug, Clone)]
pub struct Event {
    msg: String,
    elapsed_ms: f64,
}

impl Event {
    /// `fqty4(elapsed)\tmsg`. Mirrors `Event.toString`.
    pub fn describe(&self) -> String {
        format!(
            "{}\t{}",
            stuff::fqty4(&elapsed_to_decimal(self.elapsed_ms), false),
            self.msg
        )
    }

    /// Elapsed milliseconds since the timer started, captured at recording.
    pub fn elapsed_ms(&self) -> f64 {
        self.elapsed_ms
    }

    /// The milestone label.
    pub fn msg(&self) -> &str {
        &self.msg
    }
}

/// A running milestone timer. Mirrors the `Timer` class.
#[derive(Debug, Clone)]
pub struct Timer {
    start: DateTime<Utc>,
    events: Vec<Event>,
}

impl Timer {
    /// Create a timer; `start` is captured now. Mirrors the `Timer` ctor.
    pub fn new() -> Self {
        Self {
            start: Utc::now(),
            events: Vec::new(),
        }
    }

    /// Record a milestone. Mirrors `milestone(msg)`.
    pub fn milestone(&mut self, msg: &str) {
        let elapsed_ms = (Utc::now() - self.start).num_milliseconds() as f64;
        self.events.push(Event {
            msg: msg.to_string(),
            elapsed_ms,
        });
    }

    /// The recorded events.
    pub fn events(&self) -> &[Event] {
        &self.events
    }
}

impl fmt::Display for Timer {
    /// `fqty4(elapsed)\tmsg\t(fqty4(delta) ms)` per line, joined by `\n`.
    /// Mirrors `Timer.toString`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut current = 0.0_f64;
        let mut lines = Vec::with_capacity(self.events.len());
        for ev in &self.events {
            let diff = ev.elapsed_ms - current;
            current = ev.elapsed_ms;
            lines.push(format!(
                "{}\t({} ms)",
                ev.describe(),
                stuff::fqty4(&elapsed_to_decimal(diff), false)
            ));
        }
        write!(f, "{}", lines.join("\n"))
    }
}

/// Convert a floating-point millisecond value to `Decimal` for `Stuff.fqty4`.
/// Mirrors the source's `Double` → `BigDecimal` conversion.
fn elapsed_to_decimal(v: f64) -> Decimal {
    Decimal::try_from(v).unwrap_or(Decimal::ZERO)
}

impl Default for Timer {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_milestones() {
        let mut t = Timer::new();
        assert!(t.events().is_empty());
        t.milestone("start");
        t.milestone("end");
        assert_eq!(t.events().len(), 2);
        assert_eq!(t.events()[0].msg(), "start");
        assert_eq!(t.events()[1].msg(), "end");
        // Elapsed is non-decreasing and non-negative.
        assert!(t.events()[0].elapsed_ms() >= 0.0);
        assert!(t.events()[1].elapsed_ms() >= t.events()[0].elapsed_ms());
    }

    #[test]
    fn display_lists_events_with_deltas() {
        let mut t = Timer::new();
        t.milestone("a");
        t.milestone("b");
        let s = t.to_string();
        let lines = s.split('\n').count();
        assert_eq!(lines, 2);
        assert!(s.contains("a"));
        assert!(s.contains("b"));
        // Delta form "(… ms)" present on each line.
        assert!(s.contains(" ms)"));
    }
}
