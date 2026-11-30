//! A sparse matrix over arbitrary column/row/cell types, ported from spider6
//! `misc.Matrix[COL, ROW, CELL]`.
//!
//! The source holds cells in a `mutable.Map[(ROW, COL), CELL]` and fills every
//! `(row, col)` with a default in its constructor (`clean`). This port keeps the
//! same shape: `get` assumes a valid `(row, col)` (as the source's `apply` does).

use std::collections::HashMap;
use std::hash::Hash;

/// A `cols × rows` matrix with a per-cell type. Mirrors `Matrix[COL, ROW, CELL]`.
pub struct Matrix<C, R, T> {
    cols: Vec<C>,
    rows: Vec<R>,
    default: T,
    contents: HashMap<(R, C), T>,
}

impl<C, R, T> Matrix<C, R, T>
where
    C: Clone + Eq + Hash,
    R: Clone + Eq + Hash,
    T: Clone,
{
    /// Construct and immediately fill every cell with `default`. Mirrors the
    /// `Matrix` case-class constructor (which calls `clean()`).
    pub fn new(cols: Vec<C>, rows: Vec<R>, default: T) -> Self {
        let mut m = Self {
            cols,
            rows,
            default,
            contents: HashMap::new(),
        };
        m.clean();
        m
    }

    /// Reset every `(row, col)` to `default`. Mirrors `clean()`.
    pub fn clean(&mut self) {
        self.contents.clear();
        for row in self.rows.iter() {
            for col in self.cols.iter() {
                self.contents
                    .insert((row.clone(), col.clone()), self.default.clone());
            }
        }
    }

    /// The cell at `(col, row)`. Mirrors `apply(col, row)`.
    pub fn get(&self, col: &C, row: &R) -> &T {
        self.contents
            .get(&(row.clone(), col.clone()))
            .expect("cell must exist after clean()")
    }

    /// Set the cell at `(col, row)`. Mirrors `setCell(col, row, value)`.
    pub fn set_cell(&mut self, col: C, row: R, value: T) {
        self.contents.insert((row, col), value);
    }

    /// All cells in `row`, ordered by column. Mirrors `apply(row)` (rowcells).
    pub fn row_cells(&self, row: &R) -> Vec<T> {
        self.cols.iter().map(|c| self.get(c, row).clone()).collect()
    }

    /// All cells in `col`, ordered by row. Mirrors `apply(col)` (colcells).
    pub fn col_cells(&self, col: &C) -> Vec<T> {
        self.rows.iter().map(|r| self.get(col, r).clone()).collect()
    }

    /// All cell values. Mirrors `cells` (order is unspecified, as in the
    /// source's `Map.values`).
    pub fn cells(&self) -> Vec<T> {
        self.contents.values().cloned().collect()
    }

    /// Column/row-swapped copy. Mirrors `transpose`.
    pub fn transpose(&self) -> Matrix<R, C, T> {
        let mut res = Matrix::new(self.rows.clone(), self.cols.clone(), self.default.clone());
        for orig_row in &self.rows {
            for orig_col in &self.cols {
                res.set_cell(
                    orig_row.clone(),
                    orig_col.clone(),
                    self.get(orig_col, orig_row).clone(),
                );
            }
        }
        res
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    type M = Matrix<i32, i32, i32>;

    fn grid(cols: i32, rows: i32) -> M {
        Matrix::new((0..cols).collect(), (0..rows).collect(), 0)
    }

    #[test]
    fn get_returns_default_then_set() {
        let mut m = grid(3, 2);
        assert_eq!(*m.get(&1, &0), 0);
        m.set_cell(1, 0, 99);
        assert_eq!(*m.get(&1, &0), 99);
    }

    #[test]
    fn row_and_col_cells() {
        let mut m = grid(3, 2);
        m.set_cell(0, 0, 1);
        m.set_cell(1, 0, 2);
        m.set_cell(2, 0, 3);
        m.set_cell(0, 1, 4);
        assert_eq!(m.row_cells(&0), vec![1, 2, 3]);
        assert_eq!(m.col_cells(&0), vec![1, 4]);
        assert_eq!(m.row_cells(&1), vec![4, 0, 0]);
    }

    #[test]
    fn clean_resets_to_default() {
        let mut m = grid(2, 2);
        m.set_cell(0, 0, 5);
        m.set_cell(1, 1, 6);
        m.clean();
        assert_eq!(*m.get(&0, &0), 0);
        assert_eq!(*m.get(&1, &1), 0);
    }

    #[test]
    fn transpose_swaps_axes() {
        let mut m = grid(2, 3); // 2 cols, 3 rows
        m.set_cell(0, 0, 10);
        m.set_cell(1, 2, 20);
        let t = m.transpose(); // now 3 cols, 2 rows
        assert_eq!(*t.get(&0, &0), 10);
        assert_eq!(*t.get(&2, &1), 20);
    }
}
