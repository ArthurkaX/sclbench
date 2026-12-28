//! `s7daemon-cli online-list` and `online-upload`: the CPU's blocks beside the offline project
//! (the TSV `sclbench online compare --from` reads), and `Upload(1)` of chosen blocks into a
//! scratch copy made from the project and never the project itself. Both go through
//! `s7com32.exe` (`s7com::protocol`), which only reads the CPU: property reads and
//! `CompareOnlineOfflineEx`, and for an upload the copy project's online block `.Upload(1)`.
//! A test in `crates/cli/src/project/online.rs` reads this module and fails on a CPU write.

use crate::desktop::selection::ProgramRef;
use crate::desktop::title::ProjectRef;
use crate::step7::ComSetup;
use s7com::protocol::{OnlineCompare, OnlineList, OnlineProps};
use sclbench_link::lock::{WriteLock, Writer};
use std::io::Write as _;
use std::path::{Component, Path, PathBuf};

pub const MARKER: &str = s7com::rules::SCRATCH_MARKER;

pub const USAGE: &str =
    "usage: s7daemon-cli online-list --project PATH --out FILE [--program NAME] [--parent NAME] [--no-compare] [--only BLOCKS]
       s7daemon-cli online-upload --project PATH --blocks FC12,DB3 --into NEW_DIR [--program NAME] [--parent NAME]
  online-list    the CPU's blocks beside the offline project's, read-only, as the TSV
                 `sclbench online compare --from FILE` reads; --no-compare leaves out STEP 7's compare,
                 --only BLOCKS lists just those blocks, comma-separated (the single-block recheck after a take)
  online-upload  Upload(1) chosen blocks from the CPU into a scratch copy of the project;
                 --into must be outside the project and is made fresh (or reused only when this
                 command made it: it holds sclbench-scratch.txt)
Exit code 0: done; 1: failed; 2: usage.";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Args {
    pub command: String,
    pub project: String,
    pub out: Option<String>,
    pub program: Option<String>,
    pub parent: Option<String>,
    pub no_compare: bool,
    pub only: Vec<String>,
    pub blocks: Vec<String>,
    pub into: Option<String>,
}

/// Parses `online-list` / `online-upload`; the first argument is the command.
pub fn parse(args: &[String]) -> Result<Args, String> {
    let mut it = args.iter();
    let command = it.next().ok_or("no command")?.to_ascii_lowercase();
    if command != "online-list" && command != "online-upload" {
        return Err(format!("unknown online command {command:?}"));
    }
    let mut a = Args {
        command,
        project: String::new(),
        out: None,
        program: None,
        parent: None,
        no_compare: false,
        only: Vec::new(),
        blocks: Vec::new(),
        into: None,
    };
    while let Some(flag) = it.next() {
        let mut value = || {
            it.next()
                .cloned()
                .ok_or_else(|| format!("{flag} needs a value"))
        };
        match flag.as_str() {
            "--project" => a.project = value()?,
            "--out" => a.out = Some(value()?),
            "--program" => a.program = Some(value()?),
            "--parent" => a.parent = Some(value()?),
            "--no-compare" => a.no_compare = true,
            "--only" => {
                for b in value()?.split([',', ';', ' ']).filter(|b| !b.is_empty()) {
                    a.only.push(b.to_ascii_uppercase());
                }
            }
            "--blocks" | "--upload" => {
                for b in value()?.split([',', ';', ' ']).filter(|b| !b.is_empty()) {
                    a.blocks.push(b.to_ascii_uppercase());
                }
            }
            "--into" => a.into = Some(value()?),
            other => return Err(format!("unknown argument {other:?}")),
        }
    }
    if a.project.is_empty() {
        return Err("--project PATH is needed".into());
    }
    if a.parent.is_some() && a.program.is_none() {
        return Err("--parent goes with --program".into());
    }
    match a.command.as_str() {
        "online-list" => {
            if a.out.is_none() {
                return Err("online-list needs --out FILE".into());
            }
            if !a.blocks.is_empty() || a.into.is_some() {
                return Err("--blocks and --into go with online-upload only".into());
            }
        }
        "online-upload" => {
            if a.out.is_some() || a.no_compare || !a.only.is_empty() {
                return Err("--out, --no-compare and --only go with online-list only".into());
            }
            if a.blocks.is_empty() {
                return Err("online-upload needs --blocks FC12,DB3".into());
            }
            if a.into.is_none() {
                return Err("online-upload needs --into NEW_DIR".into());
            }
        }
        _ => unreachable!(),
    }
    Ok(a)
}

