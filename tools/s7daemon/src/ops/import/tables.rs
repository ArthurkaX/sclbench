use super::*;

/// A symbol table read before the import's writes: its item and the read, or why it is unknown.
pub(super) struct ReadTable<'a> {
    pub(super) key: &'a Key,
    pub(super) program: &'a ProgramRef,
    pub(super) table: Result<super::symtable::Before, String>,
}

/// The symbol tables read before the writes and the answers to their conflicts.
pub(super) struct ReadTables<'a> {
    pub(super) tables: Vec<ReadTable<'a>>,
    pub(super) answers: BTreeMap<String, Resolution>,
}

pub(super) fn read_tables_and_ask<'a>(
    sync: &SyncDir,
    s7: &mut dyn Step7,
    tables: &'a [(Key, ProgramRef)],
    d_files: &BTreeMap<Key, File>,
    base_files: &BTreeMap<Key, File>,
    resolver: &mut dyn Resolver,
    mut conflicts: Vec<Conflict>,
) -> ReadTables<'a> {
    let mut read_tables = Vec::new();
    if !tables.is_empty() {
        progress::phase(Phase::Snapshot);
    }
    for (k, program) in tables {
        let Some(disk) = d_files.get(k) else {
            read_tables.push(ReadTable {
                key: k,
                program,
                table: Err(
                    "symbol table changed on disk but the disk view lacks it; not read".into(),
                ),
            });
            continue;
        };
        let table = super::symtable::read(sync, s7, program, k, disk, base_files.get(k));
        if let Ok(t) = &table
            && t.state == State::Conflict
        {
            conflicts.push(t.conflict(sync, k, disk, base_files.get(k)));
        }
        read_tables.push(ReadTable {
            key: k,
            program,
            table,
        });
    }
    let answers = conflict::ask(resolver, sync, "import", conflicts);
    ReadTables {
        tables: read_tables,
        answers,
    }
}

/// The report and base the symbol tables' writes update, with the folder's disk view.
pub(super) struct TablesCtx<'a> {
    pub(super) sync: &'a SyncDir,
    pub(super) guard: &'a dyn Guard,
    pub(super) disk: &'a BTreeMap<Key, File>,
    pub(super) r: &'a mut Report,
    pub(super) base: &'a mut BaseChanges,
}

pub(super) fn write_tables_step(
    cx: &mut TablesCtx<'_>,
    s7: &mut dyn Step7,
    tables: Vec<ReadTable<'_>>,
    answer: &dyn Fn(&str) -> Resolution,
    step: &mut usize,
    steps: usize,
) -> Result<(), String> {
    let mut sym = super::symtable::Ctx {
        sync: cx.sync,
        guard: cx.guard,
        r: &mut *cx.r,
        base: &mut *cx.base,
        disk: cx.disk,
    };
    write_tables(&mut sym, s7, tables, answer, step, steps)
}

/// The symbol tables read before, written one by one.
fn write_tables(
    cx: &mut super::symtable::Ctx,
    s7: &mut dyn Step7,
    tables: Vec<ReadTable<'_>>,
    answer: &dyn Fn(&str) -> Resolution,
    step: &mut usize,
    steps: usize,
) -> Result<(), String> {
    for ReadTable {
        key: k,
        program,
        table,
    } in tables
    {
        *step += 1;
        progress::step(Phase::Compile, Some(*step), steps);
        progress::item("symbols");
        // the map's own reference, not one through `cx`, which the import borrows
        let all = cx.disk;
        let Some(disk) = all.get(k) else {
            cx.r.item(
                k,
                "error",
                "symbol table changed on disk but the disk view lacks it; not written",
            );
            continue;
        };
        super::symtable::import(cx, s7, answer(k), k, program, disk, table)?;
    }
    Ok(())
}
