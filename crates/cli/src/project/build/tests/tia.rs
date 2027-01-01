use super::*;

#[test]
fn tia_omits_protected_siemens_blocks_and_writes_no_code() {
    let declaration =
        "VAR_INPUT\r\n  IN0 : INT;\r\nEND_VAR\r\nVAR_TEMP\r\n  TMP0 : INT;\r\nEND_VAR\r\n";
    let mut protected = source_block(BlockType::Fc, 11, 1, 0x40, Some(declaration));
    protected.author = b"SIMATIC".to_vec();
    protected.subblocks[0].password = 3;
    let program = ProgramView::of_blocks(vec![protected], Names::default());
    let built = build_with(&program, &Edits::new(), true);
    let tia =
        crate::project::build::generated::tia_build("p", None, &program, &built, &BTreeMap::new())
            .map_err(|e| e.message())
            .unwrap();
    assert!(
        !tia.files.contains_key("p/FC11.awl"),
        "{:?}",
        tia.files.keys().collect::<Vec<_>>()
    );
    assert!(
        !tia.files
            .keys()
            .any(|name| name.ends_with(".awl") || name.ends_with(".scl"))
    );
    let order = String::from_utf8(tia.files["p/tia-order.txt"].clone()).unwrap();
    assert!(!order.contains("FC11"), "{order}");
    let notes = String::from_utf8(tia.files["p/tia-notes.txt"].clone()).unwrap();
    assert!(
        notes.contains("FC11\tnot written: protected Siemens block, take it from TIA's library"),
        "{notes}"
    );
    assert_eq!((tia.written, tia.not_written, tia.noted), (0, 1, 0));
    assert!(
        tia.report[0].contains("0 written, 1 not written, 0 noted"),
        "{:?}",
        tia.report
    );
}

#[test]
fn tia_does_not_write_placeholder_blocks() {
    let mut no_decl = source_block(BlockType::Fc, 3, 1, 0, None);
    no_decl.subblocks[0].interface.clear();
    let udt = block(BlockType::Udt, 1, 1, 99, Vec::new(), Vec::new());
    let db = block(BlockType::Db, 9, 1, 10, Vec::new(), Vec::new());
    let program = ProgramView::of_blocks(vec![no_decl, udt, db], Names::default());
    let built = build_with(&program, &Edits::new(), true);
    let tia =
        crate::project::build::generated::tia_build("p", None, &program, &built, &BTreeMap::new())
            .map_err(|e| e.message())
            .unwrap();
    for extension in [".awl", ".udt", ".db"] {
        assert!(
            !tia.files.keys().any(|name| name.ends_with(extension)),
            "{extension}: {:?}",
            tia.files.keys().collect::<Vec<_>>()
        );
    }
    let notes = String::from_utf8(tia.files["p/tia-notes.txt"].clone()).unwrap();
    assert!(notes.contains("FC3\tnot written:"), "{notes}");
    assert!(notes.contains("UDT1\tnot written:"), "{notes}");
    assert!(notes.contains("DB9\tnot written:"), "{notes}");
    assert_eq!((tia.written, tia.not_written, tia.noted), (0, 3, 0));
    let order = String::from_utf8(tia.files["p/tia-order.txt"].clone()).unwrap();
    assert!(
        !order.contains("FC3") && !order.contains("UDT1") && !order.contains("DB9"),
        "{order}"
    );
}

#[test]
fn tia_writes_a_standard_block_with_a_note() {
    let declaration =
        "VAR_INPUT\r\n  IN0 : INT;\r\nEND_VAR\r\nVAR_TEMP\r\n  TMP0 : INT;\r\nEND_VAR\r\n";
    let standard = source_block(BlockType::Fc, 2, 1, 0x02, Some(declaration));
    let program = ProgramView::of_blocks(vec![standard], Names::default());
    let built = build_with(&program, &Edits::new(), true);
    let tia =
        crate::project::build::generated::tia_build("p", None, &program, &built, &BTreeMap::new())
            .map_err(|e| e.message())
            .unwrap();
    assert!(
        tia.files.contains_key("p/FC2.awl"),
        "{:?}",
        tia.files.keys().collect::<Vec<_>>()
    );
    let order = String::from_utf8(tia.files["p/tia-order.txt"].clone()).unwrap();
    assert!(order.contains("FC2\tFC2.awl"), "{order}");
    let notes = String::from_utf8(tia.files["p/tia-notes.txt"].clone()).unwrap();
    assert!(
        notes.contains("FC2\t") && notes.contains("STANDARD"),
        "{notes}"
    );
    assert_eq!((tia.written, tia.not_written, tia.noted), (1, 0, 1));
}

