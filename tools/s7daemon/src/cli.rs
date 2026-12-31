//! The command line for agents and scripts, as cds-text-sync's `cts export|import|compare`: the
//! menu's code, JSON on stdout.
//!
//! ```text
//! s7daemon-cli export  --project PATH [--blocks FC1,FB2] [--sources S1,S2] [--symbols] [--program NAME] [--parent NAME]
//! s7daemon-cli import  --project PATH
//! s7daemon-cli compare --project PATH
//! s7daemon-cli status  --project PATH
//! s7daemon-cli commit  --project PATH [-m MESSAGE]
//! s7daemon-cli record-edits --project PATH
//!   [--sync DIR] [--resolve skip|disk|step7] [--text]
//! s7daemon-cli online-list --project PATH --out FILE [--program NAME] [--parent NAME] [--no-compare] [--only BLOCKS]
//! s7daemon-cli online-upload --project PATH --blocks FC12,DB3 --into NEW_DIR
//! ```

use crate::desktop::selection::ProgramRef;
use crate::desktop::title::ProjectRef;
use crate::ops::{self, Always, Guard, Report, Resolution};
use crate::progress::{self, Live};
use crate::step7::{ComSetup, Step7, Wanted};
use crate::sync::SyncDir;
use crate::sync::sync_folder;
use sclbench_link::lock::{Held, WriteLock, Writer};
use std::io::IsTerminal as _;

pub const USAGE: &str =
    "usage: s7daemon-cli export|import|compare|status|commit|record-edits --project PATH
  [--texts simatic|files]     export: STEP 7 (default), or eligible DB and UDT texts from files
  [--blocks FC1,FB2]           export: only these blocks
  [--sources S1,S2]            export: only these sources
  [--symbols]                  export: only the symbol table (view/<plc>/Symbols/Symbols.sdf)
  [--program NAME] [--parent NAME]
  [--resolve skip|disk|step7]  an item changed on both sides (default skip)
  [--force]                    import: overwrite a block defined by another source
  [--sync DIR]                 the sync folder (default: <project>-s7sync beside it)
  [-m MESSAGE]                 commit message
  [--text]                     text in place of JSON
record-edits: the edits queued for the linked .sclb (sclbench was not reachable) recorded now.
menu [--json] [--for manager|tray|front] [--choose KEY|id:N [--wait] [--dry-run]] [--script FILE]
       the daemon's menu rows, and a command chosen as a click would choose it.
