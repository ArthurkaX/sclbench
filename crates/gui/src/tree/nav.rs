//! The keyboard over the tree, as the Explorer of SIMATIC Manager takes it:
//! up and down move, right opens a folder or goes into it, left closes it or
//! goes up to the folder above, Enter opens what the row is.

use super::Row;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Up,
    Down,
    Left,
    Right,
    Home,
    End,
    Enter,
}

impl Key {
    /// The key of a keystroke's name, as gpui spells it.
    pub fn of(name: &str) -> Option<Self> {
        Some(match name {
            "up" => Key::Up,
            "down" => Key::Down,
            "left" => Key::Left,
            "right" => Key::Right,
            "home" => Key::Home,
            "end" => Key::End,
            "enter" => Key::Enter,
            _ => return None,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    Select(usize),
    /// Opens or closes the folder of this id.
    Fold {
        id: String,
        open: bool,
    },
    /// Opens the block, source or symbol table of this row.
    Activate(usize),
    Nothing,
}

/// What `key` does on `rows` with row `at` selected. `foldable` is false
/// while a filter shows every folder open: left and right only move then.
pub fn step(rows: &[Row], at: Option<usize>, key: Key, foldable: bool) -> Step {
    let last = rows.len().checked_sub(1);
    let Some(at) = at.filter(|at| *at < rows.len()) else {
        return match (key, last) {
            (_, None) => Step::Nothing,
            (Key::Up | Key::End, Some(last)) => Step::Select(last),
            _ => Step::Select(0),
        };
    };
    let row = &rows[at];
    let fold = |open| Step::Fold {
        id: row.id.clone(),
        open,
    };
    match key {
        Key::Up => Step::Select(at.saturating_sub(1)),
        Key::Down => Step::Select((at + 1).min(rows.len() - 1)),
        Key::Home => Step::Select(0),
        Key::End => Step::Select(rows.len() - 1),
        Key::Left if foldable && row.folder && row.open => fold(false),
        Key::Left => row.parent.map_or(Step::Nothing, Step::Select),
        Key::Right if foldable && row.folder && !row.open => fold(true),
        Key::Right => match rows.get(at + 1) {
            Some(next) if next.parent == Some(at) => Step::Select(at + 1),
            _ => Step::Nothing,
        },
        Key::Enter if row.folder && foldable => fold(!row.open),
        Key::Enter if row.folder => Step::Nothing,
        Key::Enter => Step::Activate(at),
    }
}
