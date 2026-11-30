//! `FindResult`, ported from spider6 `database.FindResult`.
//!
//! The result of a `find_all`-style query that can carry a `limit`: the models
//! returned by the query (no more than the limit), plus the total number of
//! matching rows when `compute_found_rows` is requested.

/// The models returned by a query, plus the total matching-row count.
/// Mirrors `case class FindResult[P]`.
#[derive(Debug, Clone)]
pub struct FindResult<P> {
    /// The rows returned by the query (bounded by `limit`). Mirrors `models`.
    pub models: Vec<P>,
    /// Total number of rows matching the condition. Mirrors `foundRows`.
    pub found_rows: i64,
}

impl<P> FindResult<P> {
    /// Construct directly. Mirrors the `case class` apply.
    pub fn new(models: Vec<P>, found_rows: i64) -> Self {
        Self { models, found_rows }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn carries_models_and_found_rows() {
        let r: FindResult<i32> = FindResult::new(vec![1, 2, 3], 42);
        assert_eq!(r.models, vec![1, 2, 3]);
        assert_eq!(r.found_rows, 42);
    }
}
