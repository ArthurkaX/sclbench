use super::before::{Before, read_before};
use super::*;

/// The inputs of one import run: the settings, the disk view, the base, what changed on disk
/// and STEP 7 before its writes.
pub(super) struct ImportInputs {
    pub(super) settings: crate::sync::Settings,
    pub(super) d_files: BTreeMap<Key, File>,
    pub(super) base_state: super::BaseState,
    pub(super) wanted: Vec<(Key, Wanted)>,
    pub(super) tables: Vec<(Key, ProgramRef)>,
    pub(super) edits: super::sclb::Edits,
    pub(super) before: Option<Before>,
}

pub(super) fn read_import_inputs(
    sync: &SyncDir,
    s7: &mut dyn Step7,
    guard: &dyn Guard,
    r: &mut Report,
    order: Option<&[Key]>,
) -> Result<ImportInputs, String> {
    let settings = sync.settings();
    let (d_files, problems) = sync.read_disk()?;
    let base_state = sync.read_base_with_stamps()?;
    r.problems = problems;
    let Changed {
        mut wanted,
        mut tables,
    } = changed_on_disk(r, &settings, &d_files, &base_state);
    if let Some(order) = order {
        keep_in_order(r, &mut wanted, &mut tables, order);
    }
    let edits = match order {
        // the build's sources are the .sclb's own text: writing them edits nothing,
        // though the linked .sclb's original is still needed to swap SFB/SFC stubs
        Some(_) => super::sclb::Edits::no_edits(sync),
        None => super::sclb::Edits::of(sync),
    };
    let before = if wanted.is_empty() {
        None
    } else {
        Some(read_before(
            sync,
            s7,
            guard,
            r,
            &wanted,
            &base_state,
            &d_files,
        )?)
    };
    Ok(ImportInputs {
        settings,
        d_files,
        base_state,
        wanted,
        tables,
        edits,
        before,
    })
}

/// What changed on disk since the base and may go into STEP 7.
struct Changed {
    /// Blocks and sources.
    wanted: Vec<(Key, Wanted)>,
    /// Symbol tables, by program.
    tables: Vec<(Key, ProgramRef)>,
}

/// The blocks, sources and symbol tables that changed on disk since the base; what cannot go into
/// STEP 7 (deleted on disk, an unknown program) is reported here.
fn changed_on_disk(
    r: &mut Report,
    settings: &crate::sync::Settings,
    d_files: &BTreeMap<Key, File>,
    base_state: &BaseState,
) -> Changed {
    let mut wanted: Vec<(Key, Wanted)> = Vec::new();
    let mut tables: Vec<(Key, ProgramRef)> = Vec::new();
    let keys: BTreeSet<&Key> = d_files.keys().chain(base_state.files.keys()).collect();
    for k in keys {
        let (d, b) = (d_files.get(k), base_state.files.get(k));
        if text(d) == text(b) {
            continue;
        }
        let (plc, rest) = split_key(k);
        let Some(program) = settings.programs.get(plc) else {
            r.item(
                k,
                "error",
                format!("{plc} is no S7 program s7sync.ini knows: run 2 STEP 7 -> Disk"),
            );
            continue;
        };
        if is_symbols_key(k) {
            match d {
                Some(_) => tables.push((k.clone(), program.clone())),
                None => r.item(k, "skipped", "deleted on disk: s7daemon empties no symbol table (delete its rows in the Symbol Editor, then 2)"),
            }
            continue;
        }
        if d.is_none() {
            r.item(k, "skipped", "deleted on disk: s7daemon deletes no block or source in STEP 7 (delete it in the Manager, then 2)");
            continue;
        }
        let w = match source_name_of_key(k) {
            Some(name) => Wanted::source(program.clone(), name),
            None => Wanted::block(program.clone(), rest),
        };
        wanted.push((k.clone(), w));
    }
    Changed { wanted, tables }
}

/// Only what `order` names, in its order; the rest changed on disk is said and left alone.
fn keep_in_order(
    r: &mut Report,
    wanted: &mut Vec<(Key, Wanted)>,
    tables: &mut Vec<(Key, ProgramRef)>,
    order: &[Key],
) {
    let at = |k: &Key| order.iter().position(|o| o == k);
    let left = "changed on disk, not in the build's order: left for the next 1 Disk -> STEP 7";
    for (k, _) in wanted.iter().filter(|(k, _)| at(k).is_none()) {
        r.item(k, "skipped", left);
    }
    for (k, _) in tables.iter().filter(|(k, _)| at(k).is_none()) {
        r.item(k, "skipped", left);
    }
    wanted.retain(|(k, _)| at(k).is_some());
    tables.retain(|(k, _)| at(k).is_some());
    wanted.sort_by_key(|(k, _)| at(k));
}
