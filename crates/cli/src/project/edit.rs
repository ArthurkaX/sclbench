//! `sclbench edit`: maintenance of a block after the closure (docs/DESIGN.md,
//! "Edits"). The user changes the source a build writes for one block (a
//! comment, a constant, a line of code of a lifted FC or FB; an initial value
//! of a DB) and keeps it in the `.sclb` as a new version of that block's
//! source; `build` writes it in place of the generated one, `build --patch`
//! then compiles it and what names it. The originals stay as they are.

use super::build::{self, Generated};
use crate::exit::Failure;
use crate::text::read;
use sclbench_awl::{UnitKind, parse_declarations, split_source};
use sclbench_db::{Edit, NewEdit, Rows, Store};
use sclbench_s7p::BlockType;
use std::path::Path;

mod pairs;

/// What `sclbench edit` is asked.
pub struct Ask<'a> {
    /// The block (`FB10`), none to list the edits in force.
    pub block: Option<&'a str>,
    pub folder: Option<&'a str>,
    pub action: Action<'a>,
    /// The generated source is the one `build --proposed` writes.
    pub proposed: bool,
    /// The generated source read from this build, not built again.
    pub build: Option<&'a Path>,
    pub note: &'a str,
}

pub enum Action<'a> {
    /// Keep this file as the block's source.
    From(&'a Path),
    /// Take the block back to the generated source.
    Revert,
    /// Print the source a build writes for the block now.
    Show,
    /// Print the generated source the edit in force was made over.
    ShowBase,
    /// Print the source the build generates without the edit.
    ShowGenerated,
    /// The block's edits, oldest first (the default with a block).
    History,
}

pub fn run(path: &Path, ask: &Ask<'_>) -> Result<(), Failure> {
    if !super::is_store(path) {
        return Err(Failure::input(format!(
            "{}: edits are kept in a .sclb",
            path.display()
        )));
    }
    let mut store = Store::open(path).map_err(store_error)?;
    let Some(block) = ask.block else {
        return list(&store, ask.folder);
    };
    let block = &block.to_ascii_uppercase();
    match &ask.action {
        Action::From(file) => keep(path, &mut store, block, file, ask),
        Action::Revert => revert(path, &mut store, block, ask),
        Action::Show => {
            let generated = generated(path, &store, ask, block)?;
            let text = match in_force(&store, &generated.folder, block)? {
                Some(edit) => edit.text.unwrap_or_default(),
                None => generated.text,
            };
            out!("{text}")?;
            Ok(())
        }
        Action::ShowBase => {
            let folder = folder_of(path, &store, ask, block)?;
            let edit = in_force(&store, &folder, block)?
                .ok_or_else(|| Failure::input(format!("{block}: no edit in force")))?;
            out!("{}", edit.base)?;
            Ok(())
        }
        Action::ShowGenerated => {
            let generated = generated(path, &store, ask, block)?;
            out!("{}", generated.text)?;
            Ok(())
        }
        Action::History => {
            let folder = folder_of(path, &store, ask, block)?;
            let rows = versions(&store, &folder, block)?;
            if rows.is_empty() {
                outln!("{folder}\t{block}\tno edits: built from the generated source")?;
            }
            for edit in &rows {
                outln!("{}", history_line(edit))?;
            }
            Ok(())
        }
    }
}

fn store_error(e: sclbench_db::Error) -> Failure {
    Failure::input(e.to_string())
}

/// The block folder holding `block`'s edits: `--folder`, else the one folder
/// the store keeps its edits in, else the one the build finds the block in.
/// The store first: a block the build copies now (the lifter refuses it
/// since) has no source, and its edit must still be listed and taken back.
fn folder_of(path: &Path, store: &Store, ask: &Ask<'_>, block: &str) -> Result<String, Failure> {
    if let Some(folder) = ask.folder {
        return Ok(folder.to_owned());
    }
    let rows = store.edits(None, Rows::Of(block)).map_err(store_error)?;
    let folders: std::collections::BTreeSet<&str> =
        rows.iter().map(|e| e.folder.as_str()).collect();
    match folders.into_iter().collect::<Vec<_>>().as_slice() {
        [] => Ok(generated(path, store, ask, block)?.folder),
        [one] => Ok((*one).to_owned()),
        several => Err(Failure::input(format!(
            "{block} has edits in several block folders ({}): give --folder",
            several.join(", ")
        ))),
    }
}

