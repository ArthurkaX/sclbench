//! Synthetic block records with chosen stamps: the code is the bytes the
//! decoder's own tests take for `UC FC n`, `UC FB n` and `UC SFC n`, the
//! records those of its multi-instance and DB origin tests.

use super::{Kind, Stamps};
use sclbench_s7p::{Block, BlockType, Language, Subblock, SubblockKind};
use std::collections::BTreeSet;

/// A stamp `day` days after 1984-01-01, at `ms` milliseconds of the day.
fn ts(day: u16, ms: u32) -> Vec<u8> {
    [&ms.to_be_bytes()[..], &day.to_be_bytes()[..]].concat()
}

/// The stamps of a block: code day, interface day.
#[derive(Clone, Copy)]
struct Days(u16, u16);

fn subblock(kind: SubblockKind, days: Days, code: &[u8], interface: &[u8]) -> Subblock {
    Subblock {
        attributes: 0,
        password: 0,

        kind,
        instance_access: None,
        language: Language::Stl,
        code: code.to_vec(),
        interface: interface.to_vec(),
        extra: Vec::new(),
        lengths: [code.len(), interface.len(), 0],
        local_data_length: 0,
        timestamp1: ts(days.0, 1000),
        timestamp2: ts(days.1, 1000),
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
        language: Language::Stl,
        family: Vec::new(),
        name: Vec::new(),
        author: Vec::new(),
        version: Vec::new(),
        subblocks,
    }
}

/// An FC whose code is `code` then `BE`, with a declaration text.
fn fc(number: u32, days: Days, code: &[u8], text: &str) -> Block {
    let code = [code, &[0x65, 0x00]].concat();
    let text = subblock(SubblockKind::FcText, days, text.as_bytes(), &[]);
    let code = subblock(SubblockKind::FcCode, days, &code, &[]);
    block(BlockType::Fc, number, vec![code, text])
}

fn fb(number: u32, days: Days, record: &[u8]) -> Block {
    let code = subblock(SubblockKind::FbCode, days, &[0x65, 0x00], record);
    block(BlockType::Fb, number, vec![code])
}

/// A DB whose record starts with `origin` (`0a lo hi`: an FB's instance,
/// `0c lo hi`: derived from a UDT).
fn db(number: u32, days: Days, origin: &[u8]) -> Block {
    let data = subblock(SubblockKind::DbData, days, &[], origin);
    block(BlockType::Db, number, vec![data])
}

/// A UDT as a project keeps it: subblock 69 (no interface stamp) before
/// its text.
fn udt(number: u32, days: Days) -> Block {
    let mut first = subblock(SubblockKind::Other(69), Days(0, 0), &[], &[]);
    first.timestamp2 = vec![0; 6];
    let text = "STRUCT\r\n  a : INT;\r\nEND_STRUCT;\r\n";
    let text = subblock(SubblockKind::UdtText, days, text.as_bytes(), &[]);
    block(BlockType::Udt, number, vec![first, text])
}

/// `UC FC 12` (`3d 0c`) and the `JU +2` over its parameters.
const CALL_FC12: &[u8] = &[0x3d, 0x0c, 0x70, 0x0b, 0x00, 0x02];
/// `UC FB 7` (`75 07`).
const CALL_FB7: &[u8] = &[0x75, 0x07];
/// `UC SFC 46` and its `JU +2`.
const CALL_SFC46: &[u8] = &[0xfb, 0x74, 0x00, 0x2e, 0x70, 0x0b, 0x00, 0x02];
/// FB 1792's record: `u1 : FB 1790` (`15 fe 06 ..`).
const HOLDS_FB1790: &[u8] = &[
    0x01, 0x00, 0x00, 0x10, 0x00, 0x00, 0x00, 0x05, 0x01, 0x05, 0x02, 0x15, 0xfe, 0x06, 0x11, 0x04,
    0x03, 0x05, 0x01, 0x05, 0x02, 0x05, 0x04, 0x00,
];
const NO_TEXT: &str = "";
const USES_UDT5: &str = "VAR_INPUT\r\n  a : UDT 5;\r\n  b : ARRAY [1..2] OF UDT 5;\r\nEND_VAR\r\n";

