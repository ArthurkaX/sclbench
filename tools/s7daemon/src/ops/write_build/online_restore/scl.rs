//! Updating an SCL source after "Take from CPU": the CPU block is lifted with
//! `sclbench project lift` (`--report` gives the compiler option the code shows), the block's
//! fragment in the `.scl` (with the compiler option line before it) is replaced on the byte
//! range `sclbench_awl::split_source` gives it, the whole source is compiled in a fresh scratch
//! copy and all blocks of the source are compared with the project, and only then the source
//! is added back without compiling, checked with `project sources --diff` and the sync copy
//! written. A refusal or difference leaves the project's source untouched and goes into the
//! status as `stale`.

use super::common::{hides_code, unit_block_name, unit_text};
use super::source::{self, SourceKind, SourceRef};
use crate::blocks::{decode_cp1252, encode_cp1252};
use crate::desktop::online_diff::Origin;
use crate::desktop::online_diff::{SourceState, SourceUpdate};
use crate::desktop::selection::ProgramRef;
use crate::desktop::title::ProjectRef;
use crate::ops::sclbench_exe::{Sclbench, why};
use crate::progress::{self, Phase};
use crate::step7::{ComSetup, Step7};
use sclbench_awl::split_source;
use std::collections::BTreeMap;
use std::path::Path;

/// The lifted text and the `Scl_CreateDebugInfo` option the lifter's report names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Lifted {
    pub text: String,
    pub debug_info: bool,
}

/// What the scratch compile check needs.
pub(super) struct CompileRequest<'a> {
    pub project: &'a Path,
    pub program: &'a ProgramRef,
    pub block: &'a str,
    pub source_name: &'a str,
    /// The updated source file to add and compile in the scratch copy.
    pub staged: &'a Path,
    /// Every block the source defines (whole file, not only the taken block).
    pub source_blocks: &'a [String],
    pub out: &'a Path,
}

/// The external steps of the SCL pipeline; tests replace it with a fake.
pub(super) trait Runner {
    fn lift(&mut self, scratch: &Path, block: &str, out: &Path) -> Result<Lifted, String>;
    fn compile_check(
        &mut self,
        req: &CompileRequest<'_>,
        progress: &mut dyn FnMut(&str),
    ) -> Result<(), String>;
    fn add_source(
        &mut self,
        program: &ProgramRef,
        name: &str,
        file: &Path,
        out: &Path,
    ) -> Result<(), String>;
    fn check_matches(
        &mut self,
        project: &Path,
        program: &ProgramRef,
        block: &str,
    ) -> Result<(), String>;
}

/// What updating the SCL source needs.
pub(super) struct SclUpdate<'a> {
    pub project_dir: &'a Path,
    pub project: &'a ProjectRef,
    pub program: &'a ProgramRef,
    pub block: &'a str,
    pub source: SourceRef,
    pub symbols: &'a BTreeMap<String, String>,
    pub scratch: &'a Path,
    pub out: &'a Path,
    pub origin: Origin,
    pub progress: &'a mut dyn FnMut(&str),
}

/// The real runner: `sclbench` for lift/verify, a fresh STEP 7 session for the scratch
/// compile, and the daemon's existing COM session for the project write.
pub(super) struct ComRunner<'a> {
    pub com: &'a mut dyn Step7,
    pub exe: &'a Path,
    pub setup: ComSetup,
    pub project: &'a ProjectRef,
    pub folder: Option<String>,
    pub names_from: String,
    pub origin: Origin,
}

