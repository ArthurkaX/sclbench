//! `sclbench vm import`: a build imported into a copy of the original project in STEP 7
//! (`s7daemon-cli import-build`), the summary fetched and, with `--record`, put in the run ledger.

use super::guest::quote;
use super::markers;
use super::share::{StagedShare, cleanup_share};
use super::site::{Context, Results, Spec};
use crate::project::{
    IMPORT_MARK,
    build::{IMPORT_RESULT, merge::MERGED_MARK},
};
use sclbench_link::lock::{Held, WriteLock, Writer};
use std::path::{Path, PathBuf};

pub mod rust;

pub struct Options {
    /// Guest path of the original project folder.
    pub original: String,
    /// Host folder holding the build's block folder (`NAME/00000001`).
    pub build: PathBuf,
    /// Guest path of the other project of a merged build (`sclbench merge build`): the upload,
    /// `original` being the offline project. `import-build --other`.
    pub other: Option<String>,
    /// `import-build --other-program`: the S7 program's name in `other`.
    pub other_program: Option<String>,
    /// `import-build --other-folder`: the S7 program's Blocks folder id in `other`.
    pub other_folder: Option<String>,
    /// `import-build --program-folder`: the S7 program's Blocks folder id in `original`; without
    /// it, the id the name of `folder` holds ([`folder_id_of`]).
    pub program_folder: Option<String>,
    /// Guest path of the project a previous import of this program made: a maintenance
    /// imports the build's `patch.txt` (`build --patch BASE`, BASE that import's build) into
    /// a copy of it instead of `order.txt` into a copy of the original, which stays the
    /// project a failed block is put back from. The previous import's project is only read.
    pub onto: Option<String>,
    pub folder: String,
    pub name: Option<String>,
    pub out: PathBuf,
    /// A new or empty host folder the imported project is copied back into, through the shared
    /// folder, for `sclbench verify` here.
    pub fetch: Option<PathBuf>,
    /// Leave the copies this run staged in the shared folder (`vm-in/`, `vm-out/`) in place.
    pub keep_share: bool,
    pub record: Option<PathBuf>,
    pub note: String,
    /// Pass `--no-restamp` to `s7daemon-cli import-build`.
    pub no_restamp: bool,
}

/// What an import left.
pub struct Done {
    pub name: String,
    pub summary: Summary,
    /// `import.json`, fetched into `--out`.
    pub json: PathBuf,
    /// The guest path of the imported copy of the original.
    pub guest: String,
    /// The host copy of it, with `fetch`.
    pub host: Option<PathBuf>,
}

pub struct Summary {
    pub compiled: u64,
    pub failed: u64,
    pub kept: u64,
    pub failed_blocks: Vec<String>,
    pub error: String,
}

pub fn parse_summary(json: &str) -> Result<Summary, String> {
    let v: serde_json::Value =
        serde_json::from_str(json).map_err(|e| format!("import.json: {e}"))?;
    let n = |k: &str| v[k].as_u64().unwrap_or(0);
    let failed_blocks: Vec<String> = v["blocks"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|b| b["outcome"] == "failed")
        .filter_map(|b| b["item"].as_str().map(str::to_string))
        .collect();
    Ok(Summary {
        compiled: n("compiled"),
        // an older import counted not every block it recorded as failed
        failed: n("failed").max(failed_blocks.len() as u64),
        kept: n("kept"),
        failed_blocks,
        error: v["error"].as_str().unwrap_or("").to_string(),
    })
}

/// The `order.txt` verbs only a merged build writes: they take blocks from the other project.
const OTHER_VERBS: [&str; 2] = ["copy-other", "generate-other"];

/// Whether `--other` fits the build's `order.txt`: a merged build needs the other project, and
/// the other project is no use to a build without them. A merged build is one whose lines take
/// blocks from the upload or one `merge build` marks as its own: the blocks it takes from the
/// upload as lifted SCL or a DB source come back from the upload when their source fails, which
/// without `-Other` the guest takes from the original, the offline project.
pub fn other_fits(order: &str, other: bool) -> Result<(), String> {
    let lines: Vec<&str> = order
        .lines()
        .filter(|l| {
            l.split('\t')
                .nth(1)
                .is_some_and(|verb| OTHER_VERBS.contains(&verb.trim()))
        })
        .map(str::trim)
        .collect();
    let marked = order
        .lines()
        .next()
        .is_some_and(|l| l.starts_with(MERGED_MARK));
    match (lines.is_empty() && !marked, other) {
        (true, true) => Err(
            "--other: the build's order.txt has no copy-other or generate-other line (not a merged build)"
                .into(),
        ),
        (false, false) if lines.is_empty() => Err(
            "the build is a merged one (its order.txt is merge build's): give --other with the upload project's guest path, the side a failed source's block comes back from"
                .into(),
        ),
        (false, false) => Err(format!(
            "the build is a merged one ({} order.txt lines take blocks from the upload, e.g. {}): give --other with the upload project's guest path",
            lines.len(),
            lines[0].replace('\t', " ")
        )),
        _ => Ok(()),
    }
}

