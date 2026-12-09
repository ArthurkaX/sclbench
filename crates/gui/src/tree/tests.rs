use super::nav::{Key, Step, step};
use super::*;
use sclbench_db::{NameSource, NameStatus, VarRef};

fn block(
    program: usize,
    entry: usize,
    kind: BlockType,
    number: u32,
    symbol: Option<&str>,
) -> BlockInfo {
    BlockInfo {
        key: BlockKey { program, entry },
        kind,
        name: format!("{kind}{number}"),
        symbol: symbol.map(str::to_owned),
        language: Language::Scl,
    }
}

/// One station with two CPUs, a program on each; a block folder of no
/// program.
fn plant() -> ProjectInfo {
    let program = |ix: usize, cpu: &str, blocks: Vec<BlockInfo>, sources| ProgramInfo {
        id: format!("s7-{ix}"),
        name: format!("Program {ix}"),
        placement: Some(("Station".into(), cpu.into())),
        view: Some(ix),
        blocks_name: "Blocks".into(),
        blocks,
        sources,
    };
    let source = |name: &str, extension: &str| SourceInfo {
        name: name.into(),
        path: PathBuf::from(name),
        extension: extension.into(),
    };
    ProjectInfo {
        name: "Plant".into(),
        programs: vec![
            program(
                0,
                "CPU A",
                vec![
                    block(0, 0, BlockType::Db, 5, Some("Recipe")),
                    block(0, 1, BlockType::Fb, 10, Some("Valve")),
                    block(0, 2, BlockType::Fc, 1, None),
                    block(0, 3, BlockType::Ob, 1, Some("Cycle")),
                    block(0, 4, BlockType::Sfc, 20, None),
                    block(0, 5, BlockType::Fb, 2, Some("Pump")),
                ],
                SourceList::Listed(vec![source("Valve", "SCL"), source("Data", "AWL")]),
            ),
            program(
                1,
                "CPU B",
                vec![block(1, 0, BlockType::Fc, 1, Some("Valve check"))],
                SourceList::Missing("none kept".into()),
            ),
            ProgramInfo {
                id: "bf-00000016".into(),
                name: "Block folder".into(),
                placement: None,
                view: Some(2),
                blocks_name: "Blocks".into(),
                blocks: vec![block(2, 0, BlockType::Udt, 1, None)],
                sources: SourceList::Missing("no program".into()),
            },
        ],
    }
}

fn labels(rows: &[Row]) -> Vec<String> {
    rows.iter()
        .map(|r| format!("{}{}", "  ".repeat(r.depth), r.label))
        .collect()
}

#[test]
fn the_hierarchy_runs_from_the_project_to_the_blocks_by_type() {
    let root = build(&plant());
    let rows = rows(&root, &first_open(&root), &Query::default());
    assert_eq!(
        labels(&rows),
        [
            "Plant",
            "  Station",
            "    CPU A",
            "      Program 0",
            "        Sources",
            "        Blocks",
            "          OB",
            "          FB",
            "          FC",
            "          DB",
            "          SFC stubs",
            "        Symbols",
            "    CPU B",
            "      Program 1",
            "        Sources",
            "        Blocks",
            "          FC",
            "        Symbols",
            "  Block folder",
            "    Sources",
            "    Blocks",
            "      UDT",
            "    Symbols",
        ]
    );
    let counts: Vec<_> = rows
        .iter()
        .filter_map(|r| Some((r.label.as_str(), r.count?)))
        .collect();
    assert_eq!(
        &counts[..4],
        [("Sources", 2), ("Blocks", 6), ("OB", 1), ("FB", 2)]
    );
    assert_eq!(rows[18].parent, Some(0));
    assert_eq!(rows[14].greyed.as_deref(), Some("none kept"));
}

#[test]
fn an_open_group_lists_its_blocks_with_symbol_and_language() {
    let root = build(&plant());
    let mut open = first_open(&root);
    open.insert("gr-s7-0-FB".into());
    let rows = rows(&root, &open, &Query::default());
    let fb: Vec<_> = (rows.iter())
        .filter(|r| matches!(r.kind, NodeKind::Block(_)))
        .map(|r| (r.label.as_str(), r.detail.as_deref(), r.tag.as_deref()))
        .collect();
    assert_eq!(
        fb,
        [
            ("FB10", Some("Valve"), Some("SCL")),
            ("FB2", Some("Pump"), Some("SCL"))
        ]
    );
}

#[test]
fn a_filter_opens_the_way_to_what_it_finds() {
    let root = build(&plant());
    // closed folders do not hide what the filter finds
    let rows = rows(&root, &BTreeSet::new(), &Query::new("valve"));
    assert_eq!(
        labels(&rows),
        [
            "Plant",
            "  Station",
            "    CPU A",
            "      Program 0",
            "        Sources",
            "          Valve",
            "        Blocks",
            "          FB",
            "            FB10",
            "        Symbols",
            "    CPU B",
            "      Program 1",
            "        Blocks",
            "          FC",
            "            FC1",
            "        Symbols",
            "  Block folder",
            "    Symbols",
        ]
    );
    assert_eq!(rows[6].count, Some(1));
}