impl Runner for ComRunner<'_> {
    fn lift(&mut self, scratch: &Path, block: &str, out: &Path) -> Result<Lifted, String> {
        let report = out.join("lift-report.jsonl");
        let _ = std::fs::remove_file(&report);
        let mut args = vec![
            "project".to_string(),
            "lift".to_string(),
            scratch.display().to_string(),
            block.to_string(),
        ];
        if let Some(folder) = &self.folder {
            args.extend(["--folder".to_string(), folder.clone()]);
        }
        if !self.names_from.is_empty() {
            args.extend(["--names-from".to_string(), self.names_from.clone()]);
        }
        args.extend(["--report".to_string(), report.display().to_string()]);
        let refs: Vec<&str> = args.iter().map(String::as_str).collect();
        let ran = Sclbench {
            exe: self.exe.to_path_buf(),
        }
        .run(&refs)?;
        match ran.code {
            Some(0) => {
                let debug_info = report_debug_info(&report, block)?;
                if ran.stdout.trim().is_empty() {
                    return Err("sclbench project lift returned empty text".into());
                }
                Ok(Lifted {
                    text: ran.stdout,
                    debug_info,
                })
            }
            Some(3) => Err(last_line(&ran.stderr).unwrap_or_else(|| "block does not lift".into())),
            _ => Err(why(&ran, "project lift")),
        }
    }

    fn compile_check(
        &mut self,
        req: &CompileRequest<'_>,
        progress: &mut dyn FnMut(&str),
    ) -> Result<(), String> {
        let verify_dir = req.out.join("scl-verify");
        if verify_dir.exists() {
            std::fs::remove_dir_all(&verify_dir)
                .map_err(|e| format!("{}: {e}", verify_dir.display()))?;
        }
        crate::step7::online::prepare_scratch(req.project, &verify_dir)
            .map_err(|e| format!("new scratch copy: {e}"))?;
        let verify_project = ProjectRef {
            name: format!("{} (scl verify)", self.project.name),
            path: Some(verify_dir.display().to_string()),
            online: false,
        };
        let mut com = crate::step7::session::connect(self.setup.clone(), verify_project);
        let cout = req.out.join("scl-compile-out");
        if cout.exists() {
            std::fs::remove_dir_all(&cout).map_err(|e| format!("{}: {e}", cout.display()))?;
        }
        std::fs::create_dir_all(&cout).map_err(|e| format!("{}: {e}", cout.display()))?;
        com.list_project(&cout)
            .map_err(|e| format!("scratch in STEP 7 list: {e}"))?;
        progress("compiling in scratch…");
        progress::phase(Phase::Named("online-compile"));
        com.add_source(req.program, req.source_name, req.staged, &cout)
            .map_err(|e| format!("add_source in scratch: {e}"))?;
        if let Err(error) = com.compile_source(req.program, req.source_name, false, &cout) {
            let errors = crate::step7::read_compile_errors(&cout, req.source_name);
            let reason = errors.first().map(|e| e.format_short()).unwrap_or(error);
            return Err(format!("compile in scratch: {reason}"));
        }
        progress(&format!("comparing with {}…", self.origin.take_source()));
        progress::phase(Phase::Named("online-compare"));
        verify_compiled(self.exe, req, &verify_dir, self.folder.as_deref())
    }

    fn add_source(
        &mut self,
        program: &ProgramRef,
        name: &str,
        file: &Path,
        out: &Path,
    ) -> Result<(), String> {
        self.com.add_source(program, name, file, out)
    }

    fn check_matches(
        &mut self,
        project: &Path,
        program: &ProgramRef,
        block: &str,
    ) -> Result<(), String> {
        source::check_matches(self.exe, project, program, block)
    }
}

/// `sclbench project lift --report`: the block's line, its `pragma` (`Scl_CreateDebugInfo`).
fn report_debug_info(path: &Path, block: &str) -> Result<bool, String> {
    #[derive(serde::Deserialize)]
    struct Row {
        #[serde(default)]
        block: String,
        #[serde(default)]
        status: String,
        #[serde(default)]
        pragma: Option<bool>,
    }
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("lift report {}: {e}", path.display()))?;
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        let row: Row = serde_json::from_str(line)
            .map_err(|e| format!("lift report {}: {e}", path.display()))?;
        if !row.block.eq_ignore_ascii_case(block) {
            continue;
        }
        if row.status != "lifted" {
            return Err(format!("lift report: {} {}", row.block, row.status));
        }
        return row
            .pragma
            .ok_or_else(|| format!("lift report: {} has no pragma", row.block));
    }
    Err(format!(
        "lift report {}: no row for {block}",
        path.display()
    ))
}

fn last_line(text: &str) -> Option<String> {
    text.lines()
        .rev()
        .find(|l| !l.trim().is_empty())
        .map(|l| l.trim().to_string())
}