/// What the host checks before the VM is touched: [`check_other`] and [`check_onto`].
pub fn check(options: &Options) -> Result<(), String> {
    check_other(options)?;
    check_onto(options)
}

/// The order file the import compiles: `patch.txt` onto a previous import, else `order.txt`.
fn order_file(options: &Options) -> &'static str {
    match options.onto {
        Some(_) => "patch.txt",
        None => "order.txt",
    }
}

/// `--onto` needs the build's `patch.txt`, which only `build --patch` writes; a merged build
/// is imported whole.
pub fn check_onto(options: &Options) -> Result<(), String> {
    if options.onto.is_none() {
        return Ok(());
    }
    if options.other.is_some() {
        return Err(
            "--onto imports a patch of a plain build; a merged build (--other) is imported whole"
                .into(),
        );
    }
    let patch = options
        .build
        .join(&options.folder)
        .join(order_file(options));
    match patch.is_file() {
        true => Ok(()),
        false => Err(format!(
            "--onto: no {}: build with `sclbench build PLANT.sclb OUT --patch BASE`, BASE the build the previous import took",
            patch.display()
        )),
    }
}

/// Whether two guest paths name one folder: Windows paths, case and a trailing `\` aside.
fn same_guest_path(a: &str, b: &str) -> bool {
    robocopy_path(a).eq_ignore_ascii_case(&robocopy_path(b))
}

/// [`other_fits`] on the build's `order.txt`, on the host before the VM is touched. A build
/// without one is left to the import, which names it.
pub fn check_other(options: &Options) -> Result<(), String> {
    let order = options.build.join(&options.folder).join("order.txt");
    match std::fs::read_to_string(&order) {
        Ok(text) => other_fits(&text, options.other.is_some()),
        Err(_) if options.other.is_none() => Ok(()),
        Err(e) => Err(format!("{}: {e}", order.display())),
    }
}

/// Letters and digits of the build folder's name: the copies in the guest are named after it.
/// A name that keeps none of them (a folder named in another script) falls back to `build`.
pub fn default_name(build: &Path) -> String {
    let raw = build
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("build");
    let name: String = raw
        .chars()
        .filter(|c: &char| c.is_ascii_alphanumeric())
        .take(24)
        .collect();
    match name.is_empty() {
        true => "build".to_string(),
        false => name.to_lowercase(),
    }
}

/// The guest paths of an import's copies: the original's, the build's and the transcript.
struct Copies<'a> {
    imp: &'a str,
    copy: &'a str,
    bld: &'a str,
    log: &'a str,
}

/// The guest command that copies the inputs, and the launcher that runs the import:
/// `cli` is the guest path of `s7daemon-cli.exe`.
fn guest_scripts(
    options: &Options,
    copies: &Copies<'_>,
    tools_from: &str,
    build_guest: &str,
    cli: &str,
) -> Result<(String, String), String> {
    let Copies {
        imp,
        copy,
        bld,
        log,
    } = *copies;
    let folder = &options.folder;
    // a maintenance copies the previous import, its blocks the ones `copy` lines keep
    let orig = robocopy_path(options.onto.as_deref().unwrap_or(&options.original));
    let build = robocopy_path(build_guest);
    // A path with a space is quoted; the trailing `\` of `C:\` as it is, else `'C:\'` reads as the
    // escape of a closing quote on a command line
    let copy_tools = match tools_from.is_empty() {
        true => String::new(),
        false => format!(
            "Copy-Item ({}+'\\*') ({}+'\\') -Force; ",
            quote(tools_from)?,
            quote(&format!("{imp}\\step7c"))?
        ),
    };
    let prepare = format!(
        "$ErrorActionPreference='Stop'; New-Item -ItemType Directory -Force {step_q} | Out-Null; \
         {copy_tools}\
         if (!(Test-Path {orig_q})) {{ throw 'no project to copy at ' + {orig_q} }}; \
         Remove-Item {copy_q},{bld_q},{log_q} -Recurse -Force -EA 0; \
         robocopy {orig_q} {copy_q} /E /NFL /NDL /NJH /NJS | Out-Null; \
         if ($LASTEXITCODE -ge 8) {{ throw 'robocopy of the original answered ' + $LASTEXITCODE }}; \
         robocopy {build_q} {bld_q} /E /NFL /NDL /NJH /NJS | Out-Null; \
         if ($LASTEXITCODE -ge 8) {{ throw 'robocopy of the build answered ' + $LASTEXITCODE }}; \
         if (!(Test-Path ({bld_q}+'\\'+{folder_q}))) {{ throw 'no folder ' + {folder_q} + ' in the build' }}; 'prepared'",
        step_q = quote(&format!("{imp}\\step7c"))?,
        orig_q = quote(&orig)?,
        copy_q = quote(copy)?,
        bld_q = quote(bld)?,
        log_q = quote(log)?,
        build_q = quote(&build)?,
        folder_q = quote(folder)?,
    );
    let build = format!("{bld}\\{folder}");
    let original = robocopy_path(&options.original);
    let other = options.other.as_deref().map(robocopy_path);
    let ask = rust::Ask {
        copy,
        build: &build,
        original: &original,
        other: other.as_deref(),
        other_program: options.other_program.as_deref(),
        other_folder: options.other_folder.as_deref(),
        program_folder: (options.program_folder.as_deref())
            .or_else(|| folder_id_of(&options.folder)),
        order_file: options.onto.as_ref().map(|_| order_file(options)),
        no_restamp: options.no_restamp,
    };
    let launcher = format!(
        "Start-Transcript -Path {log} -Force | Out-Null\r\n{}\r\nStop-Transcript | Out-Null\r\n",
        rust::line(cli, &ask)?,
        log = quote(log)?,
    );
    Ok((prepare, launcher))
}

