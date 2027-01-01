//! `sclbench report`: a single self-contained HTML progress and demo report
//! for a STEP 7 project or `.sclb` store, readable in any browser from disk
//! without external requests.

pub(crate) mod assets;
pub mod card_diff;
pub mod evidence;
pub mod failsafe;
pub mod highlight;
pub mod hmi_diff;
pub(crate) mod html;
pub mod pipeline;
pub mod reconcile;
pub mod status;

use crate::{
    exit::Failure,
    highlight::Lang,
    project::{
        context,
        names::Names,
        view::{BlockEntry, Language, ProgramView, ProjectView, Status},
    },
};
use sclbench_db::NameStatus;
use sclbench_s7p::BlockType;
use status::StatusReport;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

/// Everything rendered into one HTML report.
pub struct ReportData {
    pub project_name: String,
    pub version: String,
    pub generated_date: String,
    pub proposed: bool,
    pub status: StatusReport,
    pub programs: Vec<ProgramReport>,
    pub runs: Vec<pipeline::RecordedRun>,
    /// Decisions accepting blocks that still differ as currently written.
    pub accepted: Vec<sclbench_db::AcceptDecision>,
    /// Stored decisions whose block or copy has changed since; no longer valid.
    pub no_longer_valid: Vec<sclbench_db::AcceptDecision>,
    /// The written copy could not be read: decisions were not checked.
    pub accept_problem: Option<String>,
    /// Blocks whose original the user keeps.
    pub kept: Vec<sclbench_db::KeepDecision>,
}

/// Per-program block inventory, lift summary, and per-block viewer payloads.
pub struct ProgramReport {
    pub id: String,
    /// The program's folder in a build, how the runs name it.
    pub plc: String,
    pub name: String,
    pub counts_by_type: Vec<(String, usize)>,
    pub lift_summary: LiftSummary,
    pub blocks: Vec<BlockRow>,
    pub code: BTreeMap<String, BlockCode>,
}

/// Counts of lift outcomes for one program, plus grouped refusal reasons.
#[derive(Debug, Default)]
pub struct LiftSummary {
    pub lifted: usize,
    pub unsupported: usize,
    pub native: usize,
    pub other: usize,
    /// `(reason, count)` sorted most frequent first.
    pub refusal_reasons: Vec<(String, usize)>,
}

/// Lift outcome for one row in the block table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LiftOutcome {
    Lifted,
    Unsupported(String),
    Native,
    Other,
}

impl LiftOutcome {
    pub fn filter_key(&self) -> &'static str {
        match self {
            LiftOutcome::Lifted => "lifted",
            LiftOutcome::Unsupported(_) => "unsupported",
            LiftOutcome::Native => "native",
            LiftOutcome::Other => "other",
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            LiftOutcome::Lifted => "Lifted to SCL",
            LiftOutcome::Unsupported(_) => "SCL, not yet",
            LiftOutcome::Native => "STL/LAD/FBD",
            LiftOutcome::Other => "—",
        }
    }

    pub fn reason(&self) -> Option<&str> {
        match self {
            LiftOutcome::Unsupported(reason) => Some(reason.as_str()),
            _ => None,
        }
    }
}

/// One row of the per-block table.
#[derive(Debug, Clone)]
pub struct BlockRow {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub number: u32,
    pub symbol: Option<String>,
    pub language: String,
    pub lift: LiftOutcome,
    pub vars_named: usize,
    pub vars_proposed: usize,
    pub vars_total: usize,
    pub has_vars: bool,
}

/// Pre-highlighted HTML code texts embedded as compact JSON and mounted on click.
#[derive(Debug, Clone, serde::Serialize)]
pub struct BlockCode {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stl: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scl_anon: Option<String>,
    /// Omitted when identical to `scl_anon` to keep the HTML compact.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scl_named: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub refusal: Option<String>,
}

/// Runs `sclbench report PROJECT --out FILE.html [--proposed]`.
pub fn run(path: &Path, out: &Path, proposed: bool) -> Result<(), Failure> {
    let data = collect(path, proposed)?;
    let document = html::render(&data);
    if let Some(parent) = out.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent)
            .map_err(|e| Failure::input(format!("{}: {e}", parent.display())))?;
    }
    fs::write(out, &document).map_err(|e| Failure::input(format!("{}: {e}", out.display())))?;
    let total_blocks: usize = data.programs.iter().map(|p| p.blocks.len()).sum();
    let total_lifted: usize = data.programs.iter().map(|p| p.lift_summary.lifted).sum();
    outln!(
        "report\t{}\t{} blocks ({} lifted)\t{:.1} KB",
        out.display(),
        total_blocks,
        total_lifted,
        document.len() as f64 / 1024.0
    )
}

