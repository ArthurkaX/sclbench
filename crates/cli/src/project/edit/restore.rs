//! `sclbench project restore`: the STEP 7 project folder a `.sclb` keeps,
//! written back byte for byte into a new folder. It is the state the lift,
//! the names and the builds were made on (the live folder may have changed
//! since, and a folder open in SIMATIC Manager may be copied half written):
//! the working copy a build is first written into is made from it, never
//! from the original's folder (docs/DESIGN.md, "Edits").

use crate::exit::Failure;
use sclbench_db::{OriginalKind, Store};
use std::{
    collections::BTreeMap,
    fmt, fs, io,
    path::{Component, Path, PathBuf},
};

/// Why nothing, or not everything, was restored.
#[derive(Debug)]
pub enum Error {
    /// The path names no `.sclb`.
    NotStore(PathBuf),
    /// The `.sclb` could not be read.
    Store(sclbench_db::Error),
    /// The `.sclb` keeps no STEP 7 project folder (made from texts only,
    /// or before projects were kept whole).
    NoProject(PathBuf),
    /// The target exists and is not an empty folder: a restore never
    /// writes over files.
    NotEmpty(PathBuf),
    /// A kept path that would land outside the target (absolute, `..`):
    /// no import writes one, so the store was changed by hand.
    UnsafePath(String),
    /// Writing failed; the files written before it stay.
    Io { path: PathBuf, source: io::Error },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::NotStore(path) => write!(
                f,
                "{}: not a .sclb: a project folder is restored from the project file keeping it",
                path.display()
            ),
            Error::Store(e) => write!(f, "{e}"),
            Error::NoProject(path) => write!(
                f,
                "{}: keeps no STEP 7 project folder (made without `sclbench import`): \
                 nothing to restore",
                path.display()
            ),
            Error::NotEmpty(path) => write!(
                f,
                "{}: exists and is not an empty folder: a restore writes into a new or empty \
                 folder only, nothing written",
                path.display()
            ),
            Error::UnsafePath(key) => write!(
                f,
                "{key}: a kept path outside the project folder: the .sclb was changed by hand, \
                 nothing written"
            ),
            Error::Io { path, source } => write!(
                f,
                "{}: {source}; the files written before it stay",
                path.display()
            ),
        }
    }
}

/// What a restore wrote.
#[derive(Debug, PartialEq, Eq)]
pub struct Restored {
    pub dir: PathBuf,
    pub files: usize,
    pub bytes: u64,
    /// The folder the project was imported from, as the store says it.
    pub imported_from: String,
    pub imported_at: String,
}

/// `sclbench project restore`: [`restore`], said in one line or as JSON.
pub fn run(store: &Path, dir: &Path, json: bool) -> Result<(), Failure> {
    let done = restore(store, dir).map_err(|e| Failure::input(e.to_string()))?;
    match json {
        true => outln!(
            "{}",
            serde_json::json!({
                "dir": done.dir.display().to_string(),
                "files": done.files,
                "bytes": done.bytes,
                "imported_from": done.imported_from,
                "imported_at": done.imported_at,
            })
        ),
        false => outln!(
            "restored\t{}\t{} files\t{} bytes\tas imported from {} at {}",
            done.dir.display(),
            done.files,
            done.bytes,
            done.imported_from,
            done.imported_at
        ),
    }
}

/// Writes the STEP 7 project folder `store` keeps into `dir`, which must not
/// exist or be an empty folder. Every kept path is checked before the first
/// write.
pub fn restore(store: &Path, dir: &Path) -> Result<Restored, Error> {
    if !super::super::is_store(store) {
        return Err(Error::NotStore(store.to_owned()));
    }
    let opened = Store::open(store).map_err(Error::Store)?;
    let files = (opened.step7_files().map_err(Error::Store)?)
        .ok_or_else(|| Error::NoProject(store.to_owned()))?;
    let original = (opened.originals().map_err(Error::Store)?.into_iter())
        .find(|o| matches!(o.kind, OriginalKind::Step7Project))
        .ok_or_else(|| Error::NoProject(store.to_owned()))?;
    check_target(dir)?;
    let paths = targets(dir, &files)?;
    let io = |path: &Path| {
        let path = path.to_owned();
        move |source| Error::Io { path, source }
    };
    fs::create_dir_all(dir).map_err(io(dir))?;
    let mut bytes = 0u64;
    for (path, content) in paths.iter().zip(files.values()) {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(io(parent))?;
        }
        fs::write(path, content).map_err(io(path))?;
        bytes += content.len() as u64;
    }
    Ok(Restored {
        dir: dir.to_owned(),
        files: files.len(),
        bytes,
        imported_from: original.imported_from,
        imported_at: original.imported_at,
    })
}

