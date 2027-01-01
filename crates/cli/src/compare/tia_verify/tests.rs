use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};

static NEXT_FIXTURE: AtomicUsize = AtomicUsize::new(0);

fn outcome_with(
    ext: &str,
    name: &str,
    build: &str,
    export: &str,
    sources: &BuildSources,
) -> BlockOutcome {
    let mut uses = Vec::new();
    let tags = TagTable::default();
    compare_block(name, build, export, ext, sources, &tags, &mut uses)
}

fn outcome_with_tags(
    ext: &str,
    name: &str,
    build: &str,
    export: &str,
    tag_table: &TagTable,
) -> BlockOutcome {
    let sources = BuildSources::new();
    let mut uses = Vec::new();
    compare_block(name, build, export, ext, &sources, tag_table, &mut uses)
}

fn outcome(ext: &str, build: &str, export: &str) -> BlockOutcome {
    let sources = BuildSources::new();
    outcome_with(ext, "FC1", build, export, &sources)
}

fn describe(outcome: &BlockOutcome) -> String {
    match outcome {
        BlockOutcome::Equal {
            automatic_tags,
            named_tags,
            ..
        } => {
            format!("equal ({named_tags} named tags, {automatic_tags} automatic tags)")
        }
        BlockOutcome::Rounded { rounded_values, .. } => {
            format!("rounded ({rounded_values} values)")
        }
        BlockOutcome::Differs { diff, .. } => format!(
            "differs at {} / {}: {}",
            diff.build_line, diff.export_line, diff.reason
        ),
    }
}

fn assert_equal(ext: &str, build: &str, export: &str) {
    let result = outcome(ext, build, export);
    match result {
        BlockOutcome::Equal { .. } => {}
        other => panic!("expected equal, got {}", describe(&other)),
    }
}

fn assert_equal_with(ext: &str, name: &str, build: &str, export: &str, sources: &BuildSources) {
    let result = outcome_with(ext, name, build, export, sources);
    match result {
        BlockOutcome::Equal { .. } => {}
        other => panic!("expected equal, got {}", describe(&other)),
    }
}

fn assert_differs(ext: &str, build: &str, export: &str) -> Diff {
    match outcome(ext, build, export) {
        BlockOutcome::Differs { diff, .. } => diff,
        other => panic!("expected differs, got {}", describe(&other)),
    }
}

struct Fixture {
    root: PathBuf,
    report: Report,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn fixture(
    label: &str,
    build: &[(&str, &str)],
    order: &[(&str, &str)],
    export: &[(&str, &str)],
) -> Fixture {
    fixture_with_names(label, build, order, export, &[])
}

fn fixture_with_names(
    label: &str,
    build: &[(&str, &str)],
    order: &[(&str, &str)],
    export: &[(&str, &str)],
    names: &[(&str, &str)],
) -> Fixture {
    let unique = NEXT_FIXTURE.fetch_add(1, Ordering::SeqCst);
    let root = std::env::temp_dir().join(format!(
        "sclbench_tia_verify_{}_{}_{}",
        std::process::id(),
        unique,
        label
    ));
    let _ = std::fs::remove_dir_all(&root);
    let build_dir = root.join("build");
    let export_dir = root.join("export");
    std::fs::create_dir_all(&build_dir).expect("create build dir");
    std::fs::create_dir_all(&export_dir).expect("create export dir");
    for (name, text) in build {
        std::fs::write(build_dir.join(name), text).expect("write build file");
    }
    let mut order_text = String::new();
    for (name, file) in order {
        order_text.push_str(&format!("{name}\t{file}\n"));
    }
    std::fs::write(build_dir.join("tia-order.txt"), order_text).expect("write order");
    if !names.is_empty() {
        let mut names_text = String::new();
        for (block, name) in names {
            names_text.push_str(&format!("{block}\t{name}\n"));
        }
        std::fs::write(build_dir.join("tia-block-names.txt"), names_text)
            .expect("write block names");
    }
    for (name, text) in export {
        let path = export_dir.join(name);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("create export subdir");
        }
        std::fs::write(path, text).expect("write export file");
    }
    let report = match compare_dirs(&build_dir, &export_dir) {
        Ok(report) => report,
        Err(failure) => panic!("compare fixture failed: {}", failure.message()),
    };
    Fixture { root, report }
}

// Rule: quotes. TIA writes FC103 as "FC103".
#[test]
fn rule_quotes() {
    let build = "FUNCTION FC1 : VOID\nBEGIN\n  X := TRUE;\nEND_FUNCTION\n";
    let export = "FUNCTION \"FC1\" : VOID\nBEGIN\n  X := TRUE;\nEND_FUNCTION\n";
    assert_equal("scl", build, export);
}

// Rule: case. TIA writes VOID as Void, BOOL as Bool, DINT as DInt.
#[test]
fn rule_case() {
    let build = "FUNCTION FC1 : VOID\nBEGIN\n  X := FALSE;\nEND_FUNCTION\n";
    let export = "function fc1 : void\nbegin\n  x := false;\nend_function\n";
    assert_equal("scl", build, export);
}

// Rule: `#` on local symbols. TIA writes TEMP3 as #TEMP3.
#[test]
fn rule_hash_local_symbol() {
    let build = "FUNCTION FC1 : VOID\nBEGIN\n  TEMP3 := 1;\nEND_FUNCTION\n";
    let export = "FUNCTION \"FC1\" : VOID\nBEGIN\n  #TEMP3 := 1;\nEND_FUNCTION\n";
    assert_equal("scl", build, export);
}

// Rule: `%` on absolute addresses. TIA writes I 8.5 as %I8.5.
#[test]
fn rule_percent_address() {
    let build = "FUNCTION FC1 : VOID\nBEGIN\n  A I 8.5;\nEND_FUNCTION\n";
    let export = "FUNCTION \"FC1\" : VOID\nBEGIN\n  A %I8.5;\nEND_FUNCTION\n";
    assert_equal("scl", build, export);
}

// Rule: BOM and whitespace. TIA writes a UTF-8 BOM, CRLF, tabs and spaces.
#[test]
fn rule_bom_and_whitespace() {
    let build = "FUNCTION FC1 : VOID\nBEGIN\n  X := 1;\nEND_FUNCTION\n";
    let export = "\u{feff}FUNCTION  \"FC1\" : VOID\r\nBEGIN\r\n\tX := 1;\r\nEND_FUNCTION\r\n";
    assert_equal("scl", build, export);
}

// Rule: header attribute lines. TIA injects `{ S7_Optimized_Access := 'FALSE' }`
// and the external visibility attributes.
#[test]
fn rule_header_attribute_lines() {
    let build = "FUNCTION FC1 : VOID\nVERSION : 0.1\nBEGIN\n  X := 1;\nEND_FUNCTION\n";
    let export = "FUNCTION \"FC1\" : VOID\n{ S7_Optimized_Access := 'FALSE' }\n{ ExternalAccessible := 'False'; ExternalVisible := 'False'; ExternalWritable := 'False' }\nVERSION : 0.1\nBEGIN\n  X := 1;\nEND_FUNCTION\n";
    assert_equal("scl", build, export);
}

// Rule: empty TITLE line. TIA drops `TITLE =` with nothing after it.
#[test]
fn rule_header_empty_title() {
    let build = "FUNCTION FC1 : VOID\nBEGIN\n  X := 1;\nEND_FUNCTION\n";
    let export = "FUNCTION \"FC1\" : VOID\nTITLE =\nBEGIN\n  X := 1;\nEND_FUNCTION\n";
    assert_equal("scl", build, export);
}

// Rule: VERSION added to SCL. TIA injects VERSION : 0.1.
#[test]
fn rule_header_version_added() {
    let build = "FUNCTION FC1 : VOID\nBEGIN\n  X := 1;\nEND_FUNCTION\n";
    let export = "FUNCTION \"FC1\" : VOID\nVERSION : 0.1\nBEGIN\n  X := 1;\nEND_FUNCTION\n";
    assert_equal("scl", build, export);
    let bad = "FUNCTION \"FC1\" : VOID\nVERSION : 0.2\nBEGIN\n  X := 1;\nEND_FUNCTION\n";
    assert_differs("scl", build, bad);
}

// Rule: UDT VERSION 0.0 becomes 0.1; another version differs.
#[test]
fn rule_udt_version_bump() {
    let build = "TYPE UDT1\nVERSION : 0.0\nSTRUCT\n  X : INT;\nEND_STRUCT;\nEND_TYPE\n";
    let export = "TYPE \"UDT1\"\nVERSION : 0.1\nSTRUCT\n  X : INT;\nEND_STRUCT;\nEND_TYPE\n";
    assert_equal("udt", build, export);
    let bad = "TYPE \"UDT1\"\nVERSION : 0.2\nSTRUCT\n  X : INT;\nEND_STRUCT;\nEND_TYPE\n";
    assert_differs("udt", build, bad);
}

// Rule: instruction-name pragma. TIA injects
// `{InstructionName := 'TON'; LibVersion := '1.0'}` before the colon.
#[test]
fn rule_instruction_name_pragma() {
    let build = "FUNCTION_BLOCK FB1\nVAR\n  STAT19 : TON;\nEND_VAR\nBEGIN\nEND_FUNCTION_BLOCK\n";
    let export = "FUNCTION_BLOCK \"FB1\"\nVAR\n  STAT19 {InstructionName := 'TON'; LibVersion := '1.0'} : TON;\nEND_VAR\nBEGIN\nEND_FUNCTION_BLOCK\n";
    assert_equal("scl", build, export);
}

// Rule: SFB4 is TON.
#[test]
fn rule_sfb4_to_ton() {
    let build = "FUNCTION_BLOCK FB1\nVAR\n  T : SFB4;\nEND_VAR\nBEGIN\nEND_FUNCTION_BLOCK\n";
    let export = "FUNCTION_BLOCK \"FB1\"\nVAR\n  T : TON;\nEND_VAR\nBEGIN\nEND_FUNCTION_BLOCK\n";
    assert_equal("scl", build, export);
}

// Rule: SFB3 is TP.
#[test]
fn rule_sfb3_to_tp() {
    let build = "FUNCTION_BLOCK FB1\nVAR\n  T : SFB3;\nEND_VAR\nBEGIN\nEND_FUNCTION_BLOCK\n";
    let export = "FUNCTION_BLOCK \"FB1\"\nVAR\n  T : TP;\nEND_VAR\nBEGIN\nEND_FUNCTION_BLOCK\n";
    assert_equal("scl", build, export);
}

