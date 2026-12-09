//! `sclbench names-from` on the synthetic oracle project `awlp1`: a store
//! of it has every name its own offline copy holds already, so nothing is
//! proposed and a second run adds nothing either. The test passes without
//! the project, as the repository does not hold it.

use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

fn oracle_project() -> Option<PathBuf> {
    let home = std::env::var_os("HOME")?;
    let path = Path::new(&home).join("Scratch/sclbench/oracle/awlp1");
    path.is_dir().then_some(path)
}

fn run(args: &[&Path]) -> (i32, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_sclbench"))
        .args(args)
        .output()
        .unwrap();
    (
        out.status.code().unwrap(),
        String::from_utf8(out.stdout).unwrap(),
    )
}

fn json(args: &[&str]) -> serde_json::Value {
    let paths: Vec<&Path> = args.iter().map(Path::new).collect();
    let (code, text) = run(&paths);
    assert_eq!(code, 0, "{args:?}: {text}");
    serde_json::from_str(&text).unwrap()
}

fn store(name: &str) -> Option<(PathBuf, PathBuf, PathBuf)> {
    let orig = oracle_project()?;
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("names-from-awlp1-{name}"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let project = dir.join("plant.sclb");
    let (code, _) = run(&[Path::new("import"), Path::new("--step7"), &orig, &project]);
    assert_eq!(code, 0);
    Some((orig, dir, project))
}

fn counts(report: &serde_json::Value) -> [u64; 4] {
    ["proposed", "already", "refused", "skipped"].map(|k| report["counts"][k].as_u64().unwrap())
}

#[test]
fn a_store_named_from_its_own_project_proposes_nothing_twice() {
    let Some((orig, _, project)) = store("own") else {
        return;
    };
    let p = project.to_str().unwrap();
    let o = orig.to_str().unwrap();
    // the store keeps the project whole, its declaration texts included:
    // every variable has its name already
    let dry = json(&["names-from", p, o, "--dry-run", "--json"]);
    assert_eq!(counts(&dry), [0, 12, 0, 0]);
    assert_eq!(json(&["names", p, "--json"]).as_array().unwrap().len(), 0);

    let report = json(&["names-from", p, o, "--json"]);
    assert_eq!(counts(&report), [0, 12, 0, 0]);
    let again = json(&["names-from", p, o, "--json"]);
    assert_eq!(counts(&again), [0, 12, 0, 0]);
    assert_eq!(json(&["names", p, "--json"]).as_array().unwrap().len(), 0);
}

#[test]
fn a_spec_that_names_no_project_is_refused() {
    let Some((_, _, project)) = store("refused") else {
        return;
    };
    let p = project.to_str().unwrap();
    let (code, text) = run(&[
        Path::new("names-from"),
        Path::new(p),
        Path::new("/nonexistent"),
    ]);
    assert_eq!(code, 1);
    assert!(text.is_empty());
}
