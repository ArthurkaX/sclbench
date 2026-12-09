//! `sclbench view`: the project rendered as a folder of plain text for git,
//! editors and agents (docs/DESIGN.md, Text view). Every block's STL (a
//! DB's or UDT's source) goes to `<plc>/Blocks/`, the lifted SCL of an FC
//! or FB to `<plc>/Source/`, under the names the project and its layer
//! give. `.sclbench/view.toml` records what was written with a hash of
//! each file, so a view whose files were edited since is not rendered
//! over: those edits are not taken into the project yet.

use super::view::{BlockEntry, ProgramView, ProjectView, Status};
use crate::exit::Failure;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

pub(crate) const RECORD: &str = ".sclbench/view.toml";
/// The program's symbol table in its folder of the view.
pub(crate) const SYMBOLS_SDF: &str = "Symbols/Symbols.sdf";

/// `restore`: render over the files changed since, dropping the changes.
pub fn run(path: &Path, dir: Option<&Path>, restore: bool) -> Result<(), Failure> {
    let dir = match dir {
        Some(dir) => dir.to_owned(),
        None => default_dir(path),
    };
    let previous = previous_files(&dir, restore)?;
    let path = &crate::project::platform::canonicalize(path).map_err(|e| io(path, e))?;
    let project = ProjectView::open(path).map_err(Failure::input)?;
    let files = render(&project)?;
    for (file, text) in &files {
        let target = dir.join(file);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|e| io(&target, e))?;
        }
        fs::write(&target, text).map_err(|e| io(&target, e))?;
    }
    for gone in previous.keys().filter(|f| !files.contains_key(*f)) {
        let target = dir.join(gone);
        fs::remove_file(&target).map_err(|e| io(&target, e))?;
    }
    write_record(&dir, path, &names_mark(path), &files)?;
    let sources = files.keys().filter(|f| f.contains("/Source/")).count();
    outln!(
        "view\t{}\t{} files, {} lifted to SCL",
        dir.display(),
        files.len(),
        sources
    )
}

/// The changes of the view's files against the project as it renders now:
/// per file, the lines from the first that differs to the last, as the
/// project has them (`-`) and as the view has them (`+`).
pub fn diff(path: &Path, dir: Option<&Path>) -> Result<(), Failure> {
    let dir = match dir {
        Some(dir) => dir.to_owned(),
        None => default_dir(path),
    };
    let record = dir.join(RECORD);
    let text = fs::read_to_string(&record).map_err(|e| io(&record, e))?;
    let changed = changed(&dir, &read_record(&text));
    if changed.is_empty() {
        return outln!("view\t{}\tas rendered", dir.display());
    }
    let project = ProjectView::open(path).map_err(Failure::input)?;
    let files = render(&project)?;
    for file in &changed {
        let theirs = fs::read(dir.join(file))
            .ok()
            .map(|b| String::from_utf8_lossy(&b).into_owned());
        outln!("diff\t{file}")?;
        match (files.get(file), theirs) {
            (_, None) => outln!("deleted in the view")?,
            (None, Some(_)) => outln!("the project no longer has it")?,
            (Some(ours), Some(theirs)) => print_hunk(ours, &theirs)?,
        }
    }
    Ok(())
}

fn print_hunk(ours: &str, theirs: &str) -> Result<(), Failure> {
    let Some(hunk) = Hunk::of(ours, theirs) else {
        return outln!("same as the project renders it now");
    };
    outln!("@@ line {}", hunk.line)?;
    for line in hunk.removed {
        outln!("-{line}")?;
    }
    for line in hunk.added {
        outln!("+{line}")?;
    }
    Ok(())
}

/// The lines between the common start and the common end of two texts.
#[derive(Debug, PartialEq, Eq)]
struct Hunk<'a> {
    /// The first line that differs, counted from 1.
    line: usize,
    removed: Vec<&'a str>,
    added: Vec<&'a str>,
}

