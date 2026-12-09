use super::*;

fn var(item: &str) -> ItemKey {
    ItemKey::new(Kind::Var, item)
}

fn entry(shown: &str, proposed: &str) -> Entry {
    Entry {
        ty: "INT".into(),
        shown: shown.into(),
        proposed: proposed.into(),
        comment: String::new(),
    }
}

fn store(rows: &[(ItemKey, &str, &str)]) -> StoreNames {
    let mut out = StoreNames::default();
    for (key, shown, proposed) in rows {
        out.insert(key.clone(), entry(shown, proposed));
    }
    out
}

const VERDICTS: &str = "kind\titem\ttruth\tproposed\tmajority\n\
    var\tFB1.IN0\tStart\tGo\tclose\n\
    var\tFB1.IN1\tStop\tHalt\twrong\n\
    var\tFB1.STAT0\tTmp\tX\tnone\n\
    block\tFB 1\tMotor\tDrive\tsame\n\
    var\tFB1.IN2\tA\tB\tmaybe\n\
    bogus\tFB1.IN2\tA\tB\tsame\n";

#[test]
fn kinds_follow_the_address() {
    let cases = [
        ("FB 10", Kind::Block),
        ("DB120", Kind::Block),
        ("UDT 3", Kind::Block),
        ("I 1.0", Kind::Io),
        ("PIW 256", Kind::Io),
        ("QB 4", Kind::Io),
        ("M 10.3", Kind::Symbol),
        ("MW 20", Kind::Symbol),
        ("T 5", Kind::Symbol),
        // `AW` is no IO of the script's list
        ("AW 10", Kind::Symbol),
    ];
    for (address, kind) in cases {
        assert_eq!(Kind::of_address(address), kind, "{address}");
    }
}

#[test]
fn a_truth_without_a_name_of_its_own_is_none() {
    let cases = [
        (var("FB1.IN0"), "", true),
        (var("FB1.IN0"), "IN0", true),
        (var("FB1.STAT2.STAT3"), "Valve.STAT3", true),
        (var("FB1.IN0"), "Start", false),
        (ItemKey::new(Kind::Symbol, "M 200.0"), "M200.0", true),
        (ItemKey::new(Kind::Symbol, "M 200.0"), "AreaM200_0", true),
        (ItemKey::new(Kind::Symbol, "M 200.0"), "PumpOn", false),
        (ItemKey::new(Kind::Block, "DB 5"), "DB 5", true),
    ];
    for (key, shown, none) in cases {
        assert_eq!(has_no_name(&key, shown), none, "{key:?} {shown}");
    }
}

#[test]
fn verdicts_read_the_majority_and_skip_what_they_do_not_know() {
    let mut verdicts = Verdicts::default();
    let skipped = verdicts.add_tsv(VERDICTS);
    assert_eq!(skipped.len(), 2, "{skipped:?}");
    assert!(skipped[0].contains("maybe") && skipped[1].contains("bogus"));
    let cases = [
        (
            var("FB1.IN0"),
            "Start",
            "Go",
            Outcome::Judged(Verdict::Close),
        ),
        (
            var("FB1.IN0"),
            "Start",
            "START",
            Outcome::Judged(Verdict::Same),
        ),
        (var("FB1.IN0"), "Start", "Begin", Outcome::Unjudged),
        (var("FB1.IN0"), "Start", "", Outcome::Unnamed),
        (
            var("FB1.IN1"),
            "Stop",
            "Halt",
            Outcome::Judged(Verdict::Wrong),
        ),
        // the judges said the truth has no name, whatever was proposed
        (var("FB1.STAT0"), "Tmp", "Y", Outcome::NoTruth),
        (var("FB1.STAT1"), "STAT1", "Y", Outcome::NoTruth),
        (
            ItemKey::new(Kind::Block, "FB 1"),
            "Motor",
            "Drive",
            Outcome::Judged(Verdict::Same),
        ),
    ];
    for (key, truth, proposed, want) in cases {
        assert_eq!(verdicts.outcome(&key, truth, proposed), want, "{proposed}");
    }
    // a second file adds to the first; the older column name reads too
    verdicts.add_tsv("kind\titem\ttruth\tproposed\tverdict\nvar\tFB1.IN0\tStart\tBegin\twrong\n");
    assert_eq!(
        verdicts.outcome(&var("FB1.IN0"), "Start", "Begin"),
        Outcome::Judged(Verdict::Wrong)
    );
}

fn project() -> (StoreNames, StoreNames, StoreNames) {
    let truth = store(&[
        (var("FB1.IN0"), "Start", ""),
        (var("FB1.IN1"), "Stop", ""),
        (var("FB1.STAT0"), "Tmp", ""),
        (var("FB1.STAT1"), "STAT1", ""),
        (var("FB2.IN0"), "Speed", ""),
        (ItemKey::new(Kind::Block, "FB 1"), "Motor", ""),
    ]);
    let a = store(&[
        (var("FB1.IN0"), "IN0", "Go"),
        (var("FB1.IN1"), "IN1", "Halt"),
        (var("FB1.STAT0"), "STAT0", "X"),
        (var("FB1.STAT1"), "STAT1", "Y"),
        (var("FB2.IN0"), "IN0", "speed"),
        (ItemKey::new(Kind::Block, "FB 1"), "FB 1", "Drive"),
        // an item the truth lacks is not counted against it
        (var("FB9.IN0"), "IN0", "Extra"),
    ]);
    let b = store(&[
        (var("FB1.IN0"), "IN0", "Go"),
        (var("FB1.IN1"), "IN1", ""),
        (var("FB2.IN0"), "IN0", "Rate"),
    ]);
    (truth, a, b)
}

