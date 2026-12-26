//! `sclbench view --apply`: takes the names an agent or the user wrote
//! into the view, in a `Symbols.sdf` or a lifted SCL file, into the name
//! layer, each through `rename` and its checks, proposed or, with
//! `--accept`, given. Other edits of the view are not taken; a file the
//! project now renders as the view has it counts as rendered again.

use crate::project::folder_view::render;
use crate::project::globals::SYMBOLS;
use crate::project::rendered::{
    RECORD, SYMBOLS_SDF, block_stem, changed, default_dir, hash_of, io, marked_ids, names_mark,
    plcs, read_names, read_record, write_hashes,
};
use crate::project::scl_names;
use crate::project::view::{BlockEntry, ProgramView, ProjectView};
use crate::{
    exit::Failure,
    naming::{self, Rename},
    symbols::symbol_key,
};
use sclbench_s7p::BlockType;
use std::{collections::BTreeMap, fs, path::Path};

pub fn apply(path: &Path, dir: Option<&Path>, accept: bool) -> Result<(), Failure> {
    let dir = dir.map_or_else(|| default_dir(path), Path::to_owned);
    let record = dir.join(RECORD);
    let text = fs::read_to_string(&record).map_err(|e| io(&record, e))?;
    let mut hashes = read_record(&text);
    // the other files still show the names as they were
    let names = read_names(&text).unwrap_or_default();
    let mut changed = changed(&dir, &hashes);
    let path = &crate::project::platform::canonicalize(path).map_err(|e| io(path, e))?;
    if !changed.is_empty() && names != names_mark(path) {
        // a file the project renders as it is now, its names accepted,
        // is taken before it is compared with the project as it was
        retake(path, &dir, &names, &changed, &mut hashes)?;
        changed = self::changed(&dir, &hashes);
    }
    if changed.is_empty() {
        return outln!("view\t{}\tas rendered, nothing to apply", dir.display());
    }
    // the files show the names as rendered: compared with the project as
    // it rendered then, a name accepted since is no edit
    let project = match (names != names_mark(path), marked_ids(&names)) {
        (false, _) => ProjectView::open(path),
        (true, Some(ids)) => ProjectView::open_as(path, Some(&ids)),
        (true, None) => {
            return Err(Failure::input(
                "names were accepted since the view was rendered and its record does not say \
                 which: render it again (`--restore` drops its changes)",
            ));
        }
    }
    .map_err(Failure::input)?;
    let ours = render(&project)?;
    let owners = owners(&project);
    let mut wanted = Vec::new();
    for file in &changed {
        let (Some(owner), Some(ours)) = (owners.get(file), ours.get(file)) else {
            outln!(
                "skip\t{file}\tonly names in Symbols.sdf, the lifted SCL and the STL of a DB, FC or FB are applied"
            )?;
            continue;
        };
        let Ok(theirs) = fs::read(dir.join(file)) else {
            outln!("skip\t{file}\tdeleted in the view")?;
            continue;
        };
        let program = project.programs.iter().find(|p| p.id() == owner.program);
        for change in file_changes(owner, program, ours, &theirs) {
            match change {
                Change::Renamed(rename) => wanted.push(rename),
                Change::Skipped(why) => outln!("skip\t{file}\t{why}")?,
            }
        }
    }
    let wanted = agreed(wanted)?;
    let renamed = names != names_mark(path);
    let refused = take(path, &project, renamed, &wanted, accept)?;
    retake(path, &dir, &names, &changed, &mut hashes)?;
    match refused {
        0 => Ok(()),
        n => Err(Failure::input(format!(
            "{n} names refused, the others taken"
        ))),
    }
}

