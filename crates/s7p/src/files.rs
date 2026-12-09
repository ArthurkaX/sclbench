//! Where a project's files are read from: a STEP 7 project folder on disk,
//! or the copy of one a `.sclb` keeps. The readers ask for a path relative
//! to the project folder and get the same bytes either way, so a stored
//! project reads exactly as the folder it was imported from.

use crate::Error;
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};

#[derive(Debug, Clone)]
pub enum Files {
    /// A project folder on disk.
    Disk(PathBuf),
    /// A project folder kept in memory: the files by their path relative
    /// to the folder, `/` between the parts, in the case they were found.
    Stored {
        /// Shown in front of a relative path in messages (the `.sclb`).
        label: PathBuf,
        files: Arc<BTreeMap<String, Vec<u8>>>,
    },
}

impl Files {
    /// `rel` as messages show it.
    pub fn display(&self, rel: &Path) -> PathBuf {
        match self {
            Files::Disk(root) => root.join(rel),
            Files::Stored { label, .. } => label.join(rel),
        }
    }

    /// The entry of directory `dir` named `name`, compared
    /// case-insensitively: project folders copied between Windows
    /// machines keep no consistent case.
    pub fn locate(&self, dir: &Path, name: &str) -> Result<Option<PathBuf>, Error> {
        Ok(self
            .entries(dir)?
            .into_iter()
            .find(|entry| entry.eq_ignore_ascii_case(name))
            .map(|entry| dir.join(entry)))
    }

    pub fn read(&self, rel: &Path) -> Result<Vec<u8>, Error> {
        match self {
            Files::Disk(root) => fs::read(root.join(rel)).map_err(|source| Error::Io {
                path: root.join(rel),
                source,
            }),
            Files::Stored { files, .. } => files.get(&key(rel)).cloned().ok_or_else(|| Error::Io {
                path: self.display(rel),
                source: std::io::ErrorKind::NotFound.into(),
            }),
        }
    }

    pub fn is_dir(&self, rel: &Path) -> bool {
        match self {
            Files::Disk(root) => root.join(rel).is_dir(),
            Files::Stored { files, .. } => {
                let prefix = dir_prefix(rel);
                files
                    .range(prefix.clone()..)
                    .next()
                    .is_some_and(|(k, _)| k.starts_with(&prefix))
            }
        }
    }

    /// The directories directly in `dir`, as paths relative to the root.
    pub fn subdirs(&self, dir: &Path) -> Vec<PathBuf> {
        self.entries(dir)
            .unwrap_or_default()
            .into_iter()
            .map(|entry| dir.join(entry))
            .filter(|path| self.is_dir(path))
            .collect()
    }

    /// The names of the files and directories directly in `dir`.
    pub(crate) fn entries(&self, dir: &Path) -> Result<Vec<String>, Error> {
        match self {
            Files::Disk(root) => {
                let failure = |source| Error::Io {
                    path: root.join(dir),
                    source,
                };
                let mut names = Vec::new();
                for entry in fs::read_dir(root.join(dir)).map_err(failure)? {
                    let entry = entry.map_err(failure)?;
                    names.push(entry.file_name().to_string_lossy().into_owned());
                }
                Ok(names)
            }
            Files::Stored { files, .. } => {
                let prefix = dir_prefix(dir);
                let mut names = Vec::<String>::new();
                for (k, _) in files.range(prefix.clone()..) {
                    let Some(rest) = k.strip_prefix(&prefix) else {
                        break;
                    };
                    let name = rest.split('/').next().unwrap_or(rest);
                    if names.last().is_none_or(|last| last != name) {
                        names.push(name.to_owned());
                    }
                }
                if names.is_empty() && !dir.as_os_str().is_empty() {
                    return Err(Error::Io {
                        path: self.display(dir),
                        source: std::io::ErrorKind::NotFound.into(),
                    });
                }
                Ok(names)
            }
        }
    }
}

