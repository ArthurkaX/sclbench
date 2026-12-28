//! Updating the sync folder after a take: a source of several blocks keeps every byte outside
//! the taken block's unit, even when the disk changed, and never loses an unsynced edit silently.

use super::*;

const SOURCE_KEY: &str = "S7_Program/Sources/batch";
const SOURCE_PATH: &str = "view/S7_Program/Sources/batch.scl";

fn scl_text(fc10_body: &str, fc20_body: &str) -> String {
    format!(
        "FUNCTION FC 10 : VOID\nBEGIN\n  {fc10_body}\nEND_FUNCTION\nFUNCTION FC 20 : VOID\nBEGIN\n  {fc20_body}\nEND_FUNCTION\n"
    )
}

fn batch_setup(tag: &str) -> (Tmp, SyncDir, ProjectRef, Fake) {
    let (t, sync, project) = setup(tag);
    let mut s7 = Fake::new(&[]);
    s7.use_snapshot = true;
    s7.scl_blocks.insert("FC10".into());
    s7.scl_blocks.insert("FC20".into());
    s7.sources.insert(
        "batch".into(),
        FakeSource {
            kind: SourceKind::Scl,
            text: scl_text("NOP 0;", "NOP 0;"),
            stamp_ver: 1,
            timestamp_ms: None,
        },
    );
    let mut skip = Always(Resolution::Skip);
    let r = export(&sync, &project, &mut s7, &mut skip, None).unwrap();
    assert!(r.ok, "{r:?}");
    (t, sync, project, s7)
}

fn update_step7(s7: &mut Fake, fc10_body: &str, fc20_body: &str) {
    let source = s7.sources.get_mut("batch").unwrap();
    source.text = scl_text(fc10_body, fc20_body);
    source.stamp_ver += 1;
}

fn write_disk_raw(sync: &SyncDir, bytes: &[u8]) {
    std::fs::write(sync.root.join(SOURCE_PATH), bytes).unwrap();
}

fn disk_raw(sync: &SyncDir) -> Vec<u8> {
    std::fs::read(sync.root.join(SOURCE_PATH)).unwrap()
}

fn take_fc20(sync: &SyncDir, project: &ProjectRef, s7: &mut Fake) -> (Report, Vec<String>) {
    let wanted = [
        Wanted::block(super::program(), "FC20"),
        Wanted::source(super::program(), "batch"),
    ];
    let mut resolver = Always(Resolution::Step7);
    export_take(sync, project, s7, &mut resolver, Some(&wanted), "FC20").unwrap()
}

#[test]
fn names_written_by_m_survive_a_take_of_another_block_of_the_file() {
    let (_t, sync, project, mut s7) = batch_setup("take-sync-names");
    let old_stamp = sync
        .read_base_with_stamps()
        .unwrap()
        .stamps
        .get(SOURCE_KEY)
        .cloned();
    let disk_text = scl_text("NOP 0; // names written by M for FC10", "NOP 0;");
    write_disk_raw(&sync, disk_text.replace('\n', "\r\n").as_bytes());
    update_step7(&mut s7, "NOP 0;", "SET; // updated FC20");

    let (r, warnings) = take_fc20(&sync, &project, &mut s7);
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(
        outcomes(&r),
        vec![
            o("FC20", "from-source"),
            o("Sources/batch", "conflict-step7")
        ]
    );
    let disk = String::from_utf8(disk_raw(&sync)).unwrap();
    assert!(disk.contains("// names written by M for FC10"), "{disk}");
    assert!(disk.contains("SET; // updated FC20"), "{disk}");
    assert!(
        !disk.contains("NOP 0;\r\nEND_FUNCTION\r\nFUNCTION FC 20"),
        "{disk}"
    );
    let base = sync.read_base_with_stamps().unwrap();
    assert_eq!(
        base.files.get(SOURCE_KEY).unwrap().text,
        crate::blocks::normalize(&scl_text("NOP 0;", "SET; // updated FC20"))
    );
    assert_ne!(
        base.stamps.get(SOURCE_KEY).cloned(),
        old_stamp,
        "base equals STEP 7's text, so its stamp follows STEP 7's"
    );
    assert_eq!(
        outcomes(&status(&sync, &project).unwrap()),
        vec![o("Sources/batch", "changed")]
    );
}

