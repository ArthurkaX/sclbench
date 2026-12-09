use super::*;

fn input(block: &str, file: Option<&str>, needs: &[&str]) -> Input {
    Input {
        block: block.to_owned(),
        file: file.map(str::to_owned),
        needs: needs.iter().map(|n| (*n).to_owned()).collect(),
    }
}

fn site(callee: &str, db: &[InDb], di: &[InDb], passed: &[InDb]) -> CallSite {
    let set = |dbs: &[InDb]| dbs.iter().cloned().collect();
    CallSite {
        callee: match callee {
            "?" => Callee::Indirect,
            name => Callee::Block(name.to_owned()),
        },
        db: set(db),
        di: set(di),
        passed: set(passed),
    }
}

fn word(db: InDb, byte: usize, shown: &str) -> DbReach {
    DbReach {
        db,
        bits: Some(byte * 8..byte * 8 + 16),
        shown: shown.to_owned(),
    }
}

const AT_DB: InDb = InDb::AtEntry(DbRegister::Db);
const AT_DI: InDb = InDb::AtEntry(DbRegister::Di);

/// The readings of `inputs` (`.scl` sources, the others copies) with DB
/// 220 moved; FB3 runs with DB 30, which does not move.
fn readings_of(
    inputs: &[Input],
    codes: &[(&str, Code)],
    computes: bool,
) -> BTreeMap<String, Reading> {
    let codes: BTreeMap<String, Code> = (codes.iter())
        .map(|(b, c)| ((*b).to_owned(), c.clone()))
        .collect();
    let moved = BTreeSet::from([220, 221]);
    let instances = BTreeMap::from([
        ("FB3".to_owned(), vec!["DB30".to_owned()]),
        ("FB4".to_owned(), vec!["DB221".to_owned()]),
    ]);
    let copied = |i: &Input| i.file.is_none();
    let computes_db = |_: &Input| computes;
    readings(&Program {
        inputs,
        copied: &copied,
        codes: &codes,
        moved: &moved,
        instances: &instances,
        computes_db: &computes_db,
    })
}

/// FC5 reads DBW 18 of the DB it is entered with: OB1 opens DB 220 before
/// `UC FC 5` and FC4, which calls FC5 opening nothing, so FC5 reads DB220
/// either way; FC6, which OB1 enters with DB 15 (not moved), reads none.
#[test]
fn a_copy_reads_the_moved_db_its_callers_leave_open() {
    let n = InDb::Number;
    let inputs = [
        input("OB1", None, &["FC4", "FC6", "DB220", "DB15"]),
        input("FC4", None, &["FC5"]),
        input("FC5", None, &[]),
        input("FC6", None, &[]),
    ];
    let ob1 = Code {
        reaches: Vec::new(),
        calls: vec![
            site("FC4", &[n(220)], &[AT_DI], &[]),
            site("FC6", &[n(15)], &[AT_DI], &[]),
        ],
    };
    let fc4 = Code {
        reaches: Vec::new(),
        calls: vec![site("FC5", &[AT_DB], &[AT_DI], &[])],
    };
    let reads = |shown: &str| Code {
        reaches: vec![word(AT_DB, 18, shown)],
        calls: Vec::new(),
    };
    let found = readings_of(
        &inputs,
        &[
            ("OB1", ob1),
            ("FC4", fc4),
            ("FC5", reads("DBW 18")),
            ("FC6", reads("DBW 18")),
        ],
        false,
    );
    let fc5 = &found["FC5"];
    assert_eq!(fc5.comes, BTreeSet::from([220]));
    assert!(!fc5.any);
    assert_eq!(
        fc5.reaches,
        [word(n(220), 18, "DBW 18 in DB220, which OB1 leaves open")]
    );
    assert_eq!(found["FC6"], Reading::default());
}

