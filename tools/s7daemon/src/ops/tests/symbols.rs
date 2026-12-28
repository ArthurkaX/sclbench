//! The symbol table both ways against the fake STEP 7: export, compare, import with the flag per
//! row, read back and compared; rows deleted from the file, conflicts, refusals, code page.

use super::*;
use crate::symbols::Row;

const SDF: &str = "view/S7_Program/Symbols/Symbols.sdf";

fn row(name: &str, address: &str, data_type: &str, comment: &str) -> Row {
    Row {
        name: name.into(),
        address: address.into(),
        data_type: data_type.into(),
        comment: comment.into(),
    }
}

/// A table of five rows: a block's symbol, bits, a word whose comment has quotes and a byte that
/// is a Cyrillic letter on a Russian PC (0xB8).
fn fake() -> Fake {
    let mut s7 = Fake::new(&[("FC1", "FUNCTION FC 1\nEND_FUNCTION\n")]);
    s7.use_snapshot = true;
    s7.table = vec![
        row("s3", "MW     10", "WORD", "says \"on\""),
        row("s1", "M       0.0", "BOOL", "c1 \u{b8}"),
        row("s2", "M       0.1", "BOOL", ""),
        row("s4", "M       0.3", "BOOL", ""),
        row("Helper", "FC      1", "FC      1", ""),
    ];
    s7
}

fn file_text(sync: &SyncDir) -> String {
    crate::blocks::decode_cp1252(&std::fs::read(sync.root.join(SDF)).unwrap())
}

/// The file with each row passed through `change` (`None` drops it) and `extra` rows added.
fn edit_rows(sync: &SyncDir, change: impl Fn(Row) -> Option<Row>, extra: &[Row]) {
    let mut rows: Vec<Row> = crate::symbols::parse(&file_text(sync))
        .unwrap()
        .into_iter()
        .filter_map(change)
        .collect();
    rows.extend(extra.iter().cloned());
    std::fs::write(
        sync.root.join(SDF),
        crate::symbols::import_bytes(&rows).unwrap(),
    )
    .unwrap();
}

struct SymbolEditor;
impl Guard for SymbolEditor {
    fn check(&self, _: &str) -> Result<(), String> {
        Ok(())
    }
    fn check_symbols(&self) -> Result<(), String> {
        Err("the Symbol Editor is open".into())
    }
}

#[test]
fn a_table_goes_to_disk_sorted_in_cp1252() {
    let (_t, sync, project) = setup("sym-export");
    let mut s7 = fake();
    let mut skip = Always(Resolution::Skip);
    let r = export(&sync, &project, &mut s7, &mut skip, None).unwrap();
    assert!(r.ok, "{r:?}");
    assert_eq!(
        outcomes(&r),
        vec![o("FC1", "written"), o("Symbols", "written")]
    );
    assert!(r.summary.contains("1 block(s), symbols"), "{}", r.summary);
    // read from the project's files: no COM export
    assert_eq!(s7.generated_requests, vec![vec!["FC1".to_string()]]);
    let bytes = std::fs::read(sync.root.join(SDF)).unwrap();
    assert!(
        bytes.windows(4).any(|w| w == b"c1 \xb8"),
        "cp1252 bytes kept"
    );
    assert!(bytes.ends_with(b"\"\r\n"));
    let names: Vec<String> = crate::symbols::parse(&file_text(&sync))
        .unwrap()
        .into_iter()
        .map(|r| r.name)
        .collect();
    assert_eq!(names, ["Helper", "s1", "s2", "s4", "s3"]);
    assert!(file_text(&sync).contains(&format!("\"says \"on\"{}\"", " ".repeat(71))));
    assert!(compare(&sync, &project, &mut s7).unwrap().items.is_empty());
    assert!(status(&sync, &project).unwrap().items.is_empty());

    // STEP 7's records reshuffled: no change; a comment changed there: written to disk
    s7.table.reverse();
    assert!(compare(&sync, &project, &mut s7).unwrap().items.is_empty());
    s7.table[0].comment = "new".into();
    assert_eq!(
        outcomes(&compare(&sync, &project, &mut s7).unwrap()),
        vec![o("Symbols", "step7")]
    );
    let r = export(&sync, &project, &mut s7, &mut skip, None).unwrap();
    assert_eq!(outcomes(&r), vec![o("Symbols", "written")]);
    assert!(file_text(&sync).contains("\"new"));

    // the table read through COM when the files do not give it: the same text
    s7.table_in_files = false;
    let r = compare(&sync, &project, &mut s7).unwrap();
    assert!(r.items.is_empty(), "{:?}", r.items);
    assert_eq!(
        s7.generated_requests.last().unwrap(),
        &vec!["Y:".to_string()]
    );
}

