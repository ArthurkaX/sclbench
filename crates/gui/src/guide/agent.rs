//! Step 4, option B: the user's own agent. The project is drawn as a folder of
//! texts (`sclbench export`), the agent reads it and stores proposals with
//! `sclbench propose`; the window counts them as they arrive. The task text is
//! what the user copies into the agent: exact paths and commands, nothing
//! the agent has to guess.

use std::path::{Path, PathBuf};

/// Where the export folder goes by default: `<project>-export` beside the
/// project file, so that two projects in one folder do not share one.
pub(crate) fn default_export(store: &Path) -> PathBuf {
    let stem = store.file_stem().unwrap_or_default().to_string_lossy();
    store.with_file_name(format!("{stem}-export"))
}

/// `sclbench export STORE DIR`.
fn export_args(store: &Path, dir: &Path) -> Vec<String> {
    vec![
        "export".into(),
        store.display().to_string(),
        dir.display().to_string(),
    ]
}

/// The folder to draw into and the command that draws it, or why the
/// command would refuse.
pub(crate) fn prepare(store: &Path, dir: &Path) -> Result<Vec<String>, String> {
    match export_problem(dir) {
        Some(why) => Err(why),
        None => Ok(export_args(store, dir)),
    }
}

/// A folder that holds files of its own and is no earlier export: the
/// command would refuse it, so the card says so before.
fn export_problem(dir: &Path) -> Option<String> {
    let entries = std::fs::read_dir(dir).ok()?;
    let empty = entries.count() == 0;
    (!empty && !dir.join(".sclbench/export.toml").is_file()).then(|| {
        format!(
            "{} holds files of its own: choose an empty or a new folder",
            dir.display()
        )
    })
}

/// The task for an agent that can run commands and read files. The paths are
/// in double quotes (a plant folder may have spaces in it) and joined with
/// the platform's separator, so a Windows agent gets one spelling. `cli` is
/// the `sclbench` the window runs: on Windows it is rarely on `PATH`, so the
/// task names it whole unless it is the bare name.
pub(crate) fn task_text(store: &Path, dir: &Path, cli: &Path) -> String {
    let file = |name: &str| dir.join(name).display().to_string();
    let folder = |name: &str| format!("{}{}", file(name), std::path::MAIN_SEPARATOR);
    let (store, dir) = (store.display(), dir.display());
    let (index, blocks, calls) = (file("INDEX.md"), folder("blocks"), file("calls.md"));
    let (db, udt, symbols, io) = (
        folder("db"),
        folder("udt"),
        file("symbols.csv"),
        file("io.csv"),
    );
    // the bare name is found on PATH; a whole path is quoted and named
    let named = cli.parent().is_some_and(|p| !p.as_os_str().is_empty());
    let run = match named {
        true => format!("\"{}\"", cli.display()),
        false => "sclbench".to_owned(),
    };
    let where_ = match (named, cfg!(windows)) {
        (false, _) => String::new(),
        (true, false) => format!(
            "The program is {}; it need not be on PATH.\n",
            cli.display()
        ),
        (true, true) => format!(
            "The program is {}; it need not be on PATH (in PowerShell put & before it: & {run} propose ...).\n",
            cli.display()
        ),
    };
    format!(
        "Name the variables of a PLC project.\n\
         \n\
         The project is the read-only folder \"{dir}\". Read its files; do not edit them.\n\
         - \"{index}\" says what lies where, how many variables of each block are still unnamed, and the order to work in (blocks called by others first).\n\
         - \"{blocks}\" holds each block as SCL (or STL when it was not reconstructed). A variable still called IN0, STAT3 and the like has no name yet: those are yours. A member of a nested STRUCT is named by its full dotted path, for example STAT1 inside STAT0 is \"STAT0.STAT1\".\n\
         - \"{calls}\" lists who calls each block and with which actual parameters: the best evidence for a parameter's name.\n\
         - \"{db}\", \"{udt}\", \"{symbols}\" and \"{io}\" hold data blocks, types, the symbols and the IO list.\n\
         \n\
         Propose names in batches of about ten, as soon as the code shows what a variable is. Write a JSON file, an array of\n\
         {{\"block\": \"FB10\", \"var\": \"STAT3\", \"name\": \"MotorSpeedSp\", \"comment\": \"speed setpoint, rpm\", \"why\": \"FB11 passes SpeedSetpoint into it\"}}\n\
         and save it as NAMES.json in your own working folder (the project folder above is read-only), then store it with\n\
         \n\
         {run} propose \"{store}\" --file NAMES.json\n\
         \n\
         {where_}\
         Add --dry-run first to check the names without storing them. A name must be an S7-SCL identifier of up to 24 characters, not a keyword or an address, and unique in its block; a refused entry is listed with its reason. Leave out a variable whose purpose the code does not show: no guess.\n\
         The folder is drawn again after each propose, so what you proposed shows in the code with a // proposed mark. Names are only proposals: the owner of the project accepts them.\n"
    )
}

