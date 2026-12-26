//! Naming variables in the window: a declaration row is renamed with F2 or
//! a double click, the name checked as `sclbench rename` checks it and
//! taken at once (the user gives it); the agents' proposals are decided in
//! the proposals view ([`crate::proposals`]). A renamed row shows the name it had.
//! Every change opens the project again, so the code, the callers and the
//! instance DBs show it.

use crate::tree::{BlockKey, locate};
use gpui_kit::component::input::InputState;
use gpui_kit::*;
use sclbench_cli::project::view::{NameRow, NameStatus, ProjectView, Variable};
use std::collections::BTreeSet;

/// A variable being renamed: its program, block and positional name.
#[derive(Clone, Debug)]
pub struct Target {
    pub program: usize,
    pub block: String,
    pub var: String,
    pub shown: String,
}

pub struct NameState {
    /// The variables of the selected block, as the layer names them.
    pub vars: Vec<Variable>,
    /// The names taken, to say who gave a name.
    pub taken: Vec<NameRow>,
    pub proposals: Vec<NameRow>,
    pub target: Option<Target>,
    pub input: Entity<InputState>,
    /// Why the name was refused, or why the store could not be read.
    pub error: Option<String>,
    /// The declaration row F2 renames.
    pub row: Option<usize>,
    pub focus: FocusHandle,
    pub(crate) _input: Subscription,
}

impl NameState {
    pub(crate) fn read_layer(&mut self, project: &ProjectView) {
        let read = project
            .names(NameStatus::Accepted)
            .and_then(|taken| Ok((taken, project.names(NameStatus::Proposed)?)));
        match read {
            Ok((taken, proposals)) => {
                self.taken = taken;
                self.proposals = proposals;
            }
            Err(error) => self.error = Some(error),
        }
    }

    /// Who gave the name variable `v` of `block` shows, `user` or `agent`.
    pub fn given_by(&self, program: &str, block: &str, v: &Variable) -> Option<&'static str> {
        self.taken
            .iter()
            .rev()
            .find(|row| {
                row.var.program == program && row.var.block == block && row.var.var == v.var
            })
            .map(|row| row.source.code())
    }
}

/// What a decision changed, for the lifter: the blocks named, or everything.
#[derive(Debug, PartialEq, Eq)]
pub enum Changed {
    All,
    /// Program id and block name (`FB20`) of the variables whose shown name
    /// is another now.
    Blocks(BTreeSet<(String, String)>),
}

/// More changed blocks than this: finding each one's callers costs more
/// than lifting the lot again.
pub(crate) const FEW_BLOCKS: usize = 24;

impl Changed {
    /// What new proposals change: no text, but in the preview, which shows
    /// them.
    pub fn by_proposals(preview: bool) -> Changed {
        match preview {
            true => Changed::All,
            false => Changed::Blocks(BTreeSet::new()),
        }
    }

    /// What the decided `rows` change. A name accepted changes what is
    /// shown; one rejected only in the preview, which showed it. A name of
    /// a DB member or a symbol shows in every block that reads it.
    pub fn of(rows: &[NameRow], preview: bool) -> Changed {
        let mut blocks = BTreeSet::new();
        for row in rows {
            if row.status != NameStatus::Accepted && !preview {
                continue;
            }
            let block = &row.var.block;
            if !is_code_block(block) {
                return Changed::All;
            }
            // A static or an output of an FB shows in every block reading its
            // instance DB, not only in its callers: no index of those readers
            // exists, so a name in an FB lifts everything again.
            if block.starts_with("FB") {
                return Changed::All;
            }
            blocks.insert((row.var.program.clone(), block.clone()));
        }
        Changed::Blocks(blocks)
    }
}

/// `FC12`, `FB3`: the blocks the lifter reads, not `DB5` or `SYMBOLS`.
pub(crate) fn is_code_block(name: &str) -> bool {
    let digits = name.strip_prefix("FC").or_else(|| name.strip_prefix("FB"));
    digits.is_some_and(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit()))
}

/// The entries whose lifted text shows another name after `changed`: the
/// blocks themselves and the blocks calling them (the call shows the formal's name). `None`: all of them.
pub(crate) fn affected(project: &ProjectView, changed: &Changed) -> Option<Vec<BlockKey>> {
    let Changed::Blocks(blocks) = changed else {
        return None;
    };
    if blocks.len() > FEW_BLOCKS {
        return None;
    }
    let mut keys = Vec::new();
    for (program, block) in blocks {
        keys.extend(locate(project, program, block));
        let Some(view) = project.programs.iter().find(|p| p.id() == *program) else {
            continue;
        };
        // Always the callers: a parameter rejected in the preview is no
        // longer named in the project opened after the decision, so its
        // state cannot tell whether the call showed the name before.
        for site in view.callers(block) {
            keys.extend(locate(project, program, &site.caller));
        }
    }
    keys.sort_by_key(|k| (k.program, k.entry));
    keys.dedup();
    Some(keys)
}

#[cfg(test)]
mod tests {
    use super::{Changed, is_code_block};
    use sclbench_cli::project::view::{NameRow, NameSource, NameStatus};
    use sclbench_db::VarRef;

    fn row(block: &str, status: NameStatus) -> NameRow {
        NameRow {
            id: 1,
            var: VarRef {
                program: "p1".into(),
                block: block.into(),
                var: "STAT0".into(),
            },
            name: "n".into(),
            comment: String::new(),
            why: String::new(),
            source: NameSource::Agent,
            status,
            data_type: String::new(),
            at: String::new(),
            superseded_by: None,
        }
    }

    fn blocks(list: &[&str]) -> Changed {
        Changed::Blocks(
            list.iter()
                .map(|b| ("p1".to_owned(), (*b).to_owned()))
                .collect(),
        )
    }

    /// Names of FCs and FBs change those blocks only; a DB member or a
    /// symbol shows in any block; a rejection shows only in the preview.
    #[test]
    fn a_decision_changes_the_blocks_whose_names_it_took() {
        let accepted = NameStatus::Accepted;
        let rejected = NameStatus::Rejected;
        let cases = [
            (
                vec![row("FC20", accepted), row("FC3", accepted)],
                false,
                blocks(&["FC20", "FC3"]),
            ),
            (vec![row("FC20", rejected)], false, blocks(&[])),
            (vec![row("FC20", rejected)], true, blocks(&["FC20"])),
            // an FB's static or output is read through its instance DB
            (vec![row("FB20", accepted)], false, Changed::All),
            (vec![row("FB20", rejected)], true, Changed::All),
            (vec![row("FB20", rejected)], false, blocks(&[])),
            (
                vec![row("FC20", accepted), row("DB5", accepted)],
                false,
                Changed::All,
            ),
            (vec![row("SYMBOLS", accepted)], false, Changed::All),
            (vec![row("SYMBOLS", rejected)], false, blocks(&[])),
        ];
        for (rows, preview, want) in cases {
            assert_eq!(Changed::of(&rows, preview), want);
        }
    }

    #[test]
    fn only_fcs_and_fbs_are_code_blocks() {
        for (name, want) in [
            ("FB1", true),
            ("FC12", true),
            ("FB", false),
            ("DB5", false),
            ("SYMBOLS", false),
            ("FBX", false),
        ] {
            assert_eq!(is_code_block(name), want, "{name}");
        }
    }
}
