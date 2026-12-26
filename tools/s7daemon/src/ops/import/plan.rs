use super::before::{Before, OwnershipCtx, resolve_ownership};
use super::*;

/// One item of the plan: its key, what changed on disk and the state the two sides are in.
pub(super) struct PlanItem<'a> {
    pub(super) key: &'a Key,
    pub(super) wanted: &'a Wanted,
    pub(super) state: State,
}

pub(super) struct PlanCtx<'a> {
    pub(super) sync: &'a SyncDir,
    pub(super) force: bool,
    pub(super) d_files: &'a BTreeMap<Key, File>,
    pub(super) base_files: &'a BTreeMap<Key, File>,
    pub(super) settings: &'a mut crate::sync::Settings,
    pub(super) resolver: &'a mut dyn Resolver,
    pub(super) r: &'a mut Report,
    pub(super) conflicts: &'a mut Vec<Conflict>,
}

pub(super) fn plan_todo<'a>(
    cx: &mut PlanCtx<'_>,
    wanted: &'a [(Key, Wanted)],
    bf: &Before,
) -> Result<Vec<PlanItem<'a>>, String> {
    let mut todo = Vec::new();
    for (k, w) in wanted {
        if let Some(e) = bf.failed.get(k) {
            cx.r.item(
                k,
                "error",
                format!("STEP 7 gave no source for comparison, so its state is unknown: {e}; not written"),
            );
            continue;
        }
        let Some(d) = cx.d_files.get(k) else {
            cx.r.item(
                k,
                "error",
                "changed on disk but the disk view lacks it; not written",
            );
            continue;
        };
        let (s, b) = (bf.files.get(k), cx.base_files.get(k));
        if !cx.force
            && let Some(reason) = resolve_ownership(
                &OwnershipCtx {
                    sync: cx.sync,
                    all_owners: &bf.owners,
                    symbols_by_plc: &bf.symbols_by_plc,
                },
                &mut *cx.settings,
                &mut *cx.resolver,
                k,
                w,
                d,
            )?
        {
            cx.r.item(k, "refused", reason);
            continue;
        }
        let state = classify(Some(&d.text), text(s), text(b));
        if state == State::Conflict {
            cx.conflicts
                .push(bf.times.conflict(cx.sync, k, Some(d), s, b));
        }
        todo.push(PlanItem {
            key: k,
            wanted: w,
            state,
        });
    }
    Ok(todo)
}
