//! Updating a block's source after "Take from CPU": the fragment of one block in a multi-block
//! `.awl` or `.scl` is replaced on the byte range `sclbench_awl::split_source` gives it (the
//! other blocks, the comments between them, the order, the cp1252 bytes and the line endings
//! stay as they are). AWL takes STEP 7's own `GenerateSource` of the block just copied from the
//! CPU (decoded text as fallback); SCL is lifted and checked by compiling in a scratch copy
//! (`scl`). The full source is then added with `Step7::add_source` (no compile), the source
//! checked with `sclbench project sources --diff`, and the sync folder's copy written.

use super::common::{hides_code, stl_text, unit_is_block, unit_text};
use crate::blocks::decode_cp1252;
use crate::desktop::online_diff::{Origin, SourceState, SourceUpdate};
use crate::desktop::selection::ProgramRef;
use crate::desktop::title::ProjectRef;
use crate::ops::export::fragment::{fit_fragment, only_unit, unit_of, verify_replacement};
use crate::ops::sclbench_exe::Sclbench;
use crate::step7::{Step7, Wanted};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// A source of the project that defines `block`.
#[derive(Debug, Clone)]
pub(super) struct SourceRef {
    pub(super) name: String,
    pub(super) kind: SourceKind,
    pub(super) file_name: String,
    pub(super) raw: Vec<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SourceKind {
    Awl,
    Scl,
}

impl SourceKind {
    pub(super) fn ext(self) -> &'static str {
        match self {
            SourceKind::Awl => "awl",
            SourceKind::Scl => "scl",
        }
    }
}

/// What updating the source needs.
pub struct UpdateRequest<'a> {
    pub project: &'a ProjectRef,
    pub program: &'a ProgramRef,
    pub block: &'a str,
    /// The scratch copy of the source project (the CPU upload or the upload's copy).
    pub scratch: &'a Path,
    /// The source program's Blocks folder id in the scratch copy, when known.
    pub scratch_folder: Option<&'a str>,
    /// Blocks in step before this update: their unchanged units keep their match evidence.
    pub before_in_step: &'a std::collections::BTreeSet<String>,
    pub origin: Origin,
    pub out: &'a Path,
    pub sclbench: &'a Path,
    pub com: &'a mut dyn Step7,
    pub progress: &'a mut dyn FnMut(&str),
}

/// Replaces the block's AWL source fragment, adds the source back without compiling, checks the
/// source now matches the block and updates the sync folder. `Ok` with `updated: false` is a
/// protected source or no source; SCL goes through [`super::scl`]. `Err` is a failure after
/// which the old source is back in the project.
pub fn update_after_copy(req: UpdateRequest<'_>) -> Result<SourceUpdate, String> {
    let dir = req
        .project
        .path
        .as_deref()
        .ok_or("the project title names no folder")?;
    let project_dir = Path::new(dir);
    let symbols = symbol_map(project_dir, req.program);
    let Some(src) = find_source(project_dir, req.program, req.block, &symbols)? else {
        return Ok(SourceUpdate {
            state: SourceState::Absent,
            detail: String::new(),
            updated: false,
            file: None,
            with: Vec::new(),
        });
    };
    let unit_text_old = unit_of(&src.raw, req.block, &symbols).map(|u| decode_cp1252(&u.source));
    if unit_text_old.as_deref().is_some_and(hides_code) {
        return Ok(SourceUpdate {
            state: SourceState::Unchecked,
            detail: "KNOW_HOW_PROTECT — source not updated".into(),
            updated: false,
            file: Some(src.file_name),
            with: Vec::new(),
        });
    }
    (req.progress)("updating source…");
    let backup_dir = req.out.join("source-backup");
    std::fs::create_dir_all(&backup_dir).map_err(|e| format!("{}: {e}", backup_dir.display()))?;
    let backup = backup_dir.join(&src.file_name);
    std::fs::write(&backup, &src.raw).map_err(|e| format!("{}: {e}", backup.display()))?;
    let new_text = match generated_text(req.com, req.program, req.block, req.out) {
        Ok(text) => text,
        Err(gen_why) => fallback_text(&req, &gen_why)?,
    };
    let new_raw =
        replace_awl_fragment(&src.raw, req.block, &new_text, Some(&symbols)).map_err(|e| {
            format!(
                "replacing fragment in {}: {e}; source untouched",
                src.file_name
            )
        })?;
    let staged = stage_source(req.out, &src.name, src.kind, &new_raw)?;
    (req.progress)("writing source to Sources…");
    if let Err(why) = req.com.add_source(req.program, &src.name, &staged, req.out) {
        let back = restore_source(req.com, req.program, &src.name, &backup, req.out);
        return Err(with_back(
            format!("adding source {}: {why}", src.name),
            back,
        ));
    }
    let note = match check_matches(req.sclbench, project_dir, req.program, req.block) {
        Ok(note) => note,
        Err(why) => {
            let back = restore_source(req.com, req.program, &src.name, &backup, req.out);
            return Err(with_back(
                format!("checking source {}: {why}", src.file_name),
                back,
            ));
        }
    };
    if let Err(why) = super::evidence::record_update(
        project_dir,
        req.program,
        &src.file_name,
        &src.raw,
        &new_raw,
        req.block,
        &symbols,
        req.before_in_step,
    ) {
        crate::ops::sclbench_exe::daemon_log(&format!("source match evidence: {why}"));
    }
    Ok(SourceUpdate {
        state: SourceState::Match,
        detail: updated_detail(note),
        updated: true,
        file: Some(src.file_name),
        with: Vec::new(),
    })
}