fn clean(text: &str) -> String {
    text.replace(['\t', '\r', '\n'], " ")
}

fn side(p: Option<&OnlineProps>) -> [String; 4] {
    match p {
        None => ["no".into(), String::new(), String::new(), String::new()],
        Some(p) => [
            "yes".into(),
            clean(&p.modified),
            p.size.map(|n| n.to_string()).unwrap_or_default(),
            clean(&p.language),
        ],
    }
}

/// The TSV in the format the PowerShell script wrote and `sclbench online compare --from`
/// reads: metadata lines, the header, one row per block.
pub fn format_listing(list: &OnlineList, listed: &str) -> String {
    let mut lines = vec![
        "# sclbench online-blocks 1".to_string(),
        format!("# project\t{}", clean(&list.project)),
        format!("# program\t{}", clean(&list.program)),
        format!(
            "# module_state\t{}",
            list.module_state
                .map(|n| n.to_string())
                .unwrap_or_default()
        ),
        format!("# listed\t{}", listed),
        "block\tcpu\tcpu_modified\tcpu_size\tcpu_language\toffline\toffline_modified\toffline_size\toffline_language\tstep7".to_string(),
    ];
    for row in &list.rows {
        let [cy, cm, cs, cl] = side(row.cpu.as_ref());
        let [oy, om, os, ol] = side(row.offline.as_ref());
        let step7 = match &row.step7 {
            None => String::new(),
            Some(OnlineCompare::Code(code)) => code.to_string(),
            Some(OnlineCompare::Error(error)) => format!("err: {}", clean(error)),
        };
        let cells = [cy, cm, cs, cl, oy, om, os, ol, step7];
        let mut line = vec![clean(&row.name)];
        line.extend(cells);
        lines.push(line.join("\t"));
    }
    lines.join("\r\n") + "\r\n"
}

/// A path as the command sees it: absolute, no `.` or `..`, no trailing separator.
pub fn absolute(path: &str) -> Result<PathBuf, String> {
    let p = Path::new(path);
    let abs = if p.is_absolute() {
        p.to_path_buf()
    } else {
        std::env::current_dir()
            .map_err(|e| format!("current folder: {e}"))?
            .join(p)
    };
    let mut out = PathBuf::new();
    for component in abs.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    Ok(out)
}

fn normalized_text(path: &Path) -> String {
    let text = path.to_string_lossy();
    if cfg!(windows) {
        text.replace('/', "\\")
            .trim_end_matches('\\')
            .to_ascii_lowercase()
    } else {
        text.trim_end_matches('/').to_string()
    }
}

/// `into` is the project itself or lies inside it.
pub fn inside_project(project: &Path, into: &Path) -> bool {
    let (p, i) = (normalized_text(project), normalized_text(into));
    if i == p {
        return true;
    }
    if cfg!(windows) {
        i.strip_prefix(&p)
            .is_some_and(|rest| rest.starts_with('\\'))
    } else {
        i.strip_prefix(&p).is_some_and(|rest| rest.starts_with('/'))
    }
}

fn copy_tree(src: &Path, dst: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dst).map_err(|e| format!("{}: {e}", dst.display()))?;
    let entries = std::fs::read_dir(src).map_err(|e| format!("{}: {e}", src.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("{}: {e}", src.display()))?;
        let from = entry.path();
        let to = dst.join(entry.file_name());
        let kind = entry
            .file_type()
            .map_err(|e| format!("{}: {e}", from.display()))?;
        if kind.is_dir() {
            copy_tree(&from, &to)?;
        } else if kind.is_file() {
            std::fs::copy(&from, &to)
                .map_err(|e| format!("{} -> {}: {e}", from.display(), to.display()))?;
        } else {
            return Err(format!(
                "{} is neither a file nor a folder: not copied",
                from.display()
            ));
        }
    }
    Ok(())
}