#[test]
fn a_users_edit_of_a_neighbouring_block_survives_the_take() {
    let (_t, sync, project, mut s7) = batch_setup("take-sync-neighbour");
    let disk_text = scl_text("NOP 7; // user edit in FC10", "NOP 0;");
    write_disk_raw(&sync, disk_text.as_bytes());
    update_step7(&mut s7, "NOP 0;", "SET;");

    let (r, warnings) = take_fc20(&sync, &project, &mut s7);
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(
        outcomes(&r),
        vec![
            o("FC20", "from-source"),
            o("Sources/batch", "conflict-step7")
        ]
    );
    let disk = String::from_utf8(disk_raw(&sync)).unwrap();
    assert!(disk.contains("NOP 7; // user edit in FC10"), "{disk}");
    assert!(disk.contains("  SET;\n"), "{disk}");
}

#[test]
fn an_edit_of_the_taken_blocks_own_unit_is_kept_and_reported() {
    let (_t, sync, project, mut s7) = batch_setup("take-sync-own-edit");
    let old_base = sync.read_base_with_stamps().unwrap();
    let disk_text = scl_text("NOP 0;", "NOP 9; // unsynced FC20 edit");
    let before = disk_text.as_bytes().to_vec();
    write_disk_raw(&sync, &before);
    update_step7(&mut s7, "NOP 0;", "SET;");

    let (r, warnings) = take_fc20(&sync, &project, &mut s7);
    assert!(
        r.items.iter().any(|i| i.note.contains("not touched")),
        "{r:?}"
    );
    assert!(
        warnings
            .iter()
            .any(|w| w.contains("batch.scl") && w.contains("not touched")),
        "{warnings:?}"
    );
    assert!(
        warnings
            .iter()
            .any(|w| w.contains("FC20") && w.contains("unsynced")),
        "{warnings:?}"
    );
    assert_eq!(disk_raw(&sync), before, "the disk file must stay untouched");
    let base = sync.read_base_with_stamps().unwrap();
    assert_eq!(
        base.files.get(SOURCE_KEY).unwrap().text,
        old_base.files.get(SOURCE_KEY).unwrap().text
    );
    assert_eq!(
        base.stamps.get(SOURCE_KEY),
        old_base.stamps.get(SOURCE_KEY),
        "an untouched file keeps its base and stamp"
    );
    assert_eq!(
        outcomes(&status(&sync, &project).unwrap()),
        vec![o("Sources/batch", "changed")]
    );
    let step7_before = s7.sources["batch"].text.clone();
    let mut skip = Always(Resolution::Skip);
    let imported = import(&sync, &project, &mut s7, &NoGuard, &mut skip, false).unwrap();
    assert!(!imported.ok, "{imported:?}");
    assert!(
        imported
            .items
            .iter()
            .any(|i| i.key.ends_with("Sources/batch") && i.outcome == "conflict"),
        "{imported:?}"
    );
    assert_eq!(
        s7.sources["batch"].text, step7_before,
        "STEP 7 must not be written"
    );
    assert_eq!(disk_raw(&sync), before);
}

#[test]
fn disk_equal_to_base_is_replaced_whole_as_before() {
    let (_t, sync, project, mut s7) = batch_setup("take-sync-equal");
    let base_before = sync.read_base().unwrap();
    let base_file = base_before.get(SOURCE_KEY).unwrap();
    std::fs::write(
        sync.root.join(&base_file.path),
        base_file.text.replace('\n', "\r\n").as_bytes(),
    )
    .unwrap();
    update_step7(&mut s7, "NOP 0;", "SET;");

    let (r, warnings) = take_fc20(&sync, &project, &mut s7);
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(
        outcomes(&r),
        vec![o("FC20", "from-source"), o("Sources/batch", "written")]
    );
    let disk = String::from_utf8(disk_raw(&sync)).unwrap();
    assert!(disk.contains("  SET;\r\n"), "{disk}");
    assert_eq!(
        outcomes(&status(&sync, &project).unwrap()),
        Vec::<(String, &str)>::new()
    );
}

