//! Virtualized 51-state `DataTable` (`<= 20` visible rows, `Vec<u16>` permutation sort,
//! `NaN`-safe ordering that always places `NA` rows at the bottom).

use std::cmp::Ordering;

/// Maximum visible rows rendered in the DOM at any time (keeps LayoutAudit O(N^2) < 2 ms).
pub const MAX_VISIBLE_ROWS: usize = 20;

/// Sortable columns of the 51-jurisdiction economic table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TableColumn {
    State,
    Value,
    YoYDelta,
    NationalRatio,
}

/// Sort direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortDir {
    Asc,
    Desc,
}

/// One jurisdiction row (50 states + DC).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StateRow {
    pub state_idx: u8,
    pub abbr: &'static str,
    pub name: &'static str,
    pub value: f32,
    pub yoy_delta: f32,
    pub national_ratio: f32,
}

/// Virtualized, permutation-sorted state table.
#[derive(Debug, Clone)]
pub struct DataTable {
    rows: Vec<StateRow>,
    order: Vec<u16>,
    pub sort_col: TableColumn,
    pub sort_dir: SortDir,
    pub scroll_offset: usize,
}

impl DataTable {
    pub fn new(rows: Vec<StateRow>) -> Self {
        let order = (0..rows.len() as u16).collect();
        let mut table = Self {
            rows,
            order,
            sort_col: TableColumn::Value,
            sort_dir: SortDir::Desc,
            scroll_offset: 0,
        };
        table.resort();
        table
    }