#[test]
fn tia_notes_rounded_reals_and_caps_at_five() {
    let text = "\
a := -1.0885689e+01;
b := 1.500000e+00;
c := 1.0000001e+00;
d := 1.0000002e+00;
e := 1.0000004e+00;
f := 1.0000005e+00;
g := 1.0000006e+00;
// comment := -9.9999999e+01;
";
    let mut notes = Vec::new();
    crate::project::build::generated::note_rounded_reals(text, &mut notes);
    assert_eq!(notes.len(), 6, "{notes:?}");
    assert_eq!(notes[0], "REAL rounded by TIA: a -1.0885689e+01");
    assert_eq!(notes[4], "REAL rounded by TIA: f 1.0000005e+00");
    assert_eq!(notes[5], "REAL rounded by TIA: and 1 more");
}

#[test]
fn tia_omits_instance_db_when_its_fb_is_not_written_and_orders_after_fb() {
    let fb_decl = "VAR_INPUT\r\n  x : INT;\r\nEND_VAR\r\n";
    let mut protected_fb = source_block(BlockType::Fb, 205, 1, 0x40, Some(fb_decl));
    protected_fb.author = b"SIMATIC".to_vec();
    protected_fb.subblocks[0].password = 3;
    let idb_missing = block(
        BlockType::Db,
        221,
        1,
        10,
        vec![0x0a, 205, 0, 2, 0, 0, 0, 0x05, 0x01],
        vec![0, 0],
    );

    let ok_fb = source_block(BlockType::Fb, 206, 1, 0, Some(fb_decl));
    let idb_ok = block(
        BlockType::Db,
        222,
        1,
        10,
        vec![0x0a, 206, 0, 2, 0, 0, 0, 0x05, 0x01],
        vec![0, 0],
    );

    let program = ProgramView::of_blocks(
        vec![idb_ok, protected_fb, idb_missing, ok_fb],
        Names::default(),
    );
    let built = build_with(&program, &Edits::new(), true);
    let tia =
        crate::project::build::generated::tia_build("p", None, &program, &built, &BTreeMap::new())
            .map_err(|e| e.message())
            .unwrap();
    assert!(!tia.files.contains_key("p/FB205.awl"));
    assert!(!tia.files.contains_key("p/DB221.db"));
    assert!(tia.files.contains_key("p/FB206.awl"));
    assert!(tia.files.contains_key("p/DB222.db"));
    let order = String::from_utf8(tia.files["p/tia-order.txt"].clone()).unwrap();
    let fb206_pos = order.find("FB206\t").expect("FB206 in order");
    let db222_pos = order.find("DB222\t").expect("DB222 in order");
    assert!(fb206_pos < db222_pos, "{order}");
    let notes = String::from_utf8(tia.files["p/tia-notes.txt"].clone()).unwrap();
    assert!(notes.contains("FB205\tnot written:"), "{notes}");
    assert!(
        notes.contains("DB221\tnot written: its FB is not written"),
        "{notes}"
    );
}

