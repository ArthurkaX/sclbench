//! The source status of every row of the "project against CPU" screen: does a source in
//! `Sources` define the block, does its text match the block, or why not. Read-only: one
//! `sclbench project sources --json` call for the facts of all blocks, and `project sources
//! --diff` only for the AWL sources whose stamps say they are out of step (to tell an updated
//! source with a newer time stamp from one whose text really differs). No COM, no write.

use super::common::{hides_code, unit_block_name, unit_text};
use crate::desktop::online_diff::{Block, Report, SourceInfo, SourceState};
use crate::desktop::selection::ProgramRef;
use crate::ops::sclbench_exe::Sclbench;
use crate::s7p_read::ProjectSnap;
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::{Mutex, OnceLock};

#[derive(Debug, Deserialize)]
struct SourcesDoc {
    #[serde(default)]
    sources: Vec<SourceRow>,
    #[serde(default)]
    blocks: Vec<BlockRow>,
}

#[derive(Debug, Deserialize)]
struct SourceRow {
    #[serde(default)]
    source: String,
    #[serde(default)]
    kind: String,
    #[serde(default)]
    blocks: Vec<PairRow>,
}

#[derive(Debug, Deserialize)]
struct PairRow {
    #[serde(default)]
    block: String,
    #[serde(default)]
    pair: String,
}

#[derive(Debug, Deserialize)]
struct BlockRow {
    #[serde(default)]
    block: String,
    #[serde(default)]
    state: String,
    #[serde(default)]
    label: String,
}

/// Sources the "Take from CPU" pipeline checked by compiling in scratch: `project sources`
/// keeps stamping a written source `source newer` (its block keeps its CPU stamp), and a refused
/// update would lose its reason in the stamp verdict. Remembered for the daemon session, keyed
/// by the project, program, block and source file, with the hash of the normalized source text
/// and the block's content fingerprint: the status of SCL rows stays read from stamps without
/// lifting each row, and a later edit of the file or of the block makes the mark stale.
static REMEMBERED: OnceLock<Mutex<BTreeMap<String, Remembered>>> = OnceLock::new();

#[derive(Clone, PartialEq, Eq)]
struct Remembered {
    hash: String,
    content: String,
    state: SourceState,
    detail: String,
}

fn remembered_key(project: &Path, program: &ProgramRef, block: &str, file: &str) -> String {
    format!(
        "{}|{}|{}|{}|{}",
        project
            .display()
            .to_string()
            .trim_end_matches(['\\', '/'])
            .to_ascii_lowercase(),
        program.name.to_ascii_lowercase(),
        program.parent.to_ascii_lowercase(),
        block.to_ascii_uppercase(),
        file.to_ascii_lowercase()
    )
}

fn text_hash(text: &str) -> String {
    let mut h = crate::util::Sha256::new();
    h.update(text.as_bytes());
    h.finish_hex()
}

#[allow(clippy::too_many_arguments)]
fn remember(
    project: &Path,
    program: &ProgramRef,
    block: &str,
    file: &str,
    raw: &[u8],
    content: &str,
    state: SourceState,
    detail: String,
) {
    let text = crate::blocks::normalize(&crate::blocks::decode(raw));
    let map = REMEMBERED.get_or_init(|| Mutex::new(BTreeMap::new()));
    if let Ok(mut map) = map.lock() {
        map.insert(
            remembered_key(project, program, block, file),
            Remembered {
                hash: text_hash(&text),
                content: content.to_string(),
                state,
                detail,
            },
        );
    }
}

/// Remembers that `raw` (the source just written by the pipeline) was verified against the
/// block whose content fingerprint is `content`. Called after `project sources --diff`
/// confirmed the text and the block was read.
pub fn remember_match(
    project: &Path,
    program: &ProgramRef,
    block: &str,
    file: &str,
    raw: &[u8],
    content: &str,
) {
    remember(
        project,
        program,
        block,
        file,
        raw,
        content,
        SourceState::Match,
        "text matches (checked on update)".into(),
    );
}

/// Remembers why the update of `raw` (the project's source left as it was) was refused, while
/// the block still has the content fingerprint it was read with.
pub fn remember_stale(
    project: &Path,
    program: &ProgramRef,
    block: &str,
    file: &str,
    raw: &[u8],
    detail: &str,
) {
    let Ok((program, contents)) = crate::s7p_read::block_fingerprints(project, program) else {
        return;
    };
    let Some(content) = contents.get(&block.to_ascii_uppercase()) else {
        return;
    };
    remember(
        project,
        &program,
        block,
        file,
        raw,
        content,
        SourceState::Stale,
        detail.to_string(),
    );
}

fn remembered_match(
    project: &Path,
    block: &str,
    file: &str,
    snap: Option<&ProjectSnap>,
    program: Option<&ProgramRef>,
) -> Option<Remembered> {
    let snap = snap?;
    let prog = snap.programs.iter().find(|p| {
        program.is_none_or(|want| {
            p.program.name.eq_ignore_ascii_case(&want.name)
                && (want.parent.is_empty() || p.program.parent.eq_ignore_ascii_case(&want.parent))
        })
    })?;
    let key = remembered_key(project, &prog.program, block, file);
    let map = REMEMBERED.get()?;
    let map = map.lock().ok()?;
    let found = map.get(&key)?;
    let content = prog
        .blocks
        .get(&block.to_ascii_uppercase())
        .and_then(|b| b.content.as_deref())?;
    let text = prog
        .sources
        .values()
        .find(|src| format!("{}.{}", src.name, src.kind.extension()).eq_ignore_ascii_case(file))
        .and_then(|src| src.text.as_deref())?;
    (text_hash(text) == found.hash && content == found.content).then(|| found.clone())
}

/// One source that defines a block, as `project sources --json` names it.
#[derive(Debug, Clone)]
struct Definer {
    name: String,
    kind: String,
    state: String,
    label: String,
    pair: String,
}

impl Definer {
    fn file(&self) -> String {
        format!(
            "{}.{}",
            self.name,
            match self.kind.as_str() {
                "SCL" => "scl",
                "AWL" => "awl",
                other => other,
            }
        )
    }

