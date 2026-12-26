//! sclbench.exe run hidden from the tray: what a write of a build (`write_build`) and the edits
//! of a linked `.sclb` (`sclb`) both run, apart from either so neither depends on the other;
//! and the run's one look at the time stamps it left (`stamps_report`).

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use super::{ProjectRef, Report, SyncDir, is_symbols_key, split_key};
use crate::desktop::online_diff::{
    Block, BlockTexts, Cpu, DiffState, Field, Offline, Report as OnlineReport, RestoreHints,
    SourceInfo, State, UploadCompared, Verdict, from_sclbench,
};
use crate::desktop::selection::ProgramRef;
use crate::step7::ComSetup;
use serde::Deserialize;

/// sclbench.exe run hidden, its output read whole.
pub struct Sclbench {
    pub exe: PathBuf,
}

pub struct Ran {
    pub code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
}

impl Sclbench {
    pub fn run(&self, args: &[&str]) -> Result<Ran, String> {
        let mut cmd = Command::new(&self.exe);
        cmd.args(args).stdin(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt as _;
            cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW: no console flashes from the tray
        }
        let out = cmd
            .output()
            .map_err(|e| format!("{}: {e}", self.exe.display()))?;
        Ok(Ran {
            code: out.status.code(),
            stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
        })
    }
}

/// The last line sclbench wrote to stderr: its error.
pub fn why(ran: &Ran, what: &str) -> String {
    let line = ran
        .stderr
        .lines()
        .rev()
        .find(|l| !l.trim().is_empty())
        .unwrap_or("no message");
    match ran.code {
        Some(code) => format!("sclbench {what} ended with {code}: {line}"),
        None => format!("sclbench {what} was stopped: {line}"),
    }
}

/// The folder all the `.sclb`s' originals are laid out in, beside the runs' folders of `work`.
pub fn originals_root(work: &Path) -> PathBuf {
    work.parent().unwrap_or(work).join("originals")
}

/// The `.sclb`'s own kept original laid out into `dir` (`project restore`), the folder of a
/// write or of 1 Disk -> STEP 7 putting blocks back: with `reuse`, one that is a project already
/// is the answer (the kept original does not change). `Err`: why there is none, as the middle of
/// "no original project here, and ...".
pub fn lay_out_original_of(
    restore: &mut dyn FnMut(&Path, &Path) -> Result<(), String>,
    sclb: &Path,
    dir: &Path,
    reuse: bool,
) -> Result<PathBuf, String> {
    if reuse && is_project(dir) {
        return Ok(dir.to_path_buf());
    }
    match lay_out_original(dir).and_then(|()| restore(sclb, dir)) {
        Ok(()) if is_project(dir) => Ok(dir.to_path_buf()),
        Ok(()) => Err(format!(
            "{} holds none after project restore",
            dir.display()
        )),
        Err(why) => Err(format!("the project file's could not be laid out ({why})")),
    }
}

/// The folder emptied for `project restore` (it writes into a new folder only), its parent made.
fn lay_out_original(dir: &Path) -> Result<(), String> {
    match std::fs::remove_dir_all(dir) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            return Err(format!("{}: {e}", dir.display()));
        }
        _ => {}
    }
    let parent = dir.parent().unwrap_or(dir);
    std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))
}

pub fn is_project(dir: &Path) -> bool {
    std::fs::read_dir(dir).is_ok_and(|entries| {
        entries.flatten().any(|e| {
            e.path()
                .extension()
                .is_some_and(|x| x.eq_ignore_ascii_case("s7p"))
        })
    })
}

/// At the end of a run that wrote a block or source into a program: `project stamps --json`
/// of each such program, its line appended to the run's summary. sclbench absent, the command
/// failing or its answer unreadable: a line in the daemon's log only. A run that wrote
/// nothing asks nothing, and neither does a write of a build (its `verify` counts stamps).
pub fn stamps_report(sync: &SyncDir, project: &ProjectRef, r: &mut Report) {
    let plcs = written_programs(r);
    if plcs.is_empty() || project.path.is_none() {
        return;
    }
    let dir = Path::new(project.path.as_deref().unwrap_or_default());
    let multi = plcs.len() > 1;
    for plc in &plcs {
        match stamps_of(sync, plc, dir) {
            Ok(answer) => {
                if answer.conflicts > 0 {
                    daemon_log(&answer.full_line());
                }
                add_tail(&mut r.summary, multi, plc, &answer.line)
            }
            Err(err) => daemon_log(&format!("time stamps: no line, {err} ({plc})")),
        }
    }
}

/// One `project stamps --json` answer: its line for the report and the blocks to open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct StampsDetail {
    pub(crate) conflicts: usize,
    pub(crate) open: Vec<String>,
    /// `(user, used)` of every conflict when the answer names both on each; `None` when it
    /// does not, so a caller cannot tell which conflicts a write caused.
    pub(crate) pairs: Option<Vec<(String, String)>>,
    pub(crate) line: String,
}

impl StampsDetail {
    /// The line with every block to open: for the daemon log (`line` keeps only the first five
    /// and `and N more` for the result line and the notification).
    pub(crate) fn full_line(&self) -> String {
        format!(
            "time stamps: {} conflicts, open and save: {}",
            self.conflicts,
            self.open.join(", ")
        )
    }
}

/// `sclbench project stamps` of the program `plc` into the project folder `dir`: with its
/// folder id when the project's files name one for it, else none (and `project stamps` answers
/// for the one folder a project has, or fails if it has several).
pub(crate) fn stamps_of(sync: &SyncDir, plc: &str, dir: &Path) -> Result<StampsDetail, String> {
    let exe = sync
        .sclbench
        .clone()
        .ok_or_else(|| "sclbench.exe not found".to_string())?;
    let programs = sync.settings().programs;
    let args: Vec<String> =
        stamps_args(dir, crate::s7p_read::program_folder(dir, programs.get(plc)));
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let ran = Sclbench { exe }.run(&args)?;
    stamps_detail(&ran)
}

/// `project stamps <dir> [--folder FOLDER] --json`, the folder id as the cli spells ids.
pub(crate) fn stamps_args(dir: &Path, folder: Option<String>) -> Vec<String> {
    let mut args = vec!["project".to_string(), "stamps".to_string()];
    args.push(dir.display().to_string());
    if let Some(folder) = folder {
        args.extend(["--folder".to_string(), folder]);
    }
    args.push("--json".to_string());
    args
}

/// The run's line from `project stamps`' answer, the `Stamps` JSON of
/// `cli/src/project/stamps`: none, else the conflicts found and the blocks to open. Exit code
/// 1 says conflicts (the JSON is there all the same); anything else, an answer that is no
/// object or without its `conflicts` list is an error carrying sclbench's own last line.
#[cfg(test)]
fn stamps_line(ran: &Ran) -> Result<String, String> {
    stamps_detail(ran).map(|d| d.line)
}