/// Collects all data needed to render the HTML report for `path`.
pub fn collect(path: &Path, proposed: bool) -> Result<ReportData, Failure> {
    let status = status::collect(path)?;
    let empty = BTreeSet::new();
    let anon_view = ProjectView::open_as(path, Some(&empty)).map_err(Failure::input)?;
    let named_view = context::open(path, proposed)?;
    let runs = pipeline::load_runs(path)?;
    let (decisions, kept) = match sclbench_db::Store::open(path) {
        Ok(store) => (
            store
                .accept_decisions()
                .map_err(|e| Failure::input(e.to_string()))?,
            store
                .keep_decisions()
                .map_err(|e| Failure::input(e.to_string()))?,
        ),
        Err(_) => (Vec::new(), Vec::new()),
    };
    let (accepted, no_longer_valid, accept_problem) = classify_decisions(decisions, &status.accept);

    let mut programs = Vec::with_capacity(named_view.programs.len());
    let keys = pipeline::program_keys(&named_view);
    for (idx, (anon_prog, named_prog)) in anon_view
        .programs
        .iter()
        .zip(named_view.programs.iter())
        .enumerate()
    {
        let accepted = Names::of_rows(&status.rows, named_prog.id(), &[NameStatus::Accepted]);
        let waiting = status::waiting_proposals(&status.rows, named_prog.id());
        let mut report = collect_program(idx, anon_prog, named_prog, &accepted, &waiting);
        report.plc = (keys.iter())
            .find(|k| k.id == named_prog.id())
            .map_or_else(|| named_prog.id().to_owned(), |k| k.plc.clone());
        programs.push(report);
    }

    Ok(ReportData {
        project_name: file_name_only(path),
        version: env!("CARGO_PKG_VERSION").to_owned(),
        generated_date: utc_date_today(),
        proposed,
        status,
        programs,
        runs,
        accepted,
        no_longer_valid,
        accept_problem,
        kept,
    })
}

/// Splits stored decisions into those that still hold and those no longer
/// valid. A copy that cannot be read leaves every decision unchecked.
fn classify_decisions(
    decisions: Vec<sclbench_db::AcceptDecision>,
    overview: &crate::project::verify::accept::Overview,
) -> (
    Vec<sclbench_db::AcceptDecision>,
    Vec<sclbench_db::AcceptDecision>,
    Option<String>,
) {
    use crate::project::verify::accept::State;
    if let Some(problem) = &overview.problem {
        return (Vec::new(), Vec::new(), Some(problem.clone()));
    }
    if decisions.is_empty() {
        return (Vec::new(), Vec::new(), None);
    }
    if overview.copy.is_none() {
        return (
            Vec::new(),
            Vec::new(),
            Some("no written copy is recorded".into()),
        );
    }
    let (mut valid, mut invalid) = (Vec::new(), Vec::new());
    for decision in decisions {
        let holds = overview.rows.iter().any(|row| {
            row.folder == decision.folder
                && row.block == decision.block
                && row.state == State::Accepted
                && row.original_hash == decision.original_hash
                && row.new_hash == decision.new_hash
                && row.hash_version == decision.hash_version
                && row.fields == decision.fields
        });
        if holds {
            valid.push(decision);
        } else {
            invalid.push(decision);
        }
    }
    (valid, invalid, None)
}