/// (case, blocks, conflicts as (user, kind, used))
type Case = (
    &'static str,
    Vec<Block>,
    Vec<(&'static str, Kind, &'static str)>,
);

fn cases() -> Vec<Case> {
    let (old, mid, new) = (100, 200, 300);
    vec![
        (
            "a caller older than its callee's interface",
            vec![
                fc(10, Days(mid, mid), CALL_FC12, NO_TEXT),
                fc(12, Days(new, new), &[], NO_TEXT),
            ],
            vec![("FC10", Kind::Call, "FC12")],
        ),
        (
            "a caller newer than its callee's interface",
            vec![
                fc(10, Days(new, old), CALL_FC12, NO_TEXT),
                fc(12, Days(new, mid), &[], NO_TEXT),
            ],
            vec![],
        ),
        (
            "the callee's interface as old as the caller's code",
            vec![
                fc(10, Days(mid, old), CALL_FC12, NO_TEXT),
                fc(12, Days(new, mid), &[], NO_TEXT),
            ],
            vec![],
        ),
        (
            "only the callee's code is newer",
            vec![
                fc(10, Days(mid, mid), CALL_FB7, NO_TEXT),
                fb(7, Days(new, old), &[]),
            ],
            vec![],
        ),
        (
            "an FB newer than its instance DB, and one as old",
            vec![
                fb(7, Days(new, mid), &[]),
                db(70, Days(new, old), &[0x0a, 0x07, 0x00]),
                db(71, Days(new, mid), &[0x0a, 0x07, 0x00]),
            ],
            vec![("DB70", Kind::Instance, "FB7")],
        ),
        (
            "a UDT newer than an FC declaring it and than a DB derived from it",
            vec![
                udt(5, Days(new, new)),
                fc(30, Days(new, mid), &[], USES_UDT5),
                fc(31, Days(new, new), &[], USES_UDT5),
                db(40, Days(new, mid), &[0x0c, 0x05, 0x00]),
            ],
            vec![("FC30", Kind::Udt, "UDT5"), ("DB40", Kind::Udt, "UDT5")],
        ),
        (
            "a multi-instance newer than the FB holding it",
            vec![
                fb(1790, Days(new, new), &[]),
                fb(1792, Days(new, mid), HOLDS_FB1790),
            ],
            vec![("FB1792", Kind::MultiInstance, "FB1790")],
        ),
        (
            "a system block is skipped",
            vec![fc(50, Days(old, old), CALL_SFC46, NO_TEXT)],
            vec![],
        ),
    ]
}

#[test]
fn a_used_block_more_recent_than_its_user_is_a_conflict() {
    for (case, blocks, want) in cases() {
        let stamps = Stamps::of(&blocks);
        let got: Vec<(&str, Kind, &str)> = (stamps.conflicts.iter())
            .map(|c| (c.user.as_str(), c.kind, c.used.as_str()))
            .collect();
        let mut want = want;
        want.sort();
        let mut got = got;
        got.sort();
        assert_eq!(got, want, "{case}");
    }
}

#[test]
fn what_is_not_checked_is_counted() {
    let mut unset = fb(7, Days(100, 100), &[]);
    unset.subblocks[0].timestamp2 = vec![0; 6];
    let blocks = vec![
        fc(50, Days(100, 100), CALL_SFC46, NO_TEXT),
        fc(60, Days(100, 100), CALL_FC12, NO_TEXT),
        fc(61, Days(100, 100), CALL_FB7, NO_TEXT),
        unset,
    ];
    let stamps = Stamps::of(&blocks);
    assert_eq!(stamps.system, 1);
    assert_eq!(stamps.missing.iter().collect::<Vec<_>>(), ["FC12"]);
    // FB7's interface stamp is unset (all zero)
    assert_eq!((stamps.unstamped, stamps.checked), (1, 0));
    assert_eq!(
        stamps.summary(),
        "time stamp conflicts 0, blocks to open 0; pairs checked 0; not checked: 1 of system \
         blocks; blocks the program lacks: FC12; 1 without a stamp"
    );
}