/// Compares the blocks compiled in the scratch copy with the project: every block the source
/// defines and every other block must be equal (code and interface; `verify` ignores ADDINFO),
/// and the target block equals the project's block, which `copy_block` just took from the CPU.
fn verify_compiled(
    exe: &Path,
    req: &CompileRequest<'_>,
    verify_dir: &Path,
    folder: Option<&str>,
) -> Result<(), String> {
    #[derive(serde::Deserialize)]
    struct Doc {
        #[serde(default)]
        blocks: Vec<Row>,
    }
    #[derive(serde::Deserialize)]
    struct Row {
        #[serde(default)]
        block: String,
        #[serde(default)]
        status: String,
        #[serde(default)]
        differs: Vec<String>,
    }
    let mut args = vec![
        "verify".to_string(),
        req.project.display().to_string(),
        verify_dir.display().to_string(),
        "--json".to_string(),
    ];
    if let Some(folder) = folder {
        args.extend([
            "--folder".to_string(),
            folder.to_string(),
            "--new-folder".to_string(),
            folder.to_string(),
        ]);
    }
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    let ran = Sclbench {
        exe: exe.to_path_buf(),
    }
    .run(&refs)?;
    if !matches!(ran.code, Some(0) | Some(1)) {
        return Err(why(&ran, "verify"));
    }
    let doc: Doc = serde_json::from_str(ran.stdout.trim())
        .map_err(|e| format!("sclbench verify JSON: {e}"))?;
    let equal = |row: &Row| row.status == "equal";
    let describe = |row: &Row| {
        if row.differs.is_empty() {
            format!("{} {}", row.block, row.status)
        } else {
            format!("{} {}: {}", row.block, row.status, row.differs.join(", "))
        }
    };
    for wanted in req.source_blocks {
        match doc
            .blocks
            .iter()
            .find(|r| r.block.eq_ignore_ascii_case(wanted))
        {
            Some(row) if equal(row) => {}
            Some(row) => return Err(describe(row)),
            None => return Err(format!("{wanted}: block missing from comparison")),
        }
    }
    if let Some(row) = doc.blocks.iter().find(|r| !equal(r)) {
        return Err(describe(row));
    }
    let _ = req.block;
    Ok(())
}

/// Replaces the block's fragment in `original`: the body takes the block's line endings and
/// cp1252, and the compiler option line immediately before the block (when there is one) is
/// rewritten to `options_line`; without one it is inserted. Everything else stays byte for byte.
pub(super) fn replace_scl_fragment(
    original: &[u8],
    block: &str,
    options_line: &str,
    body: &str,
    symbols: &BTreeMap<String, String>,
) -> Result<Vec<u8>, String> {
    let split = split_source(original);
    let unit = source::only_unit(&split, block, Some(symbols))?;
    let body_bytes = source::fit_fragment(original, unit, body)?;
    let option_bytes = encode_cp1252(options_line)
        .map_err(|c| format!("character {c:?} cannot be encoded as cp1252"))?;
    let mut out = Vec::with_capacity(original.len() + body_bytes.len() + option_bytes.len());
    if let Some((start, end)) = preceding_pragma(original, unit.byte_start) {
        out.extend_from_slice(&original[..start]);
        out.extend_from_slice(&option_bytes);
        out.extend_from_slice(&original[end..unit.byte_start]);
    } else {
        out.extend_from_slice(&original[..unit.byte_start]);
        out.extend_from_slice(&option_bytes);
        out.extend_from_slice(source::unit_eol(original, unit).as_bytes());
    }
    out.extend_from_slice(&body_bytes);
    out.extend_from_slice(&original[unit.byte_end..]);
    source::verify_replacement(original, &out, &split, unit, block, Some(symbols))?;
    Ok(out)
}

/// The compiler option line (`{...}`) directly before the unit, as its content range (the line
/// ending stays where it is).
fn preceding_pragma(original: &[u8], unit_start: usize) -> Option<(usize, usize)> {
    if unit_start == 0 || original[..unit_start].last() != Some(&b'\n') {
        return None;
    }
    let before = &original[..unit_start];
    let mut line_end = before.len() - 1;
    if line_end > 0 && before[line_end - 1] == b'\r' {
        line_end -= 1;
    }
    loop {
        let start = before[..line_end]
            .iter()
            .rposition(|b| *b == b'\n')
            .map_or(0, |i| i + 1);
        let line = before[start..line_end].trim_ascii();
        if line.is_empty() {
            if start == 0 {
                return None;
            }
            line_end = start - 1;
            if line_end > 0 && before[line_end - 1] == b'\r' {
                line_end -= 1;
            }
            continue;
        }
        return (line.first() == Some(&b'{') && line.last() == Some(&b'}'))
            .then_some((start, line_end));
    }
}