/// The Blocks folder id in the name of a build's program folder: `00000012`, or the end of
/// `Bausteine_00000012`. `Bausteine` alone holds none: `import-build` then takes the program
/// holding the build's blocks.
fn folder_id_of(name: &str) -> Option<&str> {
    let id = name.rsplit_once('_').map_or(name, |(_, id)| id);
    (id.len() == 8 && id.bytes().all(|b| b.is_ascii_hexdigit())).then_some(id)
}

/// A path as `robocopy` takes it on a command line: one ending with `\` would escape the closing
/// quote of the argument and join the next one (the Microsoft C runtime's own rule).
pub fn robocopy_path(path: &str) -> String {
    match path.ends_with('\\') {
        true => path.trim_end_matches('\\').to_string(),
        false => path.to_string(),
    }
}

/// Imports the build, fetches the summary (and with `fetch` the project); prints and records nothing.
pub fn perform(cx: &Context, options: &Options) -> Result<Done, String> {
    let cfg = cx.cfg;
    let name = validate_import_name(options)?;
    let (imp, folder) = (format!("{}\\imp", cfg.work_guest), &options.folder);
    let (copy, bld, log) = (
        format!("{imp}\\{name}imp"),
        format!("{imp}\\{name}bld"),
        format!("{imp}\\{name}.txt"),
    );
    check_onto_and_fetch(options, &copy)?;
    let _writing = write_lock(cx.site.is_local(), &WriteLock::system(), &name)?;
    let staged_build = cx.site.stage_build(cfg, &options.build, &name)?;
    let mut staged = StagedShare::new(staged_build.shared_root);
    if let Some(dir) = staged_build.staged_dir {
        staged.record_dir(dir);
    }
    let tools_from = match cx.site.is_local() {
        true => String::new(),
        false => super::job::shared_guest(cfg, "vm-step7"),
    };
    let cli = rust_tools(cx, &imp)?;
    let copies = Copies {
        imp: &imp,
        copy: &copy,
        bld: &bld,
        log: &log,
    };
    let (prepare, launcher) = guest_scripts(
        options,
        &copies,
        &tools_from,
        &staged_build.guest_path,
        &cli,
    )?;
    let tag = format!("import-{name}");
    let summary_path = format!("{bld}\\{folder}\\import.json");
    let import_log = format!("{bld}\\{folder}\\import.log");
    let stale = [log.clone(), summary_path.clone(), import_log.clone()];
    let (json_name, log_name) = (format!("{name}-import.json"), format!("{name}-import.txt"));
    let others = [(log.as_str(), log_name.as_str())];
    let results = Results {
        dir: &options.out,
        summary: (&summary_path, &json_name),
        others: &others,
    };
    let spec = Spec {
        stale: &stale,
        task: &cfg.import_task,
        launcher: &cfg.import_launcher,
        launcher_text: &launcher,
        log: &log,
        progress_log: Some(&import_log),
        end_pattern: &markers::IMPORT.end_pattern(),
        prepare: &prepare,
        tag: &tag,
        results,
    };
    let prepared = cx
        .guest
        .exec(spec.prepare, std::time::Duration::from_secs(3600))?;
    if !prepared.out.lines().any(|l| l.trim() == "prepared") {
        return Err(format!(
            "preparing the guest failed: {}",
            prepared.out.trim()
        ));
    }
    let spec = Spec {
        prepare: "$null=1",
        ..spec
    };
    cx.site.run(cx, &spec)?;
    finish_import(
        cx,
        options,
        &mut staged,
        &results,
        &tag,
        &name,
        &copy,
        &json_name,
        folder,
    )
}

fn validate_import_name(options: &Options) -> Result<String, String> {
    let name = options
        .name
        .clone()
        .unwrap_or_else(|| default_name(&options.build));
    if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Err("--name: letters and digits only".into());
    }
    Ok(name)
}