    fn kind_key(&self) -> Option<String> {
        match self.kind.as_str() {
            "SCL" | "AWL" => Some(self.kind.clone()),
            _ => None,
        }
    }

    fn reason(&self) -> String {
        let label = self.label.trim();
        let pair = self.pair.trim();
        match (label.is_empty(), pair.is_empty()) {
            (false, _) => label.to_string(),
            (true, false) => pair.to_string(),
            (true, true) => self.state.clone(),
        }
    }
}

/// Fills `source` on every block of `report`.
pub fn annotate_sources(
    project_dir: &Path,
    program: Option<&ProgramRef>,
    sclbench: Result<&Path, &str>,
    snap: Option<&ProjectSnap>,
    report: &mut Report,
) {
    annotate_blocks_sources(project_dir, program, sclbench, snap, &mut report.blocks);
}

/// Fills `source` on just these blocks: one `project sources --json` call for the rows of a
/// single-block recheck.
pub fn annotate_blocks_sources(
    project_dir: &Path,
    program: Option<&ProgramRef>,
    sclbench: Result<&Path, &str>,
    snap: Option<&ProjectSnap>,
    blocks: &mut [Block],
) {
    let folder = crate::s7p_read::program_folder(project_dir, program);
    let exe = sclbench.ok();
    let doc = exe.and_then(|exe| sources_doc(exe, project_dir, folder.as_deref()));
    let khp = khp_blocks(program, snap);
    let evidence = super::evidence::read_for_project(project_dir);
    let not_updated = super::evidence::read_not_updated_for_project(project_dir);
    let mut out = Vec::with_capacity(blocks.len());
    for block in blocks.iter() {
        let mut info = match &doc {
            Some(doc) => status_of(block, doc, &khp, exe, project_dir, folder.as_deref()),
            None => from_snap(block, snap, program, &khp, "project sources unavailable"),
        };
        if info.state == SourceState::Stale
            && info.kind.as_deref() == Some("SCL")
            && doc
                .as_ref()
                .is_some_and(|doc| source_newer(&block.block, doc))
            && let Some(file) = info.file.as_deref()
            && super::evidence::matches_snap(&evidence, snap, program, file, &block.block)
        {
            info.state = SourceState::Match;
            info.detail = "text matches (unchanged by the s7daemon source update)".into();
        }
        // A block s7daemon took without updating its source stays stale while its source unit
        // and block content still match that record, whatever the time stamps say. SCL has no
        // diff; an AWL row that took its `match` from time stamps alone (the diff did not run)
        // is held to the same record.
        if let Some(file) = info.file.as_deref()
            && (info.kind.as_deref() == Some("SCL")
                || (info.kind.as_deref() == Some("AWL")
                    && info.state == SourceState::Match
                    && info.detail == "by time stamps"))
            && let Some(detail) = super::evidence::matches_not_updated_snap(
                &not_updated,
                snap,
                program,
                file,
                &block.block,
            )
        {
            info.state = SourceState::Stale;
            info.detail = detail;
        }
        // After the record: the reason of an update refused in this session says more.
        if info.kind.as_deref() == Some("SCL")
            && let Some(file) = info.file.as_deref()
            && let Some(known) = remembered_match(project_dir, &block.block, file, snap, program)
            && (known.state == SourceState::Match || info.state == SourceState::Stale)
        {
            info.state = known.state;
            info.detail = known.detail;
        }
        out.push(info);
    }
    for (block, info) in blocks.iter_mut().zip(out) {
        block.source = info;
    }
}

fn sources_doc(exe: &Path, project: &Path, folder: Option<&str>) -> Option<SourcesDoc> {
    let mut args = vec![
        "project".to_string(),
        "sources".to_string(),
        project.display().to_string(),
        "--json".to_string(),
    ];
    if let Some(folder) = folder {
        args.extend(["--folder".to_string(), folder.to_string()]);
    }
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    let ran = Sclbench {
        exe: exe.to_path_buf(),
    }
    .run(&refs)
    .ok()?;
    if ran.code != Some(0) && ran.code != Some(1) {
        return None;
    }
    serde_json::from_str::<SourcesDoc>(ran.stdout.trim()).ok()
}

/// Blocks `sclbench project sources --json` reports in step before an update: the proof that
/// an untouched unit was in step before s7daemon changed another unit of its source.
pub(super) fn in_step_blocks(exe: &Path, project: &Path, program: &ProgramRef) -> BTreeSet<String> {
    let folder = crate::s7p_read::program_folder(project, Some(program));
    let Some(doc) = sources_doc(exe, project, folder.as_deref()) else {
        return BTreeSet::new();
    };
    let snap = crate::s7p_read::read_project(project).ok();
    in_step_from(&doc, snap.as_ref(), project, program)
}

/// The blocks `doc` calls in step, minus any whose block content and source unit still match
/// a "source not updated" record: such a block was taken without its source and is never
/// treated as in step by a later update.
fn in_step_from(
    doc: &SourcesDoc,
    snap: Option<&ProjectSnap>,
    project: &Path,
    program: &ProgramRef,
) -> BTreeSet<String> {
    let mut blocks: BTreeSet<String> = doc
        .blocks
        .iter()
        .filter(|b| b.state == "in_step")
        .map(|b| b.block.to_ascii_uppercase())
        .collect();
    let not_updated = super::evidence::read_not_updated_for_project(project);
    if not_updated.is_empty() || blocks.is_empty() {
        return blocks;
    }
    blocks.retain(|block| {
        let Some(file) = definders(block, doc).first().map(Definer::file) else {
            return !super::evidence::has_not_updated(&not_updated, program, block);
        };
        let Some(snap) = snap else {
            return !super::evidence::has_not_updated(&not_updated, program, block);
        };
        if super::evidence::matches_not_updated_snap(
            &not_updated,
            Some(snap),
            Some(program),
            &file,
            block,
        )
        .is_some()
        {
            return false;
        }
        if !super::evidence::snap_has_block(Some(snap), Some(program), &file, block) {
            return !super::evidence::has_not_updated(&not_updated, program, block);
        }
        true
    });
    blocks
}