#[test]
fn tia_leaves_out_failsafe_blocks_by_header_language_and_notes_callers() {
    let declaration =
        "VAR_INPUT\r\n  IN0 : INT;\r\nEND_VAR\r\nVAR_TEMP\r\n  TMP0 : INT;\r\nEND_VAR\r\n";
    let failsafe = source_block(BlockType::Fb, 10, 31, 0, Some(declaration));
    let mut caller = source_block(BlockType::Fc, 20, 1, 0, Some(declaration));
    caller.subblocks[0].code = vec![0x75, 10];
    let program = ProgramView::of_blocks(vec![failsafe, caller], Names::default());
    let built = build_with(&program, &Edits::new(), true);
    let tia =
        crate::project::build::generated::tia_build("p", None, &program, &built, &BTreeMap::new())
            .map_err(|e| e.message())
            .unwrap();
    assert!(!tia.files.contains_key("p/FB10.awl") && !tia.files.contains_key("p/FB10.scl"));
    assert!(
        tia.files.contains_key("p/FC20.awl"),
        "{:?}",
        tia.files.keys()
    );
    let order = String::from_utf8(tia.files["p/tia-order.txt"].clone()).unwrap();
    assert!(!order.contains("FB10\t"), "{order}");
    assert!(order.contains("FC20\tFC20.awl"), "{order}");
    let left = String::from_utf8(tia.files["p/tia-left-out.txt"].clone()).unwrap();
    assert!(left.contains("FB10\tfailsafe block"), "{left}");
    assert!(left.contains("STEP 7 Safety"), "{left}");
    let notes = String::from_utf8(tia.files["p/tia-notes.txt"].clone()).unwrap();
    assert!(notes.contains("FC20\tmissing left-out FB10"), "{notes}");
    assert!(
        tia.report
            .iter()
            .any(|line| line == "1 failsafe blocks left out: make them again in STEP 7 Safety; list and print them with `sclbench project failsafe`"),
        "{:?}",
        tia.report
    );
    assert_eq!((tia.written, tia.not_written, tia.noted), (1, 1, 1));
}

#[test]
fn tia_leaves_out_every_failsafe_header_language_but_not_an_unknown_one() {
    let declaration =
        "VAR_INPUT\r\n  IN0 : INT;\r\nEND_VAR\r\nVAR_TEMP\r\n  TMP0 : INT;\r\nEND_VAR\r\n";
    let mut blocks = Vec::new();
    for (number, language) in [(1, 31), (2, 33), (3, 34), (4, 35), (5, 39)] {
        blocks.push(source_block(
            BlockType::Fb,
            number,
            language,
            0,
            Some(declaration),
        ));
    }
    let ordinary = source_block(BlockType::Fb, 9, 99, 0, Some(declaration));
    blocks.push(ordinary);
    let program = ProgramView::of_blocks(blocks, Names::default());
    let built = build_with(&program, &Edits::new(), true);
    let tia =
        crate::project::build::generated::tia_build("p", None, &program, &built, &BTreeMap::new())
            .map_err(|e| e.message())
            .unwrap();
    let left = String::from_utf8(tia.files["p/tia-left-out.txt"].clone()).unwrap();
    for number in 1..=5 {
        assert!(
            left.contains(&format!("FB{number}\tfailsafe block")),
            "{left}"
        );
        assert!(!tia.files.contains_key(&format!("p/FB{number}.awl")));
    }
    assert!(!left.contains("FB9"), "{left}");
    assert!(tia.files.contains_key("p/FB9.awl"));
    assert_eq!((tia.written, tia.not_written), (1, 5));
}

#[test]
fn tia_leaves_out_comm_library_sfc131_blocks_and_notes_callers() {
    let declaration =
        "VAR_INPUT\r\n  IN0 : INT;\r\nEND_VAR\r\nVAR_TEMP\r\n  TMP0 : INT;\r\nEND_VAR\r\n";
    let mut comm = source_block(BlockType::Fb, 30, 1, 0, Some(declaration));
    comm.family = b"COMM".to_vec();
    comm.author = b"SIMATIC".to_vec();
    comm.subblocks[0].code = vec![0xfb, 0x74, 0x00, 0x83];
    let mut caller = source_block(BlockType::Fc, 31, 1, 0, Some(declaration));
    caller.subblocks[0].code = vec![0x75, 30];
    // A Siemens COMM block without a T_SEND call is not left out.
    let mut other = source_block(BlockType::Fb, 32, 1, 0, Some(declaration));
    other.family = b"COMM".to_vec();
    other.author = b"SIMATIC".to_vec();
    let program = ProgramView::of_blocks(vec![comm, caller, other], Names::default());
    let built = build_with(&program, &Edits::new(), true);
    let tia =
        crate::project::build::generated::tia_build("p", None, &program, &built, &BTreeMap::new())
            .map_err(|e| e.message())
            .unwrap();
    assert!(!tia.files.contains_key("p/FB30.awl"));
    assert!(tia.files.contains_key("p/FB32.awl"));
    let left = String::from_utf8(tia.files["p/tia-left-out.txt"].clone()).unwrap();
    assert!(
        left.contains("FB30\tSiemens communication library block calling SFC 131-134"),
        "{left}"
    );
    assert!(!left.contains("FB32"), "{left}");
    let notes = String::from_utf8(tia.files["p/tia-notes.txt"].clone()).unwrap();
    assert!(notes.contains("FC31\tmissing left-out FB30"), "{notes}");
    assert!(
        !tia.report
            .iter()
            .any(|line| line.contains("failsafe blocks left out"))
    );
}