/// A DB passed for a BLOCK_DB formal, by a copy's call or on from the
/// caller's own formal, comes in through the formal; a source enters each
/// block it names with the moved DBs it names, its instance DBs that move
/// and, computing one, any; an indirect call enters every block.
#[test]
fn a_db_passed_or_named_by_a_source_comes_in() {
    let n = InDb::Number;
    let formal = InDb::Formal("dbp".into());
    let inputs = [
        input("OB1", None, &["FC7"]),
        input("FC7", None, &["FC8"]),
        input("FC8", None, &[]),
        input("FB4", Some("fb4.scl"), &["FC9", "DB220"]),
        input("FC9", None, &[]),
    ];
    let ob1 = Code {
        reaches: Vec::new(),
        calls: vec![site("FC7", &[], &[], &[n(220)])],
    };
    let fc7 = Code {
        reaches: Vec::new(),
        calls: vec![site("FC8", &[], &[], std::slice::from_ref(&formal))],
    };
    let through = Code {
        reaches: vec![word(formal.clone(), 2, "DBW 2")],
        calls: Vec::new(),
    };
    let fc9 = Code {
        reaches: vec![word(AT_DB, 4, "DBW 4")],
        calls: Vec::new(),
    };
    let codes = [("OB1", ob1), ("FC7", fc7), ("FC8", through), ("FC9", fc9)];
    let found = readings_of(&inputs, &codes, true);
    assert_eq!(
        found["FC8"].reaches,
        [word(
            n(220),
            2,
            "DBW 2 through #dbp in DB220, which OB1 passes"
        )]
    );
    let fc9 = &found["FC9"];
    assert_eq!(fc9.comes, BTreeSet::from([220, 221]));
    assert!(fc9.any);
    let shown: Vec<&str> = fc9.reaches.iter().map(|r| r.shown.as_str()).collect();
    assert_eq!(
        shown,
        [
            "DBW 4 in DB220, which FB4 names and may leave open",
            "DBW 4 in DB221, which FB4 runs with as its instance",
            "DBW 4 in the DB FB4 opens with WORD_TO_BLOCK_DB",
        ]
    );
    // an indirect call opening a DB the code does not show: any block
    let inputs = [input("OB1", None, &[]), input("FC9", None, &[])];
    let ob1 = Code {
        reaches: Vec::new(),
        calls: vec![site("?", &[InDb::NotKnown], &[], &[])],
    };
    let fc9 = Code {
        reaches: vec![word(AT_DB, 4, "DBW 4")],
        calls: Vec::new(),
    };
    let found = readings_of(&inputs, &[("OB1", ob1), ("FC9", fc9)], false);
    assert!(found["FC9"].any);
    assert_eq!(
        found["FC9"].reaches,
        [word(
            InDb::NotKnown,
            4,
            "DBW 4 in the DB OB1 opens, which its code does not show"
        )]
    );
}

/// A source opens DI only through a call: `CALL FB 3, DB 30` enters FB3
/// with its instance, a multi-instance with the source's own; it never
/// leaves a global DB it names there (SCL has no `OPN DI`). FB3, named
/// by OB2 naming DB220 and computing a DB, reads with an absolute `DIW 6`
/// only an instance of its own, none moving; FB4's own DB221 moves.
#[test]
fn a_source_enters_an_fb_with_instances_alone_in_di() {
    let inputs = [
        input("OB2", Some("ob2.scl"), &["FB3", "FB4", "DB220", "DB30"]),
        input("FB3", None, &[]),
        input("FB4", None, &[]),
    ];
    let fb = || Code {
        reaches: vec![word(AT_DI, 6, "DIW 6")],
        calls: Vec::new(),
    };
    let found = readings_of(&inputs, &[("FB3", fb()), ("FB4", fb())], true);
    assert_eq!(found["FB3"].reaches, []);
    assert!(!found["FB3"].any);
    let shown: Vec<&str> = (found["FB4"].reaches.iter())
        .map(|r| r.shown.as_str())
        .collect();
    assert_eq!(shown, ["DIW 6 in DB221, which OB2 calls FB4 with"]);
}

/// A DB runs no code: DB31, a source naming FB3 as its instance, enters
/// FB3 with nothing, whatever comes to DB31 from OB1 naming it (holdout
/// D: FB205 refused for DB220 through its instance DB221).
#[test]
fn a_db_enters_no_block() {
    let n = InDb::Number;
    let inputs = [
        input("OB1", None, &["DB31", "DB220"]),
        input("DB31", Some("db31.awl"), &["FB3"]),
        input("FB3", None, &[]),
    ];
    let ob1 = Code {
        reaches: Vec::new(),
        calls: vec![site("FC9", &[n(220)], &[n(220)], &[])],
    };
    let fb3 = Code {
        reaches: vec![word(AT_DI, 6, "DIW 6"), word(AT_DB, 8, "DBW 8")],
        calls: Vec::new(),
    };
    let found = readings_of(&inputs, &[("OB1", ob1), ("FB3", fb3)], true);
    assert_eq!(found["FB3"].reaches, []);
    assert!(!found["FB3"].any);
}
