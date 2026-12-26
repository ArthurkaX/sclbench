//! FC copy-back AR2 tests: the compiler's step form, saved-cell overlap,
//! restores, and DB selection.

use crate::{
    blocks::Blocks,
    instr::BlockKind,
    interface::{
        ArrayShape, DataType, Declaration, InstanceAccess, Interface, LocalRange, MemberSlot,
        MemberSpace, Section,
    },
};

fn hex(text: &str) -> Vec<u8> {
    text.split_whitespace()
        .map(|byte| u8::from_str_radix(byte, 16).unwrap())
        .collect()
}

/// Copy-back after a call moves `[AR2,P#..]` stores by `+AR2 P#..` until
/// `LAR2 LD` restores the saved base; AR2 must be restored at the end.
#[test]
fn fc_copy_back_moves_ar2_and_requires_its_restore() {
    let callee = Interface {
        declarations: vec![Declaration {
            name: "x".into(),
            section: Section::Out,
            ty: DataType::Word,
            shape: None,
        }],
        ..Interface::default()
    };
    let callees = Blocks::from([(BlockKind::Fc, 220, callee)]);
    let frame = |tail: &str| {
        let bytes = format!(
            "10 01 41 60 00 56 FE 6F 00 14 \
             3D DC 70 0B 00 04 87 00 00 C0 \
             FE 6B 00 14 7E 62 00 18 FE 0A 7F D0 BE 5E 00 40 {tail} 10 02"
        );
        crate::test_support::decode_every_prefix(&hex(&bytes), &Interface::default(), &callees)
            .iter()
            .map(|i| i.text().replace('\n', " | "))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        frame("FE 6B 00 14"),
        ["CALL FC 220 ( | x := DIW [AR2,P#4098.0])"]
    );
    assert_eq!(
        frame("").first().map(String::as_str),
        Some("BLD 1"),
        "copy-back must restore AR2"
    );
    assert_eq!(
        frame("FE 6B 00 16").first().map(String::as_str),
        Some("BLD 1"),
        "copy-back restores only the cell the frame saved"
    );
}

fn fc220_text(bytes: &str) -> Vec<String> {
    let callee = Interface {
        declarations: vec![Declaration {
            name: "x".into(),
            section: Section::Out,
            ty: DataType::Word,
            shape: None,
        }],
        ..Interface::default()
    };
    let callees = Blocks::from([(BlockKind::Fc, 220, callee)]);
    crate::test_support::decode_every_prefix(&hex(bytes), &Interface::default(), &callees)
        .iter()
        .map(|instruction| instruction.text().replace('\n', " | "))
        .collect()
}

const FC220_HEAD: &str = "10 01 41 60 00 56 FE 6F 00 14 \
    3D DC 70 0B 00 04 87 00 00 C0 \
    FE 6B 00 14 7E 62 00 18 FE 0A 7F D0 BE 5E 00 40 FE 6B 00 14 10 02";

/// A `+AR2` step above 0x7fff bits is negative and is refused.
#[test]
fn fc_copy_back_refuses_a_negative_ar2_step() {
    let bytes = FC220_HEAD.replace("FE 0A 7F D0", "FE 0A FF C0");
    assert_eq!(
        fc220_text(&bytes).first().map(String::as_str),
        Some("BLD 1")
    );
}

/// In a run of `+AR2` steps, every step except the last is P#4090.0.
#[test]
fn fc_copy_back_refuses_a_non_compiler_ar2_run() {
    for run in ["FE 0A 7F D0 FE 0A 00 10", "FE 0A 00 80"] {
        let bytes = FC220_HEAD.replace("FE 0A 7F D0", run);
        assert_eq!(
            fc220_text(&bytes).first().map(String::as_str),
            Some("BLD 1"),
            "{run}"
        );
    }
}

/// The saved AR2 cell may not overlap a staged write.
#[test]
fn fc_copy_back_refuses_a_staged_write_over_the_saved_ar2_cell() {
    let bytes = FC220_HEAD.replace("FE 6F 00 14 ", "FE 6F 00 14 30 03 00 05 7E 56 00 14 ");
    assert_eq!(
        fc220_text(&bytes).first().map(String::as_str),
        Some("BLD 1")
    );
}