/// How many proposals wait in the project file; `None` when it cannot be read
/// (the card then keeps the last count). A count reads no row.
pub(crate) fn count_waiting(store: &Path) -> Option<usize> {
    sclbench_db::Store::open(store).ok()?.count_proposed().ok()
}

/// The line under the counter: how many proposals the store holds now.
pub(crate) fn counter(waiting: usize, at_start: usize) -> String {
    let new = waiting.saturating_sub(at_start);
    match (waiting, new) {
        (0, _) => "no proposals yet".to_owned(),
        (n, 0) => format!("{n} proposals wait (none new since this step opened)"),
        (n, new) => format!("{n} proposals wait, {new} new since this step opened"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_export_sits_beside_the_project_file() {
        assert_eq!(
            default_export(Path::new("/data/Plant.sclb")),
            PathBuf::from("/data/Plant-export")
        );
        assert_eq!(
            export_args(Path::new("/d/P.sclb"), Path::new("/d/P-export")),
            ["export", "/d/P.sclb", "/d/P-export"]
        );
    }

    #[test]
    fn the_task_carries_the_exact_paths_and_command() {
        let text = task_text(
            Path::new("/d/P.sclb"),
            Path::new("/d/P-export"),
            Path::new("sclbench"),
        );
        for part in [
            "/d/P-export/INDEX.md",
            "/d/P-export/calls.md",
            "sclbench propose \"/d/P.sclb\" --file NAMES.json",
            "--dry-run",
            "NAMES.json in your own working folder",
            "\"var\": \"STAT3\"",
            "STAT1 inside STAT0 is \"STAT0.STAT1\"",
        ] {
            assert!(text.contains(part), "{part}\n{text}");
        }
    }

    /// A path with spaces stays one argument of the command the task gives.
    #[test]
    fn the_paths_of_the_task_are_quoted() {
        let text = task_text(
            Path::new("/d/My Plant/P.sclb"),
            Path::new("/d/My Plant/P-export"),
            Path::new("sclbench"),
        );
        for part in [
            "sclbench propose \"/d/My Plant/P.sclb\" --file NAMES.json",
            "the read-only folder \"/d/My Plant/P-export\"",
            "\"/d/My Plant/P-export/INDEX.md\"",
            "\"/d/My Plant/P-export/blocks/\"",
        ] {
            assert!(text.contains(part), "{part}\n{text}");
        }
    }

    /// The window's own `sclbench` is named whole: beside the GUI it is
    /// rarely on `PATH`. No shell tools are named: the agent has its own.
    #[test]
    fn the_task_names_the_program_it_runs() {
        let text = task_text(
            Path::new("/d/P.sclb"),
            Path::new("/d/P-export"),
            Path::new("/opt/sb/sclbench"),
        );
        assert!(
            text.contains("\"/opt/sb/sclbench\" propose \"/d/P.sclb\" --file NAMES.json"),
            "{text}"
        );
        assert!(text.contains("The program is /opt/sb/sclbench"), "{text}");
        assert!(!text.contains("grep"), "{text}");
    }

    #[test]
    fn a_folder_of_other_files_is_refused_before_the_command_is() {
        let dir = std::env::temp_dir().join(format!("sclbench-agent-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(export_problem(&dir), None);
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(export_problem(&dir), None);
        std::fs::write(dir.join("notes.txt"), "x").unwrap();
        assert!(export_problem(&dir).unwrap().contains("own"));
        std::fs::create_dir_all(dir.join(".sclbench")).unwrap();
        std::fs::write(dir.join(".sclbench/export.toml"), "").unwrap();
        assert_eq!(export_problem(&dir), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn proposals_in_the_file_are_counted() {
        let dir = std::env::temp_dir().join(format!("sclbench-count-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("p.sclb");
        assert_eq!(count_waiting(&file), None);
        let mut store = sclbench_db::Store::create(&file).unwrap();
        let var = sclbench_db::VarRef {
            program: "00000001".into(),
            block: "FB1".into(),
            var: "STAT1".into(),
        };
        let new = sclbench_db::NewName {
            var: &var,
            name: "Speed",
            comment: "",
            why: "",
            source: sclbench_db::NameSource::Agent,
            data_type: "",
        };
        store.propose(&new).unwrap();
        drop(store);
        assert_eq!(count_waiting(&file), Some(1));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_counter_tells_new_from_old() {
        assert_eq!(counter(0, 0), "no proposals yet");
        assert!(counter(5, 5).contains("none new"));
        assert_eq!(
            counter(12, 5),
            "12 proposals wait, 7 new since this step opened"
        );
    }
}