#[test]
fn untouched_bytes_keep_their_line_endings_and_encoding() {
    let (_t, sync, project, mut s7) = batch_setup("take-sync-bytes");
    let fc10 = b"FUNCTION FC 10 : VOID\nBEGIN\n  NOP 7; // caf\xe9\nEND_FUNCTION\n";
    let fc20 = b"FUNCTION FC 20 : VOID\nBEGIN\n  NOP 0;\nEND_FUNCTION\n";
    let mut before = Vec::new();
    before.extend_from_slice(fc10);
    before.extend_from_slice(fc20);
    write_disk_raw(&sync, &before);
    update_step7(&mut s7, "NOP 0;", "SET; // caf\u{e9}");

    let (r, warnings) = take_fc20(&sync, &project, &mut s7);
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(
        outcomes(&r),
        vec![
            o("FC20", "from-source"),
            o("Sources/batch", "conflict-step7")
        ]
    );
    let after = disk_raw(&sync);
    assert_eq!(
        &after[..fc10.len()],
        fc10,
        "the neighbour's bytes must stay"
    );
    let replaced = &after[fc10.len()..];
    let new_fc20 = b"FUNCTION FC 20 : VOID\nBEGIN\n  SET; // caf\xe9\nEND_FUNCTION\n";
    assert_eq!(
        replaced,
        new_fc20,
        "{:?}",
        String::from_utf8_lossy(replaced)
    );
}

#[test]
fn an_option_changed_only_on_disk_refuses_the_take_and_names_it() {
    let (_t, sync, project, mut s7) = batch_setup("take-sync-disk-option");
    let opt = "{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='n'}";
    let disk_text = format!(
        "FUNCTION FC 10 : VOID\nBEGIN\n  NOP 0;\nEND_FUNCTION\n{opt}\nFUNCTION FC 20 : VOID\nBEGIN\n  NOP 0;\nEND_FUNCTION\n"
    );
    write_disk_raw(&sync, disk_text.as_bytes());
    let before = disk_raw(&sync);
    let old_base = sync.read_base_with_stamps().unwrap();
    update_step7(&mut s7, "NOP 0;", "SET;");

    let (r, warnings) = take_fc20(&sync, &project, &mut s7);
    assert!(
        r.items.iter().any(|i| i.note.contains("not touched")),
        "{r:?}"
    );
    assert!(
        warnings.iter().any(|w| {
            w.contains("FC20")
                && w.contains("unsynced disk changes")
                && w.contains("Scl_OptimizeObjectCode")
        }),
        "{warnings:?}"
    );
    assert_eq!(disk_raw(&sync), before, "the disk file stays untouched");
    let base = sync.read_base_with_stamps().unwrap();
    assert_eq!(
        base.files.get(SOURCE_KEY).unwrap().text,
        old_base.files.get(SOURCE_KEY).unwrap().text
    );
}

