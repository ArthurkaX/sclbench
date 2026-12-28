//! Naming a block taken from the CPU with positional names (`STAT0`, ...):
//! `sclbench take-names` lists the backup's older names for the taken members
//! by address and type (sure and unsure groups), the window shows them and
//! writes the chosen ones as the block's next text edit. The CPU is never
//! touched; the model path (`sclbench name`) cannot propose for the members
//! of an edited block (it reads the original), so no model run is started.

pub use super::NameRequest;
use super::donor_spec;
use super::marks;
use crate::desktop::online_diff::{NameOutcome, NameWriteOutcome, PositionalMark, TakeList};
use crate::desktop::selection::ProgramRef;
use crate::desktop::title::ProjectRef;
use crate::ops::sclbench_exe::Sclbench;
use crate::sync::{self, Settings, SyncDir};
use sclbench_link::lock::{WriteLock, Writer};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The list result the window and CLI get from `take_list`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TakeListOutcome {
    pub block: String,
    pub summary: String,
    pub warnings: Vec<String>,
    pub error: bool,
    pub list: TakeList,
}

struct TakeContext {
    cli: Sclbench,
    sclb: PathBuf,
    folder: Option<String>,
    root: PathBuf,
    backup: String,
    sync_file: Option<PathBuf>,
    sync_note: Option<String>,
    build: Option<PathBuf>,
    existing_mark: Option<PositionalMark>,
}

fn backup_exists(spec: &str) -> bool {
    // `PATH:FOLDER` is accepted by donors; the mark keeps PATH.
    marks::backup_exists(spec)
}

fn sync_symbols(root: &Path, plc: &str) -> BTreeMap<String, String> {
    let path = root
        .join("view")
        .join(plc)
        .join("Symbols")
        .join("Symbols.sdf");
    let Ok(bytes) = std::fs::read(&path) else {
        return BTreeMap::new();
    };
    let text = sync::decode_view(&format!("view/{plc}/Symbols/Symbols.sdf"), &bytes);
    let mut out = BTreeMap::new();
    let Ok(rows) = crate::symbols::parse(&text) else {
        return out;
    };
    for row in rows {
        let address: String = row.address.split_whitespace().collect();
        if let Some(block) = crate::blocks::parse_any_block(&address) {
            out.insert(row.name.to_ascii_lowercase(), block);
        }
    }
    out
}

fn sync_dir_files(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file())
        .collect();
    out.sort();
    out
}

/// The sync folder file of program `plc` that holds `block`'s source, by the
/// same parts rule the sync runs use (`ops::sclb::parts`); a single-block
/// source preferred.
fn sync_file_for(root: &Path, plc: &str, block: &str) -> Option<PathBuf> {
    let plc_dir = root.join("view").join(plc);
    if !plc_dir.is_dir() {
        return None;
    }
    let symbols = sync_symbols(root, plc);
    let mut best: Option<(bool, PathBuf)> = None;
    for sub in ["Sources", "Blocks"] {
        for path in sync_dir_files(&plc_dir.join(sub)) {
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if !matches!(ext.as_str(), "scl" | "awl") {
                continue;
            }
            let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            let Ok(bytes) = std::fs::read(&path) else {
                continue;
            };
            let key = format!("view/{plc}/{sub}/{stem}");
            let text = sync::decode_view(&key, &bytes);
            let parts = if sub == "Sources" {
                crate::ops::sclb::parts(&format!("{plc}/{sub}/{stem}"), &text, &symbols)
            } else {
                match crate::blocks::block_of_stem(stem) {
                    Some(name) if name.eq_ignore_ascii_case(block) => {
                        vec![crate::ops::sclb::Part {
                            block: name,
                            text: text.clone(),
                        }]
                    }
                    _ => Vec::new(),
                }
            };
            let found = parts.iter().find(|p| p.block.eq_ignore_ascii_case(block));
            if let Some(part) = found {
                let whole = parts.len() == 1 && part.text.trim() == text.trim();
                if !best.as_ref().is_some_and(|(b, _)| *b) {
                    best = Some((whole, path));
                }
            }
        }
    }
    best.map(|(_, p)| p)
}

/// The view folder name (`view/<plc>`) of the program the request names, or
/// whose block folder `folder` is; `None` when the sync folder's settings
/// cannot tell it.
fn sync_plc(
    settings: &Settings,
    program: Option<&ProgramRef>,
    project_dir: &Path,
    folder: Option<&str>,
) -> Option<String> {
    let program = match program {
        Some(p) => p.clone(),
        None => folder.and_then(|f| crate::s7p_read::program_of_folder(project_dir, f))?,
    };
    settings.plc_of(&program).map(str::to_owned)
}

