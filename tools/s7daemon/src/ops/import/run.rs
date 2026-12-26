use super::before::Before;
use super::plan::PlanItem;
use super::tables::{ReadTable, TablesCtx, write_tables_step};
use super::write::Write;
use super::*;

/// The run's inputs besides STEP 7: the sync, the guard, the disk and base views and the state
/// read from STEP 7 before the writes.
pub(super) struct RunEnv<'a> {
    pub(super) sync: &'a SyncDir,
    pub(super) guard: &'a dyn Guard,
    pub(super) d_files: &'a BTreeMap<Key, File>,
    pub(super) base_files: &'a BTreeMap<Key, File>,
    pub(super) before: Option<&'a Before>,
}

/// What the run writes: the planned items, the symbol tables read before, the conflicts'
/// answers and the optional order (`import_in_order`).
pub(super) struct RunWork<'a> {
    pub(super) todo: Vec<PlanItem<'a>>,
    pub(super) read_tables: Vec<ReadTable<'a>>,
    pub(super) answer: &'a dyn Fn(&str) -> Resolution,
    pub(super) order: Option<&'a [Key]>,
}

/// The report, base and .sclb edits the writes update.
pub(super) struct RunOut<'a> {
    pub(super) r: &'a mut Report,
    pub(super) base: &'a mut BaseChanges,
    pub(super) edits: &'a mut super::sclb::Edits,
}

pub(super) fn run_writes_and_tables(
    env: RunEnv<'_>,
    s7: &mut dyn Step7,
    mut out: RunOut<'_>,
    work: RunWork<'_>,
) -> Result<bool, String> {
    let RunWork {
        todo,
        read_tables,
        answer,
        order,
    } = work;
    let steps = todo.len() + read_tables.len();
    let mut step = 0;
    let mut tables_left = Some(read_tables);
    if order.is_some()
        && let Some(tables) = tables_left.take()
    {
        let mut tables_ctx = TablesCtx {
            sync: env.sync,
            guard: env.guard,
            disk: env.d_files,
            r: &mut *out.r,
            base: &mut *out.base,
        };
        write_tables_step(&mut tables_ctx, s7, tables, answer, &mut step, steps)?;
    }
    if let Some(bf) = env.before {
        let ctx = LoopCtx {
            sync: env.sync,
            guard: env.guard,
            bf,
            d_files: env.d_files,
            base_files: env.base_files,
            answer,
            steps,
        };
        if !run_library_swapped_writes(&ctx, s7, &mut out, todo, &mut step)? {
            return Ok(false);
        }
    }
    if let Some(tables) = tables_left {
        let mut tables_ctx = TablesCtx {
            sync: env.sync,
            guard: env.guard,
            disk: env.d_files,
            r: &mut *out.r,
            base: &mut *out.base,
        };
        write_tables_step(&mut tables_ctx, s7, tables, answer, &mut step, steps)?;
    }
    Ok(true)
}

struct LoopCtx<'a> {
    sync: &'a SyncDir,
    guard: &'a dyn Guard,
    bf: &'a Before,
    d_files: &'a BTreeMap<Key, File>,
    base_files: &'a BTreeMap<Key, File>,
    answer: &'a dyn Fn(&str) -> Resolution,
    steps: usize,
}

struct PreparedSwap {
    swap: Option<super::sclb::library::Swap>,
    program: ProgramRef,
    first_k: String,
}

/// Why a library swap could not be prepared, with the item it stopped on.
struct SwapFailure {
    key: String,
    why: String,
}

struct Compiling {
    program: ProgramRef,
    first_k: String,
    sources: Vec<String>,
}

fn run_library_swapped_writes(
    ctx: &LoopCtx<'_>,
    s7: &mut dyn Step7,
    out: &mut RunOut<'_>,
    todo: Vec<PlanItem<'_>>,
    step: &mut usize,
) -> Result<bool, String> {
    let swaps = match prepare_library_swaps(ctx, s7, &todo, &mut *out.edits) {
        Ok(swaps) => swaps,
        Err(SwapFailure { key, why }) => {
            out.r.item(&key, "refused", why);
            return Ok(false);
        }
    };
    let loop_res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        run_write_loop(ctx, s7, out, todo, step)
    }));
    for ps in swaps {
        if let Some(sw) = ps.swap {
            let taken = sw.taken.clone();
            let fallback = sw.fallback.clone();
            let errs = sw.put_back(s7, ctx.sync, &ps.program);
            super::sclb::library::report(out.r, &ps.first_k, &taken, &errs, fallback.as_deref());
        }
    }
    match loop_res {
        Ok(res) => res.map(|()| true),
        Err(payload) => std::panic::resume_unwind(payload),
    }
}