/// The source the build writes for `block` without an edit: built as
/// `build` does, or read from `--build`. A build that took one of the
/// block's edits holds the edit's text, so the generated one is that
/// edit's base.
fn generated(path: &Path, store: &Store, ask: &Ask<'_>, block: &str) -> Result<Generated, Failure> {
    let Some(dir) = ask.build else {
        return build::generated(path, ask.folder, block, ask.proposed);
    };
    let mut generated = build::from_build(path, dir, ask.folder, block, ask.proposed)?;
    let rows = versions(store, &generated.folder, block)?;
    let took = rows.into_iter().rev().find(|edit| {
        (edit.text.as_deref()).is_some_and(|t| build::as_written(t) == generated.text)
    });
    if let Some(edit) = took {
        generated.text = edit.base;
    }
    Ok(generated)
}

/// Every edit of the block, oldest first.
fn versions(store: &Store, folder: &str, block: &str) -> Result<Vec<Edit>, Failure> {
    store
        .edits(Some(folder), Rows::Of(block))
        .map_err(store_error)
}

fn in_force(store: &Store, folder: &str, block: &str) -> Result<Option<Edit>, Failure> {
    let edits = (store.edits(Some(folder), Rows::InForce)).map_err(store_error)?;
    Ok(edits.into_iter().find(|e| e.block == block))
}

fn keep(
    path: &Path,
    store: &mut Store,
    block: &str,
    file: &Path,
    ask: &Ask<'_>,
) -> Result<(), Failure> {
    let bytes =
        std::fs::read(file).map_err(|e| Failure::input(format!("{}: {e}", file.display())))?;
    let text = read(&bytes).text;
    let generated = generated(path, store, ask, block)?;
    check(&text, block, &generated).map_err(|why| {
        // the generated source names the block by a proposed symbol only with --proposed
        let hint = match (ask.proposed, why.contains("the source is of \"")) {
            (false, true) => " (named by a proposal? then --proposed, as the build that took it)",
            _ => "",
        };
        Failure::input(format!("{}: {why}{hint}; nothing kept", file.display()))
    })?;
    let folder = &generated.folder;
    let current = in_force(store, folder, block)?;
    let same_as = |other: &str| lines(other) == lines(&text);
    if current
        .as_ref()
        .and_then(|e| e.text.as_deref())
        .is_some_and(same_as)
    {
        outln!("{folder}\t{block}\tthe edit in force is this text already: nothing kept")?;
        return Ok(());
    }
    if current.is_none() && same_as(&generated.text) {
        return Err(Failure::input(format!(
            "{}: the generated source of {block} as it is: nothing to keep",
            file.display()
        )));
    }
    let id = store
        .add_edit(&NewEdit {
            folder,
            block,
            text: Some(&text),
            base: &generated.text,
            note: ask.note,
        })
        .map_err(store_error)?;
    let changed = changed_lines(&generated.text, &text);
    outln!(
        "{folder}\t{block}\tedit #{id} kept ({} against the generated {}); \
         the next build writes it",
        lines_changed(changed),
        generated.file
    )?;
    Ok(())
}

fn revert(path: &Path, store: &mut Store, block: &str, ask: &Ask<'_>) -> Result<(), Failure> {
    let folder = folder_of(path, store, ask, block)?;
    let Some(edit) = in_force(store, &folder, block)? else {
        return Err(Failure::input(format!("{block}: no edit in force")));
    };
    let id = store
        .add_edit(&NewEdit {
            folder: &folder,
            block,
            text: None,
            base: &edit.base,
            note: ask.note,
        })
        .map_err(store_error)?;
    outln!(
        "{folder}\t{block}\t#{id}: edit #{} taken back; the next build writes the generated source",
        edit.id
    )?;
    Ok(())
}

fn list(store: &Store, folder: Option<&str>) -> Result<(), Failure> {
    let edits = (store.edits(folder, Rows::InForce)).map_err(store_error)?;
    if edits.is_empty() {
        outln!("no edits in force")?;
    }
    for edit in &edits {
        outln!("{}", history_line(edit))?;
    }
    Ok(())
}

/// `1 line changed`, `N lines changed`.
fn lines_changed(n: usize) -> String {
    match n {
        1 => "1 line changed".to_owned(),
        n => format!("{n} lines changed"),
    }
}

/// `FOLDER<TAB>BLOCK<TAB>#ID<TAB>AT<TAB>N lines changed|taken back<TAB>NOTE`.
fn history_line(edit: &Edit) -> String {
    let what = match &edit.text {
        Some(text) => lines_changed(changed_lines(&edit.base, text)),
        None => "taken back".to_owned(),
    };
    format!(
        "{}\t{}\t#{}\t{}\t{what}\t{}",
        edit.folder, edit.block, edit.id, edit.at, edit.note
    )
    .trim_end()
    .to_owned()
}

