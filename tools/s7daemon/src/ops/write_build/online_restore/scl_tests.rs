use super::*;
use crate::blocks::decode_cp1252;

fn syms() -> BTreeMap<String, String> {
    BTreeMap::new()
}

fn multi(eol: &str, pragma: bool) -> Vec<u8> {
    let opt = if pragma {
        format!("{{Scl_OptimizeObjectCode:='y'; Scl_CreateDebugInfo:='n'}}{eol}")
    } else {
        String::new()
    };
    format!(
        "// header comment{eol}{opt}FUNCTION FC 1 : VOID{eol}TITLE =First{eol}BEGIN{eol}  x := 1;{eol}END_FUNCTION{eol}{eol}// between{eol}{opt}FUNCTION FC 2 : VOID{eol}TITLE =Second{eol}BEGIN{eol}  y := 2;{eol}END_FUNCTION{eol}{eol}// tail{eol}{opt}DATA_BLOCK DB 3{eol}BEGIN{eol}END_DATA_BLOCK{eol}"
    )
    .into_bytes()
}

fn units(bytes: &[u8]) -> Vec<Vec<u8>> {
    split_source(bytes)
        .units
        .into_iter()
        .map(|u| u.source)
        .collect()
}

fn new_body() -> &'static str {
    "FUNCTION FC 2 : VOID\nTITLE =Second changed\nBEGIN\n  y := 3;\nEND_FUNCTION\n"
}

#[test]
fn replacement_keeps_other_blocks_comments_and_bytes() {
    let orig = multi("\n", true);
    let before = units(&orig);
    let opt = option_line(Options::default());
    let out = replace_scl_fragment(&orig, "FC2", &opt, new_body(), &syms()).unwrap();
    let after = units(&out);
    assert_eq!(after.len(), 3);
    assert_eq!(after[0], before[0]);
    assert_eq!(after[2], before[2]);
    assert!(String::from_utf8_lossy(&after[1]).contains("y := 3;"));
    let text = String::from_utf8_lossy(&out);
    assert!(text.starts_with(
        "// header comment\n{Scl_OptimizeObjectCode:='y'; Scl_CreateDebugInfo:='n'}\nFUNCTION FC 1"
    ));
    assert!(text.contains(&format!("// between\n{opt}\nFUNCTION FC 2")));
    assert!(text.contains(
        "// tail\n{Scl_OptimizeObjectCode:='y'; Scl_CreateDebugInfo:='n'}\nDATA_BLOCK DB 3"
    ));
}

#[test]
fn a_different_option_line_replaces_the_own_line_and_restores_it_before_the_next_unit() {
    let old = "{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}";
    let raw = format!(
        "{old}\r\nFUNCTION FC 10 : VOID\r\nBEGIN\r\n  NOP 0;\r\nEND_FUNCTION\r\n// comment FC 20\r\nFUNCTION FC 20 : VOID\r\nBEGIN\r\n  NOP 0;\r\nEND_FUNCTION\r\n"
    )
    .into_bytes();
    let opt = option_line(Options::default());
    let body = "FUNCTION FC 10 : VOID\nBEGIN\n  SET;\nEND_FUNCTION\n";
    let (out, leaked) = replace_scl_fragment_with_info(&raw, "FC10", &opt, body, &syms()).unwrap();
    assert!(leaked.is_empty(), "{leaked:?}");
    let text = decode_cp1252(&out);
    let expected = format!(
        "{opt}\r\nFUNCTION FC 10 : VOID\r\nBEGIN\r\n  SET;\r\nEND_FUNCTION\r\n// comment FC 20\r\n{old}\r\nFUNCTION FC 20 : VOID\r\nBEGIN\r\n  NOP 0;\r\nEND_FUNCTION\r\n"
    );
    assert_eq!(text, expected);
    assert!(out.windows(2).any(|w| w == b"\r\n"));
    assert!(!out.windows(2).any(|w| w == b"\n\n"));
}

#[test]
fn an_option_line_above_a_comment_is_kept_and_restored_before_the_next_unit() {
    let old = "{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}";
    let raw = format!(
        "{old}\n// comment on FC 10\nFUNCTION FC 10 : VOID\nBEGIN\n  NOP 0;\nEND_FUNCTION\nFUNCTION FC 20 : VOID\nBEGIN\n  NOP 0;\nEND_FUNCTION\n"
    )
    .into_bytes();
    let opt = option_line(Options::default());
    let body = "FUNCTION FC 10 : VOID\nBEGIN\n  SET;\nEND_FUNCTION\n";
    let (out, leaked) = replace_scl_fragment_with_info(&raw, "FC10", &opt, body, &syms()).unwrap();
    assert!(leaked.is_empty(), "{leaked:?}");
    let expected = format!(
        "{old}\n// comment on FC 10\n{opt}\nFUNCTION FC 10 : VOID\nBEGIN\n  SET;\nEND_FUNCTION\n{old}\nFUNCTION FC 20 : VOID\nBEGIN\n  NOP 0;\nEND_FUNCTION\n"
    );
    assert_eq!(decode_cp1252(&out), expected);
}

#[test]
fn a_later_option_line_before_the_next_unit_needs_no_restoration() {
    let old = "{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}";
    let next = "{Scl_OptimizeObjectCode:='y'; Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='y'; Scl_CreateDebugInfo:='y'}";
    let raw = format!(
        "{old}\nFUNCTION FC 10 : VOID\nBEGIN\n  NOP 0;\nEND_FUNCTION\n{next}\nFUNCTION FC 20 : VOID\nBEGIN\n  NOP 0;\nEND_FUNCTION\n"
    )
    .into_bytes();
    let opt = option_line(Options::default());
    let body = "FUNCTION FC 10 : VOID\nBEGIN\n  SET;\nEND_FUNCTION\n";
    let (out, leaked) = replace_scl_fragment_with_info(&raw, "FC10", &opt, body, &syms()).unwrap();
    assert!(leaked.is_empty(), "{leaked:?}");
    let expected = format!(
        "{opt}\nFUNCTION FC 10 : VOID\nBEGIN\n  SET;\nEND_FUNCTION\n{next}\nFUNCTION FC 20 : VOID\nBEGIN\n  NOP 0;\nEND_FUNCTION\n"
    );
    assert_eq!(decode_cp1252(&out), expected);
}

#[test]
fn without_a_line_in_effect_a_new_line_is_inserted_and_all_reached_units_are_reported() {
    let raw = b"FUNCTION FC 10 : VOID\nBEGIN\n  NOP 0;\nEND_FUNCTION\n// comment FC 20\nFUNCTION FC 20 : VOID\nBEGIN\n  NOP 0;\nEND_FUNCTION\nFUNCTION FC 30 : VOID\nBEGIN\n  NOP 0;\nEND_FUNCTION\n".to_vec();
    let opt = option_line(Options::default());
    let body = "FUNCTION FC 10 : VOID\nBEGIN\n  SET;\nEND_FUNCTION\n";
    let (out, leaked) = replace_scl_fragment_with_info(&raw, "FC10", &opt, body, &syms()).unwrap();
    assert_eq!(leaked, ["FC20", "FC30"]);
    let expected = format!(
        "{opt}\nFUNCTION FC 10 : VOID\nBEGIN\n  SET;\nEND_FUNCTION\n// comment FC 20\nFUNCTION FC 20 : VOID\nBEGIN\n  NOP 0;\nEND_FUNCTION\nFUNCTION FC 30 : VOID\nBEGIN\n  NOP 0;\nEND_FUNCTION\n"
    );
    assert_eq!(decode_cp1252(&out), expected);
}

