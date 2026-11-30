//! Generic closed interval, ported from spider6 `misc.ClosedInterval[A]`.
//!
//! Provides overlap / containment checks over any ordered element type.
//! `DateRange` implements this for `NaiveDate`.

/// A closed interval `[start, end]` over elements that implement `Ord`.
///
/// Ported from `misc.ClosedInterval`. `overlaps` and `includes` are the
/// behaviours `DateRange::intersection` relies on.
pub trait ClosedInterval {
    type Element: Ord + Clone;

    /// The lower bound (inclusive).
    fn interval_start(&self) -> Self::Element;
    /// The upper bound (inclusive).
    fn interval_end(&self) -> Self::Element;

    /// Whether this interval shares at least one point with `other`.
    fn overlaps<B>(&self, other: &B) -> bool
    where
        B: ClosedInterval<Element = Self::Element>,
    {
        self.interval_start() <= other.interval_end()
            && self.interval_end() >= other.interval_start()
    }

    /// Whether `elem` lies within this interval (inclusive of both bounds).
    fn includes(&self, elem: &Self::Element) -> bool {
        *elem >= self.interval_start() && *elem <= self.interval_end()
    }

    /// All intervals in `others` that overlap this one.
    fn collisions<B>(&self, others: &[B]) -> Vec<B>
    where
        B: ClosedInterval<Element = Self::Element> + Clone,
        Self: Sized,
    {
        others
            .iter()
            .filter(|o| o.overlaps(self))
            .cloned()
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::ClosedInterval;

    /// A test-only interval, mirroring spider6's `IntInterval` / `Interval`.
    #[derive(Debug, Clone, PartialEq, Eq)]
    struct IntInterval {
        start: i32,
        end: i32,
    }

    impl IntInterval {
        fn new(start: i32, end: i32) -> Self {
            Self { start, end }
        }
    }

    impl ClosedInterval for IntInterval {
        type Element = i32;
        fn interval_start(&self) -> i32 {
            self.start
        }
        fn interval_end(&self) -> i32 {
            self.end
        }
    }

    // Ported from spider6 `IntervalsTest` / `ClosedIntervalTest`.

    #[test]
    fn includes_inside_and_boundaries() {
        let it = IntInterval::new(5, 10);
        assert!(it.includes(&5));
        assert!(it.includes(&6));
        assert!(it.includes(&10));
        assert!(!it.includes(&4));
        assert!(!it.includes(&11));
    }

    #[test]
    fn overlaps_when_intersecting_or_touching() {
        let it = IntInterval::new(5, 10);
        assert!(it.overlaps(&IntInterval::new(1, 5)));
        assert!(it.overlaps(&IntInterval::new(1, 6)));
        assert!(it.overlaps(&IntInterval::new(5, 7)));
        assert!(it.overlaps(&IntInterval::new(6, 8)));
        assert!(it.overlaps(&IntInterval::new(10, 12)));
        assert!(!it.overlaps(&IntInterval::new(11, 15)));
        assert!(!it.overlaps(&IntInterval::new(1, 4)));
        // Containment:
        assert!(IntInterval::new(2, 4).overlaps(&IntInterval::new(1, 5)));
        // Boundary touch:
        assert!(IntInterval::new(1, 5).overlaps(&IntInterval::new(5, 9)));
    }

    #[test]
    fn collisions_filters_overlapping() {
        let target = IntInterval::new(3, 7);
        let others = vec![
            IntInterval::new(1, 2),
            IntInterval::new(4, 6),
            IntInterval::new(8, 10),
            IntInterval::new(5, 9),
        ];
        let result = target.collisions(&others);
        assert_eq!(
            result.iter().map(|i| i.start).collect::<Vec<_>>(),
            vec![4, 5]
        );
        // And the richer IntervalsTest case:
        let it = IntInterval::new(5, 10);
        let others2 = vec![
            IntInterval::new(1, 4),
            IntInterval::new(1, 5),
            IntInterval::new(1, 6),
            IntInterval::new(5, 6),
            IntInterval::new(5, 10),
            IntInterval::new(10, 11),
            IntInterval::new(11, 14),
        ];
        assert_eq!(
            it.collisions(&others2)
                .iter()
                .map(|i| i.start)
                .collect::<Vec<_>>(),
            vec![1, 1, 5, 5, 10]
        );
    }
}
