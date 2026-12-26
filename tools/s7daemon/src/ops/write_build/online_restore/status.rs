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
use std::collections::BTreeMap;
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
/// by the project, block and source file, with the hash of the normalized source text: the
/// status of SCL rows stays read from stamps without lifting each row, and a later edit of the
/// file makes the mark stale.
static REMEMBERED: OnceLock<Mutex<BTreeMap<String, Remembered>>> = OnceLock::new();

#[derive(Clone, PartialEq, Eq)]
struct Remembered {
    hash: String,
    state: SourceState,
    detail: String,
}

fn remembered_key(project: &Path, block: &str, file: &str) -> String {
    format!(
        "{}|{}|{}",
        project
            .display()
            .to_string()
            .trim_end_matches(['\\', '/'])
            .to_ascii_lowercase(),
        block.to_ascii_uppercase(),
        file.to_ascii_lowercase()
    )
}

fn text_hash(text: &str) -> String {
    let mut h = crate::util::Sha256::new();
    h.update(text.as_bytes());
    h.finish_hex()
}

fn remember(
    project: &Path,
    block: &str,
    file: &str,
    raw: &[u8],
    state: SourceState,
    detail: String,
) {
    let text = crate::blocks::normalize(&crate::blocks::decode(raw));
    let map = REMEMBERED.get_or_init(|| Mutex::new(BTreeMap::new()));
    if let Ok(mut map) = map.lock() {
        map.insert(
            remembered_key(project, block, file),
            Remembered {
                hash: text_hash(&text),
                state,
                detail,
            },
        );
    }
}

/// Remembers that `raw` (the source just written by the pipeline) was verified against the
/// block. Called after `project sources --diff` confirmed the text.
pub fn remember_match(project: &Path, block: &str, file: &str, raw: &[u8]) {
    remember(
        project,
        block,
        file,
        raw,
        SourceState::Match,
        "text matches (checked on update)".into(),
    );
}

/// Remembers why the update of `raw` (the project's source left as it was) was refused.
pub fn remember_stale(project: &Path, block: &str, file: &str, raw: &[u8], detail: &str) {
    remember(
        project,
        block,
        file,
        raw,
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
    let key = remembered_key(project, block, file);
    let map = REMEMBERED.get()?;
    let map = map.lock().ok()?;
    let found = map.get(&key)?;
    let prog = snap.programs.iter().find(|p| {
        program.is_none_or(|want| {
            p.program.name.eq_ignore_ascii_case(&want.name)
                && (want.parent.is_empty() || p.program.parent.eq_ignore_ascii_case(&want.parent))
        })
    })?;
    let text = prog
        .sources
        .values()
        .find(|src| format!("{}.{}", src.name, src.kind.extension()).eq_ignore_ascii_case(file))
        .and_then(|src| src.text.as_deref())?;
    (text_hash(text) == found.hash).then(|| found.clone())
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
    let mut out = Vec::with_capacity(blocks.len());
    for block in blocks.iter() {
        let mut info = match &doc {
            Some(doc) => status_of(block, doc, &khp, exe, project_dir, folder.as_deref()),
            None => from_snap(block, snap, program, &khp, "project sources unavailable"),
        };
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
/// older than its block's stamp), exit 1 a real difference with the summary in its output.
fn diff_status(
    exe: Option<&Path>,
    project: &Path,
    folder: Option<&str>,
    block: &str,
    def: &Definer,
) -> Option<SourceInfo> {
    let exe = exe?;
    let mut args = vec![
        "project".to_string(),
        "sources".to_string(),
        project.display().to_string(),
        "--diff".to_string(),
        block.to_string(),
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
    match ran.code {
        Some(0) => Some(SourceInfo {
            state: SourceState::Match,
            file: None,
            kind: None,
            detail: "text matches".into(),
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
    }
    #[test]
    fn a_verified_scl_match_is_remembered_for_the_session() {
        let project = Path::new("/tmp/verified-project");
        let raw = b"FUNCTION FC1 : VOID\nBEGIN\n  x := 1;\nEND_FUNCTION\n";
        remember_match(project, "FC1", "batch.scl", raw);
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
        let snap = ProjectSnap {
            programs: vec![crate::s7p_read::ProgramSnap {
                folder: None,
                program: crate::desktop::selection::ProgramRef {
                    name: "S7 Program".into(),
                    parent: "CPU314".into(),
                },
                blocks: BTreeMap::new(),
                sources,
                symbol_to_block: BTreeMap::new(),
                symbols: Ok(crate::symbols::Table::new(Vec::new())),
            }],
            via: "test",
        };
        let program = crate::desktop::selection::ProgramRef {
            name: "S7 Program".into(),
            parent: "CPU314".into(),
        };
        assert!(
            remembered_match(project, "FC1", "batch.scl", Some(&snap), Some(&program)).is_some()
        );
        let mut changed = snap.clone();
        changed.programs[0].sources.get_mut("batch").unwrap().text = Some("other".into());
        assert!(
            remembered_match(project, "FC1", "batch.scl", Some(&changed), Some(&program)).is_none()
        );
    }
}