Exit code 0: done; 1: done with errors, conflicts, refusals, or failed; 2: usage.
       s7daemon-cli write-build --sclb PLANT.sclb --build DIR --copy-to DIR …   (Windows: a build
       of sclbench written into a new copy of the original; its own usage without options)
       s7daemon-cli import-build --project COPY --build PLC [--original ORIG] [--other U
       [--other-program P]] [--order-file F]   (Windows: a build imported into a copy;
       its own usage without options)
       s7daemon-cli online-list --project PATH --out FILE [--program NAME] [--parent NAME] [--no-compare] [--only BLOCKS]
       s7daemon-cli online-upload --project PATH --blocks FC12,DB3 --into NEW_DIR
         (Windows: the CPU's blocks beside the offline project's; upload into a new scratch copy)
       s7daemon-cli plcsim-smoke --project DIR --out LOG [--seconds N] [--program-path P]
       [--template DIR] [--iface N] [--keep] [--test-abort BLOCK]
       s7daemon-cli plcsim-diag --project DIR --out FILE [--program-path P]
         (Windows: PLCSIM smoke test and its diagnostic buffer over s7com32.exe)
       s7daemon-cli open-editor --project DIR (--block NAME | --source NAME) [--program P]
         (Windows: open a block or source in STEP 7's editor in a one-shot s7com32.exe)
       s7daemon-cli name-block --project PATH --block BLOCK [--backup BACKUP]
       [--folder ID] [--sclbench PATH] [--all-sure] [--take PATH]... [--expect HASH]
       [--allow-callers] [--dry-run] [--json]
         (names and comments a taken block's backup kept: listed, or written with --expect)
       s7daemon-cli keep-original --sclb PLANT.sclb --block FC100 [--reason T] [--plc ID] [--dry-run] [--text]
         (put the stored original into the written copy, cut its source unit, record the keep)
       s7daemon-cli tia list | blocks [--pid N] [--program ID] | export --into NEW_DIR [--pid N] [--program ID] [NAME...] [--json]
         (read-only TIA Portal Openness helper over s7tia.exe)";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Args {
    pub command: String,
    pub project: String,
    pub sync: Option<String>,
    pub blocks: Vec<String>,
    pub sources: Vec<String>,
    pub symbols: bool,
    pub program: Option<String>,
    pub parent: Option<String>,
    pub resolve: Resolution,
    pub force: bool,
    pub message: Option<String>,
    pub text: bool,
    pub texts: crate::config::Texts,
}

pub const COMMANDS: [&str; 6] = [
    "export",
    "import",
    "compare",
    "status",
    "commit",
    "record-edits",
];

/// The programs a command runs besides STEP 7.
pub struct Tools {
    pub git: String,
    /// sclbench.exe, for a sync folder linked to a `.sclb` (`ops::sclb`); why not, when absent.
    pub sclbench: Result<std::path::PathBuf, String>,
}

impl Tools {
    /// git, and sclbench beside this program (the pack's layout).
    pub fn beside_exe(git: &str) -> Tools {
        let name = if cfg!(windows) {
            "sclbench.exe"
        } else {
            "sclbench"
        };
        let exe = std::env::current_exe()
            .ok()
            .and_then(|e| Some(e.parent()?.join(name)))
            .filter(|p| p.is_file());
        Tools {
            git: git.into(),
            sclbench: exe.ok_or_else(|| format!("{name} not beside s7daemon-cli")),
        }
    }
}

pub fn parse(args: &[String]) -> Result<Args, String> {
    let mut it = args.iter();
    let command = it.next().ok_or("no command")?.to_ascii_lowercase();
    if !COMMANDS.contains(&command.as_str()) {
        return Err(format!("unknown command {command:?}"));
    }
    let mut a = Args {
        command,
        project: String::new(),
        sync: None,
        blocks: Vec::new(),
        sources: Vec::new(),
        symbols: false,
        program: None,
        parent: None,
        resolve: Resolution::Skip,
        force: false,
        message: None,
        text: false,
        texts: Default::default(),
    };
    while let Some(flag) = it.next() {
        let mut value = || {
            it.next()
                .cloned()
                .ok_or_else(|| format!("{flag} needs a value"))
        };
        match flag.as_str() {
            "--project" => a.project = value()?,
            "--sync" => a.sync = Some(value()?),
            "--texts" => {
                if a.command != "export" {
                    return Err("--texts goes with export only".into());
                }
                a.texts = crate::config::Texts::parse(&value()?)?;
            }
            "--blocks" => {
                for b in value()?.split([',', ' ']).filter(|b| !b.is_empty()) {
                    a.blocks.push(crate::blocks::parse_block(b).ok_or_else(|| {
                        format!(
                            "{b}: not a block STEP 7 generates a source for (OB, FB, FC, DB, UDT)"
                        )
                    })?);
                }
            }
            "--sources" => {
                for s in value()?.split(',').map(str::trim).filter(|s| !s.is_empty()) {
                    a.sources.push(s.to_string());
                }
            }
            "--symbols" => a.symbols = true,
            "--program" => a.program = Some(value()?),
            "--parent" => a.parent = Some(value()?),
            "--resolve" => {
                a.resolve = match value()?.to_ascii_lowercase().as_str() {
                    "skip" => Resolution::Skip,
                    "disk" => Resolution::Disk,
                    "step7" => Resolution::Step7,
                    v => return Err(format!("--resolve {v}: skip, disk or step7")),
                }
            }
            "--force" => a.force = true,
            "-m" | "--message" => a.message = Some(value()?),
            "--text" => a.text = true,
            f => return Err(format!("unknown argument {f:?}")),
        }
    }
    if a.project.is_empty() {
        return Err("--project PATH is needed".into());
    }
    if a.selective() && a.command != "export" {
        return Err("--blocks / --sources / --symbols go with export only".into());
    }
    if a.force && a.command != "import" {
        return Err("--force goes with import only".into());
    }
    Ok(a)
}

impl Args {
    /// Only some items: blocks, sources or the symbol table named.
    fn selective(&self) -> bool {
        !self.blocks.is_empty() || !self.sources.is_empty() || self.symbols
    }
}

/// Runs a parsed command; the report, or why it could not run. `held` is the write-lock guard
/// when this run holds it; cleanup only runs with that proof.
pub fn run(
    a: &Args,
    s7: &mut dyn Step7,
    guard: &dyn Guard,
    tools: &Tools,
    held: Option<&Held>,
) -> Result<Report, String> {
    let project = ProjectRef::from_path(&a.project);
    let dir = match &a.sync {
        Some(d) => d.clone(),
        None => sync_folder(&project).ok_or("the project path has no parent folder")?,
    };
    let sync =
        SyncDir::new(std::path::Path::new(&dir), &tools.git).with_sclbench(tools.sclbench.clone());
    let path = project.path.clone().unwrap_or_default();
    if a.command != "status" || sync.git.is_repo() {
        sync.prepare(&path)?;
    }
    if a.command != "status"
        && let Some(held) = held
    {
        let gone = sync.clean_scratch(held);
        if !gone.is_empty() {
            crate::ops::sclbench_exe::daemon_log(&format!(
                "removed {} leftover scratch item(s): {}",
                gone.len(),
                gone.join(", ")
            ));
        }
    }
    if matches!(a.command.as_str(), "export" | "import" | "compare")
        && let Some(held) = held
        && let Ok(names) = s7.clean_temp_sources(&sync.scratch("cleanup"), held)
        && !names.is_empty()
    {
        crate::ops::sclbench_exe::daemon_log(&format!(
            "removed leftover temporary source(s): {}",
            names.join(", ")
        ));
    }
    let mut resolver = Always(a.resolve);
    match a.command.as_str() {
        "export" if !a.selective() => {
            ops::export_with_texts(&sync, &project, s7, &mut resolver, None, a.texts)
        }
        "export" => {
            let settings = sync.settings();
            let program = match (&a.program, settings.programs.len()) {
                (Some(name), _) => ProgramRef { name: name.clone(), parent: a.parent.clone().unwrap_or_default() },
                (None, 1) => settings
                    .programs
                    .values()
                    .next()
                    .cloned()
                    .ok_or_else(|| "no program in settings".to_string())?,
                (None, 0) => return Err("--blocks/--sources/--symbols: which S7 program? --program NAME (or export everything once)".into()),
                (None, _) => return Err("--blocks/--sources/--symbols: the project has several S7 programs: --program NAME [--parent NAME]".into()),
            };
            let mut only: Vec<Wanted> = a
                .blocks
                .iter()
                .map(|b| Wanted::block(program.clone(), b))
                .collect();
            only.extend(a.sources.iter().map(|s| Wanted::source(program.clone(), s)));
            if a.symbols {
                only.push(Wanted::symbols(program.clone()));
            }
            ops::export_with_texts(&sync, &project, s7, &mut resolver, Some(&only), a.texts)
        }
        "import" => ops::import(&sync, &project, s7, guard, &mut resolver, a.force),
        "compare" => ops::compare(&sync, &project, s7),
        "status" if !sync.git.is_repo() => Err(format!("{dir} is no sync folder yet: run export")),
        "status" => ops::status(&sync, &project),
        "commit" => {
            let msg = a
                .message
                .clone()
                .unwrap_or_else(|| format!("s7sync {}", crate::util::stamp()));
            ops::commit(&sync, &project, &msg)
        }
        "record-edits" => Ok(ops::record_pending(&sync, &project)),
        c => Err(format!("unknown command {c}")),
    }
}

/// The run's progress on stderr, one line written over, while it goes: only on a terminal, so
/// stdout (the JSON or text report) and a redirected stderr carry none of it.
fn show_progress(live: Live) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        use std::io::Write as _;
        let mut err = std::io::stderr();
        let mut last = String::new();
        let mut width = 0_usize;
        while !live.meter.is_finished() {
            let line = live.line();
            let line = line.strip_prefix("running: ").unwrap_or(&line).to_string();
            if line != last {
                let n = line.chars().count();
                let pad = width.saturating_sub(n);
                let _ = write!(err, "\r{line}{}", " ".repeat(pad));
                let _ = err.flush();
                width = n;
                last = line;
            }
            std::thread::sleep(std::time::Duration::from_millis(250));
        }
        if width > 0 {
            let _ = write!(err, "\r{}\r", " ".repeat(width));
            let _ = err.flush();
        }
    })
}