/// Proposes, or with `accept` gives, the names and comments `wanted`
/// through `rename`; the files show `project` as rendered then, names
/// accepted since when `renamed`. The number refused.
fn take(
    path: &Path,
    project: &ProjectView,
    renamed: bool,
    wanted: &[Wanted],
    accept: bool,
) -> Result<usize, Failure> {
    let now = match renamed {
        true => Some(ProjectView::open(path).map_err(Failure::input)?),
        false => None,
    };
    let now = now.as_ref().unwrap_or(project);
    let mut refused = 0;
    for w in wanted {
        let var = positional(project, w);
        if in_effect(now, w, &var) {
            outln!("already\t{}\t{}\t{}", w.block, w.var, w.name)?;
            continue;
        }
        let request = Rename {
            folder: Some(&w.program),
            block: &w.block,
            var: &var,
            name: &w.name,
            comment: &w.comment,
            why: "edited in the view",
            data_type: None,
            accept,
        };
        if let Err(e) = naming::rename(path, &request) {
            outln!(
                "refused\t{}\t{}\t{}\t{}",
                w.block,
                w.var,
                w.name,
                e.message()
            )?;
            refused += 1;
        }
    }
    Ok(refused)
}

/// The positional name of the variable `w` names as the files show it
/// (`project`, as rendered then); a symbol's key is its own.
fn positional(project: &ProjectView, w: &Wanted) -> String {
    let program = project.programs.iter().find(|p| p.id() == w.program);
    program
        .and_then(|p| p.variables(&w.block))
        .and_then(|list| list.into_iter().find(|v| v.name == w.var))
        .map_or_else(|| w.var.clone(), |v| v.var)
}

/// Whether the project (`now`) has the name and comment `w` asks for
/// already: a file not rendered since its names were accepted asks again.
fn in_effect(now: &ProjectView, w: &Wanted, var: &str) -> bool {
    let Some(program) = now.programs.iter().find(|p| p.id() == w.program) else {
        return false;
    };
    let shown = match w.block == SYMBOLS {
        true => program.symbol_name(var).map(str::to_owned),
        false => program
            .variables(&w.block)
            .and_then(|list| list.into_iter().find(|v| v.var == var))
            .map(|v| v.shown_leaf().to_owned()),
    };
    let comment = crate::project::names::one_line(&w.comment);
    shown.as_deref() == Some(w.name.as_str())
        && comment.is_none_or(|c| c == program.comment(&w.block, var))
}

/// The renames wanted once each, a member before its root (`recipe.STAT2`
/// is found under the name the root has until the root's new name is
/// taken); a variable two files rename differently is skipped.
fn agreed(mut wanted: Vec<Wanted>) -> Result<Vec<Wanted>, Failure> {
    wanted.sort_by(|a, b| (&a.program, &a.block, &a.var).cmp(&(&b.program, &b.block, &b.var)));
    let mut agreed = Vec::new();
    for group in
        wanted.chunk_by(|a, b| (&a.program, &a.block, &a.var) == (&b.program, &b.block, &b.var))
    {
        let Some(first) = group.first() else { continue };
        let leaf = first.var.rsplit('.').next().unwrap_or(&first.var);
        // a file giving a comment only keeps the name shown
        let distinct = |of: &dyn Fn(&Wanted) -> Option<&str>| {
            let mut found = group.iter().filter_map(of).collect::<Vec<_>>();
            found.sort_unstable();
            found.dedup();
            found
        };
        let names = distinct(&|w| (w.name != leaf).then_some(w.name.as_str()));
        let comments = distinct(&|w| (!w.comment.is_empty()).then_some(w.comment.as_str()));
        let (what, differ) = match (names.len(), comments.len()) {
            (2.., _) => ("renamed", names),
            (_, 2..) => ("commented", comments),
            _ => {
                agreed.push(Wanted {
                    name: names.first().map_or(leaf, |n| n).to_owned(),
                    comment: comments.first().copied().unwrap_or_default().to_owned(),
                    ..first.clone()
                });
                continue;
            }
        };
        outln!(
            "skip\t{}\t{}: {what} differently in two files ({})",
            first.block,
            first.var,
            differ.join(", ")
        )?;
    }
    agreed.sort_by_key(|w| std::cmp::Reverse(w.var.matches('.').count()));
    Ok(agreed)
}

