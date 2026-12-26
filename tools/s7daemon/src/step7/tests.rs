use super::*;

fn plant() -> ProjectRef {
    ProjectRef {
        name: "O'Brien plant".into(),
        path: Some(r"D:\S7\plant".into()),
        online: false,
    }
}

const H_COMMON: &str = include_str!("../../helper/s7com.h");
const H_READ: &str = include_str!("../../helper/s7read.c");
const H_WRITE: &str = include_str!("../../helper/s7write.c");

/// C without its comments.
fn c_code(src: &str) -> String {
    let mut out = String::new();
    let mut rest = src;
    while let Some(at) = rest.find("/*") {
        out.push_str(&rest[..at]);
        rest = rest[at..].find("*/").map_or("", |e| &rest[at + e + 2..]);
    }
    out.push_str(rest);
    out.lines()
        .map(|l| l.split("//").next().unwrap_or(""))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The second argument of every `call(`, `obj(`, `str(`, `num(` in a helper: a member name.
fn member_names(code: &str) -> Vec<String> {
    let mut out = Vec::new();
    for f in ["call(", "obj(", "str(", "num(", "date_bits("] {
        for (i, _) in code.match_indices(f) {
            let before = code[..i].chars().last().unwrap_or(' ');
            if before.is_alphanumeric() || before == '_' {
                continue;
            }
            let args = &code[i + f.len()..];
            let Some(comma) = args.find(',') else {
                continue;
            };
            let second = args[comma + 1..].trim_start();
            let end = second.find([',', ')']).unwrap_or(second.len());
            out.push(second[..end].trim().to_string());
        }
    }
    out
}

/// The helpers call members by literal names only, the shared part's functions pass a name on.
#[test]
fn helpers_call_literal_members() {
    assert!(member_names(&c_code(H_READ)).len() >= 8);
    for (file, src) in [
        ("s7com.h", H_COMMON),
        ("s7read.c", H_READ),
        ("s7write.c", H_WRITE),
    ] {
        for name in member_names(&c_code(src)) {
            let ok = name.starts_with("L\"")
                || (file == "s7com.h" && name == "name")
                || name.starts_with("IDispatch *")
                || name.starts_with("const wchar_t");
            assert!(ok, "{file}: a member called by a computed name: {name}");
        }
    }
}

/// The read helper and the shared part change nothing: no member that modifies a project.
/// (`Export` is read-only `S7Source.Export(file)`, `GenerateSource` is read-only.)
#[test]
fn read_helper_is_read_only() {
    let code = c_code(&format!("{H_COMMON}\n{H_READ}"));
    for verb in [
        "Add", "Remove", "Compile", "Import", "Save", "Delete", "Copy", "Edit", "Rename", "Create",
    ] {
        assert!(
            !code.contains(&format!("L\"{verb}")),
            "the read helper calls {verb}"
        );
    }
    assert!(!code.contains("UnattendedServerMode"));
    assert!(code.contains("L\"GenerateSource\""));
    assert!(code.contains("L\"Export\""));
    assert!(!H_READ.contains("#include \"s7write"));
}

/// The write helper adds and compiles one source, adds the project to the list only when it is
/// missing, removes only its own source (or the replaced source before Add), and leaves
/// UnattendedServerMode alone.
#[test]
fn write_helper_limits() {
    let code = c_code(H_WRITE);
    assert!(!code.contains("UnattendedServerMode"));
    // REMOVE goes through drop_own, the only Remove, before anything is compiled
    let remove = code.find("if (is_remove) {").unwrap();
    assert!(code[remove..].starts_with("if (is_remove) {\n    if (!drop_own(src))"));
    assert!(remove < code.find("L\"Compile\"").unwrap());
    // write_stub's argument turns the precheck off, and only it
    assert!(code.contains(&format!("wcscmp(argv[8], L\"{NO_PRECHECK}\")")));
    assert!(code.contains("if (!is_source && precheck)"));
    assert_eq!(
        code.matches("L\"Add\"").count(),
        2,
        "Projects.Add and Sources.Add"
    );
    let guard = code.find("if (hits.n == 0)").unwrap();
    let first_add = code.find("L\"Add\"").unwrap();
    let program = code.find("L\"Programs\"").unwrap();
    assert!(
        guard < first_add && first_add < program,
        "Projects.Add outside the missing-project branch"
    );
    assert_eq!(code.matches("L\"Remove\"").count(), 1);
    let remove = code.find("L\"Remove\"").unwrap();
    let own = code.find("static int drop_own").unwrap();
    assert!(
        own < remove && remove < code.find("int wmain").unwrap(),
        "Remove outside drop_own"
    );
    assert!(code[own..remove].contains("if (wcscmp(nm, g_source)) continue;"));
    assert!(
        code.contains("L\"s7sync_\""),
        "non-SOURCE writes require s7sync_ prefix"
    );
    assert_eq!(code.matches("L\"Compile\"").count(), 1);
    // SymbolTable.Import once, in import_symbols, reached only for BLOCK "SYMBOLS"
    assert_eq!(code.matches("L\"Import\"").count(), 1);
    let import = code.find("L\"Import\"").unwrap();
    let symbols = code.find("static void import_symbols").unwrap();
    assert!(symbols < import && import < code.find("int wmain").unwrap());
    assert!(code[symbols..import].contains("L\"SymbolTable\""));
    assert!(code.contains("if (!wcscmp(block, L\"SYMBOLS\")) import_symbols(pr, file, argv[7]);"));
    assert!(code.contains("if (flag != 1 && flag != 2) finish(0"));
    for verb in ["Delete", "Save", "Rename", "Edit"] {
        assert!(
            !code.contains(&format!("L\"{verb}")),
            "the write helper calls {verb}"
        );
    }
    // Copy once, in copy_block (the COPY verb), after main: only a block into this program
    assert_eq!(code.matches("L\"Copy\"").count(), 1);
    let copy = code.find("L\"Copy\"").unwrap();
    let body = code.rfind("static void copy_block").unwrap();
    assert!(code.find("int wmain").unwrap() < body && body < copy);
    assert!(code[body..copy].contains("blocks_of(pr, pname)"));
    assert!(code.find("precheck").unwrap() < code.rfind("L\"Add\"").unwrap());
    assert!(code.contains("if (!drop_own(src))"));
    // after every compile, a block's or a source's: its errors read from the window holding
    // the source, that window closed, then the block's temporary source removed (dlib)
    let main = code.find("int wmain").unwrap();
    let compile = code.find("L\"Compile\"").unwrap();
    let capture = main + code[main..].find("capture_compile_output();").unwrap();
    let close = main + code[main..].find("close_leftover(&editors);").unwrap();
    let drop = main + code[main..].rfind("if (!drop_own(src))").unwrap();
    assert!(compile < capture && capture < close && close < drop);
    assert!(!code[capture..close].contains("if (is_source)"));
    assert!(code.contains("if (!ends_with_ci(file, L\".scl\")) { g_editor = L\"S7kafapx.exe\";"));
    assert!(code.contains(
        "if (h != s->frame && (pid != s->pid || wcscmp(cls, L\"#32770\"))) return TRUE;"
    ));
    // the editor closed only when this Compile() started it, by its window, never killed
    assert!(code.contains("if (has_pid(before, pid)) continue;"));
    assert!(!code.contains("TerminateProcess"));
}

#[test]
fn helper_arguments() {
    let p = ProgramRef {
        name: "S7 Program".into(),
        parent: "CPU314".into(),
    };
    let w = write_args(&plant(), r"C:\o", &p, "FC5", r"C:\t\FC5.awl", "s7sync_FC5");
    assert_eq!(
        w,
        [
            r"D:\S7\plant",
            r"C:\o",
            "S7 Program",
            "CPU314",
            "FC5",
            r"C:\t\FC5.awl",
            "s7sync_FC5"
        ]
    );
    let ws = write_args(&plant(), r"C:\o", &p, "SOURCE", r"C:\t\main.scl", "main");
    assert_eq!(
        ws,
        [
            r"D:\S7\plant",
            r"C:\o",
            "S7 Program",
            "CPU314",
            "SOURCE",
            r"C:\t\main.scl",
            "main"
        ]
    );
    let only = [
        Wanted::block(p.clone(), "FC5"),
        Wanted::source(p.clone(), "main"),
        Wanted::symbols(p),
    ];
    assert_eq!(
        read_args(&plant(), "o", &only_list(&only)),
        [
            r"D:\S7\plant",
            "o",
            "S7 Program|CPU314|FC5;S7 Program|CPU314|S:main;S7 Program|CPU314|Y:"
        ]
    );
    let setup = ComSetup {
        helpers: Some(PathBuf::from("/nonexistent")),
        ..Default::default()
    };
    assert!(setup.helper(READ_HELPER).is_none());
    assert!(
        setup
            .describe()
            .contains("missing: s7read32.exe s7write32.exe")
    );
}

#[test]
fn index_and_meta() {
    let text = "P\t0\tS7 Program\tCPU314\r\nB\t0\tFC5\tMotor\tok\tC:\\g\\0-FC5.awl\nB\t0\tFB2\t\terror\tE_FAIL\nS\t0\tdrive\tscl\tok\tC:\\g\\0-src-1.scl\n";
    let g = parse_index(text).unwrap();
    assert_eq!(
        g.programs,
        vec![ProgramRef {
            name: "S7 Program".into(),
            parent: "CPU314".into()
        }]
    );
    assert_eq!(g.blocks[0].symbol.as_deref(), Some("Motor"));
    assert_eq!(g.blocks[0].result, Ok(PathBuf::from(r"C:\g\0-FC5.awl")));
    assert_eq!(g.blocks[1].result, Err("E_FAIL".into()));
    assert_eq!(g.sources[0].name, "drive");
    assert_eq!(g.sources[0].kind, SourceKind::Scl);
    assert_eq!(g.sources[0].result, Ok(PathBuf::from(r"C:\g\0-src-1.scl")));
    assert!(parse_index("B\t3\tFC1\t\tok\tx").is_err());
    let y = parse_index(
        "P\t0\tS7 Program\t\nY\t0\tok\tC:\\g\\0-symbols.sdf\nY\t0\terror\tE_FAIL\tmore\n",
    )
    .unwrap();
    assert_eq!(
        y.symbols[0].result,
        Ok(PathBuf::from(r"C:\g\0-symbols.sdf"))
    );
    assert_eq!(y.symbols[1].result, Err("E_FAIL\tmore".into()));
    assert!(parse_index("Y\t1\tok\tx").is_err());
    assert!(parse_index("junk").is_err());

    let meta = "P\t0\tS7 Program\t\nBM\t0\tFB10\tMotor\tSCL\t512\t40e6000000000000\nSM\t0\tdrive\tscl\t1122310\t120\t40e6000000000001\n";
    let snap = parse_meta_index(meta).unwrap();
    assert!(snap.programs[0].blocks["FB10"].is_scl);
    assert_eq!(snap.programs[0].sources["drive"].kind, SourceKind::Scl);
    assert_eq!(
        snap.programs[0]
            .symbol_to_block
            .get("motor")
            .map(String::as_str),
        Some("FB10")
    );
}

#[test]
fn only_lists() {
    let w = |n: &str, p: &str, b: &str| {
        Wanted::block(
            ProgramRef {
                name: n.into(),
                parent: p.into(),
            },
            b,
        )
    };
    let ws = |n: &str, p: &str, s: &str| {
        Wanted::source(
            ProgramRef {
                name: n.into(),
                parent: p.into(),
            },
            s,
        )
    };
    assert_eq!(
        only_list(&[w("S7 Program", "CPU314", "FC5"), ws("a|b", "", "main")]),
        "S7 Program|CPU314|FC5;a_b||S:main"
    );
}

#[test]
fn outcomes() {
    assert_eq!(
        outcome(Some(0), "x\nOK 3 blocks\n", ""),
        Ok("3 blocks".into())
    );
    assert_eq!(
        outcome(Some(1), "FAIL no project\r\n", ""),
        Err("no project".into())
    );
    assert_eq!(outcome(Some(0), "FAIL late\n", ""), Err("late".into()));
    let e = outcome(Some(1), "", "Boom").unwrap_err();
    assert_eq!(
        e,
        "the STEP 7 helper ended with exit code 1 and no answer: Boom"
    );
    assert!(outcome(None, "OK x", "").is_err());
}

#[test]
fn parses_real_scl_error_pane() {
    // The SCL editor's error pane after compiling batch003 on the VM (vmtest3), item texts as read
    // through the owner-drawn ListBox's item data.
    let pane = "\
Translate: plant\\SIMATIC S7-300 (english)\\CPU314\\S7 Program\\Sources Files\\batch003
Block: FC205
Block: FC269
Block: FC270
E: L 01656 C 00028: Non-existent identifier.
E: L 01656 S 00036: Too many closing comment brackets.
E: L 01657 C 00001: Unknown statement.
W: Code generator not called because of an error.
Block: FC272
";
    let at = |l, c, m: &str| CompileError {
        line: Some(l),
        column: Some(c),
        message: m.into(),
        block: Some("FC270".into()),
    };
    assert_eq!(
        parse_compile_errors(pane),
        vec![
            at(1656, 28, "Non-existent identifier."),
            at(1656, 36, "Too many closing comment brackets."),
            at(1657, 1, "Unknown statement."),
        ]
    );
    assert_eq!(
        parse_compile_errors(pane)[0].format_short(),
        "FC270 L1656:C28: Non-existent identifier."
    );
}

#[test]
fn parses_real_stl_error_pane() {
    // S7kafapx's error pane after compiling a broken 10_07_udt_line.awl on the VM (vmtest3).
    let pane = "\
Compile: plant\\SIMATIC S7-300 (english)\\CPU314\\S7 Program\\Sources Files\\10_07_udt_line
E Ln 000004 Col 001: Invalid declaration for symbol id.
E Ln 000004 Col 009: Type conflict for INTT.
E Ln 000004 Col 009: Symbol INTT not found in symbol table.
Compiler result: 3 Error(s), 0 Warning(s)
";
    let at = |l, c, m: &str| CompileError {
        line: Some(l),
        column: Some(c),
        message: m.into(),
        block: None,
    };
    assert_eq!(
        parse_compile_errors(pane),
        vec![
            at(4, 1, "Invalid declaration for symbol id."),
            at(4, 9, "Type conflict for INTT."),
            at(4, 9, "Symbol INTT not found in symbol table."),
        ]
    );
    assert!(
        parse_compile_errors("Compile: x\nCompiler result: 0 Error(s), 0 Warning(s)\n").is_empty()
    );
}

/// A pane still showing an earlier compile (VM, dconf: the library block's source s7sync_FC1
/// failed and its window stayed; FC1998 compiled without a window) gives no errors to another
/// source; the source's own section does.
#[test]
fn errors_of_the_source_written() {
    let stale = "\
Compile: orc\\SIMATIC S7-300 (english)\\CPU314\\S7 Program\\Sources Files\\s7sync_FC1
E Ln 000007 Col 001: Keyword STANDARD not permitted.
Compiler result: 1 Error(s), 0 Warning(s)
";
    let rows: [(&str, &str, usize); 5] = [
        (stale, "s7sync_FC1998", 0),
        (stale, "s7sync_FC1", 1),
        (stale, "S7SYNC_fc1", 1),
        (
            "E Ln 000004 Col 001: Invalid declaration.\n",
            "s7sync_FC2",
            1,
        ),
        (
            "Translate: p\\S7 Program\\Sources Files\\main\nBlock: FC5\nE: L 00002 C 00001: Unknown statement.\nTranslate: p\\S7 Program\\Sources Files\\other\nE: L 00009 C 00003: x\n",
            "main",
            1,
        ),
    ];
    for (pane, source, n) in rows {
        assert_eq!(
            parse_compile_errors(&own_compile(pane, source)).len(),
            n,
            "{source}"
        );
    }
    let dir = std::env::temp_dir().join(format!("s7daemon-co-{}", crate::util::unique()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(COMPILE_OUTPUT_FILE), stale).unwrap();
    std::fs::write(dir.join(COMPILE_OUTPUT_ERROR_FILE), "no pane").unwrap();
    assert!(read_compile_errors(&dir, "s7sync_FC1998").is_empty());
    assert_eq!(read_compile_errors(&dir, "s7sync_FC1").len(), 1);
    assert_eq!(read_compile_pane_error(&dir).as_deref(), Some("no pane"));
    clear_compile_output(&dir).unwrap();
    clear_compile_output(&dir).unwrap();
    assert!(read_compile_errors(&dir, "s7sync_FC1").is_empty());
    assert_eq!(read_compile_pane_error(&dir), None);
    std::fs::write(
        dir.join(COMPILE_OUTPUT_ERROR_FILE),
        b"steps are cp1252: \xe9\r\n",
    )
    .unwrap();
    let lines = source_lines(&dir.join(COMPILE_OUTPUT_ERROR_FILE));
    assert_eq!(source_line(&lines, 1), Some("steps are cp1252: \u{e9}"));
    assert_eq!(source_line(&lines, 2), None);
    assert_eq!(source_line(&lines, 0), None);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn parses_compile_error_formats() {
    assert!(parse_compile_errors(
        "Translate: plant\\S7 Program\\Sources Files\\90_03_obs\nBlock: OB35\nResult: 0 Errors, 0 Warning(s)\n"
    )
    .is_empty());

    let scl = "\
Translate: plant\\S7 Program\\Sources Files\\90_03_obs
E: L 00012 C 00005: ';' expected
W: L 00020 C 00001: unused variable
F: Z 00044 S 00002: Unbekannter Bezeichner
E: Block OB35 could not be created
Result: 3 Errors, 1 Warning(s)
";
    let errs = parse_compile_errors(scl);
    assert_eq!(
        errs,
        vec![
            CompileError {
                line: Some(12),
                column: Some(5),
                message: "';' expected".into(),
                block: None
            },
            CompileError {
                line: Some(44),
                column: Some(2),
                message: "Unbekannter Bezeichner".into(),
                block: None
            },
            CompileError {
                line: None,
                column: None,
                message: "Block OB35 could not be created".into(),
                block: None
            },
        ]
    );

    let lv = "Line 7, Col 3: Invalid data type\nE\tLine 9:\tMissing END_IF\n";
    let errs2 = parse_compile_errors(lv);
    assert_eq!(
        errs2,
        vec![
            CompileError {
                line: Some(7),
                column: Some(3),
                message: "Invalid data type".into(),
                block: None
            },
            CompileError {
                line: Some(9),
                column: None,
                message: "Missing END_IF".into(),
                block: None
            },
        ]
    );

    let unknown = "Something went wrong\nResult: 1 Error(s), 0 Warning(s)\n";
    assert_eq!(
        parse_compile_errors(unknown),
        vec![CompileError {
            line: None,
            column: None,
            message: "Something went wrong".into(),
            block: None
        }]
    );
}