impl<'a> Hunk<'a> {
    fn of(ours: &'a str, theirs: &'a str) -> Option<Self> {
        let ours = ours.lines().collect::<Vec<_>>();
        let theirs = theirs.lines().collect::<Vec<_>>();
        let start = ours.iter().zip(&theirs).take_while(|(a, b)| a == b).count();
        let (ours_rest, theirs_rest) = (&ours[start..], &theirs[start..]);
        let end = ours_rest
            .iter()
            .rev()
            .zip(theirs_rest.iter().rev())
            .take_while(|(a, b)| a == b)
            .count();
        let removed = ours_rest[..ours_rest.len() - end].to_vec();
        let added = theirs_rest[..theirs_rest.len() - end].to_vec();
        (!removed.is_empty() || !added.is_empty()).then_some(Hunk {
            line: start + 1,
            removed,
            added,
        })
    }
}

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

/// The files the last rendering wrote, by path; refused when one of them
/// was changed or deleted since (unless `restore`), or when `dir` holds
/// files but is no view.
fn previous_files(dir: &Path, restore: bool) -> Result<BTreeMap<String, String>, Failure> {
    let record = dir.join(RECORD);
    if !record.exists() {
        let empty = fs::read_dir(dir).map_or(true, |mut entries| entries.next().is_none());
        return match empty {
            true => Ok(BTreeMap::new()),
            false => Err(Failure::input(format!(
                "{}: the folder holds files but no {RECORD}: not a view, nothing written",
                dir.display()
            ))),
        };
    }
    let text = fs::read_to_string(&record).map_err(|e| io(&record, e))?;
    let files = read_record(&text);
    let changed = changed(dir, &files);
    match changed.as_slice() {
        [] => Ok(files),
        _ if restore => Ok(files),
        _ => Err(Failure::input(format!(
            "the view has changes the project does not have, nothing written \
             (`--restore` drops them): {}",
            changed.join(", ")
        ))),
    }
}

