use super::*;
use sclbench_s7p::SubblockKind;

fn sub(kind: u32, code: &[u8], interface: &[u8]) -> Subblock {
    Subblock {
        attributes: 0,
        password: 0,

        kind: SubblockKind::from_code(kind),
        instance_access: None,
        language: Language::Scl,
        lengths: [code.len(), interface.len(), 0],
        local_data_length: 10,
        code: code.to_vec(),
        interface: interface.to_vec(),
        extra: Vec::new(),
        timestamp1: Vec::new(),
        timestamp2: Vec::new(),
        author: Vec::new(),
        family: Vec::new(),
        name: Vec::new(),
        version: Vec::new(),
    }
}

fn block(kind: BlockType, number: u32, subblocks: Vec<Subblock>) -> Block {
    Block {
        problems: Vec::new(),
        id: String::new(),
        kind,
        number,
        language: Language::Scl,
        family: Vec::new(),
        name: Vec::new(),
        author: Vec::new(),
        version: Vec::new(),
        subblocks,
    }
}

const IFACE: [u8; 10] = [1, 0, 0, 2, 0, 0, 0, 2, 5, 9];

fn fc(number: u32, change: impl Fn(&mut Subblock)) -> Block {
    let mut code = sub(12, &[1, 2, 3, 4], &IFACE);
    change(&mut code);
    block(BlockType::Fc, number, vec![code])
}

/// ADDINFO of one network holding the whole code, so its trailing `65 00`
/// decodes as a BE.
fn whole_network(code: &[u8]) -> Vec<u8> {
    let len = u16::try_from(code.len()).unwrap().to_le_bytes();
    vec![1, 0, len[0], len[1], 0, 0]
}

fn udt(text: &str) -> Block {
    block(BlockType::Udt, 1, vec![sub(1, text.as_bytes(), &[])])
}

fn folder(id: &str, name: &str, deleted: bool) -> Folder {
    Folder {
        problems: Vec::new(),
        id: id.to_string(),
        name: name.as_bytes().to_vec(),
        counts: BTreeMap::new(),
        deleted,
    }
}

#[test]
fn new_folder_named_like_the_original() {
    let folders = [
        folder("0000000e", "Blocks", false),
        folder("0000000d", "Blocks", true),
        folder("00000015", "Blocks", false),
        folder("00000016", "Blocks", false),
        folder("00000013", "Bausteine", false),
    ];
    let cases: [(&[u8], &str, Option<&str>); 5] = [
        (b"Blocks", "00000015", Some("00000015")),
        (b"Blocks", "0000000d", None),
        (b"Blocks", "00000099", None),
        (b"Bausteine", "00000099", Some("00000013")),
        (b"Other", "00000015", None),
    ];
    for (name, orig, want) in cases {
        let got = named_like(folders.iter().filter(|f| !f.deleted), Some(name), orig);
        assert_eq!(got.as_deref(), want, "{orig}");
    }
}

fn verdict(orig: Block, new: Block) -> String {
    let rows = compare_blocks(&[orig], &[new]);
    rows[0].verdict()
}

#[test]
fn code_blocks_by_part() {
    type Change = Box<dyn Fn(&mut Subblock)>;
    let cases: [(&str, Change, &str); 12] = [
        ("same", Box::new(|_| {}), "equal"),
        ("code", Box::new(|s| s.code[3] = 5), "differs MC5CODE"),
        (
            "locdata",
            Box::new(|s| s.local_data_length = 12),
            "differs LOCDATALEN",
        ),
        (
            "interface",
            Box::new(|s| s.interface[7] = 0),
            "differs SSBPART",
        ),
        (
            "all three",
            Box::new(|s| {
                s.code[0] = 9;
                s.interface[3] = 0;
                s.local_data_length = 0;
            }),
            "differs MC5CODE,SSBPART,LOCDATALEN (the interface record is empty)",
        ),
        (
            "interface length",
            Box::new(|s| s.interface.push(0)),
            "differs SSBPART",
        ),
        (
            "info",
            Box::new(|s| s.extra = vec![1]),
            "equal (info differs)",
        ),
        (
            "language",
            Box::new(|s| s.language = Language::Stl),
            "equal (language SCL->STL)",
        ),
        (
            "author",
            Box::new(|s| s.author = b"Someone\0".to_vec()),
            "equal (AUTHOR ''->'Someone')",
        ),
        (
            "pad",
            Box::new(|s| s.interface[9] = 0),
            "equal (SSBPART-pad)",
        ),
        (
            "pad and code",
            Box::new(|s| {
                s.interface[9] = 0;
                s.code[0] = 0;
            }),
            "differs MC5CODE (SSBPART-pad)",
        ),
        (
            "payload byte",
            Box::new(|s| s.interface[8] = 3),
            "differs SSBPART",
        ),
    ];
    for (name, change, expected) in cases {
        // the original is the one whose pad byte is not 00
        let mut original = fc(7, |s| s.interface[9] = 9);
        let rebuilt = fc(7, |s| {
            s.interface[9] = 9;
            change(s)
        });
        if name.starts_with("pad") {
            original = fc(7, |_| {});
        }
        let got = verdict(original, rebuilt);
        assert_eq!(got, expected, "{name}");
    }
}