#[test]
fn a_tally_counts_as_the_script_does() {
    let (truth, a, b) = project();
    let mut verdicts = Verdicts::default();
    verdicts.add_tsv(VERDICTS);
    let cases = [
        (
            &a,
            Some(&truth),
            Tally {
                items: 4,
                named: 4,
                same: 2,
                close: 1,
                wrong: 1,
                unjudged: 0,
            },
        ),
        (
            &b,
            Some(&truth),
            Tally {
                items: 3,
                named: 2,
                same: 0,
                close: 1,
                wrong: 0,
                unjudged: 1,
            },
        ),
        // without a truth only the names are counted
        (
            &b,
            None,
            Tally {
                items: 3,
                named: 2,
                ..Tally::default()
            },
        ),
    ];
    for (variant, truth, want) in cases {
        assert_eq!(tally(variant, truth, &verdicts), want);
    }
}

#[test]
fn rows_of_a_block_pair_the_variants_item_by_item() {
    let (truth, a, b) = project();
    let mut verdicts = Verdicts::default();
    verdicts.add_tsv(VERDICTS);
    let variants = [&truth, &a, &b];
    let rows = compare_rows(
        &variants,
        Some(0),
        &verdicts,
        Scope::Block("fb 1"),
        RowFilter::default(),
    );
    let items: Vec<&str> = rows.iter().map(|r| r.key.item.as_str()).collect();
    assert_eq!(items, ["FB1.IN0", "FB1.IN1", "FB1.STAT0", "FB1.STAT1"]);
    let first = &rows[0];
    assert_eq!(first.truth, Some(("Start".to_owned(), true)));
    assert_eq!(first.cells.len(), 2);
    assert_eq!(first.cells[0].name, "Go");
    assert_eq!(
        first.cells[0].outcome,
        Some(Outcome::Judged(Verdict::Close))
    );
    // b has no FB1.STAT0: an empty cell, no verdict
    assert_eq!(rows[2].cells[1].name, "");
    assert_eq!(rows[2].cells[1].outcome, None);
    assert_eq!(rows[3].truth, Some(("STAT1".to_owned(), false)));
}

#[test]
fn filters_keep_rows_that_differ_or_are_wrong() {
    let (truth, a, b) = project();
    let mut verdicts = Verdicts::default();
    verdicts.add_tsv(VERDICTS);
    let variants = [&truth, &a, &b];
    let items = |truth: Option<usize>, scope: Scope<'_>, filter: RowFilter| {
        compare_rows(&variants, truth, &verdicts, scope, filter)
            .into_iter()
            .map(|r| r.key.item)
            .collect::<Vec<_>>()
    };
    let differing = RowFilter {
        differing: true,
        wrong: false,
    };
    let wrong = RowFilter {
        differing: false,
        wrong: true,
    };
    // FB1.IN0: Go, Go against Start differs; without the truth it does not
    assert_eq!(
        items(Some(0), Scope::Block("FB1"), differing),
        ["FB1.IN0", "FB1.IN1", "FB1.STAT0", "FB1.STAT1"]
    );
    let without_truth: Vec<String> =
        compare_rows(&[&a, &b], None, &verdicts, Scope::Block("FB1"), differing)
            .into_iter()
            .map(|r| r.key.item)
            .collect();
    assert_eq!(without_truth, ["FB1.IN1", "FB1.STAT0", "FB1.STAT1"]);
    assert_eq!(items(Some(0), Scope::Block("FB1"), wrong), ["FB1.IN1"]);
    // FB2.IN0: speed is the truth case aside, Rate differs
    assert_eq!(items(Some(0), Scope::Block("FB2"), differing), ["FB2.IN0"]);
    assert_eq!(
        items(Some(0), Scope::Symbols, RowFilter::default()),
        ["FB 1"]
    );
    // the truth's order first, then what only a variant has
    assert_eq!(
        items(Some(0), Scope::Block("FB9"), RowFilter::default()),
        ["FB9.IN0"]
    );
}

/// An accepted name counts as the variant's; a STRUCT member under a named
/// parent, or a name the project declares itself, is none.
#[test]
fn the_layer_s_name_is_told_from_the_declared_one() {
    let cases = [
        ("IN0", "IN0", None),
        ("IN0", "RunEnable", Some("RunEnable")),
        ("STAT2.STAT7", "Cfg.STAT7", None),
        ("STAT2.STAT7", "Cfg.Speed", Some("Speed")),
        ("Enable", "Enable", None),
        ("M 1.0", "M 1.0", None),
    ];
    for (declared, shown, want) in cases {
        assert_eq!(given_name(declared, shown), want, "{declared} {shown}");
    }
}