#[test]
fn a_row_step7_adds_while_generating_is_in_the_base() {
    let (_t, sync, project) = setup("sym-generate-adds");
    let mut s7 = fake();
    s7.generate_adds = Some(row("CTU", "SFB     0", "SFB     0", "Count Up"));
    let mut skip = Always(Resolution::Skip);
    let r = export(&sync, &project, &mut s7, &mut skip, None).unwrap();
    assert!(r.ok, "{r:?}");
    // the table read again after FC1's GenerateSource, which added CTU
    assert!(file_text(&sync).contains("\"CTU"), "{}", file_text(&sync));
    assert!(status(&sync, &project).unwrap().items.is_empty());
    assert!(compare(&sync, &project, &mut s7).unwrap().items.is_empty());
    // a row changed on disk then goes in: STEP 7's side is the base, no conflict
    edit_rows(
        &sync,
        |r| match r.name.as_str() {
            "s2" => Some(row("s2", &r.address, "BOOL", "changed")),
            _ => Some(r),
        },
        &[],
    );
    let r = import(&sync, &project, &mut s7, &NoGuard, &mut skip, false).unwrap();
    assert!(r.ok, "{r:?}");
    assert_eq!(outcomes(&r), vec![o("Symbols", "written")]);
}

#[test]
fn changed_and_new_rows_go_in_with_their_flag_and_are_verified() {
    let (_t, sync, project) = setup("sym-import");
    let mut s7 = fake();
    s7.sources.insert(
        "plant".into(),
        FakeSource {
            kind: SourceKind::Scl,
            text: "FUNCTION FC 7 : VOID\n  \"s2\" := s1;\nEND_FUNCTION\n".into(),
            stamp_ver: 1,
            timestamp_ms: None,
        },
    );
    let mut skip = Always(Resolution::Skip);
    export(&sync, &project, &mut s7, &mut skip, None).unwrap();
    edit_rows(
        &sync,
        |r| match r.name.as_str() {
            "s1" => Some(row("s1", "M 1.0", "BOOL", &r.comment)),
            "s2" => Some(row("s2new", &r.address, "BOOL", "")),
            "s3" => Some(row("s3", &r.address, "INT", "count")),
            _ => Some(r),
        },
        &[row("s5", "M 2.0", "BOOL", "new")],
    );
    assert_eq!(
        outcomes(&status(&sync, &project).unwrap()),
        vec![o("Symbols", "changed")]
    );
    assert_eq!(
        outcomes(&compare(&sync, &project, &mut s7).unwrap()),
        vec![o("Symbols", "disk")]
    );
    let r = import(&sync, &project, &mut s7, &NoGuard, &mut skip, false).unwrap();
    assert!(r.ok, "{r:?}");
    assert_eq!(outcomes(&r), vec![o("Symbols", "written")]);
    assert!(
        r.items[0].note.starts_with("verified"),
        "{}",
        r.items[0].note
    );
    // the rename by address first, the rest by name
    assert_eq!(s7.symbol_imports, vec![(2, 1), (1, 3)]);
    assert!(
        s7.table
            .iter()
            .any(|t| t.name == "s2new" && t.address_key() == "M0.1")
    );
    assert!(
        s7.table
            .iter()
            .any(|t| t.name == "s1" && t.address_key() == "M1.0")
    );
    assert_eq!(s7.table.len(), 6);
    // the renamed symbol's old name is still in a source: named, the source left alone
    assert!(
        r.problems.iter().any(|p| p.contains("s2 -> s2new: plant")),
        "{:?}",
        r.problems
    );
    // the file now has STEP 7's form (spelled `M       1.0`)
    assert!(file_text(&sync).contains("\"M       1.0 \""));
    assert!(compare(&sync, &project, &mut s7).unwrap().items.is_empty());
    assert!(status(&sync, &project).unwrap().items.is_empty());
}