// Rule: SFB5 is TOF.
#[test]
fn rule_sfb5_to_tof() {
    let build = "FUNCTION_BLOCK FB1\nVAR\n  T : SFB5;\nEND_VAR\nBEGIN\nEND_FUNCTION_BLOCK\n";
    let export = "FUNCTION_BLOCK \"FB1\"\nVAR\n  T : TOF;\nEND_VAR\nBEGIN\nEND_FUNCTION_BLOCK\n";
    assert_equal("scl", build, export);
}

// Rule: SFB0 is CTU.
#[test]
fn rule_sfb0_to_ctu() {
    let build = "FUNCTION_BLOCK FB1\nVAR\n  C : SFB0;\nEND_VAR\nBEGIN\nEND_FUNCTION_BLOCK\n";
    let export = "FUNCTION_BLOCK \"FB1\"\nVAR\n  C : CTU;\nEND_VAR\nBEGIN\nEND_FUNCTION_BLOCK\n";
    assert_equal("scl", build, export);
}

// Rule: SFB1 is CTD.
#[test]
fn rule_sfb1_to_ctd() {
    let build = "FUNCTION_BLOCK FB1\nVAR\n  C : SFB1;\nEND_VAR\nBEGIN\nEND_FUNCTION_BLOCK\n";
    let export = "FUNCTION_BLOCK \"FB1\"\nVAR\n  C : CTD;\nEND_VAR\nBEGIN\nEND_FUNCTION_BLOCK\n";
    assert_equal("scl", build, export);
}

// Rule: SFB2 is CTUD.
#[test]
fn rule_sfb2_to_ctud() {
    let build = "FUNCTION_BLOCK FB1\nVAR\n  C : SFB2;\nEND_VAR\nBEGIN\nEND_FUNCTION_BLOCK\n";
    let export = "FUNCTION_BLOCK \"FB1\"\nVAR\n  C : CTUD;\nEND_VAR\nBEGIN\nEND_FUNCTION_BLOCK\n";
    assert_equal("scl", build, export);
}

// Rule: SFC28 is SET_TINT.
#[test]
fn rule_sfc28_to_set_tint() {
    let build = "FUNCTION FC1 : VOID\nBEGIN\n  CALL SFC   28 (\nOB_NR := 1);\nEND_FUNCTION\n";
    let export = "FUNCTION \"FC1\" : VOID\nBEGIN\n  CALL SET_TINT\n  {obnr_type := 'Int'}\n  (  OB_NR := 1\n  );\nEND_FUNCTION\n";
    assert_equal("scl", build, export);
}

// Rule: SFC30 is ACT_TINT.
#[test]
fn rule_sfc30_to_act_tint() {
    let build = "FUNCTION FC1 : VOID\nBEGIN\n  CALL SFC   30 (\nOB_NR := 1);\nEND_FUNCTION\n";
    let export = "FUNCTION \"FC1\" : VOID\nBEGIN\n  CALL ACT_TINT\n  {ob_type := 'Int'}\n  (  OB_NR := 1\n  );\nEND_FUNCTION\n";
    assert_equal("scl", build, export);
}

// Rule: L# is DINT#. TIA writes L#0 as DINT#0.
#[test]
fn rule_l_hash_dint() {
    let build = "DATA_BLOCK DB1\nVERSION : 0.0\nSTRUCT\n  X : DINT;\nEND_STRUCT\nBEGIN\n  X := L#0;\nEND_DATA_BLOCK\n";
    let export = "DATA_BLOCK \"DB1\"\nVERSION : 0.0\nSTRUCT\n  X : DINT;\nEND_STRUCT\nBEGIN\n  X := DINT#0;\nEND_DATA_BLOCK\n";
    assert_equal("db", build, export);
}

// Rule: hex literal spelling. TIA writes B#16#F as BYTE#16#0F and pads.
#[test]
fn rule_hex_literal_spelling() {
    let build = "DATA_BLOCK DB1\nVERSION : 0.0\nSTRUCT\n  X : BYTE;\n  Y : WORD;\nEND_STRUCT\nBEGIN\n  X := B#16#F;\n  Y := W#16#0;\nEND_DATA_BLOCK\n";
    let export = "DATA_BLOCK \"DB1\"\nVERSION : 0.0\nSTRUCT\n  X : Byte;\n  Y : Word;\nEND_STRUCT\nBEGIN\n  X := BYTE#16#0F;\n  Y := WORD#16#0000;\nEND_DATA_BLOCK\n";
    assert_equal("db", build, export);
}

// Rule: TIME/TOD/DT spelling. TIA writes T#15S_9MS, TOD with zero padding
// and DT with a four-digit year.
#[test]
fn rule_time_tod_dt_spelling() {
    let build = "DATA_BLOCK DB1\nVERSION : 0.0\nSTRUCT\n  T : TIME;\n  O : TOD;\n  D : DT;\nEND_STRUCT\nBEGIN\n  T := T#15S9MS;\n  O := TOD#22:0:0.000;\n  D := DT#26-12-7-4:25:4.651;\nEND_DATA_BLOCK\n";
    let export = "DATA_BLOCK \"DB1\"\nVERSION : 0.0\nSTRUCT\n  T : Time;\n  O : Tod;\n  D : Date_And_Time;\nEND_STRUCT\nBEGIN\n  T := T#15S_9MS;\n  O := TOD#22:00:00;\n  D := DT#2026-12-07-04:25:04.651;\nEND_DATA_BLOCK\n";
    assert_equal("db", build, export);
}

// Rule: DB default start value omitted, only without another initial value.
// TIA drops STAT3 := 0, STAT4 := 0.0 and STAT0 := FALSE.
#[test]
fn rule_db_default_start_value() {
    let build = "DATA_BLOCK DB1\nVERSION : 0.0\nSTRUCT\n  B : BOOL;\n  I : INT;\n  R : REAL;\nEND_STRUCT\nBEGIN\n  B := FALSE;\n  I := 0;\n  R := 0.0;\nEND_DATA_BLOCK\n";
    let export = "DATA_BLOCK \"DB1\"\nVERSION : 0.0\nSTRUCT\n  B : Bool;\n  I : Int;\n  R : Real;\nEND_STRUCT\nBEGIN\nEND_DATA_BLOCK\n";
    assert_equal("db", build, export);
}

// Rule guard: a default start value is not omitted when it is not the default.
#[test]
fn rule_db_default_start_value_rejects_nondefault() {
    let build = "DATA_BLOCK DB1\nVERSION : 0.0\nSTRUCT\n  I : INT;\nEND_STRUCT\nBEGIN\n  I := 4;\nEND_DATA_BLOCK\n";
    let export = "DATA_BLOCK \"DB1\"\nVERSION : 0.0\nSTRUCT\n  I : Int;\nEND_STRUCT\nBEGIN\nEND_DATA_BLOCK\n";
    assert_differs("db", build, export);
}

// Rule guard: a default start value is not omitted when the declaration has
// another initial value.
#[test]
fn rule_db_default_start_value_rejects_initialized_declaration() {
    let build = "DATA_BLOCK DB1\nVERSION : 0.0\nSTRUCT\n  I : INT := 5;\nEND_STRUCT\nBEGIN\n  I := 0;\nEND_DATA_BLOCK\n";
    let export = "DATA_BLOCK \"DB1\"\nVERSION : 0.0\nSTRUCT\n  I : Int := 5;\nEND_STRUCT\nBEGIN\nEND_DATA_BLOCK\n";
    assert_differs("db", build, export);
}

// Rule: STRING[254] is exported as String.
#[test]
fn rule_string_254() {
    let build = "FUNCTION FC1 : STRING[254]\nBEGIN\nEND_FUNCTION\n";
    let export = "FUNCTION \"FC1\" : String\nBEGIN\nEND_FUNCTION\n";
    assert_equal("scl", build, export);
}

// Rule: automatic tags. TIA writes %IW288:P as an automatic tag with :P.
#[test]
fn rule_automatic_tags() {
    let build = "FUNCTION FC1 : VOID\nBEGIN\n  X := %IW288:P;\nEND_FUNCTION\n";
    let export = "FUNCTION \"FC1\" : VOID\nBEGIN\n  #X := \"Tag__1\":P;\nEND_FUNCTION\n";
    let result = outcome("scl", build, export);
    match result {
        BlockOutcome::Equal { automatic_tags, .. } => assert_eq!(automatic_tags, 1),
        other => panic!(
            "expected equal with one automatic tag, got {}",
            describe(&other)
        ),
    }
}

// Rule: automatic tags must be a bijection within a block and across the program.
#[test]
fn rule_automatic_tags_bijection() {
    let build_one = "FUNCTION FC1 : VOID\nBEGIN\n  X := %IW288:P;\nEND_FUNCTION\n";
    let export_one = "FUNCTION \"FC1\" : VOID\nBEGIN\n  #X := \"Tag__1\":P;\nEND_FUNCTION\n";
    let f = fixture(
        "auto_equal",
        &[("FC1.scl", build_one)],
        &[("FC1", "FC1.scl")],
        &[("FC1.scl", export_one)],
    );
    let text = f.report.render_text();
    assert!(text.contains("1 automatic tags"), "{text}");
    assert!(text.contains("1 blocks: 1 equal"), "{text}");

    let build_two =
        "FUNCTION FC1 : VOID\nBEGIN\n  X := %IW288:P;\n  Y := %IW289:P;\nEND_FUNCTION\n";
    let export_two = "FUNCTION \"FC1\" : VOID\nBEGIN\n  #X := \"Tag__1\":P;\n  #Y := \"Tag__1\":P;\nEND_FUNCTION\n";
    let f = fixture(
        "auto_block_conflict",
        &[("FC1.scl", build_two)],
        &[("FC1", "FC1.scl")],
        &[("FC1.scl", export_two)],
    );
    assert!(matches!(f.report.blocks[0].status, Status::Differs { .. }));
    let reason = match &f.report.blocks[0].status {
        Status::Differs { diff, .. } => diff.reason.clone(),
        _ => String::new(),
    };
    assert!(reason.contains("bijection"), "{reason}");

    let build_a = build_one;
    let export_a = export_one;
    let build_b = "FUNCTION FC2 : VOID\nBEGIN\n  Z := %IW289:P;\nEND_FUNCTION\n";
    let export_b = "FUNCTION \"FC2\" : VOID\nBEGIN\n  #Z := \"Tag__1\":P;\nEND_FUNCTION\n";
    let f = fixture(
        "auto_program_conflict",
        &[("FC1.scl", build_a), ("FC2.scl", build_b)],
        &[("FC1", "FC1.scl"), ("FC2", "FC2.scl")],
        &[("FC1.scl", export_a), ("FC2.scl", export_b)],
    );
    assert!(
        f.report
            .blocks
            .iter()
            .all(|b| matches!(b.status, Status::Differs { .. }))
    );
}

