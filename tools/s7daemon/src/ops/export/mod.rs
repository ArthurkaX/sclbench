//! 2 STEP 7 → Disk: STEP 7's view against the disk and the base, the conflicts asked once, then
//! the disk written.

use super::*;
use crate::config::Texts;
pub(crate) mod fragment;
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

/// The sync update after taking `block`: like an export, but a file with unsynced disk changes
/// keeps every byte outside that block's unit, and a conflict on the block's own file leaves the
/// disk file alone with a warning naming it. Edits recorded in the `.sclb` are limited to `block`.
/// Returns the report and the warning lines for the result.
pub fn export_take(
    sync: &SyncDir,
    project: &ProjectRef,
    s7: &mut dyn Step7,
    resolver: &mut dyn Resolver,
    only: Option<&[Wanted]>,
    block: &str,
) -> Result<(Report, Vec<String>), String> {
    crate::sync::refuse_keep_failed_beside(Path::new(project.path.as_deref().unwrap_or_default()))?;
    crate::sync::refuse_keep_failed_root(&sync.root)?;
    let members = [block.to_string()];
    export_take_members(sync, project, s7, resolver, only, block, &members)
}

/// Like [`export_take`], with every member the take's group source update changed: a disk
/// conflict on the source replaces each of their units, keeping the rest of the file.
pub fn export_take_members(
    sync: &SyncDir,
    project: &ProjectRef,
    s7: &mut dyn Step7,
    resolver: &mut dyn Resolver,
    only: Option<&[Wanted]>,
    block: &str,
    members: &[String],
) -> Result<(Report, Vec<String>), String> {
    let mut warnings = Vec::new();
    crate::sync::refuse_keep_failed_beside(Path::new(project.path.as_deref().unwrap_or_default()))?;
    crate::sync::refuse_keep_failed_root(&sync.root)?;
    let report = export_run(
        sync,
        project,
        s7,
        resolver,
        only,
        Texts::Simatic,
        Some(block),
        Some(members),
        &mut warnings,
    )?;
    Ok((report, warnings))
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
    let mut warnings = Vec::new();
    crate::sync::refuse_keep_failed_beside(Path::new(project.path.as_deref().unwrap_or_default()))?;
    crate::sync::refuse_keep_failed_root(&sync.root)?;
    export_run(
        sync,
        project,
        s7,
        resolver,
        only,
        mode,
        None,
        None,
        &mut warnings,
    )
}