/// The saved AR2 cell may not overlap a writable V descriptor.
#[test]
fn fc_copy_back_refuses_a_writable_v_descriptor_over_the_saved_ar2_cell() {
    let bytes = FC220_HEAD
        .replace("87 00 00 C0", "87 00 00 A0")
        .replace("7E 62 00 18", "7E 62 00 14");
    assert_eq!(
        fc220_text(&bytes).first().map(String::as_str),
        Some("BLD 1")
    );
}

/// A second TAR2 save while AR2 is shifted is refused.
#[test]
fn fc_copy_back_refuses_a_second_tar2_while_shifted() {
    let bytes = FC220_HEAD
        .replace("FE 6F 00 14 ", "FE 6F 00 14 FE 0A 00 80 FE 6F 00 16 ")
        .replace("FE 6B 00 14", "FE 6B 00 16");
    assert_eq!(
        fc220_text(&bytes).first().map(String::as_str),
        Some("BLD 1")
    );
}

/// After `OPN DB`, a shifted DB indirect store loses the selected DB and
/// stays unfolded; a shifted DI store is still accepted.
#[test]
fn fc_copy_back_refuses_a_shifted_db_store_and_keeps_di() {
    let db = FC220_HEAD
        .replace("FE 6B 00 14 7E", "FE 6B 00 14 20 05 7E")
        .replace("BE 5E 00 40", "BE 4E 00 40");
    assert_eq!(fc220_text(&db).first().map(String::as_str), Some("BLD 1"));
    let di = FC220_HEAD.replace("FE 6B 00 14 7E", "FE 6B 00 14 20 05 7E");
    assert_eq!(
        fc220_text(&di),
        ["CALL FC 220 ( | x := DIW [AR2,P#4098.0])"]
    );
}

const FC220_STAGED: &str = "10 01 41 60 00 56 FE 6F 00 14 \
        FE 0A 7F D0 BE 5A 00 50 FE 6B 00 14 7E 66 00 18 \
        3D DC 70 0B 00 04 87 00 00 C0 10 02";

fn staged_caller() -> Interface {
    Interface {
        instance_access: Some(InstanceAccess::Ar2Relative),
        fb_static_base: Some(0),
        fb_static_ranges: vec![LocalRange {
            bit: None,
            start: 4100,
            end: 4102,
            name: "moved".into(),
            ty: DataType::Word,
            array: None,
        }],
        ..Interface::default()
    }
}

fn fc220_staged_text(bytes: &str) -> Vec<String> {
    let callee = Interface {
        declarations: vec![Declaration {
            name: "x".into(),
            section: Section::In,
            ty: DataType::Word,
            shape: None,
        }],
        ..Interface::default()
    };
    let callees = Blocks::from([(BlockKind::Fc, 220, callee)]);
    crate::test_support::decode_every_prefix(&hex(bytes), &staged_caller(), &callees)
        .iter()
        .map(|instruction| instruction.text().replace('\n', " | "))
        .collect()
}

/// A staged IN load after a `+AR2` run reads the moved address and
/// names the static there.
#[test]
fn fc_staging_moves_a_load_by_the_ar2_run_and_names_the_static() {
    assert_eq!(
        fc220_staged_text(FC220_STAGED),
        ["CALL FC 220 ( | x := #moved)"]
    );
}

/// In a run of `+AR2` steps, every step except the last is P#4090.0.
#[test]
fn fc_staging_refuses_a_non_compiler_ar2_run() {
    for run in ["FE 0A 00 40 FE 0A 00 10", "FE 0A 00 40"] {
        let bytes = FC220_STAGED.replace("FE 0A 7F D0", run);
        assert_eq!(
            fc220_staged_text(&bytes).first().map(String::as_str),
            Some("BLD 1"),
            "{run}"
        );
    }
}

/// A `+AR2` step above 0x7fff bits is negative and is refused.
#[test]
fn fc_staging_refuses_a_negative_ar2_step() {
    let bytes = FC220_STAGED.replace("FE 0A 7F D0", "FE 0A FF C0");
    assert_eq!(
        fc220_staged_text(&bytes).first().map(String::as_str),
        Some("BLD 1")
    );
}