#[test]
fn partial_option_lines_above_are_accumulated_in_order() {
    let earlier = "{Scl_OptimizeObjectCode:='n'}";
    let nearest = "{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='n'}";
    let restored = "{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='n'}";
    let raw = format!(
        "{earlier}\n{nearest}\nFUNCTION FC 10 : VOID\nBEGIN\n  NOP 0;\nEND_FUNCTION\nFUNCTION FC 20 : VOID\nBEGIN\n  NOP 0;\nEND_FUNCTION\n"
    )
    .into_bytes();
    let opt = option_line(Options::default());
    let body = "FUNCTION FC 10 : VOID\nBEGIN\n  SET;\nEND_FUNCTION\n";
    let (out, leaked) = replace_scl_fragment_with_info(&raw, "FC10", &opt, body, &syms()).unwrap();
    assert!(leaked.is_empty(), "{leaked:?}");
    let expected = format!(
        "{earlier}\n{opt}\nFUNCTION FC 10 : VOID\nBEGIN\n  SET;\nEND_FUNCTION\n{restored}\nFUNCTION FC 20 : VOID\nBEGIN\n  NOP 0;\nEND_FUNCTION\n"
    );
    assert_eq!(decode_cp1252(&out), expected);
}

#[test]
fn accumulated_partial_lines_equal_only_when_all_four_options_are_known() {
    let earlier = "{Scl_OptimizeObjectCode:='y'}";
    let nearest = "{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='n'}";
    let raw = format!(
        "{earlier}\n{nearest}\nFUNCTION FC 10 : VOID\nBEGIN\n  NOP 0;\nEND_FUNCTION\nFUNCTION FC 20 : VOID\nBEGIN\n  NOP 0;\nEND_FUNCTION\n"
    )
    .into_bytes();
    let opt = option_line(Options::default());
    let body = "FUNCTION FC 10 : VOID\nBEGIN\n  SET;\nEND_FUNCTION\n";
    let (out, leaked) = replace_scl_fragment_with_info(&raw, "FC10", &opt, body, &syms()).unwrap();
    assert!(leaked.is_empty(), "{leaked:?}");
    let expected = format!(
        "{earlier}\n{nearest}\nFUNCTION FC 10 : VOID\nBEGIN\n  SET;\nEND_FUNCTION\nFUNCTION FC 20 : VOID\nBEGIN\n  NOP 0;\nEND_FUNCTION\n"
    );
    assert_eq!(decode_cp1252(&out), expected);
}

#[test]
fn a_partial_restore_keeps_known_options_and_reports_all_reached_units() {
    let partial = "{Scl_OptimizeObjectCode:='n'}";
    let raw = format!(
        "{partial}\nFUNCTION FC 10 : VOID\nBEGIN\n  NOP 0;\nEND_FUNCTION\nFUNCTION FC 20 : VOID\nBEGIN\n  NOP 0;\nEND_FUNCTION\nFUNCTION FC 30 : VOID\nBEGIN\n  NOP 0;\nEND_FUNCTION\n"
    )
    .into_bytes();
    let opt = option_line(Options::default());
    let body = "FUNCTION FC 10 : VOID\nBEGIN\n  SET;\nEND_FUNCTION\n";
    let (out, leaked) = replace_scl_fragment_with_info(&raw, "FC10", &opt, body, &syms()).unwrap();
    assert_eq!(leaked, ["FC20", "FC30"]);
    let expected = format!(
        "{opt}\nFUNCTION FC 10 : VOID\nBEGIN\n  SET;\nEND_FUNCTION\n{partial}\nFUNCTION FC 20 : VOID\nBEGIN\n  NOP 0;\nEND_FUNCTION\nFUNCTION FC 30 : VOID\nBEGIN\n  NOP 0;\nEND_FUNCTION\n"
    );
    assert_eq!(decode_cp1252(&out), expected);
}

