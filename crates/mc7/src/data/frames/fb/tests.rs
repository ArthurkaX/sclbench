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

/// FB `number` with the one formal `x` at the start of its instance.
fn callee(section: Section, ty: DataType) -> Interface {
    Interface {
        declarations: vec![Declaration {
            name: "x".into(),
            section,
            ty,
            shape: None,
        }],
        fb_formals: [(0, "x".into())].into(),
        ..Interface::default()
    }
}

fn folded(bytes: &str, caller: &Interface, callee: Interface) -> Vec<String> {
    let number = 200;
    let callees = Blocks::from([(BlockKind::Fb, number, callee)]);
    crate::test_support::decode_every_prefix(&hex(bytes), caller, &callees)
        .iter()
        .map(|i| i.text().replace('\n', " | "))
        .collect()
}

/// One frame per row, bytes and STEP 7's text from oracle run cat_call3
/// (FC 500-517 calling FB 200-217 with instance DB 200-217, renumbered
/// to FB 200 / DB 200 here): an FC caller whose locals have no name at
/// the addresses used.
#[test]
fn stl_fb_frames_fold_into_one_call() {
    let prelude = "10 03 41 60 00 56 FB 7C FB 79 00 C8 FE 6F 00 52";
    let call = "FE 0B 84 00 00 00 75 C8 FE 6B 00 52";
    let close = "FB 7C 10 04";
    let rows = [
        (Section::In, DataType::Bool, "68 1D 41 50 00 00", "", "TRUE"),
        (
            Section::In,
            DataType::Bool,
            "87 14 41 50 00 00",
            "",
            "M 20.7",
        ),
        // cat_call_b12 FC 712: the source's DIX, read with the instance open.
        (
            Section::In,
            DataType::Bool,
            "00 55 00 04 41 50 00 00",
            "",
            "DIX 4.5",
        ),
        (
            Section::In,
            DataType::Bool,
            "FB 79 00 01 00 53 00 02 FB 79 00 C8 41 50 00 00",
            "",
            "DB1.DBX 2.3",
        ),
        (
            Section::In,
            DataType::Byte,
            "28 FF 7E 55 00 00",
            "",
            "B#16#FF",
        ),
        (
            Section::In,
            DataType::Word,
            "30 03 12 34 7E 56 00 00",
            "",
            "W#16#1234",
        ),
        (
            Section::In,
            DataType::Int,
            "30 03 FF FB 7E 56 00 00",
            "",
            "-5",
        ),
        (
            Section::In,
            DataType::Int,
            "7E 02 01 00 7E 56 00 00",
            "",
            "PIW 256",
        ),
        (
            Section::In,
            DataType::Real,
            "38 03 3F C0 00 00 7E 57 00 00",
            "",
            "1.500000e+00",
        ),
        (
            Section::In,
            DataType::DInt,
            "1A 0C 7E 57 00 00",
            "",
            "MD 12",
        ),
        (
            Section::Out,
            DataType::Bool,
            "",
            "00 50 00 00 DA 80",
            "Q 0.2",
        ),
        (
            Section::Out,
            DataType::Bool,
            "",
            "00 50 00 00 FB 79 00 01 41 53 00 02 FB 79 00 C8",
            "DB1.DBX 2.3",
        ),
        (
            Section::Out,
            DataType::Word,
            "",
            "7E 52 00 00 53 80",
            "QW 0",
        ),
        (
            Section::InOut,
            DataType::Int,
            "7E 62 00 14 7E 56 00 00",
            "7E 52 00 00 7E 66 00 14",
            "LW 20",
        ),
        (
            Section::InOut,
            DataType::Int,
            "FB 79 00 01 7E 52 00 04 FB 79 00 C8 7E 56 00 00",
            "7E 52 00 00 FB 79 00 01 7E 56 00 04 FB 79 00 C8",
            "DB1.DBW 4",
        ),
        (
            Section::InOut,
            DataType::Bool,
            "C2 80 41 50 00 00",
            "00 50 00 00 DA 80",
            "Q 0.2",
        ),
    ];
    let caller = Interface {
        ..Interface::default()
    };
    for (section, ty, writes, copy_back, actual) in rows {
        let bytes = format!("{prelude} {writes} {call} {copy_back} {close}");
        let text = folded(&bytes, &caller, callee(section, ty));
        let expected = format!("CALL FB 200 , DB 200 ( | x := {actual})");
        assert_eq!(text, [expected], "{bytes}");
    }
}

/// An FB caller reaches its own formals through AR2 in DB after `CDB`
/// (oracle cat_call3 FB 600, `A DBX [AR2,P#0.0]` is `#in_b`); a frame
/// without parameters is the bare call; a cell that is no formal of its
/// width leaves the frame unfolded.
#[test]
fn caller_instance_bare_call_and_unknown_cells() {
    let prelude = "10 03 41 60 00 56 FB 7C FB 79 00 C8 FE 6F 00 52";
    let call = "FE 0B 84 00 00 00 75 C8 FE 6B 00 52 FB 7C 10 04";
    let fb_caller = Interface {
        instance_access: Some(crate::InstanceAccess::Ar2Relative),
        fb_formals: [(0, "in_b".into())].into(),
        fb_formal_ranges: vec![LocalRange {
            start: 0,
            end: 0,
            bit: Some(0),
            name: "in_b".into(),
            ty: DataType::Bool,
            array: None,
        }],
        ..Interface::default()
    };
    let text = folded(
        &format!("{prelude} 79 48 00 00 41 50 00 00 {call}"),
        &fb_caller,
        callee(Section::In, DataType::Bool),
    );
    assert_eq!(text, ["CALL FB 200 , DB 200 ( | x := #in_b)"]);

    let text = folded(
        &format!("{prelude} {call}"),
        &Interface::default(),
        callee(Section::In, DataType::Bool),
    );
    assert_eq!(text, ["CALL FB 200 , DB 200"]);

    // `T DIW 0` into a BYTE formal.
    let text = folded(
        &format!("{prelude} 30 03 00 05 7E 56 00 00 {call}"),
        &Interface::default(),
        callee(Section::In, DataType::Byte),
    );
    assert_eq!(text.first().map(String::as_str), Some("BLD 3"));
}

/// An Absolute instance-access caller (`CODE_VERSION1`) opens its frame
/// without the RLO save and keeps the AR2 save just before the call.
#[test]
fn absolute_instance_frame_folds_with_a_late_ar2_save() {
    let prelude = "10 03 FB 7C FB 79 00 C8";
    let call = "FE 0B 84 00 00 00 75 C8 FE 6B 00 52";
    let close = "FB 7C 10 04";
    let caller = Interface {
        instance_access: Some(crate::InstanceAccess::Absolute),
        ..Interface::default()
    };
    let bytes = format!("{prelude} 30 03 00 05 7E 56 00 00 FE 6F 00 52 {call} {close}");
    let text = folded(&bytes, &caller, callee(Section::In, DataType::Int));
    assert_eq!(text, ["CALL FB 200 , DB 200 ( | x := 5)"]);
}

/// BLOCK_DB and BLOCK_FB formals stage as one word each, like the other
/// scalar formals, and the frame folds instead of staying raw.
#[test]
fn block_typed_formals_fold_as_words() {
    let prelude = "10 03 41 60 00 56 FB 7C FB 79 00 C8 FE 6F 00 52";
    let call = "FE 0B 84 00 00 00 75 C8 FE 6B 00 52";
    let close = "FB 7C 10 04";
    let fb = instance(&[
        ("b", Section::In, DataType::BlockDb, 0),
        ("f", Section::In, DataType::BlockFb, 16),
    ]);
    let bytes = format!("{prelude} 30 03 00 05 7E 56 00 00 30 03 00 06 7E 56 00 02 {call} {close}");
    let text = folded(&bytes, &Interface::default(), fb);
    assert_eq!(text, ["CALL FB 200 , DB 200 ( | b := DB 5, | f := FB 6)"]);
}

/// An instance's formals, one `(name, section, type, bit offset)` per row.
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

/// `L DBNO` is the caller's own instance in a multi-instance frame too,
/// but only after the prelude `CDB` put the caller's instance in DB.
#[test]
fn multi_instance_dbno_needs_the_prelude_cdb() {
    let prelude = "10 0E 41 60 00 58 FB 4D 7E 66 00 56 FB 7C FB 69 00 56 FE 6F 00 52";
    let writes = "FB 4C BE 5E 01 B0";
    let call = "FE 0A 01 B0 FB 72 01 90 FE 6B 00 52";
    let close = "FB 7C 10 0F";
    let fb400 = Interface {
        declarations: vec![Declaration {
            name: "x".into(),
            section: Section::In,
            ty: DataType::Word,
            shape: None,
        }],
        fb_formals: [(0, "x".into())].into(),
        ..Interface::default()
    };
    let caller = Interface {
        instance_access: Some(crate::InstanceAccess::Ar2Relative),
        fb_static_base: Some(54 * 8),
        fb_static_ranges: vec![LocalRange {
            bit: None,
            start: 0,
            end: 8,
            name: "inst".into(),
            ty: DataType::PointerStruct,
            array: None,
        }],
        type_names: [("inst".into(), "FB 400".into())].into(),
        ..Interface::default()
    };
    let callees = Blocks::from([(BlockKind::Fb, 400, fb400)]);
    let text = |prelude: &str| {
        let bytes = hex(&format!("{prelude} {writes} {call} {close}"));
        crate::test_support::decode_every_prefix(&bytes, &caller, &callees)
            .iter()
            .map(|i| i.text().replace('\n', " | "))
            .collect::<Vec<_>>()
    };
    assert_eq!(text(prelude), ["CALL #inst ( | x := DINO)"]);
    let no_cdb = prelude.replace("FB 7C ", "");
    assert_eq!(text(&no_cdb).first().map(String::as_str), Some("BLD 14"));
}

/// A load into a write after `+AR2` moves by the run and names the
/// static at the sum.
#[test]
fn fb_write_loads_move_by_the_ar2_run_and_name_the_static() {
    let prelude = "10 0E 41 60 00 58 FB 4D 7E 66 00 56 FB 7C FB 69 00 56 FE 6F 00 52";
    let writes = "FE 0A 7F D0 79 48 00 10 FE 6B 00 52 79 DA 01 B0";
    let call = "FE 0A 01 B0 FB 72 01 90 FE 6B 00 52";
    let close = "FB 7C 10 0F";
    let callee = Interface {
        declarations: vec![Declaration {
            name: "x".into(),
            section: Section::In,
            ty: DataType::Bool,
            shape: None,
        }],
        fb_formals: [(0, "x".into())].into(),
        ..Interface::default()
    };
    let callees = Blocks::from([(BlockKind::Fb, 400, callee)]);
    let range = |name: &str, ty, start, end| LocalRange {
        bit: None,
        start,
        end,
        name: name.into(),
        ty,
        array: None,
    };
    let caller = Interface {
        instance_access: Some(crate::InstanceAccess::Ar2Relative),
        fb_static_base: Some(0),
        fb_static_ranges: vec![
            range("inst", DataType::PointerStruct, 54, 60),
            LocalRange {
                bit: Some(0),
                start: 4092,
                end: 4093,
                name: "moved".into(),
                ty: DataType::Bool,
                array: None,
            },
        ],
        type_names: [("inst".into(), "FB 400".into())].into(),
        ..Interface::default()
    };
    let text = |writes: &str| -> Vec<String> {
        let bytes = format!("{prelude} {writes} {call} {close}");
        crate::test_support::decode_every_prefix(&hex(&bytes), &caller, &callees)
            .iter()
            .map(|i| i.text().replace('\n', " | "))
            .collect()
    };
    assert_eq!(
        text(writes),
        ["CALL #inst ( | x := #moved)"],
        "the load moves by +AR2"
    );
    let non_compiler = writes.replace("FE 0A 7F D0", "FE 0A 00 40 FE 0A 00 10");
    assert_eq!(
        text(&non_compiler).first().map(String::as_str),
        Some("BLD 14"),
        "a non-compiler +AR2 run is refused"
    );
    let no_restore = writes.replace("FE 6B 00 52 ", "");
    assert_eq!(
        text(&no_restore).first().map(String::as_str),
        Some("BLD 14"),
        "the saved AR2 must be restored"
    );
    let wrong_restore = writes.replace("FE 6B 00 52 ", "FE 6B 00 54 ");
    assert_eq!(
        text(&wrong_restore).first().map(String::as_str),
        Some("BLD 14"),
        "the restore must load the saved cell"
    );
}

