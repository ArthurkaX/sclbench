use super::*;
use crate::project::globals::SYMBOLS;
use crate::project::names::Names;
use crate::project::view::FcReturn;
use crate::symbols::{SymbolTable, TableRow};
use sclbench_db::{NameRow, NameSource, NameStatus, VarRef};
use sclbench_s7p::SubblockKind;
use sclbench_s7p::{Block, Subblock};

fn bytes(hex: &str) -> Vec<u8> {
    hex.split_whitespace()
        .map(|byte| u8::from_str_radix(byte, 16).expect("hex"))
        .collect()
}

fn block(
    kind: BlockType,
    number: u32,
    language: u32,
    sub: u32,
    interface: Vec<u8>,
    code: Vec<u8>,
) -> Block {
    Block {
        problems: Vec::new(),
        id: String::new(),
        kind,
        number,
        language: Language::from_code(language),
        family: Vec::new(),
        name: Vec::new(),
        author: Vec::new(),
        version: Vec::new(),
        subblocks: vec![Subblock {
            kind: SubblockKind::from_code(sub),
            instance_access: None,
            language: Language::from_code(language),
            lengths: [code.len(), interface.len(), 0],
            local_data_length: 0,
            code,
            interface,
            extra: Vec::new(),
            timestamp1: Vec::new(),
            timestamp2: Vec::new(),
            author: Vec::new(),
            family: Vec::new(),
            name: Vec::new(),
            version: Vec::new(),
        }],
    }
}

/// FC7 of SCL: `OUT0 := ABS(IN0)` with five inputs (the code and record
/// of oracle lift109 FC 3200, as an upload keeps it: no declaration text).
/// FB10 without code and its instance DB15 (the records of oracle lift16
/// FB 1762, as `set_values` tests them); OB1, copied.
pub(super) fn blocks() -> Vec<Block> {
    let fc_code = bytes(
        "68 1d 68 2c 41 61 00 10 fb c2 00 02 30 07 00 00 21 a0 70 02 ff f8 00 03 09 00 \
         fb c6 00 0c 68 1c 00 61 00 10 68 2c 65 00",
    );
    let fc_record = bytes(
        "01 00 00 1b 00 00 00 05 01 05 01 07 01 08 01 05 01 05 02 07 02 08 02 01 02 10 \
         05 01 01 00 08 00 05 05",
    );
    let list = [
        0x05, 0x09, 0x07, 0x09, 0x07, 0x02, 0x01, 0x02, 0x05, 0x0c, 0x08, 0x0c, 0x01, 0x0c,
    ];
    let values = [
        0xff, 0xff, 0x02, 0, 0, 0, 0xff, 0x7f, 0, 0, 0x50, 0x40, 0x01,
    ];
    let fb_record = [&[0x01, 0, 0, 0x0e, 0, 0x0d, 0][..], &list, &values].concat();
    let db_record = [&[0x0a, 10, 0, 0x0e, 0, 0, 0][..], &list].concat();
    let image = vec![
        0, 4, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0x7f, 0xff, 0x40, 0x50, 0, 0, 0, 0,
    ];
    vec![
        block(BlockType::Fc, 7, 4, 12, fc_record, fc_code),
        block(BlockType::Fb, 10, 4, 14, fb_record, Vec::new()),
        block(BlockType::Db, 15, 1, 10, db_record, image),
        block(BlockType::Ob, 1, 1, 8, Vec::new(), Vec::new()),
    ]
}

fn row(id: i64, block: &str, var: &str, name: &str, status: NameStatus) -> NameRow {
    NameRow {
        id,
        var: VarRef {
            program: "00000001".into(),
            block: block.into(),
            var: var.into(),
        },
        name: name.into(),
        comment: String::new(),
        why: String::new(),
        source: NameSource::Agent,
        status,
        at: String::new(),
        superseded_by: None,
        data_type: String::new(),
    }
}

/// The build of [`blocks`] under the layer's rows with `statuses`:
/// `--proposed` opens the project with the proposals among the accepted.
fn built(statuses: &[NameStatus]) -> Built {
    let rows = [
        row(1, "FC7", "IN0", "speed", NameStatus::Accepted),
        row(2, "FC7", "OUT5", "magnitude", NameStatus::Proposed),
        row(3, "FB10", "IN0", "setpoint", NameStatus::Accepted),
    ];
    let names = Names::of_rows(&rows, "00000001", statuses);
    build_program(&ProgramView::of_blocks(blocks(), names))
}

/// The lifter takes FC7's code whatever the language, but an STL block
/// compiled from SCL is another block: it is copied, its names left out.
#[test]
fn a_block_not_written_in_scl_is_copied() {
    let mut list = blocks();
    list[0].language = Language::Stl;
    let rows = [row(1, "FC7", "IN0", "speed", NameStatus::Accepted)];
    let names = Names::of_rows(&rows, "00000001", &[NameStatus::Accepted]);
    let mut program = ProgramView::of_blocks(list, names);
    assert_eq!(program.drop_copied_names(), [("FC7".to_owned(), 1)]);
    let built = build_program(&program);
    assert!(
        built.files[ORDER].starts_with("FC7\tcopy\r\n"),
        "{}",
        built.files[ORDER]
    );
}

/// FB10 of STL is copied, and its instance DB15 with it: the DB's source
/// would compile against a declaration the copied FB of an upload lacks.
#[test]
fn the_instance_db_of_a_copied_fb_is_copied() {
    let mut list = blocks();
    list[1].language = Language::Stl;
    let built = build_program(&ProgramView::of_blocks(list, Names::default()));
    let order = &built.files[ORDER];
    assert!(order.contains("FB10\tcopy\r\n"), "{order}");
    assert!(order.contains("DB15\tcopy\r\n"), "{order}");
    assert!(!built.files.contains_key("db15.awl"));
}

