//! The conflict window's keys and choices, without a window: a row per conflict, open until a side
//! is chosen. D, S and K choose the disk, STEP 7 or a skip for the selected row and go on to the
//! next open one (as cds-text-sync's Settle); with Shift they choose it for every row. ↑↓ (Home,
//! End) select, F opens the selected row's diff, Enter applies once every row has its side (else
//! it selects the first open row), Esc cancels: every conflict skipped.

use s7daemon::ops::Resolution;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    Open,
    Disk,
    Step7,
    Skip,
}

impl Choice {
    pub fn resolution(self) -> Resolution {
        match self {
            Choice::Disk => Resolution::Disk,
            Choice::Step7 => Resolution::Step7,
            Choice::Open | Choice::Skip => Resolution::Skip,
        }
    }

    /// The row's mark at its right.
    pub fn mark(self) -> &'static str {
        match self {
            Choice::Open => "?",
            Choice::Disk => "disk",
            Choice::Step7 => "STEP 7",
            Choice::Skip => "skip",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Up,
    Down,
    Home,
    End,
    Enter,
    Esc,
    /// A letter, upper case; `shift` held.
    Char {
        c: char,
        shift: bool,
    },
}

impl Key {
    /// A key as gpui names it (`Keystroke::key`), with Shift.
    pub fn from_name(name: &str, shift: bool) -> Option<Key> {
        Some(match name {
            "up" => Key::Up,
            "down" => Key::Down,
            "home" => Key::Home,
            "end" => Key::End,
            "enter" => Key::Enter,
            "escape" => Key::Esc,
            _ => {
                let mut chars = name.chars();
                let c = chars.next()?;
                if chars.next().is_some() || !c.is_ascii_alphabetic() {
                    return None;
                }
                Key::Char {
                    c: c.to_ascii_uppercase(),
                    shift,
                }
            }
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Ignored,
    Redraw,
    /// The selected row's texts in the diff program.
    OpenDiff(usize),
    OpenEditor(usize),
    /// Every row's side: the run goes on with them.
    Apply(Vec<Resolution>),
    /// Every conflict skipped.
    Cancel,
}

pub struct Choices {
    pub rows: Vec<Choice>,
    pub selected: usize,
}

impl Choices {
    pub fn new(n: usize) -> Choices {
        Choices {
            rows: vec![Choice::Open; n],
            selected: 0,
        }
    }

    pub fn open(&self) -> usize {
        self.rows.iter().filter(|c| **c == Choice::Open).count()
    }

    /// Apply is offered once no row is open.
    pub fn complete(&self) -> bool {
        !self.rows.is_empty() && self.open() == 0
    }

    /// The next open row after the selected one, around the end; the selected one when none.
    fn next_open(&self) -> usize {
        let n = self.rows.len();
        (1..=n)
            .map(|d| (self.selected + d) % n)
            .find(|&i| self.rows[i] == Choice::Open)
            .unwrap_or(self.selected)
    }

    /// `choice` for the selected row, then on to the next open one.
    pub fn settle(&mut self, choice: Choice) -> Outcome {
        if let Some(row) = self.rows.get_mut(self.selected) {
            *row = choice;
            self.selected = self.next_open();
            Outcome::Redraw
        } else {
            Outcome::Ignored
        }
    }

    /// `choice` for every row (the "all to …" buttons, Shift with the letter).
    pub fn all(&mut self, choice: Choice) -> Outcome {
        self.rows.fill(choice);
        Outcome::Redraw
    }

    /// A row clicked or reached by the keys.
    pub fn select(&mut self, i: usize) -> Outcome {
        if i < self.rows.len() && i != self.selected {
            self.selected = i;
            Outcome::Redraw
        } else {
            Outcome::Ignored
        }
    }

    pub fn apply(&mut self) -> Outcome {
        if self.complete() {
            Outcome::Apply(self.rows.iter().map(|c| c.resolution()).collect())
        } else {
            match self.rows.iter().position(|c| *c == Choice::Open) {
                Some(i) => self.select(i),
                None => Outcome::Ignored,
            }
        }
    }

    pub fn press(&mut self, key: Key) -> Outcome {
        let n = self.rows.len();
        if n == 0 {
            return if key == Key::Esc {
                Outcome::Cancel
            } else {
                Outcome::Ignored
            };
        }
        match key {
            Key::Up => self.select((self.selected + n - 1) % n),
            Key::Down => self.select((self.selected + 1) % n),
            Key::Home => self.select(0),
            Key::End => self.select(n - 1),
            Key::Enter => self.apply(),
            Key::Esc => Outcome::Cancel,
            Key::Char { c, shift } => {
                let choice = match c {
                    'D' => Choice::Disk,
                    'S' => Choice::Step7,
                    'K' => Choice::Skip,
                    'F' if !shift => return Outcome::OpenDiff(self.selected),
                    'E' if !shift => return Outcome::OpenEditor(self.selected),
                    'A' if !shift => return self.apply(),
                    _ => return Outcome::Ignored,
                };
                if shift {
                    self.all(choice)
                } else {
                    self.settle(choice)
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Choice::*;

    fn ch(c: char) -> Key {
        Key::Char { c, shift: false }
    }

    fn shift(c: char) -> Key {
        Key::Char { c, shift: true }
    }

    #[test]
    fn keys_from_gpui() {
        let table = [
            ("up", false, Some(Key::Up)),
            ("end", false, Some(Key::End)),
            ("escape", false, Some(Key::Esc)),
            ("d", false, Some(ch('D'))),
            ("s", true, Some(shift('S'))),
            ("1", false, None),
            ("f5", false, None),
        ];
        for (name, sh, want) in table {
            assert_eq!(Key::from_name(name, sh), want, "{name}");
        }
    }

    #[test]
    fn a_choice_moves_on_to_the_next_open_row() {
        let mut m = Choices::new(3);
        // (key, rows after it, the row selected after it, outcome)
        let table: [(Key, [Choice; 3], usize, Outcome); 8] = [
            (Key::Enter, [Open, Open, Open], 0, Outcome::Ignored),
            (ch('D'), [Disk, Open, Open], 1, Outcome::Redraw),
            (Key::Down, [Disk, Open, Open], 2, Outcome::Redraw),
            (ch('K'), [Disk, Open, Skip], 1, Outcome::Redraw),
            (Key::Up, [Disk, Open, Skip], 0, Outcome::Redraw),
            // Enter with a row open selects it
            (Key::Enter, [Disk, Open, Skip], 1, Outcome::Redraw),
            (ch('S'), [Disk, Step7, Skip], 1, Outcome::Redraw),
            (
                Key::Enter,
                [Disk, Step7, Skip],
                1,
                Outcome::Apply(vec![Resolution::Disk, Resolution::Step7, Resolution::Skip]),
            ),
        ];
        for (i, (key, rows, selected, outcome)) in table.into_iter().enumerate() {
            assert_eq!(m.press(key), outcome, "step {i}");
            assert_eq!(
                (m.rows.as_slice(), m.selected),
                (&rows[..], selected),
                "step {i}"
            );
        }
    }

    #[test]
    fn all_at_once_and_the_ways_out() {
        let mut m = Choices::new(2);
        assert!(!m.complete());
        assert_eq!(m.press(shift('D')), Outcome::Redraw);
        assert_eq!(m.rows, [Disk, Disk]);
        assert!(m.complete());
        assert_eq!(m.press(shift('S')), Outcome::Redraw);
        assert_eq!(m.rows, [Step7, Step7]);
        assert_eq!(m.press(ch('D')), Outcome::Redraw);
        // no row open: the selection stays
        assert_eq!((m.rows.as_slice(), m.selected), (&[Disk, Step7][..], 0));
        assert_eq!(
            m.press(ch('A')),
            Outcome::Apply(vec![Resolution::Disk, Resolution::Step7])
        );
        assert_eq!(m.press(ch('F')), Outcome::OpenDiff(0));
        assert_eq!(m.press(Key::End), Outcome::Redraw);
        assert_eq!(m.press(ch('F')), Outcome::OpenDiff(1));
        assert_eq!(m.press(ch('Z')), Outcome::Ignored);
        assert_eq!(m.press(Key::Esc), Outcome::Cancel);
        assert_eq!(Choices::new(0).press(Key::Esc), Outcome::Cancel);
        assert_eq!(Choices::new(0).press(Key::Enter), Outcome::Ignored);
    }

    #[test]
    fn marks_and_answers() {
        let table = [
            (Open, "?", Resolution::Skip),
            (Disk, "disk", Resolution::Disk),
            (Step7, "STEP 7", Resolution::Step7),
            (Skip, "skip", Resolution::Skip),
        ];
        for (c, mark, r) in table {
            assert_eq!((c.mark(), c.resolution()), (mark, r));
        }
    }
}