#[test]
fn block_names_are_found_without_their_spaces() {
    let root = build(&plant());
    let shown = |text: &str| {
        let rows = rows(&root, &BTreeSet::new(), &Query::new(text));
        (rows.iter())
            .filter(|r| matches!(r.kind, NodeKind::Block(_)))
            .map(|r| r.label.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(shown("fb 10"), ["FB10"]);
    assert_eq!(shown("10"), ["FB10"]);
    assert_eq!(shown(" Db5 "), ["DB5"]);
    assert_eq!(shown("CHECK"), ["FC1"]);
    assert!(shown("nothing").is_empty());
}

#[test]
fn the_fold_state_round_trips_and_ignores_another_format() {
    let root = build(&plant());
    let open = first_open(&root);
    assert_eq!(decode_open(&encode_open(&open)), Some(open));
    assert_eq!(decode_open("v1"), Some(BTreeSet::new()));
    assert_eq!(decode_open("p0,p1"), None);
    assert_eq!(decode_open(""), None);
}

#[test]
fn the_way_to_a_block_is_its_folders() {
    let root = build(&plant());
    let path = path_to(
        &root,
        &block_id(BlockKey {
            program: 0,
            entry: 1,
        }),
    );
    let expected = [
        "project",
        "st-0",
        "cpu-0-0",
        "pg-s7-0",
        "bl-s7-0",
        "gr-s7-0-FB",
    ];
    assert_eq!(path, Some(expected.map(String::from).to_vec()));
    assert_eq!(path_to(&root, "b-9-9"), None);
}

#[test]
fn a_jump_takes_the_name_then_the_symbol_then_any_part() {
    let info = plant();
    let key = |program, entry| Some(BlockKey { program, entry });
    assert_eq!(jump_target(&info, "fb 2"), key(0, 5));
    assert_eq!(jump_target(&info, "pump"), key(0, 5));
    // FC1 of the first program by name before the second's symbol
    assert_eq!(jump_target(&info, "FC1"), key(0, 2));
    assert_eq!(jump_target(&info, "valve check"), key(1, 0));
    assert_eq!(jump_target(&info, "alv"), key(0, 1));
    assert_eq!(jump_target(&info, "  "), None);
    assert_eq!(jump_target(&info, "FB99"), None);
}

#[test]
fn proposals_count_by_folder_and_block() {
    let row = |program: &str, block: &str| NameRow {
        id: 0,
        var: VarRef {
            program: program.into(),
            block: block.into(),
            var: "STAT0".into(),
        },
        name: "x".into(),
        comment: String::new(),
        why: String::new(),
        source: NameSource::Agent,
        status: NameStatus::Proposed,
        at: String::new(),
        superseded_by: None,
        data_type: String::new(),
    };
    let counts = proposal_counts(&[row("1", "FB10"), row("1", "FB10"), row("1", "SYMBOLS")]);
    assert_eq!(counts.get(&("1".into(), "FB10".into())), Some(&2));
    assert_eq!(counts.get(&("1".into(), "SYMBOLS".into())), Some(&1));
}

#[test]
fn keys_move_fold_and_open() {
    let root = build(&plant());
    let rows = rows(&root, &first_open(&root), &Query::default());
    let fold = |id: &str, open| Step::Fold {
        id: id.into(),
        open,
    };
    assert_eq!(step(&rows, None, Key::Down, true), Step::Select(0));
    assert_eq!(
        step(&rows, None, Key::Up, true),
        Step::Select(rows.len() - 1)
    );
    assert_eq!(step(&rows, Some(0), Key::Up, true), Step::Select(0));
    assert_eq!(step(&rows, Some(5), Key::Down, true), Step::Select(6));
    // Blocks is open: left closes it, then goes up to the program
    assert_eq!(
        step(&rows, Some(5), Key::Left, true),
        fold("bl-s7-0", false)
    );
    assert_eq!(step(&rows, Some(6), Key::Left, true), Step::Select(5));
    // OB is closed: right opens it; right on an open folder goes in
    assert_eq!(
        step(&rows, Some(6), Key::Right, true),
        fold("gr-s7-0-OB", true)
    );
    assert_eq!(step(&rows, Some(5), Key::Right, true), Step::Select(6));
    assert_eq!(
        step(&rows, Some(6), Key::Enter, true),
        fold("gr-s7-0-OB", true)
    );
    assert_eq!(step(&rows, Some(11), Key::Enter, true), Step::Activate(11));
    // under a filter the folders stay open
    assert_eq!(step(&rows, Some(5), Key::Left, false), Step::Select(3));
    assert_eq!(step(&rows, Some(6), Key::Enter, false), Step::Nothing);
    assert_eq!(step(&[], None, Key::Down, true), Step::Nothing);
}

#[test]
fn marks_of_a_block_outside_the_table_are_none() {
    let marks = Marks {
        blocks: vec![vec![BlockMarks {
            lift: Some(LiftMark::Lifted),
            badge: Badge::Bad,
            proposals: 3,
        }]],
        symbols: vec![0],
    };
    assert_eq!(
        marks
            .block(BlockKey {
                program: 0,
                entry: 0
            })
            .proposals,
        3
    );
    assert_eq!(
        marks.block(BlockKey {
            program: 4,
            entry: 0
        }),
        BlockMarks::default()
    );
    assert_eq!(LiftMark::of(None), Some(LiftMark::Waiting));
    assert_eq!(LiftMark::of(Some(&Status::Other)), None);
}
