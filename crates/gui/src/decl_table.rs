//! The declarations as the SIMATIC editor shows them: a table of name,
//! type, initial value and comment, the sections and structures folding.
//! The rows come from the same text the declaration editor shows.

use gpui_kit::*;
use sclbench_cli::project::view::{DeclRow, declaration_rows};
use std::collections::HashSet;

#[derive(Default)]
pub struct DeclTable {
    pub(crate) rows: Vec<DeclRow>,
    /// Rows whose members are folded away, by row index.
    pub(crate) folded: HashSet<usize>,
    /// Where the list is scrolled, so a row can be brought into view.
    pub scroll: UniformListScrollHandle,
}

impl DeclTable {
    /// Reads the rows of `text`; the folding stays while the rows do.
    pub fn set_text(&mut self, text: &str) {
        let rows = declaration_rows(text);
        if rows != self.rows {
            self.rows = rows;
            self.folded.clear();
        }
    }

    /// The name path of row `ix` from its declaration down
    /// (`job.busy`), as the name layer shows a member; none for a section.
    pub fn path(&self, ix: usize) -> Option<String> {
        let row = self.rows.get(ix)?;
        if row.depth == 0 {
            return None;
        }
        let mut names = vec![row.name.as_str()];
        let mut depth = row.depth;
        for above in self.rows[..ix].iter().rev() {
            if depth == 1 {
                break;
            }
            if above.depth < depth {
                names.push(&above.name);
                depth = above.depth;
            }
        }
        names.reverse();
        Some(names.join("."))
    }

    /// The row declaring `path` (`job.busy`).
    pub fn row_of(&self, path: &str) -> Option<usize> {
        (0..self.rows.len()).find(|&ix| self.path(ix).as_deref() == Some(path))
    }

    /// Unfolds the rows holding row `ix` and scrolls the list to it.
    pub fn reveal(&mut self, ix: usize) {
        let Some(row) = self.rows.get(ix) else {
            return;
        };
        let mut depth = row.depth;
        for above in (0..ix).rev() {
            if self.rows[above].depth < depth {
                self.folded.remove(&above);
                depth = self.rows[above].depth;
            }
        }
        if let Some(at) = self.visible().iter().position(|&v| v == ix) {
            self.scroll.scroll_to_item(at, ScrollStrategy::Center);
        }
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// The indices of the rows not inside a folded row.
    pub fn visible(&self) -> Vec<usize> {
        let mut visible = Vec::new();
        let mut hidden_below: Option<usize> = None;
        for (ix, row) in self.rows.iter().enumerate() {
            if let Some(depth) = hidden_below {
                if row.depth > depth {
                    continue;
                }
                hidden_below = None;
            }
            visible.push(ix);
            if self.folded.contains(&ix) {
                hidden_below = Some(row.depth);
            }
        }
        visible
    }

    pub fn toggle(&mut self, ix: usize) {
        if !self.folded.remove(&ix) {
            self.folded.insert(ix);
        }
    }
}

pub(crate) const ROW_HEIGHT: f32 = 22.;
pub(crate) const NAME_WIDTH: f32 = 300.;
pub(crate) const TYPE_WIDTH: f32 = 260.;
pub(crate) const INITIAL_WIDTH: f32 = 150.;

#[cfg(test)]
mod tests {
    use super::DeclTable;

    #[test]
    fn folding_hides_the_rows_below() {
        let mut table = DeclTable::default();
        table.set_text(
            "VAR\n s : STRUCT\n  a : INT;\n  t : STRUCT\n   b : INT;\n  END_STRUCT;\n END_STRUCT;\n \
             n : INT;\nEND_VAR\nVAR_TEMP\n x : INT;\nEND_VAR",
        );
        // VAR, s, a, t, b, n, VAR_TEMP, x
        let cases: &[(&[usize], &[usize])] = &[
            (&[], &[0, 1, 2, 3, 4, 5, 6, 7]),
            (&[3], &[0, 1, 2, 3, 5, 6, 7]),
            (&[1], &[0, 1, 5, 6, 7]),
            (&[0], &[0, 6, 7]),
        ];
        for (folded, visible) in cases {
            table.folded = folded.iter().copied().collect();
            assert_eq!(table.visible(), *visible, "{folded:?}");
        }
        table.set_text("VAR\n x : INT;\nEND_VAR");
        assert!(table.folded.is_empty());
    }

    #[test]
    fn a_row_shown_from_elsewhere_is_unfolded() {
        let mut table = DeclTable::default();
        table.set_text(
            "VAR\n s : STRUCT\n  a : INT;\n  t : STRUCT\n   b : INT;\n  END_STRUCT;\n END_STRUCT;\n \
             n : INT;\nEND_VAR",
        );
        // VAR, s, a, t, b, n
        assert_eq!(table.row_of("s.t.b"), Some(4));
        assert_eq!(table.row_of("b"), None);
        table.folded = [0, 1, 3].into_iter().collect();
        table.reveal(4);
        assert_eq!(table.visible(), [0, 1, 2, 3, 4, 5]);
        table.folded = [0, 1].into_iter().collect();
        table.reveal(5);
        assert_eq!(table.visible(), [0, 1, 5]);
    }

    #[test]
    fn a_row_has_the_name_path_from_its_declaration() {
        let mut table = DeclTable::default();
        table.set_text(
            "VAR\n s : STRUCT\n  a : INT;\n  t : STRUCT\n   b : INT;\n  END_STRUCT;\n END_STRUCT;\n \
             n : INT;\nEND_VAR\nVAR_TEMP\n x : INT;\nEND_VAR",
        );
        // VAR, s, a, t, b, n, VAR_TEMP, x
        let want = [
            None,
            Some("s"),
            Some("s.a"),
            Some("s.t"),
            Some("s.t.b"),
            Some("n"),
            None,
            Some("x"),
        ];
        for (ix, want) in want.into_iter().enumerate() {
            assert_eq!(table.path(ix).as_deref(), want, "row {ix}");
        }
    }
}
