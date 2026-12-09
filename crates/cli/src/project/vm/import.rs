//! `sclbench vm import`: a build imported into a copy of the original project in STEP 7
//! (`tools/step7/import_build.ps1`), the summary fetched and, with `--record`, put in the run ledger.

use super::guest::quote;
use super::markers;
use super::share::{StagedShare, cleanup_share};
use super::site::{Context, Results, Spec};
use crate::project::build::{IMPORT_RESULT, merge::MERGED_MARK};
use std::path::{Path, PathBuf};

pub struct Options {
    /// Guest path of the original project folder.
    pub original: String,
    /// Host folder holding the build's block folder (`NAME/00000001`).
    pub build: PathBuf,
    /// Guest path of the other project of a merged build (`sclbench merge build`): the upload,
    /// `original` being the offline project. `import_build.ps1 -Other`.
    pub other: Option<String>,
    /// `import_build.ps1 -OtherProgram`: the S7 program's name in `other`.
    pub other_program: Option<String>,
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
        // an older import_build.ps1 counted not every block it recorded as failed
        failed: n("failed").max(failed_blocks.len() as u64),
        kept: n("kept"),
        failed_blocks,
        error: v["error"].as_str().unwrap_or("").to_string(),
    })
}

/// The `order.txt` verbs only a merged build writes: they take blocks from the other project.
const OTHER_VERBS: [&str; 3] = ["copy-other", "generate-other", "drop"];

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
            "--other: the build's order.txt has no copy-other, generate-other or drop line (not a merged build)"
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

/// The guest command that copies the inputs, and the launcher that runs the import.
fn guest_scripts(
    options: &Options,
    copies: &Copies<'_>,
    scripts: &str,
    build_guest: &str,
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
    let prepare = format!(
        "$ErrorActionPreference='Stop'; New-Item -ItemType Directory -Force {step_q} | Out-Null; \
         Copy-Item ({scripts_q}+'\\*') ({step_q}+'\\') -Force; \
         if (!(Test-Path {orig_q})) {{ throw 'no project to copy at ' + {orig_q} }}; \
         Remove-Item {copy_q},{bld_q},{log_q} -Recurse -Force -EA 0; \
         robocopy {orig_q} {copy_q} /E /NFL /NDL /NJH /NJS | Out-Null; \
         if ($LASTEXITCODE -ge 8) {{ throw 'robocopy of the original answered ' + $LASTEXITCODE }}; \
         robocopy {build_q} {bld_q} /E /NFL /NDL /NJH /NJS | Out-Null; \
         if ($LASTEXITCODE -ge 8) {{ throw 'robocopy of the build answered ' + $LASTEXITCODE }}; \
         if (!(Test-Path ({bld_q}+'\\'+{folder_q}))) {{ throw 'no folder ' + {folder_q} + ' in the build' }}; 'prepared'",
        step_q = quote(&format!("{imp}\\step7c"))?,
        scripts_q = quote(scripts)?,
        orig_q = quote(&orig)?,
        copy_q = quote(copy)?,
        bld_q = quote(bld)?,
        log_q = quote(log)?,
        build_q = quote(&build)?,
        folder_q = quote(folder)?,
    );
    let launcher = format!(
        "Start-Transcript -Path {log} -Force | Out-Null\r\ntry {{ & {script} -Project {copy} -Build {build} -Original {orig}{other}{order} }} catch {{ \"EXC $_\"; $_.ScriptStackTrace }}\r\nStop-Transcript | Out-Null\r\n",
        log = quote(log)?,
        script = quote(&format!("{imp}\\step7c\\import_build.ps1"))?,
        copy = quote(copy)?,
        build = quote(&format!("{bld}\\{folder}"))?,
        orig = quote(&robocopy_path(&options.original))?,
        other = other_args(options)?,
        order = match options.onto {
            Some(_) => format!(" -OrderFile {}", quote(order_file(options))?),
            None => String::new(),
        },
    );
    Ok((prepare, launcher))
}

