//! What the commands writing a folder of texts share: the file name of a
//! block, the folder of each program, the record of the files written with
//! a hash of each (`view.toml`, `build.toml`), the names mark of the layer,
//! and the state of the view beside a project. `sclbench view` renders
//! with these (`folder_view`); `build`, `export`, `view --apply` and
//! `status` read and write with them too.

use super::super::view::{BlockEntry, ProgramView, ProjectView};
use crate::exit::Failure;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

/// The record of a view's files.
pub(crate) const RECORD: &str = ".sclbench/view.toml";

/// The program's symbol table in its folder of the view.
pub(crate) const SYMBOLS_SDF: &str = "Symbols/Symbols.sdf";

/// `view/` beside a `.sclb`, inside a project folder.
pub(crate) fn default_dir(path: &Path) -> PathBuf {
    match crate::project::is_store(path) {
        true => path.parent().unwrap_or(Path::new(".")).join("view"),
        false => path.join("view"),
    }
}

/// The view beside project `path`, if it was rendered, and its files
/// changed or deleted since.
#[derive(Debug, serde::Serialize)]
pub struct ViewState {
    pub dir: PathBuf,
    pub changed: Vec<String>,
    /// Names were accepted since it was rendered: its files show the old ones.
    pub names_changed: bool,
}

pub fn state(path: &Path) -> Option<ViewState> {
    let dir = default_dir(path);
    let text = fs::read_to_string(dir.join(RECORD)).ok()?;
    let changed = changed(&dir, &read_record(&text));
    let names_changed = read_names(&text).is_some_and(|mark| mark != names_mark(path));
    Some(ViewState {
        dir,
        changed,
        names_changed,
    })
}

/// The files of `files` whose content in `dir` is not the one recorded.
pub(crate) fn changed(dir: &Path, files: &BTreeMap<String, String>) -> Vec<String> {
    files
        .iter()
        .filter(|(file, hash)| {
            fs::read(dir.join(file.as_str())).map_or(true, |bytes| hash_of(&bytes) != **hash)
        })
        .map(|(file, _)| file.clone())
        .collect()
}

/// Each program with the folder of the view it renders to.
pub(crate) fn plcs(project: &ProjectView) -> Vec<(String, &ProgramView)> {
    let mut plcs: Vec<(String, &ProgramView)> = Vec::new();
    for program in &project.programs {
        // every block folder STEP 7 creates is named `Blocks`: its id then
        let mut plc = file_name(&program.name)
            .filter(|name| !name.eq_ignore_ascii_case("Blocks"))
            .unwrap_or_else(|| program.id().to_owned());
        if plcs.iter().any(|(taken, _)| *taken == plc) {
            plc = format!("{plc}_{}", program.id());
        }
        plcs.push((plc, program));
    }
    plcs
}

/// `fb6_Prog`, `db15`: the block by type and number, then its symbol.
pub(crate) fn block_stem(entry: &BlockEntry, symbol: Option<&str>) -> String {
    let block = entry.name.to_ascii_lowercase();
    match symbol.and_then(file_name) {
        Some(symbol) => format!("{block}_{symbol}"),
        None => block,
    }
}

/// `name` as a file name every file system takes: letters, digits, `-`
/// and `_`, the rest `_`, at most 40 characters; none when nothing is left.
fn file_name(name: &str) -> Option<String> {
    let mut out = String::new();
    for c in name.trim().chars() {
        let c = match c.is_ascii_alphanumeric() || c == '-' || c == '_' {
            true => c,
            false => '_',
        };
        if !(c == '_' && out.ends_with('_')) {
            out.push(c);
        }
    }
    let out = out.trim_matches('_');
    let out: String = out.chars().take(40).collect();
    (!out.is_empty()).then_some(out)
}

/// The record of the view's files by their hashes.
pub(crate) fn write_hashes(
    dir: &Path,
    project: &Path,
    names: &str,
    hashes: &BTreeMap<String, String>,
) -> Result<(), Failure> {
    let mut text = format!(
        "# Written by sclbench view: the files as rendered, a hash of each.\n\
         project = {:?}\nnames = {names:?}\n\n[files]\n",
        project.display().to_string()
    );
    for (file, hash) in hashes {
        text += &format!("{file:?} = {hash:?}\n");
    }
    let record = dir.join(RECORD);
    if let Some(parent) = record.parent() {
        fs::create_dir_all(parent).map_err(|e| io(&record, e))?;
    }
    fs::write(&record, text).map_err(|e| io(&record, e))
}