fn prepare_library_swaps(
    ctx: &LoopCtx<'_>,
    s7: &mut dyn Step7,
    todo: &[PlanItem<'_>],
    edits: &mut super::sclb::Edits,
) -> Result<Vec<PreparedSwap>, SwapFailure> {
    let groups = compiling_sources(ctx, todo, edits)?;
    let mut out = Vec::new();
    for group in groups {
        let first_k = group.first_k.clone();
        match prepare_swap(ctx, s7, &*edits, group) {
            Ok(ps) => out.push(ps),
            Err(why) => {
                let rollback = put_back_swaps(s7, ctx.sync, out);
                let why = if rollback.is_empty() {
                    why
                } else {
                    format!("{why}; rollback: {}", rollback.join("; "))
                };
                return Err(SwapFailure { key: first_k, why });
            }
        }
    }
    Ok(out)
}

fn compiling_sources(
    ctx: &LoopCtx<'_>,
    todo: &[PlanItem<'_>],
    edits: &mut super::sclb::Edits,
) -> Result<Vec<Compiling>, SwapFailure> {
    let mut by_prog: Vec<Compiling> = Vec::new();
    for item in todo {
        let k = item.key;
        let w = item.wanted;
        let state = item.state;
        let Some(disk) = ctx.d_files.get(k) else {
            return Err(SwapFailure {
                key: k.clone(),
                why: "changed on disk but the disk view lacks it; library stubs not swapped".into(),
            });
        };
        let will_compile = matches!(
            (state, (ctx.answer)(k)),
            (State::Disk, _) | (State::Conflict, Resolution::Disk)
        ) && w.kind == WantedKind::Source
            && edits
                .refusal(
                    ctx.sync,
                    k,
                    disk,
                    ctx.base_files.get(k),
                    ctx.bf.files.get(k),
                    &ctx.bf.syms(k),
                )
                .is_none();
        if !will_compile {
            continue;
        }
        match by_prog.iter_mut().find(|g| g.program == w.program) {
            Some(group) => group.sources.push(disk.text.clone()),
            None => by_prog.push(Compiling {
                program: w.program.clone(),
                first_k: k.clone(),
                sources: vec![disk.text.clone()],
            }),
        }
    }
    Ok(by_prog)
}

fn prepare_swap(
    ctx: &LoopCtx<'_>,
    s7: &mut dyn Step7,
    edits: &super::sclb::Edits,
    Compiling {
        program,
        first_k,
        sources,
    }: Compiling,
) -> Result<PreparedSwap, String> {
    let undeclared = s7.undeclared_system_blocks(&program);
    let plc = split_key(&first_k).0.to_string();
    let symbols = super::sclb::library::symbols_on_disk(ctx.d_files, &plc).map(|mut disk| {
        let mut symbols = ctx.bf.syms(&first_k);
        symbols.append(&mut disk);
        symbols
    });
    let project = s7.project_dir();
    let selection = match symbols {
        Ok(symbols) => super::sclb::library::select(
            &undeclared,
            &sources,
            &symbols,
            project.as_deref(),
            &program,
        ),
        Err(why) => super::sclb::library::fallback(
            &undeclared,
            format!("symbols of {plc} could not be read: {why}"),
        ),
    };
    let swap = super::sclb::library::Swap::prepare(s7, ctx.sync, &program, &selection, || {
        edits.original(ctx.sync)
    })?;
    Ok(PreparedSwap {
        swap,
        program,
        first_k,
    })
}

fn put_back_swaps(s7: &mut dyn Step7, sync: &SyncDir, swaps: Vec<PreparedSwap>) -> Vec<String> {
    let mut errs = Vec::new();
    for prev in swaps {
        if let Some(sw) = prev.swap {
            errs.extend(sw.put_back(s7, sync, &prev.program));
        }
    }
    errs
}

fn run_write_loop(
    ctx: &LoopCtx<'_>,
    s7: &mut dyn Step7,
    out: &mut RunOut<'_>,
    todo: Vec<PlanItem<'_>>,
    step: &mut usize,
) -> Result<(), String> {
    let r = &mut *out.r;
    let base = &mut *out.base;
    let edits = &mut *out.edits;
    for item in todo {
        let k = item.key;
        let w = item.wanted;
        let state = item.state;
        *step += 1;
        progress::step(Phase::Compile, Some(*step), ctx.steps);
        progress::item(&w.name);
        let Some(d) = ctx.d_files.get(k) else {
            r.item(
                k,
                "error",
                "changed on disk but the disk view lacks it; not written",
            );
            continue;
        };
        let (s, b) = (ctx.bf.files.get(k), ctx.base_files.get(k));
        let mut write = Write {
            sync: ctx.sync,
            s7: &mut *s7,
            guard: ctx.guard,
            r,
            base,
            before: ctx.bf,
            disk: ctx.d_files,
            base_files: ctx.base_files,
            edits,
        };
        match (state, (ctx.answer)(k)) {
            (State::Same | State::Agreed, _) => write.agreed(k, w, d, s, b)?,
            (State::Disk, _) | (State::Conflict, Resolution::Disk) => write.disk(k, w, d, s, b)?,
            (State::Step7, _) => unreachable!("disk differs from the base"),
            (State::Conflict, Resolution::Step7) => {
                take_step7(ctx.sync, k, Some(d), s, None, base)?;
                r.item(
                    k,
                    "conflict-step7",
                    "both changed: STEP 7 won, the disk file replaced",
                );
            }
            (State::Conflict, Resolution::Skip) => r.item(k, "conflict", "both changed: skipped"),
        }
    }
    Ok(())
}
