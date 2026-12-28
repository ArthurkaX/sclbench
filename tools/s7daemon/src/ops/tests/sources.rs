use super::*;

#[test]
fn scl_sources_sync_and_verify() {
    let (_t, sync, project) = setup("scl");
    let mut s7 = Fake::new(&[("DB1", "DATA_BLOCK DB 1\nEND_DATA_BLOCK\n")]);
    s7.use_snapshot = true;
    s7.symbols.insert("FB10".into(), "Drive".into());
    s7.scl_blocks.insert("OB1".into());
    s7.scl_blocks.insert("FB10".into());
    s7.block_seq.insert("OB1".into(), 1);
    s7.block_seq.insert("FB10".into(), 1);
    s7.sources.insert(
            "plant".into(),
            FakeSource {
                kind: SourceKind::Scl,
                text: "FUNCTION_BLOCK \"Drive\"\nEND_FUNCTION_BLOCK\nORGANIZATION_BLOCK OB1\nEND_ORGANIZATION_BLOCK\n".into(),
                stamp_ver: 1,
                timestamp_ms: None,
            },
        );
    let mut skip = Always(Resolution::Skip);

    // Initial export: DB1 + Sources/plant.scl written; OB1 & FB10 shown as from-source (not error!)
    // AND Sources/plant comes from s7p directly (only DB1 goes through GenerateSource!)
    let r = export(&sync, &project, &mut s7, &mut skip, None).unwrap();
    assert!(r.ok, "{r:?}");
    assert_eq!(
        outcomes(&r),
        vec![
            o("OB1", "from-source"),
            o("FB10", "from-source"),
            o("DB1", "written"),
            o("Sources/plant", "written"),
        ]
    );
    assert_eq!(s7.generated_requests, vec![vec!["DB1".to_string()]]);
    assert!(r.items[0].note.contains("from source plant.scl"));
    assert!(r.items[1].note.contains("from source plant.scl"));
    assert!(
        sync.root
            .join("view/S7_Program/Sources/plant.scl")
            .is_file()
    );

    // Fast compare on unchanged project: ZERO generate calls!
    let calls_before = s7.generate_calls;
    let cmp = compare(&sync, &project, &mut s7).unwrap();
    assert!(cmp.ok);
    assert!(cmp.items.is_empty(), "{:?}", cmp.items);
    assert_eq!(
        s7.generate_calls, calls_before,
        "unchanged compare must not invoke helper"
    );

    // Edit source on disk -> status sees it -> import compiles & verifies defined blocks changed
    let src_path = "view/S7_Program/Sources/plant.scl";
    edit(
        &sync,
        src_path,
        "FUNCTION_BLOCK \"Drive\"\n// v2\nEND_FUNCTION_BLOCK\nORGANIZATION_BLOCK OB1\nEND_ORGANIZATION_BLOCK\n",
    );
    assert_eq!(
        outcomes(&status(&sync, &project).unwrap()),
        vec![o("Sources/plant", "changed")]
    );
    let r = import(&sync, &project, &mut s7, &NoGuard, &mut skip, false).unwrap();
    assert!(r.ok);
    assert_eq!(outcomes(&r), vec![o("Sources/plant", "verified")]);
    assert_eq!(s7.block_seq["FB10"], 2);
    // only the changed block compiled (ops/tests/partial.rs), not the whole source
    assert_eq!(s7.block_seq["OB1"], 1);

    // Unchanged compare after import: STILL zero generate calls!
    let calls_before = s7.generate_calls;
    let cmp = compare(&sync, &project, &mut s7).unwrap();
    assert!(cmp.items.is_empty());
    assert_eq!(s7.generate_calls, calls_before);

    // Guard refuses when source or a block it defines is open in an editor -> ok must be false!
    edit(
        &sync,
        src_path,
        "FUNCTION_BLOCK \"Drive\"\n// v3\nEND_FUNCTION_BLOCK\nORGANIZATION_BLOCK OB1\nEND_ORGANIZATION_BLOCK\n",
    );
    struct SrcGuard;
    impl Guard for SrcGuard {
        fn check(&self, _: &str) -> Result<(), String> {
            Ok(())
        }
        fn check_source(&self, name: &str, defined: &[String]) -> Result<(), String> {
            if name == "plant" || defined.iter().any(|b| b == "OB1") {
                Err("source plant is open in s7sclapx".into())
            } else {
                Ok(())
            }
        }
    }
    let r = import(&sync, &project, &mut s7, &SrcGuard, &mut skip, false).unwrap();
    assert!(!r.ok);
    assert_eq!(outcomes(&r), vec![o("Sources/plant", "refused")]);

    // Non-cp1252 character in source is refused before STEP 7 -> ok must be false!
    edit(
        &sync,
        src_path,
        "FUNCTION_BLOCK \"Drive\"\n// \u{416}\nEND_FUNCTION_BLOCK\n",
    );
    let r = import(&sync, &project, &mut s7, &NoGuard, &mut skip, false).unwrap();
    assert!(!r.ok);
    assert_eq!(outcomes(&r), vec![o("Sources/plant", "refused")]);
    assert!(r.items[0].note.contains("cp1252"));

    // Compile() lies (source saved, defined blocks' timestamps did NOT change) -> not-written,
    // STEP 7 gets previous valid text restored, disk keeps broken edit!
    s7.compile_lies = true;
    s7.compile_output =
        Some("E: L 00002 C 00003: syntax error\nResult: 1 Error(s), 0 Warning(s)\n".into());
    edit(
        &sync,
        src_path,
        "FUNCTION_BLOCK \"Drive\"\n// broken\nEND_FUNCTION_BLOCK\nORGANIZATION_BLOCK OB1\nEND_ORGANIZATION_BLOCK\n",
    );
    let r = import(&sync, &project, &mut s7, &NoGuard, &mut skip, false).unwrap();
    assert!(!r.ok);
    assert_eq!(outcomes(&r), vec![o("Sources/plant", "not-written")]);
    // only the changed block was compiled and checked (ops/tests/partial.rs)
    assert!(r.items[0].note.contains("FB10") && !r.items[0].note.contains("OB1"));
    assert!(r.items[0].note.contains("previous source restored"));
    assert_eq!(
        r.items[0].errors,
        vec![CompileError {
            line: Some(2),
            column: Some(3),
            message: "syntax error".into(),
            block: None
        }]
    );
    assert!(
        s7.sources["plant"].text.contains("// v2"),
        "STEP 7 must have previous source back"
    );
    assert!(
        disk(&sync, src_path).contains("// broken"),
        "disk must keep user edit"
    );
    assert_eq!(
        outcomes(&status(&sync, &project).unwrap()),
        vec![o("Sources/plant", "changed")]
    );

    // Fix on disk -> no conflict because STEP 7 was restored to base! `Skip` still imports cleanly.
    s7.compile_lies = false;
    s7.compile_output = None;
    edit(
        &sync,
        src_path,
        "FUNCTION_BLOCK \"Drive\"\n// fixed\nEND_FUNCTION_BLOCK\nORGANIZATION_BLOCK OB1\nEND_ORGANIZATION_BLOCK\n",
    );
    let r = import(&sync, &project, &mut s7, &NoGuard, &mut skip, false).unwrap();
    assert!(r.ok);
    assert_eq!(outcomes(&r), vec![o("Sources/plant", "verified")]);

    // Export of a selected source only (changed on disk -> kept)
    edit(
        &sync,
        src_path,
        "FUNCTION_BLOCK \"Drive\"\n// local\nEND_FUNCTION_BLOCK\nORGANIZATION_BLOCK OB1\nEND_ORGANIZATION_BLOCK\n",
    );
    let only = [Wanted::source(program(), "plant")];
    let r = export(&sync, &project, &mut s7, &mut skip, Some(&only)).unwrap();
    assert_eq!(outcomes(&r), vec![o("Sources/plant", "kept")]);
}
#[test]
fn normalized_new_deleted_renamed_and_codepage() {
    let (_t, sync, project) = setup("misc");
    let mut s7 = Fake::new(&[("FC1", "A\n"), ("FC2", "B\n")]);
    export(
        &sync,
        &project,
        &mut s7,
        &mut Always(Resolution::Skip),
        None,
    )
    .unwrap();
    let fc1 = "view/S7_Program/Blocks/fc1.awl";

    s7.reformat = true;
    edit(&sync, fc1, "A  x\n");
    let r = import(
        &sync,
        &project,
        &mut s7,
        &NoGuard,
        &mut Always(Resolution::Skip),
        false,
    )
    .unwrap();
    assert_eq!(outcomes(&r), vec![o("FC1", "normalized")]);
    assert_eq!(disk(&sync, fc1), "A x\r\n");
    s7.reformat = false;

    edit(&sync, "view/S7_Program/Blocks/fc9_New.awl", "N\n");
    std::fs::remove_file(sync.root.join(FC2)).unwrap();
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
        vec![o("FC2", "skipped"), o("FC9", "verified")]
    );
    assert_eq!(s7.blocks["FC9"], "N\n");

    edit(&sync, fc1, "\u{416}\n");
    let r = import(
        &sync,
        &project,
        &mut s7,
        &NoGuard,
        &mut Always(Resolution::Skip),
        false,
    )
    .unwrap();
    assert_eq!(outcomes(&r), vec![o("FC1", "refused"), o("FC2", "skipped")]);
    assert!(!r.ok);
    edit(&sync, fc1, "A x\n");

    s7.symbols.insert("FC9".into(), "Neu".into());
    s7.blocks.remove("FC1");
    let r = export(
        &sync,
        &project,
        &mut s7,
        &mut Always(Resolution::Skip),
        None,
    )
    .unwrap();
    assert_eq!(
        outcomes(&r),
        vec![o("FC1", "removed"), o("FC2", "kept"), o("FC9", "renamed")]
    );
    assert!(!sync.root.join(fc1).exists());
    assert!(
        sync.root
            .join("view/S7_Program/Blocks/fc9_Neu.awl")
            .exists()
    );
    assert!(
        !sync
            .root
            .join("view/S7_Program/Blocks/fc9_New.awl")
            .exists()
    );

    s7.fail_gen.push("FC9".into());
    let r = export(
        &sync,
        &project,
        &mut s7,
        &mut Always(Resolution::Skip),
        None,
    )
    .unwrap();
    assert_eq!(outcomes(&r), vec![o("FC2", "kept"), o("FC9", "error")]);
    assert!(
        sync.root
            .join("view/S7_Program/Blocks/fc9_Neu.awl")
            .exists()
    );
    assert!(!r.ok);
}