fn take_context(req: &NameRequest<'_>) -> Result<TakeContext, String> {
    let exe = req
        .sclbench
        .as_ref()
        .map_err(|why| format!("naming needs sclbench: {why}"))?
        .clone();
    let project_dir = req
        .project
        .path
        .as_deref()
        .ok_or("the project title names no folder")?;
    let root =
        sync::sync_folder(req.project).ok_or("the project path has no sync folder beside it")?;
    let root = PathBuf::from(root);
    let settings = SyncDir::new(&root, "git").settings();
    let sclb = settings
        .sclb
        .clone()
        .filter(|p| !p.trim().is_empty())
        .ok_or_else(|| {
            format!(
                "{} names no .sclb (sclb = PATH in s7sync.ini): naming proposes into a .sclb",
                root.display()
            )
        })?;
    let sclb = PathBuf::from(sclb);
    let folder = match (req.folder, req.program) {
        (Some(folder), _) => Some(folder.to_owned()),
        (None, Some(program)) => {
            crate::s7p_read::program_folder(Path::new(project_dir), Some(program))
        }
        (None, None) => crate::s7p_read::program_folder(Path::new(project_dir), None),
    };
    let existing_mark = marks::load(&root, req.block);
    let backup = match req.backup {
        Some(b) if !b.trim().is_empty() => b.trim().to_owned(),
        _ => match &existing_mark {
            Some(mark) => mark.backup.clone().ok_or_else(|| {
                format!(
                    "the positional names mark of {} has no backup path (made by an older version): \
                     no names to propose, no guess",
                    req.block
                )
            })?,
            None => {
                return Err(format!(
                    "{} has no positional names mark and no --backup given: no names to propose",
                    req.block
                ));
            }
        },
    };
    if !backup_exists(&backup) {
        return Err(marks::backup_not_found(&backup));
    }
    let plc = sync_plc(
        &settings,
        req.program,
        Path::new(project_dir),
        folder.as_deref(),
    );
    let (sync_file, sync_note) = match plc.as_deref() {
        Some(plc) => (sync_file_for(&root, plc, req.block), None),
        None => (
            None,
            Some(
                "the sync file was not updated: the program of this block folder cannot be told \
                 from the sync folder's settings (s7sync.ini); no file is guessed"
                    .into(),
            ),
        ),
    };
    let build = settings
        .build
        .filter(|b| !b.trim().is_empty())
        .map(PathBuf::from)
        .filter(|b| b.is_dir());
    Ok(TakeContext {
        cli: Sclbench { exe },
        sclb,
        folder,
        root,
        backup,
        sync_file,
        sync_note,
        build,
        existing_mark,
    })
}

fn take_args(ctx: &TakeContext, block: &str, extra: &[String]) -> Vec<String> {
    let mut args = vec![
        "take-names".to_string(),
        ctx.sclb.display().to_string(),
        block.to_string(),
        "--backup".into(),
        donor_spec(&ctx.backup, ctx.folder.as_deref()),
        "--json".into(),
    ];
    if let Some(folder) = &ctx.folder {
        args.extend(["--folder".to_string(), folder.clone()]);
    }
    if let Some(sync_file) = &ctx.sync_file {
        args.extend(["--sync-file".to_string(), sync_file.display().to_string()]);
    }
    if let Some(build) = &ctx.build {
        args.extend(["--build".to_string(), build.display().to_string()]);
    }
    args.extend(extra.iter().cloned());
    args
}

fn cli_refusal(ran: &crate::ops::sclbench_exe::Ran) -> String {
    if let Ok(v) = serde_json::from_str::<serde_json::Value>(ran.stdout.trim())
        && let Some(reason) = v.get("reason").and_then(|r| r.as_str())
    {
        return reason.to_owned();
    }
    let line = ran
        .stderr
        .lines()
        .rev()
        .find(|l| !l.trim().is_empty())
        .map(str::trim)
        .unwrap_or("no message");
    match ran.code {
        Some(code) => format!("sclbench take-names ended with {code}: {line}"),
        None => format!("sclbench take-names was stopped: {line}"),
    }
}

fn run_checked(
    ctx: &TakeContext,
    block: &str,
    extra: &[String],
) -> Result<serde_json::Value, String> {
    let args = take_args(ctx, block, extra);
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    let ran = ctx.cli.run(&refs)?;
    if ran.code != Some(0) {
        return Err(cli_refusal(&ran));
    }
    let text = ran.stdout.trim();
    serde_json::from_str(text)
        .map_err(|e| format!("sclbench take-names answer unreadable ({e}): {text}"))
}