// Rule: direct DB address is resolved to the symbolic DB member.
#[test]
fn rule_db_address_to_symbol() {
    let mut sources = BuildSources::new();
    sources.insert(
        "DB1",
        "DATA_BLOCK DB 1\nTITLE =\nVERSION : 0.0\nSTRUCT\n  STAT0 : DINT;\n  STAT1 : INT;\nEND_STRUCT\nBEGIN\nEND_DATA_BLOCK\n"
            .to_owned(),
    );
    let build = "FUNCTION FC1 : VOID\nBEGIN\n  X := DB1.DBD 0;\nEND_FUNCTION\n";
    let export = "FUNCTION \"FC1\" : VOID\nBEGIN\n  #X := \"DB1\".STAT0;\nEND_FUNCTION\n";
    assert_equal_with("scl", "FC1", build, export, &sources);
    let bad = "FUNCTION \"FC1\" : VOID\nBEGIN\n  #X := \"DB1\".STAT1;\nEND_FUNCTION\n";
    let result = outcome_with("scl", "FC1", build, bad, &sources);
    assert!(matches!(result, BlockOutcome::Differs { .. }));
}

// Rule: a local/stack address is resolved to the block's temporary.
#[test]
fn rule_local_address_to_temp() {
    let build = "FUNCTION FC1 : VOID\nVAR_TEMP\n  TEMP1 : DINT;\n  TEMP2 : INT;\nEND_VAR\nBEGIN\n  %LD0 := 1;\nEND_FUNCTION\n";
    let export = "FUNCTION \"FC1\" : VOID\nVAR_TEMP\n  TEMP1 : DInt;\n  TEMP2 : Int;\nEND_VAR\nBEGIN\n  #TEMP1 := 1;\nEND_FUNCTION\n";
    assert_equal("scl", build, export);
    let bad = "FUNCTION \"FC1\" : VOID\nVAR_TEMP\n  TEMP1 : DInt;\n  TEMP2 : Int;\nEND_VAR\nBEGIN\n  #TEMP2 := 1;\nEND_FUNCTION\n";
    assert_differs("scl", build, bad);
}

// Rule: OPN DI n is OPNDI "DBn".
#[test]
fn rule_opn_di() {
    let build = "FUNCTION FC1 : VOID\nBEGIN\n  OPN DI 127;\nEND_FUNCTION\n";
    let export = "FUNCTION \"FC1\" : VOID\nBEGIN\n  OPNDI \"DB127\";\nEND_FUNCTION\n";
    assert_equal("awl", build, export);
}

// Rule: pointer literal spacing. TIA writes P#DBX 0.0 as P#DBX0.0.
#[test]
fn rule_pointer_spacing() {
    let build = "FUNCTION FC1 : VOID\nBEGIN\n  LAR2 P#DBX 0.0;\nEND_FUNCTION\n";
    let export = "FUNCTION \"FC1\" : VOID\nBEGIN\n  LAR2 P#DBX0.0;\nEND_FUNCTION\n";
    assert_equal("awl", build, export);
}

// Rule: call output assignment. TIA writes an output parameter with `=>`.
#[test]
fn rule_call_output_assignment() {
    let build = "FUNCTION FC1 : VOID\nBEGIN\n  FC2(OUT3 := TEMP50);\nEND_FUNCTION\n";
    let export = "FUNCTION \"FC1\" : VOID\nBEGIN\n  \"FC2\"(OUT3 => #TEMP50);\nEND_FUNCTION\n";
    assert_equal("scl", build, export);
}

// Rule: REAL values are equal when equal in 7 significant digits; anything
// else differs.
#[test]
fn rule_real_rounding() {
    let build = "FUNCTION FC1 : VOID\nBEGIN\n  X := 2.3025851e+00;\nEND_FUNCTION\n";
    let export = "FUNCTION \"FC1\" : VOID\nBEGIN\n  #X := 2.302585;\nEND_FUNCTION\n";
    match outcome("scl", build, export) {
        BlockOutcome::Rounded { rounded_values, .. } => assert_eq!(rounded_values, 1),
        other => panic!("expected rounded, got {}", describe(&other)),
    }
    let bad = "FUNCTION \"FC1\" : VOID\nBEGIN\n  #X := 2.302586;\nEND_FUNCTION\n";
    let diff = assert_differs("scl", build, bad);
    assert!(diff.reason.contains("REAL"), "{}", diff.reason);
}

// Rule: `#RET_VAL` of a FUNCTION is renamed to `#<FC>`.
#[test]
fn rule_ret_val_to_function_name() {
    let build = "FUNCTION FC11 : INT\nBEGIN\n  T #RET_VAL;\nEND_FUNCTION\n";
    let export = "FUNCTION \"FC11\" : Int\nBEGIN\n  T #\"FC11\";\nEND_FUNCTION\n";
    assert_equal("awl", build, export);
}

// Rule: `RET_VAL :=` as a named call parameter keeps its name.
#[test]
fn rule_ret_val_call_parameter_kept() {
    let build = "FUNCTION FC1 : VOID\nBEGIN\n  FC2(RET_VAL := #TEMP4);\nEND_FUNCTION\n";
    let export = "FUNCTION \"FC1\" : VOID\nBEGIN\n  \"FC2\"(RET_VAL := #TEMP4);\nEND_FUNCTION\n";
    assert_equal("scl", build, export);
}

// Reject: STRING[n] is not String unless n = 254.
#[test]
fn reject_string_length_other_than_254() {
    let build = "FUNCTION FC1 : STRING[255]\nBEGIN\nEND_FUNCTION\n";
    let export = "FUNCTION \"FC1\" : String\nBEGIN\nEND_FUNCTION\n";
    assert_differs("scl", build, export);
}

// Reject: a number written with another type.
#[test]
fn reject_number_written_with_another_type() {
    let build = "DATA_BLOCK DB1\nVERSION : 0.0\nSTRUCT\n  X : DINT;\n  Y : WORD;\nEND_STRUCT\nBEGIN\n  X := INT#1;\n  Y := B#16#1;\nEND_DATA_BLOCK\n";
    let export = "DATA_BLOCK \"DB1\"\nVERSION : 0.0\nSTRUCT\n  X : DInt;\n  Y : Word;\nEND_STRUCT\nBEGIN\n  X := DINT#1;\n  Y := WORD#16#1;\nEND_DATA_BLOCK\n";
    assert_differs("db", build, export);
}

// Reject: two different variables.
#[test]
fn reject_two_different_variables() {
    let build = "FUNCTION FC1 : VOID\nBEGIN\n  X := TEMP1;\nEND_FUNCTION\n";
    let export = "FUNCTION \"FC1\" : VOID\nBEGIN\n  #X := #TEMP2;\nEND_FUNCTION\n";
    assert_differs("scl", build, export);
}

// Reject: an unknown difference is never swallowed.
#[test]
fn reject_unknown_rewrite() {
    let build = "FUNCTION FC1 : VOID\nBEGIN\n  X := 1;\nEND_FUNCTION\n";
    let export = "FUNCTION \"FC1\" : VOID\n{ UnknownAttribute := 'True' }\nBEGIN\n  #X := 1;\nEND_FUNCTION\n";
    assert_differs("scl", build, export);
}

// Mutation: changing a constant.
#[test]
fn mutation_constant_differs() {
    let build = "FUNCTION FC1 : VOID\nBEGIN\n  TEMP1 := TEMP2 + 7;\nEND_FUNCTION\n";
    let export = "FUNCTION \"FC1\" : VOID\nBEGIN\n  #TEMP1 := #TEMP2 + 8;\nEND_FUNCTION\n";
    let diff = assert_differs("scl", build, export);
    assert_eq!(diff.build_line, 3);
    assert_eq!(diff.export_line, 3);
}

// Mutation: changing an operator.
#[test]
fn mutation_operator_differs() {
    let build = "FUNCTION FC1 : VOID\nBEGIN\n  TEMP1 := TEMP2 + 7;\nEND_FUNCTION\n";
    let export = "FUNCTION \"FC1\" : VOID\nBEGIN\n  #TEMP1 := #TEMP2 - 7;\nEND_FUNCTION\n";
    assert_differs("scl", build, export);
}

// Mutation: changing a variable.
#[test]
fn mutation_variable_differs() {
    let build = "FUNCTION FC1 : VOID\nBEGIN\n  TEMP1 := TEMP2 + 7;\nEND_FUNCTION\n";
    let export = "FUNCTION \"FC1\" : VOID\nBEGIN\n  #TEMP1 := #TEMP3 + 7;\nEND_FUNCTION\n";
    assert_differs("scl", build, export);
}

// Mutation: changing a DB value.
#[test]
fn mutation_db_value_differs() {
    let build = "DATA_BLOCK DB1\nVERSION : 0.0\nSTRUCT\n  X : INT;\nEND_STRUCT\nBEGIN\n  X := 5;\nEND_DATA_BLOCK\n";
    let export = "DATA_BLOCK \"DB1\"\nVERSION : 0.0\nSTRUCT\n  X : Int;\nEND_STRUCT\nBEGIN\n  X := 6;\nEND_DATA_BLOCK\n";
    let diff = assert_differs("db", build, export);
    assert!(diff.reason.contains("DB value X"), "{}", diff.reason);
}

// Mutation: swapping two operands.
#[test]
fn mutation_swapped_operands_differs() {
    let build = "FUNCTION FC1 : VOID\nBEGIN\n  TEMP1 := TEMP2 + 7;\nEND_FUNCTION\n";
    let export = "FUNCTION \"FC1\" : VOID\nBEGIN\n  #TEMP1 := 7 + #TEMP2;\nEND_FUNCTION\n";
    assert_differs("scl", build, export);
}

// Mutation: dropping an instruction.
#[test]
fn mutation_dropped_instruction_differs() {
    let build = "FUNCTION FC1 : VOID\nBEGIN\n  TEMP1 := TEMP2 + 7;\n  TEMP3 := 1;\nEND_FUNCTION\n";
    let export = "FUNCTION \"FC1\" : VOID\nBEGIN\n  #TEMP1 := #TEMP2 + 7;\nEND_FUNCTION\n";
    let diff = assert_differs("scl", build, export);
    assert!(diff.build_line > 0 && diff.export_line > 0);
}

