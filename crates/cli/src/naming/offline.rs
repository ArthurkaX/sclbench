//! `sclbench names-from PLANT.sclb OFFLINE`: the names the plant's offline
//! project gives the variables of the blocks kept in the store, entered as
//! proposals of the name layer. An upload lost the authors' names and keeps
//! the positional ones of its interface record; the offline block of equal
//! kind and number whose interface still matches holds the same variables,
//! so its declaration text names them (`project::offline_names`).
//!
//! Every name is proposed, never accepted: the offline declaration is
//! evidence of the authors' intent, and the reviewer decides whether the
//! variable it declares is the one the upload's code handles — the blocks
//! whose code differs get their names too, marked in the row's why. A
//! variable with a proposal waiting already is left as it is, so a second
//! run stores nothing; so is one whose variable the offline project names
//! as the store does.

use super::{failure, open};
use crate::{
    exit::Failure,
    project::{
        name_check,
        names::{
            Names,
            several::{self, Alternative},
        },
        offline_names::{self, Candidate, UsedPair},
        scope_variables::variables,
        variables::{Variable, scope},
    },
};
use sclbench_db::{NameRow, NameSource, NameStatus, NewName, VarRef};
use std::{collections::BTreeMap, path::Path};

/// What `names-from` is told.
pub struct Request<'a> {
    /// The .sclb whose name layer takes the names.
    pub project: &'a Path,
    /// The offline projects: a block folder of the store itself, or a
    /// project folder or `.sclb`, `PATH:FOLDER` (`offline_names::donors`);
    /// several are merged block by block.
    pub offline: &'a [String],
    /// Block folder id of the store; needed when it has several.
    pub folder: Option<&'a str>,
    /// Only these blocks (`DB4`); every block when empty.
    pub blocks: &'a [String],
    /// Match a donor's DB members by offsets and types (a backup before a
    /// take whose layout replaced the project's structure), not by an equal
    /// interface.
    pub layout: bool,
    /// Also propose the donor symbol table's I/Q/PI/PQ rows: another
    /// plant's wiring is no evidence for this one's, so off by default.
    pub with_io: bool,
    /// Report what would be proposed and change nothing.
    pub dry_run: bool,
    pub json: bool,
}