#[test]
fn scl_efail_respects_base_in_export_and_compare() {
    let (_t, sync, project) = setup("scl-efail-base");
    let mut s7 = Fake::new(&[("FB1", "FUNCTION_BLOCK FB 1\nBEGIN\nEND_FUNCTION_BLOCK\n")]);
    s7.use_snapshot = true;
    // (1) Normal export writes view file and base.
    let r = export(
        &sync,
        &project,
        &mut s7,
        &mut Always(Resolution::Skip),
        None,
    )
    .unwrap();
    assert!(r.ok, "{}", r.summary);
    let view = sync.root.join("view/S7_Program/Blocks/fb1.awl");
    assert!(view.exists());
    let view_before = std::fs::read_to_string(&view).unwrap();
    let base_before = sync.read_base().unwrap();
    assert!(base_before.contains_key("S7_Program/FB1"));

    // (2) Now FB1 is SCL and STEP 7 gives E_FAIL: base exists -> error, ok:false, files kept.
    s7.scl_blocks.insert("FB1".into());
    s7.block_seq.insert("FB1".into(), 2);
    let r = export(
        &sync,
        &project,
        &mut s7,
        &mut Always(Resolution::Skip),
        None,
    )
    .unwrap();
    assert!(!r.ok, "{}", r.summary);
    assert_eq!(outcomes(&r), vec![o("FB1", "error")]);
    assert_eq!(std::fs::read_to_string(&view).unwrap(), view_before);
    assert_eq!(
        sync.read_base().unwrap().get("S7_Program/FB1"),
        base_before.get("S7_Program/FB1")
    );
    let cmp = compare(&sync, &project, &mut s7).unwrap();
    assert!(!cmp.ok, "{}", cmp.summary);
    assert_eq!(outcomes(&cmp), vec![o("FB1", "error")]);

    // (3) Fresh sync folder with no base: SCL + E_FAIL -> no-text, ok:true, summary line, no file.
    let (_t2, fresh, project2) = setup("scl-efail-fresh");
    let mut s7_fresh = Fake::new(&[]);
    s7_fresh.use_snapshot = true;
    s7_fresh.scl_blocks.insert("FB1".into());
    let r = export(
        &fresh,
        &project2,
        &mut s7_fresh,
        &mut Always(Resolution::Skip),
        None,
    )
    .unwrap();
    assert!(r.ok, "{}", r.summary);
    assert_eq!(outcomes(&r), vec![o("FB1", "no-text")]);
    assert!(
        r.summary.contains(
            "1 SCL block has no source in the project: FB1 (sclbench can reconstruct them)"
        ),
        "{}",
        r.summary
    );
    assert!(!fresh.root.join("view/S7_Program/Blocks/fb1.awl").exists());
}
#[test]
fn uncompiled_source_and_error_json() {
    let (_t, sync, project) = setup("uncomp");
    let mut s7 = Fake::new(&[]);
    s7.use_snapshot = true;
    s7.scl_blocks.insert("OB1".into());
    s7.block_seq.insert("OB1".into(), 1);
    s7.block_ts.insert("OB1".into(), 100);
    s7.sources.insert(
        "90_02_ob1".into(),
        FakeSource {
            kind: SourceKind::Scl,
            text: "ORGANIZATION_BLOCK OB1\nEND_ORGANIZATION_BLOCK\n".into(),
            stamp_ver: 1,
            timestamp_ms: Some(100),
        },
    );
    let mut skip = Always(Resolution::Skip);

    let r = export(&sync, &project, &mut s7, &mut skip, None).unwrap();
    assert!(r.ok);
    assert_eq!(
        s7.generate_calls, 0,
        "all sources from s7p, no un-sourced blocks"
    );
    assert!(
        compare(&sync, &project, &mut s7)
            .unwrap()
            .problems
            .is_empty()
    );

    // Simulate source saved in s7sclapx without compile -> source timestamp newer than OB1
    s7.sources.get_mut("90_02_ob1").unwrap().timestamp_ms = Some(500);
    let cmp = compare(&sync, &project, &mut s7).unwrap();
    assert!(
        cmp.problems.iter().any(
            |p| p.contains("source newer than its blocks (not compiled)") && p.contains("OB1")
        ),
        "{:?}",
        cmp.problems
    );

    // Also test compile errors serialized into Report::json and Report::text
    s7.compile_lies = true;
    s7.compile_output = Some("E: L 00003 C 00007: unknown identifier\nResult: 1 Error(s)\n".into());
    edit(
        &sync,
        "view/S7_Program/Sources/90_02_ob1.scl",
        "ORGANIZATION_BLOCK OB1\nfoo;\nEND_ORGANIZATION_BLOCK\n",
    );
    let r = import(&sync, &project, &mut s7, &NoGuard, &mut skip, false).unwrap();
    assert!(!r.ok);
    let j = r.json();
    assert!(j.contains("\"ok\":false"), "{j}");
    assert!(
        j.contains("\"errors\":[{\"line\":3,\"column\":7,\"message\":\"unknown identifier\"}]"),
        "{j}"
    );
    assert!(r.text().contains("L3:C7: unknown identifier"));
}
#[test]
fn agreed_uncompiled_source_compiles_and_never_reports_agreed() {
    let (_t, sync, project) = setup("agreed_uncomp");
    let mut s7 = Fake::new(&[]);
    s7.use_snapshot = true;
    s7.scl_blocks.insert("OB1".into());
    s7.block_seq.insert("OB1".into(), 1);
    s7.block_ts.insert("OB1".into(), 100);
    s7.sources.insert(
        "90_02_ob1".into(),
        FakeSource {
            kind: SourceKind::Scl,
            text: "ORGANIZATION_BLOCK OB1\nEND_ORGANIZATION_BLOCK\n".into(),
            stamp_ver: 1,
            timestamp_ms: Some(100),
        },
    );
    let mut skip = Always(Resolution::Skip);
    export(&sync, &project, &mut s7, &mut skip, None).unwrap();

    // Both disk and STEP 7 have v2 (e.g. saved with Ctrl+S in STEP 7 without compiling),
    // so text(disk) == text(step7) != text(base), and RES03 timestamp > OB1 timestamp.
    let v2 = "ORGANIZATION_BLOCK OB1\n// saved without compile\nEND_ORGANIZATION_BLOCK\n";
    edit(&sync, "view/S7_Program/Sources/90_02_ob1.scl", v2);
    s7.sources.insert(
        "90_02_ob1".into(),
        FakeSource {
            kind: SourceKind::Scl,
            text: v2.into(),
            stamp_ver: 2,
            timestamp_ms: Some(500),
        },
    );

    // If compile fails/lies, import must NEVER report agreed/ok while not compiled.
    s7.compile_lies = true;
    s7.compile_output = Some("E: L 00002 C 00001: compile error\nResult: 1 Error(s)\n".into());
    let r = import(&sync, &project, &mut s7, &NoGuard, &mut skip, false).unwrap();
    assert!(!r.ok);
    assert_eq!(outcomes(&r), vec![o("Sources/90_02_ob1", "not-written")]);
    assert_eq!(s7.block_seq["OB1"], 1);

    // When compile succeeds, import compiles the disk text into the blocks and verifies.
    s7.compile_lies = false;
    s7.compile_output = None;
    let r = import(&sync, &project, &mut s7, &NoGuard, &mut skip, false).unwrap();
    assert!(r.ok, "{r:?}");
    assert_eq!(outcomes(&r), vec![o("Sources/90_02_ob1", "verified")]);
    assert_eq!(s7.block_seq["OB1"], 2);
}
#[test]
fn status_detects_uncompiled_source_from_s7p_dir() {
    let (_t, sync, _) = setup("s7p_status");
    let proj_dir = sync.root.parent().unwrap().join("real_proj");
    let dbf = |fields: &[(&str, char, usize)], rows: &[&[&[u8]]]| -> Vec<u8> {
        let record_len = 1 + fields.iter().map(|(_, _, len)| *len).sum::<usize>();
        let header_len = 32 + 32 * fields.len() + 1;
        let mut b = vec![0; 32];
        b[0] = 3;
        b[4..8].copy_from_slice(&(rows.len() as u32).to_le_bytes());
        b[8..10].copy_from_slice(&(header_len as u16).to_le_bytes());
        b[10..12].copy_from_slice(&(record_len as u16).to_le_bytes());
        for (name, kind, len) in fields {
            let mut f = [0u8; 32];
            f[..name.len()].copy_from_slice(name.as_bytes());
            f[11] = *kind as u8;
            f[16] = *len as u8;
            b.extend(f);
        }
        b.push(0x0d);
        for row in rows {
            b.push(b' ');
            for ((_, _, len), val) in fields.iter().zip(*row) {
                let mut cell = vec![b' '; *len];
                let n = val.len().min(*len);
                cell[..n].copy_from_slice(&val[..n]);
                b.extend(cell);
            }
        }
        b.push(0x1a);
        b
    };
    let ts_blk = [0u8, 0, 0x03, 0xe8, (15000u16 >> 8) as u8, 15000u16 as u8];
    let ft_new: u64 = ((139_887 + 15002) as u64 * 86_400_000u64) * 10_000u64;
    let lo = (ft_new as u32) as i32;
    let hi = ((ft_new >> 32) as u32) as i32;
    let write = |rel: &str, data: &[u8]| {
        let p = proj_dir.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, data).unwrap();
    };
    write("Plant.s7p", b"");
    write(
        "ombstx/offline/BSTCNTOF.DBF",
        &dbf(&[("ID", 'N', 11), ("NAME", 'C', 24)], &[&[b"1", b"Blocks"]]),
    );
    write(
        "hrs/S7RESOFF.DBF",
        &dbf(
            &[("ID", 'N', 11), ("NAME", 'C', 24)],
            &[&[b"1", b"S7 Program"]],
        ),
    );
    write(
        "ombstx/offline/00000001/BAUSTEIN.DBF",
        &dbf(
            &[("ID", 'N', 11), ("TYP", 'C', 5), ("NUMMER", 'C', 5)],
            &[&[b"1", b"00008", b"00001"]],
        ),
    );
    write(
        "ombstx/offline/00000001/SUBBLK.DBF",
        &dbf(
            &[
                ("OBJECTID", 'N', 11),
                ("BLKLANG", 'C', 5),
                ("SUBBLKTYP", 'C', 5),
                ("TIMESTAMP1", 'C', 6),
                ("TIMESTAMP2", 'C', 6),
                ("LOCDATALEN", 'N', 5),
            ],
            &[&[b"1", b"00004", b"00008", &ts_blk, &ts_blk, b"0"]],
        ),
    );
    write(
        "s7asrcom/00000001/S7CONTAI.DBF",
        &dbf(
            &[
                ("ID", 'N', 11),
                ("TYPE", 'N', 11),
                ("NAME", 'C', 24),
                ("CRDATE1", 'N', 11),
                ("CRDATE2", 'N', 11),
                ("FILENAME", 'C', 12),
            ],
            &[&[
                b"1",
                b"1122310",
                b"90_02_ob1",
                lo.to_string().as_bytes(),
                hi.to_string().as_bytes(),
                b"00000001.SCL",
            ]],
        ),
    );
    write(
        "s7asrcom/00000001/00000001.SCL",
        b"ORGANIZATION_BLOCK OB1\nEND_ORGANIZATION_BLOCK\n",
    );

    let proj = ProjectRef::from_path(&proj_dir.display().to_string());
    let st = status(&sync, &proj).unwrap();
    assert!(
        st.problems.iter().any(
            |p| p.contains("source newer than its blocks (not compiled)") && p.contains("OB1")
        ),
        "{:?}",
        st.problems
    );
}