/// A write answer: exit 1 after the edit with the sync file failed still keeps
/// its JSON (`written: true`), so the edit number and left count are read.
fn run_write(
    ctx: &TakeContext,
    block: &str,
    extra: &[String],
) -> Result<serde_json::Value, String> {
    let args = take_args(ctx, block, extra);
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    let ran = ctx.cli.run(&refs)?;
    let text = ran.stdout.trim();
    let parsed = serde_json::from_str::<serde_json::Value>(text).ok();
    if ran.code != Some(0) {
        if let Some(value) = &parsed
            && value.get("written").and_then(|v| v.as_bool()) == Some(true)
        {
            return Ok(value.clone());
        }
        return Err(cli_refusal(&ran));
    }
    parsed.ok_or_else(|| format!("sclbench take-names answer unreadable: {text}"))
}

/// Lists the old names of `block` from the backup kept with its positional
/// mark (or the backup given); writes nothing.
/// Whether `block` is a DB (the `.sclb` name edit way); every other block is
/// an STL code block handled by `code`.
pub fn is_db_block(block: &str) -> bool {
    block.trim().to_ascii_uppercase().starts_with("DB")
}

/// What `M` offered: the DB member list or the STL merged-source summary.
pub enum NameListing {
    Db(TakeListOutcome),
    Code(super::code::CodeListOutcome),
}

pub fn take_list(req: NameRequest<'_>) -> Result<NameListing, String> {
    if !is_db_block(req.block) {
        return super::code::list(req).map(NameListing::Code);
    }
    let ctx = take_context(&req)?;
    (req.progress)("listing the older names…");
    let value = run_checked(&ctx, req.block, &[])?;
    let list: TakeList = serde_json::from_value(value.clone())
        .map_err(|e| format!("sclbench take-names list unreadable: {e}"))?;
    let mut warnings = Vec::new();
    if let Some(note) = &ctx.sync_note {
        warnings.push(note.clone());
    }
    let summary = if list.sync_only && list.members.is_empty() {
        "the edit in force already has the names; the sync file holds the text before it: \
         Enter updates the file"
            .into()
    } else if list.members.is_empty() {
        let reason = list
            .reason
            .clone()
            .or_else(|| list.first_difference.clone())
            .unwrap_or_else(|| "no member matches the backup".into());
        warnings.push(reason.clone());
        let mut line = format!("older layout: no names to propose: {reason}");
        if list.left > 0 {
            line.push_str(&format!(
                "; {} positional names now: name them with `sclbench edit`",
                list.left
            ));
        }
        line
    } else {
        let mut line = list.summary_line();
        if list.left > 0 {
            line.push_str("; name the rest with `sclbench edit`");
        }
        if !list.callers.is_empty() {
            line.push_str(&format!(
                "; {} other source(s) name positional members",
                list.callers.len()
            ));
        }
        line
    };
    Ok(NameListing::Db(TakeListOutcome {
        block: list.block.clone(),
        summary,
        warnings,
        error: false,
        list,
    }))
}

