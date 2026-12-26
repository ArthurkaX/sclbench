//! `sclbench import`: a STEP 7 project folder copied whole into a `.sclb`,
//! after checking that it reads as a project.

use crate::{exit::Failure, text::text};
use sclbench_db::Store;
use sclbench_s7p::{Files, Project, read_tree};
use std::{path::Path, path::PathBuf, sync::Arc};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Upload,
    Offline,
}

pub fn run(step7: &Path, into: &Path, role: Role, replace: bool) -> Result<(), Failure> {
    if role == Role::Upload && replace {
        return Err(Failure::input(
            "--replace is only supported with --role offline",
        ));
    }
    let folder = project_folder(step7).map_err(Failure::input)?;
    let files = read_tree(&folder).map_err(|error| Failure::input(error.to_string()))?;
    let files = Arc::new(files);
    // What goes in must read as a project: the copy is parsed, not the
    // folder, so a file left out would show here.
    let project = Project::from_files(Files::Stored {
        label: folder.clone(),
        files: files.clone(),
    })
    .map_err(|error| Failure::input(error.to_string()))?;
    let mut programs = Vec::new();
    for entry in project.live_folders() {
        let blocks = project
            .blocks(Some(&entry.id))
            .map_err(|error| Failure::input(error.to_string()))?;
        let name = text(&entry.name, "windows-1251").trim().to_owned();
        programs.push((entry.id.clone(), name, blocks.len()));
    }
    let replaced = store(&folder, into, &files, role, replace)?;
    let bytes: usize = files.values().map(Vec::len).sum();
    let kind_label = match (role, replaced) {
        (Role::Upload, _) => "kept",
        (Role::Offline, false) => "offline kept",
        (Role::Offline, true) => "offline replaced",
    };
    outln!(
        "{}: STEP 7 project {} {}, {} files, {:.1} MB",
        into.display(),
        folder.display(),
        kind_label,
        files.len(),
        bytes as f64 / 1e6
    )?;
    for (id, name, blocks) in programs {
        outln!("program\t{id}\t{name}\t{blocks} blocks")?;
    }
    Ok(())
}

/// What `--step7` takes, said once: a folder or a file names the project
/// folder, the one holding the `.s7p`.
const WHAT: &str = "give the STEP 7 project folder, the one holding the .s7p file \
                    (for example C:\\S7Proj\\Plant)";

/// The project folder `step7` names, or why it is no project folder: a path
/// that does not exist, a file that is no `.s7p`, or a folder without one.
fn project_folder(step7: &Path) -> Result<PathBuf, String> {
    if !step7.exists() {
        return Err(format!(
            "{}: no such file or folder: {WHAT}",
            step7.display()
        ));
    }
    let folder = match step7.is_file() {
        true => step7.parent().unwrap_or(Path::new(".")),
        false => step7,
    };
    if !folder.is_dir() {
        return Err(format!("{}: not a folder: {WHAT}", folder.display()));
    }
    match holds_project(folder)? {
        true => Ok(folder.to_owned()),
        // the path given, and what a project folder holds: the .s7p itself
        // or, as a copy of the block folders alone, `ombstx`
        false => Err(format!(
            "{}: no STEP 7 project here (neither a .s7p file nor an ombstx folder): {WHAT}",
            step7.display()
        )),
    }
}

/// Whether `folder` reads as a STEP 7 project folder from its entries alone:
/// the `.s7p` itself or the block tables under `ombstx`. The tables are
/// enough, as an export of the offline folders of an oracle keeps none of
/// the SIMATIC Manager files.
fn holds_project(folder: &Path) -> Result<bool, String> {
    let dir = std::fs::read_dir(folder)
        .map_err(|error| format!("{}: {error}: {WHAT}", folder.display()))?;
    let mut found = false;
    for entry in dir {
        let entry = entry.map_err(|error| format!("{}: {error}", folder.display()))?;
        let name = entry.file_name();
        let name = name.to_string_lossy();
        let project = match name.rsplit_once('.') {
            Some((stem, ext)) => !stem.is_empty() && ext.eq_ignore_ascii_case("s7p"),
            None => false,
        };
        if project
            || name.eq_ignore_ascii_case("ombstx")
            || name.eq_ignore_ascii_case("BSTCNTOF.DBF")
        {
            found = true;
            break;
        }
    }
    Ok(found)
}