// Missing and extra blocks, counts, text and JSON output.
#[test]
fn missing_extra_and_output() {
    let good = "FUNCTION FC1 : VOID\nBEGIN\n  X := 1;\nEND_FUNCTION\n";
    let good_export = "FUNCTION \"FC1\" : VOID\nBEGIN\n  #X := 1;\nEND_FUNCTION\n";
    let f = fixture(
        "missing_extra",
        &[
            ("FC1.scl", good),
            ("FC2.scl", "FUNCTION FC2 : VOID\nBEGIN\nEND_FUNCTION\n"),
        ],
        &[("FC1", "FC1.scl"), ("FC2", "FC2.scl")],
        &[
            ("FC1.scl", good_export),
            ("FC3.scl", "FUNCTION FC3 : VOID\nBEGIN\nEND_FUNCTION\n"),
        ],
    );
    let (equal, rounded, differs, missing, extra) = f.report.counts();
    assert_eq!((equal, rounded, differs, missing, extra), (1, 0, 0, 1, 1));
    assert!(f.report.failed());
    let text = f.report.render_text();
    assert!(text.contains("Text comparison only: not behaviour or compiled code."));
    assert!(text.contains("3 blocks: 1 equal, 0 rounded, 0 differs, 1 missing, 1 extra"));
    assert!(text.contains("missing  FC2"));
    assert!(text.contains("extra    FC3.scl"));
    let json = f.report.json_value();
    assert_eq!(json["counts"]["missing"], 1);
    assert_eq!(json["counts"]["extra"], 1);
    assert_eq!(json["exit"], 1);
    assert!(
        json["note"]
            .as_str()
            .unwrap()
            .contains("text comparison only")
    );
}

// Review 1: STRING[254] is String only as a type, never in an expression.
#[test]
fn review_string_254_type_context_only() {
    let build = "FUNCTION FC1 : INT\nVAR_TEMP\n STRING : ARRAY[0..254] OF INT;\nEND_VAR\nBEGIN\n FC1 := #STRING[254];\nEND_FUNCTION\n";
    let export = "FUNCTION FC1 : INT\nVAR_TEMP\n STRING : ARRAY[0..254] OF INT;\nEND_VAR\nBEGIN\n FC1 := #STRING;\nEND_FUNCTION\n";
    assert_differs("scl", build, export);
}

// Review 2: standard block names are rewritten only in type or call position.
#[test]
fn review_sfb_sfc_names_not_variables() {
    let build = "FUNCTION FC1 : VOID\nVAR_TEMP\n SFB4 : INT;\n SFC28 : INT;\nEND_VAR\nBEGIN\n X := SFB4;\n Y := SFC28;\nEND_FUNCTION\n";
    let export = "FUNCTION FC1 : VOID\nVAR_TEMP\n TON : INT;\n SET_TINT : INT;\nEND_VAR\nBEGIN\n X := TON;\n Y := SET_TINT;\nEND_FUNCTION\n";
    assert_differs("scl", build, export);
}

// Review 3: #RET_VAL is rewritten only as the function's own result.
#[test]
fn review_ret_val_declared_or_function_named_variable() {
    let build = "FUNCTION FC1 : INT\nVAR_TEMP\n RET_VAL : INT;\nEND_VAR\nBEGIN\n FC1 := RET_VAL;\nEND_FUNCTION\n";
    let export =
        "FUNCTION FC1 : INT\nVAR_TEMP\n FC1 : INT;\nEND_VAR\nBEGIN\n FC1 := FC1;\nEND_FUNCTION\n";
    assert_differs("scl", build, export);
    let build2 = "FUNCTION FC2 : INT\nVAR_TEMP\n FC2 : INT;\nEND_VAR\nBEGIN\n FC2 := RET_VAL;\nEND_FUNCTION\n";
    let export2 =
        "FUNCTION FC2 : INT\nVAR_TEMP\n FC2 : INT;\nEND_VAR\nBEGIN\n FC2 := FC2;\nEND_FUNCTION\n";
    assert_differs("scl", build2, export2);
}

// Review 4: member attributes are dropped only when they stand in the export.
#[test]
fn review_member_attributes_direction() {
    let plain = "FUNCTION FC1 : VOID\nVAR_TEMP\n x : INT;\nEND_VAR\nBEGIN\nEND_FUNCTION\n";
    let with_attr = "FUNCTION FC1 : VOID\nVAR_TEMP\n x { ExternalAccessible := 'False'; ExternalVisible := 'False'; ExternalWritable := 'False' } : INT;\nEND_VAR\nBEGIN\nEND_FUNCTION\n";
    assert_equal("scl", plain, with_attr);
    assert_differs("scl", with_attr, plain);
}

// Review 5: header attributes compare name and value; build-only is differs.
#[test]
fn review_header_attributes_values_and_direction() {
    let plain = "FUNCTION FC1 : VOID\nBEGIN\nEND_FUNCTION\n";
    let false_attr =
        "FUNCTION FC1 : VOID\n{ S7_Optimized_Access := 'FALSE' }\nBEGIN\nEND_FUNCTION\n";
    let true_attr = "FUNCTION FC1 : VOID\n{ S7_Optimized_Access := 'TRUE' }\nBEGIN\nEND_FUNCTION\n";
    assert_differs("scl", false_attr, plain);
    assert_differs("scl", plain, true_attr);
    assert_differs("scl", true_attr, false_attr);
    assert_equal("scl", false_attr, false_attr);
}

// Review 6: duplicate DB assignment differs on either side.
#[test]
fn review_duplicate_db_assignment() {
    let one = "DATA_BLOCK DB1\nSTRUCT\n I : INT;\nEND_STRUCT\nBEGIN\n I := 1;\nEND_DATA_BLOCK\n";
    let duplicate = "DATA_BLOCK DB1\nSTRUCT\n I : INT;\nEND_STRUCT\nBEGIN\n I := 1;\n I := 2;\nEND_DATA_BLOCK\n";
    let diff = assert_differs("db", one, duplicate);
    assert!(diff.reason.contains("duplicate"), "{}", diff.reason);
    let diff2 = assert_differs("db", duplicate, one);
    assert!(diff2.reason.contains("duplicate"), "{}", diff2.reason);
}

// Review 7: comments in a DB's BEGIN part are compared as in code.
#[test]
fn review_db_begin_comments_compared() {
    let old =
        "DATA_BLOCK DB1\nSTRUCT\n I : INT;\nEND_STRUCT\nBEGIN\n I := 1; // old\nEND_DATA_BLOCK\n";
    let new =
        "DATA_BLOCK DB1\nSTRUCT\n I : INT;\nEND_STRUCT\nBEGIN\n I := 1; // new\nEND_DATA_BLOCK\n";
    let diff = assert_differs("db", old, new);
    assert!(diff.reason.contains("comment"), "{}", diff.reason);
    let moved_build = "DATA_BLOCK DB1\nSTRUCT\n I : INT;\nEND_STRUCT\nBEGIN\n // note\n I := 1;\nEND_DATA_BLOCK\n";
    let moved_export =
        "DATA_BLOCK DB1\nSTRUCT\n I : INT;\nEND_STRUCT\nBEGIN\n I := 1; // note\nEND_DATA_BLOCK\n";
    assert_differs("db", moved_build, moved_export);
}

// Review 8: automatic tags summary says addresses are not checked.
#[test]
fn review_automatic_tags_summary() {
    let build = "FUNCTION FC1 : VOID\nBEGIN\n  X := %IW288;\nEND_FUNCTION\n";
    let export = "FUNCTION \"FC1\" : VOID\nBEGIN\n  #X := \"Tag__1\";\nEND_FUNCTION\n";
    let f = fixture(
        "auto_summary",
        &[("FC1.scl", build)],
        &[("FC1", "FC1.scl")],
        &[("FC1.scl", export)],
    );
    let text = f.report.render_text();
    assert!(
        text.contains("1 automatic tags, their addresses not checked"),
        "{text}"
    );
    let json = f.report.json_value();
    assert!(
        json["automatic_tags_note"]
            .as_str()
            .unwrap_or("")
            .contains("1 automatic tags, their addresses not checked"),
        "{json}"
    );
}

// Review extras: wrong same-size DB member, wrong same-size temporary,
// instance DB of another FB, two export files with one block name.
#[test]
fn review_wrong_same_size_members_and_duplicates() {
    let mut sources = BuildSources::new();
    sources.insert(
        "DB1",
        "DATA_BLOCK DB 1\nTITLE =\nVERSION : 0.0\nSTRUCT\n  STAT0 : DINT;\n  STAT1 : DINT;\nEND_STRUCT\nBEGIN\nEND_DATA_BLOCK\n"
            .to_owned(),
    );
    let build_db = "FUNCTION FC1 : VOID\nBEGIN\n  X := DB1.DBD 0;\nEND_FUNCTION\n";
    let wrong_db = "FUNCTION \"FC1\" : VOID\nBEGIN\n  #X := \"DB1\".STAT1;\nEND_FUNCTION\n";
    let result = outcome_with("scl", "FC1", build_db, wrong_db, &sources);
    assert!(matches!(result, BlockOutcome::Differs { .. }));

    let build_temp = "FUNCTION FC1 : VOID\nVAR_TEMP\n  A : DINT;\n  B : DINT;\nEND_VAR\nBEGIN\n  %LD0 := 1;\nEND_FUNCTION\n";
    let wrong_temp = "FUNCTION \"FC1\" : VOID\nVAR_TEMP\n  A : DInt;\n  B : DInt;\nEND_VAR\nBEGIN\n  #B := 1;\nEND_FUNCTION\n";
    assert_differs("scl", build_temp, wrong_temp);

    let build_instance = "DATA_BLOCK DB1\nTITLE =\nVERSION : 0.0\n FB 1\nBEGIN\nEND_DATA_BLOCK\n";
    let other_instance = "DATA_BLOCK \"DB1\"\nVERSION : 0.0\n\"FB2\"\nBEGIN\nEND_DATA_BLOCK\n";
    assert_differs("db", build_instance, other_instance);

    let fc1 = "FUNCTION FC1 : VOID\nBEGIN\n  X := 1;\nEND_FUNCTION\n";
    let f = fixture(
        "duplicate_export_files",
        &[("FC1.scl", fc1)],
        &[("FC1", "FC1.scl")],
        &[("FC1.scl", fc1), ("sub/FC1.awl", fc1)],
    );
    assert!(matches!(f.report.blocks[0].status, Status::Differs { .. }));
}