#[test]
fn an_empty_interface_record_is_said_in_words() {
    let original = fc(7, |_| {});
    let mut empty = fc(7, |_| {});
    // eight bytes: an empty interface record STEP 7 writes after a failed online interface
    empty.subblocks[0].interface = vec![1, 0, 0, 0, 0, 0, 0, 0];
    assert_eq!(
        verdict(original, empty),
        "differs SSBPART (the interface record is empty)"
    );
}

#[test]
fn title_and_comment_info_subblocks_are_not_code_differences() {
    let with_info = |title: &[u8]| {
        let mut block = fc(7, |_| {});
        // info subblock 19: SSBPART with a title and a comment.
        let mut heading = vec![3, 4 + title.len() as u8, 0];
        heading.extend_from_slice(title);
        heading.extend_from_slice(&[0, b'c', 0]);
        block.subblocks.push(sub(19, &[], &heading));
        block
    };
    assert_eq!(verdict(with_info(b"First"), with_info(b"Second")), "equal");
}

#[test]
fn the_number_bytes_of_the_interface() {
    let mut stored = IFACE;
    stored[1..3].copy_from_slice(&7u16.to_le_bytes());
    let original = block(BlockType::Fc, 7, vec![sub(12, &[1], &stored)]);
    let fresh = block(BlockType::Fc, 7, vec![sub(12, &[1], &IFACE)]);
    assert_eq!(verdict(original, fresh), "equal (SSBPART-number)");
    // another number in those bytes is a difference
    let mut other = IFACE;
    other[1..3].copy_from_slice(&8u16.to_le_bytes());
    let original = block(BlockType::Fc, 7, vec![sub(12, &[1], &other)]);
    let fresh = block(BlockType::Fc, 7, vec![sub(12, &[1], &IFACE)]);
    assert_eq!(verdict(original, fresh), "differs SSBPART");
}

#[test]
fn ssbpart_pad_and_number_rules() {
    let fb = |iface: &[u8]| block(BlockType::Fb, 7, vec![sub(14, &[1], iface)]);
    let cases: [(&str, Vec<u8>, Vec<u8>, &str); 9] = [
        (
            "pad both non-zero",
            vec![1, 0, 0, 2, 0, 0, 0, 2, 5, 0x3b],
            vec![1, 0, 0, 2, 0, 0, 0, 2, 5, 0x20],
            "equal (SSBPART-pad)",
        ),
        (
            "pad off 0 new non-zero",
            vec![1, 0, 0, 2, 0, 0, 0, 2, 5, 0x00],
            vec![1, 0, 0, 2, 0, 0, 0, 2, 5, 0x57],
            "equal (SSBPART-pad)",
        ),
        (
            "pad off non-zero new 0",
            vec![1, 0, 0, 2, 0, 0, 0, 2, 5, 0x57],
            vec![1, 0, 0, 2, 0, 0, 0, 2, 5, 0x00],
            "equal (SSBPART-pad)",
        ),
        (
            "even payload last byte differs",
            vec![1, 0, 0, 3, 0, 0, 0, 2, 5, 0x05],
            vec![1, 0, 0, 3, 0, 0, 0, 2, 5, 0x00],
            "differs SSBPART",
        ),
        (
            "len not end plus 1",
            vec![1, 0, 0, 2, 0, 0, 0, 2, 5, 0x11, 0x22],
            vec![1, 0, 0, 2, 0, 0, 0, 2, 5, 0x11, 0x33],
            "differs SSBPART",
        ),
        (
            "number own to 0 with pad",
            vec![1, 7, 0, 2, 0, 0, 0, 2, 5, 0x3b],
            vec![1, 0, 0, 2, 0, 0, 0, 2, 5, 0x20],
            "equal (SSBPART-number, SSBPART-pad)",
        ),
        (
            "number 0 to own with pad",
            vec![1, 0, 0, 2, 0, 0, 0, 2, 5, 0x3b],
            vec![1, 7, 0, 2, 0, 0, 0, 2, 5, 0x20],
            "equal (SSBPART-number, SSBPART-pad)",
        ),
        (
            "number 0 to own without pad",
            vec![1, 0, 0, 2, 0, 0, 0, 2, 5, 0x3b],
            vec![1, 7, 0, 2, 0, 0, 0, 2, 5, 0x3b],
            "equal (SSBPART-number)",
        ),
        (
            "multi-instance fb number changed",
            vec![
                1, 0, 0, 6, 0, 0, 0, 0x15, 0x0a, 0x00, 0x11, 0x04, 0x00, 0x00,
            ],
            vec![
                1, 0, 0, 6, 0, 0, 0, 0x15, 0x0b, 0x00, 0x11, 0x04, 0x00, 0x00,
            ],
            "differs SSBPART",
        ),
    ];
    for (name, o, n, expected) in cases {
        assert_eq!(verdict(fb(&o), fb(&n)), expected, "{name}");
    }
}