/// The answer's conflicts and blocks to open, and the report line.
pub(crate) fn stamps_detail(ran: &Ran) -> Result<StampsDetail, String> {
    match ran.code {
        Some(0 | 1) => {}
        _ => return Err(why(ran, "project stamps")),
    }
    let answer = match serde_json::from_str::<serde_json::Value>(ran.stdout.trim()) {
        Ok(answer @ serde_json::Value::Object(_)) => answer,
        _ => return Err(why(ran, "project stamps")),
    };
    let Some(conflicts) = answer
        .get("conflicts")
        .and_then(serde_json::Value::as_array)
    else {
        return Err("sclbench project stamps: its answer has no conflicts list".into());
    };
    if conflicts.is_empty() {
        return Ok(StampsDetail {
            conflicts: 0,
            open: Vec::new(),
            pairs: Some(Vec::new()),
            line: "time stamps: no conflict".into(),
        });
    }
    let open: Vec<String> = answer
        .get("open")
        .and_then(serde_json::Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(serde_json::Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_else(|| {
            users_of(conflicts)
                .into_iter()
                .map(str::to_string)
                .collect()
        });
    let line = if open.len() > 5 {
        format!(
            "time stamps: {} conflicts, open and save: {}, and {} more",
            conflicts.len(),
            open.iter().take(5).cloned().collect::<Vec<_>>().join(", "),
            open.len() - 5
        )
    } else {
        format!(
            "time stamps: {} conflicts, open and save: {}",
            conflicts.len(),
            open.join(", ")
        )
    };
    let pairs = conflicts
        .iter()
        .map(|c| {
            let user = c.get("user")?.as_str()?;
            let used = c.get("used")?.as_str()?;
            Some((user.to_string(), used.to_string()))
        })
        .collect::<Option<Vec<_>>>();
    Ok(StampsDetail {
        conflicts: conflicts.len(),
        open,
        pairs,
        line,
    })
}

/// The users of the conflicts, each once, for an answer that carries no `open` list.
fn users_of(conflicts: &[serde_json::Value]) -> Vec<&str> {
    let mut seen: Vec<&str> = Vec::new();
    for c in conflicts {
        if let Some(user) = c.get("user").and_then(serde_json::Value::as_str)
            && !seen.contains(&user)
        {
            seen.push(user);
        }
    }
    seen
}

/// The programs the run's report says a block or source arrived at, first written first: the
/// `verified` and `normalized` items went through a compile; `agreed` STEP 7 had already, a
/// `refused`/`conflict`/`not-written` item wrote nothing, and a symbol table stamps nothing.
fn written_programs(r: &Report) -> Vec<String> {
    let mut plcs: Vec<String> = Vec::new();
    for item in &r.items {
        if matches!(item.outcome, "verified" | "normalized") && !is_symbols_key(&item.key) {
            let plc = split_key(&item.key).0.to_string();
            if !plcs.iter().any(|p| p.eq_ignore_ascii_case(&plc)) {
                plcs.push(plc);
            }
        }
    }
    plcs
}

/// The summary's tail: `time stamps: ...` when the run wrote one program, `time stamps <plc>:
/// ...` when it wrote several (the plcs of the report's items, as the problems name them).
fn add_tail(summary: &mut String, multi: bool, plc: &str, line: &str) {
    match multi {
        true => {
            let tail = line.strip_prefix("time stamps: ").unwrap_or(line);
            summary.push_str(&format!("; time stamps {plc}: {tail}"));
        }
        false => summary.push_str(&format!("; {line}")),
    }
}

/// A line in the daemon's log. The tray's `log` is Windows-only (`GetLocalTime`); ops run
/// platform-free, so they stamp their own line into the same file,
/// `%LOCALAPPDATA%\s7daemon\daemon.log` (`std::env::temp_dir` where the variable is unset).
pub(crate) fn daemon_log(line: &str) {
    let mut dir = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    dir.push("s7daemon");
    let _ = std::fs::create_dir_all(&dir);
    let _ = crate::util::append_log(
        &dir.join("daemon.log"),
        &format!("{} {line}", crate::util::stamp()),
    );
}

/// Runs the background comparison for `project`. A COM or connection failure is
/// [`State::NoConnection`]; a missing sclbench or an unreadable answer is [`State::Failed`].
pub fn online_compare(
    project: &ProjectRef,
    program: Option<&ProgramRef>,
    upload: Option<&str>,
    setup: ComSetup,
    sclbench: Result<std::path::PathBuf, String>,
) -> State {
    online_compare_with(project, program, upload, setup, sclbench, &[])
}

/// The comparison rows of `blocks` from the same evidence as the full online comparison:
/// the listing and STEP 7's compare for `blocks` only, then `online compare --only BLOCKS`.
/// `Err` is why it could not be read; the caller then repeats the full comparison.
#[allow(clippy::too_many_arguments)]
pub fn online_check_blocks(
    project: &ProjectRef,
    program: Option<&ProgramRef>,
    upload: Option<&str>,
    setup: ComSetup,
    sclbench: Result<std::path::PathBuf, String>,
    blocks: &[String],
) -> Result<Vec<Block>, String> {
    single_rows(
        online_compare_with(project, program, upload, setup, sclbench, blocks),
        blocks,
    )
}

#[allow(clippy::too_many_arguments)]
fn online_compare_with(
    project: &ProjectRef,
    program: Option<&ProgramRef>,
    upload: Option<&str>,
    setup: ComSetup,
    sclbench: Result<std::path::PathBuf, String>,
    only: &[String],
) -> State {
    let Some(dir) = project.path.as_deref() else {
        return State::Failed("the project title names no folder".into());
    };
    crate::progress::phase(crate::progress::Phase::Named("online-list"));
    let mut com = crate::step7::session::connect(setup, project.clone());
    let list = match com.online_list(program, false, only) {
        Ok(list) => list,
        Err(why) => return State::NoConnection(why),
    };
    let listed = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    let text = crate::step7::online::format_listing(&list, &listed);
    let tsv = std::env::temp_dir()
        .join("s7daemon-online")
        .join(format!("{}.tsv", crate::util::unique()));
    if let Some(parent) = tsv.parent()
        && let Err(e) = std::fs::create_dir_all(parent)
    {
        return State::Failed(format!("{}: {e}", parent.display()));
    }
    if let Err(e) = std::fs::write(&tsv, text) {
        return State::Failed(format!("{}: {e}", tsv.display()));
    }
    let folder =
        crate::s7p_read::compared_folder(std::path::Path::new(dir), program, &list.program);
    let result = (|| {
        let exe = match sclbench {
            Ok(exe) => exe,
            Err(why) => return State::Failed(why),
        };
        let args = compare_args(dir, &tsv, folder.as_deref(), upload, only);
        let refs: Vec<&str> = args.iter().map(String::as_str).collect();
        crate::progress::phase(crate::progress::Phase::Named("online-compare"));
        let ran = match (Sclbench { exe }).run(&refs) {
            Ok(ran) => ran,
            Err(why) => return State::Failed(why),
        };
        from_sclbench(ran.code, &ran.stdout, &ran.stderr)
    })();
    let _ = std::fs::remove_file(&tsv);
    result
}

fn single_rows(state: State, blocks: &[String]) -> Result<Vec<Block>, String> {
    match state {
        State::Connected(report) => {
            let mut rows = Vec::with_capacity(blocks.len());
            for block in blocks {
                let row = report
                    .blocks
                    .iter()
                    .find(|b| b.block.eq_ignore_ascii_case(block))
                    .cloned()
                    .ok_or_else(|| format!("{block}: no row in the single-block comparison"))?;
                rows.push(row);
            }
            Ok(rows)
        }
        State::Failed(why) | State::NoConnection(why) => Err(why),
        State::Loading => Err("the comparison did not finish".into()),
    }
}

/// What the upload comparison's report records beside the blocks: both folders and the
/// programs they were read from.
pub struct UploadReportInfo<'a> {
    pub project: &'a ProjectRef,
    pub project_program: &'a ProgramRef,
    pub upload: &'a Path,
    pub upload_program: &'a ProgramRef,
}

/// One block of `sclbench verify --reconcile --json`.
#[derive(Deserialize)]
struct ReconcileBlock {
    block: String,
    class: String,
    #[serde(default)]
    possibly_renumbered: Option<String>,
    #[serde(default)]
    offline_date: Option<String>,
    #[serde(default)]
    upload_date: Option<String>,
    #[serde(default)]
    offline_size: Option<u32>,
    #[serde(default)]
    upload_size: Option<u32>,
    #[serde(default)]
    differs: Vec<String>,
    #[serde(default)]
    notes: Vec<String>,
}

#[derive(Deserialize)]
struct ReconcileAnswer {
    #[serde(default)]
    error: Option<String>,
    #[serde(default)]
    upload_empty: bool,
    #[serde(default)]
    offline_folder: String,
    #[serde(default)]
    upload_folder: String,
    blocks: Vec<ReconcileBlock>,
    #[serde(default)]
    summary: std::collections::BTreeMap<String, usize>,
}

/// `sclbench verify OFFLINE UPLOAD --reconcile --json`, read into the comparison window's
/// report: `code_equal`/`db_equal` equal, `code_differs`/`interface_equal`/`db_layout_differs` differ with the
/// fields reconcile names, `db_values_only` the DB values group, one-sided rows only upload
/// or only offline, and UDTs only offline counted apart (never a row).
pub fn reconcile_report(json: &str, info: &UploadReportInfo<'_>) -> Result<OnlineReport, String> {
    let answer: ReconcileAnswer = serde_json::from_str(json.trim())
        .map_err(|e| format!("verify --reconcile: its JSON: {e}"))?;
    if answer.upload_empty {
        return Err(answer
            .error
            .unwrap_or_else(|| "the upload folder has no blocks".into()));
    }
    if let Some(why) = answer.error {
        return Err(why);
    }
    let mut blocks = Vec::new();
    let mut udt_only_offline = 0;
    for e in &answer.blocks {
        if e.class == "udt_only_offline" {
            udt_only_offline += 1;
            continue;
        }
        let verdict = match e.class.as_str() {
            "code_equal" | "db_equal" => Verdict::Equal,
            "code_differs"
            | "interface_equal"
            | "interface_equal_code_differs"
            | "db_layout_differs" => Verdict::Differs,
            "db_values_only" => Verdict::Values,
            "only_offline" => Verdict::OnlyOffline,
            "only_upload" => Verdict::OnlyCpu,
            other => return Err(format!("{}: unknown reconcile class {other}", e.block)),
        };
        let mut fields = Vec::new();
        for name in &e.differs {
            let field = Field::from_reconcile(name)
                .ok_or_else(|| format!("{}: unknown reconcile field {name}", e.block))?;
            if !fields.contains(&field) {
                fields.push(field);
            }
        }
        let mut notes = e.notes.clone();
        if let Some(other) = &e.possibly_renumbered {
            notes.push(format!("possibly renumbered: {other}"));
        }
        let on_upload = verdict != Verdict::OnlyOffline;
        let on_offline = verdict != Verdict::OnlyCpu;
        blocks.push(Block {
            block: e.block.clone(),
            verdict,
            fields,
            cpu: on_upload.then(|| Cpu {
                modified: e.upload_date.clone(),
                size: e.upload_size,
                language: None,
            }),
            offline: on_offline.then(|| Offline {
                modified: e.offline_date.clone(),
                size: e.offline_size,
            }),
            step7: String::new(),
            notes,
            restore: RestoreHints::default(),
            source: SourceInfo::default(),
            positional: None,
        });
    }
    let upload_dates: Vec<&str> = answer
        .blocks
        .iter()
        .filter_map(|b| b.upload_date.as_deref())
        .collect();
    let name = crate::util::folder_name(info.upload);
    let folder = answer.upload_folder;
    let project_path = info.project.path.clone().unwrap_or_default();
    let compared = UploadCompared {
        name,
        path: info.upload.display().to_string(),
        folder,
        project_path,
        project_program: info.project_program.name.clone(),
        project_parent: info.project_program.parent.clone(),
        program: info.upload_program.name.clone(),
        parent: info.upload_program.parent.clone(),
        oldest: upload_dates.iter().min().map(|s| (*s).to_string()),
        newest: upload_dates.iter().max().map(|s| (*s).to_string()),
        udt_only_offline,
    };
    let _ = answer.offline_folder;
    Ok(OnlineReport {
        listed: None,
        cpu_project: info.project.path.clone(),
        program: Some(info.project_program.name.clone()),
        module_state: None,
        counts: answer.summary,
        stale_offline_columns: Vec::new(),
        upload: None,
        upload_compared: Some(Box::new(compared)),
        blocks,
    })
}

/// The state after `sclbench verify --reconcile --json` ran: exit 0 or 1 with a readable
/// answer is a comparison; anything else is a failure with sclbench's last line.
pub fn from_reconcile(
    code: Option<i32>,
    stdout: &str,
    stderr: &str,
    info: &UploadReportInfo<'_>,
) -> State {
    let line = stderr.lines().rev().find(|l| !l.trim().is_empty());
    match code {
        Some(0 | 1) => match reconcile_report(stdout, info) {
            Ok(report) => State::Connected(report),
            Err(e) => State::Failed(match (code, line) {
                (Some(code), Some(line)) => {
                    format!("sclbench verify --reconcile ended with {code}: {line}")
                }
                (_, Some(line)) => format!("{e} ({line})"),
                (_, None) => e,
            }),
        },
        other => {
            let line = line.unwrap_or("no message");
            let ended = match other {
                Some(code) => format!("ended with {code}"),
                None => "was stopped".into(),
            };
            State::Failed(format!("sclbench verify --reconcile {ended}: {line}"))
        }
    }
}

/// Runs `sclbench verify OFFLINE UPLOAD --reconcile --json` for the upload comparison and
/// reads its answer into the window model. No COM and no CPU: both sides are project folders.
pub fn upload_compare(
    info: &UploadReportInfo<'_>,
    upload_folder: Option<&str>,
    sclbench: Result<PathBuf, String>,
) -> State {
    upload_compare_with(info, upload_folder, sclbench, &[])
}

/// The rows of `blocks` from the same evidence as the full upload comparison:
/// `verify --reconcile --json --only BLOCKS`.
pub fn upload_check_blocks(
    info: &UploadReportInfo<'_>,
    upload_folder: Option<&str>,
    sclbench: Result<PathBuf, String>,
    blocks: &[String],
) -> Result<Vec<Block>, String> {
    single_rows(
        upload_compare_with(info, upload_folder, sclbench, blocks),
        blocks,
    )
}

fn upload_compare_with(
    info: &UploadReportInfo<'_>,
    upload_folder: Option<&str>,
    sclbench: Result<PathBuf, String>,
    only: &[String],
) -> State {
    let Some(dir) = info.project.path.as_deref() else {
        return State::Failed("the project title names no folder".into());
    };
    let exe = match sclbench {
        Ok(exe) => exe,
        Err(why) => return State::Failed(why),
    };
    let project_dir = Path::new(dir);
    let project_folder = crate::s7p_read::program_folder(project_dir, Some(info.project_program));
    let upload_folder = upload_folder
        .map(str::to_string)
        .or_else(|| crate::s7p_read::program_folder(info.upload, Some(info.upload_program)));
    let mut args = vec![
        "verify".to_string(),
        dir.to_string(),
        info.upload.display().to_string(),
        "--reconcile".to_string(),
        "--json".to_string(),
    ];
    if let Some(folder) = project_folder {
        args.extend(["--folder".to_string(), folder]);
    }
    if let Some(folder) = upload_folder {
        args.extend(["--new-folder".to_string(), folder]);
    }
    if !only.is_empty() {
        args.extend(["--only".to_string(), only.join(",")]);
    }
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    crate::progress::phase(crate::progress::Phase::Named("upload-compare"));
    let ran = match (Sclbench { exe }).run(&refs) {
        Ok(ran) => ran,
        Err(why) => return State::Failed(why),
    };
    from_reconcile(ran.code, &ran.stdout, &ran.stderr, info)
}

/// What the online-diff window asks of one block difference.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DiffOptions {
    /// False for a block only in the CPU: the project's side stays empty.
    pub offline: bool,
    /// Render labels neutrally when one side has generated labels.
    pub ignore_label_names: bool,
}