#[test]
fn a_leaked_option_line_names_a_later_differing_unit() {
    let dir = std::env::temp_dir().join(format!("scl-src-test-leak-later-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let raw = b"FUNCTION FC 10 : VOID\nBEGIN\n  NOP 0;\nEND_FUNCTION\nFUNCTION FC 20 : VOID\nBEGIN\n  NOP 0;\nEND_FUNCTION\nFUNCTION FC 30 : VOID\nBEGIN\n  NOP 0;\nEND_FUNCTION\n".to_vec();
    let mut src = source();
    src.raw = raw;
    let mut runner = FakeRunner::ok();
    runner.lift = Ok(Lifted {
        text: "FUNCTION FC 10 : VOID\nBEGIN\n  SET;\nEND_FUNCTION\n".into(),
        debug_info: false,
    });
    runner.compile = Ok(vec![FakeRunner::row("FC30")]);
    let out = update_after_copy(&mut runner, setup_ctx(&dir, src, "FC10")).unwrap();
    assert_eq!(out.state, SourceState::Stale);
    assert!(
        out.detail
            .contains("the option line of FC10 also applies to FC30, which has none of its own"),
        "{}",
        out.detail
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn braces_inside_comments_and_strings_are_not_option_lines() {
    let opt = option_line(Options::default());
    let raw = b"FUNCTION FC 10 : VOID\nBEGIN\n  S := '{Scl_OptimizeObjectCode:=\x27n\x27; Scl_CreateDebugInfo:=\x27y\x27}';\nEND_FUNCTION\n// {Scl_OptimizeObjectCode:=\x27n\x27; Scl_CreateDebugInfo:=\x27y\x27}\nFUNCTION FC 20 : VOID\nBEGIN\n  NOP 0;\nEND_FUNCTION\nFUNCTION FC 30 : VOID\nBEGIN\n  NOP 0;\nEND_FUNCTION\n".to_vec();
    let body = "FUNCTION FC 20 : VOID\nBEGIN\n  SET;\nEND_FUNCTION\n";
    let (out, leaked) = replace_scl_fragment_with_info(&raw, "FC20", &opt, body, &syms()).unwrap();
    assert_eq!(leaked, ["FC30"]);
    let text = decode_cp1252(&out);
    assert!(text.starts_with("FUNCTION FC 10 : VOID"), "{text}");
    assert!(
        text.contains("S := '{Scl_OptimizeObjectCode:=\x27n\x27;"),
        "{text}"
    );
    assert!(
        text.contains(&format!(
            "// {{Scl_OptimizeObjectCode:=\x27n\x27; Scl_CreateDebugInfo:=\x27y\x27}}\n{opt}\nFUNCTION FC 20"
        )),
        "{text}"
    );
    assert!(!text.contains(&format!("{opt}\nFUNCTION FC 30")), "{text}");
}

#[test]
fn a_leaked_option_line_is_named_in_the_refusal() {
    let dir = std::env::temp_dir().join(format!("scl-src-test-leak-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let raw = b"FUNCTION FC 10 : VOID\nBEGIN\n  NOP 0;\nEND_FUNCTION\nFUNCTION FC 20 : VOID\nBEGIN\n  NOP 0;\nEND_FUNCTION\n".to_vec();
    let mut src = source();
    src.raw = raw;
    let mut runner = FakeRunner::ok();
    runner.lift = Ok(Lifted {
        text: "FUNCTION FC 10 : VOID\nBEGIN\n  SET;\nEND_FUNCTION\n".into(),
        debug_info: false,
    });
    runner.compile = Ok(vec![FakeRunner::row("FC20")]);
    let out = update_after_copy(&mut runner, setup_ctx(&dir, src, "FC10")).unwrap();
    assert_eq!(out.state, SourceState::Stale);
    assert!(
        out.detail
            .contains("the option line of FC10 also applies to FC20, which has none of its own"),
        "{}",
        out.detail
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn replacement_inserts_and_preserves_crlf_and_cp1252() {
    let mut orig = multi("\r\n", false);
    // cp1252 ä/€ in another block and a comment
    let pos = orig.windows(5).position(|w| w == b"First").unwrap();
    let mut with_bytes = orig[..pos].to_vec();
    with_bytes.extend_from_slice(b"Gr\xe4\xdfe \x80");
    with_bytes.extend_from_slice(&orig[pos..]);
    orig = with_bytes;
    let opt = option_line(Options::default());
    let body = "FUNCTION FC 1 : VOID\nTITLE =Neue Größe €\nBEGIN\n  x := 4;\nEND_FUNCTION\n";
    let out = replace_scl_fragment(&orig, "FC1", &opt, body, &syms()).unwrap();
    assert!(out.windows(2).any(|w| w == b"\r\n"));
    assert!(!out.windows(2).any(|w| w == b"\n\n"));
    assert!(out.windows(1).any(|w| w == [0x80]));
    assert!(out.windows(1).any(|w| w == [0xe9]) || out.windows(2).any(|w| w == [0xf6, 0xdf]));
    let text = decode_cp1252(&out);
    assert!(text.contains("Größe €"));
    assert!(text.contains("// between\r\n"));
    assert!(text.contains("DATA_BLOCK DB 3"));
    let after = units(&out);
    assert!(String::from_utf8_lossy(&after[1]).contains("y := 2;"));
    assert!(String::from_utf8_lossy(&after[2]).contains("END_DATA_BLOCK"));
}

#[test]
fn missing_and_duplicate_blocks_are_refused() {
    let orig = multi("\n", false);
    let opt = option_line(Options::default());
    let err = replace_scl_fragment(&orig, "FC9", &opt, "FUNCTION FC 9\nEND_FUNCTION\n", &syms())
        .unwrap_err();
    assert!(err.contains("not found"), "{err}");
    let dup =
        b"FUNCTION FC 1 : VOID\nBEGIN\nEND_FUNCTION\nFUNCTION FC 1 : VOID\nBEGIN\nEND_FUNCTION\n";
    let err = replace_scl_fragment(dup, "FC1", &opt, "FUNCTION FC 1\nEND_FUNCTION\n", &syms())
        .unwrap_err();
    assert!(err.contains("more than once"), "{err}");
}

#[test]
fn lifted_pragma_becomes_the_full_option_line_from_the_lift_report() {
    let text = "{Scl_OptimizeObjectCode:='n'; Scl_MonitorArrayLimits:='y'}\nFUNCTION FC 1 : VOID\nBEGIN\nEND_FUNCTION\n";
    let (body, opts) = lifted_body(text, true);
    assert!(body.starts_with("FUNCTION FC 1"));
    assert_eq!(
        option_line(opts),
        "{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='y'; Scl_CreateDebugInfo:='y'}"
    );
    let (_, opts) = lifted_body("FUNCTION FC 1 : VOID\nBEGIN\nEND_FUNCTION\n", false);
    assert_eq!(option_line(opts), option_line(Options::default()));
}

struct FakeRunner {
    lift: Result<Lifted, String>,
    lifts: BTreeMap<String, Result<Lifted, String>>,
    db_text: Result<String, String>,
    db_texts: BTreeMap<String, Result<String, String>>,
    compile: Result<Vec<DiffRow>, String>,
    compiles: std::collections::VecDeque<Result<Vec<DiffRow>, String>>,
    old: OldCheck,
    add: Result<(), String>,
    check: Result<(), String>,
    calls: Vec<String>,
    added: Vec<(String, Vec<u8>)>,
}

impl FakeRunner {
    fn ok() -> FakeRunner {
        FakeRunner {
            lift: Ok(Lifted {
                text: "FUNCTION FC 1 : VOID\nBEGIN\n  x := 1;\nEND_FUNCTION\n".into(),
                debug_info: false,
            }),
            lifts: BTreeMap::new(),
            db_text: Ok(String::new()),
            db_texts: BTreeMap::new(),
            compile: Ok(Vec::new()),
            compiles: std::collections::VecDeque::new(),
            old: OldCheck::default(),
            add: Ok(()),
            check: Ok(()),
            calls: Vec::new(),
            added: Vec::new(),
        }
    }
    fn row(block: &str) -> DiffRow {
        DiffRow {
            block: block.into(),
            status: "differs".into(),
            differs: vec!["MC5CODE".into()],
        }
    }
    fn lift_text(&mut self, block: &str, text: &str) {
        self.lifts.insert(
            block.to_string(),
            Ok(Lifted {
                text: text.into(),
                debug_info: false,
            }),
        );
    }
}

impl Runner for FakeRunner {
    fn lift(&mut self, _: &Path, block: &str, _: &Path) -> Result<Lifted, String> {
        self.calls.push(format!("lift {block}"));
        self.lifts
            .get(block)
            .cloned()
            .unwrap_or_else(|| self.lift.clone())
    }
    fn db_text(&mut self, _: &Path, _: Option<&str>, block: &str) -> Result<String, String> {
        self.calls.push(format!("db text {block}"));
        self.db_texts
            .get(block)
            .cloned()
            .unwrap_or_else(|| self.db_text.clone())
    }
    fn compile_check(
        &mut self,
        req: &CompileRequest<'_>,
        progress: &mut dyn FnMut(&str),
    ) -> Result<Vec<DiffRow>, String> {
        self.calls.push(format!("compile {}", req.source_name));
        progress("compiling in scratch…");
        progress("comparing with CPU…");
        let bytes = std::fs::read(req.staged).unwrap();
        self.added
            .push((format!("staged {}", req.source_name), bytes));
        self.compiles
            .pop_front()
            .unwrap_or_else(|| self.compile.clone())
    }
    fn compile_old(
        &mut self,
        req: &CompileRequest<'_>,
        _: &mut dyn FnMut(&str),
    ) -> Result<OldCheck, String> {
        self.calls.push(format!("compile old {}", req.source_name));
        Ok(self.old.clone())
    }
    fn add_source(
        &mut self,
        _: &ProgramRef,
        name: &str,
        file: &Path,
        _: &Path,
    ) -> Result<(), String> {
        self.calls.push(format!("add {name}"));
        let bytes = std::fs::read(file).unwrap_or_default();
        self.added.push((name.to_string(), bytes));
        self.add.clone()
    }
    fn check_source(
        &mut self,
        _: &Path,
        _: &ProgramRef,
        name: &str,
        _: &Path,
    ) -> Result<(), String> {
        self.calls.push(format!("check {name}"));
        self.check.clone()
    }
}

fn setup_ctx<'a>(dir: &'a Path, src: SourceRef, block: &'a str) -> SclUpdate<'a> {
    let program = Box::leak(Box::new(ProgramRef {
        name: "S7 Program".into(),
        parent: "".into(),
    }));
    let symbols = Box::leak(Box::new(BTreeMap::new()));
    let before_in_step = Box::leak(Box::new(std::collections::BTreeSet::new()));
    let progress = Box::leak(Box::new(|_: &str| {}));
    setup(dir, program, symbols, before_in_step, progress, src, block)
}

fn source() -> SourceRef {
    SourceRef {
        name: "pump".into(),
        kind: SourceKind::Scl,
        file_name: "pump.scl".into(),
        raw: b"FUNCTION FC 1 : VOID\nBEGIN\n  x := 2;\nEND_FUNCTION\n".to_vec(),
    }
}

fn setup<'a>(
    dir: &'a Path,
    program: &'a ProgramRef,
    symbols: &'a BTreeMap<String, String>,
    before_in_step: &'a std::collections::BTreeSet<String>,
    progress: &'a mut dyn FnMut(&str),
    src: SourceRef,
    block: &'a str,
) -> SclUpdate<'a> {
    SclUpdate {
        project_dir: Path::new("/tmp/project"),
        program,
        block,
        source: src,
        symbols,
        scratch: Path::new("/tmp/scratch"),
        scratch_program: program,
        before_in_step,
        out: dir,
        progress,
        linked_keeps: None,
    }
}

#[test]
fn a_db_source_fragment_comes_from_the_db_text_route_without_a_pragma() {
    let dir = std::env::temp_dir().join(format!("scl-src-test-db-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let raw = b"// globals\nDATA_BLOCK DB 1\n  STRUCT\n    a : INT;\n  END_STRUCT;\nBEGIN\nEND_DATA_BLOCK\n\nDATA_BLOCK DB 2\n  STRUCT\n    b : BOOL;\n  END_STRUCT;\nBEGIN\nEND_DATA_BLOCK\n".to_vec();
    let mut src = source();
    src.raw = raw;
    let mut runner = FakeRunner::ok();
    runner.db_text = Ok("DATA_BLOCK DB 1\nTITLE =\n  STRUCT \t\n   STAT0 : INT ;\t\n  END_STRUCT ;\t\nBEGIN\n   STAT0 := 5;\nEND_DATA_BLOCK\n".into());
    let out = update_after_copy(&mut runner, setup_ctx(&dir, src, "DB1")).unwrap();
    assert_eq!(out.state, SourceState::Match, "{}", out.detail);
    assert!(runner.calls.contains(&"db text DB1".to_string()));
    assert!(!runner.calls.iter().any(|c| c.starts_with("lift ")));
    let written = &runner.added.iter().find(|(n, _)| n == "pump").unwrap().1;
    let text = String::from_utf8_lossy(written);
    assert!(text.contains("STAT0 : INT"), "{text}");
    assert!(!text.contains("Scl_OptimizeObjectCode"), "{text}");
    assert!(text.contains("DATA_BLOCK DB 2"), "{text}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn pipeline_lift_failure_marks_stale_and_does_not_touch_source() {
    let dir = std::env::temp_dir().join(format!("scl-src-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut runner = FakeRunner::ok();
    runner.lift = Err("not liftable".into());
    let out = update_after_copy(&mut runner, setup_ctx(&dir, source(), "FC1")).unwrap();
    assert_eq!(out.state, SourceState::Stale);
    assert_eq!(out.detail, "cannot reconstruct: not liftable");
    assert!(!out.updated);
    assert_eq!(runner.calls, ["lift FC1"]);
    assert!(runner.added.is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn pipeline_compile_difference_marks_stale_and_does_not_write_project_source() {
    let dir = std::env::temp_dir().join(format!("scl-src-test2-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut runner = FakeRunner::ok();
    runner.compile = Err("FC1 differs (code)".into());
    let out = update_after_copy(&mut runner, setup_ctx(&dir, source(), "FC1")).unwrap();
    assert_eq!(out.state, SourceState::Stale);
    assert_eq!(out.detail, "recompile differs: FC1 differs (code)");
    assert!(!runner.calls.iter().any(|c| c.starts_with("add ")));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn pipeline_equal_writes_the_replaced_source_and_checks_it() {
    let dir = std::env::temp_dir().join(format!("scl-src-test3-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut runner = FakeRunner::ok();
    runner.lift = Ok(Lifted {
        text: "{Scl_CreateDebugInfo:='y'}\nFUNCTION FC 1 : VOID\nBEGIN\n  x := 3;\nEND_FUNCTION\n"
            .into(),
        debug_info: true,
    });
    let out = update_after_copy(&mut runner, setup_ctx(&dir, source(), "FC1")).unwrap();
    assert_eq!(out.state, SourceState::Match);
    assert!(out.updated);
    assert!(runner.calls.contains(&"check pump".to_string()));
    let written = &runner.added.iter().find(|(n, _)| n == "pump").unwrap().1;
    let text = String::from_utf8_lossy(written);
    assert!(text.starts_with("{Scl_OptimizeObjectCode:='y'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}\nFUNCTION FC 1"));
    assert!(text.contains("x := 3;"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn pipeline_multi_block_scl_compiles_and_compares_every_block() {
    let dir = std::env::temp_dir().join(format!("scl-src-test4-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let raw = b"FUNCTION FC 1 : VOID\nBEGIN\n  x := 2;\nEND_FUNCTION\n\nFUNCTION_BLOCK FB 2\nBEGIN\n  y := 1;\nEND_FUNCTION_BLOCK\n".to_vec();
    let mut src = source();
    src.raw = raw;
    let mut runner = FakeRunner::ok();
    runner.lift = Ok(Lifted {
        text: "FUNCTION FC 1 : VOID\nBEGIN\n  x := 1;\nEND_FUNCTION\n".into(),
        debug_info: false,
    });
    let out = update_after_copy(&mut runner, setup_ctx(&dir, src, "FC1")).unwrap();
    assert_eq!(out.state, SourceState::Match);
    let written = &runner.added.iter().find(|(n, _)| n == "pump").unwrap().1;
    let text = String::from_utf8_lossy(written);
    assert!(text.contains("FUNCTION FC 1"));
    assert!(text.contains("FUNCTION_BLOCK FB 2"));
    assert!(text.contains("y := 1;"));
    let _ = std::fs::remove_dir_all(&dir);
}

fn two_block_source() -> SourceRef {
    let raw = b"FUNCTION FC 1 : VOID\nBEGIN\n  x := 2;\nEND_FUNCTION\n\nFUNCTION_BLOCK FB 2\nBEGIN\n  y := 1;\nEND_FUNCTION_BLOCK\n".to_vec();
    let mut src = source();
    src.raw = raw;
    src
}

#[test]
fn a_block_already_stale_before_the_take_does_not_refuse_the_update() {
    let dir = std::env::temp_dir().join(format!("scl-src-test-stale-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let src = two_block_source();
    let mut runner = FakeRunner::ok();
    runner.compile = Ok(vec![FakeRunner::row("FB2")]);
    runner.old = OldCheck {
        old_vs_project: vec![FakeRunner::row("FB2")],
        old_vs_new: Vec::new(),
    };
    runner.lift = Ok(Lifted {
        text: "FUNCTION FC 1 : VOID\nBEGIN\n  x := 1;\nEND_FUNCTION\n".into(),
        debug_info: false,
    });
    let out = update_after_copy(&mut runner, setup_ctx(&dir, src, "FC1")).unwrap();
    assert_eq!(out.state, SourceState::Match, "{}", out.detail);
    assert!(out.updated);
    assert!(out.detail.contains("FB2"), "{}", out.detail);
    assert!(out.detail.contains("stale"), "{}", out.detail);
    assert!(runner.calls.contains(&"compile old pump".to_string()));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_healthy_neighbour_changed_by_the_update_refuses_it() {
    let dir = std::env::temp_dir().join(format!("scl-src-test-neigh-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let src = two_block_source();
    let mut runner = FakeRunner::ok();
    runner.compile = Ok(vec![FakeRunner::row("FB2")]);
    runner.old = OldCheck {
        old_vs_project: Vec::new(),
        old_vs_new: vec![FakeRunner::row("FB2")],
    };
    let out = update_after_copy(&mut runner, setup_ctx(&dir, src, "FC1")).unwrap();
    assert_eq!(out.state, SourceState::Stale);
    assert!(out.detail.contains("FB2"), "{}", out.detail);
    assert!(!runner.calls.iter().any(|c| c.starts_with("add ")));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_block_stale_before_but_changed_by_the_update_refuses_it() {
    let dir = std::env::temp_dir().join(format!("scl-src-test-chg-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let src = two_block_source();
    let mut runner = FakeRunner::ok();
    runner.compile = Ok(vec![FakeRunner::row("FB2")]);
    runner.old = OldCheck {
        old_vs_project: vec![FakeRunner::row("FB2")],
        old_vs_new: vec![FakeRunner::row("FB2")],
    };
    let out = update_after_copy(&mut runner, setup_ctx(&dir, src, "FC1")).unwrap();
    assert_eq!(out.state, SourceState::Stale);
    assert!(out.detail.contains("FB2"), "{}", out.detail);
    assert!(!runner.calls.iter().any(|c| c.starts_with("add ")));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_differing_taken_block_refuses_the_update() {
    let dir = std::env::temp_dir().join(format!("scl-src-test-self-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut runner = FakeRunner::ok();
    runner.compile = Ok(vec![FakeRunner::row("FC1")]);
    let out = update_after_copy(&mut runner, setup_ctx(&dir, source(), "FC1")).unwrap();
    assert_eq!(out.state, SourceState::Stale);
    assert!(out.detail.contains("FC1"), "{}", out.detail);
    assert!(!runner.calls.contains(&"compile old pump".to_string()));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_equal_recompile_runs_no_old_compile() {
    let dir = std::env::temp_dir().join(format!("scl-src-test-noold-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut runner = FakeRunner::ok();
    let out = update_after_copy(&mut runner, setup_ctx(&dir, two_block_source(), "FC1")).unwrap();
    assert_eq!(out.state, SourceState::Match);
    assert!(!runner.calls.contains(&"compile old pump".to_string()));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn pipeline_check_failure_restores_the_source_from_its_backup() {
    let dir = std::env::temp_dir().join(format!("scl-src-test5-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let src = source();
    let original = src.raw.clone();
    let mut runner = FakeRunner::ok();
    runner.check = Err("0 line(s) apart?".into());
    let err = update_after_copy(&mut runner, setup_ctx(&dir, src, "FC1")).unwrap_err();
    assert!(err.contains("checking source pump.scl"), "{err}");
    assert!(err.contains("source restored from backup"), "{err}");
    let added: Vec<_> = runner.added.iter().filter(|(n, _)| n == "pump").collect();
    assert_eq!(added.len(), 2);
    assert_eq!(added[1].1, original);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn pipeline_reports_lift_compile_compare_and_write_phases() {
    let dir = std::env::temp_dir().join(format!("scl-src-test6-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let program = ProgramRef {
        name: "S7 Program".into(),
        parent: "".into(),
    };
    let symbols = BTreeMap::new();
    let mut phases = Vec::new();
    let mut progress = |text: &str| phases.push(text.to_string());
    let mut runner = FakeRunner::ok();
    let before_in_step = std::collections::BTreeSet::new();
    let req = setup(
        &dir,
        &program,
        &symbols,
        &before_in_step,
        &mut progress,
        source(),
        "FC1",
    );
    let out = update_after_copy(&mut runner, req).unwrap();
    assert_eq!(out.state, SourceState::Match);
    assert!(phases.iter().any(|p| p.contains("reconstruct")));
    assert!(phases.iter().any(|p| p.contains("compiling in scratch")));
    assert!(phases.iter().any(|p| p.contains("comparing with CPU")));
    assert!(
        phases
            .iter()
            .any(|p| p.contains("writing source to Sources"))
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn lift_refusals_are_shown_in_readable_words() {
    let line = readable_refusal("FB203: DeclarationType { name: \"STAT39\" }");
    assert_eq!(
        line,
        "FB203: a declaration of type STAT39, not supported yet"
    );
    assert!(
        !line.contains('{') && !line.contains("DeclarationType"),
        "{line}"
    );
    let line = readable_refusal("DB1: NotScl { language: Db }");
    assert_eq!(line, "DB1: not written in SCL (Db)");
}

#[test]
fn an_ob_in_scl_is_refused_readably_without_lifting_or_writing() {
    let dir = std::env::temp_dir().join(format!("scl-src-test-ob-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let raw = b"ORGANIZATION_BLOCK OB 80\nBEGIN\nEND_ORGANIZATION_BLOCK\n".to_vec();
    let mut src = source();
    src.raw = raw;
    let mut runner = FakeRunner::ok();
    let out = update_after_copy(&mut runner, setup_ctx(&dir, src, "OB80")).unwrap();
    assert_eq!(out.state, SourceState::Stale);
    assert!(
        out.detail.contains("an OB in SCL cannot be updated"),
        "{}",
        out.detail
    );
    assert!(
        out.detail.contains("only FCs and FBs are lifted"),
        "{}",
        out.detail
    );
    assert!(!out.updated);
    assert!(runner.calls.is_empty(), "{:?}", runner.calls);
    assert!(runner.added.is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}
fn dbf(fields: &[(&str, char, usize)], rows: &[&[&[u8]]]) -> Vec<u8> {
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
}

/// A minimal project folder whose blocks can be read by `s7p_read`.
fn write_block_project(dir: &Path, blocks: &[&str]) {
    let blocks: Vec<(String, Vec<u8>, Vec<u8>)> = blocks
        .iter()
        .map(|name| ((*name).to_string(), Vec::new(), Vec::new()))
        .collect();
    write_blocks_project(dir, &blocks);
}

fn dbt(memos: &[Vec<u8>]) -> Vec<u8> {
    let mut bytes = vec![0u8; 512];
    bytes[20..22].copy_from_slice(&512u16.to_le_bytes());
    for memo in memos {
        let mut block = vec![0u8; 512];
        block[..4].copy_from_slice(&[0xff, 0xff, 0x08, 0x00]);
        block[4..8].copy_from_slice(&((memo.len() + 8) as u32).to_le_bytes());
        block[8..8 + memo.len()].copy_from_slice(memo);
        bytes.extend(block);
    }
    bytes
}

fn write_blocks_project(dir: &Path, blocks: &[(String, Vec<u8>, Vec<u8>)]) {
    let put = |rel: &str, bytes: Vec<u8>| {
        let path = dir.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    };
    let folders = dbf(&[("ID", 'N', 11), ("NAME", 'C', 24)], &[&[b"1", b"Blocks"]]);
    let programs = dbf(
        &[("ID", 'N', 11), ("NAME", 'C', 24)],
        &[&[b"1", b"S7 Program"]],
    );
    let ts = b"\x01\x02\x03\x04\x05\x06";
    let code = |b: &str| match b {
        "FC" => b"00012".as_slice(),
        "FB" => b"00014".as_slice(),
        "DB" => b"00010".as_slice(),
        _ => b"00012".as_slice(),
    };
    let mut memos: Vec<Vec<u8>> = Vec::new();
    let mut memo = |bytes: &[u8]| -> Vec<u8> {
        if bytes.is_empty() {
            Vec::new()
        } else {
            memos.push(bytes.to_vec());
            memos.len().to_string().into_bytes()
        }
    };
    let mut block_rows: Vec<Vec<Vec<u8>>> = Vec::new();
    let mut sub_rows: Vec<Vec<Vec<u8>>> = Vec::new();
    for (i, (name, code_bytes, interface)) in blocks.iter().enumerate() {
        let id = format!("{}", i + 1);
        let number = name.trim_start_matches(['F', 'B', 'C', 'D']).to_string();
        let number = format!("{number:0>5}");
        let prefix = &name[..2];
        let typ = code(prefix);
        block_rows.push(vec![
            id.as_bytes().to_vec(),
            typ.to_vec(),
            number.into_bytes(),
        ]);
        sub_rows.push(vec![
            id.as_bytes().to_vec(),
            b"00004".to_vec(),
            typ.to_vec(),
            ts.to_vec(),
            ts.to_vec(),
            b"0".to_vec(),
            memo(code_bytes),
            memo(interface),
        ]);
    }
    let block_refs: Vec<Vec<&[u8]>> = block_rows
        .iter()
        .map(|r| r.iter().map(Vec::as_slice).collect())
        .collect();
    let sub_refs: Vec<Vec<&[u8]>> = sub_rows
        .iter()
        .map(|r| r.iter().map(Vec::as_slice).collect())
        .collect();
    let block_refs: Vec<&[&[u8]]> = block_refs.iter().map(Vec::as_slice).collect();
    let sub_refs: Vec<&[&[u8]]> = sub_refs.iter().map(Vec::as_slice).collect();
    let baustein = dbf(
        &[("ID", 'N', 11), ("TYP", 'C', 5), ("NUMMER", 'C', 5)],
        &block_refs,
    );
    let subblk = dbf(
        &[
            ("OBJECTID", 'N', 11),
            ("BLKLANG", 'C', 5),
            ("SUBBLKTYP", 'C', 5),
            ("TIMESTAMP1", 'C', 6),
            ("TIMESTAMP2", 'C', 6),
            ("LOCDATALEN", 'N', 5),
            ("MC5CODE", 'M', 10),
            ("SSBPART", 'M', 10),
        ],
        &sub_refs,
    );
    let ylnk = dbf(
        &[
            ("SOT", 'N', 11),
            ("SOI", 'N', 11),
            ("TOT", 'N', 11),
            ("TOI", 'N', 11),
        ],
        &[&[b"1126401", b"100", b"1327361", b"1"]],
    );
    let symlists = dbf(
        &[("_ID", 'N', 10), ("_DBPATH", 'C', 24)],
        &[&[b"100", b"S7.001"]],
    );
    let symlist = dbf(&[("_SKZ", 'C', 24), ("_OPIEC", 'C', 12)], &[]);
    put("Plant.s7p", Vec::new());
    put("ombstx/offline/BSTCNTOF.DBF", folders);
    put("ombstx/offline/00000001/BAUSTEIN.DBF", baustein);
    put("ombstx/offline/00000001/SUBBLK.DBF", subblk);
    put("ombstx/offline/00000001/SUBBLK.DBT", dbt(&memos));
    put("hrs/S7RESOFF.DBF", programs);
    put("YDBs/YLNKLIST.DBF", ylnk);
    put("YDBs/SYMLISTS.DBF", symlists);
    put("YDBs/S7.001/SYMLIST.DBF", symlist);
}

fn ssb(entries: &[Vec<u8>]) -> Vec<u8> {
    let list_len: u16 = entries.iter().map(Vec::len).sum::<usize>() as u16;
    let mut out = vec![1, 0, 0, list_len as u8, (list_len >> 8) as u8, 0, 0];
    for entry in entries {
        out.extend(entry);
    }
    out
}

fn multi_fb(number: u16) -> Vec<u8> {
    vec![0x15, number as u8, (number >> 8) as u8, 0x11, 0x04, 0x00]
}

fn db_of_fb(number: u16) -> Vec<u8> {
    vec![0x0a, number as u8, (number >> 8) as u8, 0, 0, 0, 0]
}

fn group_blocks(names: &[&str]) -> Vec<(String, Vec<u8>, Vec<u8>)> {
    names
        .iter()
        .map(|name| {
            let kind = &name[..2];
            let (code, interface) = match *name {
                "FB202" => (vec![0x65, 0x00], ssb(&[])),
                "FB203" => (vec![0x65, 0x00], ssb(&[multi_fb(202)])),
                "FB204" => (vec![0x65, 0x00], ssb(&[multi_fb(203)])),
                "DB220" => (Vec::new(), db_of_fb(202)),
                _ if kind == "FB" => (vec![0x65, 0x00], ssb(&[])),
                _ => (Vec::new(), ssb(&[])),
            };
            ((*name).to_string(), code, interface)
        })
        .collect()
}

fn write_project_source(dir: &Path, src: &SourceRef) {
    let put = |rel: &str, bytes: Vec<u8>| {
        let path = dir.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    };
    let refs = dbf(
        &[("ID", 'N', 11), ("NAME", 'C', 24)],
        &[&[b"1", b"S7 Program"]],
    );
    let source = dbf(
        &[("ID", 'N', 11), ("NAME", 'C', 24), ("FILENAME", 'C', 12)],
        &[&[b"1", src.name.as_bytes(), src.file_name.as_bytes()]],
    );
    put("s7asrcom/S7CNTREF.DBF", refs);
    put("s7asrcom/00000001/S7CONTAI.DBF", source);
    put(
        &format!("s7asrcom/00000001/{}", src.file_name),
        src.raw.clone(),
    );
}

fn group_fixture(
    tag: &str,
    names: &[&str],
    scratch_names: &[&str],
    src: &SourceRef,
) -> (std::path::PathBuf, std::path::PathBuf, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!(
        "scl-group-{tag}-{}-{}",
        std::process::id(),
        crate::util::unique()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let project = dir.join("project");
    let scratch = dir.join("scratch");
    write_blocks_project(&project, &group_blocks(names));
    write_project_source(&project, src);
    write_blocks_project(&scratch, &group_blocks(scratch_names));
    (dir, project, scratch)
}

fn group_update<'a>(
    dir: &'a Path,
    project: &'a Path,
    scratch: &'a Path,
    src: SourceRef,
    block: &'a str,
) -> SclUpdate<'a> {
    let mut req = setup_ctx(dir, src, block);
    req.project_dir = project;
    req.scratch = scratch;
    let program = req.program;
    req.scratch_program = program;
    req
}

fn fb_text(name: &str, value: u8) -> String {
    format!("FUNCTION_BLOCK {name}\nBEGIN\n  x := {value};\nEND_FUNCTION_BLOCK\n")
}

fn configure_group_lifts(runner: &mut FakeRunner, blocks: &[(&str, u8)]) {
    for (name, value) in blocks {
        runner.lift_text(name, &fb_text(name, *value));
    }
}

fn group_source(raw: &str) -> SourceRef {
    SourceRef {
        name: "batch005".into(),
        kind: SourceKind::Scl,
        file_name: "batch005.scl".into(),
        raw: raw.as_bytes().to_vec(),
    }
}

fn group_source_text(blocks: &[&str], value: u8) -> String {
    blocks
        .iter()
        .map(|name| {
            format!("FUNCTION_BLOCK {name}\nBEGIN\n  x := {value};\nEND_FUNCTION_BLOCK\n\n")
        })
        .collect()
}

fn seed_not_updated(project: &Path, src: &SourceRef, blocks: &[&str]) {
    let program = ProgramRef {
        name: "S7 Program".into(),
        parent: String::new(),
    };
    let (actual, fps) = crate::s7p_read::block_fingerprints(project, &program).unwrap();
    let hashes = super::super::evidence::unit_hashes(&src.raw, &syms());
    for block in blocks {
        let key = block.to_ascii_uppercase();
        super::super::evidence::record_not_updated(
            project,
            &actual,
            &src.file_name,
            block,
            &hashes[&key],
            Some("old"),
            fps.get(&key).map(String::as_str),
            None,
        )
        .unwrap();
    }
}

#[test]
fn the_refusal_sequence_ends_with_one_update_of_both_fbs() {
    let source = group_source(&group_source_text(&["FB202", "FB203"], 1));
    let (dir, project, scratch) =
        group_fixture("seq", &["FB202", "FB203"], &["FB202", "FB203"], &source);
    seed_not_updated(&project, &source, &["FB202", "FB203"]);
    let mut runner = FakeRunner::ok();
    configure_group_lifts(&mut runner, &[("FB202", 2), ("FB203", 3)]);
    runner
        .compiles
        .push_back(Ok(vec![FakeRunner::row("FB203")]));
    runner.compiles.push_back(Ok(Vec::new()));
    runner.old = OldCheck {
        old_vs_project: vec![FakeRunner::row("FB203")],
        old_vs_new: vec![FakeRunner::row("FB203")],
    };
    let out = update_after_copy(
        &mut runner,
        group_update(&dir, &project, &scratch, source.clone(), "FB202"),
    )
    .unwrap();
    assert_eq!(out.state, SourceState::Match, "{}", out.detail);
    assert!(out.updated);
    assert!(out.detail.contains("(with FB203)"), "{}", out.detail);
    assert_eq!(out.with, ["FB203"]);
    let written = runner
        .added
        .iter()
        .rev()
        .find(|(name, _)| name == "batch005")
        .unwrap()
        .1
        .clone();
    let text = String::from_utf8_lossy(&written);
    assert!(text.contains("x := 2;"), "{text}");
    assert!(text.contains("x := 3;"), "{text}");
    let records = super::super::evidence::read_not_updated_for_project(&project);
    let program = ProgramRef {
        name: "S7 Program".into(),
        parent: String::new(),
    };
    assert!(!super::super::evidence::contains_not_updated(
        &records,
        &program,
        "batch005.scl",
        "FB202"
    ));
    assert!(!super::super::evidence::contains_not_updated(
        &records,
        &program,
        "batch005.scl",
        "FB203"
    ));
    let all = super::super::evidence::read_for_project(&project);
    assert!(super::super::evidence::contains(
        &all,
        &program,
        "batch005.scl",
        "FB202"
    ));
    assert!(super::super::evidence::contains(
        &all,
        &program,
        "batch005.scl",
        "FB203"
    ));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_kept_group_member_refuses_the_source_part_and_is_named() {
    let source = group_source(&group_source_text(&["FB202", "FB203"], 1));
    let (dir, project, scratch) = group_fixture(
        "kept-member",
        &["FB202", "FB203"],
        &["FB202", "FB203"],
        &source,
    );
    seed_not_updated(&project, &source, &["FB202", "FB203"]);
    let mut runner = FakeRunner::ok();
    configure_group_lifts(&mut runner, &[("FB202", 2), ("FB203", 3)]);
    runner
        .compiles
        .push_back(Ok(vec![FakeRunner::row("FB203")]));
    runner.compiles.push_back(Ok(Vec::new()));
    runner.old = OldCheck {
        old_vs_project: vec![FakeRunner::row("FB203")],
        old_vs_new: vec![FakeRunner::row("FB203")],
    };
    let keeps = crate::ops::sclb::LinkedKeeps {
        sclb: "plant.sclb".into(),
        blocks: vec![crate::ops::sclb::KeepRow {
            folder: "00000001".into(),
            block: "FB203".into(),
        }],
        why_not: None,
    };
    let mut req = group_update(&dir, &project, &scratch, source, "FB202");
    req.linked_keeps = Some(&keeps);
    let out = update_after_copy(&mut runner, req).unwrap();
    assert!(!out.updated, "the source part is refused");
    assert_eq!(out.state, SourceState::Stale);
    let expected = "FB203 is kept as the original in plant.sclb: use the restored source again (withdraw) first";
    assert!(out.detail.contains(expected), "{}", out.detail);
    assert!(out.with.is_empty());
    assert!(
        !runner.added.iter().any(|(name, _)| name == "batch005"),
        "no source written: {:?}",
        runner.added
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_group_also_works_when_the_update_starts_from_the_holder() {
    let source = group_source(&group_source_text(&["FB202", "FB203"], 1));
    let (dir, project, scratch) =
        group_fixture("holder", &["FB202", "FB203"], &["FB202", "FB203"], &source);
    seed_not_updated(&project, &source, &["FB202", "FB203"]);
    let mut runner = FakeRunner::ok();
    configure_group_lifts(&mut runner, &[("FB202", 2), ("FB203", 3)]);
    runner
        .compiles
        .push_back(Ok(vec![FakeRunner::row("FB202")]));
    runner.compiles.push_back(Ok(Vec::new()));
    runner.old = OldCheck {
        old_vs_project: vec![FakeRunner::row("FB202")],
        old_vs_new: vec![FakeRunner::row("FB202")],
    };
    let out = update_after_copy(
        &mut runner,
        group_update(&dir, &project, &scratch, source, "FB203"),
    )
    .unwrap();
    assert_eq!(out.state, SourceState::Match, "{}", out.detail);
    assert!(out.detail.contains("(with FB202)"), "{}", out.detail);
    assert_eq!(out.with, ["FB202"]);
    let written = runner
        .added
        .iter()
        .rev()
        .find(|(name, _)| name == "batch005")
        .unwrap()
        .1
        .clone();
    let text = String::from_utf8_lossy(&written);
    assert!(text.contains("x := 2;"), "{text}");
    assert!(text.contains("x := 3;"), "{text}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn three_units_in_a_chain_update_together() {
    let source = group_source(&group_source_text(&["FB202", "FB203", "FB204"], 1));
    let (dir, project, scratch) = group_fixture(
        "chain",
        &["FB202", "FB203", "FB204"],
        &["FB202", "FB203", "FB204"],
        &source,
    );
    seed_not_updated(&project, &source, &["FB202", "FB203", "FB204"]);
    let mut runner = FakeRunner::ok();
    configure_group_lifts(&mut runner, &[("FB202", 2), ("FB203", 3), ("FB204", 4)]);
    runner
        .compiles
        .push_back(Ok(vec![FakeRunner::row("FB203")]));
    runner.compiles.push_back(Ok(Vec::new()));
    runner.old = OldCheck {
        old_vs_project: vec![FakeRunner::row("FB203")],
        old_vs_new: vec![FakeRunner::row("FB203")],
    };
    let out = update_after_copy(
        &mut runner,
        group_update(&dir, &project, &scratch, source, "FB202"),
    )
    .unwrap();
    assert_eq!(out.state, SourceState::Match, "{}", out.detail);
    assert!(out.detail.contains("(with FB203, FB204)"), "{}", out.detail);
    assert_eq!(out.with, ["FB203", "FB204"]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_compile_error_from_a_neighbours_old_text_tries_the_group() {
    for (why, compiles) in [
        ("compile in scratch: FB203: X_Old is not a parameter", 2),
        ("new scratch copy: disk full", 1),
    ] {
        let source = group_source(&group_source_text(&["FB202", "FB203"], 1));
        let (dir, project, scratch) =
            group_fixture("error", &["FB202", "FB203"], &["FB202", "FB203"], &source);
        seed_not_updated(&project, &source, &["FB202", "FB203"]);
        let mut runner = FakeRunner::ok();
        configure_group_lifts(&mut runner, &[("FB202", 2), ("FB203", 3)]);
        runner.compiles.push_back(Err(why.into()));
        runner.compiles.push_back(Ok(Vec::new()));
        let out = update_after_copy(
            &mut runner,
            group_update(&dir, &project, &scratch, source, "FB202"),
        )
        .unwrap();
        assert_eq!(out.updated, compiles == 2, "{}", out.detail);
        let ran = runner
            .calls
            .iter()
            .filter(|c| c.starts_with("compile batch005"))
            .count();
        assert_eq!(ran, compiles, "{why}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[test]
fn blocks_related_only_through_an_outside_caller_are_no_group() {
    let set = |names: &[&str]| names.iter().map(|n| n.to_string()).collect::<BTreeSet<_>>();
    let edges: BTreeMap<String, BTreeSet<String>> = [
        ("OB1", set(&["FB202", "FC210"])),
        ("FC210", set(&["OB1"])),
        ("FB202", set(&["OB1", "FB203"])),
        ("FB203", set(&["FB202"])),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_string(), v))
    .collect();
    let found = reachable_blocks(&edges, &set(&["FB202"]), &set(&["FB203", "FC210"]));
    assert_eq!(found, set(&["FB202", "FB203"]));
}

#[test]
fn a_member_whose_project_block_differs_from_the_scratch_copy_stays_out() {
    let source = group_source(&group_source_text(&["FB202", "FB203"], 1));
    let (dir, project, scratch) =
        group_fixture("diff", &["FB202", "FB203"], &["FB202", "FB203"], &source);
    let mut changed = group_blocks(&["FB202", "FB203"]);
    changed[1].1 = vec![0x66, 0x00];
    write_blocks_project(&scratch, &changed);
    seed_not_updated(&project, &source, &["FB202", "FB203"]);
    let mut runner = FakeRunner::ok();
    configure_group_lifts(&mut runner, &[("FB202", 2), ("FB203", 3)]);
    runner
        .compiles
        .push_back(Ok(vec![FakeRunner::row("FB203")]));
    runner.old = OldCheck {
        old_vs_project: vec![FakeRunner::row("FB203")],
        old_vs_new: vec![FakeRunner::row("FB203")],
    };
    let out = update_after_copy(
        &mut runner,
        group_update(&dir, &project, &scratch, source, "FB202"),
    )
    .unwrap();
    assert_eq!(out.state, SourceState::Stale);
    assert!(out.detail.contains("FB203"), "{}", out.detail);
    assert_eq!(
        runner
            .calls
            .iter()
            .filter(|c| c.starts_with("compile batch005"))
            .count(),
        1
    );
    assert!(!runner.calls.contains(&"lift FB203".to_string()));
    assert!(!runner.added.iter().any(|(name, _)| name == "batch005"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_failed_group_try_writes_nothing_and_keeps_the_records() {
    let source = group_source(&group_source_text(&["FB202", "FB203"], 1));
    let (dir, project, scratch) =
        group_fixture("fail", &["FB202", "FB203"], &["FB202", "FB203"], &source);
    seed_not_updated(&project, &source, &["FB202", "FB203"]);
    let mut runner = FakeRunner::ok();
    configure_group_lifts(&mut runner, &[("FB202", 2), ("FB203", 3)]);
    runner
        .compiles
        .push_back(Ok(vec![FakeRunner::row("FB203")]));
    runner
        .compiles
        .push_back(Ok(vec![FakeRunner::row("FB203")]));
    runner.old = OldCheck {
        old_vs_project: vec![FakeRunner::row("FB203")],
        old_vs_new: vec![FakeRunner::row("FB203")],
    };
    let out = update_after_copy(
        &mut runner,
        group_update(&dir, &project, &scratch, source, "FB202"),
    )
    .unwrap();
    assert_eq!(out.state, SourceState::Stale);
    assert!(out.detail.contains("FB203"), "{}", out.detail);
    assert!(!runner.added.iter().any(|(name, _)| name == "batch005"));
    let records = super::super::evidence::read_not_updated_for_project(&project);
    let program = ProgramRef {
        name: "S7 Program".into(),
        parent: String::new(),
    };
    assert!(super::super::evidence::contains_not_updated(
        &records,
        &program,
        "batch005.scl",
        "FB202"
    ));
    assert!(super::super::evidence::contains_not_updated(
        &records,
        &program,
        "batch005.scl",
        "FB203"
    ));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_differing_non_member_refuses_the_group_and_names_the_option_line_leak() {
    let source = group_source(&group_source_text(&["FB202", "FB203", "FB204"], 1));
    let (dir, project, scratch) = group_fixture(
        "member",
        &["FB202", "FB203", "FB204"],
        &["FB202", "FB203", "FB204"],
        &source,
    );
    seed_not_updated(&project, &source, &["FB202", "FB203"]);
    let mut runner = FakeRunner::ok();
    configure_group_lifts(&mut runner, &[("FB202", 2), ("FB203", 3), ("FB204", 4)]);
    runner
        .compiles
        .push_back(Ok(vec![FakeRunner::row("FB203")]));
    runner
        .compiles
        .push_back(Ok(vec![FakeRunner::row("FB204")]));
    runner.old = OldCheck {
        old_vs_project: vec![FakeRunner::row("FB203"), FakeRunner::row("FB204")],
        old_vs_new: vec![FakeRunner::row("FB203"), FakeRunner::row("FB204")],
    };
    let out = update_after_copy(
        &mut runner,
        group_update(&dir, &project, &scratch, source, "FB202"),
    )
    .unwrap();
    assert_eq!(out.state, SourceState::Stale);
    assert!(out.detail.contains("FB204"), "{}", out.detail);
    assert!(
        out.detail
            .contains("the option line of FB202 also applies to FB204"),
        "{}",
        out.detail
    );
    assert!(!runner.added.iter().any(|(name, _)| name == "batch005"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_instance_db_can_be_a_group_member() {
    let raw = "FUNCTION_BLOCK FB202\nBEGIN\n  x := 1;\nEND_FUNCTION_BLOCK\n\nDATA_BLOCK DB220\nBEGIN\n  y := 1;\nEND_DATA_BLOCK\n";
    let source = group_source(raw);
    let (dir, project, scratch) =
        group_fixture("db", &["FB202", "DB220"], &["FB202", "DB220"], &source);
    seed_not_updated(&project, &source, &["FB202", "DB220"]);
    let mut runner = FakeRunner::ok();
    runner.lift_text("FB202", &fb_text("FB202", 2));
    runner.db_texts.insert(
        "DB220".into(),
        Ok("DATA_BLOCK DB 220\n  STRUCT\n    y : INT;\n  END_STRUCT;\nBEGIN\n  y := 2;\nEND_DATA_BLOCK\n".into()),
    );
    runner
        .compiles
        .push_back(Ok(vec![FakeRunner::row("DB220")]));
    runner.compiles.push_back(Ok(Vec::new()));
    runner.old = OldCheck {
        old_vs_project: vec![FakeRunner::row("DB220")],
        old_vs_new: vec![FakeRunner::row("DB220")],
    };
    let out = update_after_copy(
        &mut runner,
        group_update(&dir, &project, &scratch, source, "FB202"),
    )
    .unwrap();
    assert_eq!(out.state, SourceState::Match, "{}", out.detail);
    assert!(out.detail.contains("(with DB220)"), "{}", out.detail);
    assert_eq!(out.with, ["DB220"]);
    let written = runner
        .added
        .iter()
        .rev()
        .find(|(name, _)| name == "batch005")
        .unwrap()
        .1
        .clone();
    let text = String::from_utf8_lossy(&written);
    assert!(text.contains("y := 2;"), "{text}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn without_a_record_the_runner_calls_and_compile_count_stay_as_before() {
    let source = group_source(&group_source_text(&["FB202", "FB203"], 1));
    let (dir, project, scratch) =
        group_fixture("none", &["FB202", "FB203"], &["FB202", "FB203"], &source);
    let mut runner = FakeRunner::ok();
    configure_group_lifts(&mut runner, &[("FB202", 2), ("FB203", 3)]);
    runner
        .compiles
        .push_back(Ok(vec![FakeRunner::row("FB203")]));
    runner.old = OldCheck {
        old_vs_project: vec![FakeRunner::row("FB203")],
        old_vs_new: vec![FakeRunner::row("FB203")],
    };
    let out = update_after_copy(
        &mut runner,
        group_update(&dir, &project, &scratch, source, "FB202"),
    )
    .unwrap();
    assert_eq!(out.state, SourceState::Stale);
    assert_eq!(
        runner.calls,
        [
            "lift FB202".to_string(),
            "compile batch005".to_string(),
            "compile old batch005".to_string()
        ]
    );
    assert!(!runner.added.iter().any(|(name, _)| name == "batch005"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_successful_single_update_still_compiles_once() {
    let source = group_source(&group_source_text(&["FB202", "FB203"], 1));
    let (dir, project, scratch) =
        group_fixture("single", &["FB202", "FB203"], &["FB202", "FB203"], &source);
    seed_not_updated(&project, &source, &["FB202", "FB203"]);
    let mut runner = FakeRunner::ok();
    configure_group_lifts(&mut runner, &[("FB202", 2), ("FB203", 3)]);
    let out = update_after_copy(
        &mut runner,
        group_update(&dir, &project, &scratch, source, "FB202"),
    )
    .unwrap();
    assert_eq!(out.state, SourceState::Match, "{}", out.detail);
    assert!(out.with.is_empty());
    assert_eq!(
        runner
            .calls
            .iter()
            .filter(|c| c.starts_with("compile batch005"))
            .count(),
        1
    );
    assert!(!runner.calls.contains(&"lift FB203".to_string()));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_update_both_hint_needs_a_current_record_and_the_same_source() {
    let source = group_source(&group_source_text(&["FB202", "FB203"], 1));
    let (dir, project, _scratch) =
        group_fixture("hint", &["FB202", "FB203"], &["FB202", "FB203"], &source);
    let program = ProgramRef {
        name: "S7 Program".into(),
        parent: String::new(),
    };
    let su = SourceUpdate {
        state: SourceState::Stale,
        detail: "recompile differs: FB203 differs: MC5CODE".into(),
        updated: false,
        file: Some("batch005.scl".into()),
        with: Vec::new(),
    };
    assert_eq!(
        super::super::hints::next_step_after_stale(&project, Some(&program), "FB202", &su),
        None
    );
    seed_not_updated(&project, &source, &["FB202"]);
    assert_eq!(
        super::super::hints::next_step_after_stale(&project, Some(&program), "FB202", &su)
            .as_deref(),
        Some("take FB203 with Update source: it updates both")
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_successful_update_records_untouched_units_that_were_in_step() {
    let dir = std::env::temp_dir().join(format!(
        "scl-src-test-evidence-{}-{}",
        std::process::id(),
        crate::util::unique()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let project = dir.join("plant");
    write_block_project(&project, &["FC1", "FB2"]);
    let before: std::collections::BTreeSet<String> =
        ["FC1", "FB2"].into_iter().map(String::from).collect();
    let mut req = setup_ctx(&dir, two_block_source(), "FC1");
    req.project_dir = &project;
    req.before_in_step = &before;
    let mut runner = FakeRunner::ok();
    runner.lift = Ok(Lifted {
        text: "FUNCTION FC 1 : VOID\nBEGIN\n  x := 1;\nEND_FUNCTION\n".into(),
        debug_info: false,
    });
    let out = update_after_copy(&mut runner, req).unwrap();
    assert_eq!(out.state, SourceState::Match);
    let all = super::super::evidence::read_for_project(&project);
    let prog = ProgramRef {
        name: "S7 Program".into(),
        parent: String::new(),
    };
    assert!(
        super::super::evidence::contains(&all, &prog, "pump.scl", "FC1"),
        "{all:?}"
    );
    assert!(
        super::super::evidence::contains(&all, &prog, "pump.scl", "FB2"),
        "{all:?}"
    );
    let sync = std::path::PathBuf::from(format!("{}-s7sync", project.display()));
    let _ = std::fs::remove_dir_all(&sync);
    let _ = std::fs::remove_dir_all(&dir);
}
