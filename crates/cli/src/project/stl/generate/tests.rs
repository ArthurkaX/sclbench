use super::*;

fn record(kind: u32, code: &[u8], interface: &[u8]) -> Subblock {
    Subblock {
        kind: SubblockKind::from_code(kind),
        attributes: if matches!(kind, 1 | 10) { 1 } else { 0 },
        password: 0,
        instance_access: Some(InstanceAccess::Ar2Relative),
        language: if kind == 10 {
            Language::Db
        } else {
            Language::Stl
        },
        code: code.to_vec(),
        interface: interface.to_vec(),
        extra: vec![],
        lengths: [code.len(), interface.len(), 0],
        local_data_length: 0,
        timestamp1: vec![1; 6],
        timestamp2: vec![1; 6],
        author: vec![],
        family: vec![],
        name: vec![],
        version: b"1".to_vec(),
    }
}

fn db() -> Block {
    Block {
        problems: vec![],
        id: "1".into(),
        kind: BlockType::Db,
        number: 1,
        language: Language::Db,
        family: vec![],
        name: vec![],
        author: vec![],
        version: vec![],
        subblocks: vec![record(
            10,
            &[0, 0],
            &[5, 1, 0, 5, 0, 1, 0, 17, 4, 1, 1, 12, 1],
        )],
    }
}

fn render(b: &Block) -> Checked<Vec<u8>> {
    Program::new(std::slice::from_ref(b)).render(b)
}

#[test]
fn explicit_initial_is_independent_of_actual_and_db_info_keeps_ansi() {
    let mut b = db();
    b.subblocks
        .push(record(20, &[], b"\x03\x06\0 T\0note\n\xfc\0"));
    assert_eq!(
        render(&b).unwrap(),
        b"DATA_BLOCK DB 1\r\nTITLE = T\r\n//note\r\n//\xfc\r\nVERSION : 0.1\r\n\r\n\r\n\
          \x20 STRUCT \t\r\n   STAT0 : BOOL  := TRUE;\t\r\n  END_STRUCT ;\t\r\n\
          BEGIN\r\n   STAT0 := FALSE; \r\nEND_DATA_BLOCK\r\n\r\n"
    );
    b.subblocks[1].interface.pop();
    assert!(render(&b).is_err());
}

#[test]
fn real_nan_and_absent_title() {
    let mut b = db();
    b.subblocks[0] = record(
        10,
        &f32::NAN.to_be_bytes(),
        &[5, 1, 0, 5, 0, 0, 0, 17, 4, 1, 8, 4],
    );
    let text = String::from_utf8(render(&b).unwrap()).unwrap();
    assert!(!text.contains("TITLE"));
    assert!(text.contains("STAT0 := nan; \r\n"));
}

/// 0x88 in a CHAR is cp1251's euro sign, which cp1252 writes as 0x80; a
/// title of two lines would put its second one bare into the source.
#[test]
fn refuse_a_euro_byte_and_a_title_of_two_lines() {
    let mut b = db();
    let char_db = &[5, 1, 0, 5, 0, 0, 0, 17, 4, 1, 3, 4];
    b.subblocks[0] = record(10, &[b'a', 0], char_db);
    assert!(render(&b).is_ok());
    b.subblocks[0] = record(10, &[0x88, 0], char_db);
    assert!(render(&b).unwrap_err().contains("unrepresentable"));
    let mut b = db();
    b.subblocks.push(record(20, &[], b"\x03\x08\0 T\nU\0n\0"));
    assert!(render(&b).unwrap_err().contains("line break"));
}

const STRUCT: &[u8] = b"  STRUCT \t\r\n   b : BOOL ;\t\r\n  END_STRUCT ;\t\r\n";

#[test]
fn udt_header_from_text_record_and_uncertain_version_refused() {
    let mut b = db();
    b.kind = BlockType::Udt;
    b.language = Language::Stl;
    b.subblocks = vec![record(39, &[], &[]), record(1, STRUCT, &[])];
    b.subblocks[1].family = b"UDT".to_vec();
    b.subblocks[1].version = b"16".to_vec();
    let text = String::from_utf8(render(&b).unwrap()).unwrap();
    assert!(text.starts_with("TYPE UDT 1\r\nFAMILY : 'UDT'\r\nVERSION : 1.0\r\n\r\n\r\n"));
    assert!(text.ends_with("END_STRUCT ;\t\r\nEND_TYPE\r\n\r\n"));
    b.subblocks[1].version = b"0".to_vec();
    assert!(render(&b).is_err());
}

#[test]
fn refuse_read_only_protection_unrecognized_records_and_code() {
    let mut b = db();
    b.subblocks[0].local_data_length = 1;
    assert!(render(&b).unwrap_err().contains("READ_ONLY"));
    b.subblocks[0].local_data_length = 0;
    for flags in [0, 2, 5] {
        b.subblocks[0].attributes = flags;
        assert!(render(&b).is_err());
    }
    b.author = b"SIMATIC".to_vec();
    for flags in [0x40, 0x41] {
        b.subblocks[0].attributes = flags;
        assert!(render(&b).unwrap_err().contains("KNOW_HOW_PROTECT"));
    }
    b.author = b"OTHER".to_vec();
    for flags in [0x40, 0x41, 0x81] {
        b.subblocks[0].attributes = flags;
        assert!(!render(&b).unwrap_err().contains("KNOW_HOW_PROTECT"));
    }
    b.author.clear();
    b.subblocks[0].attributes = 1;
    b.subblocks.push(record(99, &[], &[]));
    assert!(render(&b).is_err());
    for kind in [BlockType::Fc, BlockType::Fb, BlockType::Ob] {
        b.kind = kind;
        assert!(render(&b).unwrap_err().contains("code stays"));
    }
}

#[test]
fn refuse_incomplete_or_stale_data_and_unresolved_types() {
    let mut b = db();
    b.subblocks.push(record(6, STRUCT, &[]));
    b.subblocks[1].timestamp2.clear();
    assert!(render(&b).unwrap_err().contains("stale"));
    b.subblocks[1] = record(6, b"  STRUCT \t\n   b : UDT 22;\t\n  END_STRUCT ;\t", &[]);
    assert!(render(&b).unwrap_err().contains("shape"));
    b.subblocks.pop();
    b.subblocks[0].code.clear();
    assert!(render(&b).is_err());
    b.subblocks[0].interface.pop();
    assert!(render(&b).unwrap_err().contains("truncated"));
}

#[test]
fn refuse_an_instance_whose_fb_has_another_interface_stamp() {
    let mut fb = db();
    fb.kind = BlockType::Fb;
    fb.number = 7;
    fb.subblocks = vec![record(14, &[], &[])];
    let mut instance = db();
    instance.subblocks[0].interface = vec![10, 7, 0, 5, 0, 0, 0, 17, 4, 1, 5, 4];
    let reason = |fb: &Block| {
        let program = [fb.clone(), instance.clone()];
        Program::new(&program).render(&instance).err()
    };
    assert_eq!(reason(&fb), None);
    fb.subblocks[0].timestamp2 = vec![2; 6];
    assert!(reason(&fb).unwrap().contains("its FB"));
}
