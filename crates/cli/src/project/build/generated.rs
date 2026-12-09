//! The source a build writes for one block when no edit of it is in force, for
//! `sclbench edit`: computed as `build` does ([`generated`], the whole
//! program prepared and built), or read from a build already written
//! ([`from_build`], no lift).

use super::{
    COPY, LIBRARY, ORDER, PUT_BACK, Prepared, RECORD, REGENERATE, build_with, chosen, prepare,
    stored_edits, wrap,
};
use crate::exit::Failure;
use crate::project::{
    folder_view::{hash_of, io, plcs, read_record},
    platform::canonicalize,
};
use sclbench_s7p::BlockType;
use std::{fs, path::Path};

/// The source a build writes for one block without its own edit.
pub struct Generated {
    /// The block folder holding the block.
    pub folder: String,
    pub kind: BlockType,
    /// The file name in the program's folder of the build.
    pub file: String,
    /// The text, LF line ends.
    pub text: String,
}

/// A block `generated` found in one folder, with the source the build writes for it.
struct Found {
    folder: String,
    kind: BlockType,
    /// Compiled from its source for its users, the original put back after.
    put_back: bool,
    /// The file and its text, LF line ends; none for a block the build copies.
    source: Option<(String, String)>,
}

/// What the build of `path` writes for `block` when no edit of it is in force,
/// for `sclbench edit`: refused for a block the build copies, as there is
/// no source to edit (the lifter refuses it, or it is STL, an OB, a system
/// block, a DB copied for its values). It prepares and builds the whole
/// program as `build` does: a block's text depends on the others (the UDTs
/// the calls show, the member names of the DBs passed whole, the names left
/// out of a copied block, the cycles), so on a real upload it takes ~11 s; [`from_build`]
/// reads a build already written instead.
pub fn generated(
    path: &Path,
    folder: Option<&str>,
    block: &str,
    proposed: bool,
) -> Result<Generated, Failure> {
    let path = &canonicalize(path).map_err(|e| io(path, e))?;
    let Prepared { project, .. } = prepare(path, folder, proposed)?;
    let edits = stored_edits(path)?;
    let mut found = Vec::new();
    for (_, program) in chosen(&project, folder)? {
        // a UDT the build writes from a DB's layout or from the calls is no
        // block of the folder, and a source the build writes all the same
        let kind = match program.entry(block) {
            Some(entry) => entry.kind,
            None if block.starts_with("UDT") => BlockType::Udt,
            None => continue,
        };
        // the other blocks' edits in force, as `build` writes the block: an
        // instance DB's values follow its FB's edited declarations
        let mut others = edits.get(program.id()).cloned().unwrap_or_default();
        others.remove(block);
        let built = build_with(program, &others);
        // a DB compiled from its source only for the SCL naming it goes back
        // as the original after: an edit of it would not stay
        let put_back = built.put_back.contains(block);
        // the last: an FB in a cycle has a stub of its declarations first
        let file = (built.order.iter())
            .rfind(|i| i.block == block)
            .and_then(|i| i.file.clone())
            .filter(|_| !put_back);
        if program.entry(block).is_none() && file.is_none() {
            continue;
        }
        found.push(Found {
            folder: program.id().to_owned(),
            kind,
            put_back,
            source: file.map(|f| {
                let text = built.files.get(&f).map(|t| t.replace("\r\n", "\n"));
                (f, text.unwrap_or_default())
            }),
        });
    }
    let Found {
        folder,
        kind,
        put_back,
        source,
    } = one(found, block)?;
    let Some((file, text)) = source else {
        return Err(Failure::input(not_editable(block, put_back)));
    };
    Ok(Generated {
        folder,
        kind,
        file,
        text,
    })
}