/// A shifted load needs its saved AR2 restored before the call.
#[test]
fn fc_staging_refuses_a_missing_ar2_restore() {
    let bytes = FC220_STAGED.replace("FE 6B 00 14 7E", "7E");
    assert_eq!(
        fc220_staged_text(&bytes).first().map(String::as_str),
        Some("BLD 1")
    );
}

/// The staging restore must load the cell its TAR2 saved.
#[test]
fn fc_staging_refuses_a_restore_of_another_cell() {
    let bytes = FC220_STAGED.replace("FE 6B 00 14 7E", "FE 6B 00 16 7E");
    assert_eq!(
        fc220_staged_text(&bytes).first().map(String::as_str),
        Some("BLD 1")
    );
}

/// A CHAR array inside a UDT stages BYTE only when the declaration text
/// records the UDT path; a direct array or an unproven head stays
/// unfolded.
#[test]
fn an_instance_char_array_inside_a_udt_uses_the_text_path() {
    let frame = |head: &str, count: &str, at: &str| {
        format!(
            "10 01 41 60 00 0E FE 6F 00 0A 30 00 10 {head} 7E 66 00 0F 30 03 {count} \
             7E 66 00 11 FB 4D 7E 66 00 13 FE 0A {at} FE 0D FE 6B 00 0A 7E 67 00 15 \
             FB 70 03 AD 70 0B 00 04 87 00 00 78 FE 6B 00 0A 10 02"
        )
    };
    let caller = |udt_path: Option<bool>| {
        let mut caller = Interface {
            instance_access: Some(InstanceAccess::Ar2Relative),
            ..Interface::default()
        };
        caller.members.push(MemberSlot {
            space: MemberSpace::Instance,
            root: "s_msg".into(),
            byte: 0,
            bit: None,
            ty: DataType::Array,
            size: 10,
            depth: 1,
            array: Some(ArrayShape {
                dims: vec![crate::interface::Bounds {
                    lower: 1,
                    upper: 10,
                }],
                element: DataType::Char,
                element_size: 1,
                header: 0,
                element_shape: None,
            }),
            placeholder: "FIELD0".into(),
            path: "s_msg.FIELD0".into(),
            named: true,
            of_instance: None,
            recorded: false,
            tree: None,
        });
        match udt_path {
            Some(true) => caller.apply_declaration_text_with_udts(
                "VAR\n s_msg : UDT 7;\nEND_VAR",
                &std::collections::BTreeMap::from([(
                    7,
                    "STRUCT\n body : ARRAY [1..10] OF CHAR;\nEND_STRUCT;".to_owned(),
                )]),
            ),
            Some(false) => caller.apply_declaration_text(
                "VAR\n s_msg : STRUCT\n  body : ARRAY [1..10] OF CHAR;\n END_STRUCT;\nEND_VAR",
            ),
            None => {}
        }
        caller
    };
    let callee = Interface {
        declarations: vec![Declaration {
            name: "a".into(),
            section: Section::In,
            ty: DataType::Any,
            shape: None,
        }],
        ..Interface::default()
    };
    let callees = Blocks::from([(BlockKind::Fc, 941, callee)]);
    let decoded = |caller: &Interface, bytes: String| {
        crate::test_support::decode_every_prefix(&hex(&bytes), caller, &callees)
            .iter()
            .map(|i| i.text().replace('\n', " | "))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        decoded(&caller(Some(true)), frame("02", "00 0A", "00 00")),
        ["CALL FC 941 ( | a := #s_msg.body)"]
    );
    assert!(decoded(&caller(None), frame("02", "00 0A", "00 00")).len() > 1);
    assert!(decoded(&caller(Some(true)), frame("03", "00 0A", "00 00")).len() > 1);
    assert_eq!(
        decoded(&caller(Some(false)), frame("03", "00 0A", "00 00")),
        ["CALL FC 941 ( | a := #s_msg.body)"]
    );
    assert!(decoded(&caller(Some(true)), frame("02", "00 09", "00 00")).len() > 1);
    assert!(decoded(&caller(Some(true)), frame("02", "00 0A", "00 01")).len() > 1);
}
