use super::*;

const KEY: &str = "n\titem\tA\tB\tC\n\
    1\tFB7.IN0\tsonnet,pi\ttruth\tagent\n\
    2\tM 12.1\tagent\tsonnet\t\n\
    3\tDB4.STAT2.STAT5\ttruth\tagent,sonnet,pi\t\n";

const MD: &str = "# Names: which is best?\n\n\
    For each variable put the letter.\n\n\
    1. `FB7.IN0` (BOOL)\n\
    \x20  use: `TEMP3 := IN0;`\n\
    \x20  - A: `StartAuto`\n\
    \x20  - B: `AutoRequest`  // demand from the panel\n\
    \x20  - C: `MotorOn`\n\
    \x20  answer: \n\
    2. `M 12.1` (BOOL)\n\
    \x20  - A: `FanOn`\n\
    \x20  - B: `Fan_Run`\n\
    \x20  answer: \n\
    3. `DB4.STAT2.STAT5` (INT)\n\
    \x20  - A: `VesselNr`\n\
    \x20  - B: `VesselPos`\n\
    \x20  answer: \n";

#[test]
fn the_sheet_joins_the_key_and_the_blind_text() {
    let sheet = AbSheet::parse(KEY, MD).expect("sheet");
    assert_eq!(sheet.items.len(), 3);
    let first = &sheet.items[0];
    assert_eq!(
        (
            first.id.as_str(),
            first.ty.as_str(),
            first.use_line.as_str()
        ),
        ("1", "BOOL", "TEMP3 := IN0;")
    );
    let options: Vec<(&str, &str, &str, Vec<&str>)> = first
        .options
        .iter()
        .map(|o| {
            let labels = o.labels.iter().map(String::as_str).collect();
            (
                o.letter.as_str(),
                o.name.as_str(),
                o.comment.as_str(),
                labels,
            )
        })
        .collect();
    assert_eq!(
        options,
        [
            ("A", "StartAuto", "", vec!["sonnet", "pi"]),
            ("B", "AutoRequest", "demand from the panel", vec!["truth"]),
            ("C", "MotorOn", "", vec!["agent"]),
        ]
    );
    let groups: Vec<(&str, String)> = sheet.items.iter().map(|i| (i.group(), i.block())).collect();
    assert_eq!(
        groups,
        [
            ("FB", "FB7".to_owned()),
            ("symbol", "SYMBOLS".to_owned()),
            ("DB", "DB4".to_owned()),
        ]
    );
}

#[test]
fn a_key_the_text_does_not_match_is_refused() {
    let cases = [
        ("n\titem\tA\n4\tFB1.IN0\tagent\n", "item 4 of the key"),
        ("n\titem\tA\n1\tFB1.IN0\tagent\n", "the key says FB1.IN0"),
    ];
    for (key, error) in cases {
        let got = AbSheet::parse(key, MD).expect_err(key);
        assert!(got.contains(error), "{got}");
    }
}

#[test]
fn choices_read_as_the_tally_reads_them() {
    let cases = [
        ("a", Some(Choice::Letter("A".into()))),
        (" B ", Some(Choice::Letter("B".into()))),
        ("bad", Some(Choice::Bad)),
        ("all_bad", Some(Choice::Bad)),
        ("-", Some(Choice::Bad)),
        ("?", Some(Choice::Unclear)),
        ("IDK", Some(Choice::Unclear)),
        ("", None),
    ];
    for (text, want) in cases {
        assert_eq!(Choice::parse(text), want, "{text:?}");
    }
}

#[test]
fn votes_round_trip_one_line_per_item() {
    let sheet = AbSheet::parse(KEY, MD).expect("sheet");
    let mut votes = Votes::default();
    votes.set_choice("1", Choice::Letter("B".into()));
    votes.set_note("1", "close\tcall\nreally");
    votes.set_choice("3", Choice::Bad);
    let text = votes.to_tsv(&sheet);
    assert_eq!(
        text,
        "id\tchoice\tnote\n1\tB\tclose call really\n2\t\t\n3\tbad\t\n"
    );
    let back = Votes::parse(&text);
    assert_eq!(back.choice("1"), Some(&Choice::Letter("B".into())));
    assert_eq!(back.choice("2"), None);
    assert_eq!(sheet.voted(&back), 2);
    assert_eq!(sheet.first_open(&back), Some(1));
    // the HTML sheet's download and a hand-made file with `n` read alike
    let by_n = Votes::parse("n\tchoice\n2\ta\n");
    assert_eq!(by_n.choice("2"), Some(&Choice::Letter("A".into())));
}