pub(super) fn with_back(why: String, back: Result<(), String>) -> String {
    match back {
        Ok(()) => format!("{why}; source restored from backup"),
        Err(e) => format!("{why}; could not restore source: {e}"),
    }
}

pub(super) fn restore_source(
    com: &mut dyn Step7,
    program: &ProgramRef,
    name: &str,
    backup: &Path,
    out: &Path,
) -> Result<(), String> {
    if !backup.is_file() {
        return Err("source backup not found".into());
    }
    com.add_source(program, name, backup, out)
}

pub(super) fn stage_source(
    out: &Path,
    name: &str,
    kind: SourceKind,
    bytes: &[u8],
) -> Result<PathBuf, String> {
    let dir = out.join("source-update");
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let path = dir.join(format!(
        "{}.{}",
        crate::sources::source_file_name(name).unwrap_or_else(|| "source".into()),
        kind.ext()
    ));
    std::fs::write(&path, bytes).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(path)
}

pub(super) fn symbol_map(project_dir: &Path, program: &ProgramRef) -> BTreeMap<String, String> {
    let Ok(snap) = crate::s7p_read::read_project(project_dir) else {
        return BTreeMap::new();
    };
    (snap.programs.iter())
        .find(|p| {
            p.program.name.eq_ignore_ascii_case(&program.name)
                && (program.parent.is_empty()
                    || p.program.parent.eq_ignore_ascii_case(&program.parent))
        })
        .map(|p| p.symbol_to_block.clone())
        .unwrap_or_default()
}

/// The source of the project (AWL or SCL) whose split units name `block`.
pub(super) fn find_source(
    project_dir: &Path,
    program: &ProgramRef,
    block: &str,
    symbols: &BTreeMap<String, String>,
) -> Result<Option<SourceRef>, String> {
    let project = sclbench_s7p::Project::open(project_dir)
        .map_err(|e| format!("{}: {e}", project_dir.display()))?;
    let programs = project.programs();
    let Some(prog) = crate::s7p_read::find_program(&programs, program) else {
        return Ok(None);
    };
    let sources = project.sources(prog).map_err(|e| e.to_string())?;
    for src in sources {
        let ext = src.extension();
        let kind = match ext.as_str() {
            "AWL" => SourceKind::Awl,
            "SCL" => SourceKind::Scl,
            _ => continue,
        };
        let raw = project.source_text(&src).map_err(|e| e.to_string())?;
        let has = sclbench_awl::split_source(&raw)
            .units
            .iter()
            .any(|u| unit_is_block(&unit_text(&u.identifier), block, Some(symbols)));
        if !has {
            continue;
        }
        let name = crate::s7p_read::decode_field(&src.name);
        return Ok(Some(SourceRef {
            file_name: format!("{}.{}", name, kind.ext()),
            name,
            kind,
            raw,
        }));
    }
    Ok(None)
}