/// Compiler options a lifted block's pragma shows, with the defaults of the oracle rounds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Options {
    pub optimize: bool,
    pub ok_flag: bool,
    pub array_limits: bool,
    pub debug_info: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            optimize: true,
            ok_flag: false,
            array_limits: false,
            debug_info: false,
        }
    }
}

/// The lifted text with its own pragma removed, and its options; `report_debug` is the
/// lifter's `pragma` from `--report` (the `Scl_CreateDebugInfo` it read from the code).
pub(super) fn lifted_body(text: &str, report_debug: bool) -> (String, Options) {
    let first_end = text.find('\n');
    let first = first_end.map_or(text, |at| &text[..at]);
    let trimmed = first.trim();
    if trimmed.starts_with('{') && trimmed.ends_with('}') {
        let options = Options {
            debug_info: report_debug,
            ..parse_pragma(trimmed)
        };
        let body = first_end.map_or("", |at| &text[at + 1..]);
        (body.to_string(), options)
    } else {
        let options = Options {
            debug_info: report_debug,
            ..Options::default()
        };
        (text.to_string(), options)
    }
}

fn parse_pragma(line: &str) -> Options {
    let inner = line
        .trim()
        .strip_prefix('{')
        .and_then(|s| s.strip_suffix('}'))
        .unwrap_or("");
    let mut options = Options::default();
    for part in inner.split(';') {
        let Some((key, value)) = part.split_once(":=") else {
            continue;
        };
        let value = value.trim().trim_matches('\'').trim_matches('"').trim();
        let on =
            value.eq_ignore_ascii_case("y") || value.eq_ignore_ascii_case("true") || value == "1";
        match key.trim().to_ascii_lowercase().as_str() {
            "scl_optimizeobjectcode" => options.optimize = on,
            "scl_setokflag" => options.ok_flag = on,
            "scl_monitorarraylimits" => options.array_limits = on,
            "scl_createdebuginfo" => options.debug_info = on,
            _ => {}
        }
    }
    options
}

/// Every option the code depends on, the form `sclbench build` writes.
pub(super) fn option_line(options: Options) -> String {
    let flag = |on: bool| if on { 'y' } else { 'n' };
    format!(
        "{{Scl_OptimizeObjectCode:='{}'; Scl_SetOKFlag:='{}'; Scl_MonitorArrayLimits:='{}'; \
         Scl_CreateDebugInfo:='{}'}}",
        flag(options.optimize),
        flag(options.ok_flag),
        flag(options.array_limits),
        flag(options.debug_info)
    )
}