/// The commands that drive STEP 7: they take the session's write lock (SPEC gint 3.4), so that
/// the tray and this program never write at once.
pub fn writes_step7(command: &str) -> bool {
    matches!(command, "export" | "import" | "compare")
}

/// `run` under the write lock where the command drives STEP 7; refused with the holder's name
/// (`wait: s7daemon is writing plant`) while another writer holds it. Other commands that clean
/// (commit, record-edits) try the same lock once: if it is free they hold it and clean; if
/// another writer has it they skip cleanup and log who is writing, then run as before.
pub fn run_locked(
    a: &Args,
    s7: &mut dyn Step7,
    guard: &dyn Guard,
    tools: &Tools,
    lock: &WriteLock,
) -> Result<Report, String> {
    let name = ProjectRef::from_path(&a.project).name;
    let held = if writes_step7(&a.command) {
        Some(
            lock.take(&Writer::new("s7daemon-cli", &name))
                .map_err(|e| e.to_string())?,
        )
    } else if a.command != "status" {
        match lock.take(&Writer::new("s7daemon-cli", &name)) {
            Ok(held) => Some(held),
            Err(refused) => {
                crate::ops::sclbench_exe::daemon_log(&crate::sync::cleanup_skipped(&refused));
                None
            }
        }
    } else {
        None
    };
    run(a, s7, guard, tools, held.as_ref())
}

