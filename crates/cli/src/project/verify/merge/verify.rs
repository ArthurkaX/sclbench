//! `sclbench merge verify`: the merged STEP 7 project (`merge build` imported into a copy of the
//! offline project and fetched back) against the decisions of the `.sclb`. The project the
//! decisions describe is put together from both originals (a block of the side it is taken
//! from; a merged DB the offline block with the upload's values; nothing for a dropped one) and
//! compared with the merged one by `verify`'s own comparer.

use super::{ReadyMerge, load_ready};
use crate::{
    exit::Failure,
    project::{
        core::subblocks::code_subblock,
        equivalence::{
            Outcome, Row, compare_blocks, import_failures, import_put_backs, mark_put_backs,
            mark_restored, new_program,
        },
        open_project,
    },
};
use sclbench_db::MergeChoice;
use sclbench_s7p::Block;
use serde_json::json;
use std::{collections::BTreeMap, path::Path};

pub struct Ask<'a> {
    /// The merged project: a STEP 7 folder.
    pub merged: &'a Path,
    /// The merged project's block folder (by default the one named like the offline one's).
    pub folder: Option<&'a str>,
    pub upload_folder: Option<&'a str>,
    pub offline_folder: Option<&'a str>,
    /// The import's `import.json`; without it the mark `vm import` leaves in the
    /// merged project is read (else `import.json` in it or beside it).
    pub import_result: Option<&'a Path>,
    pub json: bool,
}

/// What the merged project holds for a block, against what its decision asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Status {
    /// As the side it was taken from (a dropped block: absent).
    Equal,
    Differs,
    /// Taken from a side, absent from the merged project.
    Missing,
    /// In the merged project, though dropped or in no decision.
    Unexpected,
    /// Equal bytes, but put back from the original after its source failed.
    Restored,
}

impl Status {
    fn label(self) -> &'static str {
        match self {
            Self::Equal => "equal",
            Self::Differs => "differs",
            Self::Missing => "missing",
            Self::Unexpected => "unexpected",
            Self::Restored => "restored after a failed compile",
        }
    }
}

/// One block of the merged project checked against its decision.
#[derive(Debug)]
pub(crate) struct Checked {
    pub(crate) block: String,
    /// The decision; none for a block of the merged project neither original holds.
    pub(crate) choice: Option<MergeChoice>,
    pub(crate) status: Status,
    /// What differs (`MC5CODE`, `SSBPART`, `LOCDATALEN`, `LAYOUT`, `VALUES`, `SUBBLOCK`).
    pub(crate) fields: Vec<&'static str>,
    /// Differences that do not run (names, attributes, excused encodings).
    pub(crate) notes: Vec<String>,
}

impl Checked {
    fn of_row(row: Row, choice: Option<MergeChoice>) -> Self {
        let (status, fields, notes) = match row.outcome {
            Outcome::Equal { notes } => (Status::Equal, Vec::new(), notes),
            Outcome::Differs { fields, notes } => (Status::Differs, fields, notes),
            Outcome::Restored { notes } => (Status::Restored, Vec::new(), notes),
            Outcome::UnreachableBe { notes } => (Status::Equal, Vec::new(), notes),
            Outcome::Missing => (Status::Missing, Vec::new(), Vec::new()),
            Outcome::Extra => (Status::Unexpected, Vec::new(), Vec::new()),
        };
        let notes = match (status, choice) {
            (Status::Unexpected, Some(MergeChoice::Drop)) => vec!["dropped, still there".into()],
            (Status::Unexpected, _) => vec!["in no decision".into()],
            _ => notes,
        };
        Self {
            block: row.name,
            choice,
            status,
            fields,
            notes,
        }
    }

    fn line(&self) -> String {
        let choice = self.choice.map_or("-".to_owned(), |c| c.to_string());
        let mut verdict = self.status.label().to_owned();
        if !self.fields.is_empty() {
            verdict += &format!(" {}", self.fields.join(","));
        }
        if !self.notes.is_empty() {
            verdict += &format!(" ({})", self.notes.join(", "));
        }
        format!("{}\t{choice}\t{verdict}", self.block)
    }
}

/// A block's decision, in the order of the reconcile entries.
pub(crate) struct Decision {
    pub(crate) block: String,
    pub(crate) choice: MergeChoice,
}

fn by_name(blocks: &[Block]) -> BTreeMap<String, &Block> {
    blocks
        .iter()
        .map(|b| (format!("{}{}", b.kind, b.number), b))
        .collect()
}