/// The scratch copy of `project` at `into`: refused inside the project or over a folder this
/// command did not make; made from the project when missing and marked with [`MARKER`].
/// Returns `true` when it made the copy, `false` when the marked copy already existed.
pub fn prepare_scratch(project: &Path, into: &Path) -> Result<bool, String> {
    if inside_project(project, into) {
        return Err(format!(
            "--into must be outside the project: {}",
            into.display()
        ));
    }
    if into.exists() {
        if into.join(MARKER).is_file() {
            return Ok(false);
        }
        return Err(format!(
            "{} exists and was not made by online-upload (no {MARKER}): give a new folder",
            into.display()
        ));
    }
    let stamp = chrono::Local::now().format("%Y-%m-%dT%H:%M:%S");
    let made = copy_tree(project, into).and_then(|()| {
        let text = format!(
            "scratch copy of {} made by s7daemon-cli online-upload {stamp}\r\n",
            project.display()
        );
        std::fs::write(into.join(MARKER), text).map_err(|e| format!("{}: {e}", into.display()))
    });
    if let Err(e) = made {
        let _ = std::fs::remove_dir_all(into);
        return Err(e);
    }
    Ok(true)
}

/// A scratch copy STEP 7 is to list or open: [`prepare_scratch`] and, on that copy only, the
/// `Global\Language` fix so `Projects.Add` accepts it. Returns the fix's line when changed.
pub fn prepare_listed_scratch(project: &Path, into: &Path) -> Result<Option<String>, String> {
    prepare_scratch(project, into)?;
    crate::step7::language::fix_copy(into)
}

/// A marked scratch copy of the upload project `upload` at `into`: the COM copy and the
/// merged-DB compile read that copy, never the upload folder itself (which stays read-only).
/// Refuses a destination inside the upload or over a folder this daemon did not make; returns
/// `true` when it made the copy, `false` when the marked copy already existed.
pub fn prepare_upload_scratch(upload: &Path, into: &Path) -> Result<bool, String> {
    if inside_project(upload, into) {
        return Err(format!(
            "the scratch copy must be outside the upload: {}",
            into.display()
        ));
    }
    if into.exists() {
        if into.join(MARKER).is_file() {
            crate::step7::language::fix_copy(into)?;
            return Ok(false);
        }
        return Err(format!(
            "{} exists and is not a scratch copy (no {MARKER}): give a new folder",
            into.display()
        ));
    }
    let stamp = chrono::Local::now().format("%Y-%m-%dT%H:%M:%S");
    let made = copy_tree(upload, into).and_then(|()| {
        let text = format!(
            "scratch copy of the upload {} made by s7daemon {stamp}\r\n",
            upload.display()
        );
        std::fs::write(into.join(MARKER), text).map_err(|e| format!("{}: {e}", into.display()))?;
        crate::step7::language::fix_copy(into).map(|_| ())
    });
    if let Err(e) = made {
        let _ = std::fs::remove_dir_all(into);
        return Err(e);
    }
    Ok(true)
}

/// The directory under a scratch copy that marks the blocks uploaded into it.
pub(crate) const UPLOADED: &str = ".s7daemon-uploaded";

/// Marks `block` as uploaded into `scratch` (written after a successful `online-upload`).
pub(crate) fn mark_uploaded(scratch: &Path, block: &str) {
    let dir = scratch.join(UPLOADED);
    if std::fs::create_dir_all(&dir).is_ok() {
        let _ = std::fs::write(dir.join(block.to_ascii_uppercase()), b"uploaded\n");
    }
}

/// Whether `scratch` already holds `block` uploaded from the CPU.
pub(crate) fn uploaded(scratch: &Path, block: &str) -> bool {
    scratch
        .join(UPLOADED)
        .join(block.to_ascii_uppercase())
        .is_file()
}

fn program_ref(a: &Args) -> Option<ProgramRef> {
    a.program.as_ref().map(|name| ProgramRef {
        name: name.clone(),
        parent: a.parent.clone().unwrap_or_default(),
    })
}

