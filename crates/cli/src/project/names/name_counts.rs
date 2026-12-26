//! How the variables of a block stand with their names, counted one way for
//! `sclbench status` and the export's `INDEX.md`: each variable is in one
//! class, so the classes add up to the block's variables and the two
//! reports say the same numbers.
//!
//! The variables are the ones the project shows under its accepted names
//! and the proposals waiting that today's checks take (`ProjectView::
//! open_proposed`), with the members a formal names marked (`named_by`).

use super::super::variables::Variable;
use sclbench_db::{NameRow, NameStatus};
use std::collections::BTreeSet;

/// Where a variable's name stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Standing {
    /// Under its positional name with no proposal the checks take: what is
    /// left to name.
    Positional,
    /// A proposal waiting gives the name shown.
    Proposed,
    /// An accepted name.
    Accepted,
    /// A member of a STRUCT passed whole to a formal: S7-SCL calls it as
    /// that formal's member is called, so its name is given there and a
    /// name of its own is refused.
    Inherited,
    /// The project's own declaration text names it, or it keeps its name
    /// (an FC's `RET_VAL`).
    Own,
}

/// The variables of a block, or of many, by [`Standing`].
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub struct Counts {
    pub variables: usize,
    pub positional: usize,
    pub proposed: usize,
    pub accepted: usize,
    pub inherited: usize,
    pub own: usize,
}

impl Counts {
    pub fn add(&mut self, standing: Standing) {
        self.variables += 1;
        *match standing {
            Standing::Positional => &mut self.positional,
            Standing::Proposed => &mut self.proposed,
            Standing::Accepted => &mut self.accepted,
            Standing::Inherited => &mut self.inherited,
            Standing::Own => &mut self.own,
        } += 1;
    }

    pub fn sum(&mut self, other: &Counts) {
        self.variables += other.variables;
        self.positional += other.positional;
        self.proposed += other.proposed;
        self.accepted += other.accepted;
        self.inherited += other.inherited;
        self.own += other.own;
    }

    /// `positional 3, proposed 10, accepted 5, inherited 0, own 2`.
    pub fn classes(&self) -> String {
        format!(
            "positional {}, proposed {}, accepted {}, inherited {}, own {}",
            self.positional, self.proposed, self.accepted, self.inherited, self.own
        )
    }
}

/// The names of the layer of one program, to tell a name shown apart.
pub struct Layer {
    /// (block, positional name, name) of the proposals waiting.
    waiting: BTreeSet<(String, String, String)>,
    /// The same of the accepted names.
    accepted: BTreeSet<(String, String, String)>,
}

impl Layer {
    pub fn of(rows: &[NameRow], program: &str) -> Self {
        let of = |status: NameStatus| {
            rows.iter()
                .filter(|r| r.status == status && r.var.program == program)
                .map(|r| (r.var.block.clone(), r.var.var.clone(), r.name.clone()))
                .collect()
        };
        Layer {
            waiting: of(NameStatus::Proposed),
            accepted: of(NameStatus::Accepted),
        }
    }

    /// Where variable `v` of `block` stands. A member a formal names is
    /// inherited first, whatever it shows; then the name shown is a
    /// proposal's, an accepted one, the positional one or the project's.
    pub fn standing(&self, block: &str, v: &Variable) -> Standing {
        if v.named_by.is_some() {
            return Standing::Inherited;
        }
        let key = (block.to_owned(), v.var.clone(), v.shown_leaf().to_owned());
        if self.waiting.contains(&key) {
            Standing::Proposed
        } else if self.accepted.contains(&key) {
            Standing::Accepted
        } else if v.is_unnamed() {
            Standing::Positional
        } else {
            Standing::Own
        }
    }

    /// The variables of `block` by standing.
    pub fn counts(&self, block: &str, vars: &[Variable]) -> Counts {
        let mut counts = Counts::default();
        for v in vars {
            counts.add(self.standing(block, v));
        }
        counts
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sclbench_db::{NameSource, VarRef};

    fn var(var: &str, name: &str) -> Variable {
        Variable {
            var: var.into(),
            section: "VAR",
            declared: var.into(),
            name: name.into(),
            ty: "INT".into(),
            named_by: None,
        }
    }

    fn row(var: &str, name: &str, status: NameStatus) -> NameRow {
        NameRow {
            id: 1,
            var: VarRef {
                program: "P".into(),
                block: "FB1".into(),
                var: var.into(),
            },
            name: name.into(),
            comment: String::new(),
            why: String::new(),
            source: NameSource::Agent,
            status,
            at: String::new(),
            superseded_by: None,
            data_type: String::new(),
        }
    }

    /// One variable of each class, and the classes add up: a proposal the
    /// checks refused shows no name, so its variable is still positional;
    /// a member a formal names is inherited though it shows that name.
    #[test]
    fn every_variable_is_counted_once() {
        let rows = [
            row("STAT1", "Speed", NameStatus::Proposed),
            row("STAT2", "Level", NameStatus::Accepted),
            row("STAT3", "En", NameStatus::Proposed),
            row("STAT9", "Other", NameStatus::Proposed),
        ];
        let mut result = var("RET_VAL", "RET_VAL");
        result.section = "RETURN";
        let mut member = var("STAT4.STAT5", "STAT4.Start");
        member.named_by = Some("IN0 of STAT7".into());
        let mut declared = var("STAT6", "Pressure");
        declared.declared = "Pressure".into();
        let vars = [
            var("STAT1", "Speed"),
            var("STAT2", "Level"),
            var("STAT3", "STAT3"),
            member,
            declared,
            result,
        ];
        let layer = Layer::of(&rows, "P");
        let counts = layer.counts("FB1", &vars);
        assert_eq!(
            counts,
            Counts {
                variables: 6,
                positional: 1,
                proposed: 1,
                accepted: 1,
                inherited: 1,
                own: 2,
            }
        );
        assert_eq!(
            counts.classes(),
            "positional 1, proposed 1, accepted 1, inherited 1, own 2"
        );
        // another program's rows name nothing here
        assert_eq!(Layer::of(&rows, "Q").counts("FB1", &vars).accepted, 0);
    }
}
