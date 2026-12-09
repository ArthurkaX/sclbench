//! Step 6: one row per block and the totals over the folder, as JSON or as
//! a one-line summary.
//!
//! Rows go through `serde_json::json!`, whose objects keep their keys
//! sorted, so the field order of these structs does not reach the output.

use super::{
    Options,
    classify::{Class, Status},
    load::Input,
};
use crate::{
    oracle::ORACLE_ENCODING,
    text::{diagnostics, hex_bytes},
};
use sclbench_mc7::Instr;
use serde::{Serialize, Serializer};
use std::collections::BTreeMap;

#[derive(Serialize)]
pub struct BlockRow {
    pub block: String,
    pub status: Status,
    pub class: Class,
    pub unknown_instructions: usize,
    /// Code bytes that no instruction carries, or that two carry: a pass
    /// lost or duplicated them.
    pub coverage_faults: Vec<CoverageRow>,
    pub first_unknown: Option<FirstUnknown>,
    pub first_differing_line: Option<DifferingLine>,
    pub oracle_lines: Vec<String>,
    pub decoded_lines: Vec<String>,
}

#[derive(Serialize)]
pub struct CoverageRow {
    /// `gap` (no instruction carries the bytes) or `overlap` (two do).
    pub fault: &'static str,
    pub offset: usize,
    pub len: usize,
}

impl From<sclbench_mc7::CoverageFault> for CoverageRow {
    fn from(fault: sclbench_mc7::CoverageFault) -> Self {
        match fault {
            sclbench_mc7::CoverageFault::Gap { offset, len } => Self {
                fault: "gap",
                offset,
                len,
            },
            sclbench_mc7::CoverageFault::Overlap { offset, len } => Self {
                fault: "overlap",
                offset,
                len,
            },
        }
    }
}

#[derive(Serialize)]
pub struct FirstUnknown {
    pub offset: usize,
    /// The unknown instruction with up to 8 bytes on either side.
    pub bytes: String,
    /// The unknown instruction's own bytes.
    pub form: String,
    pub block_type: String,
    /// Whether any later instruction decoded again.
    pub resynchronises: bool,
}

/// The first differing line, 1-based; a side without that line is `null`.
#[derive(Serialize)]
pub struct DifferingLine {
    pub line: usize,
    pub oracle: Option<String>,
    pub decoded: Option<String>,
}

/// The code bytes at the first differing line of a code block.
#[derive(Serialize)]
pub struct Evidence {
    pub block: String,
    pub byte_offset: usize,
    pub leading_bytes: String,
    pub bytes: String,
    pub oracle_lines: Vec<String>,
}

impl Serialize for Status {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.name())
    }
}

impl Serialize for Class {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.name())
    }
}

/// Counts over all blocks of the folder.
#[derive(Default)]
pub struct Tally {
    /// Every unknown instruction form and how often it occurs.
    unknown_opcodes: BTreeMap<String, usize>,
    /// The form of each block's first unknown instruction.
    first_unknown_histogram: BTreeMap<String, usize>,
    /// The two leading code bytes at each first mismatch.
    mismatch_histogram: BTreeMap<String, usize>,
    evidence: Vec<Evidence>,
}

impl Tally {
    /// How many unknown instructions, of any form, the folder holds.
    pub fn unknown_total(&self) -> usize {
        self.unknown_opcodes.values().sum()
    }

    pub fn count_unknowns(&mut self, instructions: &[Instr]) {
        for instr in instructions.iter().filter(|i| i.is_unknown()) {
            *self
                .unknown_opcodes
                .entry(hex_bytes(&instr.bytes))
                .or_default() += 1;
        }
    }

    pub fn count_first_unknown(&mut self, form: &str) {
        *self
            .first_unknown_histogram
            .entry(form.to_owned())
            .or_default() += 1;
    }

    pub fn add_mismatch(&mut self, evidence: Evidence) {
        *self
            .mismatch_histogram
            .entry(evidence.leading_bytes.clone())
            .or_default() += 1;
        self.evidence.push(evidence);
    }
}

pub fn print(
    input: &Input,
    rows: Vec<BlockRow>,
    tally: Tally,
    options: &Options,
) -> Result<(), crate::exit::Failure> {
    let count_status = |status| rows.iter().filter(|r| r.status == status).count();
    let equal = count_status(Status::Equal);
    let different = count_status(Status::Different);
    // A block the oracle text lacks is not compared: equal counts out of
    // the compared ones, not out of every project block.
    let missing_oracle = count_status(Status::MissingOracle);
    let protected = count_status(Status::Protected);
    if !options.json {
        outln!(
            "oracle blocks: {}; project blocks: {}; equal: {} of {} compared; different: {}; missing in oracle: {}; protected: {}; unknown encodings: {}",
            input.oracle_units,
            input.blocks.len(),
            equal,
            equal + different,
            different,
            missing_oracle,
            protected,
            tally.unknown_total()
        )?;
        return Ok(());
    }
    let class_counts = Class::ALL
        .into_iter()
        .map(|class| {
            (
                class.name(),
                rows.iter().filter(|r| r.class == class).count(),
            )
        })
        .collect::<BTreeMap<_, _>>();
    let evidence = if options.explain {
        tally.evidence
    } else {
        Vec::new()
    };
    outln!(
        "{}",
        serde_json::json!({
            "oracle_blocks": input.oracle_units,
            "project_blocks": input.blocks.len(),
            "equal": equal,
            "different": different,
            "compared": equal + different,
            "missing_oracle": missing_oracle,
            "protected": protected,
            "class_counts": class_counts,
            "unknown_opcodes": tally.unknown_opcodes,
            "first_unknown_histogram": tally.first_unknown_histogram,
            "blocks": rows,
            "mismatch_histogram": tally.mismatch_histogram,
            "first_mismatch_evidence": evidence,
            "oracle_diagnostics": (input.oracle_diagnostics.iter())
                .flat_map(|(file, ds)| diagnostics(file, ds, ORACLE_ENCODING))
                .collect::<Vec<_>>(),
        })
    )?;
    Ok(())
}