/// Into an existing project, or a new one; a new file is removed again
/// when the import fails, so no empty project is left behind.
fn store(
    folder: &Path,
    into: &Path,
    files: &std::collections::BTreeMap<String, Vec<u8>>,
    role: Role,
    replace: bool,
) -> Result<bool, Failure> {
    let created = !into.exists();
    let mut store = match created {
        true => Store::create(into),
        false => Store::open(into),
    }
    .map_err(|error| Failure::input(error.to_string()))?;
    let result = match role {
        Role::Upload => store.import_step7(folder, files).map(|_| false),
        Role::Offline => store
            .import_step7_offline(folder, files, replace)
            .map(|(_, replaced)| replaced),
    };
    drop(store);
    match result {
        Ok(replaced) => Ok(replaced),
        Err(error) => {
            if created {
                let _ = std::fs::remove_file(into);
            }
            Err(Failure::input(error.to_string()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder of this test's own; `files` written into it.
    fn scratch(label: &str, files: &[&str]) -> std::path::PathBuf {
        let dir =
            std::env::temp_dir().join(format!("sclbench-import-{label}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for file in files {
            std::fs::write(dir.join(file), []).unwrap();
        }
        dir
    }

    /// What `--step7` takes, and what it says of a path that is not a
    /// project folder: (folder that holds the .s7p, path given, words in
    /// the refusal).
    #[test]
    fn a_path_that_is_no_project_folder_says_what_to_give() {
        let empty = scratch("empty", &[]);
        let project = scratch("project", &["Plant.s7p"]);
        let other = scratch("other", &["MAUSTEIN.DBF"]);
        let file = project.join("Plant.s7p");
        let other_file = other.join("MAUSTEIN.DBF");
        let missing = empty.join("nope");
        let cases: [(&std::path::Path, Option<&std::path::Path>, &str); 5] = [
            // the folder and its .s7p name the project folder
            (&project, Some(&project), ""),
            (&file, Some(&project), ""),
            // a missing path, an empty folder, a folder of another file
            (&missing, None, "no such file or folder"),
            (&empty, None, "no STEP 7 project here"),
            (&other_file, None, "no STEP 7 project here"),
        ];
        for (given, want, words) in cases {
            match (project_folder(given), want) {
                (Ok(folder), Some(want)) => assert_eq!(folder, want, "{}", given.display()),
                (Err(why), None) => {
                    assert!(why.contains(words), "{}: {why}", given.display());
                    assert!(why.contains("the one holding the .s7p file"), "{why}");
                    assert!(why.contains(&given.display().to_string()), "{why}");
                }
                (got, want) => panic!("{}: {got:?}, wanted {want:?}", given.display()),
            }
        }
        let _ = std::fs::remove_dir_all(&empty);
        let _ = std::fs::remove_dir_all(&project);
        let _ = std::fs::remove_dir_all(&other);
    }

    #[test]
    fn importing_under_a_temporary_name_does_not_remember_it() {
        let dir = scratch("temp-name", &[]);
        let folder = scratch("project-temp", &["Plant.s7p"]);
        let into = dir.join("Plant.sclb.new-123-0");
        let mut files = std::collections::BTreeMap::new();
        files.insert("Plant.s7p".to_string(), Vec::new());
        assert!(store(&folder, &into, &files, Role::Upload, false).is_ok());
        let bytes = std::fs::read(&into).unwrap();
        let temp_name = into.file_name().unwrap().to_string_lossy().into_owned();
        assert!(
            !bytes
                .windows(temp_name.len())
                .any(|w| w == temp_name.as_bytes()),
            "the .sclb remembers {temp_name}"
        );
        let opened = Store::open(&into).unwrap();
        let originals = opened.originals().unwrap();
        assert_eq!(originals.len(), 1);
        assert_eq!(originals[0].imported_from, folder.to_string_lossy());
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&folder);
    }
}