/// A target that does not exist, or an empty folder.
fn check_target(dir: &Path) -> Result<(), Error> {
    match fs::read_dir(dir) {
        Ok(mut entries) => match entries.next() {
            None => Ok(()),
            Some(_) => Err(Error::NotEmpty(dir.to_owned())),
        },
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        // a file, or a folder that cannot be listed
        Err(_) => Err(Error::NotEmpty(dir.to_owned())),
    }
}

/// The path under `dir` of each kept file, in the order of `files`: a key
/// is `/`-separated and relative (as `sclbench_s7p::read_tree` writes it),
/// one that would leave `dir` is refused.
fn targets(dir: &Path, files: &BTreeMap<String, Vec<u8>>) -> Result<Vec<PathBuf>, Error> {
    let mut paths = Vec::with_capacity(files.len());
    for key in files.keys() {
        let rel = Path::new(key);
        let plain = (rel.components()).all(|c| matches!(c, Component::Normal(_)));
        if key.is_empty() || key.contains('\\') || key.contains(':') || !plain {
            return Err(Error::UnsafePath(key.clone()));
        }
        paths.push(dir.join(rel));
    }
    Ok(paths)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder of this test's own under the system's temporary folder.
    fn scratch(label: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("sclbench-restore-{label}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn kept() -> BTreeMap<String, Vec<u8>> {
        [
            ("Plant.s7p", b"s7p\x00\xff".to_vec()),
            ("ombstx/offline/00000001/SUBBLK.DBF", vec![0, 1, 2, 3, 0xfe]),
            ("ombstx/offline/00000001/SUBBLK.DBT", vec![]),
            ("Global/Language", b"7\r\n".to_vec()),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_owned(), v))
        .collect()
    }

    fn store_with(dir: &Path, files: Option<&BTreeMap<String, Vec<u8>>>) -> PathBuf {
        let path = dir.join("plant.sclb");
        let mut store = Store::create(&path).unwrap();
        if let Some(files) = files {
            store
                .import_step7(Path::new("/plants/Plant"), files)
                .unwrap();
        }
        path
    }

    #[test]
    fn a_kept_project_comes_back_byte_for_byte() {
        let dir = scratch("same");
        let store = store_with(&dir, Some(&kept()));
        let out = dir.join("Plant_R");
        let done = restore(&store, &out).unwrap();
        assert_eq!((done.files, done.bytes), (4, 13));
        assert_eq!(done.imported_from, "/plants/Plant");
        let back = sclbench_s7p::read_tree(&out).unwrap();
        let kept = Store::open(&store).unwrap().step7_files().unwrap().unwrap();
        assert_eq!(back, kept);
        // an empty folder is taken as well
        let empty = dir.join("empty");
        fs::create_dir(&empty).unwrap();
        restore(&store, &empty).unwrap();
        assert_eq!(sclbench_s7p::read_tree(&empty).unwrap(), kept);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_folder_with_files_is_refused_and_left_alone() {
        let dir = scratch("full");
        let store = store_with(&dir, Some(&kept()));
        let out = dir.join("Plant_R");
        fs::create_dir(&out).unwrap();
        fs::write(out.join("note.txt"), b"mine").unwrap();
        let why = restore(&store, &out).unwrap_err();
        assert!(matches!(why, Error::NotEmpty(_)), "{why}");
        assert!(why.to_string().contains("not an empty folder"), "{why}");
        let left = sclbench_s7p::read_tree(&out).unwrap();
        assert_eq!(left.keys().collect::<Vec<_>>(), ["note.txt"]);
        // a file in the target's place
        let file = dir.join("file");
        fs::write(&file, b"x").unwrap();
        assert!(matches!(restore(&store, &file), Err(Error::NotEmpty(_))));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_store_without_a_project_says_why() {
        let dir = scratch("none");
        let store = store_with(&dir, None);
        let out = dir.join("Plant_R");
        let why = restore(&store, &out).unwrap_err();
        assert!(matches!(why, Error::NoProject(_)), "{why}");
        assert!(why.to_string().contains("keeps no STEP 7 project folder"));
        assert!(!out.exists());
        let why = restore(&dir.join("plant.s7p"), &out).unwrap_err();
        assert!(matches!(why, Error::NotStore(_)), "{why}");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_path_leaving_the_folder_is_refused_before_any_write() {
        let dir = Path::new("out");
        // key, refused
        let cases = [
            ("Plant.s7p", false),
            ("ombstx/offline/SUBBLK.DBF", false),
            ("../evil", true),
            ("a/../../evil", true),
            ("/etc/evil", true),
            ("a\\..\\evil", true),
            ("C:/evil", true),
            ("./a", true),
            ("", true),
        ];
        for (key, refused) in cases {
            let files = BTreeMap::from([(key.to_owned(), Vec::new())]);
            let got = targets(dir, &files);
            assert_eq!(matches!(got, Err(Error::UnsafePath(_))), refused, "{key}");
        }
    }
}