/// The whole SCL update after the block was copied from the CPU.
pub(super) fn update_after_copy(
    runner: &mut dyn Runner,
    req: SclUpdate<'_>,
) -> Result<SourceUpdate, String> {
    let src = req.source;
    let old_text =
        source::unit_of(&src.raw, req.block, req.symbols).map(|u| decode_cp1252(&u.source));
    if old_text.as_deref().is_some_and(hides_code) {
        return Ok(SourceUpdate {
            state: SourceState::Unchecked,
            detail: "KNOW_HOW_PROTECT — source not updated".into(),
            updated: false,
            file: Some(src.file_name),
        });
    }
    let split = split_source(&src.raw);
    let mut source_blocks = Vec::new();
    for unit in &split.units {
        let ident = unit_text(&unit.identifier);
        match unit_block_name(&ident, req.symbols) {
            Some(name) => {
                if !source_blocks
                    .iter()
                    .any(|b: &String| b.eq_ignore_ascii_case(&name))
                {
                    source_blocks.push(name);
                }
            }
            None => {
                return Ok(refuse(
                    req.project_dir,
                    req.block,
                    &src,
                    format!("cannot identify block {ident} in source"),
                ));
            }
        }
    }
    if !source_blocks
        .iter()
        .any(|b| b.eq_ignore_ascii_case(req.block))
    {
        return Ok(refuse(
            req.project_dir,
            req.block,
            &src,
            format!("block {} not found in source", req.block),
        ));
    }
    let backup_dir = req.out.join("source-backup");
    std::fs::create_dir_all(&backup_dir).map_err(|e| format!("{}: {e}", backup_dir.display()))?;
    let backup = backup_dir.join(&src.file_name);
    std::fs::write(&backup, &src.raw).map_err(|e| format!("{}: {e}", backup.display()))?;

    progress::phase(Phase::Named("online-lift"));
    (req.progress)("lifting block…");
    let lifted = match runner.lift(req.scratch, req.block, req.out) {
        Ok(lifted) => lifted,
        Err(why) => {
            return Ok(refuse(
                req.project_dir,
                req.block,
                &src,
                format!("does not lift: {why}"),
            ));
        }
    };
    let (body, options) = lifted_body(&lifted.text, lifted.debug_info);
    let options_line = option_line(options);
    let new_raw = match replace_scl_fragment(&src.raw, req.block, &options_line, &body, req.symbols)
    {
        Ok(bytes) => bytes,
        Err(why) => {
            return Ok(refuse(
                req.project_dir,
                req.block,
                &src,
                format!("replacing fragment in {}: {why}", src.file_name),
            ));
        }
    };
    let staged = source::stage_source(req.out, &src.name, SourceKind::Scl, &new_raw)?;
    let compile = CompileRequest {
        project: req.project_dir,
        program: req.program,
        block: req.block,
        source_name: &src.name,
        staged: &staged,
        source_blocks: &source_blocks,
        out: req.out,
    };
    if let Err(why) = runner.compile_check(&compile, req.progress) {
        return Ok(refuse(
            req.project_dir,
            req.block,
            &src,
            format!("recompile differs: {why}"),
        ));
    }
    (req.progress)("writing source to Sources…");
    progress::phase(Phase::Named("online-source"));
    if let Err(why) = runner.add_source(req.program, &src.name, &staged, req.out) {
        let back = runner.add_source(req.program, &src.name, &backup, req.out);
        return Err(source::with_back(
            format!("adding source {}: {why}", src.name),
            back,
        ));
    }
    if let Err(why) = runner.check_matches(req.project_dir, req.program, req.block) {
        let back = runner.add_source(req.program, &src.name, &backup, req.out);
        return Err(source::with_back(
            format!("checking source {}: {why}", src.file_name),
            back,
        ));
    }
    let note = source::sync_source(
        req.project,
        req.program,
        &src.name,
        SourceKind::Scl,
        &new_raw,
        req.origin,
    );
    super::status::remember_match(req.project_dir, req.block, &src.file_name, &new_raw);
    Ok(SourceUpdate {
        state: SourceState::Match,
        detail: match note {
            Ok(n) if !n.is_empty() => format!("updated; {n}"),
            Ok(_) => "updated".into(),
            Err(e) => format!("updated; sync folder not updated: {e}"),
        },
        updated: true,
        file: Some(src.file_name),
    })
}

fn refuse(project: &Path, block: &str, src: &SourceRef, detail: String) -> SourceUpdate {
    super::status::remember_stale(project, block, &src.file_name, &src.raw, &detail);
    stale_update(src, detail)
}

