//! 1 Disk → STEP 7: the items changed on disk written one by one, each checked by the
//! compiler and by reading it back, a failed source rolled back.

use super::*;

mod before;
mod callers;
mod inputs;
mod notes;
pub(crate) mod partial;
mod plan;
mod run;
mod tables;
mod write;

use inputs::{ImportInputs, read_import_inputs};
use plan::{PlanCtx, plan_todo};
use run::{RunEnv, RunOut, RunWork, run_writes_and_tables};
use tables::{ReadTables, read_tables_and_ask};

/// 1 Disk → STEP 7: each block or source changed on disk since the base, one at a time; the
/// conflicts of all of them asked once before the first write.
pub fn import(
    sync: &SyncDir,
    project: &ProjectRef,
    s7: &mut dyn Step7,
    guard: &dyn Guard,
    resolver: &mut dyn Resolver,
    force: bool,
) -> Result<Report, String> {
    import_in_order(sync, project, s7, guard, resolver, force, None)
}

/// [`import`] of only the items `order` names, in its order, the symbol tables first (a build's
/// sources name its symbols, as `ops::import_build` imports `Symbols.sdf` before any compile);
/// whatever else changed on disk is left for the next 1 Disk → STEP 7 (`patch.txt` written by
/// `write_build`).
pub fn import_in_order(
    sync: &SyncDir,
    project: &ProjectRef,
    s7: &mut dyn Step7,
    guard: &dyn Guard,
    resolver: &mut dyn Resolver,
    force: bool,
    order: Option<&[Key]>,
) -> Result<Report, String> {
    let mut r = Report::new("import", project, sync);
    crate::sync::refuse_keep_failed_beside(Path::new(project.path.as_deref().unwrap_or_default()))?;
    crate::sync::refuse_keep_failed_root(&sync.root)?;
    if !sync.has_base() {
        return Err(
            "no sync yet: run 2 STEP 7 -> Disk first, so s7daemon knows what changed on disk"
                .into(),
        );
    }
    let ImportInputs {
        mut settings,
        d_files,
        base_state,
        wanted,
        tables,
        mut edits,
        before,
    } = read_import_inputs(sync, s7, guard, &mut r, order)?;
    let mut conflicts: Vec<Conflict> = Vec::new();
    let todo = if let Some(bf) = &before {
        let mut pc = PlanCtx {
            sync,
            force,
            d_files: &d_files,
            base_files: &base_state.files,
            settings: &mut settings,
            resolver: &mut *resolver,
            r: &mut r,
            conflicts: &mut conflicts,
        };
        plan_todo(&mut pc, &wanted, bf)?
    } else {
        Vec::new()
    };
    let ReadTables {
        tables: read_tables,
        answers,
    } = read_tables_and_ask(
        sync,
        s7,
        &tables,
        &d_files,
        &base_state.files,
        resolver,
        conflicts,
    );
    let answer = |k: &str| answers.get(k).copied().unwrap_or(Resolution::Skip);

    let mut base = BaseChanges::default();
    let env = RunEnv {
        sync,
        guard,
        d_files: &d_files,
        base_files: &base_state.files,
        before: before.as_ref(),
    };
    let work = RunWork {
        todo,
        read_tables,
        answer: &answer,
        order,
    };
    let out = RunOut {
        r: &mut r,
        base: &mut base,
        edits: &mut edits,
    };
    if !run_writes_and_tables(env, s7, out, work)? {
        return Ok(r);
    }
    finish_import(sync, project, &mut r, base, edits, order.is_none())?;
    Ok(r)
}

fn finish_import(
    sync: &SyncDir,
    project: &ProjectRef,
    r: &mut Report,
    base: super::BaseChanges,
    mut edits: super::sclb::Edits,
    check_stamps: bool,
) -> Result<(), String> {
    progress::phase(Phase::Git);
    let prepared = base.prepare(sync, "s7sync: disk -> STEP 7")?;
    let note_base = prepared
        .as_ref()
        .map(|(_, commit)| commit.chars().take(10).collect::<String>())
        .or_else(|| {
            sync.git
                .resolve(crate::sync::BASE_REF)
                .map(|c| c.chars().take(10).collect())
        })
        .unwrap_or_else(|| "no base".into());
    edits.queue_before_base(sync, &note_base)?;
    if let Some((old, commit)) = prepared {
        sync.update_base_commit(old.as_deref(), &commit)?;
    }
    super::sclb::kill_at("after base");
    edits.record(sync, r);
    r.sort();
    r.ok = r.compute_ok();
    r.summary = if r.items.is_empty() {
        "nothing changed on disk".into()
    } else {
        r.tally()
    };
    // At the run's end, outside the writes: the time stamps of what it left (a write of a
    // build counts them in its `verify`).
    if check_stamps {
        super::sclbench_exe::stamps_report(sync, project, r);
    }
    Ok(())
}