/// ` -Other 'DIR' [-OtherProgram 'P']` of a merged build; the other project is opened where it
/// is, as the original is, and only read.
fn other_args(options: &Options) -> Result<String, String> {
    let mut args = String::new();
    if let Some(other) = &options.other {
        args += &format!(" -Other {}", quote(&robocopy_path(other))?);
    }
    if let Some(program) = &options.other_program {
        args += &format!(" -OtherProgram {}", quote(program)?);
    }
    Ok(args)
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
    let name = options
        .name
        .clone()
        .unwrap_or_else(|| default_name(&options.build));
    if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Err("--name: letters and digits only".into());
    }
    let (imp, folder) = (format!("{}\\imp", cfg.work_guest), &options.folder);
    let (copy, bld, log) = (
        format!("{imp}\\{name}imp"),
        format!("{imp}\\{name}bld"),
        format!("{imp}\\{name}.txt"),
    );
    // the copy is removed first: onto itself it would take the previous import with it
    if let Some(onto) = options
        .onto
        .as_deref()
        .filter(|o| same_guest_path(o, &copy))
    {
        return Err(format!(
            "--onto {onto} is where this import's copy goes: give another --name (or build into another folder)"
        ));
    }
    if let Some(dir) = &options.fetch {
        empty_folder(dir)?;
    }
    let staged_build = cx.site.stage_build(cfg, &options.build, &name)?;
    let mut staged = StagedShare::new(staged_build.shared_root);
    if let Some(dir) = staged_build.staged_dir {
        staged.record_dir(dir);
    }
    let scripts = cx.site.put_scripts(cfg)?;
    let copies = Copies {
        imp: &imp,
        copy: &copy,
        bld: &bld,
        log: &log,
    };
    let (prepare, launcher) = guest_scripts(options, &copies, &scripts, &staged_build.guest_path)?;
    let tag = format!("import-{name}");
    let summary_path = format!("{bld}\\{folder}\\import.json");
    let stale = [log.clone(), summary_path.clone()];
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
        end_pattern: &markers::IMPORT.end_pattern(),
        prepare: &prepare,
        tag: &tag,
        results,
    };
    // the prepare command ends with 'prepared'; job::run checks only the launch, so check it here first
    let prepared = cx
        .guest
        .exec(spec.prepare, std::time::Duration::from_secs(3600))?;
    // the marker on a line of its own: a module's word before it does not fail the step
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
    staged.record_rel_file(format!("vm-in/launcher-{tag}.ps1"));
    let got = cx.site.fetch(cx, &results.files(), &options.out)?;
    for path in &got {
        if let Some(file_name) = path.file_name() {
            staged.record_rel_file(Path::new("vm-out").join(file_name));
        }
    }
    let json = got
        .iter()
        .find(|p| p.ends_with(&json_name))
        .ok_or("the import wrote no import.json (see the transcript in --out)")?;
    let summary = parse_summary(&std::fs::read_to_string(json).map_err(|e| e.to_string())?)?;
    if summary.error.is_empty() {
        keep_with_build(json, &options.build.join(folder));
    }
    let host = match &options.fetch {
        Some(dir) => {
            let fetched = cx
                .site
                .fetch_project(cx, &copy, &format!("{name}imp"), dir)?;
            staged.record_rel_dir(format!("vm-out/{name}imp"));
            Some(fetched)
        }
        None => None,
    };
    if !options.keep_share {
        cleanup_share(&staged);
    }
    Ok(Done {
        name,
        summary,
        json: json.clone(),
        guest: copy,
        host,
    })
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
    }
    println!("imported: {}", done.guest);
    if let Some(host) = &done.host {
        println!("fetched: {}", host.display());
    }
    println!("summary: {}", done.json.display());
    super::record(options.record.as_deref(), &done.json, &options.note)?;
    // the script stopped before (or while) importing: the copy fetched is not the build's
    if summary.error.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "the import stopped in the guest: {}",
            summary.error
        ))
    }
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
    fn summary_reads_counts_and_failed_blocks() {
        let s = parse_summary(r#"{"compiled":180,"failed":1,"kept":42,"blocks":[{"item":"FC109","outcome":"failed"},{"item":"FC1","outcome":"compiled"}]}"#).unwrap();
        assert_eq!((s.compiled, s.failed, s.kept), (180, 1, 42));
        assert_eq!(s.failed_blocks, ["FC109"]);
        assert!(parse_summary("not json").is_err());
        // a block failed in the list but not in the count (an older import_build.ps1)
        let s = parse_summary(
            r#"{"compiled":3,"failed":0,"blocks":[{"item":"FB3","outcome":"failed"}]}"#,
        )
        .unwrap();
        assert_eq!((s.failed, s.failed_blocks.len()), (1, 1));
    }

    /// Every block `import_build.ps1` records as failed is counted in `failed`, which its exit
    /// code and the summary's verdict follow: a Standard Library copy and a put-back that failed
    /// were recorded only (the block put back is removed first, so the project lacked it).
    #[test]
    fn the_script_counts_every_failed_block() {
        let script = include_str!("../../../../../tools/step7/import_build.ps1");
        let recorded: Vec<&str> = script
            .lines()
            .filter(|l| l.contains("Record-Block $name 'failed'"))
            .collect();
        assert!(recorded.len() >= 7, "{recorded:?}");
        for line in recorded {
            let before = &line[..line.find("Record-Block $name 'failed'").unwrap_or(0)];
            let statement = before.rsplit(['{', '}']).next().unwrap_or(before);
            assert!(
                statement.contains("failed += $name")
                    || line.trim() == "Record-Block $name 'failed' $failNote",
                "{line}"
            );
        }
    }

    fn options(original: &str, build: &std::path::Path) -> Options {
        Options {
            original: original.into(),
            build: build.into(),
            other: None,
            other_program: None,
            onto: None,
            folder: "00000001".into(),
            name: None,
            out: "/o".into(),
            fetch: None,
            keep_share: false,
            record: None,
            note: String::new(),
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
        let (prepare, launcher) = guest_scripts(&o, &copies, r"C:\w\step7", r"C:\b\out").unwrap();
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
            launcher.contains(r"-Original 'C:\S7Proj\plant'"),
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
        let (prepare, launcher) =
            guest_scripts(&o, &copies, "C:\\w\\step7", "C:\\b\\out\\").unwrap();
        assert!(
            prepare.contains("robocopy 'C:\\S7Proj\\plant' 'C:\\w\\imp\\x' "),
            "{prepare}"
        );
        // `C:\` stays as it is: as an argument of its own it escapes nothing
        assert!(
            launcher.contains("-Original 'C:\\S7Proj\\plant'"),
            "{launcher}"
        );
        assert_eq!(robocopy_path(r"C:\"), r"C:");
    }

    #[test]
    fn other_goes_to_the_launcher_only_when_given() {
        let copies = Copies {
            imp: r"C:\w\imp",
            copy: r"C:\w\imp\x",
            bld: r"C:\w\imp\y",
            log: r"C:\w\imp\x.txt",
        };
        let mut o = options(r"C:\S7Proj\off", Path::new(r"C:\b\out"));
        let (_, plain) = guest_scripts(&o, &copies, r"C:\w\step7", r"C:\b\out").unwrap();
        assert!(!plain.contains("-Other"), "{plain}");
        o.other = Some(r"C:\S7Proj\upl\".into());
        let (prepare, launcher) = guest_scripts(&o, &copies, r"C:\w\step7", r"C:\b\out").unwrap();
        assert!(
            launcher.contains(r"-Original 'C:\S7Proj\off' -Other 'C:\S7Proj\upl' }"),
            "{launcher}"
        );
        // only read where it is: never copied, never part of the copy imported into
        assert!(!prepare.contains("upl"), "{prepare}");
        o.other_program = Some("S7 Program(2)".into());
        let (_, launcher) = guest_scripts(&o, &copies, r"C:\w\step7", r"C:\b\out").unwrap();
        assert!(
            launcher.contains(r"-Other 'C:\S7Proj\upl' -OtherProgram 'S7 Program(2)' }"),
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
        let (prepare, launcher) = guest_scripts(&o, &copies, r"C:\w\step7", r"C:\b\m1").unwrap();
        assert!(!launcher.contains("-OrderFile"), "{launcher}");
        assert!(
            prepare.contains(r"robocopy 'C:\S7Proj\orig' 'C:\w\imp\m1imp' "),
            "{prepare}"
        );
        o.onto = Some(r"C:\w\imp\plantimp\".into());
        let (prepare, launcher) = guest_scripts(&o, &copies, r"C:\w\step7", r"C:\b\m1").unwrap();
        assert!(
            prepare.contains(r"robocopy 'C:\w\imp\plantimp' 'C:\w\imp\m1imp' "),
            "{prepare}"
        );
        assert!(
            launcher.contains(r"-Project 'C:\w\imp\m1imp' -Build 'C:\w\imp\m1bld\00000001' -Original 'C:\S7Proj\orig' -OrderFile 'patch.txt' }"),
            "{launcher}"
        );
        assert!(same_guest_path(r"c:\w\imp\M1imp\", copies.copy));
        assert!(!same_guest_path(r"C:\w\imp\plantimp", copies.copy));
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
            err.contains("2 order.txt lines") && err.contains("FC2 copy-other"),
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
        assert_eq!(default_name(Path::new("/x/\u{41f}\u{440}\u{43e}\u{435}\u{43a}\u{442}")), "build");
        assert_eq!(default_name(Path::new("/")), "build");
        let long = default_name(Path::new(&format!("/x/{}", "a".repeat(40))));
        assert_eq!(long.len(), 24);
    }
}