fn collect_program(
    prog_idx: usize,
    anon: &ProgramView,
    named: &ProgramView,
    accepted: &Names,
    waiting: &BTreeSet<(String, String)>,
) -> ProgramReport {
    let entries: Vec<&BlockEntry> = named.entries().collect();
    let per_block = collect_blocks_parallel(prog_idx, &entries, anon, named, accepted, waiting);

    let mut by_type: BTreeMap<String, usize> = BTreeMap::new();
    let mut lift_summary = LiftSummary::default();
    let mut reasons: BTreeMap<String, usize> = BTreeMap::new();
    let mut blocks = Vec::with_capacity(per_block.len());
    let mut code = BTreeMap::new();

    for (row, payload) in per_block {
        *by_type.entry(row.kind.clone()).or_default() += 1;
        match &row.lift {
            LiftOutcome::Lifted => lift_summary.lifted += 1,
            LiftOutcome::Unsupported(reason) => {
                lift_summary.unsupported += 1;
                *reasons.entry(group_refusal_reason(reason)).or_default() += 1;
            }
            LiftOutcome::Native => lift_summary.native += 1,
            LiftOutcome::Other => lift_summary.other += 1,
        }
        code.insert(row.id.clone(), payload);
        blocks.push(row);
    }

    let mut refusal_reasons: Vec<(String, usize)> = reasons.into_iter().collect();
    refusal_reasons.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    lift_summary.refusal_reasons = refusal_reasons;

    let mut counts_by_type: Vec<(String, usize)> = by_type.into_iter().collect();
    counts_by_type.sort_by_key(|(kind, _)| block_type_order(kind));

    ProgramReport {
        id: named.id().to_owned(),
        plc: String::new(),
        name: named.name.clone(),
        counts_by_type,
        lift_summary,
        blocks,
        code,
    }
}