/// The program and block whose names a file of the view shows: SYMBOLS
/// for a `Symbols.sdf`, the block for its lifted SCL.
#[derive(Debug, Clone)]
struct FileOwner {
    program: String,
    block: String,
}

fn owners(project: &ProjectView) -> BTreeMap<String, FileOwner> {
    let mut owners = BTreeMap::new();
    for (plc, program) in plcs(project) {
        let owner = |block: &str| FileOwner {
            program: program.id().to_owned(),
            block: block.to_owned(),
        };
        owners.insert(format!("{plc}/{SYMBOLS_SDF}"), owner(SYMBOLS));
        for entry in program.entries() {
            let stem = block_stem(entry, program.block_symbol(entry).as_deref());
            if entry.liftable() {
                owners.insert(format!("{plc}/Source/{stem}.scl"), owner(&entry.name));
            }
            // a DB's source names its members as SCL does, an FC's or FB's
            // STL its variables (`#STAT3`) and calls (`CALL FC 5 (`)
            if entry.liftable() || entry.kind == BlockType::Db {
                owners.insert(format!("{plc}/Blocks/{stem}.awl"), owner(&entry.name));
            }
        }
    }
    owners
}

/// The renames file `theirs` asks for against `ours`, as rendered.
fn file_changes(
    owner: &FileOwner,
    program: Option<&ProgramView>,
    ours: &str,
    theirs: &[u8],
) -> Vec<Change> {
    let rename = |block: &str, var: String, name: String| {
        Change::Renamed(Wanted {
            program: owner.program.clone(),
            block: block.to_owned(),
            var,
            name,
            comment: String::new(),
        })
    };
    if owner.block == SYMBOLS {
        return symbol_changes(ours, theirs)
            .into_iter()
            .map(|change| match change {
                SdfChange::Renamed { key, name, comment } => Change::Renamed(Wanted {
                    program: owner.program.clone(),
                    block: SYMBOLS.to_owned(),
                    var: key,
                    name,
                    comment,
                }),
                SdfChange::Skipped(why) => Change::Skipped(why),
            })
            .collect();
    }
    let theirs = String::from_utf8_lossy(theirs);
    let renames = match scl_names::renames(ours, &theirs) {
        Ok(renames) => renames,
        Err(why) => return vec![Change::Skipped(why)],
    };
    // the block declaring what a file names
    let block = |of: scl_names::Owner, var: &str| match of {
        scl_names::Owner::Symbol => Ok(SYMBOLS.to_owned()),
        scl_names::Owner::Of(spelled) => program
            .and_then(|p| declaring_block(p, &spelled))
            .ok_or_else(|| format!("{var}: {spelled} is no block of the program")),
        scl_names::Owner::Block => Ok(program
            .and_then(|p| declaring_block(p, &owner.block))
            .unwrap_or_else(|| owner.block.clone())),
        scl_names::Owner::Unknown => Err(format!("{var}: whose name is unknown")),
    };
    let changes = renames
        .changes
        .into_iter()
        .map(|r| match block(r.owner, &r.old) {
            Ok(block) => rename(&block, r.old, r.new),
            Err(why) => Change::Skipped(why),
        });
    let comments = renames
        .comments
        .into_iter()
        .map(|c| match block(c.owner, &c.var) {
            Ok(block) => Change::Renamed(Wanted {
                program: owner.program.clone(),
                block,
                var: c.var,
                name: c.name,
                comment: c.comment,
            }),
            Err(why) => Change::Skipped(why),
        });
    changes
        .chain(comments)
        .chain(renames.skipped.into_iter().map(Change::Skipped))
        .collect()
}

/// The block declaring the members of the FB, FC or DB `spelled` names,
/// as the file spells it (`FB61`, `DB10` or a symbol): an instance DB's
/// are its FB's.
fn declaring_block(program: &ProgramView, spelled: &str) -> Option<String> {
    let named = |e: &&BlockEntry| {
        program
            .block_symbol(e)
            .is_some_and(|symbol| symbol.eq_ignore_ascii_case(spelled))
    };
    let block = match symbol_key(spelled) {
        Some(key) => key.replace(' ', ""),
        None => program.entries().find(named)?.name.clone(),
    };
    let db = block.strip_prefix("DB").and_then(|n| n.parse().ok());
    match db.and_then(|db| program.instance_fb(db)) {
        Some(fb) => Some(format!("FB{fb}")),
        None => Some(block),
    }
}