/// The accepted names of the layer as rendered: their ids (`ids:3-7,9`),
/// which change with every name accepted; `--apply` compares a file with
/// the project as it rendered under them.
pub(crate) fn names_mark(path: &Path) -> String {
    let ids = match crate::project::is_store(path) {
        true => sclbench_db::Store::open(path)
            .and_then(|store| store.names(Some(sclbench_db::NameStatus::Accepted)))
            .map(|rows| rows.iter().map(|r| r.id).collect::<BTreeSet<_>>())
            .unwrap_or_default(),
        false => BTreeSet::new(),
    };
    let mut runs: Vec<(i64, i64)> = Vec::new();
    for id in ids {
        match runs.last_mut() {
            Some((_, last)) if *last + 1 == id => *last = id,
            _ => runs.push((id, id)),
        }
    }
    let runs = runs.iter().map(|&(first, last)| match first == last {
        true => first.to_string(),
        false => format!("{first}-{last}"),
    });
    format!("ids:{}", runs.collect::<Vec<_>>().join(","))
}

/// The ids a names mark lists; none for a mark that is a hash, as a view
/// rendered before the ids were kept has.
pub(crate) fn marked_ids(mark: &str) -> Option<BTreeSet<i64>> {
    let list = mark.strip_prefix("ids:")?;
    let mut ids = BTreeSet::new();
    for run in list.split(',').filter(|r| !r.is_empty()) {
        let (first, last) = run.split_once('-').unwrap_or((run, run));
        ids.extend(first.parse::<i64>().ok()?..=last.parse::<i64>().ok()?);
    }
    Some(ids)
}

/// The names mark of a record [`write_hashes`] wrote.
pub(crate) fn read_names(text: &str) -> Option<String> {
    text.lines()
        .take_while(|line| line.trim() != "[files]")
        .find_map(|line| line.strip_prefix("names = "))
        .and_then(|v| {
            v.trim()
                .strip_prefix('"')?
                .strip_suffix('"')
                .map(str::to_owned)
        })
}

/// The `[files]` table of a record [`write_hashes`] wrote.
pub(crate) fn read_record(text: &str) -> BTreeMap<String, String> {
    text.lines()
        .skip_while(|line| line.trim() != "[files]")
        .skip(1)
        .filter_map(|line| {
            let (file, hash) = line.split_once(" = ")?;
            let unquote = |s: &str| {
                s.trim()
                    .strip_prefix('"')?
                    .strip_suffix('"')
                    .map(str::to_owned)
            };
            Some((unquote(file)?, unquote(hash)?))
        })
        .collect()
}

/// FNV-1a, 64 bits: the same on every machine and every build, which the
/// standard library's hasher is not.
pub(crate) fn hash_of(bytes: &[u8]) -> String {
    let hash = bytes.iter().fold(0xcbf2_9ce4_8422_2325_u64, |hash, &b| {
        (hash ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3)
    });
    format!("fnv1a64:{hash:016x}")
}

pub(crate) fn io(path: &Path, e: std::io::Error) -> Failure {
    Failure::input(format!("{}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::{file_name, hash_of, read_names, read_record};

    #[test]
    fn a_name_becomes_a_file_name() {
        // (name, file name)
        let cases = [
            ("Prog", Some("Prog")),
            ("S7 Program(1)", Some("S7_Program_1")),
            ("  Förderband / 2 ", Some("F_rderband_2")),
            ("***", None),
            ("Motor-Start", Some("Motor-Start")),
        ];
        for (name, want) in cases {
            assert_eq!(file_name(name).as_deref(), want, "{name}");
        }
    }

    #[test]
    fn a_record_reads_back_its_files() {
        let text = "project = \"/p/plant.sclb\"\nnames = \"fnv1a64:07\"\n\n[files]\n\"AGENTS.md\" = \"fnv1a64:00\"\n\"S7/Blocks/fb6.awl\" = \"fnv1a64:01\"\n";
        let files = read_record(text);
        assert_eq!(files.len(), 2);
        assert_eq!(files["S7/Blocks/fb6.awl"], "fnv1a64:01");
        assert_eq!(read_names(text).as_deref(), Some("fnv1a64:07"));
    }

    #[test]
    fn the_hash_is_fnv1a() {
        // FNV-1a 64 of "a", from the algorithm's published test vectors
        assert_eq!(hash_of(b"a"), "fnv1a64:af63dc4c8601ec8c");
        assert_eq!(hash_of(b""), "fnv1a64:cbf29ce484222325");
    }
}