/// A write's `LAR2 LD` must load the cell the prelude's `TAR2` saved.
#[test]
fn fb_writes_restore_the_prelude_saved_ar2_cell() {
    let prelude = "10 03 41 60 00 56 FB 7C FB 79 00 C8 FE 6F 00 52";
    let call = "FE 0B 84 00 00 00 75 C8 FE 6B 00 52";
    let close = "FB 7C 10 04";
    let bytes = format!("{prelude} FE 6B 00 4E 30 03 00 05 7E 56 00 00 {call} {close}");
    let text = folded(
        &bytes,
        &Interface::default(),
        callee(Section::In, DataType::Int),
    );
    assert_eq!(text.first().map(String::as_str), Some("BLD 3"));
}

/// Oracle run cat_call_sfb1: an SFB call is the FB frame opened by
/// `BLD 9` and closed by `BLD 10`. FC 781 calls TON (SFB 4) with
/// instance DB 70 and passes the instance's own `DB70.DBX 0.0`, so the
/// write and the copy-back reopen the instance the frame has open;
/// FC 784 calls PUT (SFB 15) with DB 71, whose IN_OUT ANY formals take
/// four cells each (`ADDR_1 := P#DB6.DBX 0.0 BYTE 8`; STEP 7 shows
/// `SD_1` by DB 6's member name, which this test's DB 6 does not have).
#[test]
fn sfb_frames_fold_with_any_and_own_instance() {
    let ton = instance(&[
        ("IN", Section::In, DataType::Bool, 0),
        ("PT", Section::In, DataType::Time, 16),
        ("Q", Section::Out, DataType::Bool, 48),
        ("ET", Section::Out, DataType::Time, 64),
    ]);
    let mut put = vec![
        ("REQ", Section::In, DataType::Bool, 0),
        ("ID", Section::In, DataType::Word, 16),
        ("DONE", Section::Out, DataType::Bool, 32),
        ("ERROR", Section::Out, DataType::Bool, 33),
        ("STATUS", Section::Out, DataType::Word, 48),
    ];
    let any = ["ADDR_1", "ADDR_2", "ADDR_3", "ADDR_4", "SD_1"];
    put.extend(
        (0..)
            .zip(any)
            .map(|(i, name)| (name, Section::InOut, DataType::Any, 64 + i * 80)),
    );
    let rows = [
        (
            4,
            ton,
            "10 09 41 60 00 08 FB 7C FB 79 00 46 FE 6F 00 04 \
                 FB 79 00 46 00 50 00 00 FB 79 00 46 41 50 00 00 \
                 FE 0B 84 00 00 00 FB 76 00 04 FE 6B 00 04 \
                 00 50 00 06 FB 79 00 46 41 50 00 06 FB 79 00 46 \
                 7E 53 00 08 FB 79 00 06 7E 57 00 00 FB 79 00 46 FB 7C 10 0A",
            "CALL SFB 4 , DB 70 ( | IN := DB70.DBX 0.0, | Q := DB70.DBX 6.0, | \
                 ET := DB6.DBD 0)",
        ),
        (
            15,
            instance(&put),
            "10 09 41 60 00 08 FB 7C FB 79 00 47 FE 6F 00 04 \
                 80 00 41 50 00 00 30 03 00 03 7E 56 00 02 \
                 30 00 10 02 7E 56 00 08 30 03 00 08 7E 56 00 0A \
                 30 03 00 06 7E 56 00 0C 38 04 84 00 00 00 7E 57 00 0E \
                 30 00 10 02 7E 56 00 30 30 03 00 02 7E 56 00 32 \
                 30 03 00 06 7E 56 00 34 38 04 84 00 00 00 7E 57 00 36 \
                 FE 0B 84 00 00 00 FB 76 00 0F FE 6B 00 04 \
                 00 50 00 04 FB 79 00 47 41 50 00 04 FB 79 00 47 \
                 00 51 00 04 9A 00 7E 52 00 06 13 1E FB 7C 10 0A",
            "CALL SFB 15 , DB 71 ( | REQ := M 0.0, | ID := W#16#3, | \
                 DONE := DB71.DBX 4.0, | ERROR := M 0.2, | STATUS := MW 30, | \
                 ADDR_1 := P#DB6.DBX 0.0 BYTE 8, | SD_1 := P#DB6.DBX 0.0 BYTE 2)",
        ),
    ];
    for (number, callee, bytes, expected) in rows {
        let callees = Blocks::from([(BlockKind::Sfb, number, callee)]);
        let text: Vec<_> =
            crate::test_support::decode_every_prefix(&hex(bytes), &Interface::default(), &callees)
                .iter()
                .map(|i| i.text().replace('\n', " | "))
                .collect();
        assert_eq!(text, [expected], "SFB {number}");
    }
}

/// Oracle run cat_call_p4 FC 792: an FC passes its own ANY temporary to
/// the IN_OUT ANY of an SFB instance by copying its ten bytes, and STEP 7
/// shows the temporary itself.
#[test]
fn an_any_temporary_copied_whole_is_the_actual() {
    let brcv = instance(&[
        ("EN_R", Section::In, DataType::Bool, 0),
        ("ID", Section::In, DataType::Word, 16),
        ("RD_1", Section::InOut, DataType::Any, 96),
    ]);
    let caller = Interface {
        local_ranges: [("a", DataType::Any, 0, 10), ("len", DataType::Word, 10, 2)]
            .into_iter()
            .map(|(name, ty, start, size)| LocalRange {
                bit: None,
                start,
                end: start + size,
                name: name.into(),
                ty,
                array: None,
            })
            .collect(),
        ..Interface::default()
    };
    let callees = Blocks::from([(BlockKind::Sfb, 13, brcv)]);
    let bytes = "10 09 41 60 00 10 FB 7C FB 79 00 50 FE 6F 00 0C \
                     7E 63 00 00 7E 57 00 0C 7E 63 00 04 7E 57 00 10 \
                     7E 62 00 08 7E 56 00 14 \
                     FE 0B 84 00 00 00 FB 76 00 0D FE 6B 00 0C FB 7C 10 0A";
    let text: Vec<_> = crate::test_support::decode_every_prefix(&hex(bytes), &caller, &callees)
        .iter()
        .map(|i| i.text().replace('\n', " | "))
        .collect();
    assert_eq!(text, ["CALL SFB 13 , DB 80 ( | RD_1 := #a)"]);
}

/// Oracle run cat_call_fbany: FC 760-779 call FB 140 (`x : ANY`,
/// `p : POINTER`, `k : INT`, all IN) with DB 140, writing an ANY as four
/// cells and a POINTER as two, in the order an FC stages them. The
/// DB 6 here has no members, so STEP 7's `DB6.f` is its ANY.
#[test]
fn fb_any_and_pointer_inputs_fold() {
    let prelude = "10 03 41 60 00 0C FB 7C FB 79 00 8C FE 6F 00 08";
    let call = "FE 0B 84 00 00 00 75 8C FE 6B 00 08 FB 7C 10 04";
    let rows = [
        (
            "30 00 10 02 7E 56 00 00 30 03 00 02 7E 56 00 02 \
                 30 03 00 06 7E 56 00 04 38 04 84 00 00 00 7E 57 00 06",
            "x := P#DB6.DBX 0.0 BYTE 2",
        ),
        (
            "30 03 00 00 7E 56 00 0A 38 04 83 00 00 60 7E 57 00 0C",
            "p := P#M 12.0",
        ),
        (
            "30 00 10 02 7E 56 00 00 30 03 00 02 7E 56 00 02 \
                 30 03 00 06 7E 56 00 04 38 04 84 00 00 00 7E 57 00 06 \
                 30 03 00 00 7E 56 00 0A 38 04 83 00 00 20 7E 57 00 0C \
                 30 03 00 07 7E 56 00 10",
            "x := P#DB6.DBX 0.0 BYTE 2, | p := P#M 4.0, | k := 7",
        ),
    ];
    let fb140 = instance(&[
        ("x", Section::In, DataType::Any, 0),
        ("p", Section::In, DataType::Pointer, 80),
        ("k", Section::In, DataType::Int, 128),
    ]);
    let callees = Blocks::from([(BlockKind::Fb, 140, fb140)]);
    for (writes, actuals) in rows {
        let bytes = hex(&format!("{prelude} {writes} {call}"));
        let text: Vec<_> =
            crate::test_support::decode_every_prefix(&bytes, &Interface::default(), &callees)
                .iter()
                .map(|i| i.text().replace('\n', " | "))
                .collect();
        assert_eq!(text, [format!("CALL FB 140 , DB 140 ( | {actuals})")]);
    }
}

