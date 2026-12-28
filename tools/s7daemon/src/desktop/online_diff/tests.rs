use super::*;

const SAMPLE: &str = r#"{
      "listed": "2026-12-15 20:00:00",
      "cpu_project": "C:\\S7\\plant",
      "program": "C:\\S7\\plant\\S7Prog",
      "module_state": "256",
      "counts": {"equal": 1, "time_only": 1, "differs": 1, "values": 1, "only_cpu": 1, "only_offline": 1},
      "stale_offline_columns": [],
      "blocks": [
        {"block":"DB1","verdict":"equal","fields":[],
         "cpu":{"modified":"2026-12-10 12:15:28","size":44,"language":"DB"},
         "offline":{"modified":"2026-12-10 12:15:28","size":44},"step7":"equal"},
        {"block":"FC1","verdict":"time_only","fields":[],
         "cpu":{"modified":"2026-12-10 12:15:28","size":44,"language":"STL"},
         "offline":{"modified":"2026-12-10 12:17:03","size":44},"step7":"same code, time stamps differ"},
        {"block":"FB2","verdict":"differs","fields":["code_time","size","step7"],
         "cpu":{"modified":"2026-12-10 12:15:28","size":38,"language":"STL"},
         "offline":{"modified":"2026-12-10 12:17:03","size":40},"step7":"differs"},
        {"block":"DB5","verdict":"values","fields":[],
         "cpu":{"modified":"2026-12-10 12:15:28","size":512,"language":"DB"},
         "offline":{"modified":"2026-12-10 12:17:03","size":512},"step7":"differs"},
        {"block":"FC3","verdict":"only_cpu","fields":[],
         "cpu":{"modified":"2026-12-10 12:15:28","size":44,"language":"STL"},
         "offline":null,"step7":"no offline block"},
        {"block":"FC4","verdict":"only_offline","fields":[],
         "cpu":null,"offline":{"modified":"2026-12-10 12:17:03","size":46},"step7":"no CPU block"}
      ]
    }"#;

#[test]
fn parses_the_compare_answer_and_counts_five_groups() {
    let r = parse(SAMPLE).unwrap();
    assert_eq!(r.blocks.len(), 6);
    assert_eq!(r.listed.as_deref(), Some("2026-12-15 20:00:00"));
    assert_eq!(
        r.summary(),
        Summary {
            equal: 2,
            differs: 1,
            values: 1,
            only_cpu: 1,
            only_offline: 1,
            no_text: 0
        }
    );
    assert_eq!(
        r.summary().line(),
        "6 blocks: equal 2, differs 1, values 1, only CPU 1, only offline 1"
    );
    assert_eq!(
        r.summary().line_in(Origin::Upload),
        "6 blocks: equal 2, differs 1, values 1, only upload 1, only offline 1"
    );
    assert_eq!(
        State::Connected(parse(SAMPLE).unwrap()).summary_for(Origin::Upload),
        "6 blocks: equal 2, differs 1, values 1, only upload 1, only offline 1"
    );
    // the DB's actual values need their own toggle under "Differences only"
    assert_eq!(r.visible(true), [2, 4, 5]);
    assert_eq!(r.visible_with(true, true, false, true), [2, 3, 4, 5]);
    assert_eq!(r.visible(false), [0, 1, 2, 3, 4, 5]);
    let b = &r.blocks[2];
    assert_eq!(b.status(), Status::Differs);
    assert_eq!(b.status_label(), "differs (code_time, size, step7)");
    assert_eq!(b.difference_text(), "code time, size, STEP 7 compare");
    assert_eq!(b.cpu.as_ref().unwrap().size, Some(38));
    assert_eq!(b.offline.as_ref().unwrap().size, Some(40));
    assert_eq!(
        b.cpu.as_ref().unwrap().modified.as_deref(),
        Some("2026-12-10 12:15:28")
    );
    assert_eq!(r.blocks[0].status_label(), "equal");
    assert_eq!(r.blocks[1].status_label(), "same code, time stamps differ");
    assert_eq!(r.blocks[3].status(), Status::Values);
    assert_eq!(r.blocks[3].status_label(), "DB actual values differ");
    assert_eq!(
        r.blocks[3].difference_text(),
        "DB actual values differ (the size is the same)"
    );
    assert!(!r.blocks[3].is_difference());
    assert_eq!(r.blocks[4].status_label(), "only in CPU");
    assert_eq!(r.blocks[5].status_label(), "only offline (not loaded)");
    assert_eq!(
        r.blocks[4].cpu.as_ref().unwrap().language.as_deref(),
        Some("STL")
    );
    assert!(r.blocks[4].offline.is_none());
}