/// The two folders of an upload comparison's block difference, and their programs.
pub struct UploadDiffInfo<'a> {
    pub project: &'a ProjectRef,
    pub project_program: &'a ProgramRef,
    pub upload: &'a Path,
    pub upload_program: &'a ProgramRef,
    /// The upload program's Blocks folder id, when known.
    pub folder: Option<&'a str>,
}

/// Shows one block's difference between the project and the upload folder: both sides decode
/// from their files with `sclbench project diff-text` (no scratch copy, no CPU). The upload
/// side borrows the project folder's declaration names; `ignore_label_names` renders labels
/// neutrally only when one side has generated labels. A decode error becomes
/// [`DiffState::Failed`] text.
pub fn upload_block_diff(
    info: &UploadDiffInfo<'_>,
    block: &str,
    options: DiffOptions,
    sclbench: Result<PathBuf, String>,
) -> DiffState {
    let Some(dir) = info.project.path.as_deref() else {
        return DiffState::Failed("the project title names no folder".into());
    };
    let project_dir = Path::new(dir);
    let exe = match sclbench {
        Ok(exe) => exe,
        Err(why) => return DiffState::Failed(why),
    };
    crate::progress::phase(crate::progress::Phase::Named("upload-decode"));
    crate::progress::item(block);
    let project_folder = crate::s7p_read::program_folder(project_dir, Some(info.project_program));
    let upload_folder = info
        .folder
        .map(str::to_string)
        .or_else(|| crate::s7p_read::program_folder(info.upload, Some(info.upload_program)));
    diff_two_sides(
        &exe,
        project_dir,
        project_folder.as_deref(),
        info.upload,
        upload_folder.as_deref(),
        block,
        options,
    )
}