/// Writes the confirmed member names as the block's next text edit, with
/// the text hash the list returned; keeps `s7daemon-write` during it.
pub fn take_write(
    req: &NameRequest<'_>,
    selected: &[String],
    expect: &str,
    all_sure: bool,
    allow_callers: bool,
) -> Result<NameWriteOutcome, String> {
    if expect.trim().is_empty() {
        return Err("writing needs --expect HASH (the text_hash of the list)".into());
    }
    let ctx = take_context(req)?;
    let held = WriteLock::system()
        .take(&Writer::new("s7daemon", &req.project.name))
        .map_err(|refused| refused.to_string())?;
    crate::sync::refuse_keep_failed_beside(Path::new(
        req.project.path.as_deref().unwrap_or_default(),
    ))?;
    let mut extra = Vec::new();
    if all_sure {
        extra.push("--all-sure".to_string());
    } else {
        for var in selected {
            extra.push("--take".into());
            extra.push(var.clone());
        }
    }
    extra.extend(["--expect".to_string(), expect.trim().to_string()]);
    if allow_callers {
        extra.push("--allow-callers".into());
    }
    let value = run_write(&ctx, req.block, &extra);
    let value = match value {
        Ok(v) => v,
        Err(why) => {
            drop(held);
            return Err(why);
        }
    };
    let left = value
        .get("left")
        .and_then(|v| v.as_u64())
        .map(|n| n as usize);
    let names_taken = value
        .get("names_taken")
        .and_then(|v| v.as_u64())
        .unwrap_or(0) as usize;
    let edit = value.get("edit").and_then(|v| v.as_i64());
    let note = value
        .get("note")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_owned();
    let sync_updated = value.get("sync_file_updated").and_then(|v| v.as_bool());
    let sync_failed = value
        .get("sync_file_failed")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let callers_kept = value
        .get("callers_kept")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let mut warnings = Vec::new();
    if let Some(note) = &ctx.sync_note {
        warnings.push(note.clone());
    }
    if let Some(list) = value.get("comments_skipped").and_then(|v| v.as_array()) {
        for skipped in list {
            if let Some(s) = skipped.as_str() {
                warnings.push(format!("comment left out (cp1252): {s}"));
            }
        }
    }
    if callers_kept {
        warnings.push("other sources still name positional members".into());
    }
    let backup = ctx
        .existing_mark
        .as_ref()
        .and_then(|m| m.backup.clone())
        .unwrap_or_else(|| ctx.backup.clone());
    if let Some(left) = left {
        let marked = if left == 0 {
            marks::set(&ctx.root, req.block, None)
        } else {
            let mark = PositionalMark {
                members: left,
                backup: Some(backup.clone()),
                comments: 0,
                titles: 0,
                code: false,
            };
            marks::set(&ctx.root, req.block, Some(&mark))
        };
        if let Err(why) = marked {
            warnings.push(format!("positional names mark not kept: {why}"));
        }
    }
    let mut summary = match (edit, names_taken) {
        (Some(id), n) if n > 0 => format!(
            "{} names written as edit #{id} ({} left)",
            n,
            left.unwrap_or(0)
        ),
        _ => "the edit in force already has the names; the sync file updated".into(),
    };
    if left.is_some_and(|l| l > 0) && names_taken > 0 {
        summary.push_str("; name the rest with `sclbench edit`");
    }
    if names_taken > 0
        && let Some(file) = ctx.sync_file.as_ref().and_then(|p| p.file_name())
    {
        summary.push_str(&format!(
            "; the project source {} still holds positional names until the named edit is written",
            file.to_string_lossy()
        ));
    }
    if !note.is_empty() && names_taken > 0 {
        summary.push_str("; ");
        summary.push_str(&note);
    }
    Ok(NameWriteOutcome {
        block: req.block.to_owned(),
        summary,
        warnings,
        error: sync_failed,
        left,
        backup: Some(backup),
        edit,
        names_taken,
        sync_file_updated: sync_updated,
    })
}

/// Proposes names for a block marked with positional names: the older names
/// of the backup kept with the mark (the list `M` shows); nothing written.
pub fn name_block(req: NameRequest<'_>) -> Result<NameOutcome, String> {
    match take_list(req)? {
        NameListing::Db(listed) => Ok(NameOutcome {
            block: listed.block,
            summary: listed.summary,
            warnings: listed.warnings,
            error: listed.error,
        }),
        NameListing::Code(listed) => Ok(NameOutcome {
            block: listed.block,
            summary: listed.summary,
            warnings: listed.warnings,
            error: listed.error,
        }),
    }
}

/// The `name-block` command line options.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CliArgs {
    pub project: String,
    pub block: String,
    pub backup: Option<String>,
    pub folder: Option<String>,
    pub sclbench: Option<String>,
    pub dry_run: bool,
    pub json: bool,
    pub all_sure: bool,
    pub take: Vec<String>,
    pub expect: Option<String>,
    pub allow_callers: bool,
}

pub const USAGE: &str = "usage: s7daemon-cli name-block --project PATH --block BLOCK
  [--backup BACKUP] [--folder ID] [--sclbench PATH]
  [--all-sure] [--take PATH]... [--expect HASH] [--allow-callers]
  [--dry-run] [--json]
  Lists the old names the backup kept with the positional mark offers for the
  taken members (sure and unsure); with --all-sure or --take and --expect HASH
  writes them as the block's next edit. For a taken STL FB/FC/OB, lists the
  merged source's names and comments; --expect HASH writes the merged source
  through STEP 7 and checks it.";

/// Parses the `name-block` options.
pub fn parse_cli(args: &[String]) -> Result<CliArgs, String> {
    let mut out = CliArgs::default();
    let mut it = args.iter();
    while let Some(flag) = it.next() {
        let mut value = || {
            it.next()
                .cloned()
                .ok_or_else(|| format!("{flag} needs a value"))
        };
        match flag.as_str() {
            "--project" => out.project = value()?,
            "--block" => out.block = value()?,
            "--backup" => out.backup = Some(value()?),
            "--folder" => out.folder = Some(value()?),
            "--export" | "--agent" | "--model" => {
                let _ = value()?;
                return Err(
                    "name-block no longer takes --export, --agent or --model: it only lists \
                     and writes the backup's names"
                        .into(),
                );
            }
            "--no-model" => {
                return Err(
                    "name-block no longer takes --no-model: it never runs the model".into(),
                );
            }
            "--sclbench" => out.sclbench = Some(value()?),
            "--dry-run" => out.dry_run = true,
            "--json" => out.json = true,
            "--all-sure" => out.all_sure = true,
            "--take" => out.take.push(value()?),
            "--expect" => out.expect = Some(value()?),
            "--allow-callers" => out.allow_callers = true,
            other => return Err(format!("unknown option {other}")),
        }
    }
    if out.project.trim().is_empty() {
        return Err("--project PATH is needed".into());
    }
    if out.block.trim().is_empty() {
        return Err("--block BLOCK is needed".into());
    }
    Ok(out)
}