/// `sclbench names-from`.
pub fn run(request: &Request<'_>) -> Result<(), Failure> {
    if request.layout && request.offline.len() > 1 {
        return Err(Failure::input("--layout takes one OFFLINE"));
    }
    let mut store = open(request.project)?;
    let scope = scope(request.project, request.folder)?;
    let rows = store.names(None).map_err(failure)?;
    let blocks = crate::project::project_blocks(&scope.project, Some(&scope.program))
        .map_err(|e| Failure::input(e.message()))?;
    let mut donors = Vec::with_capacity(request.offline.len());
    let mut seen: BTreeMap<offline_names::DonorId, String> = BTreeMap::new();
    for spec in request.offline {
        let donor = offline_names::donors_at(&scope.project, spec, request.project)?;
        if let Some(first) = seen.get(&donor.identity) {
            return Err(Failure::input(format!(
                "{spec}: donor given twice (same resolved path and folder as {first})"
            )));
        }
        seen.insert(donor.identity.clone(), spec.clone());
        donors.push(donor);
    }
    let wanted = |block: &str| {
        request.blocks.is_empty() || request.blocks.iter().any(|b| b.eq_ignore_ascii_case(block))
    };
    let accepted = Names::of_rows(&rows, &scope.program, &[NameStatus::Accepted]);
    let waiting = waits(&rows, &scope.program);
    let (picked, pair_list, alternatives) = if donors.len() == 1 {
        let donor = &donors[0];
        let (mut found, mut pairs) = if request.layout {
            let mut found =
                offline_names::layout_candidates(&blocks, &donor.blocks, &donor.udts, &donor.table);
            let regular = offline_names::found(&blocks, &donor.blocks, &donor.udts, &donor.table);
            found.extend(
                regular
                    .candidates
                    .into_iter()
                    .filter(|c| !c.block.to_ascii_uppercase().starts_with("DB")),
            );
            let pairs = regular
                .pairs
                .into_iter()
                .filter(|p| !p.block.to_ascii_uppercase().starts_with("DB"))
                .collect();
            (found, pairs)
        } else {
            let result = offline_names::found(&blocks, &donor.blocks, &donor.udts, &donor.table);
            (result.candidates, result.pairs)
        };
        if !request.with_io {
            found.retain(|candidate| !candidate.is_io_symbol());
        }
        found.retain(|candidate| wanted(&candidate.block));
        pairs.retain(|pair| wanted(&pair.block));
        (
            found.into_iter().map(|c| (c, 0)).collect::<Vec<_>>(),
            pairs.into_iter().map(|p| (p, 0)).collect::<Vec<_>>(),
            BTreeMap::new(),
        )
    } else {
        let mut inputs: Vec<several::Donor> = donors
            .iter()
            .map(|donor| several::Donor {
                label: donor.label.clone(),
                found: offline_names::found(&blocks, &donor.blocks, &donor.udts, &donor.table),
            })
            .collect();
        if !request.with_io {
            for input in &mut inputs {
                input.found.candidates.retain(|c| !c.is_io_symbol());
            }
        }
        let merged = several::merge(&blocks, &inputs);
        let chosen = merged
            .chosen
            .into_iter()
            .filter(|c| wanted(&c.candidate.block))
            .map(|c| (c.candidate, c.donor));
        let pairs = merged
            .pairs
            .into_iter()
            .filter(|p| wanted(&p.pair.block))
            .map(|p| (p.pair, p.donor));
        let mut alternatives = merged.alternatives;
        alternatives.retain(|block, _| wanted(block));
        (
            chosen.collect::<Vec<_>>(),
            pairs.collect::<Vec<_>>(),
            alternatives,
        )
    };
    let labels: Vec<&str> = donors.iter().map(|d| d.label.as_str()).collect();
    let mut report = Report {
        pairs: pair_list
            .into_iter()
            .map(|(pair, donor)| ReportPair {
                pair,
                label: labels[donor].to_owned(),
            })
            .collect(),
        ..Report::default()
    };
    let mut lists: BTreeMap<String, Result<Vec<Variable>, String>> = BTreeMap::new();
    for (candidate, donor) in picked {
        let label = labels[donor];
        let list = lists.entry(candidate.block.clone()).or_insert_with(|| {
            variables(&scope, &candidate.block, &accepted).map_err(|e| e.message())
        });
        let list = match list {
            Ok(list) => {
                // a symbol the offline table names and this program's does
                // not is still a symbol of the program's code: `rename` and
                // `io import` admit one the same way
                crate::project::globals::admit_symbol(list, &candidate.block, &candidate.var);
                list
            }
            Err(why) => {
                report.skip(&candidate, why.clone(), label);
                continue;
            }
        };
        match take(&candidate, list, &accepted, &waiting) {
            Taken::Already => report.already(&candidate, label),
            Taken::Refused(why) => report.refuse(&candidate, why, label),
            Taken::New => {
                if !request.dry_run {
                    let var = VarRef {
                        program: scope.program.clone(),
                        block: candidate.block.clone(),
                        var: candidate.var.clone(),
                    };
                    let why = why_of(&candidate, label);
                    store
                        .propose(&new_name(&var, &candidate, &why))
                        .map_err(failure)?;
                }
                report.propose(&candidate, label);
            }
        }
    }
    for (block, list) in alternatives {
        if let Some(line) = report.lines.get_mut(&block) {
            line.alternatives = list;
        }
    }
    report.print(request)
}

/// The row of `candidate` the store takes, `var` being its reference.
fn new_name<'a>(var: &'a VarRef, candidate: &'a Candidate, why: &'a str) -> NewName<'a> {
    NewName {
        var,
        name: &candidate.name,
        comment: &candidate.comment,
        why,
        source: NameSource::Offline,
        data_type: "",
    }
}

/// What became of one name.
enum Taken {
    New,
    /// The variable has the name already, or a proposal of it waits.
    Already,
    Refused(String),
}