/// The source defining `block`, AWL or SCL, with the symbol map needed to name it.
pub(super) fn find_for(
    project_dir: &Path,
    program: &ProgramRef,
    block: &str,
) -> Result<Option<SourceRef>, String> {
    let symbols = symbol_map(project_dir, program);
    find_source(project_dir, program, block, &symbols)
}

/// `new_text` in the line endings of `unit` and cp1252, replacing only its byte range.
pub fn replace_awl_fragment(
    original: &[u8],
    block: &str,
    new_text: &str,
    symbols: Option<&BTreeMap<String, String>>,
) -> Result<Vec<u8>, String> {
    let split = sclbench_awl::split_source(original);
    let unit = only_unit(&split, block, symbols)?;
    let encoded = fit_fragment(original, unit, new_text)?;
    let mut out = Vec::with_capacity(original.len() + encoded.len());
    out.extend_from_slice(&original[..unit.byte_start]);
    out.extend_from_slice(&encoded);
    out.extend_from_slice(&original[unit.byte_end..]);
    verify_replacement(&out, &split, unit, block, symbols)?;
    Ok(out)
}

/// STEP 7's `GenerateSource` of the block in the project (just copied from the CPU).
fn generated_text(
    com: &mut dyn Step7,
    program: &ProgramRef,
    block: &str,
    out: &Path,
) -> Result<String, String> {
    let dir = out.join("source-gen");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let wanted = [Wanted::block(program.clone(), block.to_string())];
    let generated = com.generate(Some(&wanted), &dir)?;
    let g = generated
        .blocks
        .iter()
        .find(|b| b.block.eq_ignore_ascii_case(block))
        .ok_or("STEP 7 GenerateSource gave no block")?;
    let path = g
        .result
        .as_ref()
        .map_err(|why| format!("STEP 7 GenerateSource: {why}"))?;
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(decode_cp1252(&bytes))
}

/// The decoded sclbench text of the block from the scratch copy, when GenerateSource failed.
fn fallback_text(req: &UpdateRequest<'_>, gen_why: &str) -> Result<String, String> {
    let folder = req
        .scratch_folder
        .map(str::to_string)
        .or_else(|| crate::s7p_read::program_folder(req.scratch, Some(req.program)));
    stl_text(req.sclbench, req.scratch, req.block, folder.as_deref()).ok_or_else(|| {
        format!(
            "source not updated: GenerateSource: {gen_why}; sclbench project stl returned empty text"
        )
    })
}

/// One `project sources --diff BLOCK` run, shared by the take's check and the fresh status.
/// `--ignore-missing-initials` is asked only for a code block and only the CLI decides whether
/// source-only initial values are ignored; `note` is the count note the CLI printed.
pub(super) struct SourceDiff {
    pub(super) code: Option<i32>,
    pub(super) stdout: String,
    pub(super) stderr: String,
    pub(super) note: Option<String>,
}

fn source_diff_args(project: &Path, folder: Option<&str>, block: &str) -> Vec<String> {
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
    let compact: String = block.chars().filter(|c| !c.is_whitespace()).collect();
    let code_block = crate::blocks::parse_any_block(&compact)
        .is_some_and(|name| !name.starts_with("DB") && !name.starts_with("UDT"));
    if code_block {
        args.push("--ignore-missing-initials".to_string());
    }
    args
}

pub(super) fn run_source_diff(
    exe: &Path,
    project: &Path,
    folder: Option<&str>,
    block: &str,
) -> Result<SourceDiff, String> {
    let args = source_diff_args(project, folder, block);
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    let ran = Sclbench {
        exe: exe.to_path_buf(),
    }
    .run(&refs)?;
    Ok(SourceDiff {
        code: ran.code,
        note: source_only_initial_note(&ran.stdout),
        stdout: ran.stdout,
        stderr: ran.stderr,
    })
}