/// Why `block` has no source to edit: the build copies it, or compiles it
/// only for its users and puts the original back.
fn not_editable(block: &str, put_back: bool) -> String {
    match put_back {
        true => format!(
            "{block} compiles from its source only for the blocks naming it, and the import \
             puts the original back after (a DB another package made, an F-DB): an edit of it \
             would not reach the PLC"
        ),
        false => format!(
            "{block} is copied as the project holds it (the lifter refuses it, or it is not \
             SCL, an OB, a system block, a DB copied for its values): the build writes no \
             source of it to edit"
        ),
    }
}

/// `text` as a build writes it, LF line ends: a line too long for STEP 7
/// wrapped ([`wrap::crlf`]). An edit built is in the build in this form.
pub fn as_written(text: &str) -> String {
    wrap::crlf(text).replace("\r\n", "\n")
}

/// What the build in `dir` wrote for `block` (as [`generated`], without a
/// lift): the build's record names this `.sclb` and the same `proposed`,
/// `order.txt` gives the block a source of its own, and the file is as the
/// build wrote it. A build that took an edit holds the edit's text: the
/// caller takes the generated text from that edit's row. The build may be
/// older than the names: the next build says so (an edit made over another
/// generated text).
pub fn from_build(
    path: &Path,
    dir: &Path,
    folder: Option<&str>,
    block: &str,
    proposed: bool,
) -> Result<Generated, Failure> {
    let path = &canonicalize(path).map_err(|e| io(path, e))?;
    let record = dir.join(RECORD);
    let text = fs::read_to_string(&record)
        .map_err(|e| Failure::input(format!("{}: {e}: not a build", record.display())))?;
    check_record(&text, path, proposed)
        .map_err(|why| Failure::input(format!("{}: {why}", dir.display())))?;
    let hashes = read_record(&text);
    let project = super::super::context::open(path, false)?;
    let mut found = Vec::new();
    for (plc, program) in plcs(&project) {
        if folder.is_some_and(|f| !program.id().eq_ignore_ascii_case(f)) {
            continue;
        }
        let kind = match program.entry(block) {
            Some(entry) => entry.kind,
            // written by the build, not a block of the folder: in its order
            None if block.starts_with("UDT") && written(dir, &plc, block) => BlockType::Udt,
            None => continue,
        };
        found.push((plc, program.id().to_owned(), kind));
    }
    let (plc, folder, kind) = one(found, block)?;
    let order = dir.join(&plc).join(ORDER);
    let order = fs::read_to_string(&order).map_err(|e| io(&order, e))?;
    let Some((file, put_back)) = order_line(&order, block) else {
        return Err(Failure::input(format!(
            "{block}: not in {plc}/{ORDER} of {}: a build of another project or before the \
             block was there",
            dir.display()
        )));
    };
    let Some(file) = file.filter(|_| !put_back) else {
        return Err(Failure::input(not_editable(block, put_back)));
    };
    let at = dir.join(&plc).join(&file);
    let bytes = fs::read(&at).map_err(|e| io(&at, e))?;
    if hashes.get(&format!("{plc}/{file}")) != Some(&hash_of(&bytes)) {
        return Err(Failure::input(format!(
            "{}: not as the build wrote it (changed in place?): build again, or edit a copy",
            at.display()
        )));
    }
    Ok(Generated {
        folder,
        kind,
        file,
        text: crate::text::read(&bytes).text,
    })
}

/// Whether the build in `dir` compiles `block` from a source in folder `plc`.
fn written(dir: &Path, plc: &str, block: &str) -> bool {
    fs::read_to_string(dir.join(plc).join(ORDER))
        .is_ok_and(|order| order_line(&order, block).is_some_and(|(file, _)| file.is_some()))
}