#[test]
fn a_positional_block_stays_under_differences_only_and_search_narrows_names() {
    let mut r = parse(SAMPLE).unwrap();
    r.blocks[0].positional = Some(PositionalMark {
        members: 3,
        backup: None,
        comments: 0,
        titles: 0,
        code: false,
    });
    assert_eq!(r.visible(true), [0, 2, 4, 5]);
    assert_eq!(r.summary().equal, 2);
    assert_eq!(r.summary().differs, 1);
    assert_eq!(r.visible_with_search(true, true, false, false, "dB"), [0]);
    assert_eq!(r.visible_with_search(true, true, false, true, "db"), [0, 3]);
    assert_eq!(
        r.visible_with_search(false, true, false, false, "fc"),
        [1, 4, 5]
    );
    assert_eq!(r.visible_with_search(true, true, false, false, "FC4"), [5]);
}

#[test]
fn upload_note_names_the_upload_date_only_when_checked() {
    let mut r = parse(SAMPLE).unwrap();
    assert_eq!(r.upload_note(), None);
    r.upload = Some(Box::new(UploadCheck {
        at: "upl folder 00000001".into(),
        blocks: 4,
        oldest: Some("2015-01-16 01:01:37".into()),
        newest: Some("2024-05-18 23:59:59".into()),
        checked: 3,
        layout_differs: 1,
        unchecked: 1,
        unchecked_missing: 1,
        unchecked_newer: 0,
    }));
    assert_eq!(
        r.upload_note().as_deref(),
        Some("layout checked against upload (2024-05-18)")
    );
    r.upload.as_mut().unwrap().checked = 0;
    assert_eq!(r.upload_note(), None);
}

#[test]
fn field_and_status_words() {
    let table = [
        (Field::CodeTime, "code_time", "code time"),
        (Field::Size, "size", "size"),
        (Field::Step7, "step7", "STEP 7 compare"),
        (Field::Layout, "layout", "layout (upload)"),
    ];
    for (f, key, label) in table {
        assert_eq!((f.key(), f.label()), (key, label));
    }
    for (v, s, difference, values) in [
        (Verdict::Equal, Status::Equal, false, false),
        (Verdict::ValuesOnly, Status::Values, false, true),
        (Verdict::Values, Status::Values, false, true),
        (Verdict::TimeOnly, Status::Equal, false, false),
        (Verdict::Differs, Status::Differs, true, false),
        (Verdict::OnlyCpu, Status::OnlyCpu, true, false),
        (Verdict::OnlyOffline, Status::OnlyOffline, true, false),
    ] {
        let block = Block {
            block: "DB1".into(),
            verdict: v,
            fields: vec![],
            cpu: None,
            offline: None,
            step7: String::new(),
            notes: Vec::new(),
            restore: RestoreHints::default(),
            source: SourceInfo::default(),
            positional: None,
        };
        assert_eq!((v.status(), v.is_difference()), (s, difference));
        assert_eq!(block.is_values(), values, "{v:?}");
    }
}