/// An F-DB of an upload (language 34: Distributed Safety's, a real upload) is
/// copied with its positional names: compiled from its source it would come
/// out as a standard DB, which the F-program does not take.
#[test]
fn a_db_another_package_made_is_copied() {
    let mut list = blocks();
    list[2].language = Language::Other(34);
    let rows = [row(1, "DB15", "IN0", "speed", NameStatus::Accepted)];
    let names = Names::of_rows(&rows, "00000001", &[NameStatus::Accepted]);
    let mut program = ProgramView::of_blocks(list, names);
    assert_eq!(program.drop_copied_names(), [("DB15".to_owned(), 1)]);
    let built = build_program(&program);
    let order = &built.files[ORDER];
    assert!(order.contains("DB15\tcopy\r\n"), "{order}");
    assert!(!built.files.contains_key("db15.awl"));
}

/// A global F-DB a source names compiles from its source, the original put
/// back after (import of a rebuilt upload: SCL reached no member of the copied
/// F-DB); a standard DB, an instance F-DB (DB15 of FB10 as the fixture has
/// it) or an F-DB no source names is not among them.
#[test]
fn a_db_another_package_made_that_a_source_names_is_put_back() {
    let input = |block: &str, file: Option<&str>, needs: &[&str]| Input {
        block: block.to_owned(),
        file: file.map(str::to_owned),
        needs: needs.iter().map(|n| (*n).to_owned()).collect(),
    };
    for (language, global, fc_file, expected) in [
        (34, true, Some("fc7.scl"), vec!["DB15".to_owned()]),
        (34, false, Some("fc7.scl"), vec![]),
        (34, true, None, vec![]),
        (1, true, Some("fc7.scl"), vec![]),
    ] {
        let mut list = blocks();
        list[2].language = Language::from_code(language);
        if global {
            // a global DB's record starts with 5 (`mc7::db_origin`)
            list[2].subblocks[0].interface[0] = 5;
        }
        let program = ProgramView::of_blocks(list, Names::default());
        let inputs = [input("FC7", fc_file, &["DB15"]), input("DB15", None, &[])];
        let found: Vec<String> = named_foreign_dbs(&inputs, &program).into_iter().collect();
        assert_eq!(
            found, expected,
            "language {language}, global {global}, {fc_file:?}"
        );
    }
}

/// A DB copied for a value no literal gives compiles from its source when a
/// source names it (testproj mega DB230 and the lifted SCL reading its
/// members), and stays a copy when only a copy names it or nothing does.
#[test]
fn a_db_copied_for_its_values_that_a_source_names_is_put_back() {
    let input = |block: &str, file: Option<&str>, needs: &[&str]| Input {
        block: block.to_owned(),
        file: file.map(str::to_owned),
        needs: needs.iter().map(|n| (*n).to_owned()).collect(),
    };
    let copied: BTreeSet<String> = ["DB230".to_owned()].into();
    for (fc_file, needs, expected) in [
        (Some("fc305.scl"), &["DB230"][..], vec!["DB230".to_owned()]),
        (None, &["DB230"][..], vec![]),
        (Some("fc305.scl"), &["DB231"][..], vec![]),
    ] {
        let inputs = [input("FC305", fc_file, needs), input("DB230", None, &[])];
        let found: Vec<String> = named_value_copies(&inputs, &copied).into_iter().collect();
        assert_eq!(found, expected, "{fc_file:?} {needs:?}");
    }
}

/// A copied FC a source names is generated first when it has no declaration
/// text (an upload's), and not when it has one; a copy nothing names, a DB
/// and a compiled block never are.
#[test]
fn a_copied_block_without_declaration_a_source_names_is_generated() {
    let input = |block: &str, file: Option<&str>, needs: &[&str]| Input {
        block: block.to_owned(),
        file: file.map(str::to_owned),
        needs: needs.iter().map(|n| n.to_string()).collect(),
    };
    let inputs = [
        input("FC7", None, &[]),
        input("DB15", None, &[]),
        input("FB10", Some("fb10.scl"), &["FC7", "DB15"]),
        input("OB1", None, &["FB10"]),
    ];
    let upload = ProgramView::of_blocks(blocks(), Names::default());
    assert_eq!(
        regenerated(&inputs, &upload),
        BTreeSet::from(["FC7".to_owned()])
    );
    let mut list = blocks();
    let mut text = list[0].subblocks[0].clone();
    text.kind = SubblockKind::FcText;
    list[0].subblocks.push(text);
    let offline = ProgramView::of_blocks(list, Names::default());
    assert!(regenerated(&inputs, &offline).is_empty());
    let order = order_text(
        &inputs,
        &BTreeSet::from(["FC7".to_owned()]),
        &BTreeSet::from(["DB15".to_owned()]),
        &BTreeSet::from(["SFC13".to_owned()]),
        |_| true,
    );
    assert!(
        order.starts_with("SFC13\tlibrary\r\nFC7\tgenerate\r\nDB15\tcopy\toriginal\r\n"),
        "{order}"
    );
    // a system block a source names is taken from the library unless the
    // program holds it with its declaration (an upload's are one subblock)
    let calls = [
        input("SFC59", None, &[]),
        input("SFC58", None, &[]),
        input(
            "FB10",
            Some("fb10.scl"),
            &["SFC13", "SFC58", "SFC59", "FC7"],
        ),
    ];
    assert_eq!(
        from_library(&calls, |b| b == "SFC59"),
        BTreeSet::from(["SFC13".to_owned(), "SFC58".to_owned()])
    );
}

#[test]
fn an_instance_db_or_a_multi_instance_brings_its_fb_to_generate() {
    let input = |block: &str, file: Option<&str>, needs: &[&str]| Input {
        block: block.to_owned(),
        file: file.map(str::to_owned),
        needs: needs.iter().map(|n| n.to_string()).collect(),
    };
    let mut list = blocks();
    let mut fb11 = blocks().remove(1);
    fb11.number = 11;
    list.push(fb11);
    let upload = ProgramView::of_blocks(list, Names::default());
    // a source reading a member of DB15 needs FB10 declared, FB10 its
    // multi-instance FB11; the FC FB10 calls is not needed
    let inputs = [
        input("FC7", None, &[]),
        input("FB11", None, &[]),
        input("FB10", None, &["FB11", "FC7"]),
        input("DB15", None, &["FB10"]),
        input("OB1", Some("ob1.scl"), &["DB15"]),
    ];
    assert_eq!(
        regenerated(&inputs, &upload),
        BTreeSet::from(["FB10".to_owned(), "FB11".to_owned()])
    );
}