#[allow(clippy::too_many_arguments)]
fn export_run(
    sync: &SyncDir,
    project: &ProjectRef,
    s7: &mut dyn Step7,
    resolver: &mut dyn Resolver,
    only: Option<&[Wanted]>,
    mode: Texts,
    take_block: Option<&str>,
    take_members: Option<&[String]>,
    take_warnings: &mut Vec<String>,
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
        take_block.is_some(),
        take_warnings,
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
            take_block,
            take_members,
            take_warnings,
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
    take: bool,
    take_warnings: &mut Vec<String>,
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
                if take {
                    let line = format!(
                        "sync file {} not touched: it has unsynced disk changes",
                        d.path
                    );
                    if !take_warnings.contains(&line) {
                        take_warnings.push(line);
                    }
                }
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

#[allow(clippy::too_many_arguments)]
fn apply_export_key(
    sync: &SyncDir,
    k: &str,
    view: &Step7View,
    (d_files, base_state): (&BTreeMap<Key, File>, &super::BaseState),
    (base, edits, r): (&mut BaseChanges, &mut super::sclb::Edits, &mut Report),
    answer: Resolution,
    take_block: Option<&str>,
    take_members: Option<&[String]>,
    take_warnings: &mut Vec<String>,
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
            Resolution::Step7 if take_block.is_some_and(|_| is_source_key(k)) => {
                apply_take_source_conflict(
                    sync,
                    k,
                    d,
                    s,
                    b,
                    st,
                    base,
                    edits,
                    r,
                    take_block.unwrap_or_default(),
                    take_members,
                    symbols(k),
                    base_state.stamps.get(k).map(String::as_str),
                    take_warnings,
                )?;
            }
            Resolution::Step7 if take_block.is_some_and(|_| is_block_key(k)) => {
                let block = take_block.unwrap_or_default();
                let path = d.or(b).or(s).map(|f| f.path.as_str()).unwrap_or(k);
                let why = "it has unsynced disk changes";
                let line = format!("sync file {path} not touched: {why}");
                if !take_warnings.contains(&line) {
                    take_warnings.push(line);
                }
                edits.from_step7_block(k, s, b, symbols(k), Some(block));
                r.item(
                    k,
                    "conflict-step7",
                    format!("disk file {path} not touched: {why}"),
                );
            }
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
    mut edits: super::sclb::Edits,
    r: &mut Report,
) -> Result<(), String> {
    progress::phase(Phase::Git);
    let prepared = base.prepare(sync, "s7sync: STEP 7 -> disk")?;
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

/// A take on a source whose disk text changed: only the taken block's unit is replaced,
/// every other byte stays; a missing or changed unit, or a file that cannot be split, leaves
/// the disk file untouched and warns.
#[allow(clippy::too_many_arguments)]
fn apply_take_source_conflict(
    sync: &SyncDir,
    k: &str,
    d: Option<&File>,
    s: Option<&File>,
    b: Option<&File>,
    st: Option<&str>,
    base: &mut BaseChanges,
    edits: &mut super::sclb::Edits,
    r: &mut Report,
    block: &str,
    members: Option<&[String]>,
    symbols: &BTreeMap<String, String>,
    old_stamp: Option<&str>,
    warnings: &mut Vec<String>,
) -> Result<(), String> {
    let path = d.or(b).or(s).map(|f| f.path.as_str()).unwrap_or(k);
    let single = [block.to_string()];
    let blocks = members.filter(|m| !m.is_empty()).unwrap_or(&single);
    let (Some(d), Some(s)) = (d, s) else {
        let why = if s.is_none() {
            "STEP 7 has no source of it any more"
        } else {
            "it is missing from disk"
        };
        let line = format!("sync file {path} not touched: {why}");
        if !warnings.contains(&line) {
            warnings.push(line);
        }
        edits.record_step7_blocks(k, s, b, symbols, blocks);
        r.item(
            k,
            "conflict-step7",
            format!("disk file {path} not touched: {why}"),
        );
        return Ok(());
    };
    match replace_source_units(sync, &d.path, s, b, blocks, symbols) {
        Ok(new_base_text) => {
            let same_as_step7 = new_base_text == s.text;
            let base_file = File {
                path: b.map(|b| b.path.clone()).unwrap_or_else(|| s.path.clone()),
                text: new_base_text,
            };
            let stamp = if same_as_step7 { st } else { old_stamp };
            base.set(k, Some(&base_file), stamp);
            edits.record_step7_blocks(k, Some(s), b, symbols, blocks);
            r.item(
                k,
                "conflict-step7",
                if blocks.len() == 1 {
                    "both changed: only the taken block's unit replaced, the rest of the disk file kept"
                } else {
                    "both changed: only the taken blocks' units replaced, the rest of the disk file kept"
                },
            );
        }
        Err(why) => {
            let line = format!("sync file {} not touched: {why}", d.path);
            if !warnings.contains(&line) {
                warnings.push(line);
            }
            edits.record_step7_blocks(k, Some(s), b, symbols, blocks);
            r.item(
                k,
                "conflict-step7",
                format!("disk file {} not touched: {why}", d.path),
            );
        }
    }
    Ok(())
}

fn unit_for_block<'a>(
    split: &'a sclbench_awl::SplitSource,
    block: &str,
    symbols: &BTreeMap<String, String>,
) -> Result<&'a sclbench_awl::Unit, String> {
    let want: String = block
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        .to_ascii_uppercase();
    let hits: Vec<&sclbench_awl::Unit> = split
        .units
        .iter()
        .filter(|u| {
            let ident = String::from_utf8_lossy(&u.identifier);
            sclbench_awl::unit_block_name(&ident, symbols)
                .is_some_and(|name| name.eq_ignore_ascii_case(&want))
        })
        .collect();
    match hits.as_slice() {
        [one] => Ok(*one),
        [] => Err(format!("its unit for {block} is not there")),
        _ => Err(format!("{block} appears more than once in it")),
    }
}