#[test]
fn time_only_blocks_count_equal_until_time_is_counted() {
    let r = parse(SAMPLE).unwrap();
    let time_only = &r.blocks[1];
    assert!(time_only.is_time_only());
    assert_eq!(time_only.status(), Status::Equal);
    assert_eq!(time_only.status_when(false), Status::Differs);
    assert_eq!(time_only.status_label_when(false), "differs (time only)");
    assert_eq!(time_only.status_detail_when(false), "time only");
    assert_eq!(time_only.difference_text_when(false), "time only");
    assert_eq!(time_only.difference_sides_when(true), None);
    assert_eq!(time_only.difference_sides_when(false), Some(true));
    assert_eq!(
        r.summary_when(false),
        Summary {
            equal: 1,
            differs: 2,
            values: 1,
            only_cpu: 1,
            only_offline: 1,
            no_text: 0,
        }
    );
    assert_eq!(r.visible_when(true, false), [1, 2, 4, 5]);
    assert_eq!(r.visible_when(false, false), [0, 1, 2, 3, 4, 5]);

    // `online compare --json` reports a block whose code time alone differs as `differs`
    // with only `code_time` in `fields` (no STEP 7 compare, or compare equal after a
    // compile). It is the same time-only case.
    let mut code_time = r.blocks[2].clone();
    code_time.verdict = Verdict::Differs;
    code_time.fields = vec![Field::CodeTime];
    assert!(code_time.is_time_only());
    assert_eq!(code_time.status_when(true), Status::Equal);
    assert_eq!(code_time.status_when(false), Status::Differs);
    assert_eq!(code_time.status_label_when(false), "differs (time only)");
    assert_eq!(
        code_time.status_label_when(true),
        "same code, time stamps differ"
    );
    assert_eq!(code_time.difference_sides_when(true), None);
    assert_eq!(code_time.difference_sides_when(false), Some(true));
    assert_eq!(
        code_time.status_detail_when(true),
        "same code, time stamps differ"
    );
    assert_eq!(
        code_time.difference_text_when(true),
        "same code, time stamps differ"
    );
    code_time.fields = vec![Field::CodeTime, Field::Step7];
    assert!(!code_time.is_time_only());
    assert_eq!(code_time.status_when(true), Status::Differs);
}

#[test]
fn states_distinguish_no_connection_and_failures() {
    let ok = from_sclbench(Some(0), SAMPLE, "");
    assert!(matches!(ok, State::Connected(_)));
    assert_eq!(ok.connection_label(), "connected");
    // exit 1 with the JSON is a comparison with differences, not a failed command
    let differs = from_sclbench(Some(1), SAMPLE, "");
    assert!(matches!(differs, State::Connected(_)));
    // exit 1 without JSON is a failure and names sclbench's last line
    let failed = from_sclbench(Some(1), "", "sclbench: no project at C:\\x\n");
    assert_eq!(
        failed,
        State::Failed("sclbench online compare ended with 1: sclbench: no project at C:\\x".into())
    );
    assert!(failed.summary().starts_with("failed: "));
    let stopped = from_sclbench(None, "", "killed");
    assert_eq!(
        stopped,
        State::Failed("sclbench online compare was stopped: killed".into())
    );
    let bad = from_sclbench(Some(0), "not json", "stderr line");
    assert!(matches!(bad, State::Failed(_)));
    let no = State::NoConnection("Connection to the module failed (0x80004005)".into());
    assert_eq!(no.connection_label(), "no connection");
    assert_eq!(
        no.message(),
        Some("Connection to the module failed (0x80004005)")
    );
    assert_eq!(
        no.summary(),
        "no connection: Connection to the module failed (0x80004005)"
    );
    assert_eq!(State::Loading.connection_label(), "checking…");
    assert_eq!(State::Loading.message(), None);
    assert!(parse("{").is_err());
}
#[test]
fn differing_db_values_and_only_cpu_blocks_have_a_difference_to_show() {
    let table = [
        (Verdict::Equal, None),
        (Verdict::ValuesOnly, None),
        (Verdict::Values, Some(true)),
        (Verdict::TimeOnly, None),
        (Verdict::Differs, Some(true)),
        (Verdict::OnlyCpu, Some(false)),
        (Verdict::OnlyOffline, None),
    ];
    for (verdict, want) in table {
        let block = Block {
            block: "FC1".into(),
            verdict,
            fields: vec![],
            cpu: None,
            offline: None,
            step7: String::new(),
            notes: Vec::new(),
            restore: RestoreHints::default(),
            source: SourceInfo::default(),
            positional: None,
        };
        assert_eq!(block.difference_sides(), want, "{verdict:?}");
    }
}