#[test]
fn the_lifted_scl_and_the_db_sources_carry_the_names() {
    let built = built(&[NameStatus::Accepted]);
    let files: Vec<&str> = built.files.keys().map(String::as_str).collect();
    assert_eq!(
        files,
        [
            "Symbols.sdf",
            "db15.awl",
            "fb10.scl",
            "fc7.scl",
            "order.txt"
        ]
    );
    let fc = &built.files["fc7.scl"];
    assert!(
        fc.starts_with(
            "{Scl_OptimizeObjectCode:='y'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; \
             Scl_CreateDebugInfo:='n'}\r\nFUNCTION FC7 : VOID\r\n"
        ),
        "{fc}"
    );
    assert!(fc.contains("OUT5 := ABS(speed);\r\n"), "{fc}");
    assert!(!fc.contains('\n') || fc.matches('\n').count() == fc.matches("\r\n").count());
    let db = &built.files["db15.awl"];
    assert!(db.contains("setpoint"), "{db}");
    assert!(!db.contains("IN0"), "{db}");
    assert!(built.files["fb10.scl"].contains("setpoint"));
    assert_eq!((built.lifted, built.sources, built.copied), (2, 1, 1));
    assert!(built.refused.is_empty() && built.cycles.is_empty());
}

/// The record's attributes go into the SCL right after the heading, quoted
/// (S7-SCL V5.3, 6.5); VERSION 0.0 and empty fields are left out (FB10).
#[test]
fn a_lifted_block_keeps_its_attributes() {
    let mut list = blocks();
    list[0].author = b"A$1'x\0\0".to_vec();
    list[0].family = b"Fam".to_vec();
    list[0].version = b"22".to_vec();
    list[1].version = b"0".to_vec();
    let built = build_program(&ProgramView::of_blocks(list, Names::default()));
    let fc = &built.files["fc7.scl"];
    assert!(
        fc.contains(
            "FUNCTION FC7 : VOID\r\nVERSION : '1.6'\r\nAUTHOR : 'A$$1$'x'\r\nFAMILY : 'Fam'\r\nVAR"
        ),
        "{fc}"
    );
    let fb = &built.files["fb10.scl"];
    assert!(!fb.contains("VERSION") && !fb.contains("AUTHOR"), "{fb}");
}

#[test]
fn the_order_lists_each_block_after_what_it_names() {
    let built = built(&[NameStatus::Accepted]);
    assert_eq!(
        built.files["order.txt"],
        "FC7\tfc7.scl\r\nFB10\tfb10.scl\r\nDB15\tdb15.awl\r\nOB1\tcopy\r\n"
    );
}

#[test]
fn proposals_build_as_if_accepted() {
    let accepted = built(&[NameStatus::Accepted]);
    assert!(!accepted.files["fc7.scl"].contains("magnitude"));
    let proposed = built(&[NameStatus::Accepted, NameStatus::Proposed]);
    assert!(
        proposed.files["fc7.scl"].contains("magnitude := ABS(speed);"),
        "{}",
        proposed.files["fc7.scl"]
    );
}

#[test]
fn the_option_line_says_every_option() {
    // (options, line)
    let cases = [
        (
            Options::default(),
            "{Scl_OptimizeObjectCode:='y'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='n'}",
        ),
        (
            Options {
                ok_flag: true,
                array_limits: true,
                debug_info: true,
                unoptimized: true,
            },
            "{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='y'; Scl_CreateDebugInfo:='y'}",
        ),
    ];
    for (options, line) in cases {
        assert_eq!(option_line(options), line);
    }
}