/// Every file under `root` by its path relative to it (`/` between the
/// parts), for storing a project folder; symbolic links are followed. A
/// failure names the directory or file that did not read.
pub fn read_tree(root: &Path) -> Result<BTreeMap<String, Vec<u8>>, Error> {
    let io = |path: PathBuf| move |source| Error::Io { path, source };
    let mut files = BTreeMap::new();
    let mut pending = vec![PathBuf::new()];
    while let Some(dir) = pending.pop() {
        // The root as given: joined with the empty path it would end in `/`.
        let at = match dir.as_os_str().is_empty() {
            true => root.to_path_buf(),
            false => root.join(&dir),
        };
        for entry in fs::read_dir(&at).map_err(io(at.clone()))? {
            let entry = entry.map_err(io(at.clone()))?;
            let rel = dir.join(entry.file_name());
            let path = root.join(&rel);
            if path.is_dir() {
                pending.push(rel);
            } else {
                files.insert(key(&rel), fs::read(&path).map_err(io(path))?);
            }
        }
    }
    Ok(files)
}

fn key(rel: &Path) -> String {
    rel.components()
        .map(|part| part.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

/// What the keys of the files under `dir` start with; empty for the root.
fn dir_prefix(dir: &Path) -> String {
    let key = key(dir);
    if key.is_empty() { key } else { key + "/" }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stored(paths: &[&str]) -> Files {
        Files::Stored {
            label: PathBuf::from("plant.sclb"),
            files: Arc::new(
                paths
                    .iter()
                    .map(|p| ((*p).to_owned(), p.as_bytes().to_vec()))
                    .collect(),
            ),
        }
    }

    /// A stored folder answers as the disk does: names found whatever their
    /// case, directories known by the files under them.
    #[test]
    fn a_stored_folder_reads_like_the_disk() {
        let files = stored(&[
            "ombstx/offline/BSTCNTOF.DBF",
            "ombstx/offline/00000001/SUBBLK.DBF",
            "YDBs/1/SYMLIST.DBF",
            "a.s7p",
        ]);
        let cases: &[(&str, &str, Option<&str>)] = &[
            ("", "OMBSTX", Some("ombstx")),
            ("ombstx", "offline", Some("ombstx/offline")),
            (
                "ombstx/offline",
                "bstcntof.dbf",
                Some("ombstx/offline/BSTCNTOF.DBF"),
            ),
            ("ombstx/offline/00000001", "SUBBLK.DBT", None),
            ("", "ydb", None),
        ];
        for (dir, name, found) in cases {
            let got = files.locate(Path::new(dir), name).unwrap();
            assert_eq!(got, found.map(PathBuf::from), "{dir} {name}");
        }
        assert!(files.locate(Path::new("missing"), "x").is_err());
        assert!(files.is_dir(Path::new("ombstx/offline/00000001")));
        assert!(!files.is_dir(Path::new("a.s7p")));
        assert!(!files.is_dir(Path::new("ombstx/off")));
        assert_eq!(files.subdirs(Path::new("YDBs")), [PathBuf::from("YDBs/1")]);
        assert_eq!(files.subdirs(Path::new("")).len(), 2);
        assert_eq!(files.read(Path::new("a.s7p")).unwrap(), b"a.s7p");
        assert!(files.read(Path::new("A.S7P")).is_err());
    }

    /// A folder that does not read is named in the error, not left to the
    /// caller, as it was given: `root.join("")` would add a `/` to it
    /// (`/x/project/: No such file`), which `==` on paths does not see.
    #[test]
    fn a_tree_that_does_not_read_names_the_folder() {
        let root = Path::new("/nonexistent/sclbench-s7p/project");
        let error = read_tree(root).unwrap_err();
        match &error {
            Error::Io { path, .. } => assert_eq!(path.as_os_str(), root.as_os_str()),
            other => panic!("{other:?}"),
        }
        let text = error.to_string();
        assert!(
            text.starts_with("/nonexistent/sclbench-s7p/project: "),
            "{text}"
        );
    }
}