#[test]
fn take_list_counts_separate_positional_names_from_left_after_ticks() {
    let list = TakeList {
        sure: 32,
        unsure: 4,
        left: 46,
        ..TakeList::default()
    };
    assert_eq!(
        list.counts_text(),
        "32 sure, 4 unsure, 46 positional names now"
    );
    assert_eq!(
        list.summary_line(),
        "older layout: 32 sure, 4 unsure, 46 positional names now"
    );
    assert!(!list.summary_line().contains("46 left"));
}

#[test]
fn diff_state_summary_counts_lines() {
    let ready = DiffState::Ready(BlockTexts {
        project: "A\nB\n".into(),
        cpu: "A\nC\n".into(),
        initial_values_missing: false,
        names_from_offline: false,
        names_interface_differs: false,
    });
    assert_eq!(ready.summary(), "project 2 lines, CPU 2 lines");
    assert_eq!(
        ready.summary_in(Origin::Upload),
        "project 2 lines, upload 2 lines"
    );
    assert_eq!(
        DiffState::Failed("no connection".into()).summary(),
        "failed: no connection"
    );
}

#[test]
fn origin_names_both_comparison_sources() {
    let connected = State::Connected(Report {
        listed: None,
        cpu_project: None,
        program: None,
        module_state: None,
        counts: Default::default(),
        stale_offline_columns: Vec::new(),
        upload: None,
        upload_compared: None,
        blocks: Vec::new(),
    });
    assert_eq!(Origin::Cpu.title(), "Compare with CPU");
    assert_eq!(Origin::Step7.title(), "Compare STEP 7 and disk");
    assert_eq!(Origin::Step7.left(), "Disk");
    assert_eq!(Origin::Step7.right(), "STEP 7");
    assert_eq!(Origin::Step7.only_left(), "only disk");
    assert_eq!(Origin::Step7.only_right(), "only STEP 7");
    assert_eq!(Origin::Step7.state_label(&State::Loading), "comparing…");
    assert_eq!(Origin::Step7.state_label(&connected), "compared");
    assert_eq!(Origin::Cpu.state_label(&connected), "connected");
    assert_eq!(Origin::Cpu.status_label(Status::OnlyCpu), "only CPU");
    assert_eq!(
        Origin::Cpu.status_label(Status::OnlyOffline),
        "only offline"
    );
    assert_eq!(
        Origin::Step7.status_label(Status::OnlyCpu),
        "only in STEP 7"
    );
    assert_eq!(
        Origin::Step7.status_label(Status::OnlyOffline),
        "only on disk"
    );
    assert_eq!(Origin::Upload.title(), "Compare with upload");
    assert_eq!(Origin::Upload.left(), "Offline project");
    assert_eq!(Origin::Upload.right(), "Upload");
    assert_eq!(Origin::Upload.only_left(), "only offline");
    assert_eq!(Origin::Upload.only_right(), "only upload");
    assert_eq!(
        Origin::Upload.loading_list(),
        "Reading the upload's blocks…"
    );
    assert_eq!(Origin::Upload.state_label(&State::Loading), "comparing…");
    assert_eq!(Origin::Upload.state_label(&connected), "compared");
    assert_eq!(
        Origin::Upload.state_label(&State::Failed("x".into())),
        "error"
    );
    assert_eq!(
        Origin::Upload.status_label(Status::OnlyCpu),
        "only in upload"
    );
    assert_eq!(
        Origin::Upload.status_label(Status::OnlyOffline),
        "only offline (not loaded)"
    );
    assert_eq!(Origin::Upload.take_source(), "upload");
    assert_eq!(Origin::Cpu.take_source(), "CPU");
    assert!(Origin::Upload.is_upload() && !Origin::Cpu.is_upload());
}