/// The status detail of a source whose text matches the block, keeping the source-only initial
/// values note the shared diff printed.
pub(super) fn match_detail(note: Option<&str>) -> String {
    match note {
        Some(note) => format!("text matches; {note}"),
        None => "text matches".into(),
    }
}

/// `sclbench project sources --diff BLOCK`: exit 0 (the source text matches the block). The
/// take may ignore source-only initial values for a code block, and returns that count note for
/// the result line. The fresh status uses [`run_source_diff`] too.
pub(super) fn check_matches(
    exe: &Path,
    project: &Path,
    program: &ProgramRef,
    block: &str,
) -> Result<Option<String>, String> {
    let folder = crate::s7p_read::program_folder(project, Some(program));
    let ran = run_source_diff(exe, project, folder.as_deref(), block)?;
    if ran.code == Some(0) {
        return Ok(ran.note);
    }
    let line = ran
        .stdout
        .lines()
        .chain(ran.stderr.lines())
        .rev()
        .find(|l| l.contains("line(s) apart"))
        .or_else(|| ran.stderr.lines().rev().find(|l| !l.trim().is_empty()))
        .unwrap_or("source did not match the block");
    let pairs = first_differing_pairs(&ran.stdout, 3);
    let message = if pairs.is_empty() {
        line.trim().to_string()
    } else {
        format!("{}; {pairs}", line.trim())
    };
    crate::ops::sclbench_exe::daemon_log(&format!("source check {block}: {message}"));
    Err(message)
}

fn updated_detail(note: Option<String>) -> String {
    match note {
        Some(note) => format!("updated; {note}"),
        None => "updated".into(),
    }
}

fn source_only_initial_note(stdout: &str) -> Option<String> {
    stdout
        .lines()
        .map(str::trim)
        .find(|line| {
            line.starts_with("initial values of ") && line.ends_with(" are in the source only")
        })
        .map(str::to_string)
}

/// The first differing line pairs from `project sources --diff` output, for the log: a hunk's
/// removed source lines against its added block lines. Never used to decide the verdict.
pub(super) fn first_differing_pairs(stdout: &str, max: usize) -> String {
    let mut pairs: Vec<(String, String)> = Vec::new();
    let mut removed: Vec<String> = Vec::new();
    let mut added: Vec<String> = Vec::new();
    let flush =
        |removed: &mut Vec<String>, added: &mut Vec<String>, pairs: &mut Vec<(String, String)>| {
            for (i, left) in removed.iter().enumerate() {
                let right = added.get(i).cloned().unwrap_or_else(|| "(no line)".into());
                pairs.push((left.clone(), right));
            }
            for right in added.iter().skip(removed.len()) {
                pairs.push(("(no line)".into(), right.clone()));
            }
            removed.clear();
            added.clear();
        };
    for line in stdout.lines() {
        if line.starts_with("--- ") || line.starts_with("+++ ") || line.starts_with("@@") {
            flush(&mut removed, &mut added, &mut pairs);
            continue;
        }
        if let Some(rest) = line.strip_prefix('-') {
            removed.push(rest.to_string());
        } else if let Some(rest) = line.strip_prefix('+') {
            added.push(rest.to_string());
        } else if line.contains("line(s) apart") || line.trim().is_empty() {
            flush(&mut removed, &mut added, &mut pairs);
        }
    }
    flush(&mut removed, &mut added, &mut pairs);
    if pairs.is_empty() {
        return String::new();
    }
    let shown: Vec<String> = pairs
        .into_iter()
        .take(max)
        .map(|(a, b)| format!("source {a:?} / block {b:?}"))
        .collect();
    format!("first differing pairs: {}", shown.join(" | "))
}

