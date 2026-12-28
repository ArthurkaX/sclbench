use super::*;
use crate::config::HelperKind;
use crate::ops::write_build::checks::Seen;

#[test]
fn a_not_kept_or_queued_edit_is_a_warning_line() {
    let report = crate::ops::Report {
        items: vec![
            crate::ops::Item {
                key: "S7_Program/FB10".into(),
                outcome: "written",
                note:
                    "FB10 not kept in plant.sclb: FB10 is in several block folders: give --folder"
                        .into(),
                errors: vec![],
            },
            crate::ops::Item {
                key: "S7_Program/FB20".into(),
                outcome: "written",
                note: "FB20 queued for plant.sclb: locked".into(),
                errors: vec![],
            },
            crate::ops::Item {
                key: "S7_Program/FB30".into(),
                outcome: "written",
                note: "kept as edit #7 of FB30 in plant.sclb".into(),
                errors: vec![],
            },
        ],
        ..Default::default()
    };
    let lines = not_kept_lines(&report);
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert!(lines[0].contains("not kept"), "{lines:?}");
    assert!(lines[1].contains("queued"), "{lines:?}");
    assert!(
        !lines.iter().any(|l| l.contains("kept as edit")),
        "{lines:?}"
    );
}

#[test]
fn an_open_editor_refuses_before_the_project_or_the_cpu_is_touched() {
    let _serial = super::RESTORE_LOCK.lock().unwrap();
    let tmp = std::env::temp_dir().join(format!("s7daemon-restore-test-{}", std::process::id()));
    let project = ProjectRef {
        name: format!("restore-refusal-{}", std::process::id()),
        path: Some(tmp.join("plant").display().to_string()),
        online: false,
    };
    let seen = Seen {
        processes: vec![("s7tgtopx.exe".into(), 400), ("S7kafapx.exe".into(), 77)],
        windows: vec!["SIMATIC Manager - plant".into()],
        step7_dir: Some(r"C:\Program Files (x86)\Siemens\Step7".into()),
        unwritable: vec![],
    };
    let setup = ComSetup {
        helpers: None,
        helper: HelperKind::Rust,
        manager: None,
    };
    let mut progress = |_: &str| {};
    let err = super::retry_busy(|| {
        restore_from_cpu(RestoreRequest {
            project: &project,
            program: None,
            block: "FC110",
            keep_startup: false,
            update_source: false,
            source_only: false,
            scratch: &tmp.join("scratch"),
            backup: &tmp.join("backup"),
            setup: setup.clone(),
            sclbench: Err("sclbench not needed".into()),
            seen: &seen,
            progress: &mut progress,
        })
    })
    .unwrap_err();
    assert!(
        err.contains("LAD/STL/FBD editor (S7kafapx.exe, PID 77)"),
        "{err}"
    );
    assert!(!tmp.exists());
}

#[test]
fn update_sync_hands_the_located_sclbench_to_the_sync_dir() {
    let tmp = std::env::temp_dir().join(format!(
        "s7daemon-restore-sync-test-{}-{}",
        std::process::id(),
        crate::util::unique()
    ));
    let exe = PathBuf::from(r"C:\S7Proj\s7daemon\sclbench.exe");
    let sync = sync_dir_for_update(&tmp, Ok(exe.clone()));
    assert_eq!(sync.sclbench.as_deref(), Some(exe.as_path()));
    let sync = sync_dir_for_update(&tmp, Err("sclbench.exe not beside s7daemon".into()));
    assert_eq!(sync.sclbench, None);
    assert!(!tmp.exists());
}

fn db_subblock(kind: SubblockKind, interface: Vec<u8>, code: Vec<u8>) -> Subblock {
    Subblock {
        attributes: 0,
        password: 0,
        kind,
        instance_access: None,
        language: sclbench_s7p::Language::Stl,
        lengths: [code.len(), interface.len(), 0],
        local_data_length: 0,
        code,
        interface,
        extra: Vec::new(),
        timestamp1: Vec::new(),
        timestamp2: Vec::new(),
        author: Vec::new(),
        family: Vec::new(),
        name: Vec::new(),
        version: Vec::new(),
    }
}