#[test]
fn real_1_safety_header_comments_and_comment_spacing() {
    let build = "FUNCTION_BLOCK FB1\n//CRC=1111/IDB=2222\n//Build TEST\nAUTHOR : A1\nVERSION : 1.0\nVAR_INPUT\n  X : BOOL; //label\nEND_VAR\nBEGIN\nEND_FUNCTION_BLOCK\n";
    let export = "FUNCTION_BLOCK \"FB1\"\n{ S7_Optimized_Access := 'FALSE' }\nAUTHOR : A1\nVERSION : 1.0\n//CRC=1111/IDB=2222\n//Build TEST\nVAR_INPUT\n  X : Bool; // label\nEND_VAR\nBEGIN\nEND_FUNCTION_BLOCK\n";
    assert_equal("awl", build, export);

    // Near pair: changed CRC comment still differs.
    let bad_crc = export.replace("//CRC=1111/IDB=2222", "//CRC=9999/IDB=2222");
    assert_differs("awl", build, &bad_crc);

    // Near pair: changed inline comment text still differs.
    let bad_comment = export.replace("// label", "// other");
    assert_differs("awl", build, &bad_comment);

    // Near pair: non-safety comment before AUTHOR still differs.
    let normal_comment = build.replace("//CRC=1111/IDB=2222", "// note");
    assert_differs("awl", &normal_comment, export);
}

#[test]
fn real_1_call_pragmas_and_read_clk_and_rdrec() {
    let build_call = "FUNCTION FC1 : VOID\nBEGIN\n  CALL \"BLKMOV\" (SRCBLK := #A);\n  CALL \"FILL\" (BVAL := #A);\n  CALL \"RD_REC\" (REQ := TRUE);\n  CALL \"WR_REC\" (REQ := TRUE);\n  CALL \"READ_CLK\" (RET_VAL := #R, CDT := #T);\nEND_FUNCTION\n";
    let export_call = "FUNCTION \"FC1\" : VOID\nBEGIN\n  CALL BLKMOV {blk_type := 'Any'} (SRCBLK := #A);\n  CALL FILL {ptr_type := 'Any'} (BVAL := #A);\n  CALL RD_REC {ptr_type := 'Any', laddr_type := 'Word'} (REQ := TRUE);\n  CALL WR_REC {ptr_type := 'Any', laddr_type := 'Word'} (REQ := TRUE);\n  CALL RD_SYS_T {date_type := 'Date_And_Time'} (RET_VAL := #R, OUT := #T);\nEND_FUNCTION\n";
    assert_equal("awl", build_call, export_call);

    // Near pairs: wrong pragma value or wrong call still differs.
    let wrong_blk = "FUNCTION FC1 : VOID\nBEGIN\n  CALL \"BLKMOV\" (SRCBLK := #A);\nEND_FUNCTION\n";
    let wrong_blk_exp = "FUNCTION \"FC1\" : VOID\nBEGIN\n  CALL BLKMOV {blk_type := 'Int'} (SRCBLK := #A);\nEND_FUNCTION\n";
    assert_differs("awl", wrong_blk, wrong_blk_exp);

    let wrong_fc = "FUNCTION FC1 : VOID\nBEGIN\n  CALL FC2 (SRCBLK := #A);\nEND_FUNCTION\n";
    let wrong_fc_exp = "FUNCTION \"FC1\" : VOID\nBEGIN\n  CALL \"FC2\" {blk_type := 'Any'} (SRCBLK := #A);\nEND_FUNCTION\n";
    assert_differs("awl", wrong_fc, wrong_fc_exp);

    let wrong_clk_exp = "FUNCTION \"FC1\" : VOID\nBEGIN\n  CALL RD_LOC_T (RET_VAL := #R, OUT := #T);\nEND_FUNCTION\n";
    let only_clk = "FUNCTION FC1 : VOID\nBEGIN\n  CALL \"READ_CLK\" (RET_VAL := #R, CDT := #T);\nEND_FUNCTION\n";
    assert_differs("awl", only_clk, wrong_clk_exp);

    let build_rdrec = "FUNCTION_BLOCK FB1\nVAR\n  S : SFB52;\nEND_VAR\nBEGIN\nEND_FUNCTION_BLOCK\n";
    let export_rdrec = "FUNCTION_BLOCK \"FB1\"\nVAR\n  S {InstructionName := 'RDREC'; LibVersion := '1.0'} : RDREC;\nEND_VAR\nBEGIN\nEND_FUNCTION_BLOCK\n";
    assert_equal("awl", build_rdrec, export_rdrec);

    // Near pair: SFB52 vs RDREC without the RDREC pragma still differs.
    let export_no_pragma =
        "FUNCTION_BLOCK \"FB1\"\nVAR\n  S : RDREC;\nEND_VAR\nBEGIN\nEND_FUNCTION_BLOCK\n";
    assert_differs("awl", build_rdrec, export_no_pragma);
}

#[test]
fn real_1_export_pragmas_for_conversions_members_and_instructions() {
    let build_call = "FUNCTION \"FC1\" : VOID\nBEGIN\n  CALL BLKMOV (SRCBLK := #A);\n  CALL FILL (BVAL := #A);\n  CALL RD_LOC_T (RET_VAL := #R, OUT := #T);\n  CALL CONVERT (IN := #X, OUT => #Y);\n  CALL T_CONV (IN := #D, OUT => #L);\n  CALL WR_LOC_T (LDT := #L, RET_VAL => #R);\n  CALL POKE_BLK (AREA1 := #A, AREA2 := #B, COUNT := #C);\nEND_FUNCTION\n";
    let export_call = "FUNCTION \"FC1\" : VOID\nBEGIN\n  CALL BLKMOV {blk_type := 'Variant'} (SRCBLK := #A);\n  CALL FILL {ptr_type := 'Variant'} (BVAL := #A);\n  CALL RD_LOC_T {date_type := 'Date_And_Time'} (RET_VAL := #R, OUT := #T);\n  CALL CONVERT {dest_type := 'Real'; src_type := 'LReal'} (IN := #X, OUT => #Y);\n  CALL T_CONV {dest_type := 'DTL'; src_type := 'Date_And_Time'} (IN := #D, OUT => #L);\n  CALL WR_LOC_T {loctime_type := 'DTL'} (LDT := #L, RET_VAL => #R);\n  CALL POKE_BLK {number_type := 'DInt'} (AREA1 := #A, AREA2 := #B, COUNT := #C);\nEND_FUNCTION\n";
    // The RD_LOC_T call-site pragma does not hide a changed destination or operand.
    assert_equal("awl", build_call, export_call);
    assert_differs("awl", build_call, &export_call.replace("#Y", "#Z"));
    assert_differs(
        "awl",
        build_call,
        &export_call.replace("dest_type := 'Real'", "dest_type := 'Int'"),
    );

    let build_member =
        "FUNCTION_BLOCK FB1\nVAR_INPUT\n  M : BOOL;\nEND_VAR\nBEGIN\nEND_FUNCTION_BLOCK\n";
    let export_member = "FUNCTION_BLOCK \"FB1\"\nVAR_INPUT\n  M { S7_SetPoint := 'False'} : Bool;\nEND_VAR\nBEGIN\nEND_FUNCTION_BLOCK\n";
    assert_equal("awl", build_member, export_member);
    assert_differs(
        "awl",
        build_member,
        &export_member.replace("S7_SetPoint := 'False'", "S7_SetPoint := 'Maybe'"),
    );
    let build_setpoint = "FUNCTION_BLOCK FB1\nVAR_INPUT\n  M { S7_SetPoint := 'False'} : BOOL;\nEND_VAR\nBEGIN\nEND_FUNCTION_BLOCK\n";
    assert_differs(
        "awl",
        build_setpoint,
        &export_member.replace("S7_SetPoint := 'False'", "S7_SetPoint := 'True'"),
    );

    let build_inst = "FUNCTION_BLOCK FB1\nVAR\n  T : DTL;\n  U : IEC_TIMER;\nEND_VAR\nBEGIN\nEND_FUNCTION_BLOCK\n";
    let export_inst = "FUNCTION_BLOCK \"FB1\"\nVAR\n  T {InstructionName := 'DTL'; LibVersion := '1.0'} : DTL;\n  U {InstructionName := 'IEC_TIMER'; LibVersion := '1.0'} : IEC_TIMER;\nEND_VAR\nBEGIN\nEND_FUNCTION_BLOCK\n";
    assert_equal("awl", build_inst, export_inst);
    assert_differs("awl", build_inst, &export_inst.replace(": DTL", ": TON"));
    assert_differs(
        "awl",
        build_inst,
        &export_inst.replace("LibVersion := '1.0'", "LibVersion := '2.0'"),
    );
}

#[test]
fn real_1_timer_state_defaults_do_not_hide_changed_values() {
    let build =
        "DATA_BLOCK DB1\nVERSION : 0.0\nSTRUCT\n  T : TON;\nEND_STRUCT\nBEGIN\nEND_DATA_BLOCK\n";
    let export = "DATA_BLOCK \"DB1\"\nVERSION : 0.0\nSTRUCT\n  T : TON;\nEND_STRUCT\nBEGIN\n  T.ST := T#0ms;\n  T.ET := T#0ms;\n  T.RU := FALSE;\n  T.Q := FALSE;\nEND_DATA_BLOCK\n";
    assert_equal_with("db", "DB1", build, export, &BuildSources::new());
    for (from, to) in [
        ("T.ST := T#0ms", "T.ST := T#1ms"),
        ("T.ET := T#0ms", "T.ET := T#1ms"),
        ("T.RU := FALSE", "T.RU := TRUE"),
        ("T.Q := FALSE", "T.Q := TRUE"),
    ] {
        assert_differs("db", build, &export.replace(from, to));
    }
}

