// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The merged cells of a table, found by row and column.

use std::collections::HashMap;

use crate::table::Area;

/// The merged cells of a table, none over another. A table looks them up
/// for each of its cells when it is laid out or saved, so they are kept by
/// row too: gone through one by one, tens of thousands of them took the
/// square of their number.
#[derive(Clone, Debug, Default)]
pub(crate) struct Merges {
    /// In the order they were made.
    areas: Vec<Area>,
    /// Those that each row crosses, from the first column on.
    rows: HashMap<u32, Vec<Area>>,
}

impl Merges {
    /// The merged cells of a list; none when two of them overlap.
    pub(crate) fn new(areas: &[Area]) -> Option<Self> {
        let mut out = Self::default();
        for area in areas {
            if !out.add(*area) {
                return None;
            }
        }
        Some(out)
    }

    /// Adds merged cells. False, and nothing changes, when they overlap
    /// others.
    pub(crate) fn add(&mut self, area: Area) -> bool {
        if !self.over(&area).is_empty() {
            return false;
        }
        for r in area.row..area.row_end() {
            let row = self.rows.entry(r).or_default();
            let i = row.partition_point(|m| m.col < area.col);
            row.insert(i, area);
        }
        self.areas.push(area);
        true
    }

    /// Takes merged cells away.
    pub(crate) fn remove(&mut self, area: Area) {
        for r in area.row..area.row_end() {
            if let Some(row) = self.rows.get_mut(&r) {
                row.retain(|m| *m != area);
            }
        }
        self.areas.retain(|m| *m != area);
    }

    /// The merged cells that a cell is part of.
    pub(crate) fn at(&self, row: u32, col: u32) -> Option<Area> {
        let row = self.rows.get(&row)?;
        let next = row.partition_point(|m| m.col <= col);
        row[..next].last().copied().filter(|m| col < m.col_end())
    }

    /// The merged cells that share a cell with an area.
    pub(crate) fn over(&self, area: &Area) -> Vec<Area> {
        let mut out: Vec<Area> = Vec::new();
        for r in area.row..area.row_end() {
            let Some(row) = self.rows.get(&r) else {
                continue;
            };
            let from = row.partition_point(|m| m.col_end() <= area.col);
            for m in row[from..].iter().take_while(|m| m.col < area.col_end()) {
                // Each counts once, in the first row of the area it is in.
                if m.row.max(area.row) == r {
                    out.push(*m);
                }
            }
        }
        out
    }

    /// All of them, in the order they were made.
    pub(crate) fn areas(&self) -> &[Area] {
        &self.areas
    }
}

impl PartialEq for Merges {
    fn eq(&self, other: &Self) -> bool {
        self.areas == other.areas
    }
}

impl Eq for Merges {}

impl std::hash::Hash for Merges {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.areas.hash(state);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn b_056_merged_cells_are_found_by_row_and_column() {
        let (a, b, c) = (
            Area::between((0, 0), (2, 0)),
            Area::between((1, 1), (1, 3)),
            Area::between((2, 2), (4, 2)),
        );
        let mut merges = Merges::new(&[c, a, b]).unwrap();
        assert_eq!(merges.areas(), [c, a, b]);
        for (r, col) in Area::between((0, 0), (5, 5)).cells() {
            let one = [a, b, c].into_iter().find(|m| m.contains(r, col));
            assert_eq!(merges.at(r, col), one, "row {r}, column {col}");
        }
        assert_eq!(merges.over(&Area::between((1, 0), (2, 2))), [a, b, c]);
        assert_eq!(merges.over(&Area::cell(0, 1)), []);
        // Over others, they are refused.
        assert!(!merges.add(Area::between((0, 0), (0, 1))));
        assert!(Merges::new(&[a, a]).is_none());
        merges.remove(b);
        assert_eq!((merges.at(1, 2), merges.areas().len()), (None, 2));
        assert!(merges.add(Area::between((1, 1), (1, 2))));
    }
}