/// A rename a file of the view asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Wanted {
    program: String,
    block: String,
    /// The name shown now, or a symbol's address.
    var: String,
    name: String,
    /// The comment the file gives the declaration, empty for none.
    comment: String,
}

#[derive(Debug, PartialEq, Eq)]
enum Change {
    Renamed(Wanted),
    /// A change the layer cannot take, and why.
    Skipped(String),
}

/// Records the changed files the project now renders as the view has them
/// as rendered, so the next rendering does not refuse them.
fn retake(
    path: &Path,
    dir: &Path,
    names: &str,
    changed: &[String],
    hashes: &mut BTreeMap<String, String>,
) -> Result<(), Failure> {
    let project = ProjectView::open(path).map_err(Failure::input)?;
    let files = render(&project)?;
    for file in changed {
        let (Some(ours), Ok(theirs)) = (files.get(file), fs::read(dir.join(file))) else {
            continue;
        };
        if ours.as_bytes() == theirs {
            hashes.insert(file.clone(), hash_of(&theirs));
            outln!("taken\t{file}")?;
        }
    }
    write_hashes(dir, path, names, hashes)
}

#[derive(Debug, PartialEq, Eq)]
enum SdfChange {
    /// The symbol at `key` (`M 10.3`) has another name or comment in the
    /// view; `comment` is empty when it is the one rendered.
    Renamed {
        key: String,
        name: String,
        comment: String,
    },
    /// A change the layer cannot take, and why.
    Skipped(String),
}

/// What the view's SDF `theirs` changes against the one rendered,
/// `ours`: renames and comments by address; a row added, removed or moved
/// to another address is a change of the table, not of a name, and a
/// system block or a VAT keeps the name it has.
fn symbol_changes(ours: &str, theirs: &[u8]) -> Vec<SdfChange> {
    let ours = rows(ours.as_bytes()).0;
    let (theirs, mut changes) = rows(theirs);
    for (address, row) in &theirs {
        let key = symbol_key(address);
        let skip = |why: &str| SdfChange::Skipped(format!("{address}: {why}"));
        let Some(was) = ours.get(address) else {
            changes.push(skip("a row added, the table is not changed"));
            continue;
        };
        let comment = match (was.comment.is_empty(), row.comment == was.comment) {
            (_, true) => String::new(),
            (false, false) if row.comment.is_empty() => {
                changes.push(skip("a comment removed is not taken"));
                String::new()
            }
            (_, false) => row.comment.clone(),
        };
        if was.name == row.name && comment.is_empty() {
            continue;
        }
        match key {
            _ if row.name.is_empty() => changes.push(skip("a name cannot be removed")),
            Some(key) => changes.push(SdfChange::Renamed {
                key,
                name: row.name.clone(),
                comment,
            }),
            None => changes.push(skip("not a symbol the layer names")),
        }
    }
    for address in ours.keys().filter(|a| !theirs.contains_key(*a)) {
        changes.push(SdfChange::Skipped(format!(
            "{address}: a row removed, the table is not changed"
        )));
    }
    changes
}

/// A row of an SDF as the layer reads it.
struct SdfRow {
    name: String,
    comment: String,
}

/// The rows of an SDF by address as the layer spells it (`M 10.3`,
/// `SFC 20`), and the rows that cannot be read.
fn rows(sdf: &[u8]) -> (BTreeMap<String, SdfRow>, Vec<SdfChange>) {
    let parse = sclbench_awl::parse_sdf(sdf);
    let skipped = parse
        .diagnostics
        .iter()
        .map(|d| SdfChange::Skipped(format!("line {}: {}", d.line, d.message)))
        .collect::<Vec<_>>();
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).trim().to_owned();
    let rows = parse
        .entries
        .iter()
        .map(|entry| {
            let row = SdfRow {
                name: text(&entry.name),
                comment: text(&entry.comment),
            };
            (spaced(&text(&entry.address)), row)
        })
        .collect();
    (rows, skipped)
}

