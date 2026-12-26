use super::*;
use crate::interface::{DataType, Declaration, LocalRange, Section};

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

fn caller_with_formals(rows: &[(&str, Section, DataType, u16)]) -> Interface {
    Interface {
        instance_access: Some(crate::InstanceAccess::Ar2Relative),
        declarations: rows
            .iter()
            .map(|&(name, section, ty, _)| Declaration {
                name: name.into(),
                section,
                ty,
                shape: None,
            })
            .collect(),
        fb_formals: rows
            .iter()
            .map(|&(name, _, _, byte)| (byte * 8, name.into()))
            .collect(),
        fb_formal_ranges: rows
            .iter()
            .map(|&(name, _, ty, byte)| LocalRange {
                bit: None,
                start: byte,
                end: byte + if ty == DataType::BlockDb { 2 } else { 6 },
                name: name.into(),
                ty,
                array: None,
            })
            .collect(),
        ..Interface::default()
    }
}

fn formal_blocks() -> Blocks {
    Blocks::from([
        (BlockKind::Fb, 200, callee(Section::In, DataType::Int)),
        (BlockKind::Sfb, 53, callee(Section::In, DataType::Int)),
    ])
}

fn text_with(bytes: &str, caller: &Interface, blocks: &Blocks) -> Vec<String> {
    crate::test_support::decode_every_prefix(&hex(bytes), caller, blocks)
        .iter()
        .map(|i| i.text().replace('\n', " | "))
        .collect()
}

const FORMAL_SFB_PRELUDE: &str = "10 09 41 60 00 46 FB 7C BE 4A 00 40 7E 66 00 47 \
FB 69 00 47 FE 6F 00 42";
const FORMAL_WRITE: &str = "30 03 00 05 7E 56 00 00";
const FORMAL_FB_CALL: &str = "FE 0B 84 00 00 00 75 C8";
const FORMAL_SFB_CALL: &str = "FE 0B 84 00 00 00 FB 76 00 35";
const FORMAL_LEAVE: &str = "FE 6B 00 42";
const FORMAL_FB_CLOSE: &str = "FB 7C 10 04";
const FORMAL_SFB_CLOSE: &str = "FB 7C 10 0A";

/// A caller FB in AR2 mode opens SFB 53's instance through a declared
/// `BLOCK_DB` formal: `L DBW [AR2,P#8.0]`, `T LW s`, `OPN DI [LW s]`.
#[test]
fn formal_db_call_folds_for_fb_and_sfb() {
    let blocks = formal_blocks();
    let caller = caller_with_formals(&[("dbp", Section::In, DataType::BlockDb, 8)]);
    let sfb = format!(
        "{FORMAL_SFB_PRELUDE} {FORMAL_WRITE} {FORMAL_SFB_CALL} {FORMAL_LEAVE} {FORMAL_SFB_CLOSE}"
    );
    assert_eq!(
        text_with(&sfb, &caller, &blocks),
        ["CALL SFB 53 , #dbp ( | x := 5)"]
    );
    let fb = format!(
        "{} {FORMAL_WRITE} {FORMAL_FB_CALL} {FORMAL_LEAVE} {FORMAL_FB_CLOSE}",
        FORMAL_SFB_PRELUDE.replacen("10 09", "10 03", 1)
    );
    assert_eq!(
        text_with(&fb, &caller, &blocks),
        ["CALL FB 200 , #dbp ( | x := 5)"]
    );
}

/// A far `BLOCK_DB` formal is loaded after one full `+AR2 P#4090.0` step,
/// bracketed by `TAR2 LD save` / `LAR2 LD save`.
#[test]
fn formal_db_far_offset_folds_only_with_the_matching_step_and_restore() {
    let blocks = formal_blocks();
    let caller = caller_with_formals(&[("far", Section::In, DataType::BlockDb, 4100)]);
    let far_open = "FB 7C FE 6F 00 42 FE 0A 7F D0 BE 4A 00 50 FE 6B 00 42 \
    7E 66 00 47 FB 69 00 47 FE 6F 00 42";
    let frame = |open: &str| {
        format!(
            "10 03 41 60 00 46 {open} {FORMAL_WRITE} {FORMAL_FB_CALL} {FORMAL_LEAVE} {FORMAL_FB_CLOSE}"
        )
    };
    let text = text_with(&frame(far_open), &caller, &blocks);
    assert_eq!(text, ["CALL FB 200 , #far ( | x := 5)"]);
    let wrong_restore = far_open.replace("FE 6B 00 42", "FE 6B 00 40");
    let text = text_with(&frame(&wrong_restore), &caller, &blocks);
    assert!(
        !text.iter().any(|line| line.starts_with("CALL")),
        "{text:?}"
    );
    let no_restore = far_open.replace("FE 6B 00 42 ", "");
    let text = text_with(&frame(&no_restore), &caller, &blocks);
    assert!(
        !text.iter().any(|line| line.starts_with("CALL")),
        "{text:?}"
    );
    let wrong_rem = far_open.replace("BE 4A 00 50", "BE 4A 00 48");
    let text = text_with(&frame(&wrong_rem), &caller, &blocks);
    assert!(
        !text.iter().any(|line| line.starts_with("CALL")),
        "{text:?}"
    );
}