/// The write lock of `import-build` for `project`: taken, or, when the process that started
/// this program holds it (a local `sclbench vm import` runs `sclbench` → PowerShell →
/// `s7daemon-cli`, and the note names the parent's process id among `ancestors`), the holder's
/// lock is relied on and `watch` is given the lock to take when the parent is gone. A call by
/// hand has no writer among its ancestors and is refused as before.
fn import_lock(
    lock: &WriteLock,
    project: &str,
    ancestors: &[u32],
    watch: &dyn Fn(Writer),
) -> Result<Option<Held>, String> {
    let me = Writer::new("s7daemon-cli", project);
    match lock.take_or_parent(&me, ancestors) {
        Ok(sclbench_link::lock::Taken::Owned(held)) => Ok(Some(held)),
        Ok(sclbench_link::lock::Taken::Parent) => {
            watch(me);
            Ok(None)
        }
        Err(e) => Err(e.to_string()),
    }
}

/// Blocks until the holder (`sclbench vm import`) lets the lock go or its process ends, takes
/// the lock for `me` and holds it until this process ends: the parent's death does not leave
/// the import unwatched. A Windows mutex the holder died with is taken as abandoned at once.
fn hold_when_released(me: Writer) {
    let lock = WriteLock::system();
    loop {
        if let Ok(held) = lock.take_waiting(&me) {
            let _held = held;
            loop {
                std::thread::park();
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(500));
    }
}

/// `import-build`: the import of a build under the write lock, the progress on stderr.
fn import_build(args: &[String], setup: &ComSetup, lock: &WriteLock) -> i32 {
    use crate::ops::import_build::cli;
    let project = match cli::parse(args) {
        Ok(req) => req.project,
        Err(e) => {
            eprintln!("s7daemon: {e}\n{}", cli::USAGE);
            return 2;
        }
    };
    // the one-shot helpers have no batch operations (every source would be NOT ADDED): the
    // import takes the session helper whatever `helper =` says for the rest
    let setup = &ComSetup {
        helper: crate::config::HelperKind::Rust,
        ..setup.clone()
    };
    if setup.session_helper().is_none() {
        eprintln!(
            "s7daemon: import-build needs the session helper {} beside s7daemon",
            s7com::protocol::HELPER_EXE
        );
        return 2;
    }
    let project = ProjectRef::from_path(&project.to_string_lossy());
    let _held = match import_lock(
        lock,
        &project.name,
        &sclbench_link::lock::parent_pids(),
        &|me| {
            let _ = std::thread::spawn(move || hold_when_released(me));
        },
    ) {
        Ok(held) => held,
        Err(e) => {
            eprintln!("s7daemon: {e}");
            return 2;
        }
    };
    let mut com = crate::step7::session::connect(setup.clone(), project);
    let live = Live::new("import-build");
    let shown = std::io::stderr()
        .is_terminal()
        .then(|| show_progress(live.clone()));
    let attached = progress::attach(live.meter.clone());
    let code = cli::main(args, &mut *com);
    drop(attached);
    if let Some(t) = shown {
        let _ = t.join();
    }
    code
}

/// Exit code matching JSON `ok`.
pub fn exit_code(r: &Report) -> i32 {
    if r.ok { 0 } else { 1 }
}

/// The whole command line: prints the result, gives the exit code.
pub fn main(args: &[String], setup: &ComSetup, tools: &Tools, guard: &dyn Guard) -> i32 {
    main_with(args, setup, tools, guard, &WriteLock::system())
}

/// `main` with the write lock given (a test's).
pub fn main_with(
    args: &[String],
    setup: &ComSetup,
    tools: &Tools,
    guard: &dyn Guard,
    lock: &WriteLock,
) -> i32 {
    use std::io::Write as _;
    if args.first().is_some_and(|a| a == "menu") {
        return crate::desktop::menu_cli::main(&args[1..]);
    }
    if args.first().is_some_and(|a| a == "tia") {
        return crate::step7::tia::cli::main(&args[1..]);
    }
    if args.first().is_some_and(|a| a == "import-build") {
        return import_build(&args[1..], setup, lock);
    }
    if args
        .first()
        .is_some_and(|a| a == "online-list" || a == "online-upload")
    {
        return crate::step7::online::main(args, setup, lock);
    }
    if args
        .first()
        .is_some_and(|a| a == "plcsim-smoke" || a == "plcsim-diag")
    {
        return crate::step7::plcsim::main(args, setup, lock);
    }
    if args.first().is_some_and(|a| a == "name-block") {
        #[cfg(windows)]
        let seen = Some(crate::desktop::win::look_seen());
        #[cfg(not(windows))]
        let seen: Option<crate::ops::write_build::checks::Seen> = None;
        return crate::ops::write_build::online_restore::names::cli_main_with(
            &args[1..],
            tools.sclbench.clone(),
            setup.clone(),
            seen.as_ref(),
            &|line| crate::ops::sclbench_exe::daemon_log(line),
        );
    }
    if args.first().is_some_and(|a| a == "keep-original") {
        return crate::ops::write_build::keep::cli_main_with(
            &args[1..],
            setup.clone(),
            tools.sclbench.clone(),
            &tools.git,
            lock,
        );
    }
    if args.first().is_some_and(|a| a == "open-editor") {
        let exe = setup
            .helpers
            .as_deref()
            .unwrap_or_else(|| std::path::Path::new("."))
            .join("s7com32.exe");
        return open_editor_cli(&args[1..], &exe);
    }
    let a = match parse(args) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("s7daemon: {e}\n{USAGE}");
            return 2;
        }
    };
    let mut com = crate::step7::session::connect(setup.clone(), ProjectRef::from_path(&a.project));
    let live = Live::new(&a.command);
    let shown = std::io::stderr()
        .is_terminal()
        .then(|| show_progress(live.clone()));
    let attached = progress::attach(live.meter.clone());
    let result = run_locked(&a, com.as_mut(), guard, tools, lock);
    drop(attached);
    if let Some(t) = shown {
        let _ = t.join();
    }
    let (out, code) = match result {
        Ok(r) => {
            let code = exit_code(&r);
            (if a.text { r.text() } else { r.json() }, code)
        }
        Err(e) if a.text => (format!("{} FAILED\n{e}\n", a.command), 1),
        Err(e) => (
            format!(
                "{{\"action\":{},\"ok\":false,\"error\":{}}}",
                crate::util::json_str(&a.command),
                crate::util::json_str(&e)
            ),
            1,
        ),
    };
    let mut so = std::io::stdout();
    let _ = writeln!(so, "{}", out.trim_end());
    let _ = so.flush();
    code
}