fn db_block(number: u32, interface: Vec<u8>, code: Vec<u8>, text: Option<&str>) -> Block {
    let mut subblocks = vec![db_subblock(SubblockKind::DbData, interface, code)];
    if let Some(text) = text {
        subblocks.push(db_subblock(
            SubblockKind::DbText,
            Vec::new(),
            text.as_bytes().to_vec(),
        ));
    }
    Block {
        problems: Vec::new(),
        id: String::new(),
        kind: BlockType::Db,
        number,
        language: sclbench_s7p::Language::Stl,
        family: Vec::new(),
        name: Vec::new(),
        author: Vec::new(),
        version: Vec::new(),
        subblocks,
    }
}

/// A UDT-declared DB (UDT 41) with five members: DINT, REAL x4.
fn udt_db_interface() -> Vec<u8> {
    vec![
        0x0c, 0x29, 0, 0x0d, 0, 0, 0, 0x11, 4, 5, 7, 4, 8, 4, 8, 4, 8, 4, 8, 4,
    ]
}

fn udt_db_diff(header: &str, names: &str) -> String {
    format!("{header}{names}\nEND_DATA_BLOCK")
}

#[test]
fn a_udt_db_compares_layout_when_one_side_names_members_positionally() {
    let header = "DATA_BLOCK DB 100\nTITLE =\nFAMILY : General\nVERSION : 0.0\n\n UDT 41\n";
    let named = db_block(
        100,
        udt_db_interface(),
        vec![0; 20],
        Some(
            "STRUCT\n   ECS : DINT;\n   LIC : REAL;\n   TIC : REAL;\n   NIR : REAL;\n   AUX : REAL;\n END_STRUCT ;",
        ),
    );
    let positional = db_block(100, udt_db_interface(), vec![0; 20], None);
    let after_diff = udt_db_diff(
        header,
        "STRUCT\n   ECS : DINT;\n   LIC : REAL;\n   TIC : REAL;\n   NIR : REAL;\n   AUX : REAL;\n END_STRUCT ;",
    );
    let cpu_decl = sclbench_mc7::db_declaration(&udt_db_interface()).unwrap();
    let cpu_diff = udt_db_diff(header, &cpu_decl);
    assert!(positional_names_only(&cpu_diff), "{cpu_diff}");
    assert!(!positional_names_only(&after_diff), "{after_diff}");
    assert!(db_diff_matches(&after_diff, &cpu_diff, &named, &positional));
}

#[test]
fn a_udt_db_member_type_change_still_differs() {
    let header = "DATA_BLOCK DB 100\nTITLE =\nFAMILY : General\nVERSION : 0.0\n\n UDT 41\n";
    let mut changed = udt_db_interface();
    changed[12] = 5; // second member REAL -> INT
    let named = db_block(
        100,
        udt_db_interface(),
        vec![0; 20],
        Some(
            "STRUCT\n   ECS : DINT;\n   LIC : REAL;\n   TIC : REAL;\n   NIR : REAL;\n   AUX : REAL;\n END_STRUCT ;",
        ),
    );
    let positional = db_block(100, changed.clone(), vec![0; 20], None);
    let after_diff = udt_db_diff(
        header,
        "STRUCT\n   ECS : DINT;\n   LIC : REAL;\n   TIC : REAL;\n   NIR : REAL;\n   AUX : REAL;\n END_STRUCT ;",
    );
    let cpu_decl = sclbench_mc7::db_declaration(&changed).unwrap();
    let cpu_diff = udt_db_diff(header, &cpu_decl);
    assert!(!db_diff_matches(
        &after_diff,
        &cpu_diff,
        &named,
        &positional
    ));
}

#[test]
fn a_db_with_real_names_still_compares_them() {
    let header = "DATA_BLOCK DB 200\nTITLE =\nFAMILY : General\nVERSION : 0.0\n\n STRUCT \t\n";
    let after = db_block(
        200,
        vec![5, 0, 0, 7, 0, 0, 0, 0x11, 4, 2, 5, 4, 5, 4],
        vec![0; 4],
        Some("STRUCT\n first : INT;\n second : INT;\n END_STRUCT ;"),
    );
    let cpu = db_block(
        200,
        vec![5, 0, 0, 7, 0, 0, 0, 0x11, 4, 2, 5, 4, 5, 4],
        vec![0; 4],
        Some("STRUCT\n first : INT;\n second : INT;\n END_STRUCT ;"),
    );
    let after_diff = udt_db_diff(
        header,
        "STRUCT \t\n first : INT;\n second : INT;\n END_STRUCT ;",
    );
    let renamed = udt_db_diff(
        header,
        "STRUCT \t\n first : INT;\n other : INT;\n END_STRUCT ;",
    );
    assert!(!positional_names_only(&after_diff));
    assert!(db_diff_matches(&after_diff, &after_diff, &after, &cpu));
    assert!(!db_diff_matches(&after_diff, &renamed, &after, &cpu));
}