/// Whether `candidate` can be stored.
fn take(
    candidate: &Candidate,
    list: &[Variable],
    accepted: &Names,
    waiting: &BTreeMap<(String, String), Vec<String>>,
) -> Taken {
    let Some(var) = list.iter().find(|v| v.var == candidate.var) else {
        return Taken::Refused(format!(
            "{} is no variable of the block now (the interface record changed)",
            candidate.var
        ));
    };
    match accepted.layer_name(&candidate.block, &candidate.var) {
        Some(name) if name == candidate.name => return Taken::Already,
        Some(name) => {
            return Taken::Refused(format!(
                "'{name}' is its name already; the offline project's '{}' is not proposed",
                candidate.name
            ));
        }
        None => {}
    }
    // the text a block kept (an upload's stub, a DB compiled from SCL)
    // names it too; the layer's name is what a reader shows instead, so the
    // offline name is proposed over it
    if var.shown_leaf() == candidate.name {
        return Taken::Already;
    }
    let key = (candidate.block.clone(), candidate.var.clone());
    match waiting.get(&key) {
        Some(names) if names.contains(&candidate.name) => return Taken::Already,
        Some(names) => {
            let names = names
                .iter()
                .map(|name| format!("'{name}'"))
                .collect::<Vec<_>>()
                .join(", ");
            return Taken::Refused(format!(
                "{names} waits for it already; the reviewer decides between them"
            ));
        }
        None => {}
    }
    name_check::refusal(&candidate.name, var, list).map_or(Taken::New, Taken::Refused)
}

/// The names waiting for each variable of `program`, by block and
/// positional name.
fn waits(rows: &[NameRow], program: &str) -> BTreeMap<(String, String), Vec<String>> {
    let mut waiting: BTreeMap<(String, String), Vec<String>> = BTreeMap::new();
    for row in rows
        .iter()
        .filter(|row| row.status == NameStatus::Proposed && row.var.program == program)
    {
        waiting
            .entry((row.var.block.clone(), row.var.var.clone()))
            .or_default()
            .push(row.name.clone());
    }
    waiting
}

/// Why a block's names come from the offline project.
fn why_of(candidate: &Candidate, label: &str) -> String {
    if candidate.symbol_table {
        return format!("offline project {label}: donor symbol table");
    }
    match (candidate.layout, candidate.same_code) {
        (true, _) => format!("offline project {label}: same offsets and types"),
        (false, true) => match &candidate.donor {
            Some(donor) => format!("offline project {label}: code equal, donor block {donor}"),
            None => format!("offline project {label}: code equal"),
        },
        (false, false) => format!("offline project {label}: interface equal, code differs"),
    }
}

/// One block of the report.
#[derive(Debug, serde::Serialize)]
struct BlockLine {
    block: String,
    /// Why the names come from the offline project.
    #[serde(skip_serializing_if = "String::is_empty")]
    detail: String,
    /// The names proposed (or that would be), left as they were, refused.
    proposed: usize,
    already: usize,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    refused: Vec<Refusal>,
    /// The block's variables could not be read: its `detail` says why.
    #[serde(skip_serializing_if = "is_false")]
    skipped: bool,
    /// Other equal-class donors' names for the same variables.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    alternatives: Vec<Alternative>,
}

fn is_false(value: &bool) -> bool {
    !*value
}

#[derive(Debug, serde::Serialize)]
struct Refusal {
    var: String,
    name: String,
    why: String,
}

/// A used moved pair with the label of the donor that chose it.
struct ReportPair {
    pair: UsedPair,
    label: String,
}

/// What one `names-from` came to: a line per block, the used donor pairs,
/// the counts.
#[derive(Default)]
struct Report {
    lines: BTreeMap<String, BlockLine>,
    pairs: Vec<ReportPair>,
}

impl Report {
    fn line(&mut self, candidate: &Candidate, label: &str) -> &mut BlockLine {
        self.lines
            .entry(candidate.block.clone())
            .or_insert_with(|| BlockLine {
                block: candidate.block.clone(),
                detail: why_of(candidate, label),
                proposed: 0,
                already: 0,
                refused: Vec::new(),
                skipped: false,
                alternatives: Vec::new(),
            })
    }