fn run_list(s7: &mut dyn crate::step7::Step7, a: &Args) -> Result<(), String> {
    let out = a.out.as_deref().ok_or("online-list needs --out FILE")?;
    let p = program_ref(a);
    let list = s7.online_list(p.as_ref(), a.no_compare, &a.only)?;
    let listed = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    let text = format_listing(&list, &listed);
    let out_path = absolute(out)?;
    if let Some(parent) = out_path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    std::fs::write(&out_path, text).map_err(|e| format!("{}: {e}", out_path.display()))?;
    println!("rows {}, compared {}", list.rows.len(), list.compared);
    println!("wrote {}", out_path.display());
    Ok(())
}

fn run_upload(s7: &mut dyn crate::step7::Step7, a: &Args, into: &Path) -> Result<(), String> {
    let p = program_ref(a);
    let into_text = into.display().to_string();
    let result = s7.online_upload(p.as_ref(), &a.blocks, into)?;
    let mut failed = false;
    for block in &result.blocks {
        match &block.done {
            s7com::protocol::Done::Ok(what) => println!("upload {} : {what}", block.name),
            s7com::protocol::Done::Error(why) => {
                failed = true;
                println!("upload {} : {why}", block.name);
            }
        }
    }
    println!("uploaded into {into_text}");
    if failed {
        Err("one or more blocks were not uploaded".into())
    } else {
        Ok(())
    }
}

fn dispatch(args: &[String], setup: &ComSetup, lock: &WriteLock) -> Result<(), (String, i32)> {
    let a = parse(args).map_err(|e| (format!("{e}\n{USAGE}"), 2))?;
    let project_path = absolute(&a.project).map_err(|e| (e, 1))?;
    let into = match &a.into {
        Some(into) => Some(absolute(into).map_err(|e| (e, 1))?),
        None => None,
    };
    let held = if a.command == "online-upload" {
        let name = ProjectRef::from_path(&project_path.to_string_lossy()).name;
        Some(
            lock.take(&Writer::new("s7daemon-cli online-upload", &name))
                .map_err(|e| (e.to_string(), 1))?,
        )
    } else {
        None
    };
    if let Some(into) = &into {
        prepare_listed_scratch(&project_path, into).map_err(|e| (e, 1))?;
    }
    let project = ProjectRef {
        name: project_path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default(),
        path: Some(project_path.display().to_string()),
        online: false,
    };
    // The online commands are s7com32's batch commands; use it whatever `helper =` says for
    // the sync's own operations, as `import-build` does.
    let setup = ComSetup {
        helper: crate::config::HelperKind::Rust,
        ..setup.clone()
    };
    if setup.session_helper().is_none() {
        return Err((
            format!(
                "{} needs the session helper {} beside it",
                a.command,
                s7com::protocol::HELPER_EXE
            ),
            2,
        ));
    }
    let mut com = crate::step7::session::connect(setup, project);
    // As the script did: a project STEP 7 does not list yet is put into the list
    // (`Projects.Add`, never a Remove) before the session opens it.
    com.list_project(&project_path).map_err(|e| (e, 1))?;
    match a.command.as_str() {
        "online-list" => run_list(com.as_mut(), &a),
        "online-upload" => {
            let into = into
                .as_ref()
                .ok_or_else(|| ("online-upload needs --into NEW_DIR".to_string(), 2))?;
            run_upload(com.as_mut(), &a, into)
        }
        _ => unreachable!(),
    }
    .map_err(|e| (e, 1))?;
    drop(held);
    Ok(())
}