#[test]
fn card_verify_2_timer_defaults_require_a_declared_timer_parent() {
    // Timer parent in a global DB declaration: export-only default state is spelling.
    let build =
        "DATA_BLOCK DB1\nVERSION : 0.0\nSTRUCT\n  T : TON;\nEND_STRUCT\nBEGIN\nEND_DATA_BLOCK\n";
    let export = "DATA_BLOCK \"DB1\"\nVERSION : 0.0\nSTRUCT\n  T : TON;\nEND_STRUCT\nBEGIN\n  T.ST := T#0ms;\n  T.ET := T#0ms;\n  T.RU := FALSE;\n  T.Q := FALSE;\nEND_DATA_BLOCK\n";
    assert_equal_with("db", "DB1", build, export, &BuildSources::new());

    // Timer parent in an FB declaration of an instance DB, including a nested FB type.
    let mut sources = BuildSources::new();
    sources.insert(
        "FB1",
        "FUNCTION_BLOCK FB1\nVAR\n  T : IEC_TIMER;\n  Inner : \"FB2\";\nEND_VAR\nBEGIN\nEND_FUNCTION_BLOCK\n"
            .to_owned(),
    );
    sources.insert(
        "FB2",
        "FUNCTION_BLOCK FB2\nVAR\n  U : TON_TIME;\nEND_VAR\nBEGIN\nEND_FUNCTION_BLOCK\n".to_owned(),
    );
    let build_inst = "DATA_BLOCK DB1\nFB 1\nBEGIN\nEND_DATA_BLOCK\n";
    let export_inst = "DATA_BLOCK \"DB1\"\n\"FB1\"\nBEGIN\n  T.Q := FALSE;\n  Inner.U.Q := FALSE;\nEND_DATA_BLOCK\n";
    assert_equal_with("db", "DB1", build_inst, export_inst, &sources);

    // Timer parent in a UDT declaration of a UDT DB.
    let mut udt_sources = BuildSources::new();
    udt_sources.insert(
        "UDT1",
        "TYPE \"UDT1\"\nVERSION : 0.1\nSTRUCT\n  T : TOF_TIME;\nEND_STRUCT;\nEND_TYPE\n".to_owned(),
    );
    let build_udt = "DATA_BLOCK DB1\nVERSION : 0.1\n\"UDT1\"\nBEGIN\nEND_DATA_BLOCK\n";
    let export_udt =
        "DATA_BLOCK \"DB1\"\nVERSION : 0.1\n\"UDT1\"\nBEGIN\n  T.ST := T#0ms;\nEND_DATA_BLOCK\n";
    assert_equal_with("db", "DB1", build_udt, export_udt, &udt_sources);

    // A plain struct member named Q with its own initial value is not a timer state.
    let plain_build = "DATA_BLOCK DB1\nVERSION : 0.0\nSTRUCT\n  Q : BOOL := TRUE;\nEND_STRUCT\nBEGIN\nEND_DATA_BLOCK\n";
    let plain_export = "DATA_BLOCK \"DB1\"\nVERSION : 0.0\nSTRUCT\n  Q : Bool;\nEND_STRUCT\nBEGIN\n  Q := FALSE;\nEND_DATA_BLOCK\n";
    assert_differs("db", plain_build, plain_export);

    // A parent whose type cannot be found in the build stays differs.
    let unknown_build = "DATA_BLOCK DB1\nVERSION : 0.0\nSTRUCT\n  T : MYSTERY;\nEND_STRUCT\nBEGIN\nEND_DATA_BLOCK\n";
    let unknown_export = "DATA_BLOCK \"DB1\"\nVERSION : 0.0\nSTRUCT\n  T : MYSTERY;\nEND_STRUCT\nBEGIN\n  T.Q := FALSE;\nEND_DATA_BLOCK\n";
    assert_differs("db", unknown_build, unknown_export);
}

#[test]
fn real_1_empty_comments_repeated_title_and_ob_system_inputs() {
    let build = "FUNCTION FC1 : VOID\nTITLE = Demo\nBEGIN\n  X := TRUE;\nEND_FUNCTION\n";
    let export = "FUNCTION \"FC1\" : VOID\nTITLE = Demo\n//Demo\n//\nBEGIN\n  //\n  X := TRUE;\nEND_FUNCTION\n";
    assert_equal("awl", build, export);
    assert_differs("awl", build, &export.replace("//Demo", "//Other"));
    assert_differs(
        "awl",
        build,
        &export.replace("  X := TRUE;", "  X := FALSE;"),
    );

    let build_ob = "ORGANIZATION_BLOCK OB1\nTITLE = Main\nVERSION : 0.1\nVAR_INPUT\n  Initial_Call : BOOL;\n  Remanence : BOOL;\nEND_VAR\nBEGIN\n  X := TRUE;\nEND_ORGANIZATION_BLOCK\n";
    let export_ob = "ORGANIZATION_BLOCK \"OB1\"\nTITLE = Main\nVERSION : 0.1\nBEGIN\n  X := TRUE;\nEND_ORGANIZATION_BLOCK\n";
    assert_equal("awl", build_ob, export_ob);
    let user_input = build_ob.replace(
        "  Remanence : BOOL;",
        "  Remanence : BOOL;\n  Extra : BOOL;",
    );
    assert_differs("awl", &user_input, export_ob);
    let exported_input = export_ob.replace("BEGIN", "VAR_INPUT\n  Extra : BOOL;\nEND_VAR\nBEGIN");
    assert_differs("awl", build_ob, &exported_input);
}

#[test]
fn real_1_export_names_with_dots_pair_with_safe_build_names() {
    let udt_build = "TYPE \"A.B\"\nVERSION : 0.0\nSTRUCT\n  X : Int;\nEND_STRUCT;\nEND_TYPE\n";
    let udt_export = "TYPE \"A.B\"\nVERSION : 0.1\nSTRUCT\n  X : Int;\nEND_STRUCT;\nEND_TYPE\n";
    let f = fixture(
        "dot_name_pair",
        &[("A_B.udt", udt_build)],
        &[("A_B", "A_B.udt")],
        &[("A.B.udt", udt_export)],
    );
    let (equal, _, differs, missing, extra) = f.report.counts();
    assert_eq!(
        (equal, differs, missing, extra),
        (1, 0, 0, 0),
        "{}",
        f.report.render_text()
    );
}

#[test]
fn real_1_percent_db_and_block_refs_and_array_init() {
    let build = "FUNCTION FC1 : VOID\nBEGIN\n  L DB10.DBW 12;\n  UC FB 20;\nEND_FUNCTION\n";
    let export = "FUNCTION \"FC1\" : VOID\nBEGIN\n  L %DB10.DBW12;\n  UC %FB20;\nEND_FUNCTION\n";
    assert_equal("awl", build, export);

    // Near pair: different DB offset still differs.
    let bad = "FUNCTION \"FC1\" : VOID\nBEGIN\n  L %DB10.DBW14;\n  UC %FB20;\nEND_FUNCTION\n";
    assert_differs("awl", build, bad);

    let build_arr = "FUNCTION_BLOCK FB1\nVAR\n  A : ARRAY[1..2] OF CHAR := 'L', 'D';\nEND_VAR\nBEGIN\nEND_FUNCTION_BLOCK\n";
    let export_arr = "FUNCTION_BLOCK \"FB1\"\nVAR\n  A : Array[1..2] of Char := ['L', 'D'];\nEND_VAR\nBEGIN\nEND_FUNCTION_BLOCK\n";
    assert_equal("awl", build_arr, export_arr);

    let bad_arr = "FUNCTION_BLOCK \"FB1\"\nVAR\n  A : Array[1..2] of Char := ['L', 'E'];\nEND_VAR\nBEGIN\nEND_FUNCTION_BLOCK\n";
    assert_differs("awl", build_arr, bad_arr);
}

#[test]
fn real_1_bool_array_element_and_char_default_omission() {
    let mut sources = BuildSources::new();
    sources.insert(
        "DB1",
        "DATA_BLOCK DB 1\nVERSION : 0.0\nSTRUCT\n  BITS : ARRAY[1..16] OF BOOL;\nEND_STRUCT\nBEGIN\nEND_DATA_BLOCK\n"
            .to_owned(),
    );
    let build = "FUNCTION FC1 : VOID\nBEGIN\n  O DB1.DBX 0.1;\nEND_FUNCTION\n";
    let export = "FUNCTION \"FC1\" : VOID\nBEGIN\n  O \"DB1\".BITS[2];\nEND_FUNCTION\n";
    assert!(matches!(
        outcome_with("awl", "FC1", build, export, &sources),
        BlockOutcome::Equal { .. }
    ));

    let wrong_bit = "FUNCTION FC1 : VOID\nBEGIN\n  O DB1.DBX 0.2;\nEND_FUNCTION\n";
    assert!(matches!(
        outcome_with("awl", "FC1", wrong_bit, export, &sources),
        BlockOutcome::Differs { .. }
    ));

    let mut inst_sources = BuildSources::new();
    inst_sources.insert(
        "FB1",
        "FUNCTION_BLOCK FB1\nVAR\n  C : CHAR;\n  D : CHAR := 'X';\nEND_VAR\nBEGIN\nEND_FUNCTION_BLOCK\n"
            .to_owned(),
    );
    let db_ok = "DATA_BLOCK DB1\nFB 1\nBEGIN\n  C := ' ';\nEND_DATA_BLOCK\n";
    let db_exp = "DATA_BLOCK \"DB1\"\n\"FB1\"\nBEGIN\nEND_DATA_BLOCK\n";
    assert!(matches!(
        outcome_with("db", "DB1", db_ok, db_exp, &inst_sources),
        BlockOutcome::Equal { .. }
    ));

    // Near pair: non-space CHAR or CHAR with initial value omitted still differs.
    let db_non_space = "DATA_BLOCK DB1\nFB 1\nBEGIN\n  C := 'A';\nEND_DATA_BLOCK\n";
    assert!(matches!(
        outcome_with("db", "DB1", db_non_space, db_exp, &inst_sources),
        BlockOutcome::Differs { .. }
    ));
    let db_has_init = "DATA_BLOCK DB1\nFB 1\nBEGIN\n  D := ' ';\nEND_DATA_BLOCK\n";
    assert!(matches!(
        outcome_with("db", "DB1", db_has_init, db_exp, &inst_sources),
        BlockOutcome::Differs { .. }
    ));
}

