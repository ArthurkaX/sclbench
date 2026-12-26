//! `sclbench online compare`: the blocks of a CPU, as `s7daemon-cli online-list`
//! (over `s7com32.exe`, STEP 7's COM interface) listed them, against the blocks of the
//! offline project.
//!
//! The listing gives each CPU block's code time and work memory size, and
//! STEP 7's own compare (`CompareOnlineOfflineEx`) of each block on both
//! sides. The project's files give the offline side: the code subblock's
//! `TIMESTAMP1`, which is the time STEP 7 shows under Code, "Last modified",
//! and its MC7 length, which is the work memory size less 36 bytes (all 140
//! OBs, FCs, FBs and DBs of the probe project on 12-10). Time and size alone
//! miss a change that keeps both (a constant changed in place) and flag a
//! block compiled again unchanged; STEP 7's compare, when it ran, tells those
//! apart, and decides.
//!
//! A DB STEP 7's compare calls different at the same size is `values`: its
//! actual values (and its time stamps) differ, the layout the size shows does
//! not. That is what most of a real run's `differs` were (607 of 609). The size
//! is the only layout evidence the listing carries, so a structure changed in
//! place (a UDT-based DB against the CPU's flat upload, the same number of
//! bytes) is in `values` too: the command still ends with exit 1 on it, and only
//! a read of the CPU block (an upload, `project diff-text` or
//! `verify --reconcile`) tells the two apart. `--upload` supplies an upload the
//! user has: each `values` DB is compared with the upload's block by
//! `verify --reconcile`'s rule (only `VALUES` differing is the plant running,
//! anything else is a layout difference), and a DB the upload lacks or whose CPU
//! time is newer than the upload's stays `values`, marked `unchecked`.

mod listing;

use super::super::core::subblocks::code_subblock;
use super::super::{blocks_in, open, program_id};
use super::equivalence;
use crate::exit::Failure;
use listing::{Listing, Props, Row, Step7};
use sclbench_s7p::{Block, BlockType, Timestamp};
use serde_json::json;
use std::{collections::BTreeMap, path::Path};

pub struct Options {
    pub folder: Option<String>,
    /// An upload of the CPU: a STEP 7 project folder, `PROJECT:FOLDER` or a `.sclb`.
    pub upload: Option<String>,
    /// Only these blocks (the single-block recheck after a take); empty compares all.
    pub only: Vec<String>,
    pub json: bool,
}

/// A CPU loads these; UDTs and VATs stay in the project.
fn loadable(kind: BlockType) -> bool {
    matches!(
        kind,
        BlockType::Ob
            | BlockType::Fc
            | BlockType::Fb
            | BlockType::Db
            | BlockType::Sfc
            | BlockType::Sfb
    )
}

/// A block of the CPU's operating system: one only in the CPU is no difference.
fn is_system(name: &str) -> bool {
    name.starts_with("SFC") || name.starts_with("SFB")
}

/// The offline side as the project's files hold it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Offline {
    modified: Option<String>,
    size: Option<u32>,
}

impl Offline {
    fn of(block: &Block) -> Self {
        let sub = code_subblock(block);
        // an SFC or SFB holds a stub: COM gives no size for it either
        let size = matches!(
            block.kind,
            BlockType::Ob | BlockType::Fc | BlockType::Fb | BlockType::Db
        )
        .then(|| {
            sub.and_then(|s| u32::try_from(s.lengths[0]).ok())
                .map(|n| n + 36)
        })
        .flatten();
        Self {
            modified: sub.and_then(|s| s.code_timestamp()).map(|t| t.to_string()),
            size,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Field {
    CodeTime,
    Size,
    Compare,
    /// The DB's layout differs from the upload's, by `verify --reconcile`'s rule.
    Layout,
}

impl Field {
    fn key(self) -> &'static str {
        match self {
            Self::CodeTime => "code_time",
            Self::Size => "size",
            Self::Compare => "step7",
            Self::Layout => "layout",
        }
    }
}

/// What `--upload` said about a DB the listing called `values`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum UploadCheck {
    /// The upload holds the DB and its layout equals the offline one: `values` stays.
    LayoutEqual,
    /// The upload holds the DB and its layout differs: `differs` with field `layout`.
    LayoutDiffers,
    /// The upload does not hold the DB: no evidence.
    UncheckedMissing,
    /// The CPU block is newer than the upload (its newest block or its own copy): the upload
    /// says nothing about it.
    UncheckedNewer,
}

impl UploadCheck {
    fn json_state(self) -> &'static str {
        match self {
            Self::LayoutEqual | Self::LayoutDiffers => "checked",
            Self::UncheckedMissing | Self::UncheckedNewer => "unchecked",
        }
    }