/// The block a decision asks the merged project to hold: none for a dropped one.
fn expected_block(choice: MergeChoice, off: Option<&Block>, upl: Option<&Block>) -> Option<Block> {
    match choice {
        MergeChoice::Offline => off.cloned(),
        MergeChoice::Upload => upl.cloned(),
        MergeChoice::Drop => None,
        MergeChoice::MergedDb => match (off, upl) {
            (Some(off), Some(upl)) => Some(merged_db(off, upl)),
            _ => off.or(upl).cloned(),
        },
    }
}

/// A merged DB as `merge build` writes it: the offline block (layout, names, attributes) with
/// the upload's values in its code subblock.
fn merged_db(off: &Block, upl: &Block) -> Block {
    let mut block = off.clone();
    let at = code_subblock(off)
        .and_then(|sub| (off.subblocks.iter()).position(|s| std::ptr::eq(s, sub)));
    if let (Some(at), Some(values)) = (at, code_subblock(upl)) {
        block.subblocks[at].code = values.code.clone();
    }
    block
}

/// Every decided block and every block of the merged project, checked.
#[cfg(test)]
pub(crate) fn check(
    decisions: &[Decision],
    off: &[Block],
    upl: &[Block],
    merged: &[Block],
) -> Vec<Checked> {
    check_with_failures(decisions, off, upl, merged, &BTreeMap::new())
}

#[cfg(test)]
fn check_with_failures(
    decisions: &[Decision],
    off: &[Block],
    upl: &[Block],
    merged: &[Block],
    failed: &BTreeMap<String, String>,
) -> Vec<Checked> {
    check_with_marks(decisions, off, upl, merged, failed, &BTreeMap::new())
}

fn check_with_marks(
    decisions: &[Decision],
    off: &[Block],
    upl: &[Block],
    merged: &[Block],
    failed: &BTreeMap<String, String>,
    put_backs: &BTreeMap<String, String>,
) -> Vec<Checked> {
    let (off_by, upl_by) = (by_name(off), by_name(upl));
    let expected: Vec<Block> = decisions
        .iter()
        .filter_map(|d| {
            let name = d.block.as_str();
            expected_block(
                d.choice,
                off_by.get(name).copied(),
                upl_by.get(name).copied(),
            )
        })
        .collect();
    let mut rows = compare_blocks(&expected, merged);
    mark_restored(&mut rows, failed);
    mark_put_backs(&mut rows, put_backs);
    let mut rows: BTreeMap<String, Row> = rows
        .into_iter()
        .map(|row| (row.name.clone(), row))
        .collect();
    let mut out: Vec<Checked> = decisions
        .iter()
        .map(|d| match rows.remove(&d.block) {
            Some(row) => Checked::of_row(row, Some(d.choice)),
            // nothing expected and nothing there: a dropped block gone
            None => Checked {
                block: d.block.clone(),
                choice: Some(d.choice),
                status: Status::Equal,
                fields: Vec::new(),
                notes: vec!["absent".into()],
            },
        })
        .collect();
    out.extend(rows.into_values().map(|row| Checked::of_row(row, None)));
    out
}

/// The blocks per status, in the order of [`Status`].
fn counts(checked: &[Checked]) -> Vec<(&'static str, usize)> {
    let count = |s: Status| (s.label(), checked.iter().filter(|c| c.status == s).count());
    let mut out = vec![
        count(Status::Equal),
        count(Status::Differs),
        count(Status::Missing),
        count(Status::Unexpected),
    ];
    let restored = count(Status::Restored);
    if restored.1 > 0 {
        out.push(restored);
    }
    out
}

fn summary_line(checked: &[Checked]) -> String {
    counts(checked)
        .into_iter()
        .map(|(label, n)| format!("{label} {n}"))
        .collect::<Vec<_>>()
        .join(", ")
}

fn json_of(checked: &[Checked], merged_folder: &str) -> serde_json::Value {
    let blocks = checked.iter().map(|c| {
        json!({
            "block": c.block,
            "choice": c.choice.map(|x| x.to_string()),
            "status": c.status.label(),
            "differs": c.fields,
            "notes": c.notes,
        })
    });
    json!({
        "mode": "merge-verify",
        "merged_folder": merged_folder,
        "blocks": blocks.collect::<Vec<_>>(),
        "summary": counts(checked)
            .into_iter()
            .map(|(label, n)| (label.to_owned(), json!(n)))
            .collect::<serde_json::Map<_, _>>(),
        "ok": checked.iter().all(|c| c.status == Status::Equal),
    })
}