#[allow(clippy::type_complexity)]
fn parse_open_editor(
    args: &[String],
) -> Result<
    (
        std::path::PathBuf,
        Option<String>,
        String,
        s7com::protocol::EditKind,
    ),
    (String, i32),
> {
    let mut project: Option<std::path::PathBuf> = None;
    let mut program: Option<String> = None;
    let mut block: Option<String> = None;
    let mut source: Option<String> = None;
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        let mut next = || {
            i += 1;
            args.get(i)
                .cloned()
                .ok_or_else(|| (format!("missing value after {arg}"), 2))
        };
        match arg {
            "--project" => project = Some(std::path::PathBuf::from(next()?)),
            "--program" => program = Some(next()?),
            "--block" => block = Some(next()?),
            "--source" => source = Some(next()?),
            other => return Err((format!("unknown option {other}"), 2)),
        }
        i += 1;
    }
    let Some(project) = project else {
        return Err(("--project is required".into(), 2));
    };
    let (name, kind) = match (block, source) {
        (Some(b), None) => (b, s7com::protocol::EditKind::Block),
        (None, Some(s)) => (s, s7com::protocol::EditKind::Source),
        _ => return Err(("give exactly one of --block or --source".into(), 2)),
    };
    Ok((project, program, name, kind))
}