    fn json_reason(self) -> Option<&'static str> {
        match self {
            Self::UncheckedMissing => Some("not in upload"),
            Self::UncheckedNewer => Some("CPU block newer than upload"),
            Self::LayoutEqual | Self::LayoutDiffers => None,
        }
    }
}

/// An upload project the user has, read once for the `--upload` check.
struct Upload {
    label: String,
    blocks: Vec<Block>,
    oldest: Option<Timestamp>,
    newest: Option<Timestamp>,
}

impl Upload {
    fn load(spec: &str) -> Result<Self, Failure> {
        let (path, folder) = match spec.rsplit_once(':') {
            Some((path, folder))
                if !Path::new(spec).exists() && !path.is_empty() && !folder.is_empty() =>
            {
                (path, Some(folder))
            }
            _ => (spec, None),
        };
        if !Path::new(path).exists() {
            return Err(Failure::input(format!(
                "--upload {spec}: neither a STEP 7 project folder nor a .sclb"
            )));
        }
        let project = open(Path::new(path))?;
        let id = program_id(&project, folder)
            .map_err(|e| Failure::input(format!("--upload {spec}: {}", e.message())))?;
        let blocks = blocks_in(&project, Some(&id))?;
        let mut oldest: Option<Timestamp> = None;
        let mut newest: Option<Timestamp> = None;
        for block in blocks.iter().filter(|b| loadable(b.kind)) {
            let Some(time) = code_subblock(block).and_then(|s| s.code_timestamp()) else {
                continue;
            };
            if oldest.is_none_or(|t| time < t) {
                oldest = Some(time);
            }
            if newest.is_none_or(|t| time > t) {
                newest = Some(time);
            }
        }
        Ok(Self {
            label: format!("{path} folder {id}"),
            blocks,
            oldest,
            newest,
        })
    }