fn request_for<'a>(
    project: &'a ProjectRef,
    parsed: &'a CliArgs,
    exe: Result<PathBuf, String>,
    progress: &'a mut dyn FnMut(&str),
) -> NameRequest<'a> {
    NameRequest {
        project,
        block: &parsed.block,
        backup: parsed.backup.as_deref(),
        program: None,
        folder: parsed.folder.as_deref(),
        dry_run: parsed.dry_run,
        sclbench: exe,
        progress,
    }
}

/// `s7daemon-cli name-block`: lists the old names, or with `--all-sure` /
/// `--take` and `--expect HASH` writes them; exit 0 when done, 1 on refusal,
/// 2 on usage.
pub fn cli_main(
    args: &[String],
    sclbench: Result<PathBuf, String>,
    log_line: &dyn Fn(&str),
) -> i32 {
    let setup = crate::step7::ComSetup {
        helpers: None,
        helper: crate::config::HelperKind::C,
        manager: None,
    };
    cli_main_with(args, sclbench, setup, None, log_line)
}

/// `s7daemon-cli name-block` with the session setup and the linked folder's seen
/// names (needed to write a taken STL code block).
pub fn cli_main_with(
    args: &[String],
    sclbench: Result<PathBuf, String>,
    setup: crate::step7::ComSetup,
    seen: Option<&crate::ops::write_build::checks::Seen>,
    log_line: &dyn Fn(&str),
) -> i32 {
    let parsed = match parse_cli(args) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("name-block: {e}\n{USAGE}");
            return 2;
        }
    };
    let project = ProjectRef::from_path(&parsed.project);
    let exe = parsed
        .sclbench
        .clone()
        .map(|p| Ok(PathBuf::from(p)))
        .unwrap_or(sclbench);
    let mut progress = |text: &str| {
        log_line(text);
        eprintln!("{text}");
    };
    let code_block = !is_db_block(&parsed.block);
    let writing =
        parsed.all_sure || !parsed.take.is_empty() || (code_block && parsed.expect.is_some());
    let result: Result<(bool, String, Vec<String>, serde_json::Value), String> = if writing
        && code_block
    {
        let expect = parsed.expect.clone().unwrap_or_default();
        if expect.trim().is_empty() {
            Err("writing a code block needs --expect HASH (the hash of the list)".into())
        } else if let Some(seen) = seen {
            let scratch = std::env::temp_dir()
                .join("s7daemon-name-block-scratch")
                .join(crate::util::unique());
            match crate::sync::new_backup_path(&project, &crate::util::unique()) {
                Err(why) => Err(why),
                Ok(backup) => super::code::write(super::code::CodeWriteRequest {
                    project: &project,
                    program: None,
                    block: &parsed.block,
                    backup: parsed.backup.as_deref(),
                    folder: parsed.folder.as_deref(),
                    origin: crate::desktop::online_diff::Origin::Cpu,
                    upload: None,
                    scratch: &scratch,
                    backup_dir: &backup,
                    setup: setup.clone(),
                    sclbench: exe,
                    seen,
                    expect: &expect,
                    progress: &mut progress,
                })
                .map(|out| {
                    (
                        true,
                        out.summary.clone(),
                        out.warnings.clone(),
                        serde_json::json!({
                            "written": true,
                            "hash": parsed.expect,
                            "backup": out.backup,
                        }),
                    )
                }),
            }
        } else {
            Err("writing a code block needs the STEP 7 check of this system".into())
        }
    } else if writing {
        let expect = parsed.expect.clone().unwrap_or_default();
        take_write(
            &request_for(&project, &parsed, exe, &mut progress),
            &parsed.take,
            &expect,
            parsed.all_sure,
            parsed.allow_callers,
        )
        .map(|out| {
            let ok = !out.error;
            let summary = out.summary.clone();
            let warnings = out.warnings.clone();
            (
                ok,
                summary,
                warnings,
                serde_json::json!({
                    "written": true,
                    "names_taken": out.names_taken,
                    "edit": out.edit,
                    "left": out.left,
                    "sync_file_updated": out.sync_file_updated,
                }),
            )
        })
    } else {
        take_list(request_for(&project, &parsed, exe, &mut progress)).map(|listing| match listing {
            NameListing::Db(out) => {
                let ok = !out.error;
                let summary = out.summary.clone();
                let warnings = out.warnings.clone();
                let list = &out.list;
                (
                    ok,
                    summary,
                    warnings,
                    serde_json::json!({
                        "text_hash": list.text_hash,
                        "backup": list.backup,
                        "sure": list.sure,
                        "unsure": list.unsure,
                        "left": list.left,
                        "members": list.members,
                        "callers": list.callers,
                        "first_difference": list.first_difference,
                        "reason": list.reason,
                        "sync_only": list.sync_only,
                    }),
                )
            }
            NameListing::Code(out) => {
                let summary = out.summary.clone();
                let warnings = out.warnings.clone();
                let list = &out.list;
                (
                    !out.error,
                    summary,
                    warnings,
                    serde_json::json!({
                        "hash": list.hash,
                        "backup": list.backup,
                        "names": list.names,
                        "comments": list.comments,
                        "titles": list.titles,
                        "left_names": list.left_names,
                        "left_comments": list.left_comments,
                        "first_difference": list.first_difference,
                    }),
                )
            }
        })
    };
    let (code, answer) = match result {
        Ok((ok, summary, warnings, extra)) => {
            let mut answer = serde_json::json!({
                "action": "name_block",
                "ok": ok,
                "block": parsed.block,
                "summary": summary,
                "warnings": warnings,
            });
            if let Some(map) = answer.as_object_mut()
                && let Some(extra) = extra.as_object()
            {
                for (k, v) in extra {
                    map.insert(k.clone(), v.clone());
                }
            }
            (if ok { 0 } else { 1 }, answer)
        }
        Err(e) => {
            let answer = serde_json::json!({
                "action": "name_block",
                "ok": false,
                "block": parsed.block,
                "error": e,
            });
            (1, answer)
        }
    };
    if parsed.json {
        println!("{answer}");
    } else {
        match serde_json::from_value::<NameLine>(answer.clone()) {
            Ok(line) => {
                let mut text = format!("{}: {}", line.block, line.summary);
                for w in &line.warnings {
                    text.push_str(&format!("; {w}"));
                }
                if let Some(e) = &line.error {
                    text = format!("{}: {e}", line.block);
                }
                println!("{text}");
            }
            Err(_) => println!("{answer}"),
        }
    }
    code
}