fn check_onto_and_fetch(options: &Options, copy: &str) -> Result<(), String> {
    if let Some(onto) = options.onto.as_deref().filter(|o| same_guest_path(o, copy)) {
        return Err(format!(
            "--onto {onto} is where this import's copy goes: give another --name (or build into another folder)"
        ));
    }
    if let Some(dir) = &options.fetch {
        empty_folder(dir)?;
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn finish_import(
    cx: &Context,
    options: &Options,
    staged: &mut StagedShare,
    results: &Results<'_>,
    tag: &str,
    name: &str,
    copy: &str,
    json_name: &str,
    folder: &str,
) -> Result<Done, String> {
    staged.record_rel_file(format!("vm-in/launcher-{tag}.ps1"));
    let got = cx.site.fetch(cx, &results.files(), &options.out)?;
    for path in &got {
        if let Some(file_name) = path.file_name() {
            staged.record_rel_file(Path::new("vm-out").join(file_name));
        }
    }
    let json = got
        .iter()
        .find(|p| p.ends_with(json_name))
        .ok_or("the import wrote no import.json (see the transcript in --out)")?;
    let summary = parse_summary(&std::fs::read_to_string(json).map_err(|e| e.to_string())?)?;
    if summary.error.is_empty() {
        keep_with_build(json, &options.build.join(folder));
    }
    let fetch = options
        .fetch
        .as_deref()
        .filter(|_| fetches_project(options.fetch.as_deref(), &summary));
    let host = match fetch {
        Some(dir) => {
            let fetched = cx
                .site
                .fetch_project(cx, copy, &format!("{name}imp"), dir)?;
            staged.record_rel_dir(format!("vm-out/{name}imp"));
            Some(fetched)
        }
        None => None,
    };
    if let Some(host) = &host {
        mark_import(host, json)?;
    }
    if !options.keep_share {
        cleanup_share(staged);
    }
    Ok(Done {
        name: name.to_owned(),
        summary,
        json: json.clone(),
        guest: copy.to_owned(),
        host,
    })
}

/// The guest path of `s7daemon-cli.exe` for the Rust import: put beside the scripts, which the
/// prepare command copies into `<imp>\step7c`; on this PC run where it is, `s7com32.exe` beside.
fn rust_tools(cx: &Context, imp: &str) -> Result<String, String> {
    let tools = rust::find(
        cx.cfg.rust_tools.as_deref(),
        rust::exe_dir().as_deref(),
        &|p| p.is_file(),
    )?;
    if cx.site.is_local() {
        if tools.cli.parent() != tools.helper.parent() {
            return Err(format!(
                "{} is not beside {}: s7daemon-cli starts the helper from its own folder",
                tools.helper.display(),
                tools.cli.display()
            ));
        }
        return Ok(tools.cli.display().to_string());
    }
    cx.site.put_tools(cx.cfg, &tools.files())?;
    Ok(format!("{imp}\\step7c\\{}", rust::CLI))
}

/// On this PC the import is one more writer into STEP 7: it takes the session's lock the
/// SIMATIC Manager companion and `s7daemon-cli` take (`Local\s7daemon-write`), so a tray run
/// and this import never write at once; a held lock refuses the import before anything is
/// copied, with who writes. In the VM no companion runs: no lock.
fn write_lock(local: bool, lock: &WriteLock, name: &str) -> Result<Option<Held>, String> {
    if !local {
        return Ok(None);
    }
    let me = Writer::new("sclbench vm import", &format!("{name}imp"));
    lock.take(&me).map(Some).map_err(|e| e.to_string())
}

/// Copies the summary into the fetched project as its mark, so `verify`
/// knows the blocks the import compiled from a source and those it put back
/// from the original after the source failed.
fn mark_import(host: &Path, summary: &Path) -> Result<(), String> {
    let to = host.join(IMPORT_MARK);
    if let Some(parent) = to.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    std::fs::copy(summary, &to)
        .map(|_| ())
        .map_err(|e| format!("{}: {e}", to.display()))
}

/// A copy of the summary in the build's folder it imported, where the next
/// `build --patch` with this build as BASE looks for the sources that failed.
/// A stopped import imported nothing and leaves what was there.
fn keep_with_build(summary: &Path, folder: &Path) {
    let to = folder.join(IMPORT_RESULT);
    if let Err(e) = std::fs::copy(summary, &to) {
        eprintln!(
            "warning: {}: {e}; a patch over this build will not know what failed",
            to.display()
        );
    }
}

/// Whether the guest stopped before compiling or keeping any block: its summary names an
/// error and no block outcome. Such a run leaves a copy of the original and is no result to
/// fetch.
fn stopped_before_compile(summary: &Summary) -> bool {
    !summary.error.is_empty() && summary.compiled == 0 && summary.failed == 0 && summary.kept == 0
}

/// Whether a project is fetched to `fetch`: only a run that did not stop before any compile.
fn fetches_project(fetch: Option<&Path>, summary: &Summary) -> bool {
    fetch.is_some() && !stopped_before_compile(summary)
}

/// Whether the import summary means the command must end with exit 1: the script stopped
/// (an error) or some block failed to compile or copy (the fetched project is incomplete).
fn outcome(summary: &Summary) -> Result<(), String> {
    if !summary.error.is_empty() {
        return Err(format!(
            "the import stopped in the guest: {}",
            summary.error
        ));
    }
    if summary.failed > 0 {
        return Err(format!(
            "the import failed {} block(s): the fetched project is incomplete (compiled {}, kept {})",
            summary.failed, summary.compiled, summary.kept
        ));
    }
    Ok(())
}

/// `sclbench vm import`: the import, its counts printed and, with `record`, put in the ledger.
pub fn run(cx: &Context, options: &Options) -> Result<(), String> {
    let done = perform(cx, options)?;
    let (name, summary) = (&done.name, &done.summary);
    println!(
        "import {name}: compiled {}, failed {}, kept {}",
        summary.compiled, summary.failed, summary.kept
    );
    if !summary.failed_blocks.is_empty() {
        println!("failed: {}", summary.failed_blocks.join(", "));
    }
    if !summary.error.is_empty() {
        println!("error: {}", summary.error);
    } else if summary.failed > 0 {
        println!(
            "error: the import failed {} block(s): the fetched project is incomplete",
            summary.failed
        );
    }
    println!("imported: {}", done.guest);
    if let Some(host) = &done.host {
        println!("fetched: {}", host.display());
    }
    println!("summary: {}", done.json.display());
    if options.fetch.is_some() && done.host.is_none() && stopped_before_compile(summary) {
        println!("not fetched: the import stopped in the guest before compiling anything");
    }
    super::record(options.record.as_deref(), &done.json, &options.note)?;
    // an incomplete fetch stays for diagnosis (--fetch, summary), but the exit code says so
    outcome(summary)
}

/// Refuses a folder with something in it: the fetch would mix two projects.
fn empty_folder(dir: &Path) -> Result<(), String> {
    let used = std::fs::read_dir(dir).is_ok_and(|mut entries| entries.next().is_some());
    match used {
        true => Err(format!(
            "{}: the fetched project goes into a new or empty folder",
            dir.display()
        )),
        false => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_local_import_waits_for_another_writer_into_step7() {
        use sclbench_link::lock::FileLock;
        let dir = std::env::temp_dir().join(format!("sclbench-vm-lock-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let lock = || WriteLock::new(Box::new(FileLock(dir.join("w.lock"))), dir.join("w.txt"));
        let tray = lock().take(&Writer::new("s7daemon", "plant")).unwrap();
        let refused = write_lock(true, &lock(), "plant").unwrap_err();
        assert_eq!(refused, "wait: s7daemon is writing plant");
        // in the VM no companion writes: the import goes on whatever this host holds
        assert!(write_lock(false, &lock(), "plant").unwrap().is_none());
        drop(tray);
        let held = write_lock(true, &lock(), "plant").unwrap();
        assert!(held.is_some());
        assert_eq!(
            lock().holder(),
            Some(Writer::new("sclbench vm import", "plantimp"))
        );
        drop(held);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_fetched_project_is_marked_with_the_import_summary() {
        let dir = std::env::temp_dir().join(format!("sclbench-vm-mark-{}", std::process::id()));
        let host = dir.join("host");
        std::fs::create_dir_all(&host).unwrap();
        let summary = dir.join("import.json");
        let text = r#"{"kind":"import","blocks":[{"item":"FC7","outcome":"failed"}]}"#;
        std::fs::write(&summary, text).unwrap();
        mark_import(&host, &summary).unwrap();
        let mark = host.join(IMPORT_MARK);
        assert_eq!(std::fs::read_to_string(&mark).unwrap(), text);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_run_stopped_before_any_compile_is_not_fetched() {
        let stopped = parse_summary(
            r#"{"kind":"import","compiled":0,"failed":0,"kept":0,"error":"Error performing inpage operation"}"#,
        )
        .unwrap();
        assert!(stopped_before_compile(&stopped));
        assert!(outcome(&stopped).is_err(), "exit code stays 1");
        let empty = parse_summary(
            r#"{"kind":"import","compiled":0,"failed":0,"kept":0,"error":"stopped at once"}"#,
        )
        .unwrap();
        assert!(stopped_before_compile(&empty));
        let fetch = Some(Path::new("/tmp/project"));
        assert!(!fetches_project(fetch, &stopped));
        assert!(!fetches_project(fetch, &empty));
        assert!(!fetches_project(
            None,
            &parse_summary(r#"{"kind":"import","compiled":3,"failed":0,"kept":1}"#).unwrap()
        ));
        let compiled = parse_summary(
            r#"{"kind":"import","compiled":1,"failed":0,"kept":0,"error":"stopped later"}"#,
        )
        .unwrap();
        assert!(!stopped_before_compile(&compiled));
        let clean = parse_summary(r#"{"kind":"import","compiled":3,"failed":0,"kept":1}"#).unwrap();
        assert!(!stopped_before_compile(&clean));
        assert!(fetches_project(fetch, &clean));
        assert!(fetches_project(fetch, &compiled));
    }

    #[test]
    fn a_failed_block_makes_the_import_exit_nonzero() {
        let clean = parse_summary(r#"{"kind":"import","compiled":3,"failed":0,"kept":1}"#).unwrap();
        assert!(outcome(&clean).is_ok());
        let failed =
            parse_summary(r#"{"kind":"import","compiled":3,"failed":43,"kept":56}"#).unwrap();
        let err = outcome(&failed).unwrap_err();
        assert!(err.contains("failed 43 block(s)"), "{err}");
        assert!(err.contains("incomplete"), "{err}");
        // a block recorded only in the list counts as failed too
        let listed = parse_summary(
            r#"{"kind":"import","compiled":3,"failed":0,"blocks":[{"item":"FB3","outcome":"failed"}]}"#,
        )
        .unwrap();
        assert!(outcome(&listed).is_err());
        let stopped = parse_summary(r#"{"kind":"import","error":"no order.txt"}"#).unwrap();
        assert!(outcome(&stopped).unwrap_err().contains("no order.txt"));
    }

    #[test]
    fn an_errored_import_with_a_finished_time_is_not_a_good_import() {
        let stopped = parse_summary(
            r#"{"kind":"import","finished":"2026-12-07T00:00:00Z","compiled":2,"failed":1,"kept":0,"error":"s7com32.exe ended during compile_sources: the pipe closed; stopped at DB1078"}"#,
        )
        .unwrap();
        let err = outcome(&stopped).unwrap_err();
        assert!(err.contains("stopped at DB1078"), "{err}");
    }

    #[test]
    fn summary_reads_counts_and_failed_blocks() {
        let s = parse_summary(r#"{"compiled":180,"failed":1,"kept":42,"blocks":[{"item":"FC109","outcome":"failed"},{"item":"FC1","outcome":"compiled"}]}"#).unwrap();
        assert_eq!((s.compiled, s.failed, s.kept), (180, 1, 42));
        assert_eq!(s.failed_blocks, ["FC109"]);
        assert!(parse_summary("not json").is_err());
        // a block failed in the list but not in the count (an older import)
        let s = parse_summary(
            r#"{"compiled":3,"failed":0,"blocks":[{"item":"FB3","outcome":"failed"}]}"#,
        )
        .unwrap();
        assert_eq!((s.failed, s.failed_blocks.len()), (1, 1));
    }

    fn options(original: &str, build: &std::path::Path) -> Options {
        Options {
            original: original.into(),
            build: build.into(),
            other: None,
            other_program: None,
            other_folder: None,
            program_folder: None,
            onto: None,
            folder: "00000001".into(),
            name: None,
            out: "/o".into(),
            fetch: None,
            keep_share: false,
            record: None,
            note: String::new(),
            no_restamp: false,
        }
    }

    #[test]
    fn the_program_folder_is_the_id_in_the_folders_name() {
        for (folder, id) in [
            ("00000001", Some("00000001")),
            ("Bausteine_0000000c", Some("0000000c")),
            ("Bausteine", None),
            ("Blocks_2", None),
            ("", None),
        ] {
            assert_eq!(folder_id_of(folder), id, "{folder}");
        }
    }

    #[test]
    fn a_copy_that_fails_is_not_a_prepared_input() {
        let o = options(r"C:\S7Proj\plant", std::path::Path::new(r"C:\b\out"));
        let copies = Copies {
            imp: r"C:\w\imp",
            copy: r"C:\w\imp\x",
            bld: r"C:\w\imp\y",
            log: r"C:\w\imp\x.txt",
        };
        let (prepare, launcher) = guest_scripts(
            &o,
            &copies,
            r"C:\w\step7",
            r"C:\b\out",
            r"C:\w\imp\step7c\s7daemon-cli.exe",
        )
        .unwrap();
        // robocopy's own failures are 8 and up; below that a copy difference is not an error
        assert_eq!(
            prepare.matches("$LASTEXITCODE -ge 8").count(),
            2,
            "{prepare}"
        );
        assert!(
            prepare.contains(r"robocopy 'C:\S7Proj\plant' 'C:\w\imp\x' "),
            "{prepare}"
        );
        assert!(
            launcher.contains(r"--original 'C:\S7Proj\plant'"),
            "{launcher}"
        );
    }

    #[test]
    fn a_trailing_backslash_does_not_escape_the_argument() {
        assert_eq!(robocopy_path(r"C:\S7Proj\plant\"), r"C:\S7Proj\plant");
        assert_eq!(robocopy_path(r"C:\S7Proj\plant"), r"C:\S7Proj\plant");
        let o = options("C:\\S7Proj\\plant\\", std::path::Path::new("C:\\b\\out\\"));
        let copies = Copies {
            imp: "C:\\w\\imp",
            copy: "C:\\w\\imp\\x",
            bld: "C:\\w\\imp\\y",
            log: "C:\\w\\imp\\x.txt",
        };
        let (prepare, launcher) = guest_scripts(
            &o,
            &copies,
            "C:\\w\\step7",
            "C:\\b\\out\\",
            r"C:\w\imp\step7c\s7daemon-cli.exe",
        )
        .unwrap();
        assert!(
            prepare.contains("robocopy 'C:\\S7Proj\\plant' 'C:\\w\\imp\\x' "),
            "{prepare}"
        );
        // `C:\` stays as it is: as an argument of its own it escapes nothing
        assert!(
            launcher.contains("--original 'C:\\S7Proj\\plant'"),
            "{launcher}"
        );
        assert_eq!(robocopy_path(r"C:\"), r"C:");
    }

    #[test]
    fn other_goes_to_the_import_only_when_given() {
        let copies = Copies {
            imp: r"C:\w\imp",
            copy: r"C:\w\imp\x",
            bld: r"C:\w\imp\y",
            log: r"C:\w\imp\x.txt",
        };
        let mut o = options(r"C:\S7Proj\off", Path::new(r"C:\b\out"));
        let cli = r"C:\w\imp\step7c\s7daemon-cli.exe";
        let (_, plain) = guest_scripts(&o, &copies, r"C:\w\step7", r"C:\b\out", cli).unwrap();
        assert!(!plain.contains("--other"), "{plain}");
        o.other = Some(r"C:\S7Proj\upl\".into());
        let (prepare, launcher) =
            guest_scripts(&o, &copies, r"C:\w\step7", r"C:\b\out", cli).unwrap();
        assert!(
            launcher.contains(
                r"--original 'C:\S7Proj\off' --other 'C:\S7Proj\upl' --program-folder '00000001' 2>&1"
            ),
            "{launcher}"
        );
        // only read where it is: never copied, never part of the copy imported into
        assert!(!prepare.contains("upl"), "{prepare}");
        o.other_program = Some("S7 Program(2)".into());
        let (_, launcher) = guest_scripts(&o, &copies, r"C:\w\step7", r"C:\b\out", cli).unwrap();
        assert!(
            launcher.contains(
                r"--other 'C:\S7Proj\upl' --other-program 'S7 Program(2)' --program-folder '00000001' 2>&1"
            ),
            "{launcher}"
        );
    }

    /// A maintenance copies the previous import, not the original, and compiles patch.txt;
    /// the original stays the project failed blocks come back from.
    #[test]
    fn onto_copies_the_previous_import_and_compiles_the_patch() {
        let copies = Copies {
            imp: r"C:\w\imp",
            copy: r"C:\w\imp\m1imp",
            bld: r"C:\w\imp\m1bld",
            log: r"C:\w\imp\m1.txt",
        };
        let mut o = options(r"C:\S7Proj\orig", Path::new(r"C:\b\m1"));
        let (prepare, launcher) = guest_scripts(
            &o,
            &copies,
            r"C:\w\step7",
            r"C:\b\m1",
            r"C:\w\imp\step7c\s7daemon-cli.exe",
        )
        .unwrap();
        assert!(!launcher.contains("--order-file"), "{launcher}");
        assert!(
            prepare.contains(r"robocopy 'C:\S7Proj\orig' 'C:\w\imp\m1imp' "),
            "{prepare}"
        );
        o.onto = Some(r"C:\w\imp\plantimp\".into());
        let (prepare, launcher) = guest_scripts(
            &o,
            &copies,
            r"C:\w\step7",
            r"C:\b\m1",
            r"C:\w\imp\step7c\s7daemon-cli.exe",
        )
        .unwrap();
        assert!(
            prepare.contains(r"robocopy 'C:\w\imp\plantimp' 'C:\w\imp\m1imp' "),
            "{prepare}"
        );
        assert!(
            launcher.contains(r"& 'C:\w\imp\step7c\s7daemon-cli.exe' import-build --project 'C:\w\imp\m1imp' --build 'C:\w\imp\m1bld\00000001' --original 'C:\S7Proj\orig' --program-folder '00000001' --order-file 'patch.txt' 2>&1"),
            "{launcher}"
        );
        assert!(same_guest_path(r"c:\w\imp\M1imp\", copies.copy));
        assert!(!same_guest_path(r"C:\w\imp\plantimp", copies.copy));
    }

    /// The import runs as `s7daemon-cli import-build` in the run's transcript; the script is
    /// gone from its launcher.
    #[test]
    fn the_import_runs_as_s7daemon_cli() {
        let copies = Copies {
            imp: r"C:\w\imp",
            copy: r"C:\w\imp\m1imp",
            bld: r"C:\w\imp\m1bld",
            log: r"C:\w\imp\m1.txt",
        };
        let mut o = options(r"C:\S7Proj\orig\", Path::new(r"C:\b\m1"));
        o.onto = Some(r"C:\w\imp\plantimp".into());
        let cli = r"C:\w\imp\step7c\s7daemon-cli.exe";
        let (_prepare, launcher) =
            guest_scripts(&o, &copies, r"C:\w\step7", r"C:\b\m1", cli).unwrap();
        assert!(!launcher.contains("import_build.ps1"), "{launcher}");
        assert!(
            launcher.starts_with("Start-Transcript -Path 'C:\\w\\imp\\m1.txt' -Force")
                && launcher.ends_with("Stop-Transcript | Out-Null\r\n"),
            "{launcher}"
        );
        assert!(
            launcher.contains(r"& 'C:\w\imp\step7c\s7daemon-cli.exe' import-build --project 'C:\w\imp\m1imp' --build 'C:\w\imp\m1bld\00000001' --original 'C:\S7Proj\orig' --program-folder '00000001' --order-file 'patch.txt' 2>&1"),
            "{launcher}"
        );
    }

    #[test]
    fn onto_needs_the_builds_patch() {
        let dir = std::env::temp_dir().join(format!("sclb-onto-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("00000001")).unwrap();
        let mut o = options(r"C:\S7Proj\orig", &dir);
        assert!(check(&o).is_ok());
        o.onto = Some(r"C:\w\imp\plantimp".into());
        let err = check(&o).unwrap_err();
        assert!(err.contains("--patch BASE"), "{err}");
        std::fs::write(dir.join("00000001/patch.txt"), "FC1\tcopy\r\n").unwrap();
        assert!(check(&o).is_ok());
        o.other = Some(r"C:\S7Proj\upl".into());
        assert!(check_onto(&o).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn other_must_fit_the_build() {
        let merged = "# sclbench merge build\r\nUDT1\tcopy\r\nFC2\tcopy-other\r\nFC3\tdrop\r\n";
        let plain = "UDT1\tcopy\r\nFC2\tfc2.scl\r\nFB3\tgenerate\r\n";
        // a merged build that takes FC2 from the upload as lifted SCL and drops nothing: a failed
        // source's block comes back from the upload, which only -Other names
        let merged_scl = "# sclbench merge build: verbs copy, copy-other, generate-other, library, drop\r\nUDT1\tcopy\r\nFC2\tfc2.scl\r\n";
        // order.txt, --other given, accepted
        let cases: &[(&str, bool, bool)] = &[
            (merged, true, true),
            (merged, false, false),
            (merged_scl, true, true),
            (merged_scl, false, false),
            (plain, false, true),
            (plain, true, false),
            (
                "UDT3\tudt3.awl\r\nFC211\tfc211.scl\r\nUDT3\tdrop\r\n",
                false,
                true,
            ),
            ("FB4\tgenerate-other\n", true, true),
            ("FB4\tgenerate-other\n", false, false),
            ("", false, true),
        ];
        for &(order, other, ok) in cases {
            assert_eq!(
                other_fits(order, other).is_ok(),
                ok,
                "{order:?} other={other}"
            );
        }
        let err = other_fits(merged, false).unwrap_err();
        assert!(
            err.contains("1 order.txt lines") && err.contains("FC2 copy-other"),
            "{err}"
        );
    }

    #[test]
    fn the_check_reads_the_builds_order_file() {
        let dir = std::env::temp_dir().join(format!("sclb-other-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("00000001")).unwrap();
        let mut o = options(r"C:\S7Proj\off", &dir);
        // no order.txt: the import names it, unless --other asks for a merged build
        assert!(check_other(&o).is_ok());
        o.other = Some(r"C:\S7Proj\upl".into());
        assert!(check_other(&o).is_err());
        std::fs::write(dir.join("00000001/order.txt"), "FC1\tcopy-other\r\n").unwrap();
        assert!(check_other(&o).is_ok());
        o.other = None;
        assert!(check_other(&o).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn names_are_plain() {
        assert_eq!(default_name(Path::new("/x/Plant-bld")), "plantbld");
        // a folder named in another script keeps no letter: the copy still needs a name
        assert_eq!(
            default_name(Path::new("/x/\u{41f}\u{440}\u{43e}\u{435}\u{43a}\u{442}")),
            "build"
        );
        assert_eq!(default_name(Path::new("/")), "build");
        let long = default_name(Path::new(&format!("/x/{}", "a".repeat(40))));
        assert_eq!(long.len(), 24);
    }
}