/// Whether `doc` says `block` is only waiting for its newer source to be compiled.
fn source_newer(block: &str, doc: &SourcesDoc) -> bool {
    let defs = definders(block, doc);
    defs.len() == 1 && defs[0].pair == "not compiled"
}

/// Blocks whose source unit header says `KNOW_HOW_PROTECT` (their code cannot be checked).
fn khp_blocks(program: Option<&ProgramRef>, snap: Option<&ProjectSnap>) -> BTreeMap<String, bool> {
    let mut out = BTreeMap::new();
    let Some(snap) = snap else {
        return out;
    };
    let Some(prog) = snap.programs.iter().find(|p| {
        program.is_none_or(|want| {
            p.program.name.eq_ignore_ascii_case(&want.name)
                && (want.parent.is_empty() || p.program.parent.eq_ignore_ascii_case(&want.parent))
        })
    }) else {
        return out;
    };
    for src in prog.sources.values() {
        let Some(text) = &src.text else { continue };
        for unit in sclbench_awl::split_source(text.as_bytes()).units {
            let ident = unit_text(&unit.identifier);
            if let Some(key) = unit_block_name(&ident, &prog.symbol_to_block) {
                let body = String::from_utf8_lossy(&unit.source);
                let protected = hides_code(&body);
                let entry = out.entry(key.to_ascii_uppercase()).or_insert(false);
                *entry |= protected;
            }
        }
    }
    out
}

fn from_snap(
    block: &Block,
    snap: Option<&ProjectSnap>,
    program: Option<&ProgramRef>,
    khp: &BTreeMap<String, bool>,
    why: &str,
) -> SourceInfo {
    let Some(snap) = snap else {
        return SourceInfo::default();
    };
    let Some(prog) = snap.programs.iter().find(|p| {
        program.is_none_or(|want| {
            p.program.name.eq_ignore_ascii_case(&want.name)
                && (want.parent.is_empty() || p.program.parent.eq_ignore_ascii_case(&want.parent))
        })
    }) else {
        return SourceInfo::default();
    };
    let src = prog.sources.values().find(|s| {
        s.defined_blocks
            .iter()
            .any(|b| b.eq_ignore_ascii_case(&block.block))
    });
    let Some(src) = src else {
        return SourceInfo::default();
    };
    let kind = match src.kind {
        crate::sources::SourceKind::Awl => "AWL",
        crate::sources::SourceKind::Scl => "SCL",
    };
    let file = format!("{}.{}", src.name, src.kind.extension());
    let protected = khp
        .get(&block.block.to_ascii_uppercase())
        .copied()
        .unwrap_or(false);
    let (state, detail) = if protected {
        (SourceState::Unchecked, "KNOW_HOW_PROTECT".to_string())
    } else if src.text.is_none() {
        (SourceState::Unchecked, "source encrypted".to_string())
    } else {
        (SourceState::Unchecked, why.to_string())
    };
    SourceInfo {
        state,
        file: Some(file),
        kind: Some(kind.to_string()),
        detail,
    }
}

fn definders(block: &str, doc: &SourcesDoc) -> Vec<Definer> {
    let mut out = Vec::new();
    for row in &doc.blocks {
        if !row.block.eq_ignore_ascii_case(block) {
            continue;
        }
        for src in &doc.sources {
            if !src
                .blocks
                .iter()
                .any(|b| b.block.eq_ignore_ascii_case(block))
            {
                continue;
            }
            out.push(Definer {
                name: src.source.clone(),
                kind: src.kind.clone(),
                state: row.state.clone(),
                label: row.label.clone(),
                pair: src
                    .blocks
                    .iter()
                    .find(|b| b.block.eq_ignore_ascii_case(block))
                    .map(|b| b.pair.clone())
                    .unwrap_or_default(),
            });
        }
    }
    if out.is_empty() {
        // a block only in the CPU: no block row, but a source may still define it
        for src in &doc.sources {
            if let Some(pair) = src
                .blocks
                .iter()
                .find(|b| b.block.eq_ignore_ascii_case(block))
            {
                out.push(Definer {
                    name: src.source.clone(),
                    kind: src.kind.clone(),
                    state: "block_missing".into(),
                    label: "block missing".into(),
                    pair: pair.pair.clone(),
                });
            }
        }
    }
    out
}

fn status_of(
    block: &Block,
    doc: &SourcesDoc,
    khp: &BTreeMap<String, bool>,
    exe: Option<&Path>,
    project: &Path,
    folder: Option<&str>,
) -> SourceInfo {
    let defs = definders(&block.block, doc);
    let Some(def) = defs.first() else {
        return SourceInfo::default();
    };
    let file = def.file();
    let kind = def.kind_key();
    if khp
        .get(&block.block.to_ascii_uppercase())
        .copied()
        .unwrap_or(false)
    {
        return SourceInfo {
            state: SourceState::Unchecked,
            file: Some(file),
            kind,
            detail: "KNOW_HOW_PROTECT".into(),
        };
    }
    if kind.is_none() {
        return SourceInfo {
            state: SourceState::Unchecked,
            file: Some(file),
            kind,
            detail: format!("source type {}", def.kind),
        };
    }
    if defs.len() > 1 {
        return SourceInfo {
            state: SourceState::Stale,
            file: Some(file),
            kind,
            detail: "block defined by several sources".into(),
        };
    }
    match def.state.as_str() {
        "in_step" => SourceInfo {
            state: SourceState::Match,
            file: Some(file),
            kind,
            detail: "by time stamps".into(),
        },
        _ if def.kind == "AWL" && def.pair != "missing" => {
            match diff_status(exe, project, folder, &block.block, def) {
                Some(info) => SourceInfo {
                    file: Some(file),
                    kind,
                    ..info
                },
                None => SourceInfo {
                    state: SourceState::Stale,
                    file: Some(file),
                    kind,
                    detail: def.reason(),
                },
            }
        }
        _ => SourceInfo {
            state: SourceState::Stale,
            file: Some(file),
            kind,
            detail: def.reason(),
        },
    }
}