#[test]
fn db_layout_and_values() {
    let db = |code: &[u8], iface: &[u8]| block(BlockType::Db, 3, vec![sub(10, code, iface)]);
    let cases = [
        ("same", db(&[1, 2], &[5, 5]), db(&[1, 2], &[5, 5]), "equal"),
        (
            "value",
            db(&[1, 2], &[5, 5]),
            db(&[1, 3], &[5, 5]),
            "differs VALUES (real value)",
        ),
        (
            "layout",
            db(&[1, 2], &[5, 5]),
            db(&[1, 2], &[5, 6]),
            "differs LAYOUT",
        ),
        (
            "both",
            db(&[1, 2], &[5, 5]),
            db(&[1, 9], &[5, 6]),
            "differs LAYOUT,VALUES (real value)",
        ),
    ];
    for (name, orig, new, expected) in cases {
        assert_eq!(verdict(orig, new), expected, "{name}");
    }
}

/// A DB whose interface record decodes to no members (an unknown SFB
/// instance, say) differs in bytes only in the trailing pad byte after
/// its declaration list: no member holds it and no source sets it.
#[test]
fn a_db_interface_pad_is_a_note() {
    let mut iface = vec![0x0b, 99, 0, 18, 0, 0, 0];
    iface.extend_from_slice(&[1, 1, 5, 1, 5, 1, 1, 2, 1, 2, 1, 2, 5, 2, 14, 3, 2, 1]);
    let db = |pad: u8, list: &[u8]| {
        let mut i = vec![0x0b, 99, 0, list.len() as u8, 0, 0, 0];
        i.extend_from_slice(list);
        i.push(pad);
        block(BlockType::Db, 3, vec![sub(10, &[0; 8], &i)])
    };
    assert_eq!(
        verdict(db(0x6c, &iface[7..]), db(0x00, &iface[7..])),
        "equal (SSBPART-pad: trailing byte after the declaration list, no member, no source sets it)"
    );
    let mut other = iface[7..].to_vec();
    other[0] = 2;
    assert_eq!(
        verdict(db(0x6c, &iface[7..]), db(0x00, &other)),
        "differs LAYOUT"
    );
}

/// Synthetic instance DB of FB 1 (as in mc7's layout tests): an IN_OUT
/// STRING[8], kept as a 6-byte pointer at byte 0, then a multi-instance
/// of FB 7 (BOOL IN, INT static) and an INT static.
#[test]
fn an_in_out_pointer_the_cpu_wrote_is_a_note() {
    let list = [0x13, 3, 8, 0x15, 7, 0, 0x11, 4, 2, 1, 1, 5, 4, 5, 4];
    let mut iface = vec![0x0a, 1, 0, list.len() as u8, 0, 0, 0];
    iface.extend_from_slice(&list);
    let db = |code: [u8; 12]| block(BlockType::Db, 3, vec![sub(10, &code, &iface)]);
    let uploaded = [0, 0x0f, 0x84, 0, 0, 0x50, 1, 0, 0, 7, 0, 9];
    let mut rebuilt = uploaded;
    rebuilt[..6].fill(0);
    assert_eq!(
        verdict(db(uploaded), db(rebuilt)),
        "equal (in-out pointers (IO0; the CPU writes the actual parameter address at each call, no source gives it))"
    );
    // a member's value is still a difference
    rebuilt[11] = 8;
    assert_eq!(
        verdict(db(uploaded), db(rebuilt)),
        "differs VALUES (in-out pointers (IO0; the CPU writes the actual parameter address at each call, no source gives it), real value)"
    );
}

/// The raw ten-byte ANY of an instance DB holds runtime pointer bytes,
/// which the decoder prints nothing for on both sides when it cannot
/// show the upload's pointer and the rebuilt one is NIL. The decoded
/// values are equal, the raw bytes differ, and the report classifies the
/// difference; a global DB's ANY is a real initial value.
#[test]
fn an_any_runtime_pointer_of_an_instance_db_is_classified() {
    let iface = [0x0a, 1, 0, 4, 0, 0, 0, 0x16, 3, 0x16, 3];
    let db = |code: [u8; 20]| block(BlockType::Db, 3, vec![sub(10, &code, &iface)]);
    let ptr = [0x10, 0x17, 0, 1, 0, 0, 0, 0, 0, 0x8f];
    let literal = [0x10, 0x02, 0, 1, 0, 0, 0x83, 0, 0, 0];
    let mut uploaded = [0u8; 20];
    uploaded[..10].copy_from_slice(&ptr);
    uploaded[10..].copy_from_slice(&literal);
    let mut rebuilt = [0u8; 20];
    rebuilt[10..].copy_from_slice(&literal);
    assert_eq!(
        sclbench_mc7::db_actual_values(&iface, &uploaded),
        sclbench_mc7::db_actual_values(&iface, &rebuilt)
    );
    assert_eq!(
        verdict(db(uploaded), db(rebuilt)),
        "differs VALUES (ANY runtime pointer in an instance DB (IO0; no source literal gives its runtime bytes))"
    );

    // the same bytes in a global DB are an initial value, not runtime
    let global = [0x05, 1, 0, 2, 0, 0, 0, 0x16, 4];
    let global_db = |code: [u8; 10]| block(BlockType::Db, 3, vec![sub(10, &code, &global)]);
    let mut zeros = [0u8; 10];
    zeros[..].copy_from_slice(&[0; 10]);
    assert_eq!(
        verdict(global_db(ptr), global_db(zeros)),
        "differs VALUES (real value)"
    );
}