#[test]
fn reconcile_fields_have_keys_and_words_per_origin() {
    assert_eq!(Field::from_reconcile("MC5CODE"), Some(Field::Code));
    assert_eq!(Field::from_reconcile("SSBPART"), Some(Field::Interface));
    assert_eq!(Field::from_reconcile("LOCDATALEN"), Some(Field::LocalData));
    assert_eq!(Field::from_reconcile("SUBBLOCK"), Some(Field::Subblock));
    assert_eq!(Field::from_reconcile("LAYOUT"), Some(Field::Layout));
    assert_eq!(Field::from_reconcile("VALUES"), Some(Field::Values));
    assert_eq!(Field::from_reconcile("SOMETHING"), None);
    assert_eq!(
        [
            Field::Code,
            Field::Interface,
            Field::LocalData,
            Field::Values,
            Field::Subblock
        ]
        .map(|f| (f.key(), f.label())),
        [
            ("code", "code"),
            ("interface", "interface"),
            ("local_data", "local data"),
            ("values", "values"),
            ("subblock", "subblock"),
        ]
    );
    assert_eq!(Field::Layout.label(), "layout (upload)");
    assert_eq!(Field::Layout.label_in(Origin::Cpu), "layout (upload)");
    assert_eq!(Field::Layout.label_in(Origin::Upload), "layout");
}

#[test]
fn upload_blocks_keep_their_reconcile_notes_and_words() {
    let block = Block {
        block: "FB7".into(),
        verdict: Verdict::Differs,
        fields: vec![Field::Code, Field::Layout],
        cpu: Some(Cpu::default()),
        offline: Some(Offline::default()),
        step7: String::new(),
        notes: vec!["info differs".into()],
        restore: RestoreHints::default(),
        source: SourceInfo::default(),
        positional: Some(PositionalMark {
            members: 4,
            backup: None,
            comments: 0,
            titles: 0,
            code: false,
        }),
    };
    assert_eq!(
        block.status_label_when_in(Origin::Upload, false),
        "differs (code, layout)"
    );
    assert_eq!(
        block.difference_text_when_in(Origin::Upload, false),
        "code, layout"
    );
    assert_eq!(
        block.status_label_when_in(Origin::Cpu, false),
        "differs (code, layout)"
    );
    let only = Block {
        block: "FC9".into(),
        verdict: Verdict::OnlyCpu,
        fields: vec![],
        cpu: Some(Cpu::default()),
        offline: None,
        step7: String::new(),
        notes: vec![],
        restore: RestoreHints::default(),
        source: SourceInfo::default(),
        positional: None,
    };
    assert_eq!(
        only.status_label_when_in(Origin::Upload, false),
        "only in upload"
    );
    assert_eq!(
        only.difference_text_when_in(Origin::Upload, false),
        "only in upload"
    );
    assert_eq!(only.status_label(), "only in CPU");
    assert_eq!(
        PositionalMark {
            members: 4,
            backup: None,
            comments: 0,
            titles: 0,
            code: false,
        }
        .line_in(Origin::Upload),
        "positional names: 4 members (STATn): the upload layout is not in the project"
    );
    assert_eq!(
        PositionalMark {
            members: 4,
            backup: None,
            comments: 0,
            titles: 0,
            code: false,
        }
        .line(),
        "positional names: 4 members (STATn): the CPU layout is not in the project"
    );
    assert_eq!(
        PositionalMark {
            members: 3,
            backup: None,
            comments: 2,
            titles: 1,
            code: true,
        }
        .line(),
        "positional names: 3 names, 2 comments, 1 titles are in the project backup; M brings them back"
    );
    assert_eq!(
        PositionalMark {
            members: 3,
            backup: None,
            comments: 2,
            titles: 1,
            code: true,
        }
        .line_in(Origin::Upload),
        "positional names: 3 names, 2 comments, 1 titles are in the project backup; M brings them back"
    );
    let code = PositionalMark {
        members: 3,
        backup: None,
        comments: 2,
        titles: 1,
        code: true,
    };
    assert_eq!(code.short_in(Origin::Cpu), "3 names, 2 comments, 1 titles");
    assert_eq!(
        code.short_in(Origin::Upload),
        "3 names, 2 comments, 1 titles"
    );
    assert_eq!(
        code.field_in(Origin::Cpu),
        (
            "3 names, 2 comments, 1 titles are in the project backup".to_owned(),
            "M brings them back".to_owned()
        )
    );
    assert_eq!(
        code.field_in(Origin::Upload),
        (
            "3 names, 2 comments, 1 titles are in the project backup".to_owned(),
            "M brings them back".to_owned()
        )
    );
    let db = PositionalMark {
        members: 4,
        backup: None,
        comments: 0,
        titles: 0,
        code: false,
    };
    assert_eq!(
        db.field_in(Origin::Upload),
        (
            "4 members (STATn)".to_owned(),
            "the upload layout is not in the project".to_owned()
        )
    );
}