/// Every shape Q25 §5 says the formal-DB reader must refuse leaves the
/// frame unfolded.
#[test]
fn formal_db_frame_refusals() {
    let blocks = formal_blocks();
    let caller = caller_with_formals(&[("dbp", Section::In, DataType::BlockDb, 8)]);
    let base = format!(
        "{FORMAL_SFB_PRELUDE} {FORMAL_WRITE} {FORMAL_SFB_CALL} {FORMAL_LEAVE} {FORMAL_SFB_CLOSE}"
    );
    assert_eq!(
        text_with(&base, &caller, &blocks),
        ["CALL SFB 53 , #dbp ( | x := 5)"]
    );
    let refused = |bytes: &str, caller: &Interface| {
        let text = text_with(bytes, caller, &blocks);
        assert!(
            !text.iter().any(|line| line.starts_with("CALL")),
            "folded: {bytes}: {text:?}"
        );
    };
    let replace = |old: &str, new: &str| base.replace(old, new);

    // Unmatched BLD pair and crossed callee kind.
    refused(
        &replace("10 09", "10 03").replace(FORMAL_SFB_CALL, FORMAL_FB_CALL),
        &caller,
    );
    refused(&replace("10 09", "10 03"), &caller);
    let crossed = replace(FORMAL_SFB_CALL, FORMAL_FB_CALL);
    refused(&crossed, &caller);
    refused(&replace(FORMAL_SFB_CLOSE, FORMAL_FB_CLOSE), &caller);

    // CDB before the DI open, before the closing BLD, and one inside writes.
    refused(&replace("FB 7C BE 4A", "BE 4A"), &caller);
    refused(&replace(FORMAL_SFB_CLOSE, "10 0A"), &caller);
    refused(
        &replace(FORMAL_WRITE, "FB 7C 30 03 00 05 7E 56 00 00"),
        &caller,
    );
    refused(&replace(FORMAL_SFB_CLOSE, "FB 7C FB 7C 10 0A"), &caller);

    // A literal OPN DI stays a literal instance call, not a formal one.
    let literal = base.replace(
        "FB 7C BE 4A 00 40 7E 66 00 47 FB 69 00 47 FE 6F 00 42",
        "FB 7C FB 79 00 35 FE 6F 00 42",
    );
    let text = text_with(&literal, &caller, &blocks);
    assert_eq!(text, ["CALL SFB 53 , DB 53 ( | x := 5)"]);

    // OPN DI [LW s] must match the staged word and a declared BLOCK_DB
    // formal at the loaded offset.
    refused(&replace("FB 69 00 47", "FB 69 00 48"), &caller);
    refused(&replace("BE 4A 00 40", "BE 4A 00 48"), &caller);
    let wrong_ty = caller_with_formals(&[("dbp", Section::In, DataType::Int, 8)]);
    refused(&base, &wrong_ty);
    let no_formal = caller_with_formals(&[]);
    refused(&base, &no_formal);

    // Missing TAR2 save after DI open, missing entry LAR2, mismatched save.
    refused(&replace("FE 6F 00 42", ""), &caller);
    refused(&replace("FE 0B 84 00 00 00 ", ""), &caller);
    refused(&replace("FE 6B 00 42", "FE 6B 00 43"), &caller);

    // CC instead of UC.
    let fb_base = format!(
        "{} {FORMAL_WRITE} {FORMAL_FB_CALL} {FORMAL_LEAVE} {FORMAL_FB_CLOSE}",
        FORMAL_SFB_PRELUDE.replacen("10 09", "10 03", 1)
    );
    refused(&fb_base.replace("75 C8", "55 C8"), &caller);

    // Any instruction between opening BLD and CDB other than = L rlo.
    refused(
        &replace("10 09 41 60 00 46", "10 09 68 1D 41 60 00 46"),
        &caller,
    );
    refused(&replace("41 60 00 46 FB 7C", "FB 7C"), &caller);

    // Junk between post-call LAR2 LD save and closing CDB.
    refused(&replace(FORMAL_LEAVE, "FE 6B 00 42 30 03 00 05"), &caller);

    // Wrong allocation order: save, rlo and word must be contiguous.
    refused(
        &replace("7E 66 00 47 FB 69 00 47", "7E 66 00 48 FB 69 00 48"),
        &caller,
    );
    refused(&replace("41 60 00 46", "41 60 00 48"), &caller);

    // Only an AR2-mode FB caller has evidence for this frame; an FC or an
    // Absolute FB refuses the same bytes.
    let fc = Interface {
        instance_access: None,
        ..caller.clone()
    };
    refused(&base, &fc);
    let absolute = Interface {
        instance_access: Some(crate::InstanceAccess::Absolute),
        ..caller.clone()
    };
    refused(&base, &absolute);

    // An IN_OUT member dereference inside a formal-DB frame refuses.
    let with_inout = caller_with_formals(&[
        ("dbp", Section::In, DataType::BlockDb, 8),
        ("io", Section::InOut, DataType::Struct, 16),
    ]);
    let inout = "BE 4A 00 80 7E 66 00 49 FB 69 00 49 BE 4B 00 90 FE 04 \
    FB 7C FB 10 00 01 FB 7C FB 69 00 47 41 50 00 00";
    let bytes = base.replace(FORMAL_WRITE, inout);
    refused(&bytes, &with_inout);
    assert!(caller_in_out_composite_test(&with_inout));

    // The freed LW s may not be read after the frame before a new store.
    let trailing_read = format!("{base} 7E 62 00 47");
    refused(&trailing_read, &caller);
    let trailing_open = format!("{base} FB 69 00 47");
    refused(&trailing_open, &caller);
    let reloaded = format!("{base} 7E 66 00 47 7E 62 00 47");
    let text = text_with(&reloaded, &caller, &blocks);
    assert!(
        text.iter()
            .any(|line| line.starts_with("CALL SFB 53 , #dbp")),
        "{text:?}"
    );
}