/// An instance DB can differ both in a zero DT and in an ANY runtime
/// pointer: both classes are named, and it still differs.
#[test]
fn zero_dt_and_any_runtime_are_both_classified() {
    let iface = [0x0a, 1, 0, 4, 0, 0, 0, 0x16, 3, 0x0e, 4];
    let db = |code: [u8; 18]| block(BlockType::Db, 3, vec![sub(10, &code, &iface)]);
    let ptr = [0x10, 0x17, 0, 1, 0, 0, 0, 0, 0, 0x8f];
    let accepted_dt = [0x90, 1, 1, 0, 0, 0, 0, 0x02];
    let mut uploaded = [0u8; 18];
    uploaded[..10].copy_from_slice(&ptr);
    uploaded[10..].copy_from_slice(&accepted_dt);
    let rebuilt = [0u8; 18];
    assert_eq!(
        verdict(db(uploaded), db(rebuilt)),
        "differs VALUES (values not reproducible: zero DT (STAT1; no STEP 7 literal writes all-zero bytes), ANY runtime pointer in an instance DB (IO0; no source literal gives its runtime bytes))"
    );
}

/// An all-zero DATE_AND_TIME rebuilt from a source differs from the
/// upload only because no literal writes zero bytes, and says so.
#[test]
fn a_zero_dt_rebuild_is_a_note() {
    let iface = [0x05, 1, 0, 5, 0, 0, 0, 0x11, 4, 1, 0x0e, 4];
    let db = |code: [u8; 8]| block(BlockType::Db, 3, vec![sub(10, &code, &iface)]);
    let accepted = [0x90, 1, 1, 0, 0, 0, 0, 0x02];
    assert_eq!(
        verdict(db([0; 8]), db(accepted)),
        "equal (values not reproducible: zero DT (STAT0; no STEP 7 literal writes all-zero bytes))"
    );
    assert_eq!(
        verdict(db([0; 8]), db([0x90, 1, 1, 0, 0, 0, 0, 0x02])),
        "equal (values not reproducible: zero DT (STAT0; no STEP 7 literal writes all-zero bytes))"
    );
    let mut other = accepted;
    other[5] = 1;
    assert_eq!(
        verdict(db([0; 8]), db(other)),
        "differs VALUES (DT weekday, real value)"
    );
}

/// The block an instance DB is of is part of its layout: the same members
/// for another FB (or an SFB, or as a global DB) are another DB, as the
/// CPU runs that FB with it. Only the number differs, so the decoded
/// members alone are equal.
#[test]
fn an_instance_db_of_another_block_differs_in_layout() {
    // the members of the DB above: an IN_OUT STRING[8], a multi-instance of FB 7, an INT
    let list = [0x13, 3, 8, 0x15, 7, 0, 0x11, 4, 2, 1, 1, 5, 4, 5, 4];
    let values = [0, 0, 0, 0, 0, 0, 1, 0, 0, 7, 0, 9];
    let db = |head: [u8; 3]| {
        let mut iface = head.to_vec();
        iface.extend_from_slice(&[list.len() as u8, 0, 0, 0]);
        iface.extend_from_slice(&list);
        block(BlockType::Db, 3, vec![sub(10, &values, &iface)])
    };
    // (header of the original, header of the new one, the note saying which)
    let cases = [
        ([0x0a, 5, 0], [0x0a, 5, 0], None),
        ([0x0a, 5, 0], [0x0a, 6, 0], Some("instance of FB5->FB6")),
        ([0x0a, 5, 0], [0x0b, 5, 0], Some("instance of FB5->SFB5")),
        ([0x0a, 5, 0], [0x05, 0, 0], Some("instance of FB5->none")),
    ];
    for (orig, new, note) in cases {
        let rows = compare_blocks(&[db(orig)], &[db(new)]);
        match (&rows[0].outcome, note) {
            (Outcome::Equal { notes }, None) => assert!(notes.is_empty(), "{notes:?}"),
            (Outcome::Differs { fields, notes }, Some(note)) => {
                assert_eq!(fields, &["LAYOUT"], "{orig:?} {new:?}");
                assert!(notes.iter().any(|n| n == note), "{notes:?}");
            }
            (outcome, _) => panic!("{orig:?} {new:?}: {outcome:?}"),
        }
    }
}