#[test]
fn an_upload_folder_called_upload_is_not_said_twice() {
    assert_eq!(upload_label("upload"), "upload");
    assert_eq!(upload_label("Upload"), "upload");
    assert_eq!(upload_label(""), "upload");
    assert_eq!(upload_label("upl_PLC1"), "upload upl_PLC1");
}

#[test]
fn report_names_the_upload_and_counts_udts_apart() {
    let mut r = Report {
        listed: None,
        cpu_project: None,
        program: None,
        module_state: None,
        counts: Default::default(),
        stale_offline_columns: Vec::new(),
        upload: None,
        upload_compared: Some(Box::new(UploadCompared {
            name: "upl_PLC1".into(),
            path: r"C:\S7\upl_PLC1".into(),
            folder: "00000002".into(),
            project_path: r"C:\S7\plant".into(),
            project_program: "S7 Program".into(),
            project_parent: "CPU 1".into(),
            program: "S7 Program".into(),
            parent: "CPU 1".into(),
            oldest: None,
            newest: None,
            udt_only_offline: 3,
        })),
        blocks: Vec::new(),
    };
    assert_eq!(
        r.header_note(Origin::Upload).as_deref(),
        Some("upload upl_PLC1 · 3 UDTs only offline (not a difference)")
    );
    assert_eq!(r.header_note(Origin::Cpu), None);
    assert_eq!(r.right_label(Origin::Upload), "upload upl_PLC1");
    assert_eq!(r.right_label(Origin::Cpu), "CPU");
    r.upload_compared.as_mut().unwrap().udt_only_offline = 1;
    assert!(
        r.header_note(Origin::Upload)
            .unwrap()
            .contains("1 UDT only offline")
    );
    r.upload_compared.as_mut().unwrap().udt_only_offline = 0;
    assert_eq!(
        r.header_note(Origin::Upload).as_deref(),
        Some("upload upl_PLC1")
    );
    r.upload_compared = None;
    assert_eq!(r.header_note(Origin::Upload), None);
    assert_eq!(r.right_label(Origin::Upload), "Upload");
}