#[test]
fn a_changed_option_line_and_its_restore_reach_the_disk_and_base_copy() {
    let (_t, sync, project) = setup("take-sync-options");
    let old = "{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}";
    let new = "{Scl_OptimizeObjectCode:='y'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='n'}";
    let old_text = format!(
        "{old}\nFUNCTION FC 10 : VOID\nBEGIN\n  NOP 0;\nEND_FUNCTION\n// comment FC 30\nFUNCTION FC 20 : VOID\nBEGIN\n  NOP 0;\nEND_FUNCTION\n// tail FC 30\nFUNCTION FC 30 : VOID\nBEGIN\n  NOP 0;\nEND_FUNCTION\n"
    );
    let new_text = format!(
        "{old}\nFUNCTION FC 10 : VOID\nBEGIN\n  NOP 0;\nEND_FUNCTION\n// comment FC 30\n{new}\nFUNCTION FC 20 : VOID\nBEGIN\n  SET;\nEND_FUNCTION\n// tail FC 30\n{old}\nFUNCTION FC 30 : VOID\nBEGIN\n  NOP 0;\nEND_FUNCTION\n"
    );
    let mut s7 = Fake::new(&[]);
    s7.use_snapshot = true;
    for block in ["FC10", "FC20", "FC30"] {
        s7.scl_blocks.insert(block.into());
    }
    s7.sources.insert(
        "batch".into(),
        FakeSource {
            kind: SourceKind::Scl,
            text: old_text.clone(),
            stamp_ver: 1,
            timestamp_ms: None,
        },
    );
    let mut skip = Always(Resolution::Skip);
    let r = export(&sync, &project, &mut s7, &mut skip, None).unwrap();
    assert!(r.ok, "{r:?}");
    let disk_text = format!(
        "{old}\nFUNCTION FC 10 : VOID\nBEGIN\n  NOP 7; // user edit\nEND_FUNCTION\n// comment FC 30\nFUNCTION FC 20 : VOID\nBEGIN\n  NOP 0;\nEND_FUNCTION\n// tail FC 30\nFUNCTION FC 30 : VOID\nBEGIN\n  NOP 0;\nEND_FUNCTION\n"
    );
    write_disk_raw(&sync, disk_text.replace('\n', "\r\n").as_bytes());
    let source = s7.sources.get_mut("batch").unwrap();
    source.text = new_text.clone();
    source.stamp_ver += 1;

    let wanted = [
        Wanted::block(super::program(), "FC20"),
        Wanted::source(super::program(), "batch"),
    ];
    let mut resolver = Always(Resolution::Step7);
    let (r, warnings) = export_take(
        &sync,
        &project,
        &mut s7,
        &mut resolver,
        Some(&wanted),
        "FC20",
    )
    .unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(
        outcomes(&r),
        vec![
            o("FC20", "from-source"),
            o("Sources/batch", "conflict-step7")
        ]
    );
    let disk = String::from_utf8(disk_raw(&sync)).unwrap();
    assert!(disk.contains("NOP 7; // user edit"), "{disk}");
    assert_eq!(
        disk,
        format!(
            "{old}\r\nFUNCTION FC 10 : VOID\r\nBEGIN\r\n  NOP 7; // user edit\r\nEND_FUNCTION\r\n// comment FC 30\r\n{new}\r\nFUNCTION FC 20 : VOID\r\nBEGIN\r\n  SET;\r\nEND_FUNCTION\r\n// tail FC 30\r\n{old}\r\nFUNCTION FC 30 : VOID\r\nBEGIN\r\n  NOP 0;\r\nEND_FUNCTION\r\n"
        )
    );
    let base = sync.read_base_with_stamps().unwrap();
    assert_eq!(
        base.files.get(SOURCE_KEY).unwrap().text,
        crate::blocks::normalize(&new_text)
    );
    assert_eq!(
        outcomes(&status(&sync, &project).unwrap()),
        vec![o("Sources/batch", "changed")]
    );
    // A disk copy equal to the new base has no conflict on the next run either.
    let base_text = base.files.get(SOURCE_KEY).unwrap().text.clone();
    write_disk_raw(&sync, base_text.as_bytes());
    let mut skip = Always(Resolution::Skip);
    let again = export(&sync, &project, &mut s7, &mut skip, None).unwrap();
    assert!(again.ok, "{again:?}");
    assert!(
        !again
            .items
            .iter()
            .any(|i| i.key.ends_with("Sources/batch") && i.outcome.contains("conflict")),
        "{again:?}"
    );
}

#[test]
fn a_file_that_cannot_be_split_safely_is_not_touched() {
    let (_t, sync, project, mut s7) = batch_setup("take-sync-unsplit");
    let before = b"FUNCTION FC 10 : VOID\nBEGIN\n  NOP 0;\nEND_FUNCTION\nBROKEN".to_vec();
    write_disk_raw(&sync, &before);
    update_step7(&mut s7, "NOP 0;", "SET;");

    let (r, warnings) = take_fc20(&sync, &project, &mut s7);
    assert!(
        r.items.iter().any(|i| i.note.contains("not touched")),
        "{r:?}"
    );
    assert!(
        warnings
            .iter()
            .any(|w| w.contains("batch.scl") && w.contains("not touched")),
        "{warnings:?}"
    );
    assert_eq!(disk_raw(&sync), before);
}