#[test]
fn tia_clean_build_writes_no_left_out_file_or_failsafe_line() {
    let declaration =
        "VAR_INPUT\r\n  IN0 : INT;\r\nEND_VAR\r\nVAR_TEMP\r\n  TMP0 : INT;\r\nEND_VAR\r\n";
    let fc = source_block(BlockType::Fc, 1, 1, 0, Some(declaration));
    let program = ProgramView::of_blocks(vec![fc], Names::default());
    let built = build_with(&program, &Edits::new(), true);
    let tia =
        crate::project::build::generated::tia_build("p", None, &program, &built, &BTreeMap::new())
            .map_err(|e| e.message())
            .unwrap();
    assert!(!tia.files.contains_key("p/tia-left-out.txt"));
    assert!(!tia.report.iter().any(|line| line.contains("failsafe")));
}

#[test]
fn tia_writes_an_added_symbol_as_its_address() {
    let declaration =
        "VAR_INPUT\r\n  IN0 : INT;\r\nEND_VAR\r\nVAR_TEMP\r\n  TMP0 : INT;\r\nEND_VAR\r\n";
    let fc = source_block(BlockType::Fc, 27, 1, 0, Some(declaration));
    let mut program = ProgramView::of_blocks(vec![fc], Names::default());
    program
        .added_symbols
        .insert("Sym_MW270".to_owned(), "MW 270".to_owned());
    program
        .added_symbols
        .insert("Sym_PQW256".to_owned(), "PQW 256".to_owned());
    let built = build_with(&program, &Edits::new(), true);
    let lifted_block = sclbench_lift::Block {
        name: "FC27".to_owned(),
        head: sclbench_lift::Head::Function { result: None },
        inputs: Vec::new(),
        outputs: Vec::new(),
        in_outs: Vec::new(),
        statics: Vec::new(),
        temps: Vec::new(),
        labels: Vec::new(),
        body: vec![
            sclbench_lift::Stmt::Assign {
                target: sclbench_lift::Expr::Var("\"Sym_MW270\"".to_owned()),
                value: sclbench_lift::Expr::Int(50),
            },
            sclbench_lift::Stmt::Assign {
                target: sclbench_lift::Expr::Var("\"Sym_PQW256\"".to_owned()),
                value: sclbench_lift::Expr::Var("Sym_MW270".to_owned()),
            },
            // The user's own symbol of that form is not ours: its address is not in its name.
            sclbench_lift::Stmt::Assign {
                target: sclbench_lift::Expr::Var("\"Sym_MW300\"".to_owned()),
                value: sclbench_lift::Expr::Int(1),
            },
        ],
        options: Default::default(),
        debug_signs: Vec::new(),
    };
    let lifted = BTreeMap::from([("FC27".to_owned(), lifted_block)]);
    let tia = crate::project::build::generated::tia_build("p", None, &program, &built, &lifted)
        .map_err(|e| e.message())
        .unwrap();
    let text = String::from_utf8(tia.files["p/FC27.scl"].clone()).unwrap();
    assert!(text.contains("%MW270 := 50;"), "{text}");
    assert!(text.contains("%QW256:P := %MW270;"), "{text}");
    assert!(!text.contains("Sym_MW270"), "{text}");
    assert!(!text.contains("Sym_PQW256"), "{text}");
    assert!(text.contains("\"Sym_MW300\" := 1;"), "{text}");
}