#[derive(serde::Deserialize)]
struct NameLine {
    block: String,
    #[serde(default)]
    summary: String,
    #[serde(default)]
    warnings: Vec<String>,
    #[serde(default)]
    error: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn take_args_gives_the_program_folder() {
        let ctx = TakeContext {
            cli: Sclbench {
                exe: PathBuf::from("sclbench.exe"),
            },
            sclb: PathBuf::from("plant.sclb"),
            folder: Some("0000000d".into()),
            root: PathBuf::from("."),
            backup: r"C:\Temp\backup".into(),
            sync_file: None,
            sync_note: None,
            build: None,
            existing_mark: None,
        };
        let args = take_args(&ctx, "DB1", &[]);
        assert!(
            args.windows(2).any(|w| w == ["--folder", "0000000d"]),
            "{args:?}"
        );
        assert!(
            args.iter().any(|a| a == r"C:\Temp\backup:0000000d"),
            "{args:?}"
        );
    }

    #[test]
    fn a_backup_given_without_a_folder_gets_the_blocks_folder() {
        assert_eq!(
            donor_spec(r"C:\Temp\backup", Some("00000001")),
            r"C:\Temp\backup:00000001"
        );
        // Windows drive colon is not a folder.
        assert_eq!(donor_spec(r"C:\Temp\backup", None), r"C:\Temp\backup");
        assert_eq!(
            donor_spec(r"C:\Temp\backup", Some("00000002")),
            r"C:\Temp\backup:00000002"
        );
        // An explicit PATH:FOLDER stays as it is.
        assert_eq!(
            donor_spec(r"C:\Temp\backup:00000003", Some("00000001")),
            r"C:\Temp\backup:00000003"
        );
    }

