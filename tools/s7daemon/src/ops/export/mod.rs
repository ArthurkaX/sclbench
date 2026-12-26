//! 2 STEP 7 → Disk: STEP 7's view against the disk and the base, the conflicts asked once, then
//! the disk written.

use super::*;
use crate::config::Texts;
pub(super) mod texts;

/// 2 STEP 7 → Disk: every block and source (`only` `None`) or the selected items.
pub fn export(
    sync: &SyncDir,
    project: &ProjectRef,
    s7: &mut dyn Step7,
    resolver: &mut dyn Resolver,
    only: Option<&[Wanted]>,
) -> Result<Report, String> {
    export_with_texts(sync, project, s7, resolver, only, Texts::Simatic)
}

/// Only explicit exports may opt in. Post-write readback uses export().
pub fn export_with_texts(
    sync: &SyncDir,
    project: &ProjectRef,
    s7: &mut dyn Step7,
    resolver: &mut dyn Resolver,
    only: Option<&[Wanted]>,
    mode: Texts,
) -> Result<Report, String> {
    let mut batch = (mode == Texts::Files).then(|| texts::Batch::new(project));
    let mut r = Report::new("export", project, sync);
    let base_state = sync.read_base_with_stamps()?;
    let view = fetch_step7_view(sync, s7, only, &base_state, batch.as_mut())?;
    progress::phase(Phase::Write);
    let (d_files, problems) = sync.read_disk()?;
    r.problems = problems;

    let plcs: BTreeSet<String> = view.plcs.iter().cloned().collect();
    let wanted = wanted_key_set(sync, only);
    let mut keys: BTreeSet<Key> = view.files.keys().cloned().collect();
    if only.is_none() {
        keys.extend(
            d_files
                .keys()
                .chain(base_state.files.keys())
                .filter(|k| plcs.contains(split_key(k).0))
                .cloned(),
        );
        for k in d_files.keys().filter(|k| !plcs.contains(split_key(k).0)) {
            r.problems.push(format!(
                "{k}: its folder is no S7 program of the project, left alone"
            ));
        }
    } else if let Some(w) = &wanted {
        keys.extend(
            w.iter()
                .filter(|k| !view.failed.contains_key(*k) && !view.sourced.contains_key(*k))
                .cloned(),
        );
    }

    let mut base = BaseChanges::default();
    let mut edits = super::sclb::Edits::of(sync);

    let mut remaining_disk = d_files.clone();
    for (k, e) in &view.failed {
        if super::scl_no_source(&view, k, e, &base_state) {
            r.item(
                k,
                "no-text",
                format!("SCL block has no source in STEP 7 ({e})"),
            );
        } else {
            r.item(k, "error", not_read_note(k, e));
        }
    }
    drop_sourced_blocks(
        sync,
        &view,
        (&d_files, &base_state),
        (&mut remaining_disk, &mut base, &mut r),
    )?;
    collect_export_problems(&mut r, &view, &remaining_disk);
    let open: Vec<&Key> = keys
        .iter()
        .filter(|k| !view.failed.contains_key(*k) && !view.sourced.contains_key(*k))
        .collect();
    let answers = ask_export(sync, resolver, &view, &open, &d_files, &base_state);
    progress::phase(Phase::Write);
    for k in open {
        apply_export_key(
            sync,
            k,
            &view,
            (&d_files, &base_state),
            (&mut base, &mut edits, &mut r),
            answers.get(k).copied().unwrap_or(Resolution::Skip),
        )?;
    }
    finish_export(sync, &view, base, edits, &mut r)?;
    if let Some(batch) = batch {
        batch.report(&mut r);
    }
    Ok(r)
}

fn collect_export_problems(r: &mut Report, view: &Step7View, remaining_disk: &BTreeMap<Key, File>) {
    let owners = collect_source_owners(
        remaining_disk,
        Some(&view.source_owners),
        Some(&view.symbols_by_plc),
    );
    r.problems.extend(collect_ambiguities(
        remaining_disk,
        &owners,
        view.plcs.len() > 1,
    ));
    r.problems.extend(view.uncompiled.iter().cloned());
}

fn drop_sourced_blocks(
    sync: &SyncDir,
    view: &Step7View,
    (d_files, base_state): (&BTreeMap<Key, File>, &super::BaseState),
    (remaining_disk, base, r): (&mut BTreeMap<Key, File>, &mut BaseChanges, &mut Report),
) -> Result<(), String> {
    for (k, src_label) in &view.sourced {
        if let Some(d) = d_files.get(k) {
            if text(Some(d)) == text(base_state.files.get(k)) {
                sync.remove_file(&d.path)?;
                remaining_disk.remove(k);
                base.set(k, None, None);
                r.item(
                    k,
                    "from-source",
                    format!("from source {src_label} (removed duplicate Blocks/ file)"),
                );
            } else {
                r.item(
                    k,
                    "from-source",
                    format!(
                        "from source {src_label} (kept edited Blocks/ file {})",
                        d.path
                    ),
                );
            }
        } else {
            if base_state.files.contains_key(k) {
                base.set(k, None, None);
            }
            r.item(k, "from-source", format!("from source {src_label}"));
        }
    }
    Ok(())
}

