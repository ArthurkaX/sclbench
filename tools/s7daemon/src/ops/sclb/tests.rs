use super::*;

fn symbols() -> BTreeMap<String, String> {
    [("pump", "FB110"), ("speed", "FC7"), ("main", "OB1")]
        .into_iter()
        .map(|(s, b)| (s.to_string(), b.to_string()))
        .collect()
}

/// Which blocks a file of the view is the source of, and the text each is asked about.
#[test]
fn a_source_maps_to_its_blocks() {
    const TWO: &str = "{Scl_CreateDebugInfo:='n'}\nFUNCTION_BLOCK \"Pump\"\nBEGIN\nEND_FUNCTION_BLOCK\n\n// the speed\n{Scl_OptimizeObjectCode:='y'}\nFUNCTION FC 7 : VOID\nBEGIN\nEND_FUNCTION\n";
    // key, text, the blocks
    let table: &[(&str, &str, &[&str])] = &[
        // a file of Blocks/: its block, whatever it holds
        (
            "S7_Program/FB110",
            "FUNCTION_BLOCK FB 110\nEND_FUNCTION_BLOCK\n",
            &["FB110"],
        ),
        (
            "S7_Program/DB5",
            "DATA_BLOCK DB 5\nEND_DATA_BLOCK\n",
            &["DB5"],
        ),
        ("S7_Program/UDT3", "TYPE UDT 3\nEND_TYPE\n", &["UDT3"]),
        // OBs and SFBs: no edits in a .sclb
        (
            "S7_Program/OB1",
            "ORGANIZATION_BLOCK OB 1\nEND_ORGANIZATION_BLOCK\n",
            &[],
        ),
        ("S7_Program/Symbols", "x", &[]),
        // a source of one block, by number or by symbol
        (
            "S7_Program/Sources/fb110",
            "FUNCTION_BLOCK FB110\nEND_FUNCTION_BLOCK\n",
            &["FB110"],
        ),
        (
            "S7_Program/Sources/pump",
            "FUNCTION_BLOCK \"Pump\"\nEND_FUNCTION_BLOCK\n",
            &["FB110"],
        ),
        // a symbol the table lacks: no block to name
        (
            "S7_Program/Sources/x",
            "FUNCTION_BLOCK \"Valve\"\nEND_FUNCTION_BLOCK\n",
            &[],
        ),
        // one block unfinished: sclbench's check says why
        (
            "S7_Program/Sources/y",
            "FUNCTION FC 7 : VOID\nBEGIN\n",
            &["FC7"],
        ),
        ("S7_Program/Sources/plant", TWO, &["FB110", "FC7"]),
        (
            "S7_Program/Sources/main",
            "ORGANIZATION_BLOCK \"Main\"\nEND_ORGANIZATION_BLOCK\nFUNCTION FC 7 : VOID\nEND_FUNCTION\n",
            &["FC7"],
        ),
    ];
    for (k, text, blocks) in table {
        let got: Vec<String> = parts(k, text, &symbols())
            .into_iter()
            .map(|p| p.block)
            .collect();
        assert_eq!(got, *blocks, "{k}");
    }
    // a block's part: from the end of the one before it, its option line and comment with it
    let two = parts("S7_Program/Sources/plant", TWO, &symbols());
    assert!(
        two[0]
            .text
            .starts_with("{Scl_CreateDebugInfo:='n'}\nFUNCTION_BLOCK \"Pump\"")
    );
    assert!(two[0].text.trim_end().ends_with("END_FUNCTION_BLOCK"));
    assert!(!two[0].text.contains("FC 7"));
    assert!(
        two[1]
            .text
            .trim_start()
            .starts_with("// the speed\n{Scl_OptimizeObjectCode:='y'}\nFUNCTION FC 7")
    );
    assert!(two[1].text.trim_end().ends_with("END_FUNCTION"));
    // the whole text of a one-block source
    let one = parts(
        "S7_Program/Sources/pump",
        "// c\nFUNCTION_BLOCK \"Pump\"\nEND_FUNCTION_BLOCK\n",
        &symbols(),
    );
    assert_eq!(
        one[0].text,
        "// c\nFUNCTION_BLOCK \"Pump\"\nEND_FUNCTION_BLOCK\n"
    );
}

