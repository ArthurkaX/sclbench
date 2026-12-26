use super::*;

#[test]
fn new_folder_is_a_repository_and_refuses_another_project() {
    let (_t, sync, _) = setup("prepare");
    assert!(sync.root.join(".git").is_dir());
    assert!(sync.root.join(".gitignore").is_file());
    assert!(sync.git.resolve("HEAD").is_some());
    assert!(!sync.prepare(r"c:\s7\PLANT\").unwrap());
    assert!(sync.prepare(r"C:\S7\other").unwrap_err().contains("not of"));
}
#[test]
fn conflicts_and_refusals() {
    let (_t, sync, project) = setup("conflict");
    let mut s7 = Fake::new(&[("FC1", "A\n"), ("FC2", "B\n"), ("DB3", "C\n")]);
    s7.symbols.insert("FC1".into(), "Motor".into());
    export(
        &sync,
        &project,
        &mut s7,
        &mut Always(Resolution::Skip),
        None,
    )
    .unwrap();
    let db3 = "view/S7_Program/Blocks/db3.awl";

    edit(&sync, FC1, "A disk\n");
    edit(&sync, FC2, "B disk\n");
    s7.blocks.insert("FC1".into(), "A step7\n".into());
    s7.blocks.insert("FC2".into(), "B step7\n".into());
    let cmp = compare(&sync, &project, &mut s7).unwrap();
    assert_eq!(
        outcomes(&cmp),
        vec![o("FC1", "conflict"), o("FC2", "conflict")]
    );
    assert!(!cmp.ok, "conflict in compare must set ok=false");

    let r = import(
        &sync,
        &project,
        &mut s7,
        &NoGuard,
        &mut Always(Resolution::Skip),
        false,
    )
    .unwrap();
    assert_eq!(
        outcomes(&r),
        vec![o("FC1", "conflict"), o("FC2", "conflict")]
    );
    assert!(!r.ok, "conflict in import must set ok=false");
    assert!(s7.writes.is_empty());

    let exp = export(
        &sync,
        &project,
        &mut s7,
        &mut Always(Resolution::Skip),
        None,
    )
    .unwrap();
    assert_eq!(
        outcomes(&exp),
        vec![o("FC1", "conflict"), o("FC2", "conflict")]
    );
    assert!(!exp.ok, "conflict in export must set ok=false");

    /// FC1 to the disk, the rest to STEP 7; the batches it was asked.
    #[derive(Default)]
    struct Per(Vec<(String, Vec<Key>)>);
    impl Resolver for Per {
        fn resolve(&mut self, action: &str, conflicts: &[Conflict]) -> Vec<Resolution> {
            self.0.push((
                action.to_string(),
                conflicts.iter().map(|c| c.key.clone()).collect(),
            ));
            conflicts
                .iter()
                .map(|c| {
                    assert!(c.disk.is_some() && c.step7.is_some() && c.base.is_some());
                    if c.key.ends_with("FC1") {
                        Resolution::Disk
                    } else {
                        Resolution::Step7
                    }
                })
                .collect()
        }
    }
    let mut per = Per::default();
    let r = import(&sync, &project, &mut s7, &NoGuard, &mut per, false).unwrap();
    // one question for both, before the first write
    assert_eq!(
        per.0,
        vec![(
            "import".to_string(),
            vec!["S7_Program/FC1".to_string(), "S7_Program/FC2".to_string()]
        )]
    );
    assert_eq!(
        outcomes(&r),
        vec![o("FC1", "verified"), o("FC2", "conflict-step7")]
    );
    assert!(r.ok);
    assert_eq!(s7.blocks["FC1"], "A disk\n");
    assert_eq!(disk(&sync, FC2), "B step7\r\n");
    assert!(status(&sync, &project).unwrap().items.is_empty());

    edit(&sync, db3, "C disk\n");
    struct Editor;
    impl Guard for Editor {
        fn check(&self, b: &str) -> Result<(), String> {
            if b == "DB3" {
                Err("open in an editor".into())
            } else {
                Ok(())
            }
        }
    }
    let r = import(
        &sync,
        &project,
        &mut s7,
        &Editor,
        &mut Always(Resolution::Skip),
        false,
    )
    .unwrap();
    assert_eq!(outcomes(&r), vec![o("DB3", "refused")]);
    assert!(!r.ok, "refused in import must set ok=false");
    s7.open.push("DB3".into());
    let r = import(
        &sync,
        &project,
        &mut s7,
        &NoGuard,
        &mut Always(Resolution::Skip),
        false,
    )
    .unwrap();
    assert_eq!(outcomes(&r), vec![o("DB3", "not-written")]);
    assert!(!r.ok);
    assert_eq!(
        outcomes(&status(&sync, &project).unwrap()),
        vec![o("DB3", "changed")]
    );
}
#[test]
fn ambiguity_no_double_representation_and_force_import() {
    let (_t, sync, project) = setup("ambig");
    let mut s7 = Fake::new(&[
        ("FC1", "FUNCTION FC 1\nEND_FUNCTION\n"),
        ("DB1", "DATA_BLOCK DB 1\nEND_DATA_BLOCK\n"),
        ("UDT1", "TYPE UDT 1\nEND_TYPE\n"),
    ]);
    s7.use_snapshot = true;
    s7.scl_blocks.insert("OB35".into());
    s7.block_seq.insert("OB35".into(), 1);
    s7.sources.insert(
        "90_03_obs".into(),
        FakeSource {
            kind: SourceKind::Scl,
            text: "ORGANIZATION_BLOCK OB35\nEND_ORGANIZATION_BLOCK\n".into(),
            stamp_ver: 1,
            timestamp_ms: Some(100),
        },
    );
    s7.sources.insert(
        "batch005".into(),
        FakeSource {
            kind: SourceKind::Scl,
            text: "ORGANIZATION_BLOCK OB35\nEND_ORGANIZATION_BLOCK\n".into(),
            stamp_ver: 1,
            timestamp_ms: Some(100),
        },
    );
    s7.sources.insert(
        "batch001".into(),
        FakeSource {
            kind: SourceKind::Scl,
            text: "TYPE UDT 1\nEND_TYPE\nDATA_BLOCK DB1\nEND_DATA_BLOCK\n".into(),
            stamp_ver: 1,
            timestamp_ms: Some(100),
        },
    );
    s7.block_ts.insert("OB35".into(), 200);
    s7.block_ts.insert("DB1".into(), 200);
    s7.block_ts.insert("UDT1".into(), 200);

    let mut skip = Always(Resolution::Skip);
    let r = export(&sync, &project, &mut s7, &mut skip, None).unwrap();
    assert!(r.ok);
    // Only FC1 (no source defines it) goes to Blocks/ & GenerateSource; DB1/UDT1/OB35 are from-source!
    assert_eq!(s7.generated_requests, vec![vec!["FC1".to_string()]]);
    assert!(sync.root.join("view/S7_Program/Blocks/fc1.awl").is_file());
    assert!(!sync.root.join("view/S7_Program/Blocks/db1.awl").exists());
    assert!(!sync.root.join("view/S7_Program/Blocks/udt1.awl").exists());
    assert!(
        r.problems
            .iter()
            .any(|p| p == "OB35 is defined by 90_03_obs and batch005"),
        "problems={:?}",
        r.problems
    );

    // status & compare both report the multi-source ambiguity
    let st = status(&sync, &project).unwrap();
    assert!(
        st.problems
            .iter()
            .any(|p| p == "OB35 is defined by 90_03_obs and batch005")
    );
    let cmp = compare(&sync, &project, &mut s7).unwrap();
    assert!(
        cmp.problems
            .iter()
            .any(|p| p == "OB35 is defined by 90_03_obs and batch005")
    );

    // Putting DB1 in Blocks/ triggers double-representation problem in status & compare
    edit(
        &sync,
        "view/S7_Program/Blocks/db1.awl",
        "DATA_BLOCK DB 1\nEND_DATA_BLOCK\n",
    );
    let st2 = status(&sync, &project).unwrap();
    assert!(
        st2.problems
            .iter()
            .any(|p| p.contains("DB1 is in Blocks/") && p.contains("batch001"))
    );
    let cmp2 = compare(&sync, &project, &mut s7).unwrap();
    assert!(
        cmp2.problems
            .iter()
            .any(|p| p.contains("DB1 is in Blocks/") && p.contains("batch001"))
    );
    std::fs::remove_file(sync.root.join("view/S7_Program/Blocks/db1.awl")).unwrap();

    // Editing batch005 and importing without --force is refused; with --force succeeds!
    edit(
        &sync,
        "view/S7_Program/Sources/batch005.scl",
        "ORGANIZATION_BLOCK OB35\n// edit\nEND_ORGANIZATION_BLOCK\n",
    );
    let r = import(&sync, &project, &mut s7, &NoGuard, &mut skip, false).unwrap();
    assert!(!r.ok);
    assert_eq!(outcomes(&r), vec![o("Sources/batch005", "refused")]);
    assert!(r.items[0].note.contains("--force"));

    let r = import(&sync, &project, &mut s7, &NoGuard, &mut skip, true).unwrap();
    assert!(r.ok);
    assert_eq!(outcomes(&r), vec![o("Sources/batch005", "verified")]);
}
#[test]
fn owner_choice_saved_in_settings_and_used_by_cli() {
    let (_t, sync, project) = setup("owner");
    let mut s7 = Fake::new(&[]);
    s7.use_snapshot = true;
    s7.scl_blocks.insert("OB35".into());
    s7.block_seq.insert("OB35".into(), 1);
    s7.sources.insert(
        "90_03_obs".into(),
        FakeSource {
            kind: SourceKind::Scl,
            text: "ORGANIZATION_BLOCK OB35\nEND_ORGANIZATION_BLOCK\n".into(),
            stamp_ver: 1,
            timestamp_ms: Some(100),
        },
    );
    s7.sources.insert(
        "batch005".into(),
        FakeSource {
            kind: SourceKind::Scl,
            text: "ORGANIZATION_BLOCK OB35\nEND_ORGANIZATION_BLOCK\n".into(),
            stamp_ver: 1,
            timestamp_ms: Some(100),
        },
    );
    s7.block_ts.insert("OB35".into(), 200);
    export(
        &sync,
        &project,
        &mut s7,
        &mut Always(Resolution::Skip),
        None,
    )
    .unwrap();

    struct AskOwner {
        asks: usize,
        pick: OwnerDecision,
    }
    impl Resolver for AskOwner {
        fn resolve(&mut self, _: &str, conflicts: &[Conflict]) -> Vec<Resolution> {
            vec![Resolution::Skip; conflicts.len()]
        }
        fn choose_owner(
            &mut self,
            _: &str,
            block: &str,
            source: &str,
            others: &[String],
        ) -> OwnerDecision {
            assert_eq!(block, "OB35");
            assert_eq!(source, "90_03_obs");
            assert_eq!(others, ["batch005"]);
            self.asks += 1;
            self.pick.clone()
        }
    }

    // First tray import of 90_03_obs asks once and stores `owner OB35 = 90_03_obs` in s7sync.ini
    edit(
        &sync,
        "view/S7_Program/Sources/90_03_obs.scl",
        "ORGANIZATION_BLOCK OB35\n// v2\nEND_ORGANIZATION_BLOCK\n",
    );
    let mut ask = AskOwner {
        asks: 0,
        pick: OwnerDecision::Use("90_03_obs".into()),
    };
    let r = import(&sync, &project, &mut s7, &NoGuard, &mut ask, false).unwrap();
    assert!(r.ok, "{r:?}");
    assert_eq!(ask.asks, 1);
    assert_eq!(outcomes(&r), vec![o("Sources/90_03_obs", "verified")]);
    assert_eq!(
        sync.settings().owner_of("S7_Program", "OB35"),
        Some("90_03_obs")
    );
    assert!(
        std::fs::read_to_string(sync.root.join(sync::SETTINGS))
            .unwrap()
            .contains("owner OB35 = 90_03_obs")
    );

    // Second import via CLI (Always, force=false) uses the stored owner without asking or --force
    edit(
        &sync,
        "view/S7_Program/Sources/90_03_obs.scl",
        "ORGANIZATION_BLOCK OB35\n// v3\nEND_ORGANIZATION_BLOCK\n",
    );
    let r = import(
        &sync,
        &project,
        &mut s7,
        &NoGuard,
        &mut Always(Resolution::Skip),
        false,
    )
    .unwrap();
    assert!(r.ok, "{r:?}");
    assert_eq!(outcomes(&r), vec![o("Sources/90_03_obs", "verified")]);

    // Importing the non-owner batch005 without --force is refused (without asking); --force still overrides
    edit(
        &sync,
        "view/S7_Program/Sources/batch005.scl",
        "ORGANIZATION_BLOCK OB35\n// b2\nEND_ORGANIZATION_BLOCK\n",
    );
    let r = import(
        &sync,
        &project,
        &mut s7,
        &NoGuard,
        &mut Always(Resolution::Skip),
        false,
    )
    .unwrap();
    assert!(!r.ok);
    assert_eq!(outcomes(&r), vec![o("Sources/batch005", "refused")]);
    assert!(r.items[0].note.contains("90_03_obs"));

    let r = import(
        &sync,
        &project,
        &mut s7,
        &NoGuard,
        &mut Always(Resolution::Skip),
        true,
    )
    .unwrap();
    assert!(r.ok);
    assert_eq!(outcomes(&r), vec![o("Sources/batch005", "verified")]);
}
