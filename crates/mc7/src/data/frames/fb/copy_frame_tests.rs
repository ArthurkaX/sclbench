use super::*;
use crate::{
    blocks::DbMembers,
    db_values::fixtures::cat_call_io2_db1101,
    interface::{DataType, Declaration, LocalRange, Section},
};

fn hex(text: &str) -> Vec<u8> {
    text.split_whitespace()
        .map(|byte| u8::from_str_radix(byte, 16).unwrap())
        .collect()
}

fn instance(rows: &[(&str, Section, DataType, u16)]) -> Interface {
    let declarations = rows
        .iter()
        .map(|&(name, section, ty, _)| Declaration {
            name: name.into(),
            section,
            ty,
            shape: None,
        })
        .collect();
    Interface {
        declarations,
        fb_formals: rows
            .iter()
            .map(|&(name, _, _, bits)| (bits, name.into()))
            .collect(),
        ..Interface::default()
    }
}

/// An FC copies SFB outputs back into its own OUT formals: the declared
/// formal widths resolve the BOOL and WORD destinations, and a known
/// different width still refuses.
#[test]
fn fc_copy_back_to_declared_out_formals() {
    let prelude = "10 09 41 60 00 08 FB 7C FB 79 00 46 FE 6F 00 04";
    let entry = "FE 0B 84 00 00 00";
    let call = "FB 76 00 04";
    let leave = "FE 6B 00 04";
    let close = "FB 7C 10 0A";
    let bool_out = "00 50 00 08 FB 92 00 02";
    let word_out = "7E 52 00 0A FB C5 00 04";
    let callee = instance(&[
        ("c", Section::Out, DataType::Bool, 8 * 8),
        ("w", Section::Out, DataType::Word, 10 * 8),
    ]);
    let formal = |name: &str, ty| Declaration {
        name: name.into(),
        section: Section::Out,
        ty,
        shape: None,
    };
    let caller = Interface {
        declarations: vec![
            formal("OUT0", DataType::Bool),
            formal("OUT1", DataType::Word),
        ],
        ..Interface::default()
    };
    let callees = Blocks::from([(BlockKind::Sfb, 4, callee)]);
    let text = |copy_back: &str| -> Vec<String> {
        let bytes = hex(&format!(
            "{prelude} {entry} {call} {leave} {copy_back} {close}"
        ));
        crate::test_support::decode_every_prefix(&bytes, &caller, &callees)
            .iter()
            .map(|i| i.text().replace('\n', " | "))
            .collect()
    };
    assert_eq!(
        text(&format!("{bool_out} {word_out}")),
        ["CALL SFB 4 , DB 70 ( | c := #OUT0, | w := #OUT1)"]
    );
    assert_eq!(
        text(&format!("{bool_out} 7E 53 00 0A FB C5 00 04"))
            .first()
            .map(String::as_str),
        Some("BLD 9"),
        "a DWORD source into a WORD formal refuses"
    );
    assert_eq!(
        text(&format!("7E 52 00 0A FB C5 00 02 {word_out}"))
            .first()
            .map(String::as_str),
        Some("BLD 9"),
        "a WORD source into a BOOL formal refuses"
    );
}

/// Oracle cat_call_io2 FC 1132/1134 building blocks for a synthetic frame:
/// one staged ANY at LW `w` (head BYTE, count, DB number and DB area
/// pointer at byte bit address `bits`).
fn staged_db_any(w: u16, count: u16, db: u16, bits: u16) -> String {
    format!(
        "30 00 10 02 7E 66 {:02X} {:02X} 30 03 {:02X} {:02X} 7E 66 {:02X} {:02X} \
         30 03 {:02X} {:02X} 7E 66 {:02X} {:02X} 38 04 84 00 00 {:02X} 7E 67 {:02X} {:02X}",
        w >> 8,
        w & 0xFF,
        count >> 8,
        count & 0xFF,
        (w + 2) >> 8,
        (w + 2) & 0xFF,
        db >> 8,
        db & 0xFF,
        (w + 4) >> 8,
        (w + 4) & 0xFF,
        bits & 0xFF,
        (w + 6) >> 8,
        (w + 6) & 0xFF,
    )
}