/// Shows one block's difference: copies the project to the marked scratch copy `scratch`,
/// uploads `block` from the CPU into that copy (the CPU is only read), then decodes the project's
/// side and the CPU's side with `sclbench project diff-text` (the mc7 decoder: STL for code
/// blocks, a DB's declaration and actual values). The CPU side borrows the offline folder's
/// declaration names; `ignore_label_names` renders labels neutrally only when one side has
/// generated labels. A copy, upload or decode error becomes [`DiffState::Failed`] text.
pub fn online_block_diff(
    project: &ProjectRef,
    program: Option<&ProgramRef>,
    block: &str,
    options: DiffOptions,
    scratch: &Path,
    setup: ComSetup,
    sclbench: Result<PathBuf, String>,
) -> DiffState {
    let Some(dir) = project.path.as_deref() else {
        return DiffState::Failed("the project title names no folder".into());
    };
    let project_dir = Path::new(dir);
    let exe = match sclbench {
        Ok(exe) => exe,
        Err(why) => return DiffState::Failed(why),
    };
    crate::progress::phase(crate::progress::Phase::Named("online-scratch"));
    if let Err(why) = crate::step7::online::prepare_scratch(project_dir, scratch) {
        return DiffState::Failed(why);
    }
    let setup = ComSetup {
        helper: crate::config::HelperKind::Rust,
        ..setup
    };
    if setup.session_helper().is_none() {
        return DiffState::Failed(format!(
            "showing a block difference needs the session helper {}",
            s7com::protocol::HELPER_EXE
        ));
    }
    let mut com = crate::step7::session::connect(setup, project.clone());
    crate::progress::phase(crate::progress::Phase::Named("online-upload"));
    crate::progress::item(block);
    let blocks = [block.to_ascii_uppercase()];
    let uploaded = match com.online_upload(program, &blocks, scratch) {
        Ok(uploaded) => uploaded,
        Err(why) => return DiffState::Failed(why),
    };
    match uploaded
        .blocks
        .iter()
        .find(|o| o.name.eq_ignore_ascii_case(block))
    {
        None => {
            return DiffState::Failed(format!("online-upload gave no answer for {block}"));
        }
        Some(outcome) => {
            if let s7com::protocol::Done::Error(why) = &outcome.done {
                return DiffState::Failed(format!("upload {block}: {why}"));
            }
        }
    }
    crate::step7::online::mark_uploaded(scratch, block);
    crate::progress::phase(crate::progress::Phase::Named("online-decode"));
    crate::progress::item(block);
    let project_folder = crate::s7p_read::program_folder(project_dir, program);
    let scratch_folder = crate::s7p_read::program_folder(scratch, program);
    diff_two_sides(
        &exe,
        project_dir,
        project_folder.as_deref(),
        scratch,
        scratch_folder.as_deref(),
        block,
        options,
    )
}

/// The `--names-from` spec of the offline project's folder.
fn names_from_spec(project: &Path, folder: Option<&str>) -> String {
    match folder {
        Some(folder) => format!("{}:{folder}", project.display()),
        None => project.display().to_string(),
    }
}

/// Whether the label-name toggle applies: both sides render neutral labels only when one side
/// has generated labels (`Mnnn`); with stored names on both sides the names stay.
fn should_neutralize_labels(
    ignore_label_names: bool,
    project: Option<&DiffTextAnswer>,
    cpu: &DiffTextAnswer,
) -> bool {
    ignore_label_names
        && (cpu.generated_labels || project.is_some_and(|answer| answer.generated_labels))
}

/// The answer of `sclbench project diff-text --json`.
#[derive(Debug, Deserialize)]
struct DiffTextAnswer {
    kind: String,
    text: String,
    #[serde(default)]
    initial_values: Option<bool>,
    #[serde(default)]
    names_from: Option<bool>,
    #[serde(default)]
    generated_labels: bool,
}

/// A DB is compared without initial values when either side lacks them (the CPU's uploaded DB
/// has no stored declaration text); code blocks have none to miss.
fn diff_initial_values_missing(project: Option<&DiffTextAnswer>, cpu: &DiffTextAnswer) -> bool {
    let is_db = cpu.kind == "db" || project.is_some_and(|answer| answer.kind == "db");
    let both = project
        .is_some_and(|answer| answer.kind == "db" && answer.initial_values == Some(true))
        && cpu.kind == "db"
        && cpu.initial_values == Some(true);
    is_db && !both
}

/// Decodes one block of a project folder for the difference view through
/// `sclbench project diff-text --json`.
#[allow(clippy::too_many_arguments)]
fn decode_diff_block(
    exe: &Path,
    project: &Path,
    folder: Option<&str>,
    block: &str,
    without_initial_values: bool,
    names_from: Option<&str>,
    ignore_label_names: bool,
) -> Result<DiffTextAnswer, String> {
    let args = diff_args(
        project,
        block,
        folder,
        without_initial_values,
        names_from,
        ignore_label_names,
    );
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    let ran = Sclbench {
        exe: exe.to_path_buf(),
    }
    .run(&refs)?;
    if ran.code != Some(0) {
        return Err(why(&ran, "project diff-text"));
    }
    serde_json::from_str(ran.stdout.trim())
        .map_err(|e| format!("sclbench project diff-text: its JSON: {e}"))
}

/// Decodes both sides of a difference and builds the texts the panel shows. `project_folder`
/// and `right_folder` are the block folder ids in each project; the right side takes its
/// declaration names from the project when the project has a side (`options.offline`).
#[allow(clippy::too_many_arguments)]
fn diff_two_sides(
    exe: &Path,
    project_dir: &Path,
    project_folder: Option<&str>,
    right_dir: &Path,
    right_folder: Option<&str>,
    block: &str,
    options: DiffOptions,
) -> DiffState {
    let names_from = options
        .offline
        .then(|| names_from_spec(project_dir, project_folder));
    let project_side = if options.offline {
        match decode_diff_block(exe, project_dir, project_folder, block, false, None, false) {
            Ok(answer) => Some(answer),
            Err(why) => return DiffState::Failed(why),
        }
    } else {
        None
    };
    let right_side = match decode_diff_block(
        exe,
        right_dir,
        right_folder,
        block,
        false,
        names_from.as_deref(),
        false,
    ) {
        Ok(answer) => answer,
        Err(why) => return DiffState::Failed(why),
    };
    let neutralize = should_neutralize_labels(
        options.ignore_label_names,
        project_side.as_ref(),
        &right_side,
    );
    let (project_side, right_side) = if neutralize {
        let project = if options.offline {
            match decode_diff_block(exe, project_dir, project_folder, block, false, None, true) {
                Ok(answer) => Some(answer),
                Err(why) => return DiffState::Failed(why),
            }
        } else {
            None
        };
        let right = match decode_diff_block(
            exe,
            right_dir,
            right_folder,
            block,
            false,
            names_from.as_deref(),
            true,
        ) {
            Ok(answer) => answer,
            Err(why) => return DiffState::Failed(why),
        };
        (project, right)
    } else {
        (project_side, right_side)
    };
    let names_from_offline = right_side.names_from == Some(true);
    let names_interface_differs = names_from.is_some() && right_side.names_from == Some(false);
    let initial_values_missing = diff_initial_values_missing(project_side.as_ref(), &right_side);
    let (project_text, right_text) = if initial_values_missing {
        let project = if options.offline {
            match decode_diff_block(
                exe,
                project_dir,
                project_folder,
                block,
                true,
                None,
                neutralize,
            ) {
                Ok(answer) => answer.text,
                Err(why) => return DiffState::Failed(why),
            }
        } else {
            String::new()
        };
        let right = match decode_diff_block(
            exe,
            right_dir,
            right_folder,
            block,
            true,
            names_from.as_deref(),
            neutralize,
        ) {
            Ok(answer) => answer.text,
            Err(why) => return DiffState::Failed(why),
        };
        (project, right)
    } else {
        (
            project_side.map_or_else(String::new, |answer| answer.text),
            right_side.text,
        )
    };
    DiffState::Ready(BlockTexts {
        project: project_text,
        cpu: right_text,
        initial_values_missing,
        names_from_offline,
        names_interface_differs,
    })
}