fn caller_in_out_composite_test(caller: &Interface) -> bool {
    caller
        .declarations()
        .iter()
        .any(|d| d.name == "io" && d.section == Section::InOut && d.ty.is_composite())
}

/// A `BLOCK_DB` actual read from the caller's instance is named by the
/// caller's declared `BLOCK_DB` formal at the exact offset, in literal-DB,
/// formal-DB and multi-instance frames alike.
#[test]
fn block_db_actuals_are_named_in_every_fb_frame_kind() {
    let blocks = Blocks::from([(BlockKind::Fb, 200, callee(Section::In, DataType::BlockDb))]);
    let literal_prelude = "10 03 41 60 00 56 FB 7C FB 79 00 C8 FE 6F 00 52";
    let literal_call = "FE 0B 84 00 00 00 75 C8 FE 6B 00 52";
    let literal_close = "FB 7C 10 04";
    let write = "BE 4A 00 80 7E 56 00 00";
    let caller = caller_with_formals(&[("dbp", Section::In, DataType::BlockDb, 16)]);
    let literal = format!("{literal_prelude} {write} {literal_call} {literal_close}");
    assert_eq!(
        text_with(&literal, &caller, &blocks),
        ["CALL FB 200 , DB 200 ( | x := #dbp)"]
    );

    let formal_open = "10 03 41 60 00 46 FB 7C BE 4A 00 40 7E 66 00 47 \
        FB 69 00 47 FE 6F 00 42";
    let formal_call = "FE 0B 84 00 00 00 75 C8";
    let formal_leave = "FE 6B 00 42";
    let formal = format!("{formal_open} {write} {formal_call} {formal_leave} {literal_close}");
    let formal_caller = caller_with_formals(&[
        ("dbp", Section::In, DataType::BlockDb, 8),
        ("dbp2", Section::In, DataType::BlockDb, 16),
    ]);
    assert_eq!(
        text_with(&formal, &formal_caller, &blocks),
        ["CALL FB 200 , #dbp ( | x := #dbp2)"]
    );

    let multi_prelude = "10 0E 41 60 00 58 FB 4D 7E 66 00 56 FB 7C FB 69 00 56 FE 6F 00 52";
    let multi_call = "FE 0A 01 B0 FB 72 01 90 FE 6B 00 52";
    let multi_close = "FB 7C 10 0F";
    let multi_write = "BE 4A 00 80 BE 5E 01 B0";
    let mut multi_caller = caller_with_formals(&[("dbp", Section::In, DataType::BlockDb, 16)]);
    multi_caller.fb_static_base = Some(0);
    multi_caller.fb_static_ranges = vec![LocalRange {
        bit: None,
        start: 54,
        end: 60,
        name: "inst".into(),
        ty: DataType::PointerStruct,
        array: None,
    }];
    multi_caller
        .type_names
        .insert("inst".into(), "FB 400".into());
    let multi_blocks = Blocks::from([(BlockKind::Fb, 400, callee(Section::In, DataType::BlockDb))]);
    let multi = format!("{multi_prelude} {multi_write} {multi_call} {multi_close}");
    assert_eq!(
        text_with(&multi, &multi_caller, &multi_blocks),
        ["CALL #inst ( | x := #dbp)"]
    );
}