/// Code equal but for one more unreachable `BE` (`65 00`) word after
/// the last `BE` is its own class: accepted (exit 0 like an excused
/// note), counted apart from equal and from differs, and never a
/// difference that sends a block back to copy.
#[test]
fn unreachable_be_is_a_class_of_its_own() {
    let base = vec![0x68, 0x1d, 0x65, 0x00];
    let one = vec![0x68, 0x1d, 0x65, 0x00, 0x65, 0x00];
    let two = vec![0x68, 0x1d, 0x65, 0x00, 0x65, 0x00, 0x65, 0x00];
    let fc_with = |code: &[u8]| {
        fc(7, |s| {
            s.code = code.to_vec();
            s.extra = whole_network(code);
        })
    };
    let cases = [
        (
            base.clone(),
            one.clone(),
            "unreachable BE at the end (1 extra 65 00 after the last BE in the rebuild",
        ),
        (
            one.clone(),
            base.clone(),
            "unreachable BE at the end (1 extra 65 00 after the last BE in the original",
        ),
        (
            base.clone(),
            two,
            "unreachable BE at the end (2 extra 65 00 after the last BE in the rebuild",
        ),
    ];
    for (orig, new, verdict) in cases {
        let rows = compare_blocks(&[fc_with(&orig)], &[fc_with(&new)]);
        assert!(
            rows[0].verdict().starts_with(verdict),
            "{} starts with {verdict}",
            rows[0].verdict()
        );
        assert!(rows[0].is_accepted() && !rows[0].is_equal() && !rows[0].is_differs());
        assert!(Expectation::of(&rows, BTreeSet::new()).holds());
        assert_eq!(
            Summary::of(&rows).line(),
            "code equal 0/1, data equal 0/0, missing 0, extra 0, unreachable BE 1"
        );
        let item = rows[0].item();
        assert_eq!(item.outcome, "unreachable BE");
        assert!(item.note.contains("extra 65 00"), "{}", item.note);
    }
}

/// The unreachable-BE class needs its proof: the shared bytes all
/// equal, the shorter code ending after a `BE`, only complete `65 00`
/// words after it, and no jump target or network start into the tail.
#[test]
fn unreachable_be_refuses_what_is_not_proven() {
    let verdict = |orig: (&[u8], &[u8]), new: (&[u8], &[u8])| {
        let orig = fc(7, |s| {
            (s.code, s.extra) = (orig.0.to_vec(), orig.1.to_vec());
        });
        let new = fc(7, |s| {
            (s.code, s.extra) = (new.0.to_vec(), new.1.to_vec());
        });
        compare_blocks(&[orig], &[new])[0].verdict()
    };
    let verdict_net = |orig: &[u8], new: &[u8]| {
        let orig = fc(7, |s| {
            (s.code, s.extra) = (orig.to_vec(), whole_network(orig));
        });
        let new = fc(7, |s| {
            (s.code, s.extra) = (new.to_vec(), whole_network(new));
        });
        compare_blocks(&[orig], &[new])[0].verdict()
    };
    let base = &[0x68, 0x1d, 0x65, 0x00][..];
    let extra = &[0x68, 0x1d, 0x65, 0x00, 0x65, 0x00][..];
    type Pair<'a> = (&'a [u8], &'a [u8]);
    let cases: [(&str, Pair<'_>, Pair<'_>); 6] = [
        // the shared code does not end after a BE
        ("no last BE", (&[0x68, 0x1d], &[]), (extra, &[])),
        // the added bytes are not a complete BE word
        (
            "another instruction",
            (base, &[]),
            (&[0x68, 0x1d, 0x65, 0x00, 0x65, 0x01], &[]),
        ),
        (
            "half a BE word",
            (base, &[]),
            (&[0x68, 0x1d, 0x65, 0x00, 0x65], &[]),
        ),
        // a byte before the tail differs
        (
            "earlier byte",
            (base, &[]),
            (&[0x68, 0x1c, 0x65, 0x00, 0x65, 0x00], &[]),
        ),
        // network 2 starts at the shared end (offset 4)
        (
            "network start in the tail",
            (base, &[2, 0, 4, 0, 2, 0]),
            (extra, &[2, 0, 4, 0, 2, 0]),
        ),
        // a JU at 0 with +5 words targets offset 10, the shared end
        (
            "jump into the tail",
            (
                &[0x70, 0x0b, 0x00, 0x05, 0x68, 0x1d, 0x68, 0x1c, 0x65, 0x00],
                &[],
            ),
            (
                &[
                    0x70, 0x0b, 0x00, 0x05, 0x68, 0x1d, 0x68, 0x1c, 0x65, 0x00, 0x65, 0x00,
                ],
                &[],
            ),
        ),
    ];
    for (name, orig, new) in cases {
        assert!(
            verdict(orig, new).starts_with("differs MC5CODE"),
            "{name}: {}",
            verdict(orig, new)
        );
    }
    // The final 65 00 is an operand (word constant 16#6500), not a BE.
    assert!(
        verdict_net(
            &[0x30, 0x03, 0x65, 0x00],
            &[0x30, 0x03, 0x65, 0x00, 0x65, 0x00]
        )
        .starts_with("differs MC5CODE")
    );
    // An Unknown instruction on either side could hide a jump.
    assert!(
        verdict_net(
            &[0xbe, 0x00, 0x00, 0x40, 0x65, 0x00],
            &[0xbe, 0x00, 0x00, 0x40, 0x65, 0x00, 0x65, 0x00]
        )
        .starts_with("differs MC5CODE")
    );
    assert!(
        verdict_net(
            &[0xbe, 0x00, 0x00, 0x40, 0x65, 0x00, 0x65, 0x00],
            &[0xbe, 0x00, 0x00, 0x40, 0x65, 0x00, 0x65, 0x00, 0x65, 0x00]
        )
        .starts_with("differs MC5CODE")
    );
    // BE bytes on one side that its own network table decodes without BE.
    let short_no_be = fc(7, |s| {
        s.code = vec![0x68, 0x1d, 0x65, 0x00];
        s.extra = whole_network(&[0x68, 0x1d]);
    });
    let long_be = fc(7, |s| {
        s.code = vec![0x68, 0x1d, 0x65, 0x00, 0x65, 0x00];
        s.extra = whole_network(&[0x68, 0x1d, 0x65, 0x00, 0x65, 0x00]);
    });
    assert!(
        compare_blocks(&[short_no_be], &[long_be])[0]
            .verdict()
            .starts_with("differs MC5CODE")
    );
}

