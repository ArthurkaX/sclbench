use super::*;

#[test]
fn the_loop() {
    let (_t, sync, project) = setup("loop");
    let mut s7 = Fake::new(&[
        (
            "FC1",
            "FUNCTION FC 1\nTITLE = Füller\n  NOP 0;\nEND_FUNCTION\n",
        ),
        ("FC2", "FUNCTION FC 2\nEND_FUNCTION\n"),
    ]);
    s7.symbols.insert("FC1".into(), "Motor".into());
    let mut skip = Always(Resolution::Skip);

    assert!(
        import(&sync, &project, &mut s7, &NoGuard, &mut skip, false)
            .unwrap_err()
            .contains("run 2")
    );

    let r = export(&sync, &project, &mut s7, &mut skip, None).unwrap();
    assert_eq!(outcomes(&r), vec![o("FC1", "written"), o("FC2", "written")]);
    assert_eq!(
        disk(&sync, FC1),
        "FUNCTION FC 1\r\nTITLE = Füller\r\n  NOP 0;\r\nEND_FUNCTION\r\n"
    );
    assert!(sync.settings().programs.contains_key("S7_Program"));
    assert!(status(&sync, &project).unwrap().items.is_empty());
    assert!(compare(&sync, &project, &mut s7).unwrap().items.is_empty());
    assert_eq!(
        commit(&sync, &project, "first").unwrap().facts[0].0,
        "commit"
    );

    edit(
        &sync,
        FC1,
        "FUNCTION FC 1\nTITLE = Füller 2\n  NOP 0;\nEND_FUNCTION\n",
    );
    assert_eq!(
        outcomes(&status(&sync, &project).unwrap()),
        vec![o("FC1", "changed")]
    );
    assert_eq!(
        outcomes(&compare(&sync, &project, &mut s7).unwrap()),
        vec![o("FC1", "disk")]
    );
    let r = import(&sync, &project, &mut s7, &NoGuard, &mut skip, false).unwrap();
    assert_eq!(outcomes(&r), vec![o("FC1", "verified")]);
    assert!(r.ok);
    assert!(s7.blocks["FC1"].contains("Füller 2"));
    assert!(status(&sync, &project).unwrap().items.is_empty());
    assert!(
        import(&sync, &project, &mut s7, &NoGuard, &mut skip, false)
            .unwrap()
            .items
            .is_empty()
    );

    s7.blocks.insert(
        "FC2".into(),
        "FUNCTION FC 2\n  NOP 1;\nEND_FUNCTION\n".into(),
    );
    assert_eq!(
        outcomes(&compare(&sync, &project, &mut s7).unwrap()),
        vec![o("FC2", "step7")]
    );
    edit(&sync, FC1, "FUNCTION FC 1\nEND_FUNCTION\n");
    let r = export(&sync, &project, &mut s7, &mut skip, None).unwrap();
    assert_eq!(outcomes(&r), vec![o("FC1", "kept"), o("FC2", "written")]);
    assert!(disk(&sync, FC2).contains("NOP 1"));
    assert!(disk(&sync, FC1).starts_with("FUNCTION FC 1\r\nEND_FUNCTION"));
}
#[test]
fn fast_stamps_only_fetch_changed_items() {
    let (_t, sync, project) = setup("fast");
    let mut s7 = Fake::new(&[("FC1", "A\n"), ("FC2", "B\n"), ("FC3", "C\n")]);
    s7.use_snapshot = true;
    let mut skip = Always(Resolution::Skip);

    export(&sync, &project, &mut s7, &mut skip, None).unwrap();
    // Change ONLY FC2 in STEP 7
    s7.blocks.insert("FC2".into(), "B2\n".into());
    s7.bump_block("FC2");
    let before = s7.generate_calls;
    let r = export(&sync, &project, &mut s7, &mut skip, None).unwrap();
    assert_eq!(outcomes(&r), vec![o("FC2", "written")]);
    assert_eq!(s7.generate_calls, before + 1);
    assert!(s7.writes.is_empty());

    // Compare now: FC1, FC2, FC3 all unchanged -> 0 generate calls!
    let before = s7.generate_calls;
    let cmp = compare(&sync, &project, &mut s7).unwrap();
    assert!(cmp.items.is_empty());
    assert_eq!(s7.generate_calls, before);
}
#[test]
fn a_run_reports_its_phases() {
    let (_t, sync, project) = setup("phases");
    let mut s7 = Fake::new(&[("FC1", "A\n"), ("FC2", "B\n"), ("FC3", "C\n")]);
    s7.use_snapshot = true;
    let mut skip = Always(Resolution::Skip);
    let meter = crate::progress::Meter::new();
    let run = crate::progress::attach(meter.clone());

    export(&sync, &project, &mut s7, &mut skip, None).unwrap();
    // the helper's count fills in the generate phase; the fake has no helper
    assert_eq!(s7.stages, vec!["generate 0/3"]);
    assert_eq!(meter.stage().unwrap().to_string(), "git");

    s7.stages.clear();
    edit(&sync, "view/S7_Program/Blocks/fc1.awl", "A2\n");
    edit(&sync, FC2, "B2\n");
    import(&sync, &project, &mut s7, &NoGuard, &mut skip, false).unwrap();
    assert_eq!(
        s7.stages,
        vec!["compile 1/2", "verify 1/2", "compile 2/2", "verify 2/2"]
    );

    // the conflict window may wait for minutes: the run says it waits for the person
    struct Seen(Vec<String>);
    impl Resolver for Seen {
        fn resolve(&mut self, _: &str, conflicts: &[Conflict]) -> Vec<Resolution> {
            self.0
                .extend(crate::progress::current().map(|s| s.to_string()));
            vec![Resolution::Disk; conflicts.len()]
        }
    }
    s7.stages.clear();
    edit(&sync, FC2, "B disk\n");
    s7.blocks.insert("FC2".into(), "B step7\n".into());
    let mut seen = Seen(Vec::new());
    import(&sync, &project, &mut s7, &NoGuard, &mut seen, false).unwrap();
    assert_eq!(seen.0, vec!["waiting for your choice on 1 conflict(s)"]);
    assert_eq!(s7.stages, vec!["generate 0/1", "compile 1/1", "verify 1/1"]);
    assert!(!meter.is_finished());
    drop(run);
    assert!(meter.is_finished());
}
#[test]
fn export_keeps_the_stamp_of_an_object_kept_on_disk() {
    let (_t, sync, project) = setup("keptstamp");
    let mut s7 = Fake::new(&[("FC1", "FUNCTION FC 1\nEND_FUNCTION\n")]);
    s7.symbols.insert("FC1".into(), "Motor".into());
    s7.use_snapshot = true;
    let mut skip = Always(Resolution::Skip);
    export(&sync, &project, &mut s7, &mut skip, None).unwrap();
    // the stamp moves without a text change (as a base older than stamps.tsv) and the disk
    // file is edited: export keeps it and must remember STEP 7's stamp
    s7.bump_block("FC1");
    edit(&sync, FC1, "FUNCTION FC 1\n  NOP 0;\nEND_FUNCTION\n");
    let r = export(&sync, &project, &mut s7, &mut skip, None).unwrap();
    assert_eq!(outcomes(&r), vec![o("FC1", "kept")]);
    let before = s7.generate_calls;
    let cmp = compare(&sync, &project, &mut s7).unwrap();
    assert_eq!(outcomes(&cmp), vec![o("FC1", "disk")]);
    assert_eq!(s7.generate_calls, before);
}
#[test]
fn import_lists_a_project_the_list_lacks() {
    let (_t, sync, project) = setup("unlisted");
    let mut s7 = Fake::new(&[("FC2", "FUNCTION FC 2\nEND_FUNCTION\n")]);
    let mut skip = Always(Resolution::Skip);
    export(&sync, &project, &mut s7, &mut skip, None).unwrap();
    s7.unlisted = true;
    assert!(
        export(&sync, &project, &mut s7, &mut skip, None)
            .unwrap_err()
            .contains(crate::step7::NOT_LISTED)
    );
    edit(&sync, FC2, "FUNCTION FC 2\n  NOP 0;\nEND_FUNCTION\n");
    struct Busy;
    impl Guard for Busy {
        fn check(&self, _: &str) -> Result<(), String> {
            Err("SIMATIC Manager is busy".into())
        }
    }
    assert!(
        import(&sync, &project, &mut s7, &Busy, &mut skip, false)
            .unwrap_err()
            .contains("not added to the list now")
    );
    assert!(s7.unlisted);
    let r = import(&sync, &project, &mut s7, &NoGuard, &mut skip, false).unwrap();
    assert_eq!(outcomes(&r), vec![o("FC2", "verified")]);
    assert!(
        r.problems
            .iter()
            .any(|p| p.contains("added to STEP 7's project list"))
    );
    assert!(!s7.unlisted);
}
#[test]
fn export_of_a_selection() {
    let (_t, sync, project) = setup("only");
    let mut s7 = Fake::new(&[("FC1", "A\n"), ("FC2", "B\n")]);
    export(
        &sync,
        &project,
        &mut s7,
        &mut Always(Resolution::Skip),
        None,
    )
    .unwrap();
    s7.blocks.insert("FC1".into(), "A2\n".into());
    s7.blocks.insert("FC2".into(), "B2\n".into());
    let only = [Wanted::block(program(), "FC2")];
    let r = export(
        &sync,
        &project,
        &mut s7,
        &mut Always(Resolution::Skip),
        Some(&only),
    )
    .unwrap();
    assert_eq!(outcomes(&r), vec![o("FC2", "written")]);
    assert_eq!(disk(&sync, "view/S7_Program/Blocks/fc1.awl"), "A\r\n");
    let j = r.json();
    assert!(j.starts_with("{\"action\":\"export\",\"ok\":true,"), "{j}");
    assert!(
        j.contains(
            "{\"program\":\"S7_Program\",\"block\":\"FC2\",\"outcome\":\"written\",\"note\":\"\"}"
        ),
        "{j}"
    );
}