#[test]
fn an_unsynced_blocks_own_view_file_is_not_touched_and_is_named() {
    let (_t, sync, project) = setup("take-sync-block-view");
    let mut s7 = Fake::new(&[(
        "FC1",
        "FUNCTION FC 1 : VOID\nBEGIN\n  NOP 0;\nEND_FUNCTION\n",
    )]);
    s7.use_snapshot = true;
    let mut skip = Always(Resolution::Skip);
    export(&sync, &project, &mut s7, &mut skip, None).unwrap();
    let base_before = sync.read_base_with_stamps().unwrap();
    let (key, file) = base_before
        .files
        .iter()
        .find(|(k, _)| k.ends_with("/FC1"))
        .map(|(k, f)| (k.clone(), f.clone()))
        .unwrap();
    let raw = b"FUNCTION FC 1 : VOID\r\nBEGIN\r\n  NOP 7; // unsynced\r\nEND_FUNCTION\r\n";
    std::fs::write(sync.root.join(&file.path), raw).unwrap();
    s7.blocks.insert(
        "FC1".into(),
        "FUNCTION FC 1 : VOID\nBEGIN\n  SET;\nEND_FUNCTION\n".into(),
    );

    let wanted = [Wanted::block(super::program(), "FC1")];
    let mut resolver = Always(Resolution::Step7);
    let (r, warnings) = export_take(
        &sync,
        &project,
        &mut s7,
        &mut resolver,
        Some(&wanted),
        "FC1",
    )
    .unwrap();
    assert!(
        r.items.iter().any(|i| i.note.contains("not touched")),
        "{r:?}"
    );
    assert!(
        warnings
            .iter()
            .any(|w| w.contains(&file.path) && w.contains("not touched")),
        "{warnings:?}"
    );
    assert_eq!(std::fs::read(sync.root.join(&file.path)).unwrap(), raw);
    let base = sync.read_base_with_stamps().unwrap();
    assert_eq!(
        base.files.get(&key).unwrap().text,
        base_before.files.get(&key).unwrap().text,
        "an untouched block view keeps its old base"
    );
    assert_eq!(base.stamps.get(&key), base_before.stamps.get(&key));
}

#[cfg(unix)]
#[test]
fn a_clean_take_records_a_neighbours_step7_change_in_the_sclb() {
    let (t, sync, project, mut s7) = batch_setup("take-sync-sclb-clean");
    let (sclb, build, tools) = super::sclb::sclb_files(&t);
    let sync = super::sclb::link(&sync, &sclb, &build, &tools, true);
    update_step7(&mut s7, "NOP 7;", "SET;");

    let (r, warnings) = take_fc20(&sync, &project, &mut s7);
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(
        outcomes(&r),
        vec![o("FC20", "from-source"), o("Sources/batch", "written")]
    );
    let log = super::sclb::log(&tools);
    assert!(log.contains(" FC20 "), "{log}");
    assert!(
        log.contains(" FC10 "),
        "with a clean disk the whole source moves on, so the neighbour's STEP 7 change is recorded: {log}"
    );
}

#[cfg(unix)]
#[test]
fn a_partial_replacement_records_only_the_taken_blocks_edit_in_the_sclb() {
    let (t, sync, project, mut s7) = batch_setup("take-sync-sclb-partial");
    let (sclb, build, tools) = super::sclb::sclb_files(&t);
    let sync = super::sclb::link(&sync, &sclb, &build, &tools, true);
    let disk_text = scl_text("NOP 7; // disk edit in FC10", "NOP 0;");
    write_disk_raw(&sync, disk_text.as_bytes());
    update_step7(&mut s7, "NOP 0;", "SET; // updated FC20");
    update_step7(
        &mut s7,
        "NOP 8; // STEP 7 edit in FC10",
        "SET; // updated FC20",
    );

    let (r, warnings) = take_fc20(&sync, &project, &mut s7);
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(
        outcomes(&r),
        vec![
            o("FC20", "from-source"),
            o("Sources/batch", "conflict-step7")
        ]
    );
    let log = super::sclb::log(&tools);
    assert!(log.contains(" FC20 "), "{log}");
    assert!(
        !log.contains(" FC10 "),
        "a partial replacement records only the taken block: {log}"
    );
}

#[cfg(unix)]
#[test]
fn a_not_touched_take_still_records_the_taken_blocks_edit_in_the_sclb() {
    let (t, sync, project, mut s7) = batch_setup("take-sync-sclb-untouched");
    let (sclb, build, tools) = super::sclb::sclb_files(&t);
    let sync = super::sclb::link(&sync, &sclb, &build, &tools, true);
    let disk_text = scl_text("NOP 0;", "NOP 9; // unsynced FC20");
    write_disk_raw(&sync, disk_text.as_bytes());
    update_step7(&mut s7, "NOP 7;", "SET;");

    let (r, warnings) = take_fc20(&sync, &project, &mut s7);
    assert!(
        warnings.iter().any(|w| w.contains("not touched")),
        "{warnings:?}"
    );
    assert_eq!(
        outcomes(&r),
        vec![
            o("FC20", "from-source"),
            o("Sources/batch", "conflict-step7")
        ]
    );
    let log = super::sclb::log(&tools);
    assert!(log.contains(" FC20 "), "{log}");
    assert!(!log.contains(" FC10 "), "{log}");
}