#[test]
fn the_blocks_to_open_are_the_users_each_once() {
    let blocks = vec![
        fc(10, Days(100, 100), &[CALL_FC12, CALL_FB7].concat(), NO_TEXT),
        fc(12, Days(200, 200), &[], NO_TEXT),
        fb(7, Days(200, 200), &[]),
    ];
    let stamps = Stamps::of(&blocks);
    assert_eq!(stamps.to_open(), ["FC10"]);
    assert_eq!(
        stamps.summary(),
        "time stamp conflicts 2 (call 2), blocks to open 1; pairs checked 2"
    );
    let json = stamps.json();
    assert_eq!(json["open"], serde_json::json!(["FC10"]));
    assert_eq!(json["conflicts"][0]["user_time"], "1984-04-10 00:00:01");
}

#[test]
fn matching_instance_dbs_need_equal_valid_fb_stamps() {
    let (day, earlier, later) = (200, 999, 1001);
    let fb = fb(7, Days(day, day), &[]);
    let same = db(70, Days(day, day), &[0x0a, 0x07, 0x00]);
    let mut older_db = db(71, Days(day, day), &[0x0a, 0x07, 0x00]);
    older_db.subblocks[0].timestamp2 = ts(day, earlier);
    let mut newer_db = db(72, Days(day, day), &[0x0a, 0x07, 0x00]);
    newer_db.subblocks[0].timestamp2 = ts(day, later);
    let mut global = db(73, Days(day, day), &[5, 0, 0]);
    global.subblocks[0].timestamp2 = ts(day, later);
    let udt = udt(5, Days(day, day));
    let mut derived = db(74, Days(day, day), &[0x0c, 0x05, 0x00]);
    derived.subblocks[0].timestamp2 = ts(day, later);
    let sfb = db(75, Days(day, day), &[0x0b, 0x0c, 0]);
    let mut unset = db(76, Days(day, day), &[0x0a, 0x07, 0x00]);
    unset.subblocks[0].timestamp2 = vec![0; 6];

    let stamps = Stamps::of(&[
        fb.clone(),
        same,
        older_db,
        newer_db,
        global,
        udt,
        derived,
        sfb,
        unset,
    ]);
    assert_eq!(
        stamps.matching_instance_dbs,
        BTreeSet::from(["DB70".to_string()])
    );
    let conflicts: Vec<(&str, Kind, &str)> = (stamps.conflicts.iter())
        .map(|c| (c.user.as_str(), c.kind, c.used.as_str()))
        .collect();
    assert_eq!(conflicts, [("DB71", Kind::Instance, "FB7")]);

    let no_fb = Stamps::of(&[db(70, Days(day, day), &[0x0a, 0x07, 0x00])]);
    assert!(no_fb.matching_instance_dbs.is_empty());
    assert_eq!(no_fb.missing.iter().collect::<Vec<_>>(), ["FB7"]);

    let mut unset_fb = fb.clone();
    unset_fb.subblocks[0].timestamp2 = vec![0; 6];
    let unstamped = Stamps::of(&[unset_fb, db(70, Days(day, day), &[0x0a, 0x07, 0x00])]);
    assert!(unstamped.matching_instance_dbs.is_empty());

    let json = Stamps::of(&[fb, db(70, Days(day, day), &[0x0a, 0x07, 0x00])]).json();
    assert!(json.get("matching_instance_dbs").is_none(), "{json}");
    assert_eq!(json["conflicts"], serde_json::json!([]));
}