#[test]
fn new_source_with_compile_error_is_removed_from_step7() {
    let (_t, sync, project) = setup("new-src-err");
    let mut s7 = Fake::new(&[("FC1", "A\n")]);
    export(
        &sync,
        &project,
        &mut s7,
        &mut Always(Resolution::Skip),
        None,
    )
    .unwrap();
    commit(&sync, &project, "base").unwrap();

    let sources_dir = sync.root.join("view/S7_Program/Sources");
    std::fs::create_dir_all(&sources_dir).unwrap();
    std::fs::write(
        sources_dir.join("fc_new.scl"),
        "FUNCTION FC2 : VOID\nBEGIN\nNOT_COMPILED\nEND_FUNCTION\n",
    )
    .unwrap();
    let r = import(
        &sync,
        &project,
        &mut s7,
        &NoGuard,
        &mut Always(Resolution::Skip),
        false,
    )
    .unwrap();
    let item = r
        .items
        .iter()
        .find(|i| i.key.ends_with("fc_new"))
        .expect("fc_new item");
    assert_eq!(item.outcome, "not-written");
    assert!(
        item.note.contains("new source removed"),
        "expected 'new source removed' in {:?}",
        item.note
    );
    assert!(!s7.sources.contains_key("fc_new"));
}

#[test]
fn new_source_without_error_is_kept_in_step7() {
    let (_t, sync, project) = setup("new-src-ok");
    let mut s7 = Fake::new(&[("FC1", "A\n")]);
    export(
        &sync,
        &project,
        &mut s7,
        &mut Always(Resolution::Skip),
        None,
    )
    .unwrap();
    commit(&sync, &project, "base").unwrap();

    let sources_dir = sync.root.join("view/S7_Program/Sources");
    std::fs::create_dir_all(&sources_dir).unwrap();
    std::fs::write(
        sources_dir.join("fc_new.scl"),
        "FUNCTION FC2 : VOID\nBEGIN\nEND_FUNCTION\n",
    )
    .unwrap();
    let r = import(
        &sync,
        &project,
        &mut s7,
        &NoGuard,
        &mut Always(Resolution::Skip),
        false,
    )
    .unwrap();
    let item = r
        .items
        .iter()
        .find(|i| i.key.ends_with("fc_new"))
        .expect("fc_new item");
    assert_eq!(item.outcome, "verified");
    assert!(!item.note.contains("new source removed"));
    assert!(s7.sources.contains_key("fc_new"));
}