fn scl_text3(fc10_body: &str, fc20_body: &str, fc30_body: &str) -> String {
    format!(
        "FUNCTION FC 10 : VOID\nBEGIN\n  {fc10_body}\nEND_FUNCTION\nFUNCTION FC 20 : VOID\nBEGIN\n  {fc20_body}\nEND_FUNCTION\nFUNCTION FC 30 : VOID\nBEGIN\n  {fc30_body}\nEND_FUNCTION\n"
    )
}

#[test]
fn a_neighbour_changed_in_step7_and_another_on_disk_stay_a_conflict_after_take_and_import() {
    let (_t, sync, project) = setup("take-sync-base-partial");
    let mut s7 = Fake::new(&[]);
    s7.use_snapshot = true;
    s7.scl_blocks.insert("FC10".into());
    s7.scl_blocks.insert("FC20".into());
    s7.scl_blocks.insert("FC30".into());
    s7.sources.insert(
        "batch".into(),
        FakeSource {
            kind: SourceKind::Scl,
            text: scl_text3("NOP 0;", "NOP 0;", "NOP 0;"),
            stamp_ver: 1,
            timestamp_ms: None,
        },
    );
    let mut skip = Always(Resolution::Skip);
    let r = export(&sync, &project, &mut s7, &mut skip, None).unwrap();
    assert!(r.ok, "{r:?}");
    let old_base = sync.read_base_with_stamps().unwrap();
    let fc10 = "FUNCTION FC 10 : VOID\nBEGIN\n  NOP 7; // disk edit in FC10\nEND_FUNCTION\n";
    let fc20 = "FUNCTION FC 20 : VOID\nBEGIN\n  NOP 0;\nEND_FUNCTION\n";
    let fc30 = "FUNCTION FC 30 : VOID\nBEGIN\n  NOP 0;\nEND_FUNCTION\n";
    write_disk_raw(&sync, format!("{fc10}{fc20}{fc30}").as_bytes());
    let source = s7.sources.get_mut("batch").unwrap();
    source.text = scl_text3(
        "NOP 0;",
        "SET; // taken FC20",
        "NOP 8; // STEP 7 edit in FC30",
    );
    source.stamp_ver += 1;

    let (r, warnings) = take_fc20(&sync, &project, &mut s7);
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(
        outcomes(&r),
        vec![
            o("FC20", "from-source"),
            o("Sources/batch", "conflict-step7")
        ]
    );
    let disk_after_take = String::from_utf8(disk_raw(&sync)).unwrap();
    assert!(
        disk_after_take.contains("disk edit in FC10"),
        "{disk_after_take}"
    );
    assert!(
        disk_after_take.contains("SET; // taken FC20"),
        "{disk_after_take}"
    );
    let fc30_at = disk_after_take.find("FUNCTION FC 30").unwrap();
    assert_eq!(
        &disk_after_take[fc30_at..],
        "FUNCTION FC 30 : VOID\nBEGIN\n  NOP 0;\nEND_FUNCTION\n"
    );
    let base = sync.read_base_with_stamps().unwrap();
    assert_eq!(
        base.files.get(SOURCE_KEY).unwrap().text,
        crate::blocks::normalize(&scl_text3("NOP 0;", "SET; // taken FC20", "NOP 0;")),
        "the base has only the taken unit replaced, not STEP 7's other change"
    );
    assert_eq!(
        base.stamps.get(SOURCE_KEY),
        old_base.stamps.get(SOURCE_KEY),
        "base differs from STEP 7, so the old stamp stays"
    );

    let step7_text = s7.sources["batch"].text.clone();
    let imported = import(&sync, &project, &mut s7, &NoGuard, &mut skip, false).unwrap();
    assert!(!imported.ok, "{imported:?}");
    assert!(
        imported
            .items
            .iter()
            .any(|i| i.key.ends_with("Sources/batch") && i.outcome == "conflict"),
        "{imported:?}"
    );
    assert_eq!(s7.sources["batch"].text, step7_text, "STEP 7 change stays");
    assert_eq!(
        disk_raw(&sync),
        disk_after_take.as_bytes(),
        "disk edit stays"
    );
}