#[test]
fn votes_are_written_whole_and_read_back() {
    let dir = std::env::temp_dir().join(format!("sclbench-ab-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("dir");
    let path = dir.join("votes.tsv");
    let sheet = AbSheet::parse(KEY, MD).expect("sheet");
    assert_eq!(Votes::read(&path), Ok(Votes::default()));
    let mut votes = Votes::default();
    votes.set_choice("2", Choice::Unclear);
    votes.write(&path, &sheet).expect("written");
    assert_eq!(
        Votes::read(&path).expect("read").choice("2"),
        Some(&Choice::Unclear)
    );
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn a_choice_the_item_cannot_have_is_no_vote() {
    let sheet = AbSheet::parse(KEY, MD).expect("sheet");
    // `Z` names no option of item 2, `todo` no choice at all
    for file in ["id\tchoice\n2\tZ\n", "id\tchoice\n2\ttodo\n"] {
        let votes = Votes::parse(file);
        assert_eq!(sheet.items[1].choice(&votes), None, "{file:?}");
        assert_eq!(sheet.voted(&votes), 0, "{file:?}");
        assert_eq!(tally(&sheet, &votes).voted, 0, "{file:?}");
    }
    // with the other two voted on, item 2 is the one still needing a vote
    let votes = Votes::parse("id\tchoice\n1\tA\n2\tZ\n3\tbad\n");
    assert_eq!(
        (
            sheet.voted(&votes),
            sheet.first_open(&votes),
            tally(&sheet, &votes).voted
        ),
        (2, Some(1), 2)
    );
    // a letter the item has is a vote, `bad` and `unclear` are votes
    for file in ["id\tchoice\n2\tA\n", "id\tchoice\n2\tbad\n"] {
        let votes = Votes::parse(file);
        assert_eq!(sheet.voted(&votes), 1, "{file:?}");
    }
}

#[test]
fn a_blank_line_before_the_header_is_skipped() {
    let text = "\n\nkind\titem\tmajority\nvar\tFB1.IN0\tsame\n";
    assert_eq!(tsv::header(text), ["kind", "item", "majority"]);
    assert_eq!(tsv::header("\n \n"), Vec::<String>::new());
    assert_eq!(tsv::header(""), Vec::<String>::new());
    // the key reads its columns the same way with a blank line first
    let sheet = AbSheet::parse(&format!("\n{KEY}"), MD).expect("sheet");
    assert_eq!(sheet.items[0].options[0].labels, ["sonnet", "pi"]);
}

#[test]
fn a_vote_a_failed_write_left_in_memory_is_kept_on_the_next_read() {
    let sheet = AbSheet::parse(KEY, MD).expect("sheet");
    let mut votes = Votes::default();
    votes.set_choice("1", Choice::Letter("B".into()));
    votes.set_note("1", "the panel's");
    let on_disk = Votes::parse("id\tchoice\tnote\n1\tC\twritten by hand\n2\tbad\t\n");
    let merged = on_disk.with_held(&votes);
    assert_eq!(merged.choice("1"), Some(&Choice::Letter("B".into())));
    assert_eq!(merged.note("1"), "the panel's");
    // the file's own votes stay
    assert_eq!(merged.choice("2"), Some(&Choice::Bad));
    assert_eq!(
        merged.to_tsv(&sheet),
        votes.to_tsv(&sheet).replace("2\t\t", "2\tbad\t")
    );
}

#[test]
fn a_key_with_an_item_twice_is_refused() {
    let key = format!("{KEY}2\tM 12.1\tagent\t\n");
    let error = AbSheet::parse(&key, MD).expect_err("duplicate item");
    assert_eq!(error, "item 2 is twice in the key");
}

#[test]
fn the_tally_credits_every_variant_of_the_option_picked() {
    let sheet = AbSheet::parse(KEY, MD).expect("sheet");
    let votes = Votes::parse("id\tchoice\n1\ta\n2\tbad\n3\tB\n");
    let t = tally(&sheet, &votes);
    assert_eq!(
        (t.total, t.voted, t.picked, t.bad, t.unclear, t.shared_votes),
        (3, 3, 2, 1, 0, 2)
    );
    let wins: Vec<(&str, usize, usize, usize)> = t
        .labels
        .iter()
        .map(|l| (l.label.as_str(), l.wins, l.sole, l.shared))
        .collect();
    assert_eq!(
        wins,
        [
            ("truth", 0, 0, 0),
            ("agent", 1, 0, 1),
            ("pi", 2, 0, 2),
            ("sonnet", 2, 0, 2),
        ]
    );
    let groups: Vec<(&str, usize, usize, usize)> = t
        .groups
        .iter()
        .map(|g| (g.group.as_str(), g.items, g.voted, g.bad))
        .collect();
    assert_eq!(
        groups,
        [("FB", 1, 1, 0), ("DB", 1, 1, 0), ("symbol", 1, 1, 1)]
    );
    // a letter the key has no variant for is no vote
    let t = tally(&sheet, &Votes::parse("id\tchoice\n2\tC\n"));
    assert_eq!((t.voted, t.picked), (0, 0));
}