    fn block(&self, name: &str) -> Option<&Block> {
        self.blocks
            .iter()
            .filter(|b| loadable(b.kind))
            .find(|b| format!("{}{}", b.kind, b.number) == name)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct UploadStats {
    checked: usize,
    layout_differs: usize,
    unchecked_missing: usize,
    unchecked_newer: usize,
}

impl UploadStats {
    fn unchecked(self) -> usize {
        self.unchecked_missing + self.unchecked_newer
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Verdict {
    /// `by_step7`: STEP 7's compare said so; else time and size are equal.
    Equal {
        by_step7: bool,
    },
    /// STEP 7: only a DB's actual values differ, the plant running.
    ValuesOnly,
    /// STEP 7: only the time stamps differ, compiled again from the same source.
    TimeOnly,
    /// A DB whose size is the same and that STEP 7's compare says differs: its actual values
    /// (and possibly its time stamps), not the layout the size would show. The size is the
    /// only layout evidence the listing carries: a structure changed in place (a UDT-based
    /// DB against a flat upload) keeps the size and lands here too,
    /// so this verdict still ends the command with exit 1 (as the `differs` it was).
    Values,
    Differs(Vec<Field>),
    OnlyCpu,
    OnlyOffline,
}

impl Verdict {
    fn key(&self) -> &'static str {
        match self {
            Self::Equal { .. } => "equal",
            Self::ValuesOnly => "values_only",
            Self::TimeOnly => "time_only",
            Self::Values => "values",
            Self::Differs(_) => "differs",
            Self::OnlyCpu => "only_cpu",
            Self::OnlyOffline => "only_offline",
        }
    }

    fn label(&self) -> String {
        match self {
            Self::Equal { by_step7: true } => "equal".into(),
            Self::Equal { by_step7: false } => "equal by time and size".into(),
            Self::ValuesOnly => "equal, DB actual values differ".into(),
            Self::TimeOnly => "same code, time stamps differ".into(),
            Self::Values => "differs (DB actual values only: same size)".into(),
            Self::Differs(fields) => {
                let names: Vec<&str> = fields.iter().map(|f| f.key()).collect();
                format!("differs ({})", names.join(", "))
            }
            Self::OnlyCpu => "only in CPU".into(),
            Self::OnlyOffline => "only offline (not loaded)".into(),
        }
    }

    /// The verdicts that end the command with exit 1.
    fn fails(&self) -> bool {
        matches!(
            self,
            Self::Differs(_) | Self::Values | Self::OnlyCpu | Self::OnlyOffline
        )
    }
}

/// A block on both sides: what time, size and STEP 7's compare say together. `is_db` decides
/// whether STEP 7's `differs` at an equal size is the DB's actual values ([`Verdict::Values`])
/// or, for code, the unchanged case it stays: a code block's changed constant of the same size
/// is a real difference.
fn judge(cpu: &Props, offline: &Offline, step7: &Step7, is_db: bool) -> Verdict {
    let mut fields = Vec::new();
    if cpu.modified.is_some() && offline.modified.is_some() && cpu.modified != offline.modified {
        fields.push(Field::CodeTime);
    }
    if let (Some(a), Some(b)) = (cpu.size, offline.size)
        && a != b
    {
        fields.push(Field::Size);
    }
    let same_layout = is_db && !fields.contains(&Field::Size);
    match step7 {
        // STEP 7 compares the DB's layout and values, the size only its total length
        Step7::Differs | Step7::ValuesOnly if same_layout => Verdict::Values,
        Step7::Differs => {
            fields.push(Field::Compare);
            Verdict::Differs(fields)
        }
        // the compare reads the code: a time stamp alone is no difference
        Step7::TimeOnly if !fields.contains(&Field::Size) => Verdict::TimeOnly,
        Step7::Equal | Step7::ValuesOnly if !fields.is_empty() => Verdict::Differs(fields),
        Step7::Equal => Verdict::Equal { by_step7: true },
        Step7::ValuesOnly => Verdict::ValuesOnly,
        _ if fields.is_empty() => Verdict::Equal { by_step7: false },
        _ => Verdict::Differs(fields),
    }
}

struct Line {
    block: String,
    verdict: Verdict,
    cpu: Option<Props>,
    offline: Option<Offline>,
    step7: Step7,
    upload: Option<UploadCheck>,
}

impl Line {
    fn detail(&self) -> String {
        let mut parts = Vec::new();
        let show = |v: Option<&String>| v.map_or("-".to_owned(), Clone::clone);
        let cpu_time = self.cpu.as_ref().and_then(|c| c.modified.as_ref());
        let off_time = self.offline.as_ref().and_then(|o| o.modified.as_ref());
        if cpu_time.is_some() || off_time.is_some() {
            parts.push(format!(
                "code time cpu {} offline {}",
                show(cpu_time),
                show(off_time)
            ));
        }
        let size = |v: Option<u32>| v.map_or("-".to_owned(), |n| n.to_string());
        if let (Some(c), Some(o)) = (&self.cpu, &self.offline)
            && c.size != o.size
        {
            parts.push(format!(
                "size cpu {} offline {}",
                size(c.size),
                size(o.size)
            ));
        }
        if self.step7 != Step7::NotRun {
            parts.push(format!("STEP 7: {}", self.step7.label()));
        }
        match self.upload {
            Some(UploadCheck::LayoutEqual) => parts.push("upload: layout equal".into()),
            Some(UploadCheck::LayoutDiffers) => parts.push("upload: layout differs".into()),
            Some(UploadCheck::UncheckedMissing) => parts.push("unchecked: not in upload".into()),
            Some(UploadCheck::UncheckedNewer) => {
                parts.push("unchecked: CPU block newer than upload".into());
            }
            None => {}
        }
        parts.join("; ")
    }
}

/// The CPU's blocks of the listing against the offline blocks of `folder`; with `only`,
/// just those blocks.
fn lines(listing: &Listing, offline: &[Block], only: &[String]) -> (Vec<Line>, Vec<String>) {
    let wanted: std::collections::BTreeSet<String> = only
        .iter()
        .map(|s| s.trim().to_ascii_uppercase())
        .filter(|s| !s.is_empty())
        .collect();
    let wanted_block =
        |name: &str| wanted.is_empty() || wanted.contains(&name.to_ascii_uppercase());
    let mut by_name: BTreeMap<String, (Option<&Row>, Option<Offline>)> = BTreeMap::new();
    for block in offline.iter().filter(|b| loadable(b.kind)) {
        let name = format!("{}{}", block.kind, block.number);
        if !wanted_block(&name) {
            continue;
        }
        by_name.entry(name).or_default().1 = Some(Offline::of(block));
    }
    for row in &listing.rows {
        if !wanted_block(&row.block) {
            continue;
        }
        by_name.entry(row.block.clone()).or_default().0 = Some(row);
    }
    let mut stale = Vec::new();
    let mut out = Vec::new();
    for (block, (row, offline)) in by_name {
        // the offline columns of the listing were read from the project STEP 7 had open
        if let (Some(listed), Some(found)) = (row.and_then(|r| r.offline.as_ref()), &offline)
            && (listed.modified != found.modified
                || (listed.size.is_some() && listed.size != found.size))
        {
            stale.push(block.clone());
        }
        let cpu = row.and_then(|r| r.cpu.clone());
        let step7 = row.map_or(Step7::NotRun, |r| r.step7.clone());
        let is_db = block.starts_with("DB");
        let verdict = match (&cpu, &offline) {
            (Some(c), Some(o)) => judge(c, o, &step7, is_db),
            (Some(_), None) if is_system(&block) => continue,
            (Some(_), None) => Verdict::OnlyCpu,
            (None, Some(_)) if is_system(&block) => continue,
            (None, Some(_)) => Verdict::OnlyOffline,
            (None, None) => continue,
        };
        out.push(Line {
            block,
            verdict,
            cpu,
            offline,
            step7,
            upload: None,
        });
    }
    (out, stale)
}

/// Checks every `values` DB of the listing against `upload` by `verify --reconcile`'s rule: a
/// layout that differs becomes `differs` (field `layout`), an equal one stays `values`; a DB
/// the upload lacks, or the CPU changed after the upload was made (the CPU's modified time is
/// newer than the upload's newest block time, or than the upload's copy of that block), stays
/// `values` and is marked `unchecked`.
fn apply_upload(lines: &mut [Line], offline: &[Block], upload: &Upload) -> UploadStats {
    let offline_by: BTreeMap<String, &Block> = offline
        .iter()
        .filter(|b| loadable(b.kind))
        .map(|b| (format!("{}{}", b.kind, b.number), b))
        .collect();
    let mut stats = UploadStats::default();
    for line in lines.iter_mut().filter(|l| l.verdict == Verdict::Values) {
        let Some(upload_block) = upload.block(&line.block) else {
            line.upload = Some(UploadCheck::UncheckedMissing);
            stats.unchecked_missing += 1;
            continue;
        };
        let cpu_time = line.cpu.as_ref().and_then(|c| c.modified.as_deref());
        let newer = |t: &Timestamp| cpu_time.is_some_and(|c| c > t.to_string().as_str());
        let stale = upload.newest.as_ref().is_some_and(newer)
            || code_subblock(upload_block)
                .and_then(|s| s.code_timestamp())
                .as_ref()
                .is_some_and(newer);
        if stale {
            line.upload = Some(UploadCheck::UncheckedNewer);
            stats.unchecked_newer += 1;
            continue;
        }
        let Some(offline_block) = offline_by.get(&line.block) else {
            line.upload = Some(UploadCheck::UncheckedMissing);
            stats.unchecked_missing += 1;
            continue;
        };
        stats.checked += 1;
        let layout_differs = equivalence::diff_fields(offline_block, upload_block)
            .iter()
            .any(|f| *f != "VALUES");
        if layout_differs {
            line.verdict = Verdict::Differs(vec![Field::Layout]);
            line.upload = Some(UploadCheck::LayoutDiffers);
            stats.layout_differs += 1;
        } else {
            line.upload = Some(UploadCheck::LayoutEqual);
        }
    }
    stats
}

pub fn compare(project: &Path, tsv: &Path, opts: &Options) -> Result<(), Failure> {
    let text = std::fs::read_to_string(tsv)
        .map_err(|e| Failure::input(format!("{}: {e}", tsv.display())))?;
    let listing =
        listing::parse(&text).map_err(|e| Failure::input(format!("{}: {e}", tsv.display())))?;
    let proj = open(project)?;
    let folder = program_id(&proj, opts.folder.as_deref())?;
    let blocks = blocks_in(&proj, Some(&folder))?;
    let upload = match opts.upload.as_deref() {
        Some(spec) => Some(Upload::load(spec)?),
        None => None,
    };
    let (mut lines, stale) = lines(&listing, &blocks, &opts.only);
    let stats = match &upload {
        Some(upload) => apply_upload(&mut lines, &blocks, upload),
        None => UploadStats::default(),
    };
    if !stale.is_empty() {
        let shown: Vec<&str> = stale.iter().take(10).map(String::as_str).collect();
        eprintln!(
            "warning: the listing's offline columns differ from {} for {} block(s) ({}): it was listed against another project, or the project changed since",
            project.display(),
            stale.len(),
            shown.join(", ")
        );
    }
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for line in &lines {
        *counts.entry(line.verdict.key()).or_default() += 1;
    }
    if opts.json {
        print_json(&listing, &lines, &counts, &stale, upload.as_ref(), stats)?;
    } else {
        if let Some(upload) = &upload {
            let show = |t: Option<Timestamp>| t.map_or("-".to_owned(), |t| t.to_string());
            outln!(
                "upload {}: {} blocks, code time {} .. {}; layout checked for {} values ({} layout differs), unchecked {} ({} not in upload, {} newer than upload)",
                upload.label,
                upload.blocks.len(),
                show(upload.oldest),
                show(upload.newest),
                stats.checked,
                stats.layout_differs,
                stats.unchecked(),
                stats.unchecked_missing,
                stats.unchecked_newer
            )?;
        }
        for line in &lines {
            outln!(
                "{}\t{}\t{}",
                line.block,
                line.verdict.label(),
                line.detail()
            )?;
        }
        let summary: Vec<String> = counts.iter().map(|(k, n)| format!("{k} {n}")).collect();
        outln!("{} blocks: {}", lines.len(), summary.join(", "))?;
    }
    match lines.iter().any(|l| l.verdict.fails()) {
        true => Err(Failure::input_reported()),
        false => Ok(()),
    }
}

fn print_json(
    listing: &Listing,
    lines: &[Line],
    counts: &BTreeMap<&str, usize>,
    stale: &[String],
    upload: Option<&Upload>,
    stats: UploadStats,
) -> Result<(), Failure> {
    let blocks: Vec<_> = lines
        .iter()
        .map(|l| {
            let fields: Vec<&str> = match &l.verdict {
                Verdict::Differs(f) => f.iter().map(|f| f.key()).collect(),
                _ => Vec::new(),
            };
            json!({
                "block": l.block,
                "verdict": l.verdict.key(),
                "fields": fields,
                "cpu": l.cpu.as_ref().map(|c| json!({"modified": c.modified, "size": c.size, "language": c.language})),
                "offline": l.offline.as_ref().map(|o| json!({"modified": o.modified, "size": o.size})),
                "step7": l.step7.label(),
                "upload": l.upload.map(UploadCheck::json_state),
                "upload_reason": l.upload.and_then(UploadCheck::json_reason),
            })
        })
        .collect();
    let doc = json!({
        "listed": listing.meta("listed"),
        "cpu_project": listing.meta("project"),
        "program": listing.meta("program"),
        "module_state": listing.meta("module_state"),
        "counts": counts,
        "stale_offline_columns": stale,
        "upload": upload.map(|u| json!({
            "at": u.label,
            "blocks": u.blocks.len(),
            "oldest": u.oldest.map(|t| t.to_string()),
            "newest": u.newest.map(|t| t.to_string()),
            "checked": stats.checked,
            "layout_differs": stats.layout_differs,
            "unchecked": stats.unchecked(),
            "unchecked_missing": stats.unchecked_missing,
            "unchecked_newer": stats.unchecked_newer,
        })),
        "blocks": blocks,
    });
    outln!(
        "{}",
        serde_json::to_string_pretty(&doc).map_err(|e| Failure::input(e.to_string()))?
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cpu(modified: &str, size: u32) -> Props {
        Props {
            modified: Some(modified.into()),
            size: Some(size),
            language: "STL".into(),
        }
    }

    fn off(modified: &str, size: u32) -> Offline {
        Offline {
            modified: Some(modified.into()),
            size: Some(size),
        }
    }

    const T1: &str = "2026-12-10 12:15:28";
    const T2: &str = "2026-12-10 12:17:03";

    /// The blocks of the PLCSIM probe of 12-10, each with what STEP 7 said; the DB cases are
    /// the shapes a real run showed (DB actual values at an equal size, and the three that
    /// really differ: code, size, and a structure changed in place).
    #[test]
    fn verdicts_of_the_probe_blocks() {
        use Field::*;
        let cases = [
            (
                "unchanged",
                cpu(T1, 44),
                off(T1, 44),
                Step7::Equal,
                false,
                Verdict::Equal { by_step7: true },
            ),
            (
                "unchanged, no compare",
                cpu(T1, 44),
                off(T1, 44),
                Step7::NotRun,
                false,
                Verdict::Equal { by_step7: false },
            ),
            (
                "other constant, same size",
                cpu(T1, 44),
                off(T2, 44),
                Step7::Differs,
                false,
                Verdict::Differs(vec![CodeTime, Compare]),
            ),
            (
                "compiled again unchanged",
                cpu(T1, 44),
                off(T2, 44),
                Step7::TimeOnly,
                false,
                Verdict::TimeOnly,
            ),
            (
                "DB member added",
                cpu(T1, 38),
                off(T2, 40),
                Step7::Differs,
                true,
                Verdict::Differs(vec![CodeTime, Size, Compare]),
            ),
            (
                "DB actual values",
                cpu(T1, 38),
                off(T1, 38),
                Step7::ValuesOnly,
                true,
                Verdict::Values,
            ),
            (
                "DB actual values and time, same size (the 607)",
                cpu(T1, 512),
                off(T2, 512),
                Step7::Differs,
                true,
                Verdict::Values,
            ),
            // the size cannot see it: a UDT-based DB against the CPU's flat upload, same size
            (
                "DB structure changed in place",
                cpu(T1, 512),
                off(T2, 512),
                Step7::Differs,
                true,
                Verdict::Values,
            ),
            (
                "no compare, time differs",
                cpu(T1, 44),
                off(T2, 44),
                Step7::NotRun,
                false,
                Verdict::Differs(vec![CodeTime]),
            ),
            (
                "compare failed",
                cpu(T1, 44),
                off(T1, 46),
                Step7::Error("x".into()),
                false,
                Verdict::Differs(vec![Size]),
            ),
            (
                "equal by STEP 7 but sizes differ",
                cpu(T1, 44),
                off(T1, 46),
                Step7::Equal,
                true,
                Verdict::Differs(vec![Size]),
            ),
        ];
        for (what, c, o, step7, is_db, want) in cases {
            assert_eq!(judge(&c, &o, &step7, is_db), want, "{what}");
        }
    }

    #[test]
    fn verdicts_fail_as_documented() {
        let fails = [
            (Verdict::Equal { by_step7: true }, false),
            (Verdict::ValuesOnly, false),
            (Verdict::TimeOnly, false),
            (Verdict::Values, true),
            (Verdict::Differs(vec![Field::Size]), true),
            (Verdict::OnlyCpu, true),
            (Verdict::OnlyOffline, true),
        ];
        for (verdict, want) in fails {
            assert_eq!(verdict.fails(), want, "{verdict:?}");
        }
    }

    fn raw_stamp(text: &str) -> Vec<u8> {
        let p: Vec<i64> = text
            .split(['-', ' ', ':'])
            .map(|s| s.parse().unwrap())
            .collect();
        let days = days_from_civil(p[0], p[1], p[2]) - 5113;
        let ms = ((p[3] * 3600 + p[4] * 60 + p[5]) * 1000) as u32;
        let mut out = ms.to_be_bytes().to_vec();
        out.extend_from_slice(&(days as u16).to_be_bytes());
        out
    }

    fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
        let y = if m <= 2 { y - 1 } else { y };
        let era = y.div_euclid(400);
        let yoe = y - era * 400;
        let mp = (m + 9) % 12;
        let doy = (153 * mp + 2) / 5 + d - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        era * 146097 + doe - 719468
    }

    fn ts(text: &str) -> Timestamp {
        Timestamp::decode(&raw_stamp(text)).expect("synthetic timestamp")
    }

    fn db(number: u32, code: &[u8], iface: &[u8], time: &str) -> Block {
        use sclbench_s7p::{Language, Subblock, SubblockKind};
        Block {
            problems: Vec::new(),
            id: String::new(),
            kind: BlockType::Db,
            number,
            language: Language::Scl,
            family: Vec::new(),
            name: Vec::new(),
            author: Vec::new(),
            version: Vec::new(),
            subblocks: vec![Subblock {
                attributes: 0,

                password: 0,
                kind: SubblockKind::from_code(10),
                instance_access: None,
                language: Language::Scl,
                lengths: [code.len(), iface.len(), 0],
                local_data_length: 0,
                code: code.to_vec(),
                interface: iface.to_vec(),
                extra: Vec::new(),
                timestamp1: raw_stamp(time),
                timestamp2: Vec::new(),
                author: Vec::new(),
                family: Vec::new(),
                name: Vec::new(),
                version: Vec::new(),
            }],
        }
    }

    fn line(block: &str, modified: &str, size: u32) -> Line {
        Line {
            block: block.into(),
            verdict: Verdict::Values,
            cpu: Some(cpu(modified, size)),
            offline: Some(off(modified, size)),
            step7: Step7::Differs,
            upload: None,
        }
    }

    /// A `values` DB is checked against the upload by the reconcile rule: a layout that differs
    /// becomes `differs (layout)`; equal layout stays `values`; a DB the upload lacks, or the
    /// CPU changed after the upload's newest block or after the upload's own copy, stays
    /// `values` and is marked `unchecked`.
    #[test]
    fn upload_checks_values_by_the_reconcile_rule_and_marks_the_stale_unchecked() {
        let t_cpu = "2026-05-01 10:00:00";
        let t_new = "2026-07-01 10:00:00";
        let off = |n: u32| db(n, &[1, 2], &[5, 5], t_cpu);
        let offline = vec![off(1), off(2), off(3), off(4), off(5), off(6)];
        let upload = Upload {
            label: "upl".into(),
            blocks: vec![
                // layout equal: only the values differ from offline
                db(1, &[1, 3], &[5, 5], t_cpu),
                // layout differs: the interface changed
                db(2, &[1, 2], &[5, 6], t_cpu),
                // DB3 is not in the upload
                // DB4: the CPU time is newer than both its copy and the upload's newest block
                db(4, &[1, 2], &[5, 5], "2026-01-01 00:00:00"),
                // DB5: newer than its own copy though not than the upload's newest block
                db(5, &[1, 2], &[5, 5], "2026-04-01 00:00:00"),
                // DB6: newer than the upload's newest block
                db(6, &[1, 2], &[5, 5], t_cpu),
            ],
            oldest: Some(ts("2026-01-01 00:00:00")),
            newest: Some(ts("2026-06-01 00:00:00")),
        };
        let mut lines: Vec<Line> = vec![
            line("DB1", t_cpu, 40),
            line("DB2", t_cpu, 40),
            line("DB3", t_cpu, 40),
            line("DB4", t_new, 40),
            line("DB5", t_cpu, 40),
            line("DB6", t_new, 40),
        ];
        let stats = apply_upload(&mut lines, &offline, &upload);
        assert_eq!(lines[0].verdict, Verdict::Values);
        assert_eq!(lines[0].upload, Some(UploadCheck::LayoutEqual));
        assert_eq!(lines[1].verdict, Verdict::Differs(vec![Field::Layout]));
        assert_eq!(lines[1].upload, Some(UploadCheck::LayoutDiffers));
        assert_eq!(lines[2].verdict, Verdict::Values);
        assert_eq!(lines[2].upload, Some(UploadCheck::UncheckedMissing));
        assert_eq!(lines[3].upload, Some(UploadCheck::UncheckedNewer));
        assert_eq!(lines[4].upload, Some(UploadCheck::UncheckedNewer));
        assert_eq!(lines[5].upload, Some(UploadCheck::UncheckedNewer));
        assert_eq!(
            stats,
            UploadStats {
                checked: 2,
                layout_differs: 1,
                unchecked_missing: 1,
                unchecked_newer: 3,
            }
        );
        assert!(lines[1].detail().ends_with("upload: layout differs"));
        assert!(lines[2].detail().ends_with("unchecked: not in upload"));
        assert!(
            lines[4]
                .detail()
                .ends_with("unchecked: CPU block newer than upload")
        );
        assert_eq!(Field::Layout.key(), "layout");
    }

    #[test]
    fn only_one_block_keeps_just_that_line() {
        let listing = Listing {
            meta: Vec::new(),
            rows: vec![
                Row {
                    block: "FC1".into(),
                    cpu: Some(cpu(T1, 44)),
                    offline: None,
                    step7: Step7::NotRun,
                },
                Row {
                    block: "FC2".into(),
                    cpu: Some(cpu(T1, 44)),
                    offline: None,
                    step7: Step7::NotRun,
                },
            ],
        };
        let (all, _) = lines(&listing, &[], &[]);
        assert_eq!(
            all.iter().map(|l| l.block.as_str()).collect::<Vec<_>>(),
            ["FC1", "FC2"]
        );
        let (one, _) = lines(&listing, &[], &["fc1".into()]);
        assert_eq!(one.len(), 1);
        assert_eq!(one[0].block, "FC1");
        let (two, _) = lines(&listing, &[], &["FC1".into(), "FC2".into()]);
        assert_eq!(
            two.iter().map(|l| l.block.as_str()).collect::<Vec<_>>(),
            ["FC1", "FC2"]
        );
        let (none, _) = lines(&listing, &[], &["FC9".into()]);
        assert!(none.is_empty());
    }

    /// The Rust online path: the COM helper the session runs and the CLI module around it.
    /// `never` tests in s7com read all helper files; this one also guards the CLI side.
    #[test]
    fn rust_online_path_writes_nothing_to_a_cpu() {
        const HELPER: &str = include_str!("../../../../../../tools/s7com/src/helper/online.rs");
        const CLI: &str = include_str!("../../../../../../tools/s7daemon/src/step7/online.rs");

        // No CPU-writing COM member is named in the online path. The dispatch in helper/mod.rs
        // also names the guarded PLCSIM commands (smoke.rs); s7com's `never` test checks them.
        for (file, source) in [("helper/online.rs", HELPER), ("s7daemon/online.rs", CLI)] {
            let code = strip_rust_comments(source);
            let lowered = code.to_ascii_lowercase();
            for word in [
                "download",
                "newstart",
                "restart",
                "setstate",
                "mres",
                "writedatablockvalue",
                "encrypt",
                "decrypt",
                "setpginterface",
                "hcpu",
                "doverb",
                "s7prosim",
                "writetoplcmemorycard",
                "unattendedservermode",
            ] {
                assert!(!lowered.contains(word), "{file} holds `{word}`");
            }
            for member in [
                "Download",
                "NewStart",
                "Restart",
                "Stop",
                "Reset",
                "Compress",
                "Remove",
                "WriteToPlcMemoryCard",
            ] {
                assert!(
                    !code.contains(&format!("\"{member}\"")),
                    "{file} names {member}"
                );
            }
        }

        // The helper's own COM method calls: only STEP 7's compare (a read) and Upload(1) on
        // the copy project's online block; its object reads are OnlineBlocks.
        let code = strip_rust_comments(HELPER);
        let mut calls = Vec::new();
        let mut objects = Vec::new();
        for marker in [".call(", ".call_ref_i32(", ".object("] {
            let mut rest = code.as_str();
            while let Some(at) = rest.find(marker) {
                let after = &rest[at + marker.len()..];
                let name = string_literal(after).unwrap_or_default();
                if name.is_empty() {
                    panic!("{marker} with a computed member name: {after:.40}");
                }
                if marker == ".object(" {
                    objects.push(name);
                } else {
                    calls.push((marker, name));
                }
                rest = after;
            }
        }
        assert!(
            calls
                .iter()
                .any(|(_, name)| name == "CompareOnlineOfflineEx"),
            "the scan found no compare: {calls:?}"
        );
        for (_, name) in &calls {
            assert!(
                name == "CompareOnlineOfflineEx" || name == "Upload",
                "online helper calls .{name}("
            );
        }
        assert!(
            calls.iter().filter(|(_, name)| name == "Upload").count() == 1,
            "Upload is called once, into the scratch copy"
        );
        assert!(code.contains("\"Upload\", vec![Variant::int(1)]"));
        for name in objects {
            assert_eq!(name, "OnlineBlocks", "online helper reads object {name}");
        }
        assert!(!code.contains("PROPERTYPUT"));
        assert!(!code.to_ascii_lowercase().contains("unattended"));

        // The CLI wraps the Step7 trait and never reaches a COM object itself.
        let cli = strip_rust_comments(CLI);
        assert!(cli.contains(".online_list("), "CLI calls online_list");
        assert!(cli.contains(".online_upload("), "CLI calls online_upload");
        assert!(
            !cli.contains("ComSession") && !cli.contains(".call("),
            "the CLI does not call COM members directly"
        );
    }

    /// The first Rust string literal after `text` (skipping whitespace); `None` when it is
    /// not a literal.
    fn string_literal(text: &str) -> Option<String> {
        let mut rest = text.trim_start();
        if !rest.starts_with('"') {
            return None;
        }
        rest = &rest[1..];
        let mut out = String::new();
        let mut chars = rest.chars();
        while let Some(c) = chars.next() {
            match c {
                '"' => return Some(out),
                '\\' => out.push(chars.next()?),
                c => out.push(c),
            }
        }
        None
    }

    /// Rust source without its line and block comments (`//`, `///`, `//!`, `/* ... */`).
    fn strip_rust_comments(source: &str) -> String {
        let mut out = String::with_capacity(source.len());
        let mut chars = source.chars().peekable();
        let mut in_string = false;
        let mut escaped = false;
        while let Some(c) = chars.next() {
            if in_string {
                out.push(c);
                if escaped {
                    escaped = false;
                } else if c == '\\' {
                    escaped = true;
                } else if c == '"' {
                    in_string = false;
                }
                continue;
            }
            if c == '"' {
                in_string = true;
                out.push(c);
            } else if c == '/' && chars.peek() == Some(&'/') {
                for n in chars.by_ref() {
                    if n == '\n' {
                        out.push('\n');
                        break;
                    }
                }
            } else if c == '/' && chars.peek() == Some(&'*') {
                chars.next();
                let mut prev = ' ';
                for n in chars.by_ref() {
                    if prev == '*' && n == '/' {
                        break;
                    }
                    prev = n;
                }
            } else {
                out.push(c);
            }
        }
        out
    }
}