#[test]
fn a_non_udt_db_with_mismatched_members_still_differs() {
    let header = "DATA_BLOCK DB 130\nTITLE =\nFAMILY : General\nVERSION : 0.0\n\n STRUCT \t\n";
    let after = db_block(
        130,
        vec![5, 0, 0, 7, 0, 0, 0, 0x11, 4, 2, 5, 4, 5, 4],
        vec![0; 4],
        Some("STRUCT\n first : INT;\n second : INT;\n END_STRUCT ;"),
    );
    let cpu = db_block(
        130,
        vec![5, 0, 0, 7, 0, 0, 0, 0x11, 4, 2, 5, 4, 7, 4],
        vec![0; 6],
        None,
    );
    let after_diff = udt_db_diff(
        header,
        "STRUCT \t\n first : INT;\n second : INT;\n END_STRUCT ;",
    );
    let cpu_diff = udt_db_diff(
        header,
        "STRUCT \t\n STAT0 : INT;\n STAT1 : DINT;\n END_STRUCT ;",
    );
    assert!(positional_names_only(&cpu_diff));
    assert!(!db_diff_matches(&after_diff, &cpu_diff, &after, &cpu));
}

#[test]
fn a_non_udt_db_with_the_same_layout_passes_despite_positional_names() {
    let header = "DATA_BLOCK DB 130\nTITLE =\nFAMILY : General\nVERSION : 0.0\n\n STRUCT \t\n";
    let interface = vec![5, 0, 0, 7, 0, 0, 0, 0x11, 4, 2, 5, 4, 5, 4];
    let after = db_block(
        130,
        interface.clone(),
        vec![0; 4],
        Some("STRUCT\n first : INT;\n second : INT;\n END_STRUCT ;"),
    );
    let cpu = db_block(130, interface, vec![0; 4], None);
    let after_diff = udt_db_diff(
        header,
        "STRUCT \t\n first : INT;\n second : INT;\n END_STRUCT ;",
    );
    let cpu_diff = udt_db_diff(
        header,
        "STRUCT \t\n STAT0 : INT;\n STAT1 : INT;\n END_STRUCT ;",
    );
    assert!(db_diff_matches(&after_diff, &cpu_diff, &after, &cpu));
}

/// The confirmation's read names the project; the refusal and the upload need STEP 7 and the
/// run's write lock, which another test may hold (the lock is one per session, not one per
/// project), so only the naming is checked here.
#[test]
fn the_startup_values_read_names_the_project() {
    let _serial = super::RESTORE_LOCK.lock().unwrap();
    let tmp = std::env::temp_dir().join(format!("s7daemon-preview-test-{}", std::process::id()));
    let seen = Seen {
        processes: vec![("S7kafapx.exe".into(), 78)],
        windows: vec!["LAD/STL/FBD - plant".into()],
        step7_dir: None,
        unwritable: vec![],
    };
    let setup = ComSetup {
        helpers: None,
        helper: HelperKind::C,
        manager: None,
    };
    let nowhere = ProjectRef {
        name: "plant".into(),
        path: None,
        online: false,
    };
    let err = preview_startup_values(PreviewRequest {
        project: &nowhere,
        program: None,
        block: "DB1",
        scratch: &tmp.join("scratch"),
        setup,
        sclbench: Err("sclbench not needed".into()),
        seen: &seen,
    })
    .unwrap_err();
    assert!(err.contains("names no folder"), "{err}");
    assert!(!tmp.exists());
}