/// `project sources --diff BLOCK`: exit 0 is the same text (the source was refreshed though
/// older than its block's stamp), exit 1 a real difference with the summary in its output. Uses
/// the same diff run and source-only initial values note as the take's [`super::source::check_matches`].
fn diff_status(
    exe: Option<&Path>,
    project: &Path,
    folder: Option<&str>,
    block: &str,
    def: &Definer,
) -> Option<SourceInfo> {
    let exe = exe?;
    let ran = super::source::run_source_diff(exe, project, folder, block).ok()?;
    match ran.code {
        Some(0) => Some(SourceInfo {
            state: SourceState::Match,
            file: None,
            kind: None,
            detail: super::source::match_detail(ran.note.as_deref()),
        }),
        Some(1) => Some(SourceInfo {
            state: SourceState::Stale,
            file: None,
            kind: None,
            detail: diff_summary(&ran.stdout, &ran.stderr, def),
        }),
        _ => None,
    }
}

fn diff_summary(stdout: &str, stderr: &str, def: &Definer) -> String {
    let mut parts: Vec<String> = stdout
        .lines()
        .map(str::trim)
        .filter(|l| l.contains("line(s) apart"))
        .map(str::to_string)
        .collect();
    if parts.is_empty()
        && let Some(line) = stderr.lines().rev().find(|l| !l.trim().is_empty())
    {
        parts.push(line.trim().to_string());
    }
    if parts.is_empty() {
        parts.push(def.reason());
    }
    let pairs = super::source::first_differing_pairs(stdout, 3);
    if !pairs.is_empty() {
        parts.push(pairs);
    }
    parts.join("; ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc() -> SourcesDoc {
        serde_json::from_str(
            r#"{
              "sources": [
                {"source":"batch001","kind":"AWL","state":"source_newer","label":"source newer",
                 "blocks":[{"block":"FC110","pair":"not compiled"},{"block":"DB206","pair":"in step"}]},
                {"source":"fc100","kind":"AWL","state":"in_step","label":"in step",
                 "blocks":[{"block":"FC100","pair":"in step"}]},
                {"source":"pump","kind":"SCL","state":"source_newer","label":"source newer",
                 "blocks":[{"block":"FB20","pair":"not compiled"}]}
              ],
              "blocks": [
                {"block":"FC110","state":"source_newer","label":"source newer"},
                {"block":"FC100","state":"in_step","label":"in step"},
                {"block":"DB206","state":"in_step","label":"in step"},
                {"block":"FB20","state":"source_newer","label":"source newer"},
                {"block":"FC900","state":"in_step","label":"in step"}
              ]
            }"#,
        )
        .unwrap()
    }

    fn block(name: &str) -> Block {
        Block {
            block: name.into(),
            verdict: crate::desktop::online_diff::Verdict::Equal,
            fields: vec![],
            cpu: None,
            offline: None,
            step7: String::new(),
            notes: Vec::new(),
            restore: Default::default(),
            source: Default::default(),
            positional: None,
        }
    }

    #[test]
    fn sources_json_names_the_file_and_maps_states_per_block() {
        let d = doc();
        let empty = BTreeMap::new();
        let fc100 = status_of(&block("FC100"), &d, &empty, None, Path::new("."), None);
        assert_eq!(fc100.state, SourceState::Match);
        assert_eq!(fc100.file.as_deref(), Some("fc100.awl"));
        assert_eq!(fc100.kind.as_deref(), Some("AWL"));
        let scl = status_of(&block("FB20"), &d, &empty, None, Path::new("."), None);
        assert_eq!(scl.state, SourceState::Stale);
        assert_eq!(scl.file.as_deref(), Some("pump.scl"));
        assert_eq!(scl.kind.as_deref(), Some("SCL"));
        let none = status_of(&block("FC900"), &d, &empty, None, Path::new("."), None);
        assert_eq!(none.state, SourceState::Absent);
        assert!(none.file.is_none());
        // a block only in the CPU but named by a source is stale (block missing)
        let only_cpu = status_of(&block("DB206"), &d, &empty, None, Path::new("."), None);
        assert_eq!(only_cpu.state, SourceState::Match);
        let mut d2 = doc();
        d2.blocks.retain(|b| b.block != "FC110");
        let only = status_of(&block("FC110"), &d2, &empty, None, Path::new("."), None);
        assert_eq!(only.state, SourceState::Stale);
        assert_eq!(only.detail, "block missing");
    }

    #[test]
    fn know_how_protect_is_unchecked() {
        let d = doc();
        let mut khp = BTreeMap::new();
        khp.insert("FC110".to_string(), true);
        let info = status_of(&block("FC110"), &d, &khp, None, Path::new("."), None);
        assert_eq!(info.state, SourceState::Unchecked);
        assert_eq!(info.detail, "KNOW_HOW_PROTECT");
        assert_eq!(info.file.as_deref(), Some("batch001.awl"));
    }

    #[test]
    fn pair_missing_and_language_states_are_stale() {
        let d: SourcesDoc = serde_json::from_str(
            r#"{
              "sources": [
                {"source":"batch001","kind":"AWL","state":"block_missing","label":"block missing",
                 "blocks":[{"block":"FC5","pair":"missing"}]},
                {"source":"old","kind":"AWL","state":"block_newer","label":"block newer than its source",
                 "blocks":[{"block":"FC6","pair":"language"}]}
              ],
              "blocks": [
                {"block":"FC5","state":"block_missing","label":"block missing"},
                {"block":"FC6","state":"block_newer","label":"block newer than its source"}
              ]
            }"#,
        )
        .unwrap();
        let empty = BTreeMap::new();
        let missing = status_of(&block("FC5"), &d, &empty, None, Path::new("."), None);
        assert_eq!(missing.state, SourceState::Stale);
        assert_eq!(missing.detail, "block missing");
        assert_eq!(missing.file.as_deref(), Some("batch001.awl"));
        let lang = status_of(&block("FC6"), &d, &empty, None, Path::new("."), None);
        assert_eq!(lang.state, SourceState::Stale);
        assert_eq!(lang.detail, "block newer than its source");
        assert_eq!(lang.file.as_deref(), Some("old.awl"));
        // a block of a LAD/FBD source (no source defines it): "none"
        let none = status_of(&block("FC7"), &d, &empty, None, Path::new("."), None);
        assert_eq!(none.state, SourceState::Absent);
    }

    #[test]
    fn a_diff_summary_is_the_reason() {
        let d = doc();
        let reason = diff_summary(
            "--- source batch001.awl lines 1-9\n+++ block FC110\n3 line(s) apart of 10 and 10 after normalization\n",
            "",
            &definders("FC110", &d)[0],
        );
        assert!(reason.contains("3 line(s) apart"));
        let reason = diff_summary(
            "--- source batch001.awl lines 1-9\n+++ block FC110\n@@\n-L    1\n+L    2\n3 line(s) apart of 10 and 10 after normalization\n",
            "",
            &definders("FC110", &d)[0],
        );
        assert!(reason.contains("3 line(s) apart"), "{reason}");
        assert!(reason.contains("first differing pairs"), "{reason}");
        assert!(
            reason.contains("L    1") && reason.contains("L    2"),
            "{reason}"
        );
    }
    #[cfg(unix)]
    #[test]
    fn fresh_status_and_take_check_agree_on_source_only_initial_values() {
        let dir = std::env::temp_dir().join(format!("status-initials-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("sclbench");
        let script = r#"#!/bin/sh
case " $* " in
  *" --json "*)
    cat <<'JSON'
{
  "sources": [
    {"source":"batch001","kind":"AWL","state":"source_newer","label":"source newer",
     "blocks":[
       {"block":"FC110","pair":"not compiled"},
       {"block":"FC111","pair":"not compiled"},
       {"block":"DB206","pair":"not compiled"},
       {"block":"UDT3","pair":"not compiled"},
       {"block":"FC112","pair":"not compiled"}
     ]}
  ],
  "blocks": [
    {"block":"FC110","state":"source_newer","label":"source newer"},
    {"block":"FC111","state":"source_newer","label":"source newer"},
    {"block":"DB206","state":"source_newer","label":"source newer"},
    {"block":"UDT3","state":"source_newer","label":"source newer"},
    {"block":"FC112","state":"source_newer","label":"source newer"}
  ]
}
JSON
    ;;
  *" --diff FC110 "*)
    case " $* " in
      *" --ignore-missing-initials "*)
        printf '%s\n' "--- source batch001.awl" "+++ block FC110" "1 line(s) apart of 3 and 3 after normalization" "initial values of 2 members are in the source only"
        exit 0 ;;
    esac
    printf '%s\n' "--- source batch001.awl" "+++ block FC110" "1 line(s) apart of 3 and 3 after normalization"
    exit 1 ;;
  *" --diff FC111 "*)
    printf '%s\n' "--- source batch001.awl" "+++ block FC111" "2 line(s) apart of 4 and 4 after normalization" "initial values of 1 members are in the source only"
    exit 1 ;;
  *" --diff DB206 "*)
    case " $* " in *" --ignore-missing-initials "*) echo "flag for DB" >&2; exit 2 ;; esac
    printf '%s\n' "--- source batch001.awl" "+++ block DB206" "1 line(s) apart of 3 and 3 after normalization"
    exit 1 ;;
  *" --diff UDT3 "*)
    case " $* " in *" --ignore-missing-initials "*) echo "flag for UDT" >&2; exit 2 ;; esac
    printf '%s\n' "--- source batch001.awl" "+++ block UDT3" "1 line(s) apart of 3 and 3 after normalization"
    exit 1 ;;
  *" --diff FC112 "*)
    case " $* " in
      *" --ignore-missing-initials "*)
        printf '%s\n' "--- source batch001.awl" "+++ block FC112" "1 line(s) apart of 3 and 3 after normalization"
        exit 1 ;;
    esac
    exit 2 ;;
  *)
    echo "unexpected args: $*" >&2
    exit 9 ;;