#[test]
fn a_row_deleted_from_the_file_is_reported_not_removed() {
    let (_t, sync, project) = setup("sym-delete");
    let mut s7 = fake();
    let mut skip = Always(Resolution::Skip);
    export(&sync, &project, &mut s7, &mut skip, None).unwrap();
    // s4 deleted, s1's address spelled otherwise
    edit_rows(
        &sync,
        |r| match r.name.as_str() {
            "s4" => None,
            "s1" => Some(Row {
                address: "m 0.0".into(),
                ..r
            }),
            _ => Some(r),
        },
        &[],
    );
    let r = import(&sync, &project, &mut s7, &NoGuard, &mut skip, false).unwrap();
    assert!(!r.ok);
    assert_eq!(outcomes(&r), vec![o("Symbols", "not-removed")]);
    assert!(
        r.items[0].note.contains("s4 (M 0.3)"),
        "{}",
        r.items[0].note
    );
    assert!(s7.symbol_imports.is_empty(), "nothing to import");
    // still a difference: shown on each compare, reported on each import
    assert_eq!(
        outcomes(&compare(&sync, &project, &mut s7).unwrap()),
        vec![o("Symbols", "disk")]
    );
    let r = import(&sync, &project, &mut s7, &NoGuard, &mut skip, false).unwrap();
    assert_eq!(outcomes(&r), vec![o("Symbols", "not-removed")]);
    // the file took STEP 7's spelling: once s4 is deleted in the Symbol Editor, the two agree
    assert!(file_text(&sync).contains("\"M       0.0 \""));
    s7.table.retain(|t| t.name != "s4");
    assert_eq!(
        outcomes(&compare(&sync, &project, &mut s7).unwrap()),
        vec![o("Symbols", "agreed")]
    );
    let r = export(&sync, &project, &mut s7, &mut skip, None).unwrap();
    assert_eq!(outcomes(&r), vec![o("Symbols", "agreed")]);
    assert!(compare(&sync, &project, &mut s7).unwrap().items.is_empty());
    assert!(status(&sync, &project).unwrap().items.is_empty());
    s7.table.push(row("s4", "M       0.3", "BOOL", ""));
    export(&sync, &project, &mut s7, &mut skip, None).unwrap();
    // the file deleted: no table is emptied
    std::fs::remove_file(sync.root.join(SDF)).unwrap();
    let r = import(&sync, &project, &mut s7, &NoGuard, &mut skip, false).unwrap();
    assert_eq!(outcomes(&r), vec![o("Symbols", "skipped")]);
    assert_eq!(s7.table.len(), 5);
}

#[test]
fn conflicts_refusals_and_an_unreadable_table() {
    let (_t, sync, project) = setup("sym-conflict");
    let mut s7 = fake();
    let mut skip = Always(Resolution::Skip);
    export(&sync, &project, &mut s7, &mut skip, None).unwrap();

    // the Symbol Editor open: refused, nothing imported
    edit_rows(&sync, Some, &[row("s5", "M 2.0", "BOOL", "")]);
    let r = import(&sync, &project, &mut s7, &SymbolEditor, &mut skip, false).unwrap();
    assert_eq!(outcomes(&r), vec![o("Symbols", "refused")]);
    assert!(r.items[0].note.contains("Symbol Editor"));
    assert!(s7.symbol_imports.is_empty());

    // a line that is no SDF row: refused as a whole
    let path = sync.root.join(SDF);
    let good = std::fs::read(&path).unwrap();
    let mut bad = good.clone();
    bad.extend_from_slice(b"junk\r\n");
    std::fs::write(&path, &bad).unwrap();
    let r = import(&sync, &project, &mut s7, &NoGuard, &mut skip, false).unwrap();
    assert_eq!(outcomes(&r), vec![o("Symbols", "refused")]);
    assert!(
        r.items[0].note.contains("not an SDF row"),
        "{}",
        r.items[0].note
    );

    // both sides changed: the resolver decides
    std::fs::write(&path, &good).unwrap();
    s7.table[0].comment = "changed in STEP 7".into();
    let r = import(&sync, &project, &mut s7, &NoGuard, &mut skip, false).unwrap();
    assert_eq!(outcomes(&r), vec![o("Symbols", "conflict")]);
    let mut step7 = Always(Resolution::Step7);
    let r = import(&sync, &project, &mut s7, &NoGuard, &mut step7, false).unwrap();
    assert_eq!(outcomes(&r), vec![o("Symbols", "conflict-step7")]);
    assert!(file_text(&sync).contains("changed in STEP 7"));
    assert!(!file_text(&sync).contains("\"s5"));

    // a table neither the files nor COM give: an error, the disk file kept
    s7.table_in_files = false;
    s7.fail_gen.push("Y:".into());
    let r = export(&sync, &project, &mut s7, &mut skip, None).unwrap();
    assert!(!r.ok);
    assert_eq!(outcomes(&r), vec![o("Symbols", "error")]);
    assert!(r.items[0].note.contains("symbol table not read"));
    assert!(sync.root.join(SDF).is_file());
}