fn decisions_of(ready: &ReadyMerge) -> Result<Vec<Decision>, Failure> {
    ready
        .reconciled()
        .entries()
        .iter()
        .map(|e| {
            Ok(Decision {
                block: e.name().to_owned(),
                choice: ready.choice(e.name())?,
            })
        })
        .collect()
}

pub fn run(store_path: &Path, ask: &Ask<'_>) -> Result<(), Failure> {
    let ready = load_ready(store_path, ask.upload_folder, ask.offline_folder)?;
    let off_folder = ready.reconciled().orig_folder();
    let upl_folder = ready.reconciled().new_folder();
    let merged = open_project(ask.merged).map_err(Failure::diagnostics)?;
    let merged_folder = new_program(&merged, ready.offline(), off_folder, ask.folder)?;
    let blocks = |p: &sclbench_s7p::Project, f: &str| {
        p.blocks(Some(f))
            .map_err(|e| Failure::diagnostics(e.to_string()))
    };
    let failed = import_failures(ask.merged, ask.import_result)?;
    let put_backs = import_put_backs(ask.merged, ask.import_result)?;
    let checked = check_with_marks(
        &decisions_of(&ready)?,
        &blocks(ready.offline(), off_folder)?,
        &blocks(ready.upload(), upl_folder)?,
        &blocks(&merged, &merged_folder)?,
        &failed,
        &put_backs,
    );
    match ask.json {
        true => outln!("{}", json_of(&checked, &merged_folder))?,
        false => {
            for c in &checked {
                outln!("{}", c.line())?;
            }
            outln!("{}", summary_line(&checked))?;
        }
    }
    match checked.iter().all(|c| c.status == Status::Equal) {
        true => Ok(()),
        false => Err(Failure::input_reported()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sclbench_s7p::{BlockType, Subblock};
    use sclbench_s7p::{Language, SubblockKind};

    const IFACE: &[u8] = &[1, 0, 0, 4, 0, 0, 0, 5, 1, 5, 5];

    fn block(kind: BlockType, number: u32, code: &[u8]) -> Block {
        let sub_kind = match kind {
            BlockType::Db => 10,
            _ => 12,
        };
        Block {
            problems: Vec::new(),
            id: String::new(),
            kind,
            number,
            language: Language::Stl,
            family: Vec::new(),
            name: Vec::new(),
            author: Vec::new(),
            version: Vec::new(),
            subblocks: vec![Subblock {
                attributes: 0,

                password: 0,
                kind: SubblockKind::from_code(sub_kind),
                language: Language::Stl,
                instance_access: None,
                code: code.to_vec(),
                interface: IFACE.to_vec(),
                extra: Vec::new(),
                lengths: [0; 3],
                local_data_length: 0,
                timestamp1: Vec::new(),
                timestamp2: Vec::new(),
                author: Vec::new(),
                family: Vec::new(),
                name: Vec::new(),
                version: Vec::new(),
            }],
        }
    }

    fn fc(number: u32, code: &[u8]) -> Block {
        block(BlockType::Fc, number, code)
    }

    fn db(number: u32, values: &[u8]) -> Block {
        block(BlockType::Db, number, values)
    }

    fn decide(block: &str, choice: MergeChoice) -> Decision {
        Decision {
            block: block.into(),
            choice,
        }
    }

    #[test]
    fn each_decision_is_checked_against_its_side() {
        use MergeChoice::{Drop, MergedDb, Offline, Upload};
        let off = [
            fc(1, &[1]),
            fc(2, &[2]),
            fc(3, &[3]),
            db(1, &[0, 0]),
            fc(5, &[5]),
        ];
        let upl = [fc(1, &[9]), fc(2, &[8]), fc(4, &[4]), db(1, &[0, 1])];
        let decisions = [
            decide("FC1", Offline),
            decide("FC2", Upload),
            decide("FC3", Drop),
            decide("FC4", Upload),
            decide("DB1", MergedDb),
            decide("FC5", Drop),
        ];
        // block, merged project's code (none: absent), status
        let cases: &[(&str, Option<&[u8]>, Status)] = &[
            ("FC1", Some(&[1]), Status::Equal),
            ("FC1", Some(&[9]), Status::Differs),
            ("FC1", None, Status::Missing),
            ("FC2", Some(&[8]), Status::Equal),
            ("FC2", Some(&[2]), Status::Differs),
            ("FC3", None, Status::Equal),
            ("FC3", Some(&[3]), Status::Unexpected),
            ("FC4", Some(&[4]), Status::Equal),
            ("FC4", None, Status::Missing),
            ("DB1", Some(&[0, 1]), Status::Equal),
            ("DB1", Some(&[0, 0]), Status::Differs),
        ];
        for &(name, code, want) in cases {
            // everything else as decided, the case's block as given
            let mut merged: Vec<Block> =
                vec![fc(1, &[1]), fc(2, &[8]), fc(4, &[4]), db(1, &[0, 1])];
            merged.retain(|b| format!("{}{}", b.kind, b.number) != name);
            if let Some(code) = code {
                let number = name
                    .trim_start_matches(char::is_alphabetic)
                    .parse()
                    .unwrap();
                merged.push(match name.starts_with("DB") {
                    true => db(number, code),
                    false => fc(number, code),
                });
            }
            let checked = check(&decisions, &off, &upl, &merged);
            let got: Vec<_> = checked
                .iter()
                .map(|c| (c.block.as_str(), c.status))
                .collect();
            let want_all: Vec<_> = decisions
                .iter()
                .map(|d| {
                    let s = if d.block == name { want } else { Status::Equal };
                    (d.block.as_str(), s)
                })
                .collect();
            assert_eq!(got, want_all, "{name} {code:?}");
        }
    }

    #[test]
    fn a_restored_block_is_not_equal() {
        let off = [fc(1, &[1]), fc(2, &[2])];
        let upl = [fc(1, &[9]), fc(2, &[2])];
        let decisions = [
            decide("FC1", MergeChoice::Offline),
            decide("FC2", MergeChoice::Offline),
        ];
        let failed = BTreeMap::from([("FC1".to_string(), "FC1 L1: Unknown keyword.".to_string())]);
        let merged = [fc(1, &[1]), fc(2, &[2])];
        let checked = check_with_failures(&decisions, &off, &upl, &merged, &failed);
        assert_eq!(checked[0].status, Status::Restored);
        assert_eq!(
            checked[0].line(),
            "FC1\toffline\trestored after a failed compile (FC1 L1: Unknown keyword.)"
        );
        assert_eq!(checked[1].status, Status::Equal);
        assert_eq!(
            summary_line(&checked),
            "equal 1, differs 0, missing 0, unexpected 0, restored after a failed compile 1"
        );
        let j = json_of(&checked, "1");
        assert_eq!(j["blocks"][0]["status"], "restored after a failed compile");
        assert_eq!(j["summary"]["restored after a failed compile"], 1);
        assert_eq!(j["ok"], false);
    }

    #[test]
    fn a_merged_db_differs_by_values_and_a_stranger_is_unexpected() {
        let off = [db(1, &[0, 0])];
        let upl = [db(1, &[0, 1])];
        let decisions = [decide("DB1", MergeChoice::MergedDb)];
        let checked = check(&decisions, &off, &upl, &[db(1, &[0, 0]), fc(7, &[7])]);
        assert_eq!(checked[0].fields, ["VALUES"]);
        assert_eq!(
            checked[0].line(),
            "DB1\tmerged-db\tdiffers VALUES (real value)",
            "{checked:?}"
        );
        assert_eq!(checked[1].status, Status::Unexpected);
        assert_eq!(checked[1].line(), "FC7\t-\tunexpected (in no decision)");
        assert_eq!(
            summary_line(&checked),
            "equal 0, differs 1, missing 0, unexpected 1"
        );
    }
    #[test]
    fn a_put_back_that_differs_is_said_in_merge_verify() {
        let off = [fc(1, &[1])];
        let upl = [fc(1, &[9])];
        let decisions = [decide("FC1", MergeChoice::Offline)];
        let merged = [fc(1, &[1])];
        let put_backs = BTreeMap::from([(
            "FC1".to_string(),
            "original put back; differs from what the source gave".to_string(),
        )]);
        let checked = check_with_marks(
            &decisions,
            &off,
            &upl,
            &merged,
            &BTreeMap::new(),
            &put_backs,
        );
        assert_eq!(checked[0].status, Status::Equal);
        assert_eq!(
            checked[0].line(),
            "FC1\toffline\tequal (original put back; differs from what the source gave)"
        );
        let j = json_of(&checked, "1");
        assert_eq!(j["ok"], true);
        assert_eq!(
            j["blocks"][0]["notes"][0],
            "original put back; differs from what the source gave"
        );
    }
}