fn apply_export_key(
    sync: &SyncDir,
    k: &str,
    view: &Step7View,
    (d_files, base_state): (&BTreeMap<Key, File>, &super::BaseState),
    (base, edits, r): (&mut BaseChanges, &mut super::sclb::Edits, &mut Report),
    answer: Resolution,
) -> Result<(), String> {
    let no_symbols = BTreeMap::new();
    let symbols = |k: &str| {
        view.symbols_by_plc
            .get(split_key(k).0)
            .unwrap_or(&no_symbols)
    };
    let (d, s, b) = (d_files.get(k), view.files.get(k), base_state.files.get(k));
    let st = view.stamps.get(k).map(String::as_str);
    match classify(text(d), text(s), text(b)) {
        State::Same => {
            if let (Some(d), Some(s)) = (d, s)
                && d.path != s.path
                && (is_source_key(k) || has_symbol(&s.path))
            {
                take_step7(sync, k, Some(d), Some(s), st, base)?;
                r.item(k, "renamed", format!("{} (renamed in STEP 7)", s.path));
            } else if let Some(st) = st
                && base_state.stamps.get(k).map(String::as_str) != Some(st)
            {
                base.set_stamp(k, st);
            }
        }
        State::Agreed => {
            base.set(k, s, st);
            r.item(k, "agreed", "disk and STEP 7 already alike");
        }
        State::Step7 => {
            take_step7(sync, k, d, s, st, base)?;
            edits.from_step7(k, s, b, symbols(k));
            r.item(
                k,
                if s.is_some() { "written" } else { "removed" },
                if s.is_some() {
                    ""
                } else {
                    "STEP 7 has it no more"
                },
            );
        }
        State::Disk => {
            // STEP 7 still holds the base text: its stamp describes the base, so keep it, or
            // every compare would fetch this object again (vmtest4: FC999, kept on disk from
            // a folder older than stamps.tsv, cost a GenerateSource on each compare)
            if let Some(st) = st
                && base_state.stamps.get(k).map(String::as_str) != Some(st)
            {
                base.set_stamp(k, st);
            }
            r.item(
                k,
                "kept",
                "changed on disk only: 1 Disk -> STEP 7 carries it",
            );
        }
        State::Conflict => match answer {
            Resolution::Step7 => {
                take_step7(sync, k, d, s, st, base)?;
                edits.from_step7(k, s, b, symbols(k));
                r.item(
                    k,
                    "conflict-step7",
                    "both changed: STEP 7 won, the disk file replaced",
                );
            }
            Resolution::Disk => {
                base.set(k, s, st);
                r.item(
                    k,
                    "conflict-disk",
                    "both changed: disk won, 1 Disk -> STEP 7 carries it",
                );
            }
            Resolution::Skip => r.item(k, "conflict", "both changed: skipped"),
        },
    }
    Ok(())
}

fn finish_export(
    sync: &SyncDir,
    view: &Step7View,
    base: BaseChanges,
    edits: super::sclb::Edits,
    r: &mut Report,
) -> Result<(), String> {
    progress::phase(Phase::Git);
    base.write(sync, "s7sync: STEP 7 -> disk")?;
    edits.record(sync, r);
    r.sort();
    view.push_facts(r);
    if !view.sourced.is_empty() {
        r.facts
            .push(("from_source", view.sourced.len().to_string()));
    }
    r.ok = r.compute_ok();
    let counts = format_counts(&view.files);
    r.summary = if r.items.is_empty() {
        format!("{counts} from STEP 7, disk already alike")
    } else {
        format!("{counts} from STEP 7: {}", r.tally())
    };
    if let Some(line) = super::no_text_line(&super::no_text(r)) {
        r.summary += &format!("; {line}");
    }
    if let Some(line) = super::scl_no_text_line(r) {
        r.summary += &format!("; {line}");
    }
    Ok(())
}

/// The export's conflicts, asked all at once before the disk is written.
fn ask_export(
    sync: &SyncDir,
    resolver: &mut dyn Resolver,
    view: &Step7View,
    keys: &[&Key],
    disk: &BTreeMap<Key, File>,
    base: &BaseState,
) -> BTreeMap<Key, Resolution> {
    let times = conflict::Times {
        step7: view.times.clone(),
    };
    let conflicts: Vec<Conflict> = keys
        .iter()
        .map(|k| (*k, disk.get(*k), view.files.get(*k), base.files.get(*k)))
        .filter(|(_, d, s, b)| classify(text(*d), text(*s), text(*b)) == State::Conflict)
        .map(|(k, d, s, b)| times.conflict(sync, k, d, s, b))
        .collect();
    conflict::ask(resolver, sync, "export", conflicts)
}
