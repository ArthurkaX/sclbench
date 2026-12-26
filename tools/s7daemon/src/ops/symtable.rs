//! 1 Disk → STEP 7 for a program's symbol table (`view/<plc>/Symbols/Symbols.sdf`): the rows that
//! changed go in through `SymbolTable.Import` (the flag per row: `crate::symbols`), the table is
//! read back and compared with the file row by row. COM deletes no single symbol: a row the file
//! lacks stays in STEP 7 and is reported (`not-removed`), never left as a silent difference.

use super::*;
use crate::symbols::{self, ImportFlag, Row, Table};

/// What one symbol import needs besides STEP 7: the sync, the report and the base being built.
pub(super) struct Ctx<'a> {
    pub sync: &'a SyncDir,
    pub guard: &'a dyn Guard,
    pub r: &'a mut Report,
    pub base: &'a mut BaseChanges,
    /// The disk's view, for the sources that name a renamed symbol.
    pub disk: &'a BTreeMap<Key, File>,
}

/// STEP 7's table of `program`: from the project's files when they read, else exported by COM.
fn read_table(sync: &SyncDir, s7: &mut dyn Step7, program: &ProgramRef) -> Result<Table, String> {
    if let Some(snap) = s7.snapshot(&sync.scratch("meta"))?
        && let Some(p) = snap.programs.iter().find(|p| {
            p.program.name == program.name
                && (p.program.parent.is_empty()
                    || program.parent.is_empty()
                    || p.program.parent == program.parent)
        })
        && let Ok(table) = &p.symbols
    {
        return Ok(table.clone());
    }
    let g = s7.generate(
        Some(&[Wanted::symbols(program.clone())]),
        &sync.scratch("symbols-read"),
    )?;
    let Some(y) = g.symbols.first() else {
        return Err("STEP 7 exported no symbol table of the program".into());
    };
    exported_table(y.result.as_ref().map_err(String::clone)?.as_path())
}

/// STEP 7's table of a program before the import, and where it stands against the disk and the
/// base: read before the import asks its conflicts.
pub(super) struct Before {
    table: Table,
    step7: Option<File>,
    pub state: State,
}

impl Before {
    pub fn conflict(&self, sync: &SyncDir, k: &str, disk: &File, base: Option<&File>) -> Conflict {
        conflict::Times::default().conflict(sync, k, Some(disk), self.step7.as_ref(), base)
    }
}

/// STEP 7's table of `program` and its state; the error is the report's note.
pub(super) fn read(
    sync: &SyncDir,
    s7: &mut dyn Step7,
    program: &ProgramRef,
    k: &str,
    disk: &File,
    base: Option<&File>,
) -> Result<Before, String> {
    let table = read_table(sync, s7, program)
        .map_err(|e| format!("{}; not written", not_read_note(k, &e)))?;
    let step7 = symbols_file(split_key(k).0, &table);
    let state = classify(Some(&disk.text), text(step7.as_ref()), text(base));
    Ok(Before {
        table,
        step7,
        state,
    })
}

/// One symbol table changed on disk since the base, into STEP 7 (`answer`: the resolver's, for a
/// conflict).
pub(super) fn import(
    cx: &mut Ctx,
    s7: &mut dyn Step7,
    answer: Resolution,
    k: &str,
    program: &ProgramRef,
    disk: &File,
    before: Result<Before, String>,
) -> Result<(), String> {
    let before = match before {
        Ok(b) => b,
        Err(note) => {
            cx.r.item(k, "error", note);
            return Ok(());
        }
    };
    let table = &before.table;
    match (before.state, answer) {
        (State::Same | State::Agreed, _) => {
            cx.base.set(k, before.step7.as_ref(), Some(&table.stamp));
            cx.r.item(k, "agreed", "STEP 7 has it already");
        }
        (State::Disk, _) | (State::Conflict, Resolution::Disk) => {
            write(cx, s7, k, program, disk, table)?
        }
        (State::Step7, _) => unreachable!("disk differs from the base"),
        (State::Conflict, Resolution::Step7) => {
            take_step7(
                cx.sync,
                k,
                Some(disk),
                before.step7.as_ref(),
                Some(&table.stamp),
                cx.base,
            )?;
            cx.r.item(
                k,
                "conflict-step7",
                "both changed: STEP 7 won, the disk file replaced",
            );
        }
        (State::Conflict, Resolution::Skip) => cx.r.item(k, "conflict", "both changed: skipped"),
    }
    Ok(())
}