#[test]
fn only_the_selected_table() {
    let (_t, sync, project) = setup("sym-only");
    let mut s7 = fake();
    let mut skip = Always(Resolution::Skip);
    let only = [Wanted::symbols(program())];
    let r = export(&sync, &project, &mut s7, &mut skip, Some(&only)).unwrap();
    assert_eq!(outcomes(&r), vec![o("Symbols", "written")]);
    assert!(
        r.summary.starts_with("symbols from STEP 7"),
        "{}",
        r.summary
    );
    assert!(!sync.root.join("view/S7_Program/Blocks/fc1.awl").exists());
    // a selection of blocks leaves the table alone
    s7.table[0].comment = "x".into();
    let only = [Wanted::block(program(), "FC1")];
    let r = export(&sync, &project, &mut s7, &mut skip, Some(&only)).unwrap();
    assert_eq!(outcomes(&r), vec![o("FC1", "written")]);
}

#[test]
fn a_symbol_table_commit_keeps_its_cp1252_bytes_and_git_lf() {
    let (_t, sync, project) = setup("sym-commit");
    let mut s7 = fake();
    let mut skip = Always(Resolution::Skip);
    let only = [Wanted::symbols(program())];
    let r = export(&sync, &project, &mut s7, &mut skip, Some(&only)).unwrap();
    assert!(r.ok, "{r:?}");
    let path = sync.root.join(SDF);
    let disk = std::fs::read(&path).unwrap();
    assert!(disk.contains(&0xb8), "cp1252 byte on disk: {:?}", disk);
    assert!(disk.windows(2).any(|w| w == b"\r\n"), "CRLF on disk");
    std::fs::write(&path, &disk).unwrap();
    // a path neither on disk nor in HEAD does not stop the commit
    let paths = [SDF.to_string(), "view/gone.awl".to_string()];
    let commit = sync
        .git
        .commit_paths(&sync.scratch("test-commit"), &paths, "table")
        .unwrap()
        .unwrap();
    sync.git.reset_paths(&commit, &paths).unwrap();
    let blob = sync
        .git
        .run_bytes(&["show", &format!("{commit}:{SDF}")], &[], None)
        .unwrap();
    assert!(blob.contains(&0xb8), "cp1252 byte kept: {:?}", blob);
    assert!(blob.contains(&b'\n'), "LF in git");
    assert!(!blob.contains(&b'\r'), "no CR in the committed table");
    std::fs::write(&path, &disk).unwrap();
    let status = sync.git.run(&["status", "--porcelain"]).unwrap();
    assert!(
        !status.lines().any(|l| l.ends_with(SDF)),
        "the table is clean after its commit: {status:?}"
    );
}