/// `M       1.0` as `M 1.0`, the spelling of [`symbol_key`].
fn spaced(address: &str) -> String {
    let compact = address
        .split_whitespace()
        .collect::<String>()
        .to_ascii_uppercase();
    match compact.find(|c: char| c.is_ascii_digit()) {
        Some(at) if at > 0 => format!("{} {}", &compact[..at], &compact[at..]),
        _ => compact,
    }
}

#[cfg(test)]
mod tests {
    use super::{SdfChange, symbol_changes};

    fn row(name: &str, address: &str) -> String {
        commented(name, address, "")
    }

    fn commented(name: &str, address: &str, comment: &str) -> String {
        format!("\"{name:<24}\",\"{address:<12}\",\"BOOL      \",\"{comment:<80}\"\r\n")
    }

    #[test]
    fn a_name_changed_in_the_view_is_a_rename() {
        let ours = row("start", "I       1.0") + &row("pump", "Q       4.0");
        let theirs = row("start_button", "I       1.0") + &row("pump", "Q       4.0");
        let want = [SdfChange::Renamed {
            key: "I 1.0".into(),
            name: "start_button".into(),
            comment: String::new(),
        }];
        assert_eq!(symbol_changes(&ours, theirs.as_bytes()), want);
    }

    #[test]
    fn a_comment_changed_in_the_view_is_the_symbols_comment() {
        // (ours, theirs, the change wanted: name and comment, or a skip)
        let renamed = |name: &str, comment: &str| SdfChange::Renamed {
            key: "I 1.0".into(),
            name: name.into(),
            comment: comment.into(),
        };
        let removed = SdfChange::Skipped("I 1.0: a comment removed is not taken".into());
        let cases = [
            (
                ("start", ""),
                ("start", "start button"),
                vec![renamed("start", "start button")],
            ),
            (
                ("start", "old"),
                ("start", "new"),
                vec![renamed("start", "new")],
            ),
            (("start", "old"), ("go", "old"), vec![renamed("go", "")]),
            (("start", "old"), ("start", "old"), vec![]),
            (("start", "old"), ("start", ""), vec![removed]),
        ];
        for ((name, comment), (new, new_comment), want) in cases {
            let ours = commented(name, "I       1.0", comment);
            let theirs = commented(new, "I       1.0", new_comment);
            assert_eq!(
                symbol_changes(&ours, theirs.as_bytes()),
                want,
                "{new} {new_comment}"
            );
        }
    }

    #[test]
    fn rows_added_removed_or_emptied_are_not_names() {
        // (theirs, the start of the reason)
        let ours = row("start", "I       1.0");
        let system = row("BLKMOV", "SFC    20");
        let renamed = row("COPY", "SFC    20");
        let only = |changes: &[SdfChange], want: &str| matches!(changes, [SdfChange::Skipped(why)] if why.starts_with(want));
        assert!(only(
            &symbol_changes(&system, renamed.as_bytes()),
            "SFC 20: not a symbol"
        ));
        assert!(symbol_changes(&system, system.as_bytes()).is_empty());
        let cases = [
            (row("", "I       1.0"), "I 1.0: a name cannot"),
            (String::new(), "I 1.0: a row removed"),
            (
                ours.clone() + &row("x", "M       2.0"),
                "M 2.0: a row added",
            ),
            (ours.clone() + "\"x\"\r\n", "line 2: expected"),
            (ours.clone() + &row("x", "SFC    20"), "SFC 20: a row added"),
        ];
        for (theirs, want) in cases {
            let changes = symbol_changes(&ours, theirs.as_bytes());
            assert!(only(&changes, want), "{want}: {changes:?}");
        }
    }
}