/// A rebuilt DB of texts: the bytes past each STRING's current length,
/// the weekday of a DATE_AND_TIME and the bits no member holds are the compile's (a real upload
/// rebuilt); the layout is cat_call_io2 DB1101's, m_str STRING[10] at
/// 22, m_dt at 34.
#[test]
fn string_tails_a_weekday_and_padding_are_notes() {
    let mut iface = vec![
        0x05, 0x4d, 0x04, 0x25, 0, 0, 0, 0x11, 0x04, 0x07, 0x02, 0x04,
    ];
    iface.extend_from_slice(&[0x11, 0x04, 0x03, 0x01, 0x04, 0x05, 0x04, 0x08, 0x04, 0x11]);
    iface.extend_from_slice(&[0x04, 0x02, 0x01, 0x04, 0x04, 0x04, 0x10, 0x04, 0x01, 0x01]);
    iface.extend_from_slice(&[0, 0x04, 0, 0x05, 0x04, 0x13, 0x04, 0x0a, 0x0e, 0x04, 0x05]);
    iface.extend_from_slice(&[0x04, 0]);
    let db = |code: &[u8; 44]| block(BlockType::Db, 3, vec![sub(10, code, &iface)]);
    let mut uploaded = [0u8; 44];
    uploaded[22..30].copy_from_slice(&[10, 2, b'O', b'p', b' ', b'O', b'n', b'l']);
    uploaded[34..42].copy_from_slice(&[0x15, 0x04, 0x14, 0x10, 0x32, 0x07, 0x00, 0x02]);
    let mut rebuilt = uploaded;
    rebuilt[26..30].fill(0);
    assert_eq!(verdict(db(&uploaded), db(&rebuilt)), "equal (STRING tails)");
    rebuilt[41] = 0x03;
    let both = "equal (STRING tails, DT weekday)";
    assert_eq!(verdict(db(&uploaded), db(&rebuilt)), both);
    // bits 1-7 of the byte holding m_u.x belong to no member
    let mut padded = uploaded;
    padded[2] = 0x08;
    assert_eq!(verdict(db(&padded), db(&uploaded)), "equal (padding bits)");
    padded[2] = 0x09;
    assert_eq!(
        verdict(db(&padded), db(&uploaded)),
        "differs VALUES (padding bits, real value)"
    );
    // the text itself, or the milliseconds beside the weekday, still differ
    for (at, byte, expected) in [
        (
            25,
            b'x',
            "differs VALUES (STRING tails, DT weekday, real value)",
        ),
        (41, 0x12, "differs VALUES (STRING tails, real value)"),
    ] {
        let mut other = rebuilt;
        other[at] = byte;
        assert_eq!(verdict(db(&uploaded), db(&other)), expected);
    }
}