esac
"#;
        crate::util::test_script::write_script(&exe, script);
        let project = dir.join("project");
        let program = crate::desktop::selection::ProgramRef {
            name: "S7 Program".into(),
            parent: "CPU314".into(),
        };
        let note = "initial values of 2 members are in the source only";
        let checked =
            super::super::source::check_matches(&exe, &project, &program, "FC110").unwrap();
        assert_eq!(checked.as_deref(), Some(note));
        let mut rows = vec![
            block("FC110"),
            block("FC111"),
            block("DB206"),
            block("UDT3"),
            block("FC112"),
        ];
        annotate_blocks_sources(&project, Some(&program), Ok(&exe), None, &mut rows);
        assert_eq!(rows[0].source.state, SourceState::Match);
        assert_eq!(rows[0].source.detail, format!("text matches; {note}"));
        assert_eq!(
            rows[0].source.detail,
            super::super::source::match_detail(checked.as_deref())
        );
        assert!(!rows[0].source.is_stale());
        assert!(!rows[0].can_update_source_only(crate::desktop::online_diff::Origin::Cpu));
        assert_eq!(rows[1].source.state, SourceState::Stale);
        assert!(rows[1].source.detail.contains("2 line(s) apart"));
        for row in &rows[2..] {
            assert_eq!(row.source.state, SourceState::Stale, "{}", row.block);
            assert!(
                row.source.detail.contains("1 line(s) apart"),
                "{}: {}",
                row.block,
                row.source.detail
            );
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn block_snap(name: &str, content: &str) -> crate::s7p_read::BlockSnap {
        crate::s7p_read::BlockSnap {
            source_flags: Vec::new(),
            name: name.into(),
            symbol: None,
            is_scl: true,
            stamp: "b1".into(),
            compile_sig: "sig1".into(),
            timestamp_ms: None,
            content: Some(content.into()),
        }
    }

    #[test]
    fn a_verified_scl_match_is_remembered_for_the_session() {
        let project = Path::new("/tmp/verified-project");
        let raw = b"FUNCTION FC1 : VOID\nBEGIN\n  x := 1;\nEND_FUNCTION\n";
        let program = crate::desktop::selection::ProgramRef {
            name: "S7 Program".into(),
            parent: "CPU314".into(),
        };
        remember_match(project, &program, "FC1", "batch.scl", raw, "content-fc1");
        let mut sources = BTreeMap::new();
        sources.insert(
            "batch".to_string(),
            crate::s7p_read::SourceSnap {
                name: "batch".into(),
                kind: crate::sources::SourceKind::Scl,
                stamp: "s1".into(),
                defined_blocks: vec!["FC1".into()],
                text: Some(crate::blocks::normalize(&crate::blocks::decode(raw))),
                timestamp_ms: None,
            },
        );
        let mut blocks = BTreeMap::new();
        blocks.insert("FC1".to_string(), block_snap("FC1", "content-fc1"));
        let snap = ProjectSnap {
            programs: vec![crate::s7p_read::ProgramSnap {
                folder: None,
                program: program.clone(),
                blocks,
                sources,
                symbol_to_block: BTreeMap::new(),
                symbols: Ok(crate::symbols::Table::new(Vec::new())),
            }],
            via: "test",
        };
        assert!(
            remembered_match(project, "FC1", "batch.scl", Some(&snap), Some(&program)).is_some()
        );
        let mut changed = snap.clone();
        changed.programs[0].sources.get_mut("batch").unwrap().text = Some("other".into());
        assert!(
            remembered_match(project, "FC1", "batch.scl", Some(&changed), Some(&program)).is_none()
        );
        // The block itself changed (another block now has the same source text): no match.
        let mut block_changed = snap.clone();
        block_changed.programs[0]
            .blocks
            .get_mut("FC1")
            .unwrap()
            .content = Some("content-other".into());
        assert!(
            remembered_match(
                project,
                "FC1",
                "batch.scl",
                Some(&block_changed),
                Some(&program)
            )
            .is_none()
        );
    }
    #[cfg(unix)]
    #[test]
    fn an_update_keeps_untouched_units_matching_across_restart_and_an_edit_turns_stale() {
        let dir = std::env::temp_dir().join(format!(
            "status-evidence-{}-{}",
            std::process::id(),
            crate::util::unique()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let project = dir.join("plant");
        std::fs::create_dir_all(&project).unwrap();
        let old = "FUNCTION FC 2 : VOID\nBEGIN\n  x := 1;\nEND_FUNCTION\n\nFUNCTION_BLOCK FB 2\nBEGIN\n  y := 1;\nEND_FUNCTION_BLOCK\n\nFUNCTION FC 3 : VOID\nBEGIN\n  z := 1;\nEND_FUNCTION\n";
        let new = "FUNCTION FC 2 : VOID\nBEGIN\n  x := 9;\nEND_FUNCTION\n\nFUNCTION_BLOCK FB 2\nBEGIN\n  y := 1;\nEND_FUNCTION_BLOCK\n\nFUNCTION FC 3 : VOID\nBEGIN\n  z := 1;\nEND_FUNCTION\n";
        let program = crate::desktop::selection::ProgramRef {
            name: "S7 Program".into(),
            parent: "CPU314".into(),
        };
        let before: BTreeSet<String> = ["FC2", "FB2", "FC3"]
            .into_iter()
            .map(String::from)
            .collect();
        let mut contents = BTreeMap::new();
        contents.insert("FC2".to_string(), "content-fc2".to_string());
        contents.insert("FB2".to_string(), "content-fb2".to_string());
        contents.insert("FC3".to_string(), "content-fc3".to_string());
        super::super::evidence::record_update_with(
            &project,
            &program,
            "batch.scl",
            old.as_bytes(),
            new.as_bytes(),
            "FC2",
            &BTreeMap::new(),
            &before,
            &contents,
        )
        .unwrap();
        let evidence_file = crate::sync::sync_folder(
            &crate::desktop::title::ProjectRef::from_path(&project.display().to_string()),
        )
        .map(|root| std::path::PathBuf::from(root).join(".git/s7sync/source-matches.tsv"))
        .unwrap();
        let kept = std::fs::read_to_string(&evidence_file).unwrap();
        assert!(
            kept.contains("FB2") && kept.contains("FC3") && kept.contains("FC2"),
            "{kept}"
        );

        let exe = dir.join("sclbench");
        let script = r#"#!/bin/sh
case " $* " in
  *" --json "*)
    cat <<'JSON'
{
  "sources": [
    {"source":"batch","kind":"SCL","state":"source_newer","label":"source newer",
     "blocks":[
       {"block":"FC2","pair":"not compiled"},
       {"block":"FB2","pair":"not compiled"},
       {"block":"FC3","pair":"not compiled"}
     ]}
  ],
  "blocks": [
    {"block":"FC2","state":"source_newer","label":"source newer"},
    {"block":"FB2","state":"source_newer","label":"source newer"},
    {"block":"FC3","state":"source_newer","label":"source newer"}
  ]
}
JSON
    ;;
  *) exit 9 ;;
esac
"#;
        crate::util::test_script::write_script(&exe, script);
        let snap_with = |text: &str, block_contents: &[(&str, &str)]| {
            let mut sources = BTreeMap::new();
            sources.insert(
                "batch".to_string(),
                crate::s7p_read::SourceSnap {
                    name: "batch".into(),
                    kind: crate::sources::SourceKind::Scl,
                    stamp: "s1".into(),
                    defined_blocks: vec!["FC2".into(), "FB2".into(), "FC3".into()],
                    text: Some(crate::blocks::normalize(&crate::blocks::decode(
                        text.as_bytes(),
                    ))),
                    timestamp_ms: None,
                },
            );
            let blocks = block_contents
                .iter()
                .map(|(name, content)| (name.to_string(), block_snap(name, content)))
                .collect();
            ProjectSnap {
                programs: vec![crate::s7p_read::ProgramSnap {
                    folder: None,
                    program: program.clone(),
                    blocks,
                    sources,
                    symbol_to_block: BTreeMap::new(),
                    symbols: Ok(crate::symbols::Table::new(Vec::new())),
                }],
                via: "test",
            }
        };
        let base_contents = [
            ("FC2", "content-fc2"),
            ("FB2", "content-fb2"),
            ("FC3", "content-fc3"),
        ];
        // A fresh status after a daemon restart: no session memory, evidence from disk.
        let snap = snap_with(new, &base_contents);
        let mut rows = vec![block("FC2"), block("FB2"), block("FC3")];
        annotate_blocks_sources(&project, Some(&program), Ok(&exe), Some(&snap), &mut rows);
        for row in &rows {
            assert_eq!(
                row.source.state,
                SourceState::Match,
                "{}: {}",
                row.block,
                row.source.detail
            );
            assert!(
                row.source
                    .detail
                    .contains("unchanged by the s7daemon source update"),
                "{}: {}",
                row.block,
                row.source.detail
            );
        }
        // A real edit of an untouched unit by the user makes that unit stale; the other
        // untouched unit and the updated block keep their evidence.
        let edited = new.replace("y := 1;", "y := 2;");
        let snap_edited = snap_with(&edited, &base_contents);
        let mut rows = vec![block("FC2"), block("FB2"), block("FC3")];
        annotate_blocks_sources(
            &project,
            Some(&program),
            Ok(&exe),
            Some(&snap_edited),
            &mut rows,
        );
        assert_eq!(rows[0].source.state, SourceState::Match);
        assert_eq!(
            rows[1].source.state,
            SourceState::Stale,
            "{}",
            rows[1].source.detail
        );
        assert!(
            rows[1].source.detail.contains("source newer"),
            "{}",
            rows[1].source.detail
        );
        assert_eq!(rows[2].source.state, SourceState::Match);

        // FC2 now holds another block (taken from the CPU or uploaded with Update source
        // unticked): same source text, but the block content no longer has the evidence's
        // fingerprint, so it is stale.
        let taken_contents = [
            ("FC2", "content-fc2-taken"),
            ("FB2", "content-fb2"),
            ("FC3", "content-fc3"),
        ];
        let snap_taken = snap_with(new, &taken_contents);
        let mut rows = vec![block("FC2"), block("FB2"), block("FC3")];
        annotate_blocks_sources(
            &project,
            Some(&program),
            Ok(&exe),
            Some(&snap_taken),
            &mut rows,
        );
        assert_eq!(
            rows[0].source.state,
            SourceState::Stale,
            "{}",
            rows[0].source.detail
        );
        assert_eq!(rows[1].source.state, SourceState::Match);
        assert_eq!(rows[2].source.state, SourceState::Match);

        // Another unit is then updated: the changed FC2 block's old evidence is not carried
        // over, so the source being newer again does not turn it back into a match.
        let newer = new.replace("z := 1;", "z := 2;");
        let mut taken_map = BTreeMap::new();
        taken_map.insert("FC2".to_string(), "content-fc2-taken".to_string());
        taken_map.insert("FB2".to_string(), "content-fb2".to_string());
        taken_map.insert("FC3".to_string(), "content-fc3".to_string());
        super::super::evidence::record_update_with(
            &project,
            &program,
            "batch.scl",
            new.as_bytes(),
            newer.as_bytes(),
            "FC3",
            &BTreeMap::new(),
            &BTreeSet::new(),
            &taken_map,
        )
        .unwrap();
        let snap_newer = snap_with(&newer, &taken_contents);
        let mut rows = vec![block("FC2"), block("FB2"), block("FC3")];
        annotate_blocks_sources(
            &project,
            Some(&program),
            Ok(&exe),
            Some(&snap_newer),
            &mut rows,
        );
        assert_eq!(
            rows[0].source.state,
            SourceState::Stale,
            "{}",
            rows[0].source.detail
        );
        assert_eq!(rows[1].source.state, SourceState::Match);
        assert_eq!(rows[2].source.state, SourceState::Match);
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(format!("{}-s7sync", project.display()));
    }

    #[cfg(unix)]
    #[test]
    fn a_block_taken_without_its_source_is_stale_even_when_the_stamps_say_in_step() {
        let dir = std::env::temp_dir().join(format!(
            "status-not-updated-{}-{}",
            std::process::id(),
            crate::util::unique()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let project = dir.join("plant");
        std::fs::create_dir_all(&project).unwrap();
        let program = crate::desktop::selection::ProgramRef {
            name: "S7 Program".into(),
            parent: "CPU314".into(),
        };
        let batch = "FUNCTION FC 247 : VOID\nBEGIN\n  x := 1;\nEND_FUNCTION\n\nFUNCTION FC 250 : VOID\nBEGIN\n  y := 1;\nEND_FUNCTION\n";
        let single = "FUNCTION FC 260 : VOID\nBEGIN\n  z := 1;\nEND_FUNCTION\n";
        let awl = "FUNCTION FC 5 : VOID\nBEGIN\nEND_FUNCTION\n";
        let syms: BTreeMap<String, String> = BTreeMap::new();
        let hash250 = super::super::evidence::unit_hashes(batch.as_bytes(), &syms)["FC250"].clone();
        let hash260 =
            super::super::evidence::unit_hashes(single.as_bytes(), &syms)["FC260"].clone();
        let hash5 = super::super::evidence::unit_hashes(awl.as_bytes(), &syms)["FC5"].clone();
        super::super::evidence::record_not_updated(
            &project,
            &program,
            "batch006.scl",
            "FC250",
            &hash250,
            Some("old-250"),
            Some("new-250"),
            None,
        )
        .unwrap();
        super::super::evidence::record_not_updated(
            &project,
            &program,
            "single.scl",
            "FC260",
            &hash260,
            Some("old-260"),
            Some("new-260"),
            None,
        )
        .unwrap();
        super::super::evidence::record_not_updated(
            &project,
            &program,
            "awl.awl",
            "FC5",
            &hash5,
            Some("old-5"),
            Some("new-5"),
            Some("refused: AWL check differs"),
        )
        .unwrap();

        let snap = |batch_text: &str, fc250_content: &str| {
            let mut sources = BTreeMap::new();
            let src =
                |name: &str, kind: crate::sources::SourceKind, text: &str, blocks: Vec<&str>| {
                    crate::s7p_read::SourceSnap {
                        name: name.into(),
                        kind,
                        stamp: "s1".into(),
                        defined_blocks: blocks.into_iter().map(String::from).collect(),
                        text: Some(crate::blocks::normalize(&crate::blocks::decode(
                            text.as_bytes(),
                        ))),
                        timestamp_ms: None,
                    }
                };
            sources.insert(
                "batch006".to_string(),
                src(
                    "batch006",
                    crate::sources::SourceKind::Scl,
                    batch_text,
                    vec!["FC247", "FC250"],
                ),
            );
            sources.insert(
                "single".to_string(),
                src(
                    "single",
                    crate::sources::SourceKind::Scl,
                    single,
                    vec!["FC260"],
                ),
            );
            sources.insert(
                "awl".to_string(),
                src("awl", crate::sources::SourceKind::Awl, awl, vec!["FC5"]),
            );
            let mut blocks = BTreeMap::new();
            blocks.insert("FC247".to_string(), block_snap("FC247", "content-247"));
            blocks.insert("FC250".to_string(), block_snap("FC250", fc250_content));
            blocks.insert("FC260".to_string(), block_snap("FC260", "new-260"));
            blocks.insert("FC5".to_string(), block_snap("FC5", "new-5"));
            ProjectSnap {
                programs: vec![crate::s7p_read::ProgramSnap {
                    folder: None,
                    program: program.clone(),
                    blocks,
                    sources,
                    symbol_to_block: BTreeMap::new(),
                    symbols: Ok(crate::symbols::Table::new(Vec::new())),
                }],
                via: "test",
            }
        };

        let exe = dir.join("sclbench");
        let script = r#"#!/bin/sh
cat <<'JSON'
{
  "sources": [
    {"source":"batch006","kind":"SCL","state":"source_newer","label":"source newer",
     "blocks":[{"block":"FC247","pair":"not compiled"},{"block":"FC250","pair":"in step"}]},
    {"source":"single","kind":"SCL","state":"in_step","label":"in step",
     "blocks":[{"block":"FC260","pair":"in step"}]},
    {"source":"awl","kind":"AWL","state":"in_step","label":"in step",
     "blocks":[{"block":"FC5","pair":"in step"}]}
  ],
  "blocks": [
    {"block":"FC247","state":"source_newer","label":"source newer"},
    {"block":"FC250","state":"in_step","label":"in step"},
    {"block":"FC260","state":"in_step","label":"in step"},
    {"block":"FC5","state":"in_step","label":"in step"}
  ]
}
JSON
"#;
        crate::util::test_script::write_script(&exe, script);

        // Fresh status, no session memory: FC250's block is newer than its source (stamps say
        // in step), but the take without source is recorded, so it is stale. FC260 is a
        // single-block source; FC5 is AWL matched from stamps without a diff.
        let mut rows = vec![block("FC250"), block("FC260"), block("FC5"), block("FC247")];
        annotate_blocks_sources(
            &project,
            Some(&program),
            Ok(&exe),
            Some(&snap(batch, "new-250")),
            &mut rows,
        );
        assert_eq!(rows[0].source.state, SourceState::Stale);
        assert_eq!(rows[0].source.detail, "block taken without its source");
        // An update refused in this session: its reason is shown, not the record's.
        remember(
            &project,
            &program,
            "FC260",
            "single.scl",
            crate::blocks::normalize(single).as_bytes(),
            "new-260",
            SourceState::Stale,
            "recompile differs: FB3 differs".into(),
        );
        let mut again = vec![block("FC260")];
        annotate_blocks_sources(
            &project,
            Some(&program),
            Ok(&exe),
            Some(&snap(batch, "new-250")),
            &mut again,
        );
        assert_eq!(again[0].source.state, SourceState::Stale);
        assert_eq!(again[0].source.detail, "recompile differs: FB3 differs");
        assert_eq!(rows[1].source.state, SourceState::Stale);
        assert_eq!(rows[1].source.detail, "block taken without its source");
        assert_eq!(rows[2].source.state, SourceState::Stale);
        assert_eq!(rows[2].source.detail, "refused: AWL check differs");
        assert_eq!(rows[3].source.state, SourceState::Stale);

        // Editing the source unit ends the record: the stamps alone decide again.
        let edited = batch.replace("y := 1;", "y := 2;");
        let mut rows = vec![block("FC250")];
        annotate_blocks_sources(
            &project,
            Some(&program),
            Ok(&exe),
            Some(&snap(&edited, "new-250")),
            &mut rows,
        );
        assert_eq!(rows[0].source.state, SourceState::Match);
        assert_eq!(rows[0].source.detail, "by time stamps");

        // Editing the block content also ends it.
        let mut rows = vec![block("FC250")];
        annotate_blocks_sources(
            &project,
            Some(&program),
            Ok(&exe),
            Some(&snap(batch, "edited-250")),
            &mut rows,
        );
        assert_eq!(rows[0].source.state, SourceState::Match);
        assert_eq!(rows[0].source.detail, "by time stamps");

        // `in_step_blocks` never returns the taken-without-source block (no snapshot here:
        // the record still excludes it), and with the snapshot healthy neighbours stay.
        let doc: SourcesDoc = serde_json::from_str(
            r#"{
              "sources": [
                {"source":"batch006","kind":"SCL","state":"in_step","label":"in step",
                 "blocks":[{"block":"FC247","pair":"in step"},{"block":"FC250","pair":"in step"}]}
              ],
              "blocks": [
                {"block":"FC247","state":"in_step","label":"in step"},
                {"block":"FC250","state":"in_step","label":"in step"}
              ]
            }"#,
        )
        .unwrap();
        let exe_in_step = dir.join("sclbench-in-step");
        let in_step_script = r#"#!/bin/sh
cat <<'JSON'
{
  "sources": [
    {"source":"batch006","kind":"SCL","state":"in_step","label":"in step",
     "blocks":[{"block":"FC247","pair":"in step"},{"block":"FC250","pair":"in step"}]}
  ],
  "blocks": [
    {"block":"FC247","state":"in_step","label":"in step"},
    {"block":"FC250","state":"in_step","label":"in step"}
  ]
}
JSON
"#;
        crate::util::test_script::write_script(&exe_in_step, in_step_script);
        let in_step = in_step_blocks(&exe_in_step, &project, &program);
        assert!(in_step.contains("FC247"), "{in_step:?}");
        assert!(!in_step.contains("FC250"), "{in_step:?}");
        let matched = snap(batch, "new-250");
        let in_step = in_step_from(&doc, Some(&matched), &project, &program);
        assert!(in_step.contains("FC247"), "{in_step:?}");
        assert!(!in_step.contains("FC250"), "{in_step:?}");
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(format!("{}-s7sync", project.display()));
    }
}