fn stale_update(src: &SourceRef, detail: String) -> SourceUpdate {
    SourceUpdate {
        state: SourceState::Stale,
        detail,
        updated: false,
        file: Some(src.file_name.clone()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocks::decode_cp1252;

    fn syms() -> BTreeMap<String, String> {
        BTreeMap::new()
    }

    fn multi(eol: &str, pragma: bool) -> Vec<u8> {
        let opt = if pragma {
            format!("{{Scl_OptimizeObjectCode:='y'; Scl_CreateDebugInfo:='n'}}{eol}")
        } else {
            String::new()
        };
        format!(
            "// header comment{eol}{opt}FUNCTION FC 1 : VOID{eol}TITLE =First{eol}BEGIN{eol}  x := 1;{eol}END_FUNCTION{eol}{eol}// between{eol}{opt}FUNCTION FC 2 : VOID{eol}TITLE =Second{eol}BEGIN{eol}  y := 2;{eol}END_FUNCTION{eol}{eol}// tail{eol}{opt}DATA_BLOCK DB 3{eol}BEGIN{eol}END_DATA_BLOCK{eol}"
        )
        .into_bytes()
    }

    fn units(bytes: &[u8]) -> Vec<Vec<u8>> {
        split_source(bytes)
            .units
            .into_iter()
            .map(|u| u.source)
            .collect()
    }

    fn new_body() -> &'static str {
        "FUNCTION FC 2 : VOID\nTITLE =Second changed\nBEGIN\n  y := 3;\nEND_FUNCTION\n"
    }

    #[test]
    fn replacement_keeps_other_blocks_comments_and_bytes() {
        let orig = multi("\n", true);
        let before = units(&orig);
        let opt = option_line(Options::default());
        let out = replace_scl_fragment(&orig, "FC2", &opt, new_body(), &syms()).unwrap();
        let after = units(&out);
        assert_eq!(after.len(), 3);
        assert_eq!(after[0], before[0]);
        assert_eq!(after[2], before[2]);
        assert!(String::from_utf8_lossy(&after[1]).contains("y := 3;"));
        let text = String::from_utf8_lossy(&out);
        assert!(text.starts_with("// header comment\n{Scl_OptimizeObjectCode:='y'; Scl_CreateDebugInfo:='n'}\nFUNCTION FC 1"));
        assert!(text.contains("// between\n{Scl_OptimizeObjectCode:='y'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='n'}\nFUNCTION FC 2"));
        assert!(text.contains(
            "// tail\n{Scl_OptimizeObjectCode:='y'; Scl_CreateDebugInfo:='n'}\nDATA_BLOCK DB 3"
        ));
        assert_eq!(
            text.matches("Scl_OptimizeObjectCode:='y'; Scl_SetOKFlag:='n'")
                .count(),
            1
        );
    }

    #[test]
    fn replacement_inserts_and_preserves_crlf_and_cp1252() {
        let mut orig = multi("\r\n", false);
        // cp1252 ä/€ in another block and a comment
        let pos = orig.windows(5).position(|w| w == b"First").unwrap();
        let mut with_bytes = orig[..pos].to_vec();
        with_bytes.extend_from_slice(b"Gr\xe4\xdfe \x80");
        with_bytes.extend_from_slice(&orig[pos..]);
        orig = with_bytes;
        let opt = option_line(Options::default());
        let body = "FUNCTION FC 1 : VOID\nTITLE =Neue Größe €\nBEGIN\n  x := 4;\nEND_FUNCTION\n";
        let out = replace_scl_fragment(&orig, "FC1", &opt, body, &syms()).unwrap();
        assert!(out.windows(2).any(|w| w == b"\r\n"));
        assert!(!out.windows(2).any(|w| w == b"\n\n"));
        assert!(out.windows(1).any(|w| w == [0x80]));
        assert!(out.windows(1).any(|w| w == [0xe9]) || out.windows(2).any(|w| w == [0xf6, 0xdf]));
        let text = decode_cp1252(&out);
        assert!(text.contains("Größe €"));
        assert!(text.contains("// between\r\n"));
        assert!(text.contains("DATA_BLOCK DB 3"));
        let after = units(&out);
        assert!(String::from_utf8_lossy(&after[1]).contains("y := 2;"));
        assert!(String::from_utf8_lossy(&after[2]).contains("END_DATA_BLOCK"));
    }

    #[test]
    fn missing_and_duplicate_blocks_are_refused() {
        let orig = multi("\n", false);
        let opt = option_line(Options::default());
        let err =
            replace_scl_fragment(&orig, "FC9", &opt, "FUNCTION FC 9\nEND_FUNCTION\n", &syms())
                .unwrap_err();
        assert!(err.contains("not found"), "{err}");
        let dup = b"FUNCTION FC 1 : VOID\nBEGIN\nEND_FUNCTION\nFUNCTION FC 1 : VOID\nBEGIN\nEND_FUNCTION\n";
        let err = replace_scl_fragment(dup, "FC1", &opt, "FUNCTION FC 1\nEND_FUNCTION\n", &syms())
            .unwrap_err();
        assert!(err.contains("more than once"), "{err}");
    }

    #[test]
    fn lifted_pragma_becomes_the_full_option_line_from_the_lift_report() {
        let text = "{Scl_OptimizeObjectCode:='n'; Scl_MonitorArrayLimits:='y'}\nFUNCTION FC 1 : VOID\nBEGIN\nEND_FUNCTION\n";
        let (body, opts) = lifted_body(text, true);
        assert!(body.starts_with("FUNCTION FC 1"));
        assert_eq!(
            option_line(opts),
            "{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='y'; Scl_CreateDebugInfo:='y'}"
        );
        let (_, opts) = lifted_body("FUNCTION FC 1 : VOID\nBEGIN\nEND_FUNCTION\n", false);
        assert_eq!(option_line(opts), option_line(Options::default()));
    }

    struct FakeRunner {
        lift: Result<Lifted, String>,
        compile: Result<(), String>,
        add: Result<(), String>,
        check: Result<(), String>,
        calls: Vec<String>,
        added: Vec<(String, Vec<u8>)>,
        compile_blocks: Vec<String>,
    }

    impl FakeRunner {
        fn ok() -> FakeRunner {
            FakeRunner {
                lift: Ok(Lifted {
                    text: "FUNCTION FC 1 : VOID\nBEGIN\n  x := 1;\nEND_FUNCTION\n".into(),
                    debug_info: false,
                }),
                compile: Ok(()),
                add: Ok(()),
                check: Ok(()),
                calls: Vec::new(),
                added: Vec::new(),
                compile_blocks: Vec::new(),
            }
        }
    }

    impl Runner for FakeRunner {
        fn lift(&mut self, _: &Path, block: &str, _: &Path) -> Result<Lifted, String> {
            self.calls.push(format!("lift {block}"));
            self.lift.clone()
        }
        fn compile_check(
            &mut self,
            req: &CompileRequest<'_>,
            progress: &mut dyn FnMut(&str),
        ) -> Result<(), String> {
            self.calls.push(format!("compile {}", req.source_name));
            progress("compiling in scratch…");
            progress("comparing with CPU…");
            self.compile_blocks = req.source_blocks.to_vec();
            let bytes = std::fs::read(req.staged).unwrap();
            self.added
                .push((format!("staged {}", req.source_name), bytes));
            self.compile.clone()
        }
        fn add_source(
            &mut self,
            _: &ProgramRef,
            name: &str,
            file: &Path,
            _: &Path,
        ) -> Result<(), String> {
            self.calls.push(format!("add {name}"));
            let bytes = std::fs::read(file).unwrap_or_default();
            self.added.push((name.to_string(), bytes));
            self.add.clone()
        }
        fn check_matches(&mut self, _: &Path, _: &ProgramRef, block: &str) -> Result<(), String> {
            self.calls.push(format!("check {block}"));
            self.check.clone()
        }
    }

    fn setup_ctx<'a>(dir: &'a Path, src: SourceRef, block: &'a str) -> SclUpdate<'a> {
        let project = Box::leak(Box::new(ProjectRef {
            name: "p".into(),
            path: Some("/tmp/project".into()),
            online: false,
        }));
        let program = Box::leak(Box::new(ProgramRef {
            name: "S7 Program".into(),
            parent: "".into(),
        }));
        let symbols = Box::leak(Box::new(BTreeMap::new()));
        let progress = Box::leak(Box::new(|_: &str| {}));
        setup(dir, project, program, symbols, progress, src, block)
    }

    fn source() -> SourceRef {
        SourceRef {
            name: "pump".into(),
            kind: SourceKind::Scl,
            file_name: "pump.scl".into(),
            raw: b"FUNCTION FC 1 : VOID\nBEGIN\n  x := 2;\nEND_FUNCTION\n".to_vec(),
        }
    }

    fn setup<'a>(
        dir: &'a Path,
        project: &'a ProjectRef,
        program: &'a ProgramRef,
        symbols: &'a BTreeMap<String, String>,
        progress: &'a mut dyn FnMut(&str),
        src: SourceRef,
        block: &'a str,
    ) -> SclUpdate<'a> {
        SclUpdate {
            project_dir: Path::new("/tmp/project"),
            project,
            program,
            block,
            source: src,
            symbols,
            scratch: Path::new("/tmp/scratch"),
            out: dir,
            origin: Origin::Cpu,
            progress,
        }
    }

    #[test]
    fn pipeline_lift_failure_marks_stale_and_does_not_touch_source() {
        let dir = std::env::temp_dir().join(format!("scl-src-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut runner = FakeRunner::ok();
        runner.lift = Err("not liftable".into());
        let out = update_after_copy(&mut runner, setup_ctx(&dir, source(), "FC1")).unwrap();
        assert_eq!(out.state, SourceState::Stale);
        assert_eq!(out.detail, "does not lift: not liftable");
        assert!(!out.updated);
        assert_eq!(runner.calls, ["lift FC1"]);
        assert!(runner.added.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn pipeline_compile_difference_marks_stale_and_does_not_write_project_source() {
        let dir = std::env::temp_dir().join(format!("scl-src-test2-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut runner = FakeRunner::ok();
        runner.compile = Err("FC1 differs (code)".into());
        let out = update_after_copy(&mut runner, setup_ctx(&dir, source(), "FC1")).unwrap();
        assert_eq!(out.state, SourceState::Stale);
        assert_eq!(out.detail, "recompile differs: FC1 differs (code)");
        assert!(!runner.calls.iter().any(|c| c.starts_with("add ")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn pipeline_equal_writes_the_replaced_source_and_checks_it() {
        let dir = std::env::temp_dir().join(format!("scl-src-test3-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut runner = FakeRunner::ok();
        runner.lift = Ok(Lifted {
            text:
                "{Scl_CreateDebugInfo:='y'}\nFUNCTION FC 1 : VOID\nBEGIN\n  x := 3;\nEND_FUNCTION\n"
                    .into(),
            debug_info: true,
        });
        let out = update_after_copy(&mut runner, setup_ctx(&dir, source(), "FC1")).unwrap();
        assert_eq!(out.state, SourceState::Match);
        assert!(out.updated);
        assert!(runner.calls.contains(&"check FC1".to_string()));
        let written = &runner.added.iter().find(|(n, _)| n == "pump").unwrap().1;
        let text = String::from_utf8_lossy(written);
        assert!(text.starts_with("{Scl_OptimizeObjectCode:='y'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}\nFUNCTION FC 1"));
        assert!(text.contains("x := 3;"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn pipeline_multi_block_scl_compiles_and_compares_every_block() {
        let dir = std::env::temp_dir().join(format!("scl-src-test4-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let raw = b"FUNCTION FC 1 : VOID\nBEGIN\n  x := 2;\nEND_FUNCTION\n\nFUNCTION_BLOCK FB 2\nBEGIN\n  y := 1;\nEND_FUNCTION_BLOCK\n".to_vec();
        let mut src = source();
        src.raw = raw;
        let mut runner = FakeRunner::ok();
        runner.lift = Ok(Lifted {
            text: "FUNCTION FC 1 : VOID\nBEGIN\n  x := 1;\nEND_FUNCTION\n".into(),
            debug_info: false,
        });
        let out = update_after_copy(&mut runner, setup_ctx(&dir, src, "FC1")).unwrap();
        assert_eq!(out.state, SourceState::Match);
        assert_eq!(
            runner.compile_blocks,
            vec!["FC1".to_string(), "FB2".to_string()]
        );
        let written = &runner.added.iter().find(|(n, _)| n == "pump").unwrap().1;
        let text = String::from_utf8_lossy(written);
        assert!(text.contains("FUNCTION FC 1"));
        assert!(text.contains("FUNCTION_BLOCK FB 2"));
        assert!(text.contains("y := 1;"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn pipeline_check_failure_restores_the_source_from_its_backup() {
        let dir = std::env::temp_dir().join(format!("scl-src-test5-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let src = source();
        let original = src.raw.clone();
        let mut runner = FakeRunner::ok();
        runner.check = Err("0 line(s) apart?".into());
        let err = update_after_copy(&mut runner, setup_ctx(&dir, src, "FC1")).unwrap_err();
        assert!(err.contains("checking source pump.scl"), "{err}");
        assert!(err.contains("source restored from backup"), "{err}");
        let added: Vec<_> = runner.added.iter().filter(|(n, _)| n == "pump").collect();
        assert_eq!(added.len(), 2);
        assert_eq!(added[1].1, original);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn pipeline_reports_lift_compile_compare_and_write_phases() {
        let dir = std::env::temp_dir().join(format!("scl-src-test6-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let project = ProjectRef {
            name: "p".into(),
            path: Some("/tmp/project".into()),
            online: false,
        };
        let program = ProgramRef {
            name: "S7 Program".into(),
            parent: "".into(),
        };
        let symbols = BTreeMap::new();
        let mut phases = Vec::new();
        let mut progress = |text: &str| phases.push(text.to_string());
        let mut runner = FakeRunner::ok();
        let req = setup(
            &dir,
            &project,
            &program,
            &symbols,
            &mut progress,
            source(),
            "FC1",
        );
        let out = update_after_copy(&mut runner, req).unwrap();
        assert_eq!(out.state, SourceState::Match);
        assert!(phases.iter().any(|p| p.contains("lift")));
        assert!(phases.iter().any(|p| p.contains("compiling in scratch")));
        assert!(phases.iter().any(|p| p.contains("comparing with CPU")));
        assert!(
            phases
                .iter()
                .any(|p| p.contains("writing source to Sources"))
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