#[test]
fn udt_layout_ignores_names() {
    let text =
        |a: &str, b: &str| format!("STRUCT\n {a} : INT;\n {b} : ARRAY [1..3] OF REAL;\nEND_STRUCT");
    let cases = [
        ("renamed", text("a", "b"), text("x", "y"), "equal"),
        (
            "type",
            text("a", "b"),
            text("a", "b").replace("INT", "DINT"),
            "differs LAYOUT",
        ),
        (
            "array",
            text("a", "b"),
            text("a", "b").replace("1..3", "1..4"),
            "differs LAYOUT",
        ),
        (
            "member lost",
            text("a", "b"),
            "STRUCT\n a : INT;\nEND_STRUCT".into(),
            "differs LAYOUT",
        ),
    ];
    for (name, o, n, expected) in cases {
        assert_eq!(verdict(udt(&o), udt(&n)), expected, "{name}");
    }
}

#[test]
fn missing_extra_and_skipped_blocks() {
    let sfc = block(BlockType::Sfc, 1, vec![sub(13, &[1], &[])]);
    let orig = vec![fc(1, |_| {}), fc(2, |_| {}), sfc];
    let new = vec![fc(1, |_| {}), fc(3, |_| {})];
    let rows = compare_blocks(&orig, &new);
    let got = rows
        .iter()
        .map(|r| format!("{} {}", r.name, r.verdict()))
        .collect::<Vec<_>>();
    assert_eq!(got, ["FC1 equal", "FC2 missing", "FC3 extra"]);
    let summary = Summary::of(&rows);
    assert_eq!(
        summary.line(),
        "code equal 1/2, data equal 0/0, missing 1, extra 1"
    );
    assert!(!Expectation::of(&rows, BTreeSet::new()).holds());
}

/// A maintenance run passes on exactly the blocks it changed: one
/// difference more, one expected block equal or named in neither
/// project fails it.
#[test]
fn expected_changes_pass_only_when_exact() {
    let orig = vec![fc(1, |_| {}), fc(2, |_| {}), fc(3, |_| {})];
    let changed = |s: &mut Subblock| s.code = vec![0x70, 0x0b];
    let new = vec![fc(1, |_| {}), fc(2, changed), fc(3, changed)];
    let compared = |expected: &[&str]| {
        let rows = compare_blocks(&orig, &new);
        let names: Vec<String> = expected.iter().map(|s| s.to_string()).collect();
        Compared {
            orig_folder: "00000001".into(),
            new_folder: "00000001".into(),
            summary: Summary::of(&rows),
            expectation: Expectation::default(),
            stamps: Stamps::default(),
            rebuild_only_udts: None,
            rows,
        }
        .expecting(expected_blocks(&names).ok().expect("names"))
    };
    // expected, passes, the summary's tail
    let cases: &[(&[&str], bool, &str)] = &[
        (
            &["FC2", "fc 3"],
            true,
            "; expected changed 2/2, unexpected 0",
        ),
        (&["FC2"], false, "; expected changed 1/1, unexpected 1"),
        (
            &["FC1", "FC2", "FC3"],
            false,
            "; expected changed 2/3, unexpected 0",
        ),
        (
            &["FC2", "FC3", "FB9"],
            false,
            "; expected changed 2/3, unexpected 0",
        ),
        (&[], false, ""),
    ];
    for &(expected, passes, tail) in cases {
        let c = compared(expected);
        assert_eq!(c.passes(), passes, "{expected:?}");
        assert_eq!(c.verdict() == Verdict::Ok, passes, "{expected:?}");
        assert!(
            c.summary().ends_with(&format!("extra 0{tail}")),
            "{}",
            c.summary()
        );
    }
    let text = compared(&["FC1", "FC2", "FB9"]).text();
    assert!(text.contains("FC1\tequal, expected to change\n"), "{text}");
    assert!(
        text.contains("FC2\tdiffers MC5CODE, as expected\n"),
        "{text}"
    );
    assert!(text.contains("FC3\tdiffers MC5CODE\n"), "{text}");
    assert!(
        text.contains("FB9\tin neither project, expected to change\n"),
        "{text}"
    );
    let items = compared(&["FB9"]).items();
    assert!(
        items
            .iter()
            .any(|i| i.item == "FB9" && i.outcome == "missing")
    );
}

#[test]
fn expected_names_are_blocks() {
    let names = |v: &[&str]| expected_blocks(&v.iter().map(|s| s.to_string()).collect::<Vec<_>>());
    assert_eq!(
        names(&["fb 05", "DB3", "udt1"])
            .ok()
            .expect("names")
            .into_iter()
            .collect::<Vec<_>>(),
        ["DB3", "FB5", "UDT1"]
    );
    for bad in ["FB", "X5", "FB5a", "SFC1", ""] {
        assert!(names(&[bad]).is_err(), "{bad}");
    }
}

#[test]
fn an_all_equal_project_passes() {
    let rows = compare_blocks(&[fc(1, |_| {})], &[fc(1, |_| {})]);
    assert!(Expectation::of(&rows, BTreeSet::new()).holds());
}