/// Oracle run cat_call_b14: FB 858-862 call `inst : FB 400`, the
/// multi-instance at byte 54 of their instance, with FB 400's
/// `a : BOOL` (IN), `b : INT` (IN), `c : BOOL` (OUT), `d : INT`
/// (IN_OUT); without a static of that FB at that byte the frame stays.
#[test]
fn multi_instance_frames_fold_into_one_call() {
    let prelude = "10 0E 41 60 00 58 FB 4D 7E 66 00 56 FB 7C FB 69 00 56 FE 6F 00 52";
    let call = "FE 0A 01 B0 FB 72 01 90 FE 6B 00 52";
    let close = "FB 7C 10 0F";
    let rows = [
        (
            "80 01 79 DA 01 B0 12 0A BE 5E 01 C0 12 0C BE 5E 01 E0",
            "79 58 01 D0 98 02 BE 5A 01 E0 13 0C",
            ["M 1.0", "MW 10", "M 2.0", "MW 12"],
        ),
        (
            "79 48 00 00 79 DA 01 B0 BE 4A 00 20 BE 5E 01 C0 BE 4A 01 40 BE 5E 01 E0",
            "79 58 01 D0 79 CA 00 90 BE 5A 01 E0 BE 4E 01 40",
            ["#in_b", "#in_i", "#out_b", "#io_i"],
        ),
        (
            "FB 79 00 01 00 50 00 00 FB 69 00 56 79 DA 01 B0 \
                 FB 79 00 01 7E 52 00 02 FB 69 00 56 BE 5E 01 C0 \
                 FB 79 00 01 7E 52 00 06 FB 69 00 56 BE 5E 01 E0",
            "79 58 01 D0 FB 79 00 01 41 50 00 04 FB 69 00 56 \
                 BE 5A 01 E0 FB 79 00 01 7E 56 00 06 FB 69 00 56",
            ["DB1.DBX 0.0", "DB1.DBW 2", "DB1.DBX 4.0", "DB1.DBW 6"],
        ),
    ];
    let formal = |name: &str, section, ty| Declaration {
        name: name.into(),
        section,
        ty,
        shape: None,
    };
    let fb400 = Interface {
        declarations: vec![
            formal("a", Section::In, DataType::Bool),
            formal("b", Section::In, DataType::Int),
            formal("c", Section::Out, DataType::Bool),
            formal("d", Section::InOut, DataType::Int),
        ],
        fb_formals: [
            (0, "a".into()),
            (16, "b".into()),
            (32, "c".into()),
            (48, "d".into()),
        ]
        .into(),
        ..Interface::default()
    };
    let caller = |fb: &str| Interface {
        instance_access: Some(crate::InstanceAccess::Ar2Relative),
        fb_formals: [
            (0, "in_b".into()),
            (32, "in_i".into()),
            (144, "out_b".into()),
            (320, "io_i".into()),
        ]
        .into(),
        fb_formal_ranges: vec![
            LocalRange {
                start: 0,
                end: 0,
                bit: Some(0),
                name: "in_b".into(),
                ty: DataType::Bool,
                array: None,
            },
            LocalRange {
                start: 4,
                end: 6,
                bit: None,
                name: "in_i".into(),
                ty: DataType::Int,
                array: None,
            },
            LocalRange {
                start: 18,
                end: 18,
                bit: Some(0),
                name: "out_b".into(),
                ty: DataType::Bool,
                array: None,
            },
            LocalRange {
                start: 40,
                end: 42,
                bit: None,
                name: "io_i".into(),
                ty: DataType::Int,
                array: None,
            },
        ],
        type_names: [
            ("in_b".into(), "BOOL".into()),
            ("in_i".into(), "INT".into()),
            ("out_b".into(), "BOOL".into()),
            ("io_i".into(), "INT".into()),
            ("inst".into(), fb.into()),
        ]
        .into(),
        fb_static_base: Some(54 * 8),
        fb_static_ranges: vec![LocalRange {
            bit: None,
            start: 0,
            end: 8,
            name: "inst".into(),
            ty: DataType::PointerStruct,
            array: None,
        }],
        ..Interface::default()
    };
    let callees = Blocks::from([(BlockKind::Fb, 400, fb400)]);
    for (writes, copy_back, [a, b, c, d]) in rows {
        let bytes = hex(&format!("{prelude} {writes} {call} {copy_back} {close}"));
        let text = |caller| -> Vec<String> {
            crate::test_support::decode_every_prefix(&bytes, &caller, &callees)
                .iter()
                .map(|i| i.text().replace('\n', " | "))
                .collect()
        };
        let expected = format!("CALL #inst ( | a := {a}, | b := {b}, | c := {c}, | d := {d})");
        assert_eq!(text(caller("FB 400")), [expected]);
        assert_eq!(
            text(caller("FB 401")).first().map(String::as_str),
            Some("BLD 14")
        );
    }

    let row2_writes = "79 48 00 00 79 DA 01 B0 BE 4A 00 20 BE 5E 01 C0 BE 4A 01 40 BE 5E 01 E0";
    let row2_reads = "79 58 01 D0 79 CA 00 90 BE 5A 01 E0 BE 4E 01 40";
    let refuses = |writes: &str, reads: &str| {
        let bytes = hex(&format!("{prelude} {writes} {call} {reads} {close}"));
        let text: Vec<_> =
            crate::test_support::decode_every_prefix(&bytes, &caller("FB 400"), &callees)
                .iter()
                .map(|instruction| instruction.text())
                .collect();
        assert!(text.iter().any(|line| line == "BLD 14"), "{text:?}");
    };
    // A duplicate T or = store, a duplicate T or = copy-back, and a
    // write or copy-back order that goes backward all refuse.
    refuses(
        &format!("79 48 00 00 79 DA 01 B0 79 48 00 00 79 DA 01 B0 {row2_writes}"),
        row2_reads,
    );
    let dup_t = row2_writes.replace(
        "BE 4A 00 20 BE 5E 01 C0",
        "BE 4A 00 20 BE 5E 01 C0 BE 4A 00 20 BE 5E 01 C0",
    );
    refuses(&dup_t, row2_reads);
    refuses(
        row2_writes,
        &row2_reads.replace(
            "79 58 01 D0 79 CA 00 90",
            "79 58 01 D0 79 CA 00 90 79 58 01 D0 79 CA 00 90",
        ),
    );
    refuses(
        row2_writes,
        &row2_reads.replace(
            "BE 5A 01 E0 BE 4E 01 40",
            "BE 5A 01 E0 BE 4E 01 40 BE 5A 01 E0 BE 4E 01 40",
        ),
    );
    refuses(
        &row2_writes.replace(
            "79 48 00 00 79 DA 01 B0 BE 4A 00 20 BE 5E 01 C0",
            "BE 4A 00 20 BE 5E 01 C0 79 48 00 00 79 DA 01 B0",
        ),
        row2_reads,
    );
    refuses(
        row2_writes,
        &row2_reads.replace(
            "79 58 01 D0 79 CA 00 90 BE 5A 01 E0 BE 4E 01 40",
            "BE 5A 01 E0 BE 4E 01 40 79 58 01 D0 79 CA 00 90",
        ),
    );
    // DI must hold the instance again after the last write and at CDB.
    refuses(&format!("{row2_writes} FB 79 00 47"), row2_reads);
    refuses(row2_writes, &format!("{row2_reads} FB 79 00 47"));
}

/// Oracle run sfbinst1, FB 1670: `CALL #t` of `t : SFB 4` at byte 8 of
/// its instance opens with `BLD 16` and closes with `BLD 17`; the bytes
/// are the whole code and interface subblocks.
#[test]
fn a_multi_instance_sfb_frame_folds_into_one_call() {
    let code = hex(
        "10 10 41 60 00 06 FB 4D 7E 66 00 04 FB 7C FB 69 00 04 FE 6F 00 00 \
             79 48 00 00 79 DA 00 40 38 03 00 00 07 D0 BE 5F 00 50 FE 0A 00 40 \
             FB 76 00 04 FE 6B 00 00 FB 7C 10 11 79 58 00 70 79 DA 00 20 65 00",
    );
    let mut caller = Interface::from_ssbpart(&hex(
        "01 00 00 20 00 00 00 01 01 05 01 01 02 05 04 1B 04 00 11 04 07 01 01 \
             0B 01 01 02 0B 02 02 04 0B 04 0B 04 01 04 04 04 00",
    ));
    caller.instance_access = Some(crate::InstanceAccess::Ar2Relative);
    crate::name_instances(&mut caller, &Blocks::default());
    let text: Vec<_> = crate::test_support::decode_every_prefix(&code, &caller, &Blocks::default())
        .iter()
        .map(|instruction| instruction.text().replace('\n', " | "))
        .collect();
    assert_eq!(
        text,
        [
            "CALL #STAT4 ( | IN := #IN0, | PT := T#2S)",
            "A #STAT4.Q",
            "= #OUT2",
        ]
    );
}

