//! Step 6: the build folder for the user's own STEP 7 (`sclbench build`),
//! what it holds, the steps in SIMATIC Manager, and the HTML report.

use crate::sys::text::plural;
use sclbench_cli::project::platform::canonicalize;
use sclbench_db::{Run, RunKind, Verdict};
use std::path::{Path, PathBuf};

/// The folder a build goes to by default: `<stem>-build` beside the project
/// file (not the command's own `build/`, which two project files in one
/// folder would share). A build the ledger records elsewhere (a copied
/// store keeps its source's runs) never gives it.
pub fn build_dir(store: &Path) -> PathBuf {
    beside(store, "-build")
}

/// Whether `run` is a build that ended well into `dir` (by hand: a step of
/// the VM chain builds into the chain's own folder). Both paths existing:
/// canonicalised, so a relative path, `~` or a trailing slash is the same
/// folder as the absolute one the ledger recorded.
pub fn built_into(run: &Run, dir: &Path) -> bool {
    run.kind == RunKind::Build
        && run.verdict == Verdict::Ok
        && !run.args.split_whitespace().any(|a| a.starts_with("chain="))
        && out_of(&run.args).is_some_and(|out| same_dir(&out, dir))
}

/// Two paths that name the same folder: equal as written, or, when both
/// exist, equal once canonicalised (`.`/`..`, symlinks, trailing slashes).
fn same_dir(a: &Path, b: &Path) -> bool {
    if a == b {
        return true;
    }
    match (canonicalize(a), canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

/// The build folder a build run's args name, as `build` records them.
fn out_of(args: &str) -> Option<PathBuf> {
    sclbench_cli::project::build::recorded_out(args)
}

/// `<stem>-report.html` beside the project file.
pub fn report_file(store: &Path) -> PathBuf {
    beside(store, "-report.html")
}

fn beside(store: &Path, suffix: &str) -> PathBuf {
    let stem = store
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "project".into());
    store
        .parent()
        .unwrap_or(Path::new("."))
        .join(format!("{stem}{suffix}"))
}

pub fn build_args(store: &Path, dir: &Path) -> Vec<String> {
    vec![
        "build".into(),
        store.display().to_string(),
        dir.display().to_string(),
    ]
}

pub fn report_args(store: &Path, file: &Path) -> Vec<String> {
    vec![
        "report".into(),
        store.display().to_string(),
        "--out".into(),
        file.display().to_string(),
    ]
}

/// What one PLC's folder of a build holds.
#[derive(Default, PartialEq, Eq, Debug)]
pub struct PlcFiles {
    pub dir: PathBuf,
    pub symbols: bool,
    /// SCL sources: the reconstructed FCs and FBs.
    pub scl: usize,
    /// DB and UDT sources.
    pub awl: usize,
    /// Lines of order.txt by what they ask for.
    pub order: Order,
}

#[derive(Default, PartialEq, Eq, Debug)]
pub struct Order {
    /// A source to compile.
    pub compile: usize,
    /// A block kept as the project holds it.
    pub copy: usize,
    /// A block held without its declarations: its generated source first.
    pub generate: usize,
    /// A block taken from STEP 7's Standard Library.
    pub library: usize,
}

/// The PLC folders of build folder `dir`, by name.
pub fn read_build(dir: &Path) -> std::io::Result<Vec<PlcFiles>> {
    let mut plcs = Vec::new();
    for entry in std::fs::read_dir(dir)? {
        let path = entry?.path();
        let order = path.join("order.txt");
        if !order.is_file() {
            continue;
        }
        let mut plc = PlcFiles {
            symbols: path.join("Symbols.sdf").is_file(),
            order: read_order(&std::fs::read_to_string(&order)?),
            ..PlcFiles::default()
        };
        for file in std::fs::read_dir(&path)? {
            let file = file?.path();
            match file.extension().and_then(|e| e.to_str()) {
                Some("scl") => plc.scl += 1,
                Some("awl") => plc.awl += 1,
                _ => {}
            }
        }
        plc.dir = path;
        plcs.push(plc);
    }
    plcs.sort_by(|a, b| a.dir.cmp(&b.dir));
    Ok(plcs)
}

fn read_order(text: &str) -> Order {
    let mut order = Order::default();
    for line in text.lines() {
        match line.split('\t').nth(1).map(str::trim) {
            Some("copy") => order.copy += 1,
            Some("generate") => order.generate += 1,
            Some("library") => order.library += 1,
            Some(file) if !file.is_empty() => order.compile += 1,
            _ => {}
        }
    }
    order
}

/// The steps in SIMATIC Manager for one PLC's folder, in order; lines for
/// kinds of order.txt the build has none of are left out.
pub fn steps(plc: &PlcFiles) -> Vec<String> {
    let mut steps =
        vec!["Work on a copy of the project: File > Save As... in SIMATIC Manager.".to_owned()];
    if plc.symbols {
        steps.push(
            "Symbols: open the program's symbol table, Symbol Table > Import..., \
             choose Symbols.sdf; it replaces the old names."
                .into(),
        );
    }
    steps.push(format!(
        "Sources: right-click the program's Sources folder, Insert New Object > External \
         Source..., and choose the {} .scl and {} .awl files.",
        plc.scl, plc.awl
    ));
    steps.push(format!(
        "Compile the {} sources by hand, one by one, in the order of order.txt (callees \
         before callers).",
        plc.order.compile
    ));
    if plc.order.copy > 0 {
        steps.push(format!(
            "{} marked copy: nothing to do, they stay as the project holds them.",
            plural(plc.order.copy, "block")
        ));
    }
    if plc.order.generate > 0 {
        steps.push(format!(
            "{} marked generate: held without their declarations; before the sources, open \
             each, File > Generate Source, and compile that source.",
            plural(plc.order.generate, "block")
        ));
    }
    if plc.order.library > 0 {
        steps.push(format!(
            "{} marked library: from the Standard Library, copy them into the Blocks \
             folder first.",
            plural(plc.order.library, "block")
        ));
    }
    steps.push(
        "Check the compiled project here (or run `sclbench verify ORIGINAL.sclb COMPILED_DIR` \
         in the CLI)."
            .into(),
    );
    steps
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The out folder of the newest build that ended well and was not a step
    /// of the VM chain (that one builds into the chain's work folder).
    #[cfg(unix)]
    fn last_build_dir(runs: &[Run]) -> Option<PathBuf> {
        runs.iter()
            .filter(|r| r.kind == RunKind::Build && r.verdict == Verdict::Ok)
            .filter(|r| !r.args.split_whitespace().any(|a| a.starts_with("chain=")))
            .max_by(|a, b| a.at.cmp(&b.at))
            .and_then(|r| out_of(&r.args))
            .filter(|p| p.is_absolute())
    }

    #[cfg(unix)]
    fn run(kind: RunKind, verdict: Verdict, at: &str, args: &str) -> Run {
        Run {
            id: 0,
            at: at.into(),
            kind,
            tool: "sclbench".into(),
            args: args.into(),
            verdict,
            summary: String::new(),
            note: String::new(),
        }
    }

    #[cfg(unix)]
    #[test]
    fn the_default_build_folder_is_beside_the_store() {
        let store = Path::new("/w/Plant.sclb");
        assert_eq!(build_dir(store), Path::new("/w/Plant-build"));
        let ran = [run(RunKind::Build, Verdict::Ok, "1", "out=/w/Plant-build")];
        assert_eq!(report_file(store), Path::new("/w/Plant-report.html"));
        let cases = [
            (vec![("1", "out=/w/out1")], Some("/w/out1")),
            (vec![("1", "out=/w/out 2 proposed")], Some("/w/out 2")),
            (
                vec![("1", "out=/w/o folder=00000001 patch=/w/o")],
                Some("/w/o"),
            ),
            (vec![("1", "out=/w/o proposed patch=/w/o")], Some("/w/o")),
            (vec![("1", "out=rel/dir")], None),
            (vec![("1", "chain=4 step=build out=/w/chain/b")], None),
            (vec![("1", "out=/w/a"), ("2", "out=/w/b")], Some("/w/b")),
            // the form `build` records since 12-02
            (vec![("1", "full, out = /w/new, proposed")], Some("/w/new")),
            (
                vec![("1", "chain=4 step=build full, out = /w/chain/b")],
                None,
            ),
        ];
        for (runs, want) in cases {
            let runs: Vec<Run> = runs
                .iter()
                .map(|(at, args)| run(RunKind::Build, Verdict::Ok, at, args))
                .collect();
            assert_eq!(
                last_build_dir(&runs).as_deref(),
                want.map(Path::new),
                "{runs:?}"
            );
        }
        assert!(built_into(&ran[0], Path::new("/w/Plant-build")));
        assert!(!built_into(&ran[0], Path::new("/w/other")));
        let failed = [run(RunKind::Build, Verdict::Failed, "1", "out=/w/x")];
        assert!(!built_into(&failed[0], Path::new("/w/x")));
        assert_eq!(last_build_dir(&failed), None);
        let other = [run(RunKind::Import, Verdict::Ok, "1", "out=/w/x")];
        assert_eq!(last_build_dir(&other), None);
    }

    #[cfg(unix)]
    #[test]
    fn an_existing_folder_is_recognised_by_its_canonical_path() {
        let root =
            std::env::temp_dir().join(format!("sclbench-guide-canonical-{}", std::process::id()));
        std::fs::create_dir_all(root.join("real/out")).unwrap();
        let recorded = run(
            RunKind::Build,
            Verdict::Ok,
            "1",
            &format!("out={}", root.join("real/out").display()),
        );
        // the same folder with `.` and `..` and a trailing slash
        let with_dots = root.join("real/./out/../out/");
        assert!(built_into(&recorded, &with_dots));
        // a different folder that exists is not it
        std::fs::create_dir_all(root.join("other")).unwrap();
        assert!(!built_into(&recorded, &root.join("other")));
        // a path that does not exist is compared as written
        let gone = Path::new("/no/such/folder");
        let run2 = run(
            RunKind::Build,
            Verdict::Ok,
            "1",
            &format!("out={}", gone.display()),
        );
        assert!(built_into(&run2, gone));
        assert!(!built_into(&run2, Path::new("/no/such/other")));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_build_folder_is_read_per_plc() {
        let dir = std::env::temp_dir().join(format!("sclbench-guide-save-{}", std::process::id()));
        let plc = dir.join("00000001");
        std::fs::create_dir_all(plc.join("decl")).unwrap();
        std::fs::create_dir_all(dir.join(".sclbench")).unwrap();
        let files = [
            ("Symbols.sdf", ""),
            ("fc1.scl", ""),
            ("fb2.scl", ""),
            ("db3.awl", ""),
            (
                "order.txt",
                "SFC1\tlibrary\r\nFC1\tfc1.scl\r\nFB2\tfb2.scl\r\nFB7\tgenerate\r\nDB3\tdb3.awl\r\n\
                 FC9\tcopy\r\nFC10\tcopy\toriginal\r\n",
            ),
        ];
        for (name, text) in files {
            std::fs::write(plc.join(name), text).unwrap();
        }
        let plcs = read_build(&dir).unwrap();
        let want = PlcFiles {
            dir: plc.clone(),
            symbols: true,
            scl: 2,
            awl: 1,
            order: Order {
                compile: 3,
                copy: 2,
                generate: 1,
                library: 1,
            },
        };
        assert_eq!(plcs, [want]);
        let steps = steps(&plcs[0]);
        assert_eq!(steps.len(), 8);
        assert!(steps[1].contains("Symbols.sdf"));
        assert!(steps[3].starts_with("Compile the 3 sources"));
        assert!(steps[7].contains("Check the compiled project here"));
        assert!(steps[7].contains("sclbench verify"));
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(read_build(&dir).is_err());
    }
}