/// An upload has no UDTs: the rebuild's own UDTs are listed apart, not
/// counted as extra and not passed off as equal; an import failure keeps
/// its UDT as an extra error.
#[test]
fn rebuild_only_udts_are_listed_apart_and_failed_ones_stay_extra() {
    let orig = vec![fc(1, |_| {})];
    let new = vec![
        fc(1, |_| {}),
        block(
            BlockType::Udt,
            2,
            vec![sub(1, b"STRUCT\n a : INT;\nEND_STRUCT", &[])],
        ),
        block(
            BlockType::Udt,
            10,
            vec![sub(1, b"STRUCT\n b : INT;\nEND_STRUCT", &[])],
        ),
    ];
    let rows = compare_blocks(&orig, &new);
    let (kept, only) = separate_rebuild_only_udts(rows, &BTreeMap::new());
    assert_eq!(only, ["UDT2", "UDT10"]);
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].name, "FC1");
    let compared = Compared {
        orig_folder: "00000001".into(),
        new_folder: "00000001".into(),
        summary: Summary::of(&kept),
        expectation: Expectation::of(&kept, BTreeSet::new()),
        stamps: Stamps::default(),
        rebuild_only_udts: Some(only.clone()),
        rows: kept,
    };
    assert!(compared.passes());
    assert_eq!(compared.verdict(), Verdict::Ok);
    assert_eq!(
        compared.summary(),
        "code equal 1/1, data equal 0/0, missing 0, extra 0, rebuild-only UDTs 2"
    );
    let text = compared.text();
    assert!(text.contains("FC1\tequal\n"), "{text}");
    assert!(
        text.contains("UDT2  rebuild only (original upload)\n"),
        "{text}"
    );
    assert!(
        text.contains("UDT10  rebuild only (original upload)\n"),
        "{text}"
    );
    assert!(!text.contains("UDT2\textra"), "{text}");
    let items = compared.items();
    assert_eq!(items.len(), 3);
    assert_eq!(items[1].item, "UDT2");
    assert_eq!(items[1].outcome, "rebuild_only_udt");
    assert_eq!(items[1].note, "rebuild only (original upload)");
    let value = json(&compared);
    assert_eq!(value["passes"], true);
    assert_eq!(
        value["rebuild_only_udts"],
        serde_json::json!(["UDT2", "UDT10"])
    );
    assert_eq!(value["summary"]["rebuild_only_udts"], 2);
    assert_eq!(value["summary"]["extra"], 0);
    assert_eq!(value["blocks"].as_array().unwrap().len(), 1);
    // Expectation is recomputed on the remaining rows: the excluded UDTs
    // are not unexpected differences.
    assert!(
        !compared
            .expecting(expected_blocks(&["FC1".into()]).ok().expect("names"))
            .passes()
    );
    let (empty_rows, _) = separate_rebuild_only_udts(compare_blocks(&orig, &new), &BTreeMap::new());
    let empty = Compared {
        orig_folder: "00000001".into(),
        new_folder: "00000001".into(),
        summary: Summary::of(&empty_rows),
        expectation: Expectation::of(&empty_rows, BTreeSet::new()),
        stamps: Stamps::default(),
        rebuild_only_udts: Some(Vec::new()),
        rows: empty_rows,
    };
    assert!(empty.summary().ends_with(", rebuild-only UDTs 0"));
    let (plain_rows, _) = separate_rebuild_only_udts(compare_blocks(&orig, &new), &BTreeMap::new());
    let plain = Compared {
        orig_folder: "00000001".into(),
        new_folder: "00000001".into(),
        summary: Summary::of(&plain_rows),
        expectation: Expectation::of(&plain_rows, BTreeSet::new()),
        stamps: Stamps::default(),
        rebuild_only_udts: None,
        rows: plain_rows,
    };
    assert_eq!(
        plain.summary(),
        "code equal 1/1, data equal 0/0, missing 0, extra 0"
    );
    assert!(!plain.text().contains("rebuild only"));
    let plain_json = json(&plain);
    assert!(plain_json.get("rebuild_only_udts").is_none());
    assert!(plain_json["summary"].get("rebuild_only_udts").is_none());

    // A UDT the import failed stays an extra error.
    let failed = BTreeMap::from([("UDT10".to_owned(), "syntax error".to_owned())]);
    let rows = compare_blocks(&orig, &new);
    let (kept, only) = separate_rebuild_only_udts(rows, &failed);
    assert_eq!(only, ["UDT2"]);
    assert!(
        kept.iter()
            .any(|row| row.name == "UDT10" && row.outcome == Outcome::Extra)
    );
    let compared = Compared {
        orig_folder: "00000001".into(),
        new_folder: "00000001".into(),
        summary: Summary::of(&kept),
        expectation: Expectation::of(&kept, BTreeSet::new()),
        stamps: Stamps::default(),
        rebuild_only_udts: Some(only),
        rows: kept,
    };
    assert!(!compared.passes());
    assert_eq!(compared.verdict(), Verdict::Differs);
    assert_eq!(
        compared.summary(),
        "code equal 1/1, data equal 0/0, missing 0, extra 1, rebuild-only UDTs 1"
    );
}