    #[test]
    fn cli_parsing() {
        let s = |a: &[&str]| a.iter().map(|x| (*x).to_string()).collect::<Vec<_>>();
        let parsed = parse_cli(&s(&[
            "--project",
            r"C:\S7\plant",
            "--block",
            "DB4",
            "--backup",
            r"C:\Temp\b",
            "--take",
            "STAT0",
            "--take",
            "STAT0.STAT1",
            "--expect",
            "abc",
            "--allow-callers",
            "--dry-run",
        ]))
        .unwrap();
        assert_eq!(parsed.project, r"C:\S7\plant");
        assert_eq!(parsed.block, "DB4");
        assert_eq!(parsed.backup.as_deref(), Some(r"C:\Temp\b"));
        assert_eq!(parsed.take, ["STAT0", "STAT0.STAT1"]);
        assert_eq!(parsed.expect.as_deref(), Some("abc"));
        assert!(parsed.allow_callers);
        assert!(parsed.dry_run);
        assert!(parse_cli(&s(&["--project", "p"])).is_err());
        assert!(parse_cli(&s(&["--block", "DB1"])).is_err());
        for flag in ["--export", "--agent", "--model", "--no-model"] {
            let args = if flag == "--no-model" {
                s(&["--project", "p", "--block", "DB1", flag])
            } else {
                s(&["--project", "p", "--block", "DB1", flag, "x"])
            };
            let err = parse_cli(&args).unwrap_err();
            assert!(err.contains("no longer takes"), "{flag}: {err}");
        }
    }

    #[test]
    fn a_project_without_a_linked_sclb_is_refused_before_a_call() {
        let tmp = std::env::temp_dir().join(format!(
            "s7daemon-name-test-{}-{}",
            std::process::id(),
            crate::util::unique()
        ));
        let project = ProjectRef {
            name: "plant".into(),
            path: Some(tmp.join("plant").display().to_string()),
            online: false,
        };
        let mut progress = |_: &str| {};
        let err = name_block(NameRequest {
            project: &project,
            block: "DB4",
            backup: None,
            program: None,
            folder: None,
            dry_run: false,
            sclbench: Ok(PathBuf::from("sclbench")),
            progress: &mut progress,
        })
        .unwrap_err();
        assert!(err.contains("names no .sclb"), "{err}");
        assert!(!tmp.exists());
    }