#[test]
fn compare_rows_become_countable_and_diffable_window_rows() {
    assert_eq!(
        compare_block("FC1", "agreed", "disk and STEP 7 alike").verdict,
        Verdict::Equal
    );
    let diff = compare_block("FC2", "disk", "changed on disk");
    assert_eq!(diff.verdict, Verdict::Differs);
    assert_eq!(diff.step7, "disk: changed on disk");
    let only_step7 = compare_block("FC3", "step7", "deleted on disk");
    assert_eq!(only_step7.verdict, Verdict::OnlyCpu);
    assert!(only_step7.cpu.is_some() && only_step7.offline.is_none());
    let only_disk = compare_block("FC4", "disk", "new on disk");
    assert_eq!(only_disk.verdict, Verdict::OnlyOffline);
    assert!(only_disk.offline.is_some() && only_disk.cpu.is_none());
    // a block without text in STEP 7 is its own neutral group, not `differs`
    let no_text = compare_block(
        "OB10",
        "no-text",
        "SCL block has no source in STEP 7: open the project in sclbench (row 9)",
    );
    assert_eq!(no_text.verdict, Verdict::NoText);
    assert_eq!(no_text.status(), Status::NoText);
    assert_eq!(no_text.status_label(), "no source in STEP 7");
    assert!(no_text.is_difference());
    assert_eq!(no_text.difference_sides_when(true), None);
}

#[test]
fn a_show_difference_while_busy_waits_and_the_newest_replaces_the_waiting_one() {
    let mut pending = None;
    assert_eq!(super::admit_diff(true, &mut pending, "FB1"), None);
    assert_eq!(pending, Some("FB1"));
    assert_eq!(super::admit_diff(true, &mut pending, "FC2"), None);
    assert_eq!(
        pending,
        Some("FC2"),
        "the newest ask replaces the older one"
    );
    assert_eq!(super::take_pending_diff(true, &mut pending), None);
    assert_eq!(pending, Some("FC2"));
    assert_eq!(super::take_pending_diff(false, &mut pending), Some("FC2"));
    assert_eq!(pending, None);
    assert_eq!(super::admit_diff(false, &mut pending, "DB3"), Some("DB3"));
}

#[test]
fn source_only_update_is_offered_only_for_an_equal_stale_block_that_can_work() {
    let block = Block {
        block: "FB201".into(),
        verdict: Verdict::Equal,
        fields: Vec::new(),
        cpu: Some(Cpu::default()),
        offline: Some(Offline::default()),
        step7: String::new(),
        notes: Vec::new(),
        restore: RestoreHints {
            in_project: true,
            ..RestoreHints::default()
        },
        source: SourceInfo {
            state: SourceState::Stale,
            file: Some("batch005.scl".into()),
            kind: Some("SCL".into()),
            detail: "source newer".into(),
        },
        positional: None,
    };
    assert!(block.can_update_source_only(Origin::Cpu));
    assert!(block.can_update_source_only(Origin::Upload));
    assert!(!block.can_update_source_only(Origin::Step7));

    let mut differing = block.clone();
    differing.verdict = Verdict::Differs;
    assert!(!differing.can_update_source_only(Origin::Cpu));

    let mut matched = block.clone();
    matched.source.state = SourceState::Match;
    assert!(!matched.can_update_source_only(Origin::Cpu));

    let mut ob_scl = block.clone();
    ob_scl.block = "OB80".into();
    assert!(!ob_scl.can_update_source_only(Origin::Cpu));
    ob_scl.source.kind = Some("AWL".into());
    assert!(ob_scl.can_update_source_only(Origin::Cpu));

    let mut sfb = block.clone();
    sfb.block = "SFB4".into();
    assert!(!sfb.can_update_source_only(Origin::Cpu));
    assert!(is_siemens_block("SFC20"));

    let mut khp = block.clone();
    khp.source.state = SourceState::Unchecked;
    assert!(!khp.can_update_source_only(Origin::Cpu));
    let mut no_file = block;
    no_file.source.file = None;
    assert!(!no_file.can_update_source_only(Origin::Cpu));
}