#[test]
fn real_1_cp1252_build_file_reads_latin1_char() {
    let dir = std::env::temp_dir().join(format!("sclbench-tia-cp1252-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join("fb.awl");
    // 0xfc is 'ü' in Windows-1252.
    std::fs::write(&p, b"VAR C : CHAR := '\xfc'; END_VAR").unwrap();
    let Ok(text) = read_text(&p) else {
        panic!("read_text failed");
    };
    assert!(text.contains("'\u{00fc}'"), "{text:?}");
    assert!(!text.contains('\u{fffd}'), "{text:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn real_1_global_db_dropped_decl_init_still_verifies_begin() {
    let build = "DATA_BLOCK DB1\nSTRUCT\n  V : WORD := W#16#404;\nEND_STRUCT\nBEGIN\n  V := W#16#404;\nEND_DATA_BLOCK\n";
    let export = "DATA_BLOCK \"DB1\"\nSTRUCT\n  V : Word;\nEND_STRUCT\nBEGIN\n  V := WORD#16#0404;\nEND_DATA_BLOCK\n";
    assert_equal("db", build, export);

    // Near pair: if BEGIN also drops the non-default start value, it still differs.
    let dropped_begin =
        "DATA_BLOCK \"DB1\"\nSTRUCT\n  V : Word;\nEND_STRUCT\nBEGIN\nEND_DATA_BLOCK\n";
    assert_differs("db", build, dropped_begin);
}

#[test]
fn real_2_dropped_db_decl_init_checked_against_begin_and_arrays() {
    // Scalar: dropped decl init lost from both BEGIN sections -> differs naming member & value.
    let build_lost = "DATA_BLOCK DB1\nSTRUCT\n  DB_VERSION : WORD := W#16#404;\nEND_STRUCT\nBEGIN\nEND_DATA_BLOCK\n";
    let export_lost =
        "DATA_BLOCK \"DB1\"\nSTRUCT\n  DB_VERSION : Word;\nEND_STRUCT\nBEGIN\nEND_DATA_BLOCK\n";
    let diff = assert_differs("db", build_lost, export_lost);
    assert!(diff.reason.contains("DB_VERSION"), "{}", diff.reason);
    assert!(diff.reason.contains("404"), "{}", diff.reason);

    // Scalar: dropped decl init preserved in export BEGIN with matching value -> equal.
    let export_kept = "DATA_BLOCK \"DB1\"\nSTRUCT\n  DB_VERSION : Word;\nEND_STRUCT\nBEGIN\n  DB_VERSION := WORD#16#0404;\nEND_DATA_BLOCK\n";
    assert_equal("db", build_lost, export_kept);

    // Scalar: dropped decl init preserved in export BEGIN with DIFFERENT value -> differs.
    let export_wrong = "DATA_BLOCK \"DB1\"\nSTRUCT\n  DB_VERSION : Word;\nEND_STRUCT\nBEGIN\n  DB_VERSION := WORD#16#0405;\nEND_DATA_BLOCK\n";
    assert_differs("db", build_lost, export_wrong);

    // Scalar default value dropped everywhere -> equal.
    let build_def =
        "DATA_BLOCK DB1\nSTRUCT\n  V : WORD := W#16#0;\nEND_STRUCT\nBEGIN\nEND_DATA_BLOCK\n";
    let export_def = "DATA_BLOCK \"DB1\"\nSTRUCT\n  V : Word;\nEND_STRUCT\nBEGIN\nEND_DATA_BLOCK\n";
    assert_equal("db", build_def, export_def);

    // Array: all elements covered in export BEGIN -> equal.
    let build_arr = "DATA_BLOCK DB1\nSTRUCT\n  A : ARRAY[1..2] OF INT := 5;\nEND_STRUCT\nBEGIN\nEND_DATA_BLOCK\n";
    let export_arr_ok = "DATA_BLOCK \"DB1\"\nSTRUCT\n  A : Array[1..2] of Int;\nEND_STRUCT\nBEGIN\n  A[1] := 5;\n  A[2] := 5;\nEND_DATA_BLOCK\n";
    assert_equal("db", build_arr, export_arr_ok);

    // Array: second element missing in export BEGIN -> differs naming A[2].
    let export_arr_miss = "DATA_BLOCK \"DB1\"\nSTRUCT\n  A : Array[1..2] of Int;\nEND_STRUCT\nBEGIN\n  A[1] := 5;\nEND_DATA_BLOCK\n";
    let diff_arr = assert_differs("db", build_arr, export_arr_miss);
    assert!(diff_arr.reason.contains("A[2]"), "{}", diff_arr.reason);
}

#[test]
fn real_2_moved_safety_comment_only_in_export_header() {
    let build = "FUNCTION_BLOCK FB1\n//CRC=1111/IDB=2222\nAUTHOR : A1\nVERSION : 1.0\nVAR_INPUT\n  X : BOOL;\nEND_VAR\nBEGIN\nEND_FUNCTION_BLOCK\n";
    // In header (after VERSION, before VAR_INPUT) -> equal.
    let export_hdr = "FUNCTION_BLOCK \"FB1\"\nAUTHOR : A1\nVERSION : 1.0\n//CRC=1111/IDB=2222\nVAR_INPUT\n  X : Bool;\nEND_VAR\nBEGIN\nEND_FUNCTION_BLOCK\n";
    assert_equal("awl", build, export_hdr);

    // After VAR_INPUT (inside declaration section) -> differs.
    let export_in_var = "FUNCTION_BLOCK \"FB1\"\nAUTHOR : A1\nVERSION : 1.0\nVAR_INPUT\n  //CRC=1111/IDB=2222\n  X : Bool;\nEND_VAR\nBEGIN\nEND_FUNCTION_BLOCK\n";
    assert_differs("awl", build, export_in_var);

    // After BEGIN (in body) -> differs.
    let export_in_body = "FUNCTION_BLOCK \"FB1\"\nAUTHOR : A1\nVERSION : 1.0\nVAR_INPUT\n  X : Bool;\nEND_VAR\nBEGIN\n  //CRC=1111/IDB=2222\nEND_FUNCTION_BLOCK\n";
    assert_differs("awl", build, export_in_body);
}

#[test]
fn named_tags_match_exact_address_case_insensitive_quoted_or_not_and_count_apart() {
    let table = TagTable::parse(
        "MotorRun\tBool\t%Q4.0\tMain motor\nPressure\tInt\t%MW270\t\nRawIn\tWord\t%IW288:P\t\n",
    );
    let build = "FUNCTION FC1 : VOID\nBEGIN\n  A %Q4.0;\n  L %MW270;\n  L %IW288:P;\n  L %MW300;\nEND_FUNCTION\n";
    let export = "FUNCTION \"FC1\" : VOID\nBEGIN\n  A \"motorrun\";\n  L PRESSURE;\n  L \"RawIn\":P;\n  L \"Tag__1\";\nEND_FUNCTION\n";
    match outcome_with_tags("awl", "FC1", build, export, &table) {
        BlockOutcome::Equal {
            automatic_tags,
            named_tags,
            ..
        } => {
            assert_eq!(named_tags, 3);
            assert_eq!(automatic_tags, 1);
        }
        other => panic!("expected equal, got {}", describe(&other)),
    }

    // Wrong address for a listed name -> differs.
    let wrong_addr_build = "FUNCTION FC1 : VOID\nBEGIN\n  L %MW272;\nEND_FUNCTION\n";
    let wrong_addr_exp = "FUNCTION \"FC1\" : VOID\nBEGIN\n  L \"Pressure\";\nEND_FUNCTION\n";
    assert!(matches!(
        outcome_with_tags("awl", "FC1", wrong_addr_build, wrong_addr_exp, &table),
        BlockOutcome::Differs { .. }
    ));

    // Peripheral suffix mismatch -> differs.
    let bad_periph_exp = "FUNCTION \"FC1\" : VOID\nBEGIN\n  L \"RawIn\";\nEND_FUNCTION\n";
    let bad_periph_build = "FUNCTION FC1 : VOID\nBEGIN\n  L %IW288:P;\nEND_FUNCTION\n";
    assert!(matches!(
        outcome_with_tags("awl", "FC1", bad_periph_build, bad_periph_exp, &table),
        BlockOutcome::Differs { .. }
    ));

    // Automatic Tag_<n> for an address that has a listed name -> differs.
    let auto_for_named_build = "FUNCTION FC1 : VOID\nBEGIN\n  L %MW270;\nEND_FUNCTION\n";
    let auto_for_named_exp = "FUNCTION \"FC1\" : VOID\nBEGIN\n  L \"Tag__7\";\nEND_FUNCTION\n";
    match outcome_with_tags(
        "awl",
        "FC1",
        auto_for_named_build,
        auto_for_named_exp,
        &table,
    ) {
        BlockOutcome::Differs { diff, .. } => {
            assert!(diff.reason.contains("Pressure"), "{}", diff.reason);
        }
        other => panic!("expected differs, got {}", describe(&other)),
    }

    // Local variable `#Pressure` with the same name as a tag is never taken as the tag.
    let local_build = "FUNCTION FC1 : VOID\nBEGIN\n  L %MW270;\nEND_FUNCTION\n";
    let local_exp = "FUNCTION \"FC1\" : VOID\nBEGIN\n  L #Pressure;\nEND_FUNCTION\n";
    assert!(matches!(
        outcome_with_tags("awl", "FC1", local_build, local_exp, &table),
        BlockOutcome::Differs { .. }
    ));

    // Report counts named tags separately from automatic tags.
    let f = fixture(
        "named_tags_report",
        &[
            (
                "FC1.awl",
                "FUNCTION FC1 : VOID\nBEGIN\n  L %MW270;\n  L %MW300;\nEND_FUNCTION\n",
            ),
            ("tia-tags.txt", "Pressure\tInt\t%MW270\t\n"),
        ],
        &[("FC1", "FC1.awl")],
        &[(
            "FC1.awl",
            "FUNCTION \"FC1\" : VOID\nBEGIN\n  L \"Pressure\";\n  L \"Tag__1\";\nEND_FUNCTION\n",
        )],
    );
    assert_eq!(f.report.named_tags, 1);
    assert_eq!(f.report.automatic_tags, 1);
    let text = f.report.render_text();
    assert!(text.contains("1 named tags, 1 automatic tags"), "{text}");
    assert!(
        text.contains("1 named tags, matched against tia-tags.txt"),
        "{text}"
    );
    let json = f.report.json_value();
    assert_eq!(json["counts"]["named_tags"], 1);
    assert_eq!(json["counts"]["automatic_tags"], 1);
    assert_eq!(json["blocks"][0]["named_tags"], 1);
    assert_eq!(json["blocks"][0]["automatic_tags"], 1);
}

// A block renamed in TIA Portal is matched with its build text through
// tia-block-names.txt: its export file and the names inside it follow the
// rename, the build keeps the number names.
#[test]
fn renamed_blocks_match_their_build_text() {
    let build_fc = "FUNCTION FC10 : VOID\nBEGIN\n  \"FC2\"(IN := TRUE);\nEND_FUNCTION\n";
    let build_db = "DATA_BLOCK DB20\nSTRUCT\n  X : INT;\nEND_STRUCT\nBEGIN\nEND_DATA_BLOCK\n";
    let export_fc = "FUNCTION \"Start\" : VOID\nBEGIN\n  \"Helper\"(IN := TRUE);\nEND_FUNCTION\n";
    let export_db = "DATA_BLOCK \"Motor\"\nSTRUCT\n  X : Int;\nEND_STRUCT\nBEGIN\nEND_DATA_BLOCK\n";
    let f = fixture_with_names(
        "renamed",
        &[("FC10.scl", build_fc), ("DB20.db", build_db)],
        &[("FC10", "FC10.scl"), ("DB20", "DB20.db")],
        &[("Start.scl", export_fc), ("Motor.db", export_db)],
        &[("FC10", "Start"), ("DB20", "Motor"), ("FC2", "Helper")],
    );
    let statuses: Vec<_> = f
        .report
        .blocks
        .iter()
        .map(|b| (b.block.as_str(), matches!(b.status, Status::Equal { .. })))
        .collect();
    assert_eq!(statuses, vec![("FC10", true), ("DB20", true)]);
}

#[test]
fn renamed_export_stem_with_sanitized_name_still_matches() {
    let build = "FUNCTION FC1 : VOID\nBEGIN\nEND_FUNCTION\n";
    let export = "FUNCTION \"Pump 2\" : VOID\nBEGIN\nEND_FUNCTION\n";
    let f = fixture_with_names(
        "renamed_stem",
        &[("FC1.scl", build)],
        &[("FC1", "FC1.scl")],
        &[("Pump 2.scl", export)],
        &[("FC1", "Pump 2")],
    );
    assert!(matches!(f.report.blocks[0].status, Status::Equal { .. }));
}

#[test]
fn block_names_are_restored_only_where_a_block_stands() {
    let reverse = BTreeMap::from([("MOTOR".to_owned(), "FB5".to_owned())]);
    for (text, want) in [
        ("CALL \"Motor\", \"Data\"\n", "CALL \"FB5\", \"Data\"\n"),
        ("L \"Data\".\"Motor\"\n", "L \"Data\".\"Motor\"\n"),
        ("// 5\" pipe\nCALL \"Motor\"", "// 5\" pipe\nCALL \"FB5\""),
    ] {
        assert_eq!(restore_block_names(text, &reverse), want);
    }
}

// Rule: TIA adds an empty NETWORK before END when a block's body is empty.
// Equal only when the network holds no code, no title text and no comment.
#[test]
fn rule_empty_body_added_network() {
    let build = "FUNCTION FC1 : VOID\nBEGIN\nEND_FUNCTION\n";
    let export = "FUNCTION \"FC1\" : VOID\nBEGIN\nNETWORK\nTITLE = \nEND_FUNCTION\n";
    assert_equal("awl", build, export);
    let build_ob =
        "ORGANIZATION_BLOCK OB1\nVAR_TEMP\n  T : INT;\nEND_VAR\nBEGIN\nEND_ORGANIZATION_BLOCK\n";
    let export_ob = "ORGANIZATION_BLOCK \"OB1\"\nVAR_TEMP\n  T : Int;\nEND_VAR\nBEGIN\nNETWORK\nTITLE = \nEND_ORGANIZATION_BLOCK\n";
    assert_equal("awl", build_ob, export_ob);

    // Near pairs: code, a title text or a comment in the added network differs.
    let with_code = "FUNCTION \"FC1\" : VOID\nBEGIN\nNETWORK\nTITLE = \n  L 1;\nEND_FUNCTION\n";
    assert_differs("awl", build, with_code);
    let with_title = "FUNCTION \"FC1\" : VOID\nBEGIN\nNETWORK\nTITLE = Start\nEND_FUNCTION\n";
    assert_differs("awl", build, with_title);
    let with_comment = "FUNCTION \"FC1\" : VOID\nBEGIN\nNETWORK\n// note\nEND_FUNCTION\n";
    assert_differs("awl", build, with_comment);
    // Near pair: a block that is not empty still compares its first network.
    let body_build = "FUNCTION FC1 : VOID\nBEGIN\nNETWORK\nTITLE = A\n  L 1;\nEND_FUNCTION\n";
    let body_export = "FUNCTION \"FC1\" : VOID\nBEGIN\nNETWORK\nTITLE = A\n  L 2;\nEND_FUNCTION\n";
    assert_differs("awl", body_build, body_export);
    // Near pair: an empty network added after code is not an empty body.
    let added = "FUNCTION \"FC1\" : VOID\nBEGIN\nNETWORK\nTITLE = A\n  L 1;\nNETWORK\nTITLE = \nEND_FUNCTION\n";
    assert_differs("awl", body_build, added);
}

// Rule: TIA names system functions by their TIA name; the build's own table
// gives the names TIA knows. An unknown name stays a difference.
#[test]
fn rule_system_function_names_by_the_build_table() {
    let build = "FUNCTION FC1 : VOID\nBEGIN\n  CALL SFC   20 (SRCBLK := #A, DSTBLK := #B);\n  CALL SFC   51 (REQ := TRUE);\nEND_FUNCTION\n";
    let export = "FUNCTION \"FC1\" : VOID\nBEGIN\n  CALL BLKMOV (SRCBLK := #A, DSTBLK := #B);\n  CALL RDSYSST (REQ := TRUE);\nEND_FUNCTION\n";
    assert_equal("awl", build, export);

    // Near pair: a known name with another TIA name differs.
    let wrong = "FUNCTION \"FC1\" : VOID\nBEGIN\n  CALL FILL (SRCBLK := #A, DSTBLK := #B);\n  CALL RDSYSST (REQ := TRUE);\nEND_FUNCTION\n";
    assert_differs("awl", build, wrong);
    // Near pair: an unknown system function stays a difference.
    let unknown_build = "FUNCTION FC1 : VOID\nBEGIN\n  CALL SFC   99 (X := 1);\nEND_FUNCTION\n";
    let unknown_export =
        "FUNCTION \"FC1\" : VOID\nBEGIN\n  CALL NOT_A_NAME (X := 1);\nEND_FUNCTION\n";
    assert_differs("awl", unknown_build, unknown_export);
}

// Rule: a peripheral address keeps its width (`PIW 78` is IW78, not I78), so
// the named tag with width matches and a wrong width or address still differs.
#[test]
fn rule_peripheral_address_keeps_width_for_named_tags() {
    let table = TagTable::parse("EW78\tWord\t%IW78\tinput\n");
    let build = "FUNCTION FC1 : VOID\nBEGIN\n  L PIW 78;\n  T \"EW78\";\nEND_FUNCTION\n";
    let export = "FUNCTION \"FC1\" : VOID\nBEGIN\n  L \"EW78\":P;\n  T \"EW78\";\nEND_FUNCTION\n";
    match outcome_with_tags("awl", "FC1", build, export, &table) {
        BlockOutcome::Equal { named_tags, .. } => assert_eq!(named_tags, 1),
        other => panic!("expected equal, got {}", describe(&other)),
    }
    // Near pair: the table maps the name to another address.
    let other = TagTable::parse("EW78\tWord\t%IW79\tinput\n");
    let diff = outcome_with_tags("awl", "FC1", build, export, &other);
    assert!(
        matches!(diff, BlockOutcome::Differs { .. }),
        "{}",
        describe(&diff)
    );
    // Near pair: wrong width in the export address (`EP` suffix or IW vs ID).
    let wrong_width =
        "FUNCTION \"FC1\" : VOID\nBEGIN\n  L \"EW78\":P;\n  T \"EB78\";\nEND_FUNCTION\n";
    assert_differs("awl", build, wrong_width);
}

// Rule: a build header comment before NAME may stand later in the export's
// header; it is counted as its own note. A lost or changed comment differs.
#[test]
fn rule_header_comment_moved_into_export_header_is_noted() {
    let build = "FUNCTION FC1 : VOID\nTITLE =\n{ S7_Optimized_Access := 'FALSE' }\n// K-TASTEN\nNAME : K_TASTEN\nVERSION : 0.0\nBEGIN\nNETWORK\nTITLE = A\n  L 1;\nEND_FUNCTION\n";
    let export = "FUNCTION \"FC1\" : Void\n{ S7_Optimized_Access := 'FALSE' }\nNAME : K_TASTEN\nVERSION : 0.0\n// K-TASTEN\nBEGIN\nNETWORK\nTITLE = A\n  L 1;\nEND_FUNCTION\n";
    let f = fixture(
        "moved_header_comment",
        &[("FC1.awl", build)],
        &[("FC1", "FC1.awl")],
        &[("FC1.awl", export)],
    );
    match &f.report.blocks[0].status {
        Status::Equal { moved_comments, .. } => assert_eq!(*moved_comments, 1),
        other => panic!("expected equal, got {other:?}"),
    }
    let text = f.report.render_text();
    assert!(text.contains("1 moved header comment"), "{text}");
    assert!(
        text.contains("1 moved header comments"),
        "total note line: {text}"
    );

    // Near pair: the comment is lost in the export -> differs.
    let lost = export.replace("// K-TASTEN\n", "");
    let f_lost = fixture(
        "moved_header_comment_lost",
        &[("FC1.awl", build)],
        &[("FC1", "FC1.awl")],
        &[("FC1.awl", lost.as_str())],
    );
    assert!(matches!(
        f_lost.report.blocks[0].status,
        Status::Differs { .. }
    ));
    // Near pair: changed comment text -> differs.
    let changed = export.replace("// K-TASTEN", "// OTHER");
    let f_changed = fixture(
        "moved_header_comment_changed",
        &[("FC1.awl", build)],
        &[("FC1", "FC1.awl")],
        &[("FC1.awl", changed.as_str())],
    );
    assert!(matches!(
        f_changed.report.blocks[0].status,
        Status::Differs { .. }
    ));
    // Near pair: the comment in the body instead of the header -> differs.
    let in_body = "FUNCTION \"FC1\" : Void\nNAME : K_TASTEN\nVERSION : 0.0\nBEGIN\n// K-TASTEN\nNETWORK\nTITLE = A\n  L 1;\nEND_FUNCTION\n";
    let f_body = fixture(
        "moved_header_comment_body",
        &[("FC1.awl", build)],
        &[("FC1", "FC1.awl")],
        &[("FC1.awl", in_body)],
    );
    assert!(matches!(
        f_body.report.blocks[0].status,
        Status::Differs { .. }
    ));
}

// Rule: DB pointer literals with a DB number keep their spacing rewrite.
#[test]
fn rule_db_pointer_spacing() {
    let build = "FUNCTION FC1 : VOID\nBEGIN\n  CALL SFC 51 (DR := P#DB109.DBX 0.0 BYTE 16);\nEND_FUNCTION\n";
    let export = "FUNCTION \"FC1\" : VOID\nBEGIN\n  CALL RDSYSST (DR := P#DB109.DBX0.0 BYTE 16);\nEND_FUNCTION\n";
    assert_equal("awl", build, export);
    let wrong = "FUNCTION \"FC1\" : VOID\nBEGIN\n  CALL RDSYSST (DR := P#DB109.DBX1.0 BYTE 16);\nEND_FUNCTION\n";
    assert_differs("awl", build, wrong);
}
