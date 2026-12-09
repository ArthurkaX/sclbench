//! What opening a path from the welcome screen means: a project file opens,
//! a STEP 7 folder gets its project file beside it first.

use std::path::{Path, PathBuf};

#[derive(Debug, PartialEq, Eq)]
pub enum Plan {
    /// A project file: open it.
    Open(PathBuf),
    /// A STEP 7 folder: create `store` from it with `sclbench args`, then
    /// open that.
    Import { store: PathBuf, args: Vec<String> },
    /// A STEP 7 folder whose parent cannot be written: the user chooses
    /// where the project file goes; `suggested` is a start.
    AskLocation { folder: PathBuf, suggested: PathBuf },
}

/// The plan for `path`, or why it is not a project.
pub fn plan(path: &Path) -> Result<Plan, String> {
    if path.is_file() && has_ext(path, "sclb") {
        return Ok(Plan::Open(path.to_path_buf()));
    }
    // a .s7p chosen in a file dialog stands for its folder
    let folder = match path.is_file() && has_ext(path, "s7p") {
        true => path.parent().unwrap_or(path),
        false => path,
    };
    if !folder.is_dir() {
        return Err(format!("{}: no such file or folder", path.display()));
    }
    if !holds_s7p(folder) {
        return Err(format!(
            "{}: not a STEP 7 project (no .s7p file in it) nor a .sclb",
            folder.display()
        ));
    }
    let folder = folder.to_path_buf();
    let store = beside(&folder);
    if store.is_file() {
        // made before from this folder: importing again would be refused
        return Ok(Plan::Open(store));
    }
    match store.parent().is_some_and(writable) {
        true => Ok(import(&folder, store)),
        false => Ok(Plan::AskLocation {
            suggested: beside(&folder),
            folder,
        }),
    }
}

/// The plan for a project file the user chose for `folder`: one that is
/// there already opens.
pub fn plan_at(folder: &Path, store: &Path) -> Result<Plan, String> {
    let store = match has_ext(store, "sclb") {
        true => store.to_path_buf(),
        false => store.with_extension("sclb"),
    };
    if store.is_file() {
        return Ok(Plan::Open(store));
    }
    match store.parent().is_some_and(writable) {
        true => Ok(import(folder, store)),
        false => Err(format!("{}: cannot be written there", store.display())),
    }
}

/// `sclbench import --step7 FOLDER STORE`.
fn import(folder: &Path, store: PathBuf) -> Plan {
    let args = vec![
        "import".into(),
        "--step7".into(),
        folder.display().to_string(),
        store.display().to_string(),
    ];
    Plan::Import { store, args }
}

fn has_ext(path: &Path, ext: &str) -> bool {
    path.extension()
        .is_some_and(|e| e.to_string_lossy().eq_ignore_ascii_case(ext))
}

fn holds_s7p(folder: &Path) -> bool {
    std::fs::read_dir(folder).is_ok_and(|entries| {
        entries
            .filter_map(Result::ok)
            .any(|e| has_ext(&e.path(), "s7p") && e.path().is_file())
    })
}

/// `<folder>.sclb` beside the folder.
fn beside(folder: &Path) -> PathBuf {
    let mut name = folder.file_name().unwrap_or_default().to_os_string();
    name.push(".sclb");
    folder.with_file_name(name)
}

/// Whether a file can be made in `dir`: tried, as permission bits do not
/// tell for a read-only mount or an ACL.
fn writable(dir: &Path) -> bool {
    let probe = dir.join(format!(".sclbench-probe-{}", std::process::id()));
    match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&probe)
    {
        Ok(_) => std::fs::remove_file(&probe).is_ok(),
        Err(_) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(unix)]
    use std::os::unix::fs::PermissionsExt as _;

    #[test]
    fn each_path_gets_its_plan() {
        let root = std::env::temp_dir().join(format!("sclbench-guide-open-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let plant = root.join("Plant1");
        std::fs::create_dir_all(&plant).unwrap();
        std::fs::write(plant.join("PLANT1.S7P"), "").unwrap();
        let empty = root.join("Empty");
        std::fs::create_dir_all(&empty).unwrap();
        let store = root.join("Plant1.sclb");

        let args = |store: &Path| {
            ["import", "--step7"]
                .into_iter()
                .map(str::to_owned)
                .chain([plant.display().to_string(), store.display().to_string()])
                .collect::<Vec<_>>()
        };
        let import = Plan::Import {
            store: store.clone(),
            args: args(&store),
        };
        assert_eq!(plan(&plant), Ok(import));
        // the .s7p itself stands for its folder
        assert!(matches!(
            plan(&plant.join("PLANT1.S7P")),
            Ok(Plan::Import { .. })
        ));
        assert!(plan(&empty).unwrap_err().contains("no .s7p"));
        assert!(plan(&root.join("missing")).unwrap_err().contains("no such"));
        std::fs::write(&store, "").unwrap();
        assert_eq!(plan(&plant), Ok(Plan::Open(store.clone())));
        assert_eq!(plan(&store), Ok(Plan::Open(store.clone())));
        assert_eq!(
            plan_at(&plant, &root.join("Plant1")),
            Ok(Plan::Open(store.clone()))
        );
        let other = root.join("other.sclb");
        assert_eq!(
            plan_at(&plant, &other),
            Ok(Plan::Import {
                args: args(&other),
                store: other,
            })
        );
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn a_parent_that_cannot_be_written_asks_where() {
        let root = std::env::temp_dir().join(format!("sclbench-guide-ro-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let plant = root.join("Plant2");
        std::fs::create_dir_all(&plant).unwrap();
        std::fs::write(plant.join("p.s7p"), "").unwrap();
        std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o555)).unwrap();
        let asked = plan(&plant);
        std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o755)).unwrap();
        std::fs::remove_dir_all(&root).unwrap();
        // root may write anywhere: then the plan is to import
        match asked {
            Ok(Plan::AskLocation { suggested, folder }) => {
                assert_eq!(folder, plant);
                // beside the folder, never in the home root
                assert_eq!(suggested, plant.with_file_name("Plant2.sclb"));
            }
            Ok(Plan::Import { .. }) => {}
            other => panic!("{other:?}"),
        }
    }
}