#[test]
fn a_second_take_keeps_the_backup_that_holds_the_names() {
    let base = std::env::temp_dir().join(format!(
        "s7daemon-restore-marks-{}-{}",
        std::process::id(),
        crate::util::unique()
    ));
    let old = base.join("old-backup");
    let new = base.join("new-backup");
    let gone = base.join("gone-backup");
    std::fs::create_dir_all(&old).unwrap();
    std::fs::create_dir_all(&new).unwrap();
    let old_path = old.display().to_string();
    let new_path = new.display().to_string();
    let new = Some(new.clone());

    // both present: the previous backup that holds the names stays
    let prev = PositionalMark {
        members: 3,
        backup: Some(old_path.clone()),
        comments: 0,
        titles: 0,
        code: false,
    };
    assert_eq!(
        backup_for_mark(Some(&prev), new.as_deref()),
        Some(old_path.clone())
    );
    assert_eq!(
        backup_for_mark(None, new.as_deref()),
        Some(new_path.clone())
    );
    // the previous mark has no names left: the fresh backup is kept
    let done = PositionalMark {
        members: 0,
        backup: Some(old_path.clone()),
        comments: 0,
        titles: 0,
        code: false,
    };
    assert_eq!(
        backup_for_mark(Some(&done), new.as_deref()),
        Some(new_path.clone())
    );
    // the previous backup folder is gone (TEMP emptied): the fresh backup is kept
    let lost = PositionalMark {
        members: 3,
        backup: Some(gone.display().to_string()),
        comments: 0,
        titles: 0,
        code: false,
    };
    assert_eq!(
        backup_for_mark(Some(&lost), new.as_deref()),
        Some(new_path.clone())
    );
    // a code mark's comments count as names a previous backup holds
    let code = PositionalMark {
        members: 0,
        backup: Some(old_path.clone()),
        comments: 4,
        titles: 0,
        code: true,
    };
    assert_eq!(
        backup_for_mark(Some(&code), new.as_deref()),
        Some(old_path.clone())
    );
    // a legacy mark without a backup path falls to the fresh backup
    let legacy = PositionalMark {
        members: 2,
        backup: None,
        comments: 0,
        titles: 0,
        code: false,
    };
    assert_eq!(
        backup_for_mark(Some(&legacy), new.as_deref()),
        Some(new_path.clone())
    );
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn program_blocks_has_block_disambiguates_by_cpu_or_errors() {
    let block = |name: &str| crate::step7::BlockInfo {
        name: name.into(),
        is_scl: false,
        language: None,
        family: String::new(),
        author: String::new(),
        version: String::new(),
    };
    let prog = |name: &str, parent: &str, blocks: &[&str]| s7p_read::ProgramBlocks {
        program: ProgramRef {
            name: name.into(),
            parent: parent.into(),
        },
        station: String::new(),
        cpu: parent.into(),
        folder: Some("1".into()),
        blocks: Some(blocks.iter().map(|b| block(b)).collect()),
        has_sources: true,
    };
    let want = |parent: &str| ProgramRef {
        name: "Alpha".into(),
        parent: parent.into(),
    };

    // Two same-named programs on different CPUs: resolves to the matching CPU.
    let diff_cpu = [
        prog("Alpha", "CPU1", &["FC1"]),
        prog("Alpha", "CPU2", &["FC2"]),
    ];
    assert_eq!(
        program_blocks_has_block(&diff_cpu, &want("CPU1"), "FC1"),
        Ok(true)
    );
    assert_eq!(
        program_blocks_has_block(&diff_cpu, &want("CPU1"), "FC2"),
        Ok(false)
    );
    assert_eq!(
        program_blocks_has_block(&diff_cpu, &want("CPU2"), "FC2"),
        Ok(true)
    );

    // Two same-named programs without CPU (empty parent): error.
    let no_cpu = program_blocks_has_block(&diff_cpu, &want(""), "FC1").unwrap_err();
    assert!(no_cpu.contains("2 S7 programs named Alpha"), "{no_cpu}");

    // Two same-named programs on the same CPU: error.
    let same_cpu = [
        prog("Alpha", "CPU1", &["FC1"]),
        prog("Alpha", "CPU1", &["FC2"]),
    ];
    let err = program_blocks_has_block(&same_cpu, &want("CPU1"), "FC1").unwrap_err();
    assert!(err.contains("2 S7 programs named Alpha"), "{err}");

    // A program not in the inventory is an error, never "the block is absent".
    let missing = ProgramRef {
        name: "Beta".into(),
        parent: "CPU1".into(),
    };
    let err = program_blocks_has_block(&diff_cpu, &missing, "FC1").unwrap_err();
    assert!(err.contains("no S7 program named Beta"), "{err}");
}

#[test]
fn a_failed_inventory_is_an_error_not_block_absent() {
    let dir = std::env::temp_dir().join(format!("s7daemon-no-project-{}", crate::util::unique()));
    let _ = std::fs::remove_dir_all(&dir);
    let program = ProgramRef {
        name: "S7 Program".into(),
        parent: "CPU314".into(),
    };
    let err = project_has_block(&dir, &program, "FC1").unwrap_err();
    assert!(!err.trim().is_empty(), "{err}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_upload_precheck_failure_does_not_remove_the_block() {
    let base = std::env::temp_dir().join(format!(
        "s7daemon-upload-precheck-{}",
        crate::util::unique()
    ));
    let source_dir = base.join("empty-source");
    std::fs::create_dir_all(&source_dir).unwrap();
    let mut s7 = crate::ops::tests::Fake::new(&[]);
    let mut progress = |_: &str| {};
    let err = write_block(
        &mut s7,
        &crate::ops::tests::program(),
        "FC1",
        false,
        &source_dir,
        &crate::ops::tests::program(),
        None,
        &base,
        Path::new("sclbench"),
        None,
        true,
        &mut progress,
        Origin::Upload,
    )
    .unwrap_err();
    assert!(err.contains("copy FC1 from the upload copy"), "{err}");
    let seen = s7.seen.lock().unwrap().clone();
    assert!(
        !seen.iter().any(|s| s.starts_with("remove")),
        "a write that never began removed a block: {seen:?}"
    );
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn rollback_removes_only_when_absence_was_proved_and_the_write_began() {
    let mut s7 = crate::ops::tests::Fake::new(&[]);
    let program = crate::ops::tests::program();
    let err = super::rollback(&mut s7, &program, "FC1", None, Path::new("."), false).unwrap_err();
    assert!(err.contains("no backup"), "{err}");
    assert!(err.contains("left as it is"), "{err}");
    assert!(s7.seen.lock().unwrap().is_empty());
    assert_eq!(
        super::rollback_note_for(false, Ok(())),
        "; removed the block the write added"
    );
    assert_eq!(
        super::rollback_note_for(true, Ok(())),
        "; rolled back from the backup"
    );
    super::rollback(&mut s7, &program, "FC1", None, Path::new("."), true).unwrap();
    assert_eq!(
        s7.seen.lock().unwrap().as_slice(),
        ["remove FC1".to_string()]
    );

    // A copy that failed after it began (the block was proved absent) is removed.
    let base =
        std::env::temp_dir().join(format!("s7daemon-rollback-write-{}", crate::util::unique()));
    std::fs::create_dir_all(&base).unwrap();
    let mut s7 = crate::ops::tests::Fake::new(&[]);
    s7.fail_copy.push("FC1".into());
    let mut progress = |_: &str| {};
    let err = write_block(
        &mut s7,
        &program,
        "FC1",
        false,
        &base,
        &program,
        None,
        &base,
        Path::new("sclbench"),
        None,
        true,
        &mut progress,
        Origin::Cpu,
    )
    .unwrap_err();
    assert!(err.contains("removed the block the write added"), "{err}");
    assert!(!err.contains("backup"), "{err}");
    assert!(
        s7.seen.lock().unwrap().iter().any(|s| s == "remove FC1"),
        "{:?}",
        s7.seen.lock().unwrap()
    );
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn a_linked_store_that_cannot_be_asked_does_not_block_a_take() {
    let keeps = crate::ops::sclb::LinkedKeeps {
        sclb: "PLANT.sclb".into(),
        blocks: Vec::new(),
        why_not: Some("database is locked".into()),
    };
    assert!(super::keep_refusal_for(Some(&keeps), None, "FC1").is_none());
    let kept = crate::ops::sclb::LinkedKeeps {
        sclb: "PLANT.sclb".into(),
        blocks: vec![crate::ops::sclb::KeepRow {
            folder: "00000001".into(),
            block: "FC1".into(),
        }],
        why_not: None,
    };
    assert_eq!(
        super::keep_refusal_for(Some(&kept), Some("00000001"), "FC1").as_deref(),
        Some(
            "FC1 is kept as the original in PLANT.sclb: use the restored source again (withdraw) first"
        )
    );
}