#[test]
fn an_older_sync_folder_gets_the_sdf_attribute() {
    let (_t, sync, _) = setup("sym-attr");
    let p = sync.root.join(".gitattributes");
    let old = "# the STL and SCL sources: LF in git, CRLF on disk as STEP 7 has them\n*.awl text eol=crlf\n*.scl text eol=crlf\n";
    std::fs::write(&p, old).unwrap();
    let want = format!("{old}*.sdf text eol=crlf\n");
    for _ in 0..2 {
        assert!(!sync.prepare(r"C:\S7\plant").unwrap());
        assert_eq!(std::fs::read_to_string(&p).unwrap(), want);
    }
    // a file the user wrote is left alone
    std::fs::write(&p, "*.awl -text\n").unwrap();
    sync.prepare(r"C:\S7\plant").unwrap();
    assert_eq!(std::fs::read_to_string(&p).unwrap(), "*.awl -text\n");
}

/// What a resolver was asked, and its answers by kind: a block to the disk, the table to STEP 7,
/// a source skipped.
#[derive(Default)]
struct ByKind(Vec<(String, Vec<Conflict>)>);

impl Resolver for ByKind {
    fn resolve(&mut self, action: &str, conflicts: &[Conflict]) -> Vec<Resolution> {
        self.0.push((action.to_string(), conflicts.to_vec()));
        conflicts
            .iter()
            .map(|c| match c.kind() {
                ConflictKind::Block => Resolution::Disk,
                ConflictKind::Symbols => Resolution::Step7,
                ConflictKind::Source => Resolution::Skip,
            })
            .collect()
    }
}

#[test]
fn one_question_for_a_block_a_source_and_the_table() {
    let (_t, sync, project) = setup("sym-batch");
    let mut s7 = fake();
    s7.block_ts.insert("FC1".into(), 15684 * 86_400_000);
    s7.sources.insert(
        "notes".into(),
        FakeSource {
            kind: SourceKind::Awl,
            text: "DATA_BLOCK DB 9\nSTRUCT\n a : INT;\nEND_STRUCT;\nBEGIN\nEND_DATA_BLOCK\n".into(),
            stamp_ver: 1,
            timestamp_ms: Some(100),
        },
    );
    let mut skip = Always(Resolution::Skip);
    export(&sync, &project, &mut s7, &mut skip, None).unwrap();

    let fc1 = "view/S7_Program/Blocks/fc1.awl";
    let notes = "view/S7_Program/Sources/notes.awl";
    edit(&sync, fc1, "FUNCTION FC 1\n// disk\nEND_FUNCTION\n");
    s7.blocks.insert(
        "FC1".into(),
        "FUNCTION FC 1\n// step7\nEND_FUNCTION\n".into(),
    );
    s7.bump_block("FC1");
    edit(
        &sync,
        notes,
        &disk(&sync, notes).replace("a : INT", "b : INT"),
    );
    let src = s7.sources.get_mut("notes").unwrap();
    src.text = src.text.replace("a : INT", "c : INT");
    src.stamp_ver += 1;
    edit_rows(
        &sync,
        |r| {
            Some(Row {
                comment: if r.name == "s2" {
                    "disk".into()
                } else {
                    r.comment
                },
                ..r
            })
        },
        &[],
    );
    s7.table[2].comment = "step7".into();

    let mut asked = ByKind::default();
    let r = import(&sync, &project, &mut s7, &NoGuard, &mut asked, false).unwrap();
    assert_eq!(asked.0.len(), 1, "one question for the whole run");
    let (action, conflicts) = &asked.0[0];
    assert_eq!(action, "import");
    let kinds: Vec<(ConflictKind, &str)> = conflicts.iter().map(|c| (c.kind(), c.name())).collect();
    assert_eq!(
        kinds,
        vec![
            (ConflictKind::Block, "FC1"),
            (ConflictKind::Source, "notes"),
            (ConflictKind::Symbols, "Symbols")
        ]
    );
    assert_eq!(conflicts[0].step7_time.as_deref(), Some("2026-12-10 00:00"));
    assert!(conflicts[0].disk_time.is_some() && conflicts[2].step7_time.is_none());
    assert!(conflicts[2].step7.as_ref().unwrap().text.contains("step7"));
    assert_eq!(
        outcomes(&r),
        vec![
            o("FC1", "verified"),
            o("Sources/notes", "conflict"),
            o("Symbols", "conflict-step7")
        ]
    );
    assert!(file_text(&sync).contains("step7"));
    assert!(s7.symbol_imports.is_empty());
}