/// The imports of the plan, then STEP 7's table read back and compared with the file.
fn write(
    cx: &mut Ctx,
    s7: &mut dyn Step7,
    k: &str,
    program: &ProgramRef,
    disk: &File,
    table: &Table,
) -> Result<(), String> {
    let rows = match symbols::parse(&disk.text) {
        Ok(rows) => rows,
        Err(e) => {
            cx.r.item(
                k,
                "refused",
                format!("{}: {e}; nothing imported", disk.path),
            );
            return Ok(());
        }
    };
    let plan = symbols::plan(&table.rows, &rows);
    if !plan.is_empty()
        && let Err(why) = cx.guard.check_symbols()
    {
        cx.r.item(k, "refused", why);
        return Ok(());
    }
    let mut logs = Vec::new();
    let steps = [
        (ImportFlag::AddressLeading, &plan.by_address),
        (ImportFlag::NameLeading, &plan.by_name),
    ];
    for (flag, part) in steps.into_iter().filter(|(_, p)| !p.is_empty()) {
        match import_part(cx.sync, s7, program, flag, part) {
            Ok(log) => logs.push(log),
            Err(e) => {
                logs.push(format!("FAILED: {e}"));
                break;
            }
        }
    }
    let after = match read_table(cx.sync, s7, program) {
        Ok(t) => t,
        Err(e) => {
            // unknown what STEP 7 holds now: the base stays, the next run compares again
            cx.r.item(
                k,
                "error",
                format!("{}; not read back: {e}", logs.join("; ")),
            );
            return Ok(());
        }
    };
    let log = if logs.is_empty() {
        "nothing to import".to_string()
    } else {
        logs.join("; ")
    };
    settle(cx, k, disk, &after, &rows, &log)?;
    report_renames(cx, split_key(k).0, &plan.renamed);
    Ok(())
}

/// The outcome once STEP 7's table is read back: the base becomes that table, so the rows still
/// apart show as changed on disk; the file takes STEP 7's form (sorted, its spelling of each
/// address) wherever STEP 7 holds its rows, so a row removed later in the Symbol Editor leaves
/// the two texts equal.
fn settle(
    cx: &mut Ctx,
    k: &str,
    disk: &File,
    after: &Table,
    rows: &[Row],
    log: &str,
) -> Result<(), String> {
    let plc = split_key(k).0;
    let step7 = symbols_file(plc, after);
    cx.base.set(k, step7.as_ref(), Some(&after.stamp));
    let gap = symbols::mismatch(&after.rows, rows);
    let tidy = if gap.not_in_step7.is_empty()
        && let Some(f) = symbols_file(plc, &Table::new(gap.matched.clone()))
        && f.text != disk.text
    {
        cx.sync.write_file(&f, Some(&disk.path))?;
        "; the file rewritten in STEP 7's form"
    } else {
        ""
    };
    if gap.is_empty() {
        if log.starts_with("nothing") {
            cx.r.item(k, "agreed", format!("STEP 7 has these rows already{tidy}"));
        } else {
            cx.r.item(k, "written", format!("verified ({log}){tidy}"));
        }
    } else if gap.not_in_step7.is_empty() {
        cx.r.item(
            k,
            "not-removed",
            format!(
                "not removed in STEP 7 (COM deletes no symbol; delete them in the Symbol Editor): {} ({log}){tidy}",
                symbols::labels(&gap.only_in_step7, 8)
            ),
        );
    } else {
        let mut note = format!(
            "STEP 7 differs after the import: not in STEP 7: {}",
            symbols::labels(&gap.not_in_step7, 8)
        );
        if !gap.only_in_step7.is_empty() {
            note += &format!(
                "; only in STEP 7: {}",
                symbols::labels(&gap.only_in_step7, 8)
            );
        }
        cx.r.item(k, "not-written", format!("{note} ({log})"));
    }
    Ok(())
}

/// One `SymbolTable.Import` of `rows` with `flag`; the answer is STEP 7's import log line.
fn import_part(
    sync: &SyncDir,
    s7: &mut dyn Step7,
    program: &ProgramRef,
    flag: ImportFlag,
    rows: &[Row],
) -> Result<String, String> {
    let dir = sync.scratch("symbols");
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let file = dir.join(format!("import-{}.sdf", flag.code()));
    let bytes = symbols::import_bytes(rows)
        .map_err(|c| format!("the character {c:?} has no place in cp1252"))?;
    std::fs::write(&file, bytes).map_err(|e| format!("{}: {e}", file.display()))?;
    let answer = s7.write_symbols(program, &file, flag, &dir.join("out"))?;
    Ok(format!(
        "{} row(s) with flag {}: {answer}",
        rows.len(),
        flag.code()
    ))
}

/// A renamed symbol's old name in the program's sources on disk: named in the report, as the
/// sources are not rewritten.
fn report_renames(cx: &mut Ctx, plc: &str, renamed: &[(String, String)]) {
    let sources = cx
        .disk
        .iter()
        .filter(|(sk, _)| split_key(sk).0 == plc)
        .filter_map(|(sk, f)| source_name_of_key(sk).map(|n| (n, f)));
    for line in symbols::renamed_uses(renamed, sources) {
        cx.r.problems.push(format!(
            "{plc}: renamed symbol still named in a source (sources are not rewritten): {line}"
        ));
    }
}