fn write_disk_bytes(path: &std::path::Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    let mut tmp_name = path.file_name().unwrap_or_default().to_os_string();
    tmp_name.push(".s7tmp");
    let tmp = path.with_file_name(tmp_name);
    if let Err(e) = std::fs::write(&tmp, bytes) {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("{}: {e}", tmp.display()));
    }
    if let Err(e) = std::fs::rename(&tmp, path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("{}: {e}", path.display()));
    }
    Ok(())
}

/// Replaces only the taken blocks' units in the disk source file, keeping every other byte.
fn replace_source_units(
    sync: &SyncDir,
    disk_path: &str,
    step7: &File,
    base: Option<&File>,
    blocks: &[String],
    symbols: &BTreeMap<String, String>,
) -> Result<String, String> {
    if blocks.is_empty() {
        return Err("no block to replace in it".into());
    }
    let path = sync.root.join(disk_path);
    let raw = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let disk_split = sclbench_awl::split_source(&raw);
    if !disk_split.diagnostics.is_empty() {
        return Err("it cannot be split safely".into());
    }
    let base = base.ok_or("it has no base to compare the disk changes with")?;
    let base_split = sclbench_awl::split_source(base.text.as_bytes());
    if !base_split.diagnostics.is_empty() {
        return Err("its base text cannot be split safely".into());
    }
    let step7_split = sclbench_awl::split_source(step7.text.as_bytes());
    if !step7_split.diagnostics.is_empty() {
        return Err("STEP 7's source cannot be split safely".into());
    }
    let mut raw_cur = raw;
    let mut base_cur = base.text.as_bytes().to_vec();
    let mut replaced = std::collections::BTreeSet::new();
    for block in blocks {
        let disk_unit = unit_for_block(&disk_split, block, symbols)?;
        let disk_index = disk_split
            .units
            .iter()
            .position(|u| std::ptr::eq(u, disk_unit))
            .ok_or_else(|| format!("its unit for {block} is not there"))?;
        if !replaced.insert(disk_index) {
            continue;
        }
        let base_unit = unit_for_block(&base_split, block, symbols)?;
        if let Some(names) = crate::ops::export::fragment::options_changed_on_disk(
            &raw_cur, &base_cur, block, symbols,
        )? {
            let which = if names.contains(',') {
                "options"
            } else {
                "option"
            };
            return Err(format!(
                "its unit for {block} has unsynced disk changes: {which} {names} changed on disk"
            ));
        }
        let disk_text = crate::blocks::normalize(&crate::blocks::decode(&disk_unit.source));
        let base_text = crate::blocks::normalize(&crate::blocks::decode(&base_unit.source));
        if disk_text != base_text {
            return Err(format!("its unit for {block} has unsynced disk changes"));
        }
        let step7_unit = unit_for_block(&step7_split, block, symbols)?;
        let body = match std::str::from_utf8(&step7_unit.source) {
            Ok(text) => text.to_string(),
            Err(_) => crate::blocks::decode_cp1252(&step7_unit.source),
        };
        let options_line = match crate::blocks::parse_any_block(block) {
            Some(name) if !name.starts_with("DB") && !name.starts_with("UDT") => {
                crate::ops::export::fragment::option_line_above(
                    step7.text.as_bytes(),
                    block,
                    symbols,
                )?
            }
            _ => None,
        };
        raw_cur = crate::ops::export::fragment::replace_scl_fragment_for_export(
            &raw_cur,
            block,
            options_line.as_deref(),
            &body,
            symbols,
        )?;
        base_cur = crate::ops::export::fragment::replace_scl_fragment_for_export(
            &base_cur,
            block,
            options_line.as_deref(),
            &body,
            symbols,
        )?;
    }
    let after = sclbench_awl::split_source(&raw_cur);
    if after.units.len() != disk_split.units.len()
        || !after.diagnostics.is_empty()
        || after
            .units
            .iter()
            .zip(&disk_split.units)
            .enumerate()
            .any(|(i, (a, b))| !replaced.contains(&i) && a.source != b.source)
    {
        return Err("the replaced file cannot be split safely".into());
    }
    write_disk_bytes(&path, &raw_cur)?;
    String::from_utf8(base_cur).map_err(|_| "the replaced base is not text".to_string())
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