/// Oracle run cat_call_io2: FB 1110 has the composite IN_OUT formals
/// `u : UDT 1100`, `s : STRUCT`, `a : ARRAY`, `i_dt : DATE_AND_TIME`,
/// each a POINTER in its instance (DIW 0 / DID 2, 6, 12, 18). FC 1130
/// passes the members of DB 1101, FC 1131 its temporaries, FB 1142 the
/// members again to the multi-instance `inst`; the bytes are the whole
/// code subblock of each.
#[test]
fn composite_inout_frames_fold_into_one_call() {
    let rows = [
        (
            "FC 1130",
            "10 03 41 60 00 04 FB 7C FB 79 04 60 FE 6F 00 00 30 03 04 4D 7E 56 00 00 38 04 84 00 00 10 7E 57 00 02 30 03 04 4D 7E 56 00 06 38 04 84 00 00 50 7E 57 00 08 30 03 04 4D 7E 56 00 0C 38 04 84 00 00 70 7E 57 00 0E 30 03 04 4D 7E 56 00 12 38 04 84 00 01 10 7E 57 00 14 FE 0B 84 00 00 00 FB 72 04 56 FE 6B 00 00 FB 7C 10 04 65 00",
            "CALL FB 1110 , DB 1120 ( | u := DB1101.m_u, | s := DB1101.m_s, | a := DB1101.m_arr, | i_dt := DB1101.m_dt)",
        ),
        (
            "FC 1131",
            "10 03 41 60 00 20 FB 7C FB 79 04 60 FE 6F 00 1C 30 03 00 00 7E 56 00 00 38 04 87 00 00 00 7E 57 00 02 30 03 00 00 7E 56 00 06 38 04 87 00 00 40 7E 57 00 08 30 03 00 00 7E 56 00 0C 38 04 87 00 00 60 7E 57 00 0E 30 03 00 00 7E 56 00 12 38 04 87 00 00 A0 7E 57 00 14 FE 0B 84 00 00 00 FB 72 04 56 FE 6B 00 1C FB 7C 10 04 65 00",
            "CALL FB 1110 , DB 1120 ( | u := #t_u, | s := #t_s, | a := #t_a, | i_dt := #t_dt)",
        ),
        (
            "FB 1142",
            "10 0E 41 60 00 06 FB 4D 7E 66 00 04 FB 7C FB 69 00 04 FE 6F 00 00 30 03 04 4D BE 5E 00 00 38 04 84 00 00 10 BE 5F 00 10 30 03 04 4D BE 5E 00 30 38 04 84 00 00 50 BE 5F 00 40 30 03 04 4D BE 5E 00 60 38 04 84 00 00 70 BE 5F 00 70 30 03 04 4D BE 5E 00 90 38 04 84 00 01 10 BE 5F 00 A0 FE 0A 00 00 FB 72 04 56 FE 6B 00 00 FB 7C 10 0F 65 00",
            "CALL #inst ( | u := DB1101.m_u, | s := DB1101.m_s, | a := DB1101.m_arr, | i_dt := DB1101.m_dt)",
        ),
        (
            "FB 1140",
            "10 03 41 60 00 04 FB 7C FB 79 04 60 FE 6F 00 00 FB 4C 7E 56 00 00 FE 0A 00 00 FE 0D FE 6B 00 00 7E 57 00 02 FB 4C 7E 56 00 06 FE 0A 00 40 FE 0D FE 6B 00 00 7E 57 00 08 FB 4C 7E 56 00 0C FE 0A 00 60 FE 0D FE 6B 00 00 7E 57 00 0E FB 4C 7E 56 00 12 FE 0A 00 A0 FE 0D FE 6B 00 00 7E 57 00 14 FE 0B 84 00 00 00 FB 72 04 56 FE 6B 00 00 FB 7C 10 04 65 00",
            "CALL FB 1110 , DB 1120 ( | u := #t_u, | s := #t_s, | a := #t_a, | i_dt := #t_dt)",
        ),
        (
            "FB 1044",
            "10 03 41 60 00 04 FB 7C FB 79 03 FC FE 6F 00 00 FB 4C 7E 56 00 18 FE 0A 00 60 FE 0D FE 6B 00 00 7E 57 00 1A FE 0B 84 00 00 00 FB 72 03 F2 FE 6B 00 00 FB 7C 10 04 65 00",
            "CALL FB 1010 , DB 1020 ( | a := #s_a)",
        ),
    ];
    let formal = |name: &str, ty| Declaration {
        name: name.into(),
        section: Section::InOut,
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
    let fb1110 = Interface {
        declarations: vec![
            formal("u", DataType::Struct),
            formal("s", DataType::Struct),
            formal("a", DataType::Array),
            formal("i_dt", DataType::DateAndTime),
        ],
        fb_formals: [
            (0, "u".into()),
            (48, "s".into()),
            (96, "a".into()),
            (144, "i_dt".into()),
        ]
        .into(),
        type_trees: [
            ("u".into(), dbtree("m_u")),
            ("s".into(), dbtree("m_s")),
            ("a".into(), dbtree("m_arr")),
            ("i_dt".into(), dbtree("m_dt")),
        ]
        .into(),
        ..Interface::default()
    };
    let fb1010 = Interface {
        declarations: vec![formal("a", DataType::Array)],
        fb_formals: [(24 * 8, "a".into())].into(),
        type_trees: [("a".into(), dbtree("m_arr"))].into(),
        ..Interface::default()
    };
    let temp = |name: &str, ty, start, size| LocalRange {
        bit: None,
        start,
        end: start + size,
        name: name.into(),
        ty,
        array: None,
    };
    let mut callees = Blocks::from([(BlockKind::Fb, 1110, fb1110)]);
    callees.insert_interface(BlockKind::Fb, 1010, fb1010);
    callees.insert_data_block(1101, DbMembers::Declared(cat_call_io2_db1101().members));
    for (name, bytes, expected) in rows {
        let mut caller = match name {
            "FC 1131" => Interface {
                local_ranges: vec![
                    temp("t_u", DataType::Struct, 0, 8),
                    temp("t_s", DataType::Struct, 8, 4),
                    temp("t_a", DataType::Array, 12, 8),
                    temp("t_dt", DataType::DateAndTime, 20, 8),
                ],
                type_trees: [
                    ("t_u".into(), dbtree("m_u")),
                    ("t_s".into(), dbtree("m_s")),
                    ("t_a".into(), dbtree("m_arr")),
                    ("t_dt".into(), dbtree("m_dt")),
                ]
                .into(),
                ..Interface::default()
            },
            "FB 1142" => Interface {
                fb_static_base: Some(0),
                fb_static_ranges: vec![temp("inst", DataType::PointerStruct, 0, 24)],
                type_names: [("inst".into(), "FB 1110".into())].into(),
                ..Interface::default()
            },
            "FB 1140" => Interface {
                fb_static_base: Some(0),
                fb_static_ranges: vec![
                    temp("t_u", DataType::Struct, 0, 8),
                    temp("t_s", DataType::Struct, 8, 4),
                    temp("t_a", DataType::Array, 12, 8),
                    temp("t_dt", DataType::DateAndTime, 20, 8),
                ],
                type_trees: [
                    ("t_u".into(), dbtree("m_u")),
                    ("t_s".into(), dbtree("m_s")),
                    ("t_a".into(), dbtree("m_arr")),
                    ("t_dt".into(), dbtree("m_dt")),
                ]
                .into(),
                ..Interface::default()
            },
            "FB 1044" => Interface {
                fb_static_base: Some(0),
                fb_static_ranges: vec![
                    temp("s_u", DataType::Struct, 0, 6),
                    temp("s_s", DataType::Struct, 6, 6),
                    temp("s_a", DataType::Array, 12, 8),
                ],
                type_trees: [("s_a".into(), dbtree("m_arr"))].into(),
                ..Interface::default()
            },
            _ => Interface::default(),
        };
        if name.starts_with("FB ") {
            caller.instance_access = Some(crate::InstanceAccess::Ar2Relative);
        }
        let text: Vec<_> = crate::test_support::decode_every_prefix(&hex(bytes), &caller, &callees)
            .iter()
            .map(|i| i.text().replace('\n', " | "))
            .collect();
        assert_eq!(text, [expected], "{name}");
    }
}

/// Oracle cat_call_io2 FC 1132–1136: compiler BLKMOVs stage IN and OUT
/// ANYs in V locals and call SFC 20 inside the FB frame.
#[test]
fn composite_in_and_out_copy_frames_fold_into_one_call() {
    let rows = [
        (
            "FC 1132",
            "10 03 41 60 00 04 FB 7C FB 79 04 61 FE 6F 00 00 10 0B 30 00 10 02 7E 66 00 07 30 03 00 08 7E 66 00 09 30 03 04 4D 7E 66 00 0B 38 04 84 00 00 10 7E 67 00 0D 30 00 10 02 7E 66 00 11 30 03 00 08 7E 66 00 13 30 03 04 61 7E 66 00 15 38 04 84 00 00 00 7E 67 00 17 FB 74 00 14 70 0B 00 08 87 00 00 38 87 00 00 28 87 00 00 88 FE 0B 84 00 00 00 FB 72 04 57 FE 6B 00 00 FB 7C 10 04 65 00",
            "CALL FB 1111 , DB 1121 ( | i_u := DB1101.m_u)",
        ),
        (
            "FC 1133",
            "10 03 41 60 00 20 FB 7C FB 79 04 61 FE 6F 00 1C 10 0B 30 00 10 02 7E 66 00 23 30 03 00 08 7E 66 00 25 30 03 00 00 7E 66 00 27 38 04 87 00 00 00 7E 67 00 29 30 00 10 02 7E 66 00 2D 30 03 00 08 7E 66 00 2F 30 03 04 61 7E 66 00 31 38 04 84 00 00 00 7E 67 00 33 FB 74 00 14 70 0B 00 08 87 00 01 18 87 00 01 08 87 00 01 68 FE 0B 84 00 00 00 FB 72 04 57 FE 6B 00 1C FB 7C 10 04 65 00",
            "CALL FB 1111 , DB 1121 ( | i_u := #t_u)",
        ),
        (
            "FC 1134",
            "10 03 41 60 00 04 FB 7C FB 79 04 62 FE 6F 00 00 FE 0B 84 00 00 00 FB 72 04 58 FE 6B 00 00 10 0B 70 06 7E 66 00 1B 30 00 10 02 7E 66 00 07 30 03 00 04 7E 66 00 09 30 03 04 62 7E 66 00 0B 38 04 84 00 00 00 7E 67 00 0D 30 00 10 02 7E 66 00 11 30 03 00 04 7E 66 00 13 30 03 04 4D 7E 66 00 15 38 04 84 00 00 50 7E 67 00 17 FB 74 00 14 70 0B 00 08 87 00 00 38 87 00 00 28 87 00 00 88 7E 62 00 1B 70 07 FB 7C 10 04 65 00",
            "CALL FB 1112 , DB 1122 ( | o_s := DB1101.m_s)",
        ),
        (
            "FC 1135",
            "10 03 41 60 00 20 FB 7C FB 79 04 62 FE 6F 00 1C FE 0B 84 00 00 00 FB 72 04 58 FE 6B 00 1C 10 0B 70 06 7E 66 00 37 30 00 10 02 7E 66 00 23 30 03 00 04 7E 66 00 25 30 03 04 62 7E 66 00 27 38 04 84 00 00 00 7E 67 00 29 30 00 10 02 7E 66 00 2D 30 03 00 04 7E 66 00 2F 30 03 00 00 7E 66 00 31 38 04 87 00 00 40 7E 67 00 33 FB 74 00 14 70 0B 00 08 87 00 01 18 87 00 01 08 87 00 01 68 7E 62 00 37 70 07 FB 7C 10 04 65 00",
            "CALL FB 1112 , DB 1122 ( | o_s := #t_s)",
        ),
        (
            "FC 1136",
            "10 03 41 60 00 04 FB 7C FB 79 04 63 FE 6F 00 00 10 0B 30 00 10 02 7E 66 00 07 30 03 00 0C 7E 66 00 09 30 03 04 4D 7E 66 00 0B 38 04 84 00 00 B0 7E 67 00 0D 30 00 10 02 7E 66 00 11 30 03 00 0C 7E 66 00 13 30 03 04 63 7E 66 00 15 38 04 84 00 00 00 7E 67 00 17 FB 74 00 14 70 0B 00 08 87 00 00 38 87 00 00 28 87 00 00 88 FE 0B 84 00 00 00 FB 72 04 59 FE 6B 00 00 FB 7C 10 04 65 00",
            "CALL FB 1113 , DB 1123 ( | i_str := DB1101.m_str)",
        ),
    ];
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
    let mut callees = Blocks::from([
        (
            BlockKind::Fb,
            1111,
            Interface {
                declarations: vec![formal("i_u", Section::In, DataType::Struct)],
                fb_formals: [(0, "i_u".into())].into(),
                fb_formal_ranges: vec![LocalRange {
                    bit: None,
                    start: 0,
                    end: 8,
                    name: "i_u".into(),
                    ty: DataType::Struct,
                    array: None,
                }],
                type_trees: [("i_u".into(), dbtree("m_u"))].into(),
                ..Interface::default()
            },
        ),
        (
            BlockKind::Fb,
            1112,
            Interface {
                declarations: vec![formal("o_s", Section::Out, DataType::Struct)],
                fb_formals: [(0, "o_s".into())].into(),
                fb_formal_ranges: vec![LocalRange {
                    bit: None,
                    start: 0,
                    end: 4,
                    name: "o_s".into(),
                    ty: DataType::Struct,
                    array: None,
                }],
                type_trees: [("o_s".into(), dbtree("m_s"))].into(),
                ..Interface::default()
            },
        ),
        (
            BlockKind::Fb,
            1113,
            Interface {
                declarations: vec![formal("i_str", Section::In, DataType::String)],
                fb_formals: [(0, "i_str".into())].into(),
                fb_formal_ranges: vec![LocalRange {
                    bit: None,
                    start: 0,
                    end: 12,
                    name: "i_str".into(),
                    ty: DataType::String,
                    array: None,
                }],
                type_trees: [("i_str".into(), dbtree("m_str"))].into(),
                ..Interface::default()
            },
        ),
    ]);
    callees.insert_data_block(1101, DbMembers::Declared(cat_call_io2_db1101().members));
    let temp = |name: &str, ty, start, size| LocalRange {
        bit: None,
        start,
        end: start + size,
        name: name.into(),
        ty,
        array: None,
    };
    for (name, bytes, expected) in rows {
        let mut caller = match name {
            "FC 1133" => Interface {
                local_ranges: vec![temp("t_u", DataType::Struct, 0, 8)],
                type_trees: [("t_u".into(), dbtree("m_u"))].into(),
                ..Interface::default()
            },
            "FC 1135" => Interface {
                local_ranges: vec![temp("t_s", DataType::Struct, 8, 4)],
                type_trees: [("t_s".into(), dbtree("m_s"))].into(),
                ..Interface::default()
            },
            _ => Interface::default(),
        };
        if name.starts_with("FB ") {
            caller.instance_access = Some(crate::InstanceAccess::Ar2Relative);
        }
        let text: Vec<_> = crate::test_support::decode_every_prefix(&hex(bytes), &caller, &callees)
            .iter()
            .map(|instruction| instruction.text().replace('\n', " | "))
            .collect();
        assert_eq!(text, [expected], "{name}");
    }
}

/// Oracle run cat_call_io1: one frame with an IN copy, composite IN_OUT
/// pointers, an elementary IN_OUT through `OPN DI <actual DB>`, the
/// OUT copy with the status word saved around it, and the elementary
/// IN_OUT copied back. FB 1010 (i_u IN, o_s OUT, u, s, a, n IN_OUT at
/// instance bytes 0, 8, 12, 18, 24, 30) is called by FC 1030 (first
/// network) and FB 1042 (`inst`, a multi-instance at byte 0); FB 1011
/// (i_str IN, o_str OUT, i_dt IN_OUT at 0, 12, 24) by FC 1032. DB 1001
/// has the layout of DB 1101 of cat_call_io2.
#[test]
fn composite_copies_with_inout_pointers_fold_into_one_call() {
    let rows = [
        (
            "FC 1030",
            "10 03 41 60 00 04 FB 7C FB 79 03 FC FE 6F 00 00 10 0B 30 00 10 02 7E 66 00 07 30 03 00 08 7E 66 00 09 30 03 03 E9 7E 66 00 0B 38 04 84 00 00 10 7E 67 00 0D 30 00 10 02 7E 66 00 11 30 03 00 08 7E 66 00 13 30 03 03 FC 7E 66 00 15 38 04 84 00 00 00 7E 67 00 17 FB 74 00 14 70 0B 00 08 87 00 00 38 87 00 00 28 87 00 00 88 30 03 03 E9 7E 56 00 0C 38 04 84 00 00 10 7E 57 00 0E 30 03 03 E9 7E 56 00 12 38 04 84 00 00 50 7E 57 00 14 30 03 03 E9 7E 56 00 18 38 04 84 00 00 70 7E 57 00 1A FB 79 03 E9 7E 52 00 2A FB 79 03 FC 7E 56 00 1E FE 0B 84 00 00 00 FB 72 03 F2 FE 6B 00 00 10 0B 70 06 7E 66 00 1B 30 00 10 02 7E 66 00 07 30 03 00 04 7E 66 00 09 30 03 03 FC 7E 66 00 0B 38 04 84 00 00 40 7E 67 00 0D 30 00 10 02 7E 66 00 11 30 03 00 04 7E 66 00 13 30 03 03 E9 7E 66 00 15 38 04 84 00 00 50 7E 67 00 17 FB 74 00 14 70 0B 00 08 87 00 00 38 87 00 00 28 87 00 00 88 7E 62 00 1B 70 07 7E 52 00 1E FB 79 03 E9 7E 56 00 2A FB 79 03 FC FB 7C 10 04",
            "CALL FB 1010 , DB 1020 ( | i_u := DB1001.m_u, | o_s := DB1001.m_s, | u := DB1001.m_u, | s := DB1001.m_s, | a := DB1001.m_arr, | n := DB1001.DBW 42)",
        ),
        (
            "FC 1032",
            "10 03 41 60 00 04 FB 7C FB 79 03 FE FE 6F 00 00 10 0B 30 00 10 02 7E 66 00 07 30 03 00 0C 7E 66 00 09 30 03 03 E9 7E 66 00 0B 38 04 84 00 00 B0 7E 67 00 0D 30 00 10 02 7E 66 00 11 30 03 00 0C 7E 66 00 13 30 03 03 FE 7E 66 00 15 38 04 84 00 00 00 7E 67 00 17 FB 74 00 14 70 0B 00 08 87 00 00 38 87 00 00 28 87 00 00 88 30 03 03 E9 7E 56 00 18 38 04 84 00 01 10 7E 57 00 1A FE 0B 84 00 00 00 FB 72 03 F3 FE 6B 00 00 10 0B 70 06 7E 66 00 1B 30 00 10 02 7E 66 00 07 30 03 00 0C 7E 66 00 09 30 03 03 FE 7E 66 00 0B 38 04 84 00 00 60 7E 67 00 0D 30 00 10 02 7E 66 00 11 30 03 00 0C 7E 66 00 13 30 03 03 E9 7E 66 00 15 38 04 84 00 00 B0 7E 67 00 17 FB 74 00 14 70 0B 00 08 87 00 00 38 87 00 00 28 87 00 00 88 7E 62 00 1B 70 07 FB 7C 10 04 65 00",
            "CALL FB 1011 , DB 1022 ( | i_str := DB1001.m_str, | o_str := DB1001.m_str, | i_dt := DB1001.m_dt)",
        ),
        (
            "FB 1042",
            "10 0E 41 60 00 06 FB 4D 7E 66 00 04 FB 7C FB 69 00 04 FE 6F 00 00 10 0B 30 00 10 02 7E 66 00 09 30 03 00 08 7E 66 00 0B 30 03 03 E9 7E 66 00 0D 38 04 84 00 00 10 7E 67 00 0F 30 00 10 02 7E 66 00 13 30 03 00 08 7E 66 00 15 FB 4D 7E 66 00 17 FE 0A 00 00 FE 0D FE 6B 00 00 7E 67 00 19 FB 74 00 14 70 0B 00 08 87 00 00 48 87 00 00 38 87 00 00 98 30 03 03 E9 BE 5E 00 60 38 04 84 00 00 10 BE 5F 00 70 30 03 03 E9 BE 5E 00 90 38 04 84 00 00 50 BE 5F 00 A0 30 03 03 E9 BE 5E 00 C0 38 04 84 00 00 70 BE 5F 00 D0 FB 79 03 E9 7E 52 00 2A FB 69 00 04 BE 5E 00 F0 FE 0A 00 00 FB 72 03 F2 FE 6B 00 00 10 0B 70 06 7E 66 00 09 30 00 10 02 7E 66 00 0B 30 03 00 04 7E 66 00 0D FB 4D 7E 66 00 0F FE 0A 00 40 FE 0D FE 6B 00 00 7E 67 00 11 30 00 10 02 7E 66 00 15 30 03 00 04 7E 66 00 17 30 03 03 E9 7E 66 00 19 38 04 84 00 00 50 7E 67 00 1B FB 74 00 14 70 0B 00 08 87 00 00 58 87 00 00 38 87 00 00 A8 7E 62 00 09 70 07 BE 5A 00 F0 FB 79 03 E9 7E 56 00 2A FB 69 00 04 FB 7C 10 0F 65 00",
            "CALL #inst ( | i_u := DB1001.m_u, | o_s := DB1001.m_s, | u := DB1001.m_u, | s := DB1001.m_s, | a := DB1001.m_arr, | n := DB1001.DBW 42)",
        ),
    ];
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
    let fb1010 = Interface {
        declarations: vec![
            formal("i_u", Section::In, DataType::Struct),
            formal("o_s", Section::Out, DataType::Struct),
            formal("u", Section::InOut, DataType::Struct),
            formal("s", Section::InOut, DataType::Struct),
            formal("a", Section::InOut, DataType::Array),
            formal("n", Section::InOut, DataType::Int),
        ],
        type_trees: [
            ("i_u".into(), dbtree("m_u")),
            ("o_s".into(), dbtree("m_s")),
            ("u".into(), dbtree("m_u")),
            ("s".into(), dbtree("m_s")),
            ("a".into(), dbtree("m_arr")),
        ]
        .into(),
        fb_formals: [
            (0, "i_u".into()),
            (64, "o_s".into()),
            (96, "u".into()),
            (144, "s".into()),
            (192, "a".into()),
            (240, "n".into()),
        ]
        .into(),
        fb_formal_ranges: [
            ("i_u", 0, 8, DataType::Struct),
            ("o_s", 8, 12, DataType::Struct),
            ("u", 12, 18, DataType::Struct),
            ("s", 18, 24, DataType::Struct),
            ("a", 24, 30, DataType::Array),
            ("n", 30, 32, DataType::Int),
        ]
        .into_iter()
        .map(|(name, start, end, ty)| LocalRange {
            bit: None,
            start,
            end,
            name: name.into(),
            ty,
            array: None,
        })
        .collect(),
        ..Interface::default()
    };
    let fb1011 = Interface {
        declarations: vec![
            formal("i_str", Section::In, DataType::String),
            formal("o_str", Section::Out, DataType::String),
            formal("i_dt", Section::InOut, DataType::DateAndTime),
        ],
        fb_formals: [
            (0, "i_str".into()),
            (96, "o_str".into()),
            (192, "i_dt".into()),
        ]
        .into(),
        fb_formal_ranges: [
            ("i_str", 0, 12, DataType::String),
            ("o_str", 12, 24, DataType::String),
            ("i_dt", 24, 30, DataType::DateAndTime),
        ]
        .into_iter()
        .map(|(name, start, end, ty)| LocalRange {
            bit: None,
            start,
            end,
            name: name.into(),
            ty,
            array: None,
        })
        .collect(),
        type_trees: [
            ("i_str".into(), dbtree("m_str")),
            ("o_str".into(), dbtree("m_str")),
            ("i_dt".into(), dbtree("m_dt")),
        ]
        .into(),
        ..Interface::default()
    };
    let mut callees = Blocks::from([(BlockKind::Fb, 1010, fb1010)]);
    callees.insert_interface(BlockKind::Fb, 1011, fb1011);
    callees.insert_data_block(1001, DbMembers::Declared(cat_call_io2_db1101().members));
    for (name, bytes, expected) in rows {
        let caller = match name {
            "FB 1042" => Interface {
                instance_access: Some(crate::InstanceAccess::Ar2Relative),
                fb_static_base: Some(0),
                fb_static_ranges: vec![LocalRange {
                    bit: None,
                    start: 0,
                    end: 32,
                    name: "inst".into(),
                    ty: DataType::PointerStruct,
                    array: None,
                }],
                type_names: [("inst".into(), "FB 1010".into())].into(),
                ..Interface::default()
            },
            _ => Interface::default(),
        };
        let text: Vec<_> = crate::test_support::decode_every_prefix(&hex(bytes), &caller, &callees)
            .iter()
            .map(|instruction| instruction.text().replace('\n', " | "))
            .collect();
        assert_eq!(text, [expected], "{name}");
        // The status word restored from another cell than it was saved
        // to is no copy of the frame; nothing is folded.
        let broken = bytes
            .replace("7E 62 00 1B 70 07", "7E 62 00 1D 70 07")
            .replace("7E 62 00 09 70 07", "7E 62 00 0B 70 07");
        let text = crate::test_support::decode_every_prefix(&hex(&broken), &caller, &callees);
        assert!(
            text.iter()
                .all(|instruction| instruction.text() != expected),
            "{name}"
        );
    }
}

/// Split `+AR2` offsets (two in a row before `UC`, and one before each
/// write/read) fold when their sum matches the multi-instance's start;
/// a mismatched sum stays unfolded, and a non-zero `ar2` never matches
/// a DB instance cell.
#[test]
fn split_ar2_multi_instance_frames_fold_and_db_ar2_stays_unfolded() {
    let prelude = "10 0E 41 60 00 58 FB 4D 7E 66 00 56 FB 7C FB 69 00 56 FE 6F 00 52";
    // Far start: +AR2 P#4090.0 then P#14.0 = 4104.0, the multi-instance.
    // Writes and reads move by a full step with the remainder in the
    // operand: 4090.0 + 14.0 = 4104.0 and 4090.0 + DIX [AR2,P#16.0] = 4106.0.
    let writes = "80 01 FE 0A 7F D0 79 DA 00 70 FE 6B 00 52";
    let call = "FE 0A 7F D0 FE 0A 00 70 FB 72 01 90 FE 6B 00 52";
    let reads = "FE 0A 7F D0 79 58 00 80 FE 6B 00 52 98 02";
    let close = "FB 7C 10 0F";
    let formal = |name: &str, section, ty| Declaration {
        name: name.into(),
        section,
        ty,
        shape: None,
    };
    let fb400 = Interface {
        declarations: vec![
            formal("a", Section::In, DataType::Bool),
            formal("c", Section::Out, DataType::Bool),
        ],
        fb_formals: [(0, "a".into()), (16, "c".into())].into(),
        ..Interface::default()
    };
    let callees = Blocks::from([(BlockKind::Fb, 400, fb400)]);
    let caller = Interface {
        instance_access: Some(crate::InstanceAccess::Ar2Relative),
        fb_static_base: Some(0),
        fb_static_ranges: vec![LocalRange {
            bit: None,
            start: 4104,
            end: 4110,
            name: "inst".into(),
            ty: DataType::PointerStruct,
            array: None,
        }],
        type_names: [("inst".into(), "FB 400".into())].into(),
        ..Interface::default()
    };

    let ok = format!("{prelude} {writes} {call} {reads} {close}");
    let folded: Vec<_> = crate::test_support::decode_every_prefix(&hex(&ok), &caller, &callees)
        .iter()
        .map(|i| i.text().replace('\n', " | "))
        .collect();
    assert_eq!(
        folded,
        ["CALL #inst ( | a := M 1.0, | c := M 2.0)"],
        "split +AR2 multi-instance should fold"
    );

    // Mismatched canonical sum (4090.0 + 16.0 = 4106.0 != 4104.0) stays unfolded.
    let bad_sum = format!(
        "{prelude} {writes} FE 0A 7F D0 FE 0A 00 80 FB 72 01 90 FE 6B 00 52 {reads} {close}"
    );
    let unfolded = crate::test_support::decode_every_prefix(&hex(&bad_sum), &caller, &callees);
    assert!(
        unfolded.iter().any(|i| i.text() == "BLD 14"),
        "mismatched +AR2 sum must stay unfolded"
    );
    // A second producer before the first is stored refuses instead of
    // replacing the first and dropping M3.0.
    for writes2 in [
        writes.replace("80 01", "80 03 80 01"),
        writes.replace("80 01", "68 1D 80 01"),
        writes.replace("80 01", "80 01 68 1D"),
    ] {
        let bytes = format!("{prelude} {writes2} {call} {reads} {close}");
        let text: Vec<_> =
            crate::test_support::decode_every_prefix(&hex(&bytes), &caller, &callees)
                .iter()
                .map(|i| i.text())
                .collect();
        assert!(text.iter().any(|line| line == "BLD 14"), "{text:?}");
    }

    // Non-zero ar2 must not match a DB instance cell.
    let db_frame = Frame {
        instance: Instance::Db(1),
        reopen: Operand::Cell {
            area: Area::L,
            width: Width::Word,
            offset: 0,
        },
        di: Di::Instance,
        caller: &caller,
        saved_ar2: 0,
        saved_rlo: None,
        pointer_temps: Vec::new(),
        transfer_scratch: Vec::new(),
    };
    let di_bit = Operand::Bit {
        area: Area::Di,
        byte: 0,
        bit: 0,
    };
    assert!(db_frame.instance_cell(&di_bit, 0).is_some());
    assert!(db_frame.instance_cell(&di_bit, 8).is_none());
}

/// A BOOL member of the caller's own IN_OUT composite formal copied into
/// the callee's instance inside a multi-instance frame: `L DBW [AR2,off];
/// T LW t; OPN DI [LW t]; L DBD [AR2,off+2]; LAR1; CDB; A [AR1,m]; CDB;
/// OPN DI [LW saved]; = formal`, with the member resolved by its declared
/// path.
#[test]
fn in_out_member_input_folds_only_with_every_guard() {
    let prelude = "10 0E 41 60 00 3C FB 4D 7E 66 00 3A FB 7C FB 69 00 3A FE 6F 00 36";
    let entry = "FE 0A 01 40";
    let call = "FB 72 01 90";
    let leave = "FE 6B 00 36";
    let close = "FB 7C 10 0F";
    let transfer = "BE 4A 00 00 7E 66 00 3D FB 69 00 3D BE 4B 00 10 FE 04 FB 7C \
                    FB 10 00 01 FB 7C FB 69 00 3A 79 DA 01 40";
    let fb400 = callee(Section::In, DataType::Bool);
    // FB formal IO1: STRUCT of BOOL at 0.0, BOOL at 0.1, INT at 2, BOOL at 4.0.
    let mut caller = Interface::from_ssbpart(&hex(
        "01 00 00 0D 00 00 00 11 03 04 01 03 01 03 05 03 01 03 05 03",
    ));
    caller.instance_access = Some(crate::InstanceAccess::Ar2Relative);
    caller.fb_static_base = Some(0);
    caller.fb_static_ranges = vec![LocalRange {
        bit: None,
        start: 40,
        end: 46,
        name: "inst".into(),
        ty: DataType::PointerStruct,
        array: None,
    }];
    caller.type_names.insert("inst".into(), "FB 400".into());
    let ok = format!("{prelude} {transfer} {entry} {call} {leave} {close}");
    let text = far_text(&ok, &caller, fb400.clone());
    assert_eq!(text, ["CALL #inst ( | x := #IO0.IO2)"], "{text:?}");

    // Every guard refuses: no IN_OUT composite at off, DBD not at off+2,
    // two temps, saved-cell overlap, later read before a new store, two
    // AR1 accesses, wrong reopen, an AR2 shift, non-BOOL width, an
    // undeclared member, and far addresses.
    let mutations = [
        ok.replace("BE 4A 00 00", "BE 5A 00 06"),
        ok.replace("BE 4B 00 10", "BE 5B 00 18"),
        ok.replace("7E 66 00 3D FB 69 00 3D", "7E 66 00 3D FB 69 00 3F"),
        ok.replace("7E 66 00 3D FB 69 00 3D", "7E 66 00 3C FB 69 00 3C"),
        ok.replace("FB 69 00 3A 79 DA", "FB 69 00 38 79 DA"),
        ok.replace(
            "FB 69 00 3A 79 DA 01 40",
            "FB 69 00 3A 79 DA 01 40 7E 56 00 3D",
        ),
        ok.replace(
            "FB 69 00 3A 79 DA 01 40",
            "FB 69 00 3A 79 DA 01 40 FB 69 00 3D",
        ),
        ok.replace(
            "FB 7C FB 10 00 01 FB 7C",
            "FB 7C FB 10 00 01 FB 10 00 00 FB 7C",
        ),
        ok.replace("FB 7C FB 69 00 3A 79 DA", "FB 69 00 3A 79 DA"),
        ok.replace("FE 6F 00 36", "FE 6F 00 3A"),
        format!("{prelude} {entry} {transfer} {call} {leave} {close}"),
        ok.replace("FB 10 00 01", "FB 10 00 30"),
        ok.replace("79 DA 01 40", "79 DA 01 41"),
        ok.replace("BE 4A 00 00", "BE 4A 7F D8"),
        ok.replace("FB 10 00 01", "FB 10 7F D1"),
        ok.replace("FB 10 00 01", "FB 02 00 10"),
    ];
    for (index, bad) in mutations.iter().enumerate() {
        let text = far_text(bad, &caller, fb400.clone());
        assert!(is_unfolded(&text), "{index}: {bad}: {text:?}");
    }
}

/// The transfer scratch word may be read again only after a new store
/// covers it.
#[test]
fn transfer_scratch_word_is_dead_after_a_new_store() {
    let caller = Interface::default();
    let make_frame = |scratch| Frame {
        instance: Instance::Multi,
        reopen: Operand::Const(Constant::Bool(false)),
        di: Di::Instance,
        caller: &caller,
        saved_ar2: 0,
        saved_rlo: None,
        pointer_temps: Vec::new(),
        transfer_scratch: scratch,
    };
    let op = |mnemonic, operand| Instr {
        offset: 0,
        bytes: Vec::new(),
        label: None,
        kind: InstrKind::Op {
            mnemonic,
            operand: Some(operand),
        },
    };
    let read = op(
        mn!("L"),
        Operand::Local {
            width: Width::Word,
            offset: 61,
        },
    );
    let write = op(
        mn!("T"),
        Operand::Local {
            width: Width::Word,
            offset: 61,
        },
    );
    let frame = make_frame(vec![(61, 63, 0)]);
    assert!(
        frame
            .transfer_scratch_unread(std::slice::from_ref(&read))
            .is_none()
    );
    assert!(
        frame
            .transfer_scratch_unread(&[write.clone(), read])
            .is_some()
    );
    let frame = make_frame(vec![(61, 63, 0)]);
    assert!(frame.transfer_scratch_unread(&[write]).is_some());
}

fn far_caller(start: u16, end: u16) -> Interface {
    Interface {
        instance_access: Some(crate::InstanceAccess::Ar2Relative),
        fb_static_base: Some(0),
        fb_static_ranges: vec![LocalRange {
            bit: None,
            start,
            end,
            name: "inst".into(),
            ty: DataType::PointerStruct,
            array: None,
        }],
        type_names: [("inst".into(), "FB 400".into())].into(),
        ..Interface::default()
    }
}

fn far_text(bytes: &str, caller: &Interface, callee: Interface) -> Vec<String> {
    let callees = Blocks::from([(BlockKind::Fb, 400, callee)]);
    crate::test_support::decode_every_prefix(&hex(bytes), caller, &callees)
        .iter()
        .map(|i| i.text().replace('\n', " | "))
        .collect()
}

fn is_unfolded(text: &[String]) -> bool {
    text.iter().any(|line| line == "BLD 14")
}

/// Far pointer staging: three pointer formals, distinct temp DWORDs,
/// DIW and DID offsets two apart, base restoration around each source
/// and destination run.
#[test]
fn far_pointer_staging_folds_only_when_complete() {
    let prelude = "10 0E 41 60 00 3C FB 4D 7E 66 00 3A FB 7C FB 69 00 3A FE 6F 00 36";
    let entry = "FE 0A 7F D0 FE 0A 00 70";
    let call = "FB 72 01 90";
    let leave = "FE 6B 00 36";
    let close = "FB 7C 10 0F";
    let pointer = |tmp: u16, rem_db: u16, rem_ptr: u16, src: u16| {
        format!(
            "FB 4C FE 0A 7F D0 FE 6F 00 {tmp:02X} BE 5E 00 {:02X} \
                 FE 6B 00 36 FE 0A {:02X} {:02X} FE 0D FE 6B 00 {tmp:02X} \
                 BE 5F 00 {:02X} FE 6B 00 36",
            rem_db * 8,
            src * 8 / 256,
            src * 8 % 256,
            rem_ptr * 8,
        )
    };
    let p1 = pointer(61, 16, 18, 100);
    let p2 = pointer(65, 22, 24, 200);
    let p3 = pointer(69, 28, 30, 300);
    let callee = instance(&[
        ("p1", Section::In, DataType::Pointer, 16),
        ("p2", Section::In, DataType::Pointer, 64),
        ("p3", Section::In, DataType::Pointer, 112),
    ]);
    let mut caller = far_caller(4104, 4120);
    for (byte, name) in [(100, "src1"), (200, "src2"), (300, "src3")] {
        caller.members.push(crate::interface::MemberSlot {
            space: crate::interface::MemberSpace::Instance,
            root: name.into(),
            byte,
            bit: None,
            ty: DataType::Int,
            size: 2,
            depth: 1,
            array: None,
            placeholder: String::new(),
            path: name.into(),
            named: true,
            of_instance: None,
            recorded: false,
            tree: None,
        });
    }
    let ok = format!("{prelude} {p1} {p2} {p3} {entry} {call} {leave} {close}");
    let text = far_text(&ok, &caller, callee.clone());
    assert_eq!(
        text,
        ["CALL #inst ( | p1 := #src1, | p2 := #src2, | p3 := #src3)"],
        "{text:?}"
    );

    // A reload of another temp cell, a non-+2 DID, a missing base
    // restore, an overlapping temp, duplicate temps and malformed runs
    // all leave the frame unfolded.
    let mutations = [
        ok.replace("FE 6B 00 3D", "FE 6B 00 41"),
        ok.replace("BE 5F 00 90", "BE 5F 00 98"),
        ok.replace("FE 6B 00 36 FE 0A 03 20", "FE 0A 03 20"),
        ok.replace("00 3D BE 5E", "00 3A BE 5E")
            .replace("FE 6B 00 3D", "FE 6B 00 3A"),
        format!(
            "{prelude} {p1} {} {entry} {call} {leave} {close}",
            p2.replace("00 41", "00 3D")
                .replace("FE 6B 00 41", "FE 6B 00 3D")
        ),
        format!(
            "{prelude} {} {entry} {call} {leave} {close}",
            p1.replace("FE 0A 7F D0", "FE 0A 03 20 FE 0A 03 20")
        ),
        format!(
            "{prelude} {} {entry} {call} {leave} {close}",
            p1.replace("FE 0A 03 20", "FE 0A 03 21")
        ),
        format!("{prelude} {p1} {p2} {p3} {entry} {call} {leave} 10 0F FB 7C"),
        ok.replace("FE 6B 00 36 FE 0A 7F D0", "FE 0A 7F D0"),
        ok.replace("FE 6F 00 36", "FE 6F 00 38"),
        format!(
            "10 0E 41 60 00 3C FB 4D 7E 66 00 3A FB 69 00 3A FE 6F 00 36 \
                 {p1} {p2} {p3} {entry} {call} {leave} {close}"
        ),
        format!(
            "{prelude} {} {p2} {p3} {entry} {call} {leave} {close}",
            p1.replacen("FB 4C ", "", 1)
        ),
        // Formal writes out of declaration order (pointer formals are not
        // reordered by their instance addresses).
        format!("{prelude} {p2} {p1} {p3} {entry} {call} {leave} {close}"),
    ];
    for bad in mutations {
        let text = far_text(&bad, &caller, callee.clone());
        assert!(is_unfolded(&text), "{text:?}");
    }

    // A different saved DB cell, a missing entry sum or wrong epilogue
    // also stay unfolded.
    let mis_saved = format!("{prelude} {p1} {p2} {p3} {entry} {call} {leave} {close}")
        .replace("7E 66 00 3A", "7E 66 00 3C");
    assert!(is_unfolded(&far_text(&mis_saved, &caller, callee.clone())));
}

/// Far copy-back outputs after `UC`: every read run restores the base
/// before its caller store, and the leave/epliogue restore and switch
/// back before `BLD 15`.
#[test]
fn far_copy_back_outputs_need_their_base_restores() {
    let prelude = "10 0E 41 60 00 3C FB 4D 7E 66 00 3A FB 7C FB 69 00 3A FE 6F 00 36";
    let entry = "FE 0A 7F D0 FE 0A 00 70";
    let call = "FB 72 01 90";
    let leave = "FE 6B 00 36";
    let close = "FB 7C 10 0F";
    let out1 = "FE 0A 7F D0 79 58 00 80 FE 6B 00 36 98 02";
    let out2 = "FE 0A 7F D0 79 58 00 90 FE 6B 00 36 98 04";
    let callee = instance(&[
        ("c", Section::Out, DataType::Bool, 16),
        ("d", Section::Out, DataType::Bool, 32),
    ]);
    let caller = far_caller(4104, 4112);
    let ok = format!("{prelude} {entry} {call} {leave} {out1} {out2} {close}");
    let text = far_text(&ok, &caller, callee.clone());
    assert_eq!(
        text,
        ["CALL #inst ( | c := M 2.0, | d := M 4.0)"],
        "{text:?}"
    );
    let mut bad = vec![
        ok.replace("FE 6B 00 36 98 02", "98 02"),
        ok.replace("FE 6B 00 36 FE 0A", "FE 0A"),
        ok.replace("FE 6B 00 36 98 04", "FE 6B 00 3A 98 04"),
        ok.replace("FB 7C 10 0F", "10 0F FB 7C"),
        ok.replace(leave, "FE 6B 00 3A"),
        // Copy-back outputs out of declaration order.
        format!("{prelude} {entry} {call} {leave} {out2} {out1} {close}"),
        // A redundant restore without a run, and a far run followed
        // directly by its restore.
        ok.replace("FE 6B 00 36 98 02", "FE 6B 00 36 FE 6B 00 36 98 02"),
        ok.replace("79 58 00 80", "FE 6B 00 36 79 58 00 80"),
        // A near scalar source above 4090.0 without a run.
        ok.replace("FE 0A 7F D0 79 58 00 80", "79 58 80 50"),
    ];
    // A copy-back store into the saved AR2, saved DI word, saved RLO bit
    // or (in the pointer test below) a pointer temporary refuses, also
    // when a later copy-back is ordinary.
    for target in ["41 60 00 36", "41 60 00 3A", "41 60 00 3C"] {
        bad.push(ok.replace("FE 6B 00 36 98 02", &format!("FE 6B 00 36 {target}")));
    }
    for bytes in bad {
        assert_ne!(bytes, ok);
        let text = far_text(&bytes, &caller, callee.clone());
        assert!(is_unfolded(&text), "{bytes}: {text:?}");
    }
}

/// A copy-back into a far destination adds the destination run to the
/// store too: a near or far formal source, bit, word and dword destinations,
/// and no shorter store at the remainder alone.
#[test]
fn far_destination_copy_backs_add_their_run() {
    let prelude = "10 0E 41 60 00 3C FB 4D 7E 66 00 3A FB 7C FB 69 00 3A FE 6F 00 36";
    let entry = "FE 0A 7F D0 FE 0A 00 70";
    let call = "FB 72 01 90";
    let leave = "FE 6B 00 36";
    let close = "FB 7C 10 0F";
    let run = "FE 0A 7F D0";
    let caller = |name: &str, ty, end| {
        let mut caller = far_caller(4104, 4112);
        caller.fb_static_ranges.push(LocalRange {
            bit: None,
            start: 4100,
            end,
            name: name.into(),
            ty,
            array: None,
        });
        caller.fb_static_ranges.push(LocalRange {
            bit: None,
            start: 10,
            end: end - 4100 + 10,
            name: "low".into(),
            ty,
            array: None,
        });
        caller
    };
    let rows = [
        (
            "79 58 00 80",
            "79 CA 00 50",
            DataType::Bool,
            4101,
            "out_b",
            "FE 0A 7F D0 79 58 00 80 FE 6B 00 36",
        ),
        (
            "BE 5A 00 80",
            "BE 4E 00 50",
            DataType::Word,
            4102,
            "out_w",
            "",
        ),
        (
            "BE 5B 00 80",
            "BE 4F 00 50",
            DataType::DWord,
            4104,
            "out_d",
            "",
        ),
    ];
    for (source, target, ty, end, name, lead) in rows {
        let lead = if lead.is_empty() {
            format!("{run} {source} FE 6B 00 36")
        } else {
            lead.to_owned()
        };
        let reads = format!("{lead} {run} {target} FE 6B 00 36");
        let expected = format!("#{name}");
        let callee = instance(&[("o", Section::Out, ty, 16)]);
        let bytes = format!("{prelude} {entry} {call} {leave} {reads} {close}");
        let text = far_text(&bytes, &caller(name, ty, end), callee.clone());
        assert_eq!(
            text,
            [format!("CALL #inst ( | o := {expected})")],
            "{ty:?} {reads} {text:?}"
        );
        // No restore after the far destination store leaves the frame.
        let missing_restore = bytes.replace(&format!("{target} FE 6B 00 36"), target);
        let bad = far_text(&missing_restore, &caller(name, ty, end), callee);
        assert!(is_unfolded(&bad), "{bad:?}");
    }

    // A near formal source (inside the callee's first 4090.0) copied
    // back through a far destination run.
    let near_prelude = "10 0E 41 60 00 58 FB 4D 7E 66 00 56 FB 7C FB 69 00 56 FE 6F 00 52";
    let near_entry = "FE 0A 01 B0";
    let near_call = "FB 72 01 90";
    let near_leave = "FE 6B 00 52";
    let mut near_caller = far_caller(54, 62);
    near_caller.fb_static_ranges.push(LocalRange {
        bit: None,
        start: 4100,
        end: 4101,
        name: "out_b".into(),
        ty: DataType::Bool,
        array: None,
    });
    let near_reads = "79 58 01 C0 FE 0A 7F D0 79 CA 00 50 FE 6B 00 52";
    let near_bytes =
        format!("{near_prelude} {near_entry} {near_call} {near_leave} {near_reads} {close}");
    let near_callee = instance(&[("o", Section::Out, DataType::Bool, 16)]);
    assert_eq!(
        far_text(&near_bytes, &near_caller, near_callee),
        ["CALL #inst ( | o := #out_b)"]
    );
}

/// A pointer to a TEMP actual at a far destination (Q23 §2C) stores its
/// DB number and area pointer under one shift; the named check refuses it.
#[test]
fn far_temp_pointer_refuses_by_named_check() {
    let prelude = "10 0E 41 60 00 3C FB 4D 7E 66 00 3A FB 7C FB 69 00 3A FE 6F 00 36";
    let entry = "FE 0A 7F D0 FE 0A 00 70";
    let call = "FB 72 01 90";
    let leave = "FE 6B 00 36";
    let close = "FB 7C 10 0F";
    let writes = "30 07 00 00 FE 0A 7F D0 BE 5E 00 80                   38 04 87 00 00 10 BE 5F 00 90 FE 6B 00 36";
    let callee = instance(&[("p", Section::In, DataType::Pointer, 16)]);
    let caller = far_caller(4104, 4112);
    let bytes = format!("{prelude} {writes} {entry} {call} {leave} {close}");
    let text = far_text(&bytes, &caller, callee);
    assert!(is_unfolded(&text), "{text:?}");
}

/// A near pointer whose DID address passes 4090.0 still folds: DIW at
/// 4089.0 and DID at 4091.0 under no run, with a far source pointer.
#[test]
fn near_pointer_did_past_4090_folds() {
    let prelude = "10 0E 41 60 00 3C FB 4D 7E 66 00 3A FB 7C FB 69 00 3A FE 6F 00 36";
    let entry = "FE 0A 7F 80";
    let call = "FB 72 01 90";
    let leave = "FE 6B 00 36";
    let close = "FB 7C 10 0F";
    let writes = "FB 4C BE 5E 7F C8 FE 0A 03 20 FE 0D FE 6B 00 36 BE 5F 7F D8";
    let callee = instance(&[("p", Section::In, DataType::Pointer, 72)]);
    let mut caller = far_caller(4080, 4096);
    caller.members.push(crate::interface::MemberSlot {
        space: crate::interface::MemberSpace::Instance,
        root: "src1".into(),
        byte: 100,
        bit: None,
        ty: DataType::Int,
        size: 2,
        depth: 1,
        array: None,
        placeholder: String::new(),
        path: "src1".into(),
        named: true,
        of_instance: None,
        recorded: false,
        tree: None,
    });
    let bytes = format!("{prelude} {writes} {entry} {call} {leave} {close}");
    let text = far_text(&bytes, &caller, callee);
    assert_eq!(text, ["CALL #inst ( | p := #src1)"], "{text:?}");
}

/// A store into a far pointer temporary after its pointer write, and a
/// store into a saved cell between two copy-backs, both refuse.
#[test]
fn far_pointer_temp_stores_refuse() {
    let prelude = "10 0E 41 60 00 3C FB 4D 7E 66 00 3A FB 7C FB 69 00 3A FE 6F 00 36";
    let entry = "FE 0A 7F D0 FE 0A 00 70";
    let call = "FB 72 01 90";
    let leave = "FE 6B 00 36";
    let close = "FB 7C 10 0F";
    let p1 = "FB 4C FE 0A 7F D0 FE 6F 00 3D BE 5E 00 80               FE 6B 00 36 FE 0A 03 20 FE 0D FE 6B 00 3D               BE 5F 00 90 FE 6B 00 36";
    let callee = instance(&[
        ("p1", Section::In, DataType::Pointer, 16),
        ("c", Section::Out, DataType::Bool, 80),
    ]);
    let mut caller = far_caller(4104, 4116);
    caller.members.push(crate::interface::MemberSlot {
        space: crate::interface::MemberSpace::Instance,
        root: "src1".into(),
        byte: 100,
        bit: None,
        ty: DataType::Int,
        size: 2,
        depth: 1,
        array: None,
        placeholder: String::new(),
        path: "src1".into(),
        named: true,
        of_instance: None,
        recorded: false,
        tree: None,
    });
    let out = "FE 0A 7F D0 79 58 00 C0 FE 6B 00 36";
    let ok = format!("{prelude} {p1} {entry} {call} {leave} {out} 98 02 {close}");
    let text = far_text(&ok, &caller, callee.clone());
    assert_eq!(
        text,
        ["CALL #inst ( | p1 := #src1, | c := M 2.0)"],
        "{text:?}"
    );
    // A copy-back store onto the far pointer's temporary at local 61.
    let bad = format!("{prelude} {p1} {entry} {call} {leave} {out} 41 60 00 3D {close}");
    assert!(is_unfolded(&far_text(&bad, &caller, callee.clone())));
    // The same local store outside the scratch cells folds.
    let outside = format!("{prelude} {p1} {entry} {call} {leave} {out} 41 60 00 64 {close}");
    assert_eq!(
        far_text(&outside, &caller, callee.clone()),
        ["CALL #inst ( | p1 := #src1, | c := L 100.0)"]
    );
    // A saved-cell store between two copy-backs: first output writes the
    // saved AR2 cell, second stays ordinary.
    let out_d = "FE 0A 7F D0 BE 5B 00 C0 FE 6B 00 36";
    let out2 = "FE 0A 7F D0 79 58 00 70 FE 6B 00 36";
    let callee = instance(&[
        ("p1", Section::In, DataType::Pointer, 16),
        ("c", Section::Out, DataType::DWord, 80),
        ("d", Section::Out, DataType::Bool, 112),
    ]);
    let bad =
        format!("{prelude} {p1} {entry} {call} {leave} {out_d} 7E 67 00 36 {out2} 98 04 {close}");
    assert!(is_unfolded(&far_text(&bad, &caller, callee)));
}

/// Local copy-back stores (T LW, T LD, = L x.y) into saved prelude
/// cells refuse while the same store outside them folds; the prelude's
/// own saved cells must also be pairwise disjoint.
#[test]
fn local_copy_back_stores_only_refuse_live_saved_cells() {
    let prelude = "10 0E 41 60 00 3C FB 4D 7E 66 00 3A FB 7C FB 69 00 3A FE 6F 00 36";
    let entry = "FE 0A 7F D0 FE 0A 00 70";
    let call = "FB 72 01 90";
    let leave = "FE 6B 00 36";
    let close = "FB 7C 10 0F";
    let run = "FE 0A 7F D0";
    let caller = far_caller(4104, 4112);
    let check = |ty, load: &str, store: &str, expected: Option<&str>| {
        let callee = instance(&[("o", Section::Out, ty, 16)]);
        let reads = format!("{run} {load} FE 6B 00 36 {store}");
        let bytes = format!("{prelude} {entry} {call} {leave} {reads} {close}");
        let text = far_text(&bytes, &caller, callee);
        match expected {
            Some(actual) => assert_eq!(
                text,
                [format!("CALL #inst ( | o := {actual})")],
                "{reads}: {text:?}"
            ),
            None => assert!(is_unfolded(&text), "{reads}: {text:?}"),
        }
    };
    for (ty, load, saved, outside, actual) in [
        (
            DataType::DWord,
            "BE 5B 00 80",
            "7E 67 00 36",
            "7E 67 00 64",
            "LD 100",
        ),
        (
            DataType::Word,
            "BE 5A 00 80",
            "7E 66 00 3A",
            "7E 66 00 64",
            "LW 100",
        ),
        (
            DataType::Bool,
            "79 58 00 80",
            "41 60 00 3C",
            "41 60 00 64",
            "L 100.0",
        ),
    ] {
        check(ty, load, saved, None);
        check(ty, load, outside, Some(actual));
    }

    // saved_di (at 58) inside ar2_base (54..58) refuses prelude parsing.
    let callee = instance(&[("o", Section::Out, DataType::Bool, 16)]);
    for overlapping in [
        format!("{prelude} {entry} {call} {leave} {close}")
            .replace("7E 66 00 3A", "7E 66 00 36")
            .replace("FB 69 00 3A", "FB 69 00 36"),
        // The saved RLO bit byte inside ar2_base.
        format!("{prelude} {entry} {call} {leave} {close}").replace("41 60 00 3C", "41 60 00 36"),
    ] {
        assert!(is_unfolded(&far_text(
            &overlapping,
            &caller,
            callee.clone()
        )));
    }
}

/// Every non-store producer (A, SET, L, TAR2) refuses a second producer
/// before its value is consumed, and copy-back pairs A with = and L with
/// T at the same width.
#[test]
fn write_producers_and_copy_back_pairs_refuse() {
    let prelude = "10 03 41 60 00 56 FB 7C FB 79 00 C8 FE 6F 00 52";
    let call = "FE 0B 84 00 00 00 75 C8 FE 6B 00 52";
    let close = "FB 7C 10 04";
    let refuses = |section, ty, writes: &str| {
        let bytes = format!("{prelude} {writes} {call} {close}");
        let text = folded(&bytes, &Interface::default(), callee(section, ty));
        assert_eq!(
            text.first().map(String::as_str),
            Some("BLD 3"),
            "{writes}: {text:?}"
        );
    };
    refuses(
        Section::In,
        DataType::Word,
        "30 03 12 34 30 03 56 78 7E 56 00 00",
    );
    for writes in [
        "80 03 80 01 41 50 00 00",
        "68 1D 80 01 41 50 00 00",
        "80 01 68 1D 41 50 00 00",
    ] {
        refuses(Section::In, DataType::Bool, writes);
    }
    refuses(
        Section::In,
        DataType::DWord,
        "30 03 00 05 FE 0A 7F D0 FE 0D FE 6B 00 36 7E 57 00 00",
    );
    // Pair A with =, same width.
    let ok = format!("{prelude} 80 01 41 50 00 00 {call} {close}");
    let text = folded(
        &ok,
        &Interface::default(),
        callee(Section::In, DataType::Bool),
    );
    assert_eq!(text, ["CALL FB 200 , DB 200 ( | x := M 1.0)"]);

    let far_prelude = "10 0E 41 60 00 3C FB 4D 7E 66 00 3A FB 7C FB 69 00 3A FE 6F 00 36";
    let entry = "FE 0A 7F D0 FE 0A 00 70";
    let far_call = "FB 72 01 90";
    let far_leave = "FE 6B 00 36";
    let far_close = "FB 7C 10 0F";
    let caller = far_caller(4104, 4112);
    let pair_refuses = |ty, source: &str, target: &str| {
        let callee = instance(&[("o", Section::Out, ty, 16)]);
        let reads = format!("FE 0A 7F D0 {source} FE 6B 00 36 {target}");
        let bytes = format!("{far_prelude} {entry} {far_call} {far_leave} {reads} {far_close}");
        let text = far_text(&bytes, &caller, callee);
        assert!(is_unfolded(&text), "{reads}: {text:?}");
    };
    // A copy-back only pairs A with = and L with T, of the same width.
    pair_refuses(DataType::DWord, "BE 5B 00 80", "41 60 00 64");
    pair_refuses(DataType::Word, "BE 5A 00 80", "7E 67 00 64");
    pair_refuses(DataType::DWord, "BE 5B 00 80", "7E 66 00 64");
    pair_refuses(DataType::Bool, "79 58 00 80", "7E 67 00 64");
    let callee = instance(&[("o", Section::Out, DataType::Word, 16)]);
    let reads = "FE 0A 7F D0 BE 5A 00 80 FE 6B 00 36 7E 66 00 64";
    let bytes = format!("{far_prelude} {entry} {far_call} {far_leave} {reads} {far_close}");
    assert_eq!(
        far_text(&bytes, &caller, callee),
        ["CALL #inst ( | o := LW 100)"]
    );
}