    fn propose(&mut self, candidate: &Candidate, label: &str) {
        self.line(candidate, label).proposed += 1;
    }

    fn already(&mut self, candidate: &Candidate, label: &str) {
        self.line(candidate, label).already += 1;
    }

    fn refuse(&mut self, candidate: &Candidate, why: String, label: &str) {
        self.line(candidate, label).refused.push(Refusal {
            var: candidate.var.clone(),
            name: candidate.name.clone(),
            why,
        });
    }

    fn skip(&mut self, candidate: &Candidate, why: String, _label: &str) {
        let line = self.line(candidate, "");
        line.detail = why;
        line.skipped = true;
    }

    fn print(self, request: &Request<'_>) -> Result<(), Failure> {
        let total = |f: fn(&BlockLine) -> usize| self.lines.values().map(f).sum::<usize>();
        let proposed = total(|l| l.proposed);
        let already = total(|l| l.already);
        let refused = total(|l| l.refused.len());
        let skipped = self.lines.values().filter(|l| l.skipped).count();
        let verb = match request.dry_run {
            true => "would be proposed",
            false => "proposed",
        };
        if request.json {
            return outln!(
                "{}",
                serde_json::json!({
                    "dry_run": request.dry_run,
                    "names": proposed,
                    "counts": {
                        "blocks": self.lines.len(),
                        "proposed": proposed,
                        "already": already,
                        "refused": refused,
                        "skipped": skipped,
                    },
                    "pairs": self
                        .pairs
                        .iter()
                        .map(|pair| serde_json::json!({
                            "block": pair.pair.block,
                            "donor": pair.pair.donor,
                            "kind": pair.pair.kind,
                            "detail": pair.pair.detail,
                            "line": pair.pair.line(&pair.label),
                        }))
                        .collect::<Vec<_>>(),
                    "blocks": self.lines.values().collect::<Vec<_>>(),
                })
            );
        }
        for pair in &self.pairs {
            outln!("{}", pair.pair.line(&pair.label))?;
        }
        for line in self.lines.values() {
            for r in &line.refused {
                outln!("refused\t{}\t{}\t{}\t{}", line.block, r.var, r.name, r.why)?;
            }
            for alternative in &line.alternatives {
                outln!(
                    "also\t{}\t{}\t{}\t{}",
                    line.block,
                    alternative.var,
                    alternative.name,
                    alternative.donor
                )?;
            }
            let counts = match line.skipped {
                true => String::new(),
                false => format!(
                    "{}\t{}\t{}",
                    line.proposed,
                    line.already,
                    line.refused.len()
                ),
            };
            outln!("{}\t{counts}\t{}", line.block, line.detail)?;
        }
        outln!(
            "{proposed} names {verb} in {} blocks, {already} already, {refused} refused, {skipped} blocks not read",
            self.lines.len()
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{Report, Taken, take, waits};
    use crate::project::{names::Names, offline_names::Candidate, variables::Variable};
    use sclbench_db::{NameRow, NameSource, NameStatus, VarRef};
    use std::collections::BTreeMap;

    fn variable(var: &str, name: &str) -> Variable {
        Variable {
            var: var.into(),
            section: "VAR_INPUT",
            declared: name.into(),
            name: name.into(),
            ty: "BOOL".into(),
            named_by: None,
        }
    }

    fn candidate(name: &str) -> Candidate {
        Candidate {
            block: "FB10".into(),
            var: "IN0".into(),
            name: name.into(),
            comment: String::new(),
            same_code: true,
            layout: false,
            symbol_table: false,
            donor: None,
        }
    }

    fn row(name: &str, status: NameStatus) -> NameRow {
        NameRow {
            id: 1,
            var: VarRef {
                program: "00000001".into(),
                block: "FB10".into(),
                var: "IN0".into(),
            },
            name: name.into(),
            comment: String::new(),
            why: String::new(),
            source: NameSource::Offline,
            status,
            at: String::new(),
            superseded_by: None,
            data_type: String::new(),
        }
    }

    fn accepted(rows: &[NameRow]) -> Names {
        Names::of_rows(rows, "00000001", &[NameStatus::Accepted])
    }

    /// An unnamed variable takes the offline name; a named one keeps it,
    /// and one whose name is the offline name counts as done.
    #[test]
    fn an_unnamed_variable_takes_the_offline_name() {
        let list = [variable("IN0", "IN0")];
        let waiting = BTreeMap::new();
        let none = Names::default();
        assert!(matches!(
            take(&candidate("speed"), &list, &none, &waiting),
            Taken::New
        ));
        let named = accepted(&[row("Speed", NameStatus::Accepted)]);
        assert!(matches!(
            take(&candidate("Speed"), &list, &named, &waiting),
            Taken::Already
        ));
        assert!(matches!(
            take(&candidate("speed"), &list, &named, &waiting),
            Taken::Refused(_)
        ));
    }

    /// A proposal of the same name waiting is left alone; another name
    /// waiting is refused, the reviewer deciding between them.
    #[test]
    fn a_proposal_waiting_is_not_doubled() {
        let list = [variable("IN0", "IN0")];
        let waiting = waits(&[row("speed", NameStatus::Proposed)], "00000001");
        let none = Names::default();
        assert!(matches!(
            take(&candidate("speed"), &list, &none, &waiting),
            Taken::Already
        ));
        assert!(matches!(
            take(&candidate("rpm"), &list, &none, &waiting),
            Taken::Refused(_)
        ));
        // a decision taken is no proposal waiting
        let decided = waits(&[row("speed", NameStatus::Accepted)], "00000001");
        assert!(decided.is_empty());
    }

    /// A name the block cannot take is refused with the checks' reason.
    #[test]
    fn a_name_the_checks_refuse_is_refused() {
        let list = [variable("IN0", "IN0")];
        let why = match take(&candidate("IF"), &list, &Names::default(), &BTreeMap::new()) {
            Taken::Refused(why) => why,
            _ => panic!("a keyword is no name"),
        };
        assert!(why.contains("keyword"), "{why}");
    }

    /// A name from the donor's table says so, never that a block's code is equal.
    #[test]
    fn a_symbol_table_name_says_it_comes_from_the_donor_table() {
        let table = Candidate {
            block: "SYMBOLS".into(),
            var: "M 10.3".into(),
            name: "pump_on".into(),
            comment: String::new(),
            same_code: false,
            layout: false,
            symbol_table: true,
            donor: None,
        };
        assert_eq!(
            super::why_of(&table, "folder 00000001"),
            "offline project folder 00000001: donor symbol table"
        );
    }

    /// The report counts each block's names and prints the sum.
    #[test]
    fn the_report_counts_the_names_of_every_block() {
        let mut report = Report::default();
        report.propose(&candidate("speed"), "folder 00000001");
        report.propose(&candidate("rpm"), "folder 00000001");
        report.already(&candidate("count"), "folder 00000001");
        assert_eq!(report.lines.len(), 1);
        let line = &report.lines["FB10"];
        assert_eq!((line.proposed, line.already), (2, 1));
        assert!(line.detail.ends_with("code equal"), "{}", line.detail);
    }

    /// A moved pair's why names the donor block; the pair line names both
    /// ends, the label and that code and interface are equal.
    #[test]
    fn a_moved_pair_names_its_donor_in_the_why_and_the_pair_line() {
        let mut moved = candidate("speed");
        moved.block = "FB54".into();
        moved.donor = Some("FB57".into());
        assert_eq!(
            super::why_of(&moved, "folder 00000006"),
            "offline project folder 00000006: code equal, donor block FB57"
        );
        let pair = super::UsedPair {
            block: "FB54".into(),
            donor: "FB57".into(),
            kind: "moved",
            detail: "code and interface equal",
        };
        assert_eq!(
            pair.line("folder 00000006"),
            "FB54 ← FB57 (folder 00000006), code and interface equal"
        );
    }
}