#[test]
fn the_header_and_row_1() {
    let mut l = Linked {
        sclb: "plant.sclb".into(),
        edits: 3,
        built: Some("14:02".into()),
        pending: 0,
        blocks: vec!["FB110".into()],
    };
    assert_eq!(l.line(), "sclbench: plant.sclb · edits 3 · built 14:02");
    assert_eq!(l.kept_hint().as_deref(), Some("FB110 kept as its edit"));
    l.blocks = vec!["FB110".into(), "FC7".into()];
    assert_eq!(
        l.kept_hint().as_deref(),
        Some("FB110, FC7 kept as their edits")
    );
    l.blocks = ["FB1", "FB2", "FB3", "FB4"].map(String::from).to_vec();
    assert_eq!(
        l.kept_hint().as_deref(),
        Some("FB1, FB2 +2 kept as their edits")
    );
    l.blocks.clear();
    assert_eq!(l.kept_hint(), None);
    l.pending = 1;
    assert_eq!(l.line(), "sclbench: 1 edit not recorded");
    let fresh = Linked {
        sclb: "plant.sclb".into(),
        ..Linked::default()
    };
    assert_eq!(fresh.line(), "sclbench: plant.sclb");
}

#[test]
fn the_build_given_only_when_it_is_of_this_sclb() {
    let dir = std::env::temp_dir().join(format!("s7daemon-sclb-build-{}", crate::util::unique()));
    let build = dir.join("b");
    std::fs::create_dir_all(build.join(".sclbench")).unwrap();
    let sclb = dir.join("plant.sclb");
    std::fs::write(&sclb, "x").unwrap();
    let record = |project: &Path, proposed: bool| {
        let text = format!(
            "# Written by sclbench build\nproject = {:?}\nnames = \"n\"\nproposed = {proposed}\n\n[files]\n\"a\" = \"h\"\n",
            project.display().to_string()
        );
        std::fs::write(build.join(".sclbench/build.toml"), text).unwrap();
    };
    assert_eq!(built_from(&build, &sclb), None, "no record");
    record(&sclb, false);
    assert_eq!(built_from(&build, &sclb), Some(false));
    record(&sclb, true);
    assert_eq!(built_from(&build, &sclb), Some(true));
    record(&dir.join("other.sclb"), false);
    assert_eq!(built_from(&build, &sclb), None, "a build of another .sclb");
    // Windows paths as `build` writes them: `{:?}` doubles the backslashes
    assert_eq!(unquote(r#""D:\\S7\\plant.sclb""#), r"D:\S7\plant.sclb");
    assert_eq!(unquote(r#""a \"b\"""#), r#"a "b""#);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_store_sclbench_could_not_open_is_asked_again_later() {
    for line in [
        "error: D:\\p.sclb: database is locked",
        "error: unable to open database file",
        "error: x: The process cannot access the file (os error 32)",
    ] {
        assert!(unreachable_store(line), "{line}");
    }
    for line in [
        "error: f.scl: the source is of FB9, not of FB10; nothing kept",
        "error: FB10 has edits in several block folders (1, 2): give --folder",
    ] {
        assert!(!unreachable_store(line), "{line}");
    }
}

#[test]
fn the_queue_reads_back_what_it_wrote() {
    let q = Queued {
        at: "20261211-100000".into(),
        sclb: r"D:\S7\plant.sclb".into(),
        key: "S7_Program/Sources/plant".into(),
        block: "FB110".into(),
        file: "x-FB110.scl".into(),
        note: "s7daemon 1: abc\tdef".into(),
    };
    let back = Queued::parse(&q.line()).unwrap();
    assert_eq!(back.note, "s7daemon 1: abc def", "no tab inside a field");
    assert_eq!(
        (back.sclb, back.block, back.file),
        (q.sclb, q.block, q.file)
    );
    assert_eq!(Queued::parse("a\tb"), None);
}

/// A source of many blocks, one changed since the last sync: that block alone is an edit.
#[test]
fn only_the_blocks_changed_in_a_source_are_edits() {
    const BASE: &str = "FUNCTION_BLOCK FB 116\nBEGIN\nx := 1;\nEND_FUNCTION_BLOCK\n\nFUNCTION FC 7 : VOID\nBEGIN\nEND_FUNCTION\n";
    let k = "S7_Program/Sources/batch";
    let now = BASE.replace("x := 1;", "x := 2;");
    let changed = changed_parts(k, &now, Some(BASE), &symbols());
    assert_eq!(changed.len(), 1);
    assert_eq!(changed[0].block, "FB116");
    // trailing blanks a part keeps or loses at its ends are no change
    let moved = BASE.replace("END_FUNCTION_BLOCK\n\n", "END_FUNCTION_BLOCK\n\n\n");
    assert!(changed_parts(k, &moved, Some(BASE), &symbols()).is_empty());
    // no last sync: every block
    assert_eq!(changed_parts(k, &now, None, &symbols()).len(), 2);
}