fn collect_blocks_parallel(
    prog_idx: usize,
    entries: &[&BlockEntry],
    anon: &ProgramView,
    named: &ProgramView,
    accepted: &Names,
    waiting: &BTreeSet<(String, String)>,
) -> Vec<(BlockRow, BlockCode)> {
    let threads = std::thread::available_parallelism()
        .map_or(1, usize::from)
        .min(entries.len().max(1));
    if threads <= 1 || entries.len() < 8 {
        return entries
            .iter()
            .map(|e| collect_one_block(prog_idx, e, anon, named, accepted, waiting))
            .collect();
    }
    let chunk = entries.len().div_ceil(threads);
    std::thread::scope(|scope| {
        let handles: Vec<_> = entries
            .chunks(chunk)
            .map(|slice| {
                scope.spawn(move || {
                    slice
                        .iter()
                        .map(|e| collect_one_block(prog_idx, e, anon, named, accepted, waiting))
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        let mut out = Vec::with_capacity(entries.len());
        for handle in handles {
            if let Ok(part) = handle.join() {
                out.extend(part);
            }
        }
        out
    })
}

fn collect_one_block(
    prog_idx: usize,
    entry: &BlockEntry,
    anon: &ProgramView,
    named: &ProgramView,
    accepted: &Names,
    waiting: &BTreeSet<(String, String)>,
) -> (BlockRow, BlockCode) {
    let id = format!("p{prog_idx}_{}", entry.name);
    let VarCounts {
        named: vars_named,
        proposed: vars_proposed,
        total: vars_total,
        has_vars,
    } = block_var_counts(entry, anon, accepted, waiting);

    let stl_html = named.stl(&entry.name).ok().map(|parts| {
        let decl_hl = html::highlight_html(Lang::Scl, &parts.declarations);
        if parts.code.is_empty() {
            decl_hl
        } else {
            let code_lang = match entry.kind {
                BlockType::Db | BlockType::Udt => Lang::Scl,
                _ => Lang::Stl,
            };
            let code_hl = html::highlight_html(code_lang, &parts.code);
            format!("{decl_hl}\n{code_hl}")
        }
    });

    let (lift, scl_anon, scl_named, refusal) = match anon.lift(entry) {
        // A build lifts only FCs and FBs marked SCL. The lifter also accepts
        // some STL blocks (SCL's output saved from the STL editor, or an
        // upload), which the build copies as they are: the report says what
        // the build does.
        Status::Lifted(_) if entry.language != Language::Scl => {
            (LiftOutcome::Native, None, None, None)
        }
        Status::Lifted(anon_scl) => {
            let named_scl = match named.lift(entry) {
                Status::Lifted(text) if text != anon_scl => {
                    Some(html::highlight_html(Lang::Scl, &text))
                }
                _ => None,
            };
            (
                LiftOutcome::Lifted,
                Some(html::highlight_html(Lang::Scl, &anon_scl)),
                named_scl,
                None,
            )
        }
        Status::Unsupported(reason) => (
            LiftOutcome::Unsupported(reason.clone()),
            None,
            None,
            Some(reason),
        ),
        Status::Native => (LiftOutcome::Native, None, None, None),
        Status::Other => (LiftOutcome::Other, None, None, None),
    };

    let row = BlockRow {
        id,
        name: entry.name.clone(),
        kind: entry.kind.to_string(),
        number: entry.number,
        symbol: named.block_symbol(entry),
        language: language_label(entry.language),
        lift,
        vars_named,
        vars_proposed,
        vars_total,
        has_vars,
    };
    let payload = BlockCode {
        stl: stl_html,
        scl_anon,
        scl_named,
        refusal,
    };
    (row, payload)
}

struct VarCounts {
    named: usize,
    proposed: usize,
    total: usize,
    has_vars: bool,
}

fn block_var_counts(
    entry: &BlockEntry,
    anon: &ProgramView,
    accepted: &Names,
    waiting: &BTreeSet<(String, String)>,
) -> VarCounts {
    let Some(vars) = anon.variables(&entry.name) else {
        return VarCounts {
            named: 0,
            proposed: 0,
            total: 0,
            has_vars: false,
        };
    };
    let mut named = 0;
    let mut proposed = 0;
    for v in &vars {
        if !v.is_unnamed() || accepted.layer_name(&entry.name, &v.var).is_some() {
            named += 1;
        } else if waiting.contains(&(entry.name.clone(), v.var.clone())) {
            proposed += 1;
        }
    }
    VarCounts {
        named,
        proposed,
        total: vars.len(),
        has_vars: true,
    }
}

fn language_label(language: Language) -> String {
    match language {
        Language::Scl => "SCL".to_owned(),
        Language::Stl => "STL".to_owned(),
        Language::Db => "DB".to_owned(),
        // LAD and FBD are shown by their code, as before they had a name.
        Language::Lad | Language::Fbd | Language::Other(_) => {
            format!("language {}", language.code())
        }
    }
}

/// Strips per-block byte offsets like ` (at byte 130 of the code)` so the
/// summary groups identical refusal kinds together.
fn group_refusal_reason(reason: &str) -> String {
    match reason.rfind(" (at byte ") {
        Some(idx) if reason.ends_with(')') => reason[..idx].to_owned(),
        _ => reason.to_owned(),
    }
}

fn block_type_order(kind: &str) -> u8 {
    match kind {
        "OB" => 0,
        "FB" => 1,
        "FC" => 2,
        "DB" => 3,
        "UDT" => 4,
        "SFB" => 5,
        "SFC" => 6,
        _ => 7,
    }
}

/// Returns only the final component of a path so user disk paths never leak
/// into a shared report.
pub(crate) fn file_name_only(path: &Path) -> String {
    path.file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "project".to_owned())
}

/// Extracts only the final path segment from an imported-from string (POSIX or
/// Windows separators) so originals never leak full local disk paths.
pub(crate) fn base_name_of_str(raw: &str) -> &str {
    let trimmed = raw.trim_end_matches(['/', '\\']);
    trimmed
        .rsplit(['/', '\\'])
        .next()
        .filter(|s| !s.is_empty())
        .unwrap_or(raw)
}

/// Formats today's UTC date as `YYYY-MM-DD` without pulling in a date crate
/// (Howard Hinnant's civil-from-days algorithm).
pub(crate) fn utc_date_today() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    format_utc_date((secs / 86_400) as i64)
}

fn format_utc_date(days_since_epoch: i64) -> String {
    let z = days_since_epoch + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    format!("{year:04}-{m:02}-{d:02}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utc_date_formatting_matches_known_dates() {
        assert_eq!(format_utc_date(0), "1970-01-01");
        assert_eq!(format_utc_date(19_723), "2024-01-01");
        assert_eq!(format_utc_date(19_782), "2024-02-29");
        assert_eq!(format_utc_date(20_454), "2026-01-01");
    }

    #[test]
    fn refusal_reason_grouping_strips_byte_offsets() {
        assert_eq!(
            group_refusal_reason(
                "a value used as another type than its own (at byte 130 of the code)"
            ),
            "a value used as another type than its own"
        );
        assert_eq!(
            group_refusal_reason("plain reason without offset"),
            "plain reason without offset"
        );
    }

    #[test]
    fn path_sanitization_strips_directories() {
        assert_eq!(
            file_name_only(Path::new("/home/user/secret/plant.sclb")),
            "plant.sclb"
        );
        assert_eq!(base_name_of_str("/home/user/upload/plantup/"), "plantup");
        assert_eq!(
            base_name_of_str(r"C:\Plants\Line1\IOLIST.tsv"),
            "IOLIST.tsv"
        );
    }
}