#[test]
fn tia_writes_tags_for_addresses_and_notes_the_rest() {
    let declaration =
        "VAR_INPUT\r\n  IN0 : INT;\r\nEND_VAR\r\nVAR_TEMP\r\n  TMP0 : INT;\r\nEND_VAR\r\n";
    let fc = source_block(BlockType::Fc, 1, 1, 0, Some(declaration));
    let table = SymbolTable::of_rows([
        TableRow {
            name: "Start".into(),
            address: "I       0.0".into(),
            data_type: "BOOL".into(),
            comment: "start button".into(),
        },
        table_row("Count", "MW    10", "INT"),
        table_row("Pulse", "T      5", "TIMER"),
        table_row("Counter", "Z       2", "COUNTER"),
        table_row("InGerman", "EW     20", "WORD"),
        table_row("OutGerman", "A       1.1", "BOOL"),
        table_row("Per", "PIW   256", "WORD"),
        table_row("Bad", "MW    30", "REAL"),
        table_row("DupAddr1", "MD    40", "DINT"),
        table_row("DupAddr2", "MD    40", "DINT"),
        table_row("SameName", "MB    50", "BYTE"),
        table_row("SameName", "MB    51", "BYTE"),
        TableRow {
            name: "Block".into(),
            address: "FB     10".into(),
            data_type: "FB     10".into(),
            comment: String::new(),
        },
        table_row("Data", "DB      5", "DB      5"),
        table_row("Type", "UDT     1", "UDT     1"),
        table_row("System", "SFC     1", "SFC     1"),
        table_row("Vat", "VAT     1", "VAT     1"),
    ]);
    let program = ProgramView::of_blocks(vec![fc], Names::default()).with_symbols(table);
    let built = build_with(&program, &Edits::new(), true);
    let tia =
        crate::project::build::generated::tia_build("p", None, &program, &built, &BTreeMap::new())
            .map_err(|e| e.message())
            .unwrap();
    let tags = String::from_utf8(tia.files["p/tia-tags.txt"].clone()).unwrap();
    assert_eq!(
        tags,
        "Start\tBool\t%I0.0\tstart button\n\
         Count\tInt\t%MW10\t\n\
         Pulse\tTimer\t%T5\t\n\
         Counter\tCounter\t%C2\t\n\
         InGerman\tWord\t%IW20\t\n\
         OutGerman\tBool\t%Q1.1\t\n\
         DupAddr1\tDInt\t%MD40\t\n\
         SameName\tByte\t%MB50\t\n",
        "{tags}"
    );
    let notes = String::from_utf8(tia.files["p/tia-notes.txt"].clone()).unwrap();
    assert!(
        notes.contains("Per\ttia-tags: peripheral symbol"),
        "{notes}"
    );
    assert!(
        notes.contains("Bad\ttia-tags: type REAL is not taken at MW 30"),
        "{notes}"
    );
    assert!(
        notes.contains("DupAddr2\ttia-tags: duplicate tag address %MD40"),
        "{notes}"
    );
    assert!(
        notes.contains("SameName\ttia-tags: duplicate tag name SameName"),
        "{notes}"
    );
    assert!(
        notes.contains("5 non-tag symbols left out: FB 1, DB 1, UDT 1, SFC 1, VAT 1"),
        "{notes}"
    );
    assert!(notes.contains("1 peripheral symbols left out"), "{notes}");
    assert!(
        tia.report.iter().any(|line| line.contains("tia-tags\tp\t")),
        "{:?}",
        tia.report
    );
}

#[test]
fn tia_writes_no_tags_file_when_there_are_no_tags() {
    let declaration =
        "VAR_INPUT\r\n  IN0 : INT;\r\nEND_VAR\r\nVAR_TEMP\r\n  TMP0 : INT;\r\nEND_VAR\r\n";
    let fc = source_block(BlockType::Fc, 1, 1, 0, Some(declaration));
    let program = ProgramView::of_blocks(vec![fc], Names::default());
    let built = build_with(&program, &Edits::new(), true);
    let tia =
        crate::project::build::generated::tia_build("p", None, &program, &built, &BTreeMap::new())
            .map_err(|e| e.message())
            .unwrap();
    assert!(!tia.files.contains_key("p/tia-tags.txt"));
}