    pub fn len(&self) -> usize {
        self.rows.len()
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// Replace row values and re-apply the current sort permutation.
    pub fn update_rows(&mut self, rows: Vec<StateRow>) {
        self.rows = rows;
        self.order = (0..self.rows.len() as u16).collect();
        self.resort();
        self.clamp_scroll();
    }

    /// Toggle sort direction if clicking the active column, or switch to a new column.
    pub fn toggle_sort(&mut self, col: TableColumn) {
        if self.sort_col == col {
            self.sort_dir = match self.sort_dir {
                SortDir::Asc => SortDir::Desc,
                SortDir::Desc => SortDir::Asc,
            };
        } else {
            self.sort_col = col;
            self.sort_dir = match col {
                TableColumn::State => SortDir::Asc,
                TableColumn::Value | TableColumn::YoYDelta | TableColumn::NationalRatio => {
                    SortDir::Desc
                }
            };
        }
        self.scroll_offset = 0;
        self.resort();
    }

    /// Set the virtual scroll offset, clamped to valid bounds.
    pub fn set_scroll(&mut self, offset: usize) {
        self.scroll_offset = offset;
        self.clamp_scroll();
    }

    fn clamp_scroll(&mut self) {
        let max_off = self.rows.len().saturating_sub(MAX_VISIBLE_ROWS);
        if self.scroll_offset > max_off {
            self.scroll_offset = max_off;
        }
    }

    /// Return the currently visible window (`<= 20` rows) as `(rank_1based, &StateRow)`.
    pub fn visible_rows(&self) -> Vec<(usize, &StateRow)> {
        let end = (self.scroll_offset + MAX_VISIBLE_ROWS).min(self.order.len());
        self.order[self.scroll_offset..end]
            .iter()
            .enumerate()
            .map(|(i, &idx)| (self.scroll_offset + i + 1, &self.rows[idx as usize]))
            .collect()
    }

    fn resort(&mut self) {
        let rows = &self.rows;
        let col = self.sort_col;
        let dir = self.sort_dir;
        self.order.sort_by(|&a, &b| {
            let ra = &rows[a as usize];
            let rb = &rows[b as usize];
            match col {
                TableColumn::State => {
                    let cmp = ra.name.cmp(rb.name);
                    if dir == SortDir::Asc {
                        cmp
                    } else {
                        cmp.reverse()
                    }
                }
                TableColumn::Value => cmp_f32_nan_last(ra.value, rb.value, dir),
                TableColumn::YoYDelta => cmp_f32_nan_last(ra.yoy_delta, rb.yoy_delta, dir),
                TableColumn::NationalRatio => {
                    cmp_f32_nan_last(ra.national_ratio, rb.national_ratio, dir)
                }
            }
            .then_with(|| ra.abbr.cmp(rb.abbr))
        });
    }
}

/// `NaN`-safe float comparison that ALWAYS places non-finite (`NA`) values at the bottom.
fn cmp_f32_nan_last(a: f32, b: f32, dir: SortDir) -> Ordering {
    match (a.is_finite(), b.is_finite()) {
        (true, true) => {
            let cmp = a.total_cmp(&b);
            if dir == SortDir::Asc {
                cmp
            } else {
                cmp.reverse()
            }
        }
        (true, false) => Ordering::Less,
        (false, true) => Ordering::Greater,
        (false, false) => Ordering::Equal,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_rows(n: usize) -> Vec<StateRow> {
        const ABBRS: [&str; 4] = ["CA", "TX", "WY", "AK"];
        const NAMES: [&str; 4] = ["California", "Texas", "Wyoming", "Alaska"];
        (0..n)
            .map(|i| StateRow {
                state_idx: i as u8,
                abbr: ABBRS[i % 4],
                name: NAMES[i % 4],
                value: if i == 2 { f32::NAN } else { (i as f32) * 10.0 },
                yoy_delta: if i == 1 { f32::NAN } else { (i as f32) - 5.0 },
                national_ratio: 1.0 + (i as f32) * 0.05,
            })
            .collect()
    }

    #[test]
    fn nan_always_sorts_last_and_virtualization_caps_at_20() {
        let mut table = DataTable::new(sample_rows(30));
        assert_eq!(table.len(), 30);
        assert!(!table.is_empty());
        assert_eq!(table.visible_rows().len(), MAX_VISIBLE_ROWS);

        // Desc by Value: highest finite first, NaN at the very bottom (offset 10 -> last visible)
        table.set_scroll(99);
        assert_eq!(table.scroll_offset, 10);
        let tail = table.visible_rows();
        assert!(tail.last().expect("tail").1.value.is_nan());

        // Toggle to Asc by Value: lowest finite first, NaN STILL at bottom
        table.toggle_sort(TableColumn::Value);
        assert_eq!(table.sort_dir, SortDir::Asc);
        assert_eq!(table.scroll_offset, 0);
        assert!((table.visible_rows()[0].1.value - 0.0).abs() < 1e-6);
        table.set_scroll(10);
        assert!(table.visible_rows().last().expect("tail").1.value.is_nan());

        // Sort by State (Asc & Desc), YoYDelta, NationalRatio
        table.toggle_sort(TableColumn::State);
        assert_eq!(table.visible_rows()[0].1.name, "Alaska");
        table.toggle_sort(TableColumn::State);
        assert_eq!(table.visible_rows()[0].1.name, "Wyoming");
        table.toggle_sort(TableColumn::YoYDelta);
        assert_eq!(table.sort_dir, SortDir::Desc);
        table.toggle_sort(TableColumn::NationalRatio);
        assert_eq!(table.sort_dir, SortDir::Desc);

        // Update rows with two NaNs to cover (false, false) comparator branch
        let nan_rows = vec![
            StateRow {
                state_idx: 0,
                abbr: "CA",
                name: "California",
                value: f32::NAN,
                yoy_delta: f32::NAN,
                national_ratio: f32::NAN,
            },
            StateRow {
                state_idx: 1,
                abbr: "AK",
                name: "Alaska",
                value: f32::NAN,
                yoy_delta: 1.0,
                national_ratio: f32::NAN,
            },
        ];
        table.update_rows(nan_rows);
        assert_eq!(table.visible_rows()[0].1.abbr, "AK");
    }
}

#[cfg(test)]
mod tie_break_pins {
    use super::*;

    fn row(abbr: &'static str, value: f32) -> StateRow {
        StateRow {
            state_idx: 0,
            abbr,
            name: abbr,
            value,
            yoy_delta: 0.0,
            national_ratio: 1.0,
        }
    }

    #[test]
    fn equal_values_break_ties_by_abbr_in_both_directions() {
        let rows = vec![row("WY", 5.0), row("CA", 5.0), row("TX", 1.0)];
        let mut table = DataTable::new(rows);
        assert_eq!(table.visible_rows()[0].1.abbr, "CA");
        assert_eq!(table.visible_rows()[1].1.abbr, "WY");
        table.toggle_sort(TableColumn::Value);
        assert_eq!(table.visible_rows()[0].1.abbr, "TX");
        assert_eq!(table.visible_rows()[1].1.abbr, "CA");
    }
}