fn batch3_text(fc10: &str, fc20: &str, fc30: &str) -> String {
    format!(
        "FUNCTION FC 10 : VOID\nBEGIN\n  {fc10}\nEND_FUNCTION\nFUNCTION FC 20 : VOID\nBEGIN\n  {fc20}\nEND_FUNCTION\nFUNCTION FC 30 : VOID\nBEGIN\n  {fc30}\nEND_FUNCTION\n"
    )
}

fn batch3_setup(tag: &str) -> (Tmp, SyncDir, ProjectRef, Fake) {
    let (t, sync, project) = setup(tag);
    let mut s7 = Fake::new(&[]);
    s7.use_snapshot = true;
    for name in ["FC10", "FC20", "FC30"] {
        s7.scl_blocks.insert(name.into());
    }
    s7.sources.insert(
        "batch".into(),
        FakeSource {
            kind: SourceKind::Scl,
            text: batch3_text("NOP 0;", "NOP 0;", "NOP 0;"),
            stamp_ver: 1,
            timestamp_ms: None,
        },
    );
    let mut skip = Always(Resolution::Skip);
    let r = export(&sync, &project, &mut s7, &mut skip, None).unwrap();
    assert!(r.ok, "{r:?}");
    (t, sync, project, s7)
}

#[test]
fn a_disk_conflict_replaces_every_member_the_group_changed() {
    let (_t, sync, project, mut s7) = batch3_setup("take-sync-group");
    let disk_text = batch3_text("NOP 7; // user edit FC10", "NOP 0;", "NOP 0;");
    write_disk_raw(&sync, disk_text.replace('\n', "\r\n").as_bytes());
    let new_text = batch3_text("NOP 0;", "SET; // FC20", "SET; // FC30");
    let source = s7.sources.get_mut("batch").unwrap();
    source.text = new_text.clone();
    source.stamp_ver += 1;
    let wanted = [
        Wanted::block(super::program(), "FC20"),
        Wanted::source(super::program(), "batch"),
    ];
    let mut resolver = Always(Resolution::Step7);
    let members = ["FC20".to_string(), "FC30".to_string()];
    let (r, warnings) = export_take_members(
        &sync,
        &project,
        &mut s7,
        &mut resolver,
        Some(&wanted),
        "FC20",
        &members,
    )
    .unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(
        outcomes(&r),
        vec![
            o("FC20", "from-source"),
            o("Sources/batch", "conflict-step7")
        ]
    );
    let disk = String::from_utf8(disk_raw(&sync)).unwrap();
    assert!(disk.contains("NOP 7; // user edit FC10"), "{disk}");
    assert!(disk.contains("SET; // FC20"), "{disk}");
    assert!(disk.contains("SET; // FC30"), "{disk}");
    let base = sync.read_base_with_stamps().unwrap();
    assert_eq!(
        base.files.get(SOURCE_KEY).unwrap().text,
        crate::blocks::normalize(&new_text)
    );
}

#[test]
fn a_group_conflict_with_one_unsynced_member_leaves_the_whole_file_untouched() {
    let (_t, sync, project, mut s7) = batch3_setup("take-sync-group-unsynced");
    let disk_text = batch3_text("NOP 0;", "NOP 0;", "NOP 9; // unsynced FC30");
    write_disk_raw(&sync, disk_text.as_bytes());
    let before = disk_raw(&sync);
    let source = s7.sources.get_mut("batch").unwrap();
    source.text = batch3_text("NOP 0;", "SET; // FC20", "SET; // FC30");
    source.stamp_ver += 1;
    let wanted = [
        Wanted::block(super::program(), "FC20"),
        Wanted::source(super::program(), "batch"),
    ];
    let mut resolver = Always(Resolution::Step7);
    let members = ["FC20".to_string(), "FC30".to_string()];
    let (r, warnings) = export_take_members(
        &sync,
        &project,
        &mut s7,
        &mut resolver,
        Some(&wanted),
        "FC20",
        &members,
    )
    .unwrap();
    assert!(
        r.items.iter().any(|i| i.note.contains("not touched")),
        "{r:?}"
    );
    assert!(
        warnings
            .iter()
            .any(|w| w.contains("batch.scl") && w.contains("not touched") && w.contains("FC30")),
        "{warnings:?}"
    );
    assert_eq!(disk_raw(&sync), before);
}