fn open_editor_cli(args: &[String], exe: &std::path::Path) -> i32 {
    let (project, program, name, kind) = match parse_open_editor(args) {
        Ok(v) => v,
        Err((e, code)) => {
            eprintln!("open-editor: {e}");
            return code;
        }
    };
    match crate::step7::session::open_editor(exe, &project, program.as_deref(), &name, kind) {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("open-editor: {e}");
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_editor_cli_parsing() {
        let s = |a: &[&str]| a.iter().map(|x| (*x).to_string()).collect::<Vec<_>>();
        let ok = [
            (
                s(&["--project", "C:\\p", "--block", "FC12"]),
                ("C:\\p", None, "FC12", s7com::protocol::EditKind::Block),
            ),
            (
                s(&["--project", "C:\\p", "--program", "S7", "--source", "main"]),
                (
                    "C:\\p",
                    Some("S7".into()),
                    "main",
                    s7com::protocol::EditKind::Source,
                ),
            ),
        ];
        for (args, (proj, prog, name, kind)) in ok {
            let got = parse_open_editor(&args).unwrap();
            assert_eq!(
                got,
                (std::path::PathBuf::from(proj), prog, name.into(), kind)
            );
        }
        let bad = [
            s(&[]),
            s(&["--project", "C:\\p"]),
            s(&["--project", "C:\\p", "--block", "FC1", "--source", "s"]),
            s(&["--project", "C:\\p", "--block"]),
            s(&["--project", "C:\\p", "--unknown"]),
        ];
        for args in bad {
            assert!(parse_open_editor(&args).is_err(), "{args:?}");
        }
    }

    fn args(s: &str) -> Vec<String> {
        s.split_whitespace().map(String::from).collect()
    }

    #[test]
    fn parsing() {
        let a = parse(&args(r"export --project C:\S7\plantA --blocks fc1,DB2 --sources plant,main --program S7_Prog --resolve step7")).unwrap();
        assert_eq!(a.command, "export");
        assert_eq!(a.texts, crate::config::Texts::Simatic);
        assert_eq!(
            parse(&args("export --project x --texts files"))
                .unwrap()
                .texts,
            crate::config::Texts::Files
        );
        assert!(parse(&args("export --project x --texts bad")).is_err());
        assert!(parse(&args("import --project x --texts files")).is_err());
        assert_eq!(a.project, r"C:\S7\plantA");
        assert_eq!(a.blocks, ["FC1", "DB2"]);
        assert_eq!(a.sources, ["plant", "main"]);
        assert_eq!(a.program.as_deref(), Some("S7_Prog"));
        assert_eq!(a.resolve, Resolution::Step7);
        assert!(!a.force);
        assert!(parse(&args("import --project x --force")).unwrap().force);
        assert!(parse(&args("export --project x --force")).is_err());
        assert!(parse(&args("status --project x --text")).unwrap().text);
        assert!(parse(&args("export")).unwrap_err().contains("--project"));
        assert!(parse(&args("import --project x --blocks FC1")).is_err());
        assert!(parse(&args("import --project x --sources plant")).is_err());
        assert!(
            parse(&args("export --project x --symbols"))
                .unwrap()
                .symbols
        );
        assert!(parse(&args("compare --project x --symbols")).is_err());
        assert!(parse(&args("export --project x --blocks SFC1")).is_err());
        assert!(parse(&args("frob --project x")).is_err());
        assert!(
            parse(&args("export --project"))
                .unwrap_err()
                .contains("needs a value")
        );
        assert!(parse(&args("export --project x --resolve maybe")).is_err());
        assert!(parse(&[]).is_err());
    }

    fn git() -> Tools {
        Tools {
            git: "git".into(),
            sclbench: Err("none".into()),
        }
    }

    /// A lock another writer holds, its note saying who.
    struct Taken;
    impl sclbench_link::lock::Mutex for Taken {
        fn try_lock(&self) -> std::io::Result<Option<Box<dyn std::any::Any>>> {
            Ok(None)
        }
    }

    #[test]
    fn a_second_writer_is_refused() {
        let dir = std::env::temp_dir().join(format!("s7daemon-cli-lock-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let note = dir.join("writing.txt");
        std::fs::write(&note, "s7daemon\tplant\n").unwrap();
        let lock = WriteLock::new(Box::new(Taken), note);
        let setup = ComSetup::default();
        // refused before STEP 7 or the sync folder is touched: exit 1, the holder named
        for command in ["export", "import", "compare"] {
            let a = parse(&args(&format!(
                r"{command} --project C:\S7\plant --sync {}",
                dir.join("sync").display()
            )))
            .unwrap();
            let mut com = crate::step7::Com {
                setup: setup.clone(),
                project: ProjectRef::from_path(&a.project),
            };
            let err = run_locked(&a, &mut com, &crate::ops::NoGuard, &git(), &lock).unwrap_err();
            assert_eq!(err, "wait: s7daemon is writing plant", "{command}");
        }
        assert!(!dir.join("sync").exists());
        assert!(!writes_step7("status") && !writes_step7("commit"));
        let code = main_with(
            &args(r"import --project C:\S7\plant"),
            &setup,
            &git(),
            &crate::ops::NoGuard,
            &lock,
        );
        assert_eq!(code, 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    struct Free;
    impl sclbench_link::lock::Mutex for Free {
        fn try_lock(&self) -> std::io::Result<Option<Box<dyn std::any::Any>>> {
            Ok(Some(Box::new(())))
        }
    }

    #[test]
    fn cleanup_is_skipped_without_the_write_lock_and_runs_with_it() {
        let dir =
            std::env::temp_dir().join(format!("s7daemon-cli-clean-{}", crate::util::unique()));
        let sync = dir.join("plant-s7sync");
        let scratch = sync.join(".git").join("s7sync").join("step7");
        std::fs::create_dir_all(&scratch).unwrap();
        let project = dir.join("plant");
        let project_s = project.display().to_string();
        std::fs::write(sync.join("s7sync.ini"), format!("project = {project_s}\n")).unwrap();
        let a = parse(&[
            "commit".into(),
            "--project".into(),
            project_s,
            "--sync".into(),
            sync.display().to_string(),
        ])
        .unwrap();
        let setup = ComSetup::default();
        let mut com = crate::step7::Com {
            setup: setup.clone(),
            project: ProjectRef::from_path(&a.project),
        };
        let tools = Tools {
            git: "false".into(),
            sclbench: Err("none".into()),
        };

        // another writer holds the lock: cleanup is skipped, the live scratch stays
        std::fs::write(scratch.join("left"), "x").unwrap();
        let note = dir.join("writing.txt");
        std::fs::write(&note, "s7daemon\tplant\n").unwrap();
        let busy = WriteLock::new(Box::new(Taken), note);
        let _ = run_locked(&a, &mut com, &crate::ops::NoGuard, &tools, &busy);
        assert!(scratch.join("left").exists());

        // the lock is free: this run takes it, cleans, and releases it
        let free = WriteLock::new(Box::new(Free), dir.join("free.txt"));
        let _ = run_locked(&a, &mut com, &crate::ops::NoGuard, &tools, &free);
        assert!(!scratch.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A lock another writer always holds.
    struct HeldElsewhere;
    impl sclbench_link::lock::Mutex for HeldElsewhere {
        fn try_lock(&self) -> std::io::Result<Option<Box<dyn std::any::Any>>> {
            Ok(None)
        }
    }

    #[test]
    fn import_lock_goes_on_under_a_parent_and_refuses_another_holder() {
        let dir =
            std::env::temp_dir().join(format!("s7daemon-cli-import-{}", crate::util::unique()));
        std::fs::create_dir_all(&dir).unwrap();
        let note = dir.join("writing.txt");
        std::fs::write(&note, "sclbench vm import\tplantimp\t4242\n").unwrap();
        let lock = WriteLock::new(Box::new(HeldElsewhere), note.clone());
        let watched = std::cell::RefCell::new(Vec::new());
        // sclbench vm import (4242) is the parent of PowerShell, the parent of this program
        let held = import_lock(&lock, "plantimp", &[4300, 4242], &|me| {
            watched.borrow_mut().push(me);
        })
        .unwrap();
        assert!(held.is_none());
        assert_eq!(
            watched.borrow().as_slice(),
            [Writer::new("s7daemon-cli", "plantimp")]
        );
        // a holder that is not an ancestor refuses, as a call by hand
        let err = import_lock(&lock, "plantimp", &[4300, 9999], &|_| unreachable!()).unwrap_err();
        assert_eq!(err, "wait: sclbench vm import is writing plantimp");
        // and a free lock is taken here
        let free = WriteLock::new(
            Box::new({
                struct Free;
                impl sclbench_link::lock::Mutex for Free {
                    fn try_lock(&self) -> std::io::Result<Option<Box<dyn std::any::Any>>> {
                        Ok(Some(Box::new(())))
                    }
                }
                Free
            }),
            dir.join("free.txt"),
        );
        let held = import_lock(&free, "plantimp", &[], &|_| unreachable!()).unwrap();
        assert!(held.is_some());
        drop(held);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ok_and_exit_code_agree() {
        let mut r = Report {
            action: "import",
            ok: true,
            ..Default::default()
        };
        assert_eq!(exit_code(&r), 0);
        assert!(r.json().contains("\"ok\":true"));
        r.ok = false;
        assert_eq!(exit_code(&r), 1);
        assert!(r.json().contains("\"ok\":false"));
    }
}