#[test]
fn tia_tags_leave_out_dt_quoted_and_empty_names_with_notes() {
    let declaration =
        "VAR_INPUT\r\n  IN0 : INT;\r\nEND_VAR\r\nVAR_TEMP\r\n  TMP0 : INT;\r\nEND_VAR\r\n";
    let fc = source_block(BlockType::Fc, 1, 1, 0, Some(declaration));
    let table = SymbolTable::of_rows([
        table_row("Good", "MB     1", "BYTE"),
        table_row("Stamp", "MD   320", "DT"),
        table_row("StampLong", "MD   328", "DATE_AND_TIME"),
        TableRow {
            name: "Bad\"Name".into(),
            address: "MB     2".into(),
            data_type: "BYTE".into(),
            comment: String::new(),
        },
        TableRow {
            name: "   ".into(),
            address: "MB     3".into(),
            data_type: "BYTE".into(),
            comment: String::new(),
        },
    ]);
    let program = ProgramView::of_blocks(vec![fc], Names::default()).with_symbols(table);
    let built = build_with(&program, &Edits::new(), true);
    let tia =
        crate::project::build::generated::tia_build("p", None, &program, &built, &BTreeMap::new())
            .map_err(|e| e.message())
            .unwrap();
    let tags = String::from_utf8(tia.files["p/tia-tags.txt"].clone()).unwrap();
    assert_eq!(tags, "Good\tByte\t%MB1\t\n", "{tags}");
    let notes = String::from_utf8(tia.files["p/tia-notes.txt"].clone()).unwrap();
    assert!(
        notes.contains("Stamp\ttia-tags: type DT is not taken at MD 320"),
        "{notes}"
    );
    assert!(
        notes.contains("StampLong\ttia-tags: type DATE_AND_TIME is not taken at MD 328"),
        "{notes}"
    );
    assert!(
        notes.contains("Bad\"Name\ttia-tags: tag name Bad\"Name contains a double quote; left out"),
        "{notes}"
    );
    assert!(
        notes.contains("tia-tags\tsymbol with an empty name at MB 3 left out"),
        "{notes}"
    );
}

#[test]
fn tia_build_leaves_no_quoted_block_symbol_in_any_file() {
    let declaration =
        "VAR_INPUT\r\n  IN0 : INT;\r\nEND_VAR\r\nVAR_TEMP\r\n  TMP0 : INT;\r\nEND_VAR\r\n";
    let fc = source_block(BlockType::Fc, 27, 1, 0, Some(declaration));
    let table = SymbolTable::of_rows([
        table_row("ZZ#D", "DB    20", "DB    20"),
        table_row("MOTOR", "FB    5", "FB    5"),
        table_row("START", "FC    27", "FC    27"),
        table_row("LEVEL", "PIW   78", "WORD"),
        table_row("READ_RECORD", "SFC   59", "SFC   59"),
    ]);
    let program = ProgramView::of_blocks(vec![fc], Names::default()).with_symbols(table);
    let built = build_with(&program, &Edits::new(), true);
    let lifted_block = sclbench_lift::Block {
        name: "FC27".to_owned(),
        head: sclbench_lift::Head::Function { result: None },
        inputs: Vec::new(),
        outputs: Vec::new(),
        in_outs: Vec::new(),
        statics: Vec::new(),
        temps: Vec::new(),
        labels: Vec::new(),
        body: vec![
            sclbench_lift::Stmt::Assign {
                target: sclbench_lift::Expr::Var("\"ZZ#D\".x".to_owned()),
                value: sclbench_lift::Expr::Int(1),
            },
            sclbench_lift::Stmt::Assign {
                target: sclbench_lift::Expr::Var("\"LEVEL\"".to_owned()),
                value: sclbench_lift::Expr::Var("\"MOTOR\"".to_owned()),
            },
            sclbench_lift::Stmt::Call(sclbench_lift::Invoke {
                block: "\"START\"".to_owned(),
                conversion: None,
                args: Vec::new(),
            }),
            sclbench_lift::Stmt::Call(sclbench_lift::Invoke {
                block: "\"READ_RECORD\"".to_owned(),
                conversion: None,
                args: Vec::new(),
            }),
        ],
        options: Default::default(),
        debug_signs: Vec::new(),
    };
    let lifted = BTreeMap::from([("FC27".to_owned(), lifted_block)]);
    let tia = crate::project::build::generated::tia_build("p", None, &program, &built, &lifted)
        .map_err(|e| e.message())
        .unwrap();
    let text = String::from_utf8(tia.files["p/FC27.scl"].clone()).unwrap();
    assert!(text.contains("\"DB20\".x := 1;"), "{text}");
    assert!(text.contains("%IW78:P := \"FB5\";"), "{text}");
    assert!(text.contains("\"FC27\"();"), "{text}");
    assert!(text.contains("SFC59();"), "{text}");
    for (file, bytes) in &tia.files {
        let text = String::from_utf8_lossy(bytes);
        for symbol in ["ZZ#D", "MOTOR", "START", "READ_RECORD"] {
            let quoted = format!("\"{symbol}\"");
            assert!(!text.contains(&quoted), "{file} still has {quoted}: {text}");
        }
    }
}