/// Every file of the view by its path in the view, `/` separated.
pub(crate) fn render(project: &ProjectView) -> Result<BTreeMap<String, String>, Failure> {
    let mut files = BTreeMap::new();
    files.insert("AGENTS.md".to_owned(), agents_md(project));
    for (plc, program) in plcs(project) {
        render_program(program, &plc, &mut files);
    }
    Ok(files)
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

fn render_program(program: &ProgramView, plc: &str, files: &mut BTreeMap<String, String>) {
    files.insert(format!("{plc}/{SYMBOLS_SDF}"), program.sdf());
    for (entry, text) in program.texts() {
        let Ok(text) = text else {
            continue;
        };
        let stem = block_stem(entry, program.block_symbol(entry).as_deref());
        files.insert(format!("{plc}/Blocks/{stem}.awl"), ended(text));
        if let Status::Lifted(source) = program.lift(entry) {
            files.insert(format!("{plc}/Source/{stem}.scl"), ended(source));
        }
    }
}

fn ended(mut text: String) -> String {
    if !text.ends_with('\n') {
        text.push('\n');
    }
    text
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

fn agents_md(project: &ProjectView) -> String {
    let path = project.path.display();
    format!(
        "# Agent instructions\n\n\
         Generated by `sclbench view`; do not edit, it is rendered again.\n\n\
         This folder is a view of the project `{path}`: the project is primary.\n\
         Start with `sclbench status {path}`.\n\n\
         - `<plc>/Blocks/` holds every block as STL (a DB or UDT as its source),\n  \
           `<plc>/Source/` the FCs and FBs lifted back to SCL.\n\
         - An STL line addressing a DB member absolutely ends with a comment naming\n  \
           it (`L DB15.DBW 6  // DB15.speed`, `part of`, `spans` or `padding` when\n  \
           it is no one member), and so does a lifted SCL line accessing one by\n  \
           address (`DB15.DW[6]`). `sclbench addr {path} DB15.DBW 6` gives the same\n  \
           for any address, with the member's type and its multi-instance.\n\
         - `<plc>/Symbols/Symbols.sdf` is the symbol table. A name changed there,\n  \
           in a lifted SCL file or in a block's STL in `Blocks/` (the same\n  \
           everywhere it stands in the file, no other change) is\n  \
           proposed with `sclbench view {path} --apply`: a variable of the block, a\n  \
           member of an instance or a formal parameter in the FB or FC declaring it,\n  \
           a member of a global DB (`DB41.STAT22.STAT24`) in that DB. A `// comment`\n  \
           written after a declaration, or the comment field of a symbol's row\n  \
           in `Symbols.sdf` (80 characters at most), is proposed as its comment.\n\
         - A memory word the code uses as a number gets its type with its name:\n  \
           `sclbench rename {path} SYMBOLS MW12 speed --type INT` (a type changed in\n  \
           `Symbols.sdf` is not taken). `(stored INT)` in `sclbench symbols` is the\n  \
           sign: SCL stores `L 50` only into a word its symbol types INT.\n\
         - A STRUCT passed whole to a STRUCT formal, and its overlay views\n  \
           (`..._overlay`), take their member names from the formal: name the\n  \
           member in the called block (`sclbench vars` marks such members). A\n  \
           TEMP passed to formals named apart is passed to the others through a\n  \
           view (`TEMP3_IN1 AT TEMP3`), which names nothing of its own.\n\
         - `sclbench grep {path} 'DB15\\.DBW 6|\"Recipe\"\\.speed'` searches the code of\n  \
           every block at once, as these files hold it (`BLOCK<TAB>LINE<TAB>TEXT`;\n  \
           `--stl` the STL of lifted blocks too, `--count`, `--block FB10,FC7`).\n\
         - `sclbench vars {path} FB10` counts how often each variable is read and\n  \
           written (own code, then other blocks through FB10's instance DBs and\n  \
           the FBs holding it as a multi-instance); one marked `unused` is\n  \
           touched by no code and needs no name.\n\
         - Other edits here are not taken into the project: the name layer is\n  \
           also worked with `sclbench context`, `sclbench rename` and\n  \
           `sclbench propose`; render the view again with `sclbench view {path}`.\n\
         - `sclbench context {path} FB10` prints all that is known of a block; of a\n  \
           large one ask for less: `--only vars,uses` (the kinds of lines),\n  \
           `--var STAT2` (that variable and its members: their uses, values and the\n  \
           numbered lines of the code naming them), `--values all`. Use lines inside\n  \
           the same statements follow a `within` line and end `in …` and what lies\n  \
           below it. `sclbench vars {path} DB15 --depth 1` lists a large DB's top\n  \
           level, each STRUCT or ARRAY with the count of members below it.\n\
         - A proposal of yours to correct: `sclbench propose {path} --file F --replace`\n  \
           puts the new one in its place (the old one is withdrawn); `sclbench\n  \
           withdraw {path} 8` takes proposal #8 back. Decided names stay.\n\
         - Blocks copied from one another (one per drive, per conveyor) are named\n  \
           once: `sclbench propose {path} --like FB10 FB11` proposes FB10's names\n  \
           for FB11 when both are declared alike, and names the first difference\n  \
           when they are not.\n"
    )
}

fn write_record(
    dir: &Path,
    project: &Path,
    names: &str,
    files: &BTreeMap<String, String>,
) -> Result<(), Failure> {
    let hashes = files
        .iter()
        .map(|(file, content)| (file.clone(), hash_of(content.as_bytes())))
        .collect();
    write_hashes(dir, project, names, &hashes)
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

/// The `[files]` table of a record [`write_record`] wrote.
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
    use super::{Hunk, file_name, hash_of, read_names, read_record};

    #[test]
    fn a_hunk_is_what_lies_between_the_common_ends() {
        type Want = Option<(usize, &'static [&'static str], &'static [&'static str])>;
        // (ours, theirs, first line, removed, added)
        let cases: [(&str, &str, Want); 4] = [
            ("a\nb\nc\n", "a\nb\nc\n", None),
            ("a\nb\nc\n", "a\nx\nc\n", Some((2, &["b"], &["x"]))),
            ("a\nc\n", "a\nb\nc\n", Some((2, &[], &["b"]))),
            ("a\nb\n", "a\n", Some((2, &["b"], &[]))),
        ];
        for (ours, theirs, want) in cases {
            let got = Hunk::of(ours, theirs);
            let want = want.map(|(line, removed, added)| Hunk {
                line,
                removed: removed.to_vec(),
                added: added.to_vec(),
            });
            assert_eq!(got, want, "{ours:?} {theirs:?}");
        }
    }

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