fn sfc20_copy(w: u16, ret: u16) -> String {
    format!(
        "FB 74 00 14 70 0B 00 08 87 00 00 {:02X} 87 00 00 {:02X} 87 00 00 {:02X}",
        w * 8,
        ret * 8,
        (w + 10) * 8
    )
}

fn in_copy(formal_byte: u16, actual_w: u16, instance_w: u16) -> String {
    in_copy_counts(formal_byte, actual_w, instance_w, 8, 8)
}

fn in_copy_counts(
    formal_byte: u16,
    actual_w: u16,
    instance_w: u16,
    actual_count: u16,
    instance_count: u16,
) -> String {
    format!(
        "10 0B {} {} {}",
        staged_db_any(actual_w, actual_count, 1101, 0x10),
        staged_db_any(instance_w, instance_count, 1121, formal_byte * 8),
        sfc20_copy(actual_w, 5)
    )
}

fn out_copy(formal_byte: u16, status: u16, instance_w: u16, actual_w: u16) -> String {
    format!(
        "10 0B 70 06 7E 66 {:02X} {:02X} {} {} {} 7E 62 {:02X} {:02X} 70 07",
        status >> 8,
        status & 0xFF,
        staged_db_any(instance_w, 4, 1121, formal_byte * 8),
        staged_db_any(actual_w, 4, 1101, 0x50),
        sfc20_copy(instance_w, 5),
        status >> 8,
        status & 0xFF
    )
}

fn multiple_copy_callees(i1_section: Section) -> Blocks {
    let formal = |name: &str, section, ty| Declaration {
        name: name.into(),
        section,
        ty,
        shape: None,
    };
    let db = cat_call_io2_db1101();
    let dbtree = |path: &str| {
        db.members
            .iter()
            .find(|member| member.path == path)
            .and_then(|member| member.tree.clone())
            .unwrap()
    };
    let range = |name: &str, start, end, ty| LocalRange {
        bit: None,
        start,
        end,
        name: name.into(),
        ty,
        array: None,
    };
    let callee = Interface {
        declarations: vec![
            formal("i1", i1_section, DataType::Struct),
            formal("e_in", Section::In, DataType::Int),
            formal("i2", Section::In, DataType::Struct),
            formal("e_in2", Section::In, DataType::Int),
            formal("o1", Section::Out, DataType::Struct),
            formal("e_out", Section::Out, DataType::Int),
            formal("o2", Section::Out, DataType::Struct),
        ],
        fb_formals: [
            (0, "i1".into()),
            (64, "e_in".into()),
            (80, "i2".into()),
            (144, "e_in2".into()),
            (160, "o1".into()),
            (192, "e_out".into()),
            (208, "o2".into()),
        ]
        .into(),
        fb_formal_ranges: vec![
            range("i1", 0, 8, DataType::Struct),
            range("e_in", 8, 10, DataType::Int),
            range("i2", 10, 18, DataType::Struct),
            range("e_in2", 18, 20, DataType::Int),
            range("o1", 20, 24, DataType::Struct),
            range("e_out", 24, 26, DataType::Int),
            range("o2", 26, 30, DataType::Struct),
        ],
        type_trees: [
            ("i1".into(), dbtree("m_u")),
            ("i2".into(), dbtree("m_u")),
            ("o1".into(), dbtree("m_s")),
            ("o2".into(), dbtree("m_s")),
        ]
        .into(),
        ..Interface::default()
    };
    let mut callees = Blocks::from([(BlockKind::Fb, 1114, callee)]);
    callees.insert_data_block(1101, DbMembers::Declared(cat_call_io2_db1101().members));
    callees
}