#[test]
fn a_folder_with_other_files_is_no_build() {
    let dir = std::env::temp_dir().join(format!("sclbench-build-test-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    assert!(previous_build(&dir).is_ok_and(|files| files.is_empty()));
    fs::create_dir_all(&dir).expect("dir");
    fs::write(dir.join("notes.txt"), "mine").expect("file");
    assert!(previous_build(&dir).is_err());
    let files = BTreeMap::from([("plc/order.txt".to_owned(), b"FC7\tcopy\r\n".to_vec())]);
    assert!(write_record(&dir, Path::new("plant.sclb"), false, &files).is_ok());
    let previous = previous_build(&dir)
        .ok()
        .map(|files| files.into_keys().collect::<Vec<_>>());
    assert_eq!(previous, Some(vec!["plc/order.txt".to_owned()]));
    fs::remove_dir_all(&dir).expect("cleaned");
}

#[test]
fn a_rebuild_changing_a_folder_drops_its_import_result() {
    let dir = std::env::temp_dir().join(format!("sclbench-build-import-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let files = |order: &str| {
        BTreeMap::from([
            ("a/order.txt".to_owned(), order.as_bytes().to_vec()),
            ("b/order.txt".to_owned(), b"FC7\tcopy\r\n".to_vec()),
        ])
    };
    let first = files("FC1\tsource\r\n");
    assert!(write_files(&dir, &BTreeMap::new(), &first).is_ok());
    assert!(write_record(&dir, Path::new("plant.sclb"), false, &first).is_ok());
    for plc in ["a", "b"] {
        fs::write(dir.join(plc).join(IMPORT_RESULT), "{}").expect("import result");
    }
    let Ok(previous) = previous_build(&dir) else {
        panic!("the record")
    };
    // the same files: both results still describe the build in the folder
    assert!(write_files(&dir, &previous, &first).is_ok());
    assert!(dir.join("a").join(IMPORT_RESULT).exists());
    // a changed: its result goes, b's stays
    assert!(write_files(&dir, &previous, &files("FC1\tcopy\r\n")).is_ok());
    assert!(!dir.join("a").join(IMPORT_RESULT).exists());
    assert!(dir.join("b").join(IMPORT_RESULT).exists());
    fs::remove_dir_all(&dir).expect("cleaned");
}

fn table_row(name: &str, address: &str, data_type: &str) -> TableRow {
    TableRow {
        name: name.into(),
        address: address.into(),
        data_type: data_type.into(),
        comment: String::new(),
    }
}

/// The table names FB10 and its instance DB15; the layer renames DB15 and
/// names FC7 and a timer the table lacks. The build compiles with its
/// Symbols.sdf imported: the SCL names what the table and the layer name.
#[test]
fn the_build_names_blocks_by_the_table_and_the_layer() {
    let table = SymbolTable::of_rows([
        table_row("Mixer", "FB     10", "FB     10"),
        table_row("MixerData", "DB     15", "FB     10"),
    ]);
    let rows = [
        row(1, SYMBOLS, "DB 15", "Batch", NameStatus::Accepted),
        row(2, SYMBOLS, "FC 7", "Scale", NameStatus::Accepted),
        row(3, SYMBOLS, "T 5", "Delay", NameStatus::Accepted),
    ];
    let names = Names::of_rows(&rows, "00000001", &[NameStatus::Accepted]);
    let built = build_program(&ProgramView::of_blocks(blocks(), names).with_symbols(table));
    assert!(
        built.files["fb10_Mixer.scl"].contains("FUNCTION_BLOCK \"Mixer\"\r\n"),
        "{}",
        built.files["fb10_Mixer.scl"]
    );
    assert!(built.files["fc7_Scale.scl"].contains("FUNCTION \"Scale\" : VOID\r\n"));
    assert_eq!(
        built.files["Symbols.sdf"],
        [
            sdf_line("Mixer", "FB     10", "FB     10"),
            sdf_line("Batch", "DB     15", "FB     10"),
            sdf_line("Scale", "FC      7", "FC      7"),
            sdf_line("Delay", "T       5", "TIMER"),
        ]
        .concat()
    );
    assert_eq!(
        built.files["order.txt"],
        "FC7\tfc7_Scale.scl\r\nFB10\tfb10_Mixer.scl\r\nDB15\tdb15_Batch.awl\r\nOB1\tcopy\r\n"
    );
}

fn sdf_line(name: &str, address: &str, data_type: &str) -> String {
    format!(
        "\"{name:<24}\",\"{address:<12}\",\"{data_type:<10}\",\"{:80}\"\r\n",
        ""
    )
}

#[test]
fn a_db_of_another_layout_takes_its_own_struct_for_the_udt_line() {
    let text =
        "DATA_BLOCK DB 43\nTITLE =\nVERSION : 0.0\n\n UDT 41\nBEGIN\nEND_DATA_BLOCK".to_owned();
    let layouts = UdtLayouts {
        sources: BTreeMap::new(),
        fallback: BTreeMap::from([("DB43".to_owned(), (41, vec!["  STRUCT".to_owned()]))]),
    };
    assert_eq!(
        with_own_struct(text.clone(), "DB43", &layouts),
        "DATA_BLOCK DB 43\nTITLE =\nVERSION : 0.0\n\n  STRUCT\nBEGIN\nEND_DATA_BLOCK"
    );
    assert_eq!(with_own_struct(text.clone(), "DB44", &layouts), text);
}

#[test]
fn sources_of_one_kind_are_kept_together_where_the_order_allows() {
    let input = |block: &str, file: Option<&str>, needs: &[&str]| Input {
        block: block.to_owned(),
        file: file.map(str::to_owned),
        needs: needs.iter().map(|n| (*n).to_owned()).collect(),
    };
    let kind = |i: &Input| {
        (i.file.as_deref())
            .and_then(|f| f.rsplit_once('.'))
            .map(|(_, e)| e.to_owned())
    };
    let order = vec![
        input("FC1", Some("fc1.scl"), &[]),
        input("DB1", Some("db1.awl"), &[]),
        input("FC2", Some("fc2.scl"), &["DB1"]),
        input("FC3", Some("fc3.scl"), &[]),
        input("FB4", Some("fb4_decl.scl"), &[]),
        input("DB4", Some("db4.awl"), &["FB4"]),
        input("FB4", Some("fb4.scl"), &["DB4"]),
        input("FC5", None, &[]),
        input("FC6", Some("fc6.scl"), &["FC5"]),
    ];
    let names = |order: Vec<Input>| -> Vec<String> {
        order
            .into_iter()
            .map(|i| format!("{}:{}", i.block, i.file.unwrap_or_default()))
            .collect()
    };
    assert_eq!(
        names(grouped(order, kind)),
        [
            "FC1:fc1.scl",
            "FC3:fc3.scl",
            "FB4:fb4_decl.scl",
            "DB1:db1.awl",
            "DB4:db4.awl",
            "FC2:fc2.scl",
            "FB4:fb4.scl",
            "FC5:",
            "FC6:fc6.scl",
        ]
    );
}

/// A proposal accepted renames FC7's output: the patch against the build
/// before compiles FC7 alone, as nothing of [`blocks`] names it; FB10
/// renamed brings its instance DB15 with it.
#[test]
fn a_patch_compiles_what_changed_and_what_names_it() {
    let before = built(&[NameStatus::Accepted]);
    let after = built(&[NameStatus::Accepted, NameStatus::Proposed]);
    let changed = |file: &str| before.files.get(file) != after.files.get(file);
    let fc7 = patch::patch(
        &after.order,
        &after.regenerated,
        &after.put_back,
        changed,
        None,
    );
    assert_eq!(
        order_text(
            &after.order,
            &after.regenerated,
            &after.put_back,
            &after.library,
            |i| fc7.compiles.contains(&i.block)
        ),
        "FC7\tfc7.scl\r\nFB10\tcopy\r\nDB15\tcopy\r\nOB1\tcopy\r\n"
    );
    let fb10 = patch::patch(
        &after.order,
        &after.regenerated,
        &after.put_back,
        |f| f == "fb10.scl",
        None,
    );
    assert_eq!(
        order_text(
            &after.order,
            &after.regenerated,
            &after.put_back,
            &after.library,
            |i| fb10.compiles.contains(&i.block)
        ),
        "FC7\tcopy\r\nFB10\tfb10.scl\r\nDB15\tdb15.awl\r\nOB1\tcopy\r\n"
    );
}

/// A user's edit replaces the generated source of its block (CRLF as every
/// file), a build generating another text than the edit was made over says
/// so, and an edit of a block the build copies is not built.
#[test]
fn an_edit_is_built_in_place_of_the_generated_source() {
    let program = ProgramView::of_blocks(blocks(), Names::default());
    let plain = build_program(&program);
    let file = (plain.files.keys())
        .find(|f| f.starts_with("fc7") && f.ends_with(".scl"))
        .expect("FC7 is lifted")
        .clone();
    let generated = plain.files[&file].replace("\r\n", "\n");
    let mine = generated.replacen("BEGIN", "BEGIN\n// checked on site\n", 1);
    assert_ne!(mine, generated);
    let edit = |id, block: &str, text: &str, base: &str| sclbench_db::Edit {
        id,
        folder: "00000001".into(),
        block: block.into(),
        text: Some(text.into()),
        base: base.into(),
        note: String::new(),
        at: String::new(),
    };
    // block, base, file's text, the report's note
    let cases = [
        (
            "FC7",
            generated.as_str(),
            mine.as_str(),
            "FC7\tbuilt from edit #3",
        ),
        (
            "FC7",
            "older",
            mine.as_str(),
            "made over another generated text",
        ),
        ("OB1", "x", "", "OB1\tedit #3 not built: the build copies"),
    ];
    for (block, base, text, note) in cases {
        let edits = Edits::from([(block.to_owned(), edit(3, block, &mine, base))]);
        let built = build_with(&program, &edits);
        if !text.is_empty() {
            assert_eq!(built.files[&file], text.replace('\n', "\r\n"));
            assert!(
                built.summary().contains("1 of them from edits"),
                "{}",
                built.summary()
            );
        } else {
            assert_eq!(built.files, plain.files);
        }
        let report = built.report("PLC").join("\n");
        assert!(report.contains(note), "{report}");
    }
}

/// An edit in force of a block the build writes nothing for (a UDT the
/// calls no longer synthesize under that number, a block gone from the
/// folder) is said in the report, as one of a block the build copies is:
/// it was dropped without a word, and the owner took the maintenance for
/// done.
#[test]
fn an_edit_of_a_block_the_build_does_not_hold_is_said() {
    let program = ProgramView::of_blocks(blocks(), Names::default());
    let plain = build_program(&program);
    for block in ["UDT99", "FC99"] {
        let edit = sclbench_db::Edit {
            id: 4,
            folder: "00000001".into(),
            block: block.into(),
            text: Some("TYPE UDT 99\n  STRUCT\n   A : INT ;\n  END_STRUCT ;\nEND_TYPE\n".into()),
            base: String::new(),
            note: String::new(),
            at: String::new(),
        };
        let built = build_with(&program, &Edits::from([(block.to_owned(), edit)]));
        assert_eq!(built.files, plain.files);
        let report = built.report("PLC").join("\n");
        let note = format!("edit\tPLC\t{block}\tedit #4 not built: the build holds no {block}");
        assert!(report.contains(&note), "{report}");
    }
}

/// [`blocks`] with FB11 and its instance DB16, FB10's and DB15's twins.
fn twin_fbs() -> ProgramView {
    let mut list = blocks();
    let mut fb11 = list[1].clone();
    fb11.number = 11;
    let mut db16 = list[2].clone();
    db16.number = 16;
    // the record's FB number
    db16.subblocks[0].interface[1] = 11;
    list.extend([fb11, db16]);
    ProgramView::of_blocks(list, Names::default())
}

/// FB10 reads FB11's instance DB16 and FB11 reads DB15, FB10's, by edits
/// of their bodies: a cycle, broken by a stub of one FB. A later edit adds a
/// static to FB10 and makes STAT5 an INT: the stub is cut from the edit (it
/// was the lifted declarations, which the instance DB and the FB compiled
/// between saw), DB15 leaves STAT5's value out, and the patch against the
/// build before compiles both FBs, both instance DBs, FC7 not.
#[test]
fn an_edit_of_an_fb_in_a_cycle_brings_its_declarations_everywhere() {
    let program = twin_fbs();
    let plain = build_program(&program);
    let text = |file: &str| plain.files[file].replace("\r\n", "\n");
    let edit = |block: &str, text: String| {
        let edit = sclbench_db::Edit {
            id: 1,
            folder: "00000001".into(),
            block: block.into(),
            text: Some(text),
            base: String::new(),
            note: String::new(),
            at: String::new(),
        };
        (block.to_owned(), edit)
    };
    let reads =
        |fb: &str, db: &str| text(fb).replace("  ;\n", &format!("  STAT4 := {db}.STAT4;\n"));
    let fb10 = reads("fb10.scl", "DB16");
    let cycle = Edits::from([
        edit("FB10", fb10.clone()),
        edit("FB11", reads("fb11.scl", "DB15")),
    ]);
    let before = build_with(&program, &cycle);
    let declared = fb10
        .replace("STAT5 : REAL := 3.25;", "STAT5 : INT := 3;")
        .replace(
            "  STAT6 : BOOL := TRUE;\n",
            "  STAT6 : BOOL := TRUE;\n  Lead : INT;\n",
        );
    let mut edits = cycle.clone();
    edits.extend([edit("FB10", declared.clone())]);
    let after = build_with(&program, &edits);
    // the order lists FB10's stub first: DB15 compiles against it, FB11
    // reading DB15 after, then DB16 and FB10 itself
    assert_eq!(
        after.files[ORDER],
        "FC7\tfc7.scl\r\nFB10\tfb10_decl.scl\r\nDB15\tdb15.awl\r\nFB11\tfb11.scl\r\n\
         DB16\tdb16.awl\r\nFB10\tfb10.scl\r\nDB15\tdb15.awl\r\nOB1\tcopy\r\n"
    );
    let stub = &after.files["fb10_decl.scl"];
    let cut = declared::stub_of(&declared).expect("a stub");
    assert_eq!(stub, &wrap::crlf(&cut));
    assert!(stub.contains("  Lead : INT;\r\n") && stub.contains("STAT5 : INT := 3;"));
    assert!(!stub.contains("STAT4 :=") && stub.ends_with("BEGIN\r\n  ;\r\nEND_FUNCTION_BLOCK\r\n"));
    let db15 = &after.files["db15.awl"];
    assert!(
        !db15.contains("STAT5 :=") && db15.contains("STAT4 :="),
        "{db15}"
    );
    assert_eq!(after.files["db16.awl"], before.files["db16.awl"]);
    let report = after.report("PLC").join("\n");
    for note in [
        "DB15\tvalues of STAT5 left out",
        "FB10\tthe edit changes its declarations: instance DBs DB15 written for them",
    ] {
        assert!(report.contains(note), "{report}");
    }
    let changed = |file: &str| before.files.get(file) != after.files.get(file);
    let patch = patch::patch(
        &after.order,
        &after.regenerated,
        &after.put_back,
        changed,
        None,
    );
    let compiles: Vec<&str> = patch.compiles.iter().map(String::as_str).collect();
    assert_eq!(compiles, ["DB15", "DB16", "FB10", "FB11"]);
    let order = order_text(
        &after.order,
        &after.regenerated,
        &after.put_back,
        &after.library,
        |i| patch.compiles.contains(&i.block),
    );
    assert!(
        order.contains("FC7\tcopy\r\n") && order.contains("_decl.scl"),
        "{order}"
    );
}

/// An edit changing only the body or an initial value derives nothing more:
/// every file but the FB's own is the build's without edits.
#[test]
fn an_edit_keeping_the_declarations_changes_only_its_block() {
    let program = twin_fbs();
    let plain = build_program(&program);
    let fb10 = (plain.files["fb10.scl"].replace("\r\n", "\n"))
        .replace(
            "STAT4 : INT := 32767;",
            "STAT4 : INT := 100; // a new start value",
        )
        .replace("  ;\n", "  STAT6 := NOT STAT6;\n");
    let edits = Edits::from([(
        "FB10".to_owned(),
        sclbench_db::Edit {
            id: 2,
            folder: "00000001".into(),
            block: "FB10".into(),
            text: Some(fb10),
            base: String::new(),
            note: String::new(),
            at: String::new(),
        },
    )]);
    let built = build_with(&program, &edits);
    let differ: Vec<&String> = (built.files.keys())
        .filter(|f| built.files.get(*f) != plain.files.get(*f))
        .collect();
    assert_eq!(differ, ["fb10.scl"]);
    assert!(
        !built
            .report("PLC")
            .join("\n")
            .contains("changes its declarations")
    );
}

/// A copied block naming an FB whose declarations an edit changed, or one
/// of its instance DBs, keeps the call it was compiled with: said.
#[test]
fn copied_callers_of_a_changed_fb_are_named() {
    let mut built = build_program(&twin_fbs());
    let input = |block: &str, file: Option<&str>, needs: &[&str]| Input {
        block: block.to_owned(),
        file: file.map(str::to_owned),
        needs: needs.iter().map(|n| (*n).to_owned()).collect(),
    };
    let inputs = [
        input("OB1", None, &["DB15"]),
        input("FC3", None, &["FB10"]),
        input("FC4", Some("fc4.scl"), &["DB15"]),
        input("FC5", None, &["DB16"]),
    ];
    let instances = BTreeMap::from([("FB10".to_owned(), vec!["DB15".to_owned()])]);
    built.changed_interface("FB10", &instances, &inputs);
    assert_eq!(
        built.edit_notes.last().map(String::as_str),
        Some(
            "FB10\tthe edit changes its declarations: instance DBs DB15 written for them; \
             copied blocks naming it keep the interface they were compiled with: OB1, FC3"
        )
    );
}

/// FB10's instance DB15 copied (an F-DB, language 34): an edit adding a
/// static to FB10 leaves the copy compiled against the old variables, which
/// `build` refuses to write without `--allow-stale-callers`; an edit of an
/// initial value does not.
#[test]
fn a_copied_instance_db_of_an_fb_whose_variables_change_is_stale() {
    let mut list = blocks();
    list[2].language = Language::Other(34);
    let program = ProgramView::of_blocks(list, Names::default());
    let plain = build_program(&program);
    assert!(plain.stale.is_empty());
    let fb10 = plain.files["fb10.scl"].replace("\r\n", "\n");
    let edit = |text: String| {
        let edit = sclbench_db::Edit {
            id: 1,
            folder: "00000001".into(),
            block: "FB10".into(),
            text: Some(text),
            base: String::new(),
            note: String::new(),
            at: String::new(),
        };
        Edits::from([("FB10".to_owned(), edit)])
    };
    let added = fb10.replace(
        "  STAT6 : BOOL := TRUE;\n",
        "  STAT6 : BOOL := TRUE;\n  Lead : INT;\n",
    );
    let built = build_with(&program, &edit(added));
    let stale = declared::Stale {
        block: "FB10".to_owned(),
        copied: vec!["DB15".to_owned()],
        against: "its parameters or the variables of its instance DB".to_owned(),
    };
    assert_eq!(built.stale, std::slice::from_ref(&stale));
    let report = built.report("PLC").join("\n");
    assert!(
        report.contains("stale\tPLC\tFB10\tcopied DB15 compiled against its parameters"),
        "{report}"
    );
    let refusal = stale_refusal(&[("PLC".to_owned(), stale)]);
    assert!(
        refusal.contains("PLC\tFB10\tcopied DB15 compiled against")
            && refusal.contains("--allow-stale-callers")
    );
    let value = fb10.replace("STAT4 : INT := 32767;", "STAT4 : INT := 100;");
    assert!(build_with(&program, &edit(value)).stale.is_empty());
}

/// A UDT whose source changed compiles again with every source naming it:
/// a global DB of it, an FB and an FC declaring it, the FB's instance DB
/// and the FC's caller; a copied block naming it stays a copy (reported as
/// stale, not compiled), a source naming none of them is left.
#[test]
fn a_changed_udt_brings_every_source_naming_it_into_the_patch() {
    let input = |block: &str, file: Option<&str>, needs: &[&str]| Input {
        block: block.to_owned(),
        file: file.map(str::to_owned),
        needs: needs.iter().map(|n| (*n).to_owned()).collect(),
    };
    let order = [
        input("UDT20", Some("udt20.awl"), &[]),
        input("UDT21", Some("udt21.awl"), &["UDT20"]),
        input("DB30", Some("db30.awl"), &["UDT20"]),
        input("DB32", Some("db32.awl"), &["UDT21"]),
        input("FC13", Some("fc13.scl"), &["UDT20"]),
        input("FB12", Some("fb12.scl"), &["FC13"]),
        input("DB17", Some("db17.awl"), &["FB12"]),
        input("FC14", Some("fc14.scl"), &["DB40"]),
        input("DB40", Some("db40.awl"), &[]),
        input("OB1", None, &["UDT20", "FB12"]),
    ];
    let patch = patch::patch(
        &order,
        &BTreeSet::new(),
        &BTreeSet::new(),
        |file| file == "udt20.awl",
        None,
    );
    let compiles: Vec<&str> = patch.compiles.iter().map(String::as_str).collect();
    assert_eq!(
        compiles,
        ["DB17", "DB30", "DB32", "FB12", "FC13", "UDT20", "UDT21"]
    );
}

/// OB1, copied, reading DB15 (FB10's instance DB, a source) with `OPN DB
/// 15; L DBW n; BE`, one row a case: the byte read, FB10's edit (a
/// replacement in its text) and OB1's `stale` line, if any. STAT4 lies at
/// byte 12, STAT6 at 18: what reads below the first moved variable reads
/// the same one.
#[test]
fn a_copy_reading_an_instance_db_is_stale_by_the_addresses_it_reads() {
    let cases: [(u8, &str, &str, Option<&str>); 4] = [
        (4, "STAT4 : INT := 32767;", "STAT4 : DINT := 32767;", None),
        (
            14,
            "STAT4 : INT := 32767;",
            "STAT4 : DINT := 32767;",
            Some("OB1 (DB15.DBW 14)"),
        ),
        (
            12,
            "STAT4 : INT := 32767;",
            "STAT4 : DINT := 32767;",
            Some("OB1 (DB15.DBW 12)"),
        ),
        (14, "STAT6 : BOOL := TRUE;", "STAT6 : INT;", None),
    ];
    for (byte, from, to, want) in cases {
        let mut list = blocks();
        let code = format!("fb 78 00 0f 7e 42 00 {byte:02x} 65 00");
        list[3].subblocks[0].code = bytes(&code);
        list[3].subblocks[0].lengths[0] = 10;
        let program = ProgramView::of_blocks(list, Names::default());
        let fb10 = build_program(&program).files["fb10.scl"].replace("\r\n", "\n");
        let edit = sclbench_db::Edit {
            id: 1,
            folder: "00000001".into(),
            block: "FB10".into(),
            text: Some(fb10.replace(from, to)),
            base: String::new(),
            note: String::new(),
            at: String::new(),
        };
        let built = build_with(&program, &Edits::from([("FB10".to_owned(), edit)]));
        let first = from.split(' ').next().unwrap_or_default();
        let at = if first == "STAT4" { 12 } else { 18 };
        let want: Vec<declared::Stale> = (want.iter())
            .map(|copied| declared::Stale {
                block: "DB15".into(),
                copied: vec![(*copied).to_owned()],
                against: format!(
                    "its variables, which the edit moves from {first} (byte {at}.0) on"
                ),
            })
            .collect();
        assert_eq!(built.stale, want, "DBW {byte}, {from} -> {to}");
    }
}

/// FC5, an STL FC copied, reads the DB its caller left open: OB1, copied
/// too, does `OPN DB n; UC FC 5`, FC5 `L DBW 14` with no `OPN` of its own.
/// One row a case: the DB OB1 opens, the byte FC5 reads and FC5's `stale`
/// line, if any, as FB10's STAT4 (byte 12) becomes a DINT: DB15 is its
/// instance DB, DB7 none that moves; below byte 12 FC5 reads the same
/// variable.
#[test]
fn a_copy_reading_the_db_its_caller_left_open_is_stale_by_its_addresses() {
    let cases: [(u8, u8, Option<&str>); 3] = [
        (15, 14, Some("FC5 (DBW 14 in DB15, which OB1 leaves open)")),
        (15, 4, None),
        (7, 14, None),
    ];
    for (db, byte, want) in cases {
        let mut list = blocks();
        let ob1 = format!("fb 78 00 {db:02x} 3d 05 65 00");
        list[3].subblocks[0].code = bytes(&ob1);
        list[3].subblocks[0].lengths[0] = 8;
        let fc5 = bytes(&format!("7e 42 00 {byte:02x} 65 00"));
        list.push(block(BlockType::Fc, 5, 1, 12, Vec::new(), fc5));
        let program = ProgramView::of_blocks(list, Names::default());
        let fb10 = build_program(&program).files["fb10.scl"].replace("\r\n", "\n");
        let edit = sclbench_db::Edit {
            id: 1,
            folder: "00000001".into(),
            block: "FB10".into(),
            text: Some(fb10.replace("STAT4 : INT := 32767;", "STAT4 : DINT := 32767;")),
            base: String::new(),
            note: String::new(),
            at: String::new(),
        };
        let built = build_with(&program, &Edits::from([("FB10".to_owned(), edit)]));
        let want: Vec<declared::Stale> = (want.iter())
            .map(|copied| declared::Stale {
                block: "DB15".into(),
                copied: vec![(*copied).to_owned()],
                against: "its variables, which the edit moves from STAT4 (byte 12.0) on".into(),
            })
            .collect();
        assert_eq!(built.stale, want, "OPN DB {db}, DBW {byte}");
    }
}

/// FB10's members as an interface record embeds them in a multi-instance:
/// IN INT, IN DINT, OUT DINT, OUT BOOL, STAT INT, REAL, BOOL (20 bytes), with
/// the multi-instance's own `15 n n 11 04 07` before them (oracle lift18 FB
/// 1792, `u1 : FB 1790`).
const FB10_EMBEDDED: &str = "15 0a 00 11 04 07 05 01 07 01 07 02 01 02 05 04 08 04 01 04";

/// [`blocks`] with FB20 and FB30 of STL, copied: FB20 holds IN0 : INT,
/// STAT1 : FB10 at byte 2 and STAT9 : INT at byte 22, its instance DB21
/// copied with it; FB30 holds STAT0 : FB20 (a nested multi-instance counts
/// twice in `11 04 04`, oracle lift19h FB 1819). OB1 does `OPN DB 21; L
/// DBW 22; BE`.
fn multi_instance_copies() -> ProgramView {
    let mut list = blocks();
    let fb20 = format!("05 01 {FB10_EMBEDDED} 05 04");
    let record = |head: &str, list: &str| bytes(&format!("{head} {list}"));
    list.push(block(
        BlockType::Fb,
        20,
        1,
        14,
        record("01 00 00 18 00 00 00", &fb20),
        bytes("65 00"),
    ));
    list.push(block(
        BlockType::Db,
        21,
        1,
        10,
        record("0a 14 00 18 00 00 00", &fb20),
        vec![0; 24],
    ));
    list.push(block(
        BlockType::Fb,
        30,
        1,
        14,
        record("01 00 00 1e 00 00 00 15 14 00 11 04 04", &fb20),
        bytes("65 00"),
    ));
    list[3].subblocks[0].code = bytes("fb 78 00 15 7e 42 00 16 65 00");
    list[3].subblocks[0].lengths[0] = 10;
    ProgramView::of_blocks(list, Names::default())
}

/// FB20, copied, holds FB10 as a multi-instance: an edit appending a
/// static to FB10 grows STAT1, and FB20's code keeps STAT9 at byte 22, so
/// FB20 is stale; so is FB30 holding FB20, DB21 laid out as FB20 was and
/// OB1 reading STAT9 in it. FB10's own instance DB15 is a source and
/// moves nothing. An initial value changed lays out nothing otherwise.
#[test]
fn a_copied_fb_holding_a_multi_instance_of_an_fb_whose_layout_changes_is_stale() {
    let program = multi_instance_copies();
    let plain = build_program(&program);
    assert!(plain.stale.is_empty());
    assert_eq!(plain.files.get("fb20.awl"), None);
    let fb10 = plain.files["fb10.scl"].replace("\r\n", "\n");
    let edit = |text: String| {
        let edit = sclbench_db::Edit {
            id: 1,
            folder: "00000001".into(),
            block: "FB10".into(),
            text: Some(text),
            base: String::new(),
            note: String::new(),
            at: String::new(),
        };
        Edits::from([("FB10".to_owned(), edit)])
    };
    let added = fb10.replace(
        "  STAT6 : BOOL := TRUE;\n",
        "  STAT6 : BOOL := TRUE;\n  Lead : INT;\n",
    );
    let built = build_with(&program, &edit(added));
    let held = "the layout of its variables, held there as a multi-instance";
    let stale = |block: &str, copied: &[&str], against: &str| declared::Stale {
        block: block.to_owned(),
        copied: copied.iter().map(|c| (*c).to_owned()).collect(),
        against: against.to_owned(),
    };
    assert_eq!(
        built.stale,
        [
            stale("FB10", &["FB20 (STAT1)"], held),
            stale("FB20", &["FB30 (STAT0)"], held),
            stale(
                "DB21",
                &["DB21", "OB1 (DB21.DBW 22)"],
                "its variables, which the edit moves from STAT1 (byte 2.0) on"
            ),
        ]
    );
    let report = built.report("PLC").join("\n");
    assert!(
        report.contains(&format!(
            "stale\tPLC\tFB10\tcopied FB20 (STAT1) compiled against {held}"
        )),
        "{report}"
    );
    let value = fb10.replace("STAT4 : INT := 32767;", "STAT4 : INT := 100;");
    assert!(build_with(&program, &edit(value)).stale.is_empty());
}

/// An FC an upload holds without its declaration text returning a UDT
/// (the record of oracle lq43c FC60300 : UDT60300, IN x INT, RET_VAL a
/// STRUCT of INT and REAL, TEMP t of the UDT): the result is the UDT of the
/// folder of its layout; of two of the same member names the lower (oracle
/// lq44a: they give the callers the same code), of two of other names
/// none, and none of a STRUCT no UDT lays out as.
#[test]
fn an_fc_returning_a_struct_takes_the_udt_of_its_layout() {
    let record = bytes("01 00 00 10 00 00 00 05 01 11 06 02 05 02 08 02 11 05 02 05 05 08 05 00");
    let udt =
        |number: u32, text: &str| block(BlockType::Udt, number, 1, 1, Vec::new(), text.into());
    let pair = "\r\n  STRUCT \t\r\n   p : INT ;\t\r\n   q : REAL ;\t\r\n  END_STRUCT ;\t";
    let renamed = "\r\n  STRUCT \t\r\n   r : INT ;\t\r\n   s : REAL ;\t\r\n  END_STRUCT ;\t";
    let swapped = "\r\n  STRUCT \t\r\n   p : REAL ;\t\r\n   q : INT ;\t\r\n  END_STRUCT ;\t";
    let fc = || block(BlockType::Fc, 7, 4, 12, record.clone(), Vec::new());
    let returns = |list: Vec<Block>| {
        let program = ProgramView::of_blocks(list, Names::default());
        let udts: BTreeMap<u16, String> = (program.texts().into_iter())
            .filter(|(entry, _)| entry.kind == BlockType::Udt)
            .map(|(entry, text)| (entry.number as u16, text.expect("a UDT text")))
            .collect();
        program.fc_return("FC7", &udts)
    };
    let udt_of = |udt: u16, alike: &[u16]| {
        Some(FcReturn::Udt {
            udt,
            alike: alike.to_vec(),
        })
    };
    let rows: [(Vec<Block>, Option<FcReturn>); 4] = [
        (vec![fc(), udt(5, pair), udt(6, swapped)], udt_of(5, &[])),
        (vec![fc(), udt(6, pair), udt(5, pair)], udt_of(5, &[6])),
        (
            vec![fc(), udt(5, pair), udt(6, renamed)],
            Some(FcReturn::Unnamed(vec![5, 6])),
        ),
        (
            vec![fc(), udt(6, swapped)],
            Some(FcReturn::Unnamed(Vec::new())),
        ),
    ];
    for (list, expected) in rows {
        assert_eq!(returns(list), expected);
    }
}