/// Whether a build's record is of the `.sclb` at `path`, built with or
/// without the proposals as `proposed` asks.
fn check_record(text: &str, path: &Path, proposed: bool) -> Result<(), String> {
    let value = |key: &str| {
        text.lines()
            .take_while(|line| line.trim() != "[files]")
            .find_map(|line| line.strip_prefix(key)?.trim_start().strip_prefix("= "))
            .map(|v| v.trim().trim_matches('"').to_owned())
    };
    let built = value("project").unwrap_or_default();
    let same = canonicalize(Path::new(&built)).is_ok_and(|built| built == path);
    if !same {
        return Err(format!("built from {built}, not from {}", path.display()));
    }
    let was = value("proposed").is_some_and(|v| v == "true");
    match (was, proposed) {
        (true, false) => Err("built with --proposed: give --proposed too".to_owned()),
        (false, true) => Err("built without --proposed: leave --proposed out".to_owned()),
        _ => Ok(()),
    }
}

/// The block's line of an `order.txt`: its file when it compiles from its
/// own source (none for a copy, a library block, a generated source), and
/// whether its original goes back after. The last line of the block: an FB
/// in a cycle compiles first from a stub of its declarations (`_decl.scl`,
/// the lifted block's, which an edit does not change), its own source later.
fn order_line(order: &str, block: &str) -> Option<(Option<String>, bool)> {
    order.lines().rev().find_map(|line| {
        let mut words = line.split('\t').map(str::trim);
        if words.next()? != block {
            return None;
        }
        let how = words.next()?;
        let back = words.next() == Some(PUT_BACK);
        let source = ![COPY, LIBRARY, REGENERATE].contains(&how);
        Some((source.then(|| how.to_owned()), back))
    })
}

/// The one item found, or why not one.
fn one<T>(mut found: Vec<T>, block: &str) -> Result<T, Failure> {
    match (found.pop(), found.is_empty()) {
        (None, _) => Err(Failure::input(format!("{block}: no such block"))),
        (Some(item), true) => Ok(item),
        (Some(_), false) => Err(Failure::input(format!(
            "{block} is in several block folders: give --folder"
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_order_line_gives_the_blocks_own_source() {
        let order = "SFB4\tlibrary\r\nUDT3\tudt3.awl\r\nFC2\tgenerate\r\nDB70\tdb70.awl\toriginal\r\n\
                     FB10\tfb10_Pump_decl.scl\r\nDB10\tdb10.awl\r\nFB10\tfb10_Pump.scl\r\nOB1\tcopy\r\n";
        // block, its file, put back after
        let cases = [
            ("FB10", Some((Some("fb10_Pump.scl"), false))),
            ("UDT3", Some((Some("udt3.awl"), false))),
            ("DB70", Some((Some("db70.awl"), true))),
            ("OB1", Some((None, false))),
            ("FC2", Some((None, false))),
            ("SFB4", Some((None, false))),
            ("FB1", None),
        ];
        for (block, want) in cases {
            let got = order_line(order, block);
            let got = got.as_ref().map(|(f, back)| (f.as_deref(), *back));
            assert_eq!(got, want, "{block}");
        }
    }

    #[test]
    fn a_build_record_names_its_store_and_proposals() {
        let dir = std::env::temp_dir().join(format!("sclb-gen-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let store = canonicalize(&dir).unwrap().join("plant.sclb");
        fs::write(&store, b"").unwrap();
        let record = |proposed: bool| {
            format!(
                "# Written by sclbench build\nproject = {:?}\nnames = \"ids:\"\nproposed = {proposed}\n\n[files]\n",
                store.display().to_string()
            )
        };
        let other = dir.join("other.sclb");
        // record built with --proposed, store, --proposed asked, the refusal
        let cases = [
            (true, &store, true, None),
            (false, &store, false, None),
            (true, &store, false, Some("give --proposed too")),
            (false, &store, true, Some("leave --proposed out")),
            (false, &other, false, Some("not from")),
        ];
        for (built, path, asked, refusal) in cases {
            let got = check_record(&record(built), path, asked);
            match refusal {
                None => assert_eq!(got, Ok(())),
                Some(why) => assert!(got.as_ref().is_err_and(|e| e.contains(why)), "{got:?}"),
            }
        }
        fs::remove_dir_all(&dir).unwrap();
    }
}