/// The lines of `text` without trailing blanks, as a build writes them.
fn lines(text: &str) -> Vec<&str> {
    let mut lines: Vec<&str> = text.lines().map(str::trim_end).collect();
    while lines.last().is_some_and(|l| l.is_empty()) {
        lines.pop();
    }
    lines
}

/// How many lines of one text the other lacks, both ways: a line changed
/// counts twice, so the count is of lines removed and added.
fn changed_lines(a: &str, b: &str) -> usize {
    let (a, b) = (lines(a), lines(b));
    let mut count = std::collections::BTreeMap::<&str, i64>::new();
    for line in &a {
        *count.entry(line).or_default() += 1;
    }
    for line in &b {
        *count.entry(line).or_default() -= 1;
    }
    count
        .values()
        .map(|n| usize::try_from(n.unsigned_abs()).unwrap_or(usize::MAX))
        .sum()
}

/// What makes `text` a source of `block` STEP 7 may compile: one block of
/// the generated one's kind, named as the block or as the generated source
/// names it, ended, its declarations read, nothing but blanks, comments and
/// the compiler options outside it. The compiler is STEP 7's: what it
/// refuses shows in the import, whose failed block goes back as the
/// original.
fn check(text: &str, block: &str, generated: &Generated) -> Result<(), String> {
    // Refused, as every diagnostic of the reader: the build would write a
    // block cut short, or declarations it reads otherwise than STEP 7.
    let split = split_source(text.as_bytes());
    if let Some(d) = split.diagnostics.first() {
        return Err(format!("line {}: {}", d.line, d.message));
    }
    let [unit] = split.units.as_slice() else {
        return Err(format!(
            "{} blocks in the file; one source holds one block",
            split.units.len()
        ));
    };
    let kind = unit_kind(generated.kind);
    if kind != Some(unit.kind) {
        return Err(format!(
            "a {} where {block} is a {}",
            unit.kind,
            kind.map_or("block of another kind".to_owned(), |k| k.to_string())
        ));
    }
    let name = identifier(&unit.identifier);
    // Only its block's name is read: the generated source is the build's
    // own or STEP 7's, and what kept it from reading whole is not the edit's.
    let own = split_source(generated.text.as_bytes())
        .units
        .first()
        .map(|u| identifier(&u.identifier));
    if name != block.to_ascii_uppercase() && Some(&name) != own.as_ref() {
        return Err(format!(
            "the source is of {name}, not of {block}{}",
            own.map(|o| format!(" ({o})")).unwrap_or_default()
        ));
    }
    // The unit's own bytes (an empty source): its lines are counted in the
    // file from its first.
    let declarations = parse_declarations(unit, &[]);
    if let Some(d) = declarations.diagnostics.first() {
        return Err(format!("line {}: {}", d.line, d.message));
    }
    let code = matches!(
        generated.kind,
        BlockType::Fc | BlockType::Fb | BlockType::Ob
    );
    pairs::check(&String::from_utf8_lossy(&unit.source), code)
        .map_err(|why| renumber(&why, unit.line_start))?;
    for &(start, end) in &split.gaps {
        let gap = String::from_utf8_lossy(&text.as_bytes()[start..end]);
        if let Some(line) = gap.lines().map(str::trim).find(|l| !outside_ok(l)) {
            return Err(format!("text outside the block: {line}"));
        }
    }
    Ok(())
}

/// A refusal of [`pairs::check`] on the unit, its `line N` counted in the file.
fn renumber(why: &str, line_start: usize) -> String {
    let file_line = |n: &str| n.parse::<usize>().map(|n| n + line_start.saturating_sub(1));
    let mut out = String::new();
    let mut rest = why;
    while let Some(at) = rest.find("line ") {
        out += &rest[..at + 5];
        rest = &rest[at + 5..];
        let digits = rest.chars().take_while(char::is_ascii_digit).count();
        match file_line(&rest[..digits]) {
            Ok(n) => out += &n.to_string(),
            Err(_) => out += &rest[..digits],
        }
        rest = &rest[digits..];
    }
    out + rest
}

/// A line that may stand outside a block: blank, a comment, an option line.
fn outside_ok(line: &str) -> bool {
    line.is_empty() || line.starts_with("//") || (line.starts_with('{') && line.ends_with('}'))
}