    #[test]
    fn an_old_mark_without_a_path_is_refused_and_never_guessed() {
        let tmp = std::env::temp_dir().join(format!(
            "s7daemon-name-oldmark-{}-{}",
            std::process::id(),
            crate::util::unique()
        ));
        let project_dir = tmp.join("plant");
        let sync = tmp.join("plant-s7sync");
        std::fs::create_dir_all(&project_dir).unwrap();
        std::fs::create_dir_all(&sync).unwrap();
        std::fs::write(sync.join("s7sync.ini"), "sclb = p.sclb\n").unwrap();
        marks::set(
            &sync,
            "DB4",
            Some(&PositionalMark {
                members: 2,
                backup: None,
                comments: 0,
                titles: 0,
                code: false,
            }),
        )
        .unwrap();
        let project = ProjectRef {
            name: "plant".into(),
            path: Some(project_dir.display().to_string()),
            online: false,
        };
        let mut progress = |_: &str| {};
        let err = name_block(NameRequest {
            project: &project,
            block: "DB4",
            backup: None,
            program: None,
            folder: None,
            dry_run: false,
            sclbench: Ok(PathBuf::from("sclbench")),
            progress: &mut progress,
        })
        .unwrap_err();
        assert!(err.contains("has no backup path"), "{err}");
        assert!(err.contains("older version"), "{err}");
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn a_deleted_backup_folder_is_refused_and_never_guessed() {
        let tmp = std::env::temp_dir().join(format!(
            "s7daemon-name-gone-{}-{}",
            std::process::id(),
            crate::util::unique()
        ));
        let project_dir = tmp.join("plant");
        let sync = tmp.join("plant-s7sync");
        std::fs::create_dir_all(&project_dir).unwrap();
        std::fs::create_dir_all(&sync).unwrap();
        std::fs::write(sync.join("s7sync.ini"), "sclb = p.sclb\n").unwrap();
        let gone = tmp.join("gone-backup");
        marks::set(
            &sync,
            "DB4",
            Some(&PositionalMark {
                members: 2,
                backup: Some(gone.display().to_string()),
                comments: 0,
                titles: 0,
                code: false,
            }),
        )
        .unwrap();
        let project = ProjectRef {
            name: "plant".into(),
            path: Some(project_dir.display().to_string()),
            online: false,
        };
        let mut progress = |_: &str| {};
        let err = name_block(NameRequest {
            project: &project,
            block: "DB4",
            backup: None,
            program: None,
            folder: None,
            dry_run: false,
            sclbench: Ok(PathBuf::from("sclbench")),
            progress: &mut progress,
        })
        .unwrap_err();
        assert!(err.contains("backup before the take is not found"), "{err}");
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn the_sync_file_is_taken_from_the_requests_program_only() {
        let tmp = std::env::temp_dir().join(format!(
            "s7daemon-syncfile-{}-{}",
            std::process::id(),
            crate::util::unique()
        ));
        for (plc, text) in [
            (
                "P1",
                "DATA_BLOCK DB 4\nVERSION : 0.1\nSTRUCT\n a : INT ;\nEND_STRUCT ;\nBEGIN\nEND_DATA_BLOCK\n",
            ),
            (
                "P2",
                "DATA_BLOCK DB 4\nVERSION : 0.1\nSTRUCT\n b : INT ;\nEND_STRUCT ;\nBEGIN\nEND_DATA_BLOCK\n",
            ),
        ] {
            let dir = tmp.join("view").join(plc).join("Sources");
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("db4.scl"), text).unwrap();
        }
        let p2 = sync_file_for(&tmp, "P2", "DB4").expect("P2's file");
        assert!(p2.ends_with("P2/Sources/db4.scl"), "{}", p2.display());
        let p1 = sync_file_for(&tmp, "P1", "DB4").expect("P1's file");
        assert!(p1.ends_with("P1/Sources/db4.scl"), "{}", p1.display());
        let _ = std::fs::remove_dir_all(&tmp);

        let settings = Settings::parse(
            "sclb = p.sclb\nprogram.P1 = S7 Program | CPU 1\nprogram.P2 = S7 Program | CPU 2\n",
        );
        let one = ProgramRef {
            name: "S7 Program".into(),
            parent: "CPU 1".into(),
        };
        let two = ProgramRef {
            name: "S7 Program".into(),
            parent: "CPU 2".into(),
        };
        assert_eq!(
            sync_plc(&settings, Some(&one), Path::new("."), None).as_deref(),
            Some("P1")
        );
        assert_eq!(
            sync_plc(&settings, Some(&two), Path::new("."), None).as_deref(),
            Some("P2")
        );
        let unknown = ProgramRef {
            name: "Other".into(),
            parent: "".into(),
        };
        assert_eq!(
            sync_plc(&settings, Some(&unknown), Path::new("."), None),
            None
        );
        assert_eq!(sync_plc(&settings, None, Path::new("."), None), None);
    }

    #[test]
    fn an_unknown_program_means_no_sync_file_and_a_warning() {
        let tmp = std::env::temp_dir().join(format!(
            "s7daemon-nosyncplc-{}-{}",
            std::process::id(),
            crate::util::unique()
        ));
        let project_dir = tmp.join("plant");
        let sync = tmp.join("plant-s7sync");
        let backup = tmp.join("backup");
        std::fs::create_dir_all(&project_dir).unwrap();
        std::fs::create_dir_all(&sync).unwrap();
        std::fs::create_dir_all(&backup).unwrap();
        std::fs::write(sync.join("s7sync.ini"), "sclb = p.sclb\n").unwrap();
        let project = ProjectRef {
            name: "plant".into(),
            path: Some(project_dir.display().to_string()),
            online: false,
        };
        let mut progress = |_: &str| {};
        let req = NameRequest {
            project: &project,
            block: "DB4",
            backup: Some(&backup.display().to_string()),
            program: None,
            folder: None,
            dry_run: false,
            sclbench: Ok(PathBuf::from("sclbench")),
            progress: &mut progress,
        };
        let ctx = take_context(&req).unwrap();
        assert!(ctx.sync_file.is_none());
        let note = ctx.sync_note.expect("a note why");
        assert!(note.contains("cannot be told"), "{note}");
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn a_code_block_write_needs_the_hash_of_the_list_and_step7() {
        let setup = crate::step7::ComSetup {
            helpers: None,
            helper: crate::config::HelperKind::C,
            manager: None,
        };
        let log = |_: &str| {};
        let s = |args: &[&str]| args.iter().map(|a| (*a).to_string()).collect::<Vec<_>>();
        let no_hash = s(&["--project", "plant", "--block", "FB20", "--expect", ""]);
        assert_eq!(
            cli_main_with(
                &no_hash,
                Ok(PathBuf::from("sclbench")),
                setup.clone(),
                None,
                &log
            ),
            1
        );
        let with_hash = s(&[
            "--project",
            "plant",
            "--block",
            "FB20",
            "--expect",
            "abc123",
        ]);
        assert_eq!(
            cli_main_with(
                &with_hash,
                Ok(PathBuf::from("sclbench")),
                setup.clone(),
                None,
                &log
            ),
            1
        );
        let db = s(&["--project", "plant", "--block", "DB4", "--expect", "abc123"]);
        assert_eq!(
            cli_main_with(&db, Ok(PathBuf::from("sclbench")), setup, None, &log),
            1
        );
    }
}