/// If either side is not a declared `BLOCK_DB` at that exact offset, the
/// frame refuses instead of printing a register-indirect actual.
#[test]
fn block_db_actual_requires_declared_block_db_on_both_sides() {
    let blocks = Blocks::from([(BlockKind::Fb, 200, callee(Section::In, DataType::BlockDb))]);
    let prelude = "10 03 41 60 00 56 FB 7C FB 79 00 C8 FE 6F 00 52";
    let call = "FE 0B 84 00 00 00 75 C8 FE 6B 00 52";
    let close = "FB 7C 10 04";
    let frame = |source: &str| format!("{prelude} {source} 7E 56 00 00 {call} {close}");
    let refused = |source: &str, caller: &Interface, callee_ty: DataType| {
        let blocks = Blocks::from([(BlockKind::Fb, 200, callee(Section::In, callee_ty))]);
        let text = text_with(&frame(source), caller, &blocks);
        assert!(
            !text.iter().any(|line| line.starts_with("CALL")),
            "{source}: {text:?}"
        );
    };
    let good = caller_with_formals(&[("dbp", Section::In, DataType::BlockDb, 16)]);
    assert_eq!(
        text_with(&frame("BE 4A 00 80"), &good, &blocks),
        ["CALL FB 200 , DB 200 ( | x := #dbp)"]
    );
    let missing = caller_with_formals(&[("other", Section::In, DataType::BlockDb, 18)]);
    refused("BE 4A 00 80", &missing, DataType::BlockDb);
    let wrong_type = caller_with_formals(&[("word", Section::In, DataType::Word, 16)]);
    refused("BE 4A 00 80", &wrong_type, DataType::BlockDb);
    let static_decl = caller_with_formals(&[("stat", Section::Stat, DataType::BlockDb, 16)]);
    refused("BE 4A 00 80", &static_decl, DataType::BlockDb);
    refused("BE 4A 00 80", &good, DataType::Word);
    refused("BE 4A 00 80", &good, DataType::Int);
    // A byte/word read at a non-exact offset or width never names it.
    refused("BE 48 00 80", &good, DataType::BlockDb);
    refused("BE 4A 00 82", &good, DataType::BlockDb);

    // The formal-DB and multi-instance frame kinds refuse the same gap.
    let formal_open = "10 03 41 60 00 46 FB 7C BE 4A 00 40 7E 66 00 47 \
        FB 69 00 47 FE 6F 00 42";
    let formal_frame = format!(
        "{formal_open} BE 4A 00 80 7E 56 00 00 FE 0B 84 00 00 00 75 C8 \
         FE 6B 00 42 FB 7C 10 04"
    );
    let only_target = caller_with_formals(&[("dbp", Section::In, DataType::BlockDb, 8)]);
    let text = text_with(&formal_frame, &only_target, &blocks);
    assert!(
        !text.iter().any(|line| line.starts_with("CALL")),
        "{text:?}"
    );
    let multi_prelude = "10 0E 41 60 00 58 FB 4D 7E 66 00 56 FB 7C FB 69 00 56 FE 6F 00 52";
    let multi_call = "FE 0A 01 B0 FB 72 01 90 FE 6B 00 52";
    let multi_close = "FB 7C 10 0F";
    let multi_frame = format!("{multi_prelude} BE 4A 00 80 BE 5E 01 B0 {multi_call} {multi_close}");
    let multi_blocks = Blocks::from([(BlockKind::Fb, 400, callee(Section::In, DataType::BlockDb))]);
    let mut multi_caller = caller_with_formals(&[("other", Section::In, DataType::BlockDb, 18)]);
    multi_caller.fb_static_base = Some(0);
    multi_caller.fb_static_ranges = vec![LocalRange {
        bit: None,
        start: 54,
        end: 60,
        name: "inst".into(),
        ty: DataType::PointerStruct,
        array: None,
    }];
    multi_caller
        .type_names
        .insert("inst".into(), "FB 400".into());
    let text = text_with(&multi_frame, &multi_caller, &multi_blocks);
    assert!(
        !text.iter().any(|line| line.starts_with("CALL")),
        "{text:?}"
    );
}