#[test]
fn several_composite_in_and_out_copies_fold_with_reused_scratch() {
    let callees = multiple_copy_callees(Section::In);
    let header = "10 03 41 60 00 04 FB 7C FB 79 04 61 FE 6F 00 00";
    let call = "FE 0B 84 00 00 00 FB 72 04 5A FE 6B 00 00";
    let close = "FB 7C 10 04 65 00";
    let frame = format!(
        "{header} {} 30 03 00 05 7E 56 00 08 {} 30 03 00 06 7E 56 00 12 {call} {} 7E 52 00 18 53 80 {} {close}",
        in_copy(0, 7, 17),
        in_copy(10, 7, 17),
        out_copy(20, 27, 7, 17),
        out_copy(26, 27, 7, 17),
    );
    let expected = "CALL FB 1114 , DB 1121 ( | i1 := DB1101.m_u, | e_in := 5, | i2 := DB1101.m_u, | e_in2 := 6, | o1 := DB1101.m_s, | e_out := QW 0, | o2 := DB1101.m_s)";
    let text: Vec<_> =
        crate::test_support::decode_every_prefix(&hex(&frame), &Interface::default(), &callees)
            .iter()
            .map(|instruction| instruction.text().replace('\n', " | "))
            .collect();
    assert_eq!(text, [expected], "{frame}");
}

#[test]
fn several_composite_copy_refusals_stay_unfolded() {
    let callees = multiple_copy_callees(Section::In);
    let header = "10 03 41 60 00 04 FB 7C FB 79 04 61 FE 6F 00 00";
    let call = "FE 0B 84 00 00 00 FB 72 04 5A FE 6B 00 00";
    let close = "FB 7C 10 04 65 00";
    let folds = |callees: &Blocks, writes: &str, reads: &str| {
        let frame = format!("{header} {writes} {call} {reads} {close}");
        crate::test_support::decode_every_prefix(&hex(&frame), &Interface::default(), callees)
            .iter()
            .any(|instruction| instruction.text().starts_with("CALL FB 1114"))
    };

    // The same formal copied twice.
    assert!(!folds(
        &callees,
        &format!("{} {}", in_copy(0, 7, 17), in_copy(0, 7, 17)),
        &out_copy(20, 27, 7, 17)
    ));
    // IN copies out of declaration order, and OUT copy-backs out of order.
    assert!(!folds(
        &callees,
        &format!("{} {}", in_copy(10, 7, 17), in_copy(0, 7, 17)),
        &out_copy(20, 27, 7, 17)
    ));
    assert!(!folds(
        &callees,
        &in_copy(0, 7, 17),
        &format!("{} {}", out_copy(26, 27, 7, 17), out_copy(20, 27, 7, 17))
    ));
    // Both ANY lengths equal, but not the formal's size.
    assert!(!folds(
        &callees,
        &in_copy_counts(0, 7, 17, 4, 4),
        &out_copy(20, 27, 7, 17)
    ));
    // The two ANY lengths differ.
    assert!(!folds(
        &callees,
        &in_copy_counts(0, 7, 17, 4, 8),
        &out_copy(20, 27, 7, 17)
    ));
    // Live scratch cells overlap within one copy.
    assert!(!folds(
        &callees,
        &in_copy(0, 8, 17),
        &out_copy(20, 27, 7, 17)
    ));
    assert!(!folds(
        &callees,
        &in_copy(0, 7, 17),
        &out_copy(20, 17, 7, 17)
    ));
    // Broken STW saves: restored from another cell, or missing on the second copy.
    let good_out = out_copy(26, 27, 7, 17);
    let wrong_restore = good_out.replace("7E 62 00 1B 70 07", "7E 62 00 1D 70 07");
    assert_ne!(wrong_restore, good_out);
    assert!(!folds(
        &callees,
        &in_copy(0, 7, 17),
        &format!("{} {wrong_restore}", out_copy(20, 27, 7, 17))
    ));
    let missing_save = good_out.replace("10 0B 70 06 7E 66 00 1B", "10 0B");
    assert_ne!(missing_save, good_out);
    assert!(!folds(
        &callees,
        &in_copy(0, 7, 17),
        &format!("{} {missing_save}", out_copy(20, 27, 7, 17))
    ));

    // A copy into an IN_OUT formal is refused even with matching bytes.
    let inout = multiple_copy_callees(Section::InOut);
    assert!(!folds(&inout, &in_copy(0, 7, 17), &out_copy(20, 27, 7, 17)));
}