/// The bytes of the source `name` as the project holds them now.
pub(super) fn read_source_bytes(
    project_dir: &Path,
    program: &ProgramRef,
    name: &str,
) -> Result<Vec<u8>, String> {
    let project = sclbench_s7p::Project::open(project_dir)
        .map_err(|e| format!("{}: {e}", project_dir.display()))?;
    let programs = project.programs();
    let Some(prog) = crate::s7p_read::find_program(&programs, program) else {
        return Err("program not found".into());
    };
    let sources = project.sources(prog).map_err(|e| e.to_string())?;
    for src in sources {
        if crate::s7p_read::decode_field(&src.name).eq_ignore_ascii_case(name) {
            return project.source_text(&src).map_err(|e| e.to_string());
        }
    }
    Err(format!("source {name} not found in the project"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEADER: &str = "// batch source\n// edited by hand\n";

    fn multi(eol: &str) -> Vec<u8> {
        format!(
            "{HEADER}FUNCTION FC 1 : VOID{eol}TITLE =First{eol}VERSION : 0.1{eol}BEGIN{eol}      SET;{eol}END_FUNCTION{eol}{eol}// between FC1 and FC2{eol}FUNCTION FC 2 : INT{eol}TITLE =Second{eol}VERSION : 0.1{eol}BEGIN{eol}      L     1;{eol}END_FUNCTION{eol}{eol}// tail comment{eol}DATA_BLOCK DB 3{eol}TITLE =Third{eol}VERSION : 0.1{eol}BEGIN{eol}END_DATA_BLOCK{eol}"
        )
        .into_bytes()
    }

    fn new_fc2() -> String {
        "FUNCTION FC 2 : INT\nTITLE =Second changed\nVERSION : 0.2\nBEGIN\n      L     2;\n      T     MW 10;\nEND_FUNCTION\n".into()
    }

    fn units(bytes: &[u8]) -> Vec<Vec<u8>> {
        sclbench_awl::split_source(bytes)
            .units
            .into_iter()
            .map(|u| u.source)
            .collect()
    }

    fn gaps(bytes: &[u8]) -> Vec<Vec<u8>> {
        let s = sclbench_awl::split_source(bytes);
        let mut out = Vec::new();
        for (a, b) in s.gaps {
            out.push(bytes[a..b].to_vec());
        }
        out
    }

    #[test]
    fn replaces_a_fragment_in_the_middle_keeping_everything_else() {
        let orig = multi("\n");
        let before = units(&orig);
        let gaps_before = gaps(&orig);
        let out = replace_awl_fragment(&orig, "FC2", &new_fc2(), None).unwrap();
        let after = units(&out);
        assert_eq!(after.len(), 3);
        assert_eq!(after[0], before[0]);
        assert_eq!(after[2], before[2]);
        assert_ne!(after[1], before[1]);
        assert!(String::from_utf8_lossy(&after[1]).contains("T     MW 10;"));
        assert_eq!(gaps(&out), gaps_before);
        assert!(out.starts_with(HEADER.as_bytes()));
        assert!(String::from_utf8_lossy(&out).contains("// between FC1 and FC2"));
        assert!(String::from_utf8_lossy(&out).contains("// tail comment\n"));
        assert!(String::from_utf8_lossy(&out).ends_with("END_DATA_BLOCK\n"));
    }

    #[test]
    fn replaces_a_fragment_at_the_start_and_at_the_end() {
        let orig = multi("\n");
        let before = units(&orig);
        let first = "FUNCTION FC 1 : VOID\nTITLE =New\nVERSION : 0.2\nBEGIN\n      SET;\n      SAVE;\nEND_FUNCTION\n";
        let out = replace_awl_fragment(&orig, "FC1", first, None).unwrap();
        let after = units(&out);
        assert_eq!(after[1], before[1]);
        assert_eq!(after[2], before[2]);
        assert!(String::from_utf8_lossy(&after[0]).contains("SAVE;"));
        assert!(out.starts_with(b"// batch source\n// edited by hand\nFUNCTION FC 1"));
        let last = "DATA_BLOCK DB 3\nTITLE =Last\nVERSION : 0.2\nBEGIN\nEND_DATA_BLOCK\n";
        let out = replace_awl_fragment(&orig, "DB3", last, None).unwrap();
        let after = units(&out);
        assert_eq!(after[0], before[0]);
        assert_eq!(after[1], before[1]);
        assert!(String::from_utf8_lossy(&after[2]).contains("TITLE =Last"));
        assert!(!out.starts_with(b"FUNCTION"));
    }

    #[test]
    fn crlf_and_missing_final_newline_are_kept() {
        let orig = multi("\r\n");
        let out = replace_awl_fragment(
            &orig,
            "FC 1",
            "FUNCTION FC 1 : VOID\nBEGIN\n      SET;\nEND_FUNCTION\n",
            None,
        )
        .unwrap();
        assert!(!out.windows(2).any(|w| w == b"\n\n"));
        assert!(out.windows(2).any(|w| w == b"\r\n"));
        // the middle block must end the same way as the original one
        let orig_lf =
            b"FUNCTION FC 1 : VOID\nBEGIN\nEND_FUNCTION\nFUNCTION FC 2 : VOID\nBEGIN\nEND_FUNCTION";
        let out = replace_awl_fragment(
            orig_lf,
            "FC2",
            "FUNCTION FC 2 : VOID\nBEGIN\n      SET;\nEND_FUNCTION\n",
            None,
        )
        .unwrap();
        assert!(out.ends_with(b"END_FUNCTION"));
        assert!(String::from_utf8_lossy(&out).contains("SET;"));
        assert!(out.starts_with(b"FUNCTION FC 1 : VOID\nBEGIN\nEND_FUNCTION\n"));
    }

    #[test]
    fn cp1252_bytes_of_other_blocks_and_the_new_fragment_are_kept() {
        // 0xe4 = ä, 0x80 = € in cp1252
        let mut orig =
            b"FUNCTION FC 1 : VOID\nTITLE =Gr\xe4\xdfe \x80\nBEGIN\n      SET;\nEND_FUNCTION\n"
                .to_vec();
        orig.extend_from_slice(b"// caf\xe9 comment\nFUNCTION FC 2 : VOID\nBEGIN\nEND_FUNCTION\n");
        let new = "FUNCTION FC 1 : VOID\nTITLE =Neue Größe €\nBEGIN\n      SET;\n      SAVE;\nEND_FUNCTION\n";
        let out = replace_awl_fragment(&orig, "FC1", new, None).unwrap();
        assert!(out.windows(2).any(|w| w == [0xf6, 0xdf]));
        assert!(out.windows(1).any(|w| w == [0x80]));
        assert!(out.windows(1).any(|w| w == [0xe9]));
        // the other block's bytes stayed byte for byte
        let before = units(&orig);
        let after = units(&out);
        assert_eq!(after[1], before[1]);
    }

    #[test]
    fn several_blocks_and_missing_blocks() {
        let orig = multi("\n");
        let out = replace_awl_fragment(
            &orig,
            "DB 3",
            "DATA_BLOCK DB 3\nBEGIN\nEND_DATA_BLOCK\n",
            None,
        )
        .unwrap();
        assert_eq!(units(&out).len(), 3);
        let err = replace_awl_fragment(
            &orig,
            "FC 99",
            "FUNCTION FC 99 : VOID\nBEGIN\nEND_FUNCTION\n",
            None,
        )
        .unwrap_err();
        assert!(err.contains("not found"), "{err}");
        let dup = b"FUNCTION FC 1 : VOID\nBEGIN\nEND_FUNCTION\nFUNCTION FC 1 : VOID\nBEGIN\nEND_FUNCTION\n";
        let err = replace_awl_fragment(
            dup,
            "FC1",
            "FUNCTION FC 1 : VOID\nBEGIN\nEND_FUNCTION\n",
            None,
        )
        .unwrap_err();
        assert!(err.contains("more than once"), "{err}");
    }

    #[test]
    fn quoted_symbol_names_match_through_the_symbol_table() {
        let mut syms = BTreeMap::new();
        syms.insert("motor".to_string(), "FC12".to_string());
        let orig = b"FUNCTION \"Motor\" : VOID\nBEGIN\nEND_FUNCTION\n";
        assert!(unit_is_block("\"Motor\"", "FC12", Some(&syms)));
        assert!(!unit_is_block("\"Motor\"", "FC13", Some(&syms)));
        let out = replace_awl_fragment(
            orig,
            "FC12",
            "FUNCTION \"Motor\" : VOID\nBEGIN\n      SET;\nEND_FUNCTION\n",
            Some(&syms),
        )
        .unwrap();
        assert!(String::from_utf8_lossy(&out).contains("SET;"));
    }

    #[test]
    fn the_source_only_initial_note_reaches_the_update_detail() {
        let stdout = "--- source batch001.awl\n+++ block FC110\n2 line(s) apart of 10 and 10 after normalization\ninitial values of 2 members are in the source only\n";
        let note = source_only_initial_note(stdout);
        assert_eq!(
            note.as_deref(),
            Some("initial values of 2 members are in the source only")
        );
        assert_eq!(
            updated_detail(note),
            "updated; initial values of 2 members are in the source only"
        );
        assert_eq!(
            updated_detail(source_only_initial_note("2 line(s) apart\n")),
            "updated"
        );
    }

    #[test]
    fn the_first_differing_pairs_come_from_the_diff_hunks() {
        let stdout = "--- source batch001.awl lines 1-9\n+++ block FC110\n@@\n L 1\n- L 2\n+ L 3\n L 4\n--- source\n+++ block\n-L 5\n+L 6\n 3 line(s) apart of 10 and 10 after normalization\n";
        let pairs = first_differing_pairs(stdout, 3);
        assert!(
            pairs.contains("source \" L 2\" / block \" L 3\""),
            "{pairs}"
        );
        assert!(pairs.contains("source \"L 5\" / block \"L 6\""), "{pairs}");
        assert_eq!(first_differing_pairs("2 line(s) apart\n", 3), "");
    }

    #[test]
    fn only_added_lines_get_an_empty_source_side() {
        let stdout = "--- source\n+++ block\n@@\n+L 1\n+L 2\n 2 line(s) apart\n";
        let pairs = first_differing_pairs(stdout, 3);
        assert!(
            pairs.contains("source \"(no line)\" / block \"L 1\""),
            "{pairs}"
        );
        assert!(
            pairs.contains("source \"(no line)\" / block \"L 2\""),
            "{pairs}"
        );
    }

    #[test]
    fn more_added_than_removed_lines_do_not_panic() {
        let stdout = "--- source\n+++ block\n@@\n-L old\n+L new 1\n+L new 2\n 3 line(s) apart\n";
        let pairs = first_differing_pairs(stdout, 3);
        assert!(
            pairs.contains("source \"L old\" / block \"L new 1\""),
            "{pairs}"
        );
        assert!(
            pairs.contains("source \"(no line)\" / block \"L new 2\""),
            "{pairs}"
        );
    }

    #[test]
    fn source_diff_args_ask_for_source_only_initials_only_for_code_blocks() {
        let project = Path::new("/tmp/project");
        for (block, want) in [
            ("FC110", true),
            ("FB 110", true),
            ("OB 80", true),
            ("DB206", false),
            ("DB 206", false),
            ("UDT3", false),
            ("UDT 3", false),
        ] {
            let args = source_diff_args(project, Some("0001"), block);
            assert_eq!(
                args.iter().any(|a| a == "--ignore-missing-initials"),
                want,
                "{block}: {args:?}"
            );
            assert!(
                args.windows(2)
                    .any(|w| w[0] == "--folder" && w[1] == "0001"),
                "{block}: {args:?}"
            );
        }
    }

    #[test]
    fn match_detail_keeps_the_source_only_initial_note() {
        assert_eq!(match_detail(None), "text matches");
        assert_eq!(
            match_detail(Some("initial values of 2 members are in the source only")),
            "text matches; initial values of 2 members are in the source only"
        );
    }

    #[test]
    fn only_removed_lines_get_an_empty_block_side() {
        let stdout = "--- source\n+++ block\n@@\n-L old 1\n-L old 2\n 2 line(s) apart\n";
        let pairs = first_differing_pairs(stdout, 3);
        assert!(
            pairs.contains("source \"L old 1\" / block \"(no line)\""),
            "{pairs}"
        );
        assert!(
            pairs.contains("source \"L old 2\" / block \"(no line)\""),
            "{pairs}"
        );
    }
}