/// `sclbench project diff-text --json`'s arguments: the project folder, the block, the
/// optional folder id and whether a DB's initial values are left out.
fn diff_args(
    project: &Path,
    block: &str,
    folder: Option<&str>,
    without_initial_values: bool,
    names_from: Option<&str>,
    ignore_label_names: bool,
) -> Vec<String> {
    let mut args = vec![
        "project".to_string(),
        "diff-text".to_string(),
        project.display().to_string(),
        block.to_string(),
    ];
    if let Some(folder) = folder {
        args.extend(["--folder".to_string(), folder.to_string()]);
    }
    if without_initial_values {
        args.push("--without-initial-values".to_string());
    }
    if let Some(spec) = names_from {
        args.extend(["--names-from".to_string(), spec.to_string()]);
    }
    if ignore_label_names {
        args.push("--ignore-label-names".to_string());
    }
    args.push("--json".to_string());
    args
}

/// `sclbench online compare --json`'s arguments: the offline project, the temporary TSV and,
/// when the project files name it, the program's folder id.
fn compare_args(
    project: &str,
    tsv: &std::path::Path,
    folder: Option<&str>,
    upload: Option<&str>,
    only: &[String],
) -> Vec<String> {
    let mut args = vec![
        "online".to_string(),
        "compare".to_string(),
        project.to_string(),
        "--from".to_string(),
        tsv.display().to_string(),
        "--json".to_string(),
    ];
    if let Some(folder) = folder {
        args.extend(["--folder".to_string(), folder.to_string()]);
    }
    if let Some(upload) = upload {
        args.extend(["--upload".to_string(), upload.to_string()]);
    }
    if !only.is_empty() {
        args.extend(["--only".to_string(), only.join(",")]);
    }
    args
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ran(code: Option<i32>, stdout: &str) -> Ran {
        Ran {
            code,
            stdout: stdout.to_string(),
            stderr: String::new(),
        }
    }

    #[test]
    fn the_answer_becomes_the_line() {
        let none =
            r#"{"conflicts":[],"checked":4,"system":2,"missing":[],"unstamped":0,"open":[]}"#;
        assert_eq!(
            stamps_line(&ran(Some(0), none)).unwrap(),
            "time stamps: no conflict"
        );
        let three = r#"{"conflicts":[{"user":"FC240"},{"user":"FB12"},{"user":"DB233"}],"open":["FC240","FB12","DB233"]}"#;
        assert_eq!(
            stamps_line(&ran(Some(1), three)).unwrap(),
            "time stamps: 3 conflicts, open and save: FC240, FB12, DB233"
        );
        // the users, each once, when the answer carries no `open` list
        let openless =
            r#"{"conflicts":[{"user":"FC240"},{"user":"FC240"},{"user":"FB12"}],"checked":2}"#;
        assert_eq!(
            stamps_line(&ran(Some(1), openless)).unwrap(),
            "time stamps: 3 conflicts, open and save: FC240, FB12"
        );
        // exit code 1 with sclbench's reasons only: the project's files cannot be read
        assert!(stamps_line(&ran(Some(1), "")).is_err());
        // no JSON of another shape: the counts, the block's record as a value
        assert!(stamps_line(&ran(Some(0), "{\"files\":3}")).is_err());
        assert!(stamps_line(&ran(Some(0), "no JSON")).is_err());
        // other exit codes, a run stopped
        assert!(stamps_line(&ran(Some(2), none)).is_err());
        assert!(stamps_line(&ran(None, none)).is_err());
    }

    fn report_with(items: &[(&str, &'static str)]) -> Report {
        let mut r = Report::new(
            "import",
            &ProjectRef {
                name: "plant".into(),
                path: Some(r"C:\S7\plant".into()),
                online: false,
            },
            &SyncDir::new(Path::new("/t"), "git"),
        );
        for (k, outcome) in items {
            r.item(k, outcome, "");
        }
        r
    }

    #[test]
    fn the_written_programs_of_a_report() {
        let r = report_with(&[
            ("S7_Program/FC1", "verified"),
            ("S7_Program/DB2", "normalized"),
            ("S7_Program/Symbols", "written"),
            ("S7_Program/FC3", "agreed"),
            ("S7_Program/FC4", "not-written"),
            ("S7_Program/FC5", "refused"),
            ("Second/FC1", "verified"),
        ]);
        assert_eq!(written_programs(&r), vec!["S7_Program", "Second"]);
        // a run that wrote only a symbol table stamps nothing
        let r = report_with(&[("S7_Program/Symbols", "written")]);
        assert!(written_programs(&r).is_empty());
        assert!(written_programs(&report_with(&[])).is_empty());
    }

    #[test]
    fn a_long_conflict_list_keeps_the_first_five_in_the_line_and_all_in_the_full_line() {
        let open: Vec<String> = (0..8).map(|n| format!("FB{}", 100 + n)).collect();
        let conflicts: Vec<serde_json::Value> = open
            .iter()
            .map(|b| serde_json::json!({"open": b}))
            .collect();
        let json = serde_json::json!({"conflicts": conflicts, "open": open}).to_string();
        let d = stamps_detail(&ran(Some(1), &json)).unwrap();
        assert_eq!(d.conflicts, 8);
        assert_eq!(
            d.line,
            "time stamps: 8 conflicts, open and save: FB100, FB101, FB102, FB103, FB104, and 3 more"
        );
        assert!(d.full_line().ends_with("FB104, FB105, FB106, FB107"));
        assert!(d.pairs.is_none());
        let three =
            serde_json::json!({"conflicts": [1,2,3], "open": ["FC1","FC2","FC3"]}).to_string();
        let d = stamps_detail(&ran(Some(1), &three)).unwrap();
        assert_eq!(
            d.line,
            "time stamps: 3 conflicts, open and save: FC1, FC2, FC3"
        );
    }

    #[test]
    fn conflict_pairs_are_kept_only_when_every_conflict_names_both_sides() {
        let json = serde_json::json!({
            "conflicts": [
                {"user": "FC10", "used": "FB5", "kind": "call"},
                {"user": "DB5", "used": "FB5", "kind": "instance"}
            ],
            "open": ["FC10", "DB5"]
        })
        .to_string();
        let d = stamps_detail(&ran(Some(1), &json)).unwrap();
        assert_eq!(
            d.pairs,
            Some(vec![
                ("FC10".into(), "FB5".into()),
                ("DB5".into(), "FB5".into())
            ])
        );
        let partial = serde_json::json!({
            "conflicts": [{"user": "FC10", "used": "FB5"}, {"user": "FC11"}],
            "open": ["FC10", "FC11"]
        })
        .to_string();
        assert_eq!(stamps_detail(&ran(Some(1), &partial)).unwrap().pairs, None);
    }

    #[test]
    fn the_tail_of_the_summary() {
        let mut s = String::from("written 2, kept 1");
        add_tail(&mut s, false, "S7_Program", "time stamps: no conflict");
        assert_eq!(s, "written 2, kept 1; time stamps: no conflict");
        add_tail(
            &mut s,
            true,
            "Second",
            "time stamps: 3 conflicts, open and save: FC240",
        );
        assert_eq!(
            s,
            "written 2, kept 1; time stamps: no conflict; time stamps Second: 3 conflicts, open and save: FC240"
        );
    }

    #[test]
    fn the_commands_args() {
        let dir = std::path::Path::new(r"C:\S7\plant");
        assert_eq!(
            stamps_args(dir, None),
            ["project", "stamps", r"C:\S7\plant", "--json"]
        );
        assert_eq!(
            stamps_args(dir, Some("00000001".to_string())),
            [
                "project",
                "stamps",
                r"C:\S7\plant",
                "--folder",
                "00000001",
                "--json"
            ]
        );
    }

    #[test]
    fn every_requested_row_must_be_in_the_single_check_answer() {
        let report = crate::desktop::online_diff::parse(
            r#"{"listed":null,"cpu_project":null,"program":null,"module_state":null,
                "counts":{"equal":1},"stale_offline_columns":[],"blocks":[
                {"block":"DB5","verdict":"equal","fields":[],"cpu":null,"offline":null,
                 "step7":"equal"}]}"#,
        )
        .unwrap();
        let ok = single_rows(State::Connected(report.clone()), &["db5".into()]).unwrap();
        assert_eq!(ok[0].block, "DB5");
        let err = single_rows(State::Connected(report), &["DB5".into(), "FC1".into()]).unwrap_err();
        assert!(err.contains("FC1") && err.contains("no row"), "{err}");
        assert!(single_rows(State::Failed("no row".into()), &["DB5".into()]).is_err());
        assert_eq!(
            single_rows(State::NoConnection("no STEP 7".into()), &["DB5".into()]).unwrap_err(),
            "no STEP 7"
        );
        assert!(single_rows(State::Loading, &["DB5".into()]).is_err());
        let empty = crate::desktop::online_diff::parse(
            r#"{"listed":null,"cpu_project":null,"program":null,"module_state":null,
                "counts":{},"stale_offline_columns":[],"blocks":[]}"#,
        )
        .unwrap();
        let err = single_rows(State::Connected(empty), &["DB5".into()]).unwrap_err();
        assert!(err.contains("DB5") && err.contains("no row"), "{err}");
    }

    #[cfg(unix)]
    #[test]
    fn upload_check_blocks_runs_verify_once_with_all_names() {
        use std::os::unix::fs::PermissionsExt as _;
        let dir = std::env::temp_dir().join(format!("s7daemon-check-block-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let script = dir.join("sclbench");
        std::fs::write(
            &script,
            format!(
                r#"#!/bin/sh
printf '%s\n' "$*" >> "{log}"
if [ -e "{dir}/fail" ]; then echo "boom" >&2; exit 2; fi
printf '%s\n' '{{"mode":"reconcile","upload_empty":false,"error":null,"offline_folder":"1","upload_folder":"1","blocks":[{{"block":"DB5","class":"code_equal","differs":[],"notes":[],"offline_size":40,"upload_size":40}},{{"block":"FC1","class":"code_differs","differs":["MC5CODE"],"notes":[],"offline_size":40,"upload_size":44}}],"summary":{{"code_equal":1,"code_differs":1}},"ok":false}}'
"#,
                log = dir.join("args.log").display(),
                dir = dir.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        let project = ProjectRef {
            name: "plant".into(),
            path: Some(dir.join("project").display().to_string()),
            online: false,
        };
        let program = ProgramRef {
            name: "S7 Program".into(),
            parent: "CPU 1".into(),
        };
        let upload = dir.join("upload");
        let info = UploadReportInfo {
            project: &project,
            project_program: &program,
            upload: &upload,
            upload_program: &program,
        };
        let rows = upload_check_blocks(
            &info,
            Some("1"),
            Ok(script.clone()),
            &["DB5".into(), "FC1".into()],
        )
        .unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].block, "DB5");
        assert_eq!(rows[1].block, "FC1");
        let args = std::fs::read_to_string(dir.join("args.log")).unwrap();
        assert_eq!(args.lines().count(), 1, "{args}");
        assert!(
            args.contains("verify ") && args.contains("--reconcile"),
            "{args}"
        );
        assert!(args.contains("--only DB5,FC1"), "{args}");
        let err = upload_check_blocks(
            &info,
            Some("1"),
            Ok(script.clone()),
            &["DB5".into(), "FC9".into()],
        )
        .unwrap_err();
        assert!(err.contains("FC9") && err.contains("no row"), "{err}");
        std::fs::write(dir.join("fail"), b"1").unwrap();
        let err = upload_check_blocks(&info, Some("1"), Ok(script), &["DB5".into()]).unwrap_err();
        assert!(
            err.contains("ended with 2") && err.contains("boom"),
            "{err}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn old_unrelated_conflicts_do_not_add_runs_to_the_single_check() {
        use std::os::unix::fs::PermissionsExt as _;
        let dir =
            std::env::temp_dir().join(format!("s7daemon-check-conflicts-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let script = dir.join("sclbench");
        std::fs::write(
            &script,
            format!(
                r#"#!/bin/sh
printf '%s\n' "$*" >> "{log}"
if [ "$1" = "project" ]; then echo "unavailable" >&2; exit 1; fi
printf '%s\n' '{{"mode":"reconcile","upload_empty":false,"error":null,"offline_folder":"1","upload_folder":"1","blocks":[{{"block":"DB5","class":"code_equal","differs":[],"notes":[],"offline_size":40,"upload_size":40}},{{"block":"FC10","class":"code_equal","differs":[],"notes":[],"offline_size":40,"upload_size":40}}],"summary":{{"code_equal":2}},"ok":true}}'
"#,
                log = dir.join("args.log").display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        let project = ProjectRef {
            name: "plant".into(),
            path: Some(dir.join("project").display().to_string()),
            online: false,
        };
        let program = ProgramRef {
            name: "S7 Program".into(),
            parent: "CPU 1".into(),
        };
        let upload = dir.join("upload");
        let info = UploadReportInfo {
            project: &project,
            project_program: &program,
            upload: &upload,
            upload_program: &program,
        };
        let pairs = [
            ("FC10".to_string(), "DB5".to_string()),
            ("FC11".to_string(), "FC9".to_string()),
        ];
        let mut progress = |_text: &str| {};
        let rows = crate::ops::write_build::online_restore::recheck_after_take(
            crate::ops::write_build::online_restore::RecheckRequest {
                project: &project,
                program: None,
                block: "DB5",
                origin: crate::desktop::online_diff::Origin::Upload,
                sclbench: Ok(script.as_path()),
                stamp_conflicts: &["FC10".into(), "FC11".into()],
                stamp_pairs: Some(&pairs),
                stamp_failure: None,
                progress: &mut progress,
            },
            |names| upload_check_blocks(&info, Some("1"), Ok(script.clone()), names),
        )
        .unwrap();
        assert_eq!(
            rows.iter().map(|r| r.block.as_str()).collect::<Vec<_>>(),
            ["DB5", "FC10"]
        );
        let args = std::fs::read_to_string(dir.join("args.log")).unwrap();
        let verify: Vec<&str> = args
            .lines()
            .filter(|line| line.starts_with("verify "))
            .collect();
        assert_eq!(verify.len(), 1, "{args}");
        assert!(verify[0].contains("--only DB5,FC10"), "{args}");
        assert!(!args.contains("FC11"), "{args}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn compare_args_keep_the_project_and_optional_folder() {
        let tsv = std::path::Path::new("C:\\temp\\online.tsv");
        let args = compare_args("C:\\S7\\plant", tsv, Some("00000001"), None, &[]);
        assert_eq!(
            args,
            [
                "online",
                "compare",
                "C:\\S7\\plant",
                "--from",
                "C:\\temp\\online.tsv",
                "--json",
                "--folder",
                "00000001"
            ]
        );
        let no_folder = compare_args("plant", tsv, None, None, &[]);
        assert!(!no_folder.iter().any(|a| a == "--folder"));
        let with_upload = compare_args("plant", tsv, None, Some(r"C:\S7\upl"), &[]);
        assert_eq!(
            with_upload,
            [
                "online",
                "compare",
                "plant",
                "--from",
                "C:\\temp\\online.tsv",
                "--json",
                "--upload",
                r"C:\S7\upl"
            ]
        );
        let two = compare_args("plant", tsv, Some("1"), None, &["DB5".into(), "FC1".into()]);
        assert_eq!(two[two.len() - 2..], ["--only", "DB5,FC1"]);
        let nowhere = ProjectRef {
            name: "plant".into(),
            path: None,
            online: false,
        };
        assert!(matches!(
            online_compare(
                &nowhere,
                None,
                None,
                ComSetup::default(),
                Err("sclbench.exe not beside s7daemon.exe".into())
            ),
            State::Failed(_)
        ));
    }
    #[test]
    fn diff_args_name_the_project_the_block_and_optional_folder() {
        let project = std::path::Path::new(r"C:\S7\plant");
        assert_eq!(
            diff_args(project, "FC110", Some("00000001"), false, None, false),
            [
                "project",
                "diff-text",
                r"C:\S7\plant",
                "FC110",
                "--folder",
                "00000001",
                "--json"
            ]
        );
        assert_eq!(
            diff_args(project, "DB126", None, true, None, false),
            [
                "project",
                "diff-text",
                r"C:\S7\plant",
                "DB126",
                "--without-initial-values",
                "--json"
            ]
        );
        assert_eq!(
            diff_args(
                project,
                "FB735",
                Some("00000001"),
                false,
                Some(r"C:\S7\offline:00000001"),
                true
            ),
            [
                "project",
                "diff-text",
                r"C:\S7\plant",
                "FB735",
                "--folder",
                "00000001",
                "--names-from",
                r"C:\S7\offline:00000001",
                "--ignore-label-names",
                "--json"
            ]
        );
    }

    #[test]
    fn an_upload_block_diff_reads_the_two_folders_without_a_scratch() {
        let nowhere = ProjectRef {
            name: "plant".into(),
            path: None,
            online: false,
        };
        let program = ProgramRef {
            name: "S7 Program".into(),
            parent: "CPU 1".into(),
        };
        let failed = upload_block_diff(
            &UploadDiffInfo {
                project: &nowhere,
                project_program: &program,
                upload: std::path::Path::new(r"C:\S7\upl_PLC1"),
                upload_program: &program,
                folder: None,
            },
            "FC1",
            DiffOptions {
                offline: true,
                ignore_label_names: true,
            },
            Err("sclbench.exe not beside s7daemon.exe".into()),
        );
        assert!(matches!(failed, DiffState::Failed(ref why) if why.contains("no folder")));
        let here = ProjectRef {
            name: "plant".into(),
            path: Some(r"C:\S7\plant".into()),
            online: false,
        };
        let failed = upload_block_diff(
            &UploadDiffInfo {
                project: &here,
                project_program: &program,
                upload: std::path::Path::new(r"C:\S7\upl_PLC1"),
                upload_program: &program,
                folder: None,
            },
            "FC1",
            DiffOptions {
                offline: true,
                ignore_label_names: true,
            },
            Err("sclbench.exe not beside s7daemon.exe".into()),
        );
        assert!(matches!(failed, DiffState::Failed(ref why) if why.contains("sclbench.exe")));
    }

    #[test]
    fn a_block_diff_without_a_project_or_sclbench_is_a_panel_error() {
        let nowhere = ProjectRef {
            name: "plant".into(),
            path: None,
            online: false,
        };
        assert!(matches!(
            online_block_diff(
                &nowhere,
                None,
                "FC1",
                DiffOptions {
                    offline: true,
                    ignore_label_names: true,
                },
                std::path::Path::new(r"C:\temp\scratch"),
                ComSetup::default(),
                Err("sclbench.exe not beside s7daemon.exe".into()),
            ),
            DiffState::Failed(_)
        ));
        let here = ProjectRef {
            name: "plant".into(),
            path: Some(r"C:\S7\plant".into()),
            online: false,
        };
        assert!(matches!(
            online_block_diff(
                &here,
                None,
                "FC1",
                DiffOptions {
                    offline: true,
                    ignore_label_names: true,
                },
                std::path::Path::new(r"C:\temp\scratch"),
                ComSetup::default(),
                Err("sclbench.exe not beside s7daemon.exe".into()),
            ),
            DiffState::Failed(_)
        ));
    }
    fn answer(kind: &str, initial_values: Option<bool>) -> DiffTextAnswer {
        DiffTextAnswer {
            kind: kind.into(),
            text: String::new(),
            initial_values,
            names_from: None,
            generated_labels: false,
        }
    }

    #[test]
    fn db_initial_values_are_missing_when_either_side_lacks_them() {
        let db = |v| answer("db", Some(v));
        let stl = answer("stl", None);
        assert!(!diff_initial_values_missing(None, &stl));
        assert!(diff_initial_values_missing(None, &db(false)));
        assert!(diff_initial_values_missing(None, &db(true)));
        assert!(diff_initial_values_missing(Some(&db(true)), &db(false)));
        assert!(diff_initial_values_missing(Some(&db(false)), &db(true)));
        assert!(!diff_initial_values_missing(Some(&db(true)), &db(true)));
    }

    #[test]
    fn labels_are_neutral_only_when_the_toggle_is_on_and_a_side_is_generated() {
        let stored = answer("stl", None);
        let mut generated = answer("stl", None);
        generated.generated_labels = true;
        assert!(!should_neutralize_labels(true, Some(&stored), &stored));
        assert!(should_neutralize_labels(true, Some(&stored), &generated));
        assert!(should_neutralize_labels(true, Some(&generated), &stored));
        assert!(should_neutralize_labels(true, None, &generated));
        assert!(!should_neutralize_labels(false, Some(&stored), &generated));
    }

    #[test]
    fn names_from_spec_names_the_offline_folder_when_known() {
        let project = std::path::Path::new(r"C:\S7\offline");
        assert_eq!(
            names_from_spec(project, Some("00000001")),
            r"C:\S7\offline:00000001"
        );
        assert_eq!(names_from_spec(project, None), r"C:\S7\offline");
    }
    fn sample_reconcile() -> String {
        r#"{
          "mode": "reconcile",
          "offline_folder": "00000001",
          "upload_folder": "00000002",
          "upload_empty": false,
          "error": null,
          "blocks": [
            {"block":"FC1","class":"code_equal","files":"","possibly_renumbered":null,
             "offline_date":"2024-10-08 10:00:00","upload_date":"2024-10-08 10:00:00",
             "offline_size":40,"upload_size":40,"differs":[],"notes":[]},
            {"block":"FC2","class":"code_differs","possibly_renumbered":null,
             "offline_date":"2024-10-08 10:00:00","upload_date":"2024-10-09 11:00:00",
             "offline_size":40,"upload_size":44,
             "differs":["MC5CODE","SSBPART","LOCDATALEN"],
             "notes":["SSBPART-pad: 2","info differs"]},
            {"block":"DB10","class":"db_values_only","possibly_renumbered":null,
             "offline_date":"2024-10-08 10:00:00","upload_date":"2024-10-09 11:00:00",
             "offline_size":80,"upload_size":80,"differs":["VALUES"],"notes":[]},
            {"block":"DB20","class":"db_layout_differs","possibly_renumbered":null,
             "offline_date":"2024-10-08 10:00:00","upload_date":"2024-10-09 11:00:00",
             "offline_size":80,"upload_size":84,"differs":["LAYOUT","VALUES"],"notes":[]},
            {"block":"FB3","class":"only_upload","possibly_renumbered":"FB33",
             "offline_size":null,"upload_date":"2024-10-09 11:00:00",
             "upload_size":60,"differs":[],"notes":[]},
            {"block":"FC9","class":"only_offline","possibly_renumbered":null,
             "offline_date":"2024-10-08 10:00:00","offline_size":40,"differs":[],"notes":[]},
            {"block":"UDT5","class":"udt_only_offline","possibly_renumbered":null,
             "offline_date":"2024-10-08 10:00:00","offline_size":null,"differs":[],"notes":[]}
          ],
          "summary": {"code_equal":1,"db_equal":0,"code_differs":1,"db_layout_differs":1,
                      "db_values_only":1,"only_upload":1,"only_offline":1,"udt_only_offline":1},
          "ok": false
        }"#
        .into()
    }

    fn upload_info<'a>(
        project: &'a ProjectRef,
        project_program: &'a ProgramRef,
        upload: &'a Path,
        upload_program: &'a ProgramRef,
    ) -> UploadReportInfo<'a> {
        UploadReportInfo {
            project,
            project_program,
            upload,
            upload_program,
        }
    }

    #[test]
    fn reconcile_report_maps_every_class_to_the_window_model() {
        let project = ProjectRef {
            name: "plant".into(),
            path: Some(r"C:\S7\plant".into()),
            online: false,
        };
        let pp = ProgramRef {
            name: "S7 Program".into(),
            parent: "CPU 1".into(),
        };
        let up = ProgramRef {
            name: "S7 Program".into(),
            parent: "CPU 1".into(),
        };
        let upload = Path::new(r"C:\S7\upl_PLC1");
        let r = reconcile_report(
            &sample_reconcile(),
            &upload_info(&project, &pp, upload, &up),
        )
        .unwrap();
        assert_eq!(r.blocks.len(), 6);
        assert_eq!(
            r.blocks
                .iter()
                .map(|b| b.block.as_str())
                .collect::<Vec<_>>(),
            ["FC1", "FC2", "DB10", "DB20", "FB3", "FC9"]
        );
        assert_eq!(
            r.blocks[0].status(),
            crate::desktop::online_diff::Status::Equal
        );
        let fc2 = &r.blocks[1];
        assert_eq!(fc2.status(), crate::desktop::online_diff::Status::Differs);
        assert_eq!(
            fc2.fields,
            [Field::Code, Field::Interface, Field::LocalData]
        );
        assert_eq!(
            fc2.difference_text_when_in(crate::desktop::online_diff::Origin::Upload, false),
            "code, interface, local data"
        );
        assert_eq!(fc2.notes, ["SSBPART-pad: 2", "info differs"]);
        assert_eq!(fc2.cpu.as_ref().unwrap().size, Some(44));
        assert_eq!(fc2.offline.as_ref().unwrap().size, Some(40));
        assert_eq!(
            r.blocks[2].status(),
            crate::desktop::online_diff::Status::Values
        );
        assert_eq!(
            r.blocks[2].difference_text(),
            "DB actual values differ (the size is the same)"
        );
        let db20 = &r.blocks[3];
        assert_eq!(db20.status(), crate::desktop::online_diff::Status::Differs);
        assert_eq!(
            db20.difference_text_when_in(crate::desktop::online_diff::Origin::Upload, false),
            "layout, values"
        );
        let fb3 = &r.blocks[4];
        assert_eq!(fb3.status(), crate::desktop::online_diff::Status::OnlyCpu);
        assert!(fb3.offline.is_none());
        assert_eq!(
            fb3.status_label_in(crate::desktop::online_diff::Origin::Upload),
            "only in upload"
        );
        assert_eq!(fb3.notes, ["possibly renumbered: FB33"]);
        assert!(r.blocks[5].cpu.is_none());
        assert_eq!(r.blocks[5].offline.as_ref().unwrap().size, Some(40));
        assert_eq!(
            r.blocks[5].status(),
            crate::desktop::online_diff::Status::OnlyOffline
        );
        let summary = r.summary();
        assert_eq!(
            (
                summary.equal,
                summary.differs,
                summary.values,
                summary.only_cpu,
                summary.only_offline
            ),
            (1, 2, 1, 1, 1)
        );
        // with differences only and DB values hidden, the values DB is out of the list
        assert_eq!(r.visible_with(true, false, false, false), [1, 3, 4, 5]);
        assert_eq!(r.visible_with(true, false, false, true), [1, 2, 3, 4, 5]);
        let u = r.upload_compared.as_ref().unwrap();
        assert_eq!(u.name, "upl_PLC1");
        assert_eq!(u.path, r"C:\S7\upl_PLC1");
        assert_eq!(u.folder, "00000002");
        assert_eq!(u.project_path, r"C:\S7\plant");
        assert_eq!(u.udt_only_offline, 1);
        assert_eq!(u.oldest.as_deref(), Some("2024-10-08 10:00:00"));
        assert_eq!(u.newest.as_deref(), Some("2024-10-09 11:00:00"));
        assert_eq!(
            r.header_note(crate::desktop::online_diff::Origin::Upload)
                .as_deref(),
            Some("upload upl_PLC1 · 1 UDT only offline (not a difference)")
        );
        assert_eq!(
            r.right_label(crate::desktop::online_diff::Origin::Upload),
            "upload upl_PLC1"
        );
        // restore hints fill for the same rows the CPU comparison fills
        let only = r
            .blocks
            .iter()
            .filter(|b| {
                matches!(
                    b.verdict,
                    Verdict::Differs | Verdict::Values | Verdict::OnlyCpu
                )
            })
            .count();
        assert_eq!(only, 4);
    }

    #[test]
    fn reconcile_report_reads_interface_equal_as_differs() {
        let project = ProjectRef {
            name: "plant".into(),
            path: Some(r"C:\S7\plant".into()),
            online: false,
        };
        let p = ProgramRef {
            name: "S7 Program".into(),
            parent: "CPU 1".into(),
        };
        let up = ProgramRef {
            name: "S7 Program".into(),
            parent: "CPU 1".into(),
        };
        let upload = Path::new(r"C:\S7\upl_PLC1");
        let json = r#"{
          "mode": "reconcile",
          "upload_folder": "00000002",
          "upload_empty": false,
          "blocks": [
            {"block": "FC1", "class": "interface_equal", "differs": ["MC5CODE"]}
          ],
          "summary": {"interface_equal": 1}
        }"#;
        let r = reconcile_report(json, &upload_info(&project, &p, upload, &up)).unwrap();
        assert_eq!(r.blocks.len(), 1);
        assert_eq!(
            r.blocks[0].status(),
            crate::desktop::online_diff::Status::Differs
        );
        assert_eq!(r.blocks[0].fields, [Field::Code]);
    }

    #[test]
    fn reconcile_report_refuses_an_empty_upload_and_reads_exit_codes() {
        let project = ProjectRef {
            name: "plant".into(),
            path: Some(r"C:\S7\plant".into()),
            online: false,
        };
        let p = ProgramRef {
            name: "P".into(),
            parent: String::new(),
        };
        let upload = Path::new(r"C:\S7\upl");
        let info = upload_info(&project, &p, upload, &p);
        let empty = r#"{"mode":"reconcile","upload_empty":true,"error":"the upload folder 2 has no blocks","blocks":[],"summary":{},"ok":false}"#;
        assert!(reconcile_report(empty, &info).is_err());
        assert!(matches!(
            from_reconcile(Some(0), empty, "", &info),
            State::Failed(_)
        ));
        let good = sample_reconcile();
        assert!(matches!(
            from_reconcile(Some(1), &good, "", &info),
            State::Connected(_)
        ));
        assert!(matches!(
            from_reconcile(Some(2), &good, "boom", &info),
            State::Failed(_)
        ));
        assert!(matches!(
            from_reconcile(Some(0), "{}", "no", &info),
            State::Failed(_)
        ));
    }
}