/// A block's name as a source spells it: `FB 10` and `fb10` are `FB10`; a
/// symbol keeps its quotes and its case.
fn identifier(raw: &[u8]) -> String {
    let text = String::from_utf8_lossy(raw);
    let text = text.trim();
    match text.starts_with('"') {
        true => text.to_owned(),
        false => text
            .split_whitespace()
            .collect::<String>()
            .to_ascii_uppercase(),
    }
}

fn unit_kind(kind: BlockType) -> Option<UnitKind> {
    match kind {
        BlockType::Fc => Some(UnitKind::Function),
        BlockType::Fb => Some(UnitKind::FunctionBlock),
        BlockType::Ob => Some(UnitKind::OrganizationBlock),
        BlockType::Db => Some(UnitKind::DataBlock),
        BlockType::Udt => Some(UnitKind::Type),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FB: &str = "{Scl_OptimizeObjectCode:='y'}\nFUNCTION_BLOCK \"Pump\"\nVAR_INPUT\n  Req : BOOL; // run\nEND_VAR\nVAR\n  Limit : REAL;\nEND_VAR\nBEGIN\n  Limit := 100.0;\nEND_FUNCTION_BLOCK\n";
    const DB: &str = "DATA_BLOCK DB 5\nTITLE =\nVERSION : 0.0\n\n  STRUCT\n   Sp : REAL ;\n  END_STRUCT ;\nBEGIN\n   Sp := 1.000000e+001;\nEND_DATA_BLOCK\n";

    fn generated(kind: BlockType, text: &str) -> Generated {
        Generated {
            folder: "00000001".into(),
            kind,
            file: "x".into(),
            text: text.into(),
        }
    }

    #[test]
    fn a_source_of_the_block_passes() {
        let fb = generated(BlockType::Fb, FB);
        // the generated source itself, a constant changed, the block named by number
        let cases = [
            FB.to_owned(),
            FB.replace("100.0", "95.0"),
            FB.replace("\"Pump\"", "FB 10"),
            FB.replace("\"Pump\"", "fb10"),
            FB.replace("BEGIN\n", "BEGIN\n  // a comment of the technician\n"),
            format!("// header\n\n{FB}\n\n"),
        ];
        for text in &cases {
            assert_eq!(check(text, "FB10", &fb), Ok(()), "{text}");
        }
        let db = generated(BlockType::Db, DB);
        assert_eq!(check(&DB.replace("1.0", "1.5"), "DB5", &db), Ok(()));
    }

    #[test]
    fn a_source_of_something_else_is_refused() {
        let fb = generated(BlockType::Fb, FB);
        // the text, the word the refusal must hold
        let cases = [
            (FB.replace("END_FUNCTION_BLOCK\n", ""), "END_"),
            (format!("{FB}{FB}"), "2 blocks"),
            (String::new(), "0 blocks"),
            (FB.replace("\"Pump\"", "FB 11"), "not of FB10"),
            (FB.replace("\"Pump\"", "\"pump\""), "not of FB10"),
            (FB.replace("FUNCTION_BLOCK", "FUNCTION"), "FUNCTION where"),
            (format!("junk\n{FB}"), "outside the block: junk"),
            // no section's end: the declaration reader names the line (it read
            // the unit from byte 30 of the unit, past an option line, and missed
            // it; pairs::check then said `line 6: VAR where VAR_INPUT of line 3`)
            (
                FB.replacen("END_VAR", "END_VARX", 1),
                "line 5: unrecognized declaration syntax",
            ),
            // the declarations read whole after the option line, lines of the file
            (
                FB.replace("Limit : REAL;", "Limit REAL;"),
                "line 7: unrecognized declaration syntax",
            ),
            (
                format!("// one\n// two\n{}", FB.replace("Req : BOOL;", "Req BOOL;")),
                "line 6: unrecognized declaration syntax",
            ),
        ];
        for (text, word) in &cases {
            let why = check(text, "FB10", &fb).expect_err(text);
            assert!(why.contains(word), "{word}: {why}");
        }
        // a DB's value that is no `path := value;`
        let db = generated(BlockType::Db, DB);
        let why = check(&DB.replace("Sp := 1.000000e+001;", "Sp 1.0;"), "DB5", &db);
        assert_eq!(
            why,
            Err("line 9: expected path := value; in DB actual section".into())
        );
    }

    #[test]
    fn changed_lines_count_both_ways() {
        assert_eq!(changed_lines("a\nb\n", "a\nb\n\n"), 0);
        assert_eq!(changed_lines("a\nb\n", "a\nc\n"), 2);
        assert_eq!(changed_lines("a\n", "a\n// x\n"), 1);
        assert_eq!(changed_lines("a  \r\nb", "a\nb\n"), 0);
    }
}