/// Runs `online-list` or `online-upload` with the binary's streams; returns the exit code.
pub fn main(args: &[String], setup: &ComSetup, lock: &WriteLock) -> i32 {
    match dispatch(args, setup, lock) {
        Ok(()) => 0,
        Err((message, code)) => {
            let mut err = std::io::stderr();
            let _ = writeln!(err, "s7daemon: {message}");
            let _ = err.flush();
            code
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use s7com::protocol::OnlineRow;

    fn args(s: &str) -> Vec<String> {
        s.split_whitespace().map(String::from).collect()
    }

    #[test]
    fn parsing_both_commands() {
        let a = parse(&args(
            "online-list --project C:\\p --out x.tsv --program P1 --parent CPU --no-compare --only DB5,FC1",
        ))
        .unwrap();
        assert_eq!(a.command, "online-list");
        assert_eq!(a.out.as_deref(), Some("x.tsv"));
        assert!(a.no_compare);
        assert_eq!(a.only, ["DB5", "FC1"]);
        let a = parse(&args(
            "online-upload --project C:\\p --blocks fc12,db3 --into C:\\copy",
        ))
        .unwrap();
        assert_eq!(a.command, "online-upload");
        assert_eq!(a.blocks, ["FC12", "DB3"]);
        assert_eq!(a.into.as_deref(), Some("C:\\copy"));
        for bad in [
            "online-list --project p",
            "online-list --project p --out x --into y",
            "online-upload --project p --out x --blocks FC1 --into y",
            "online-upload --project p --blocks FC1",
            "online-upload --project p --into y",
            "online-list --project p --out x --parent CPU",
            "online-list --project p --out x --maybe",
            "online-upload --project p --blocks FC1 --into y --only DB5",
        ] {
            assert!(parse(&args(bad)).is_err(), "{bad}");
        }
    }

    #[test]
    fn the_tsv_has_the_ps1_columns_and_cells() {
        let list = OnlineList {
            project: r"C:\p".into(),
            program: r"C:\p\S7Prog".into(),
            module_state: Some(256),
            compared: 2,
            rows: vec![
                OnlineRow {
                    name: "FC1".into(),
                    cpu: Some(OnlineProps {
                        modified: "2026-12-10 12:15:28".into(),
                        size: Some(44),
                        language: "STL".into(),
                    }),
                    offline: Some(OnlineProps {
                        modified: "2026-12-10 12:17:03".into(),
                        size: Some(44),
                        language: "STL".into(),
                    }),
                    step7: Some(OnlineCompare::Code(1)),
                },
                OnlineRow {
                    name: "SFC1".into(),
                    cpu: Some(OnlineProps {
                        modified: "1994-11-02 11:13:22".into(),
                        size: None,
                        language: "STL".into(),
                    }),
                    offline: None,
                    step7: Some(OnlineCompare::Error("a\tb".into())),
                },
            ],
        };
        let text = format_listing(&list, "2026-12-15 20:00:00");
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines[0], "# sclbench online-blocks 1");
        assert_eq!(lines[3], "# module_state\t256");
        assert_eq!(
            lines[5],
            "block\tcpu\tcpu_modified\tcpu_size\tcpu_language\toffline\toffline_modified\toffline_size\toffline_language\tstep7"
        );
        assert_eq!(
            lines[6],
            "FC1\tyes\t2026-12-10 12:15:28\t44\tSTL\tyes\t2026-12-10 12:17:03\t44\tSTL\t1"
        );
        assert_eq!(
            lines[7],
            "SFC1\tyes\t1994-11-02 11:13:22\t\tSTL\tno\t\t\t\terr: a b"
        );
        assert!(text.ends_with("\r\n"));
        assert!(text.contains("\tno\t\t\t\t"));
    }

    #[test]
    fn scratch_is_outside_the_project_and_marked() {
        let root = std::env::temp_dir().join(format!("s7online-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let project = root.join("plant");
        std::fs::create_dir_all(project.join("Blocks")).unwrap();
        std::fs::write(project.join("plant.s7p"), b"p").unwrap();
        std::fs::write(project.join("Blocks").join("a.dat"), b"a").unwrap();

        let copy = root.join("scratch");
        assert!(inside_project(&project, &project));
        assert!(inside_project(&project, &project.join("inner")));
        assert!(!inside_project(&project, &copy));
        assert!(prepare_scratch(&project, &project.join("inner")).is_err());
        assert!(prepare_scratch(&project, &copy).unwrap());
        assert!(copy.join(MARKER).is_file());
        assert_eq!(
            std::fs::read(copy.join("Blocks").join("a.dat")).unwrap(),
            b"a"
        );
        // an existing marked copy is reused; an unmarked folder is refused
        assert!(!prepare_scratch(&project, &copy).unwrap());
        let other = root.join("other");
        std::fs::create_dir_all(&other).unwrap();
        let e = prepare_scratch(&project, &other).unwrap_err();
        assert!(e.contains("not made by online-upload"), "{e}");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn upload_scratch_is_outside_the_upload_and_marked() {
        let root = std::env::temp_dir().join(format!(
            "s7online-upload-{}-{}",
            std::process::id(),
            crate::util::unique()
        ));
        let upload = root.join("upl_PLC1");
        std::fs::create_dir_all(upload.join("S7Prog").join("Blocks")).unwrap();
        std::fs::write(upload.join("upl_PLC1.s7p"), b"p").unwrap();
        std::fs::write(upload.join("S7Prog").join("Blocks").join("a.dat"), b"a").unwrap();

        assert!(prepare_upload_scratch(&upload, &upload.join("inner")).is_err());
        assert!(!upload.join("inner").exists());
        let copy = root.join("scratch");
        assert!(prepare_upload_scratch(&upload, &copy).unwrap());
        assert!(copy.join(MARKER).is_file());
        assert_eq!(
            std::fs::read(copy.join("S7Prog").join("Blocks").join("a.dat")).unwrap(),
            b"a"
        );
        // the upload stays without the marker; reusing the marked copy changes nothing
        assert!(!upload.join(MARKER).exists());
        assert!(!prepare_upload_scratch(&upload, &copy).unwrap());
        let other = root.join("other");
        std::fs::create_dir_all(&other).unwrap();
        let e = prepare_upload_scratch(&upload, &other).unwrap_err();
        assert!(e.contains("not a scratch copy"), "{e}");
        assert!(!other.join(MARKER).exists());
        let _ = std::fs::remove_dir_all(&root);
    }
    #[test]
    fn listed_scratch_gets_an_installed_language_and_the_project_not() {
        let root = std::env::temp_dir().join(format!(
            "s7online-language-{}-{}",
            std::process::id(),
            crate::util::unique()
        ));
        let russian = b"0\r\n1049\r\n204\r\n1251\r\n866\r\n\xd0\xf3\xf1\xf1\xea\xe8\xe9 (\xd0\xee\xf1\xf1\xe8\xff)\r\n";
        let english = b"0\r\n1033\r\n0\r\n1252\r\n437\r\nEnglish (United States)\r\n";
        let project = root.join("plant");
        std::fs::create_dir_all(project.join("Global")).unwrap();
        std::fs::write(project.join("plant.s7p"), b"p").unwrap();
        std::fs::write(project.join("Global/Language"), russian).unwrap();
        let copy = root.join("scratch");
        let line = prepare_listed_scratch(&project, &copy).unwrap().unwrap();
        assert!(line.contains("starts with 1049"), "{line}");
        let bytes = std::fs::read(copy.join("Global/Language")).unwrap();
        assert!(bytes.starts_with(english));
        assert!(bytes.ends_with(russian));
        assert_eq!(
            std::fs::read(project.join("Global/Language")).unwrap(),
            russian
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn upload_scratch_gets_an_installed_language_and_the_upload_not() {
        let root = std::env::temp_dir().join(format!(
            "s7online-upload-language-{}-{}",
            std::process::id(),
            crate::util::unique()
        ));
        let russian = b"0\r\n1049\r\n204\r\n1251\r\n866\r\n\xd0\xf3\xf1\xf1\xea\xe8\xe9 (\xd0\xee\xf1\xf1\xe8\xff)\r\n";
        let english = b"0\r\n1033\r\n0\r\n1252\r\n437\r\nEnglish (United States)\r\n";
        let upload = root.join("upl_PLC1");
        std::fs::create_dir_all(upload.join("Global")).unwrap();
        std::fs::write(upload.join("upl_PLC1.s7p"), b"p").unwrap();
        std::fs::write(upload.join("Global/Language"), russian).unwrap();
        let copy = root.join("scratch");
        assert!(prepare_upload_scratch(&upload, &copy).unwrap());
        let bytes = std::fs::read(copy.join("Global/Language")).unwrap();
        assert!(bytes.starts_with(english));
        assert!(bytes.ends_with(russian));
        assert_eq!(
            std::fs::read(upload.join("Global/Language")).unwrap(),
            russian
        );
        let _ = std::fs::remove_dir_all(&root);
    }
}