#[test]
fn tia_writes_graphic_file_for_written_lad_and_fbd_blocks_in_order() {
    let declaration =
        "VAR_INPUT\r\n  IN0 : INT;\r\nEND_VAR\r\nVAR_TEMP\r\n  TMP0 : INT;\r\nEND_VAR\r\n";
    let fc_lad = source_block(BlockType::Fc, 2, 2, 0, Some(declaration));
    let fb_fbd = source_block(BlockType::Fb, 3, 3, 0, Some(declaration));
    let ob_lad = source_block(BlockType::Ob, 4, 2, 0, Some("VAR_TEMP\r\nEND_VAR\r\n"));
    let fc_stl = source_block(BlockType::Fc, 1, 1, 0, Some(declaration));
    let mut protected = source_block(BlockType::Fc, 9, 2, 0x40, Some(declaration));
    protected.author = b"SIMATIC".to_vec();
    protected.subblocks[0].password = 3;
    let program = ProgramView::of_blocks(
        vec![fc_lad, fb_fbd, ob_lad, fc_stl, protected],
        Names::default(),
    );
    let built = build_with(&program, &Edits::new(), true);
    let tia =
        crate::project::build::generated::tia_build("p", None, &program, &built, &BTreeMap::new())
            .map_err(|e| e.message())
            .unwrap();
    let order = String::from_utf8(tia.files["p/tia-order.txt"].clone()).unwrap();
    let expected: Vec<&str> = order
        .lines()
        .filter_map(|line| {
            let name = line.split('\t').next()?;
            match name {
                "FC2" => Some("FC2\tLAD"),
                "FB3" => Some("FB3\tFBD"),
                "OB4" => Some("OB4\tLAD"),
                _ => None,
            }
        })
        .collect();
    assert_eq!(expected.len(), 3, "{order}");
    let graphic = String::from_utf8(tia.files["p/tia-graphic.txt"].clone()).unwrap();
    assert_eq!(graphic, format!("{}\r\n", expected.join("\r\n")));
    assert!(!graphic.contains("FC1\t"), "{graphic}");
    assert!(!graphic.contains("FC9\t"), "{graphic}");
    assert!(
        tia.report
            .iter()
            .any(|line| line == "tia-graphic\tp\t3 LAD/FBD blocks: 2 LAD, 1 FBD"),
        "{:?}",
        tia.report
    );
}

#[test]
fn tia_omits_graphic_file_when_no_written_block_is_lad_or_fbd() {
    let declaration =
        "VAR_INPUT\r\n  IN0 : INT;\r\nEND_VAR\r\nVAR_TEMP\r\n  TMP0 : INT;\r\nEND_VAR\r\n";
    let fc_stl = source_block(BlockType::Fc, 1, 1, 0, Some(declaration));
    let mut protected = source_block(BlockType::Fc, 2, 2, 0x40, Some(declaration));
    protected.author = b"SIMATIC".to_vec();
    protected.subblocks[0].password = 3;
    let program = ProgramView::of_blocks(vec![fc_stl, protected], Names::default());
    let built = build_with(&program, &Edits::new(), true);
    let tia =
        crate::project::build::generated::tia_build("p", None, &program, &built, &BTreeMap::new())
            .map_err(|e| e.message())
            .unwrap();
    assert!(!tia.files.contains_key("p/tia-graphic.txt"));
    assert!(!tia.report.iter().any(|line| line.contains("tia-graphic")));
}

#[test]
fn tia_block_names_rule_table() {
    let declaration =
        "VAR_INPUT\r\n  IN0 : INT;\r\nEND_VAR\r\nVAR_TEMP\r\n  TMP0 : INT;\r\nEND_VAR\r\n";
    let mut blocks = vec![
        source_block(BlockType::Ob, 1, 1, 0, Some("VAR_TEMP\r\nEND_VAR\r\n")),
        source_block(BlockType::Fc, 10, 1, 0, Some(declaration)),
        source_block(BlockType::Fb, 5, 1, 0, Some(declaration)),
        source_block(BlockType::Fb, 205, 1, 0, Some(declaration)),
    ];
    let mut rows = vec![
        table_row("Störung", "FC    10", "FC    10"),
        table_row("Motor", "FB     5", "FB     5"),
        table_row("Motor", "DB   221", "FB   205"),
        table_row("fb205", "DB   222", "FB   205"),
        table_row("Level", "DB   223", "FB   205"),
        table_row("   ", "DB   224", "FB   205"),
        table_row(&"x".repeat(126), "DB   225", "FB   205"),
        table_row("Bad\"Name", "DB   226", "FB   205"),
        table_row("Bad\tName", "DB   227", "FB   205"),
        table_row("LEVEL", "MW    10", "INT"),
        table_row("MyType", "UDT     1", "UDT     1"),
    ];
    for number in 221..=227 {
        blocks.push(block(
            BlockType::Db,
            number,
            1,
            10,
            vec![0x0a, 205, 0, 2, 0, 0, 0, 0x05, 0x01],
            vec![0, 0],
        ));
    }
    blocks.push(block(BlockType::Udt, 1, 1, 99, Vec::new(), Vec::new()));
    rows.push(table_row("Other", "DB   228", "FB   205"));
    let program =
        ProgramView::of_blocks(blocks, Names::default()).with_symbols(SymbolTable::of_rows(rows));
    let built = build_with(&program, &Edits::new(), true);
    let tia =
        crate::project::build::generated::tia_build("p", None, &program, &built, &BTreeMap::new())
            .map_err(|e| e.message())
            .unwrap();
    let names = String::from_utf8(tia.files["p/tia-block-names.txt"].clone()).unwrap();
    assert_eq!(names, "FC10\tStörung\n", "{names}");
    assert!(!names.contains("UDT1"), "{names}");
    assert!(!names.contains("MyType"), "{names}");
    let notes = String::from_utf8(tia.files["p/tia-notes.txt"].clone()).unwrap();
    for (block, reason) in [
        ("DB221", "Motor is the name of another block"),
        ("FB5", "Motor is the name of another block"),
        ("DB222", "fb205 is a block number name of the build"),
        ("DB223", "Level is a tag in tia-tags.txt"),
        ("DB224", "empty name"),
        ("DB225", "name is 126 characters (TIA limit 125)"),
        ("DB226", "name has a control character or a quote"),
        ("DB227", "name has a control character or a quote"),
    ] {
        assert!(
            notes.contains(&format!("{block}\ttia-block-names: {reason}")),
            "{block}: {notes}"
        );
    }
    assert!(
        tia.report
            .iter()
            .any(|line| line == "tia-block-names\tp\t1 named, 8 left out"),
        "{:?}",
        tia.report
    );
}

#[test]
fn tia_without_block_symbols_writes_no_block_names_file() {
    let declaration =
        "VAR_INPUT\r\n  IN0 : INT;\r\nEND_VAR\r\nVAR_TEMP\r\n  TMP0 : INT;\r\nEND_VAR\r\n";
    let fc = source_block(BlockType::Fc, 10, 1, 0, Some(declaration));
    let program = ProgramView::of_blocks(vec![fc], Names::default());
    let built = build_with(&program, &Edits::new(), true);
    let tia =
        crate::project::build::generated::tia_build("p", None, &program, &built, &BTreeMap::new())
            .map_err(|e| e.message())
            .unwrap();
    assert!(!tia.files.contains_key("p/tia-block-names.txt"));
    assert!(
        !tia.report
            .iter()
            .any(|line| line.contains("tia-block-names"))
    );
}
