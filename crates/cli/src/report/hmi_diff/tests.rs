use super::*;
use crate::hmi::diff::{
    AlarmDiff, AlarmRow, AlarmTextDiff, Alike, ConnectionDiff, EventDiff, EventRow, FileSummary,
    LanguageDiff, NotCompared, NotUnderstoodRow, ScreenDiff, ScreenFieldDiff, TagDiff, TagRow,
    TextListDiff,
};

fn empty_report() -> Report {
    Report {
        a: FileSummary {
            path: "/secret/dir/panel_a.hmi".to_owned(),
            format: "hmi-project",
            format_text: "WinCC flexible .hmi project".to_owned(),
            device: Some("OP277".to_owned()),
        },
        b: FileSummary {
            path: "C:\\Customer\\Secret\\panel_b.psb".to_owned(),
            format: "psb",
            format_text: "ProSave .psb backup".to_owned(),
            device: Some("OP277".to_owned()),
        },
        alike: Alike {
            tags_a: 10,
            tags_b: 10,
            tags_in_both: 10,
            tags_paired: 10,
            tags_renamed: 0,
            different_projects: false,
        },
        tags: TagDiff {
            in_both: 10,
            exact: 10,
            renamed: 0,
            only_a: 0,
            only_b: 0,
            internal_only_a: 0,
            internal_only_b: 0,
            address_differs: 0,
            type_differs: 0,
            connection_differs: 0,
            not_understood_a: 0,
            not_understood_b: 0,
            renamed_rows: Vec::new(),
            only_a_rows: Vec::new(),
            only_b_rows: Vec::new(),
            internal_only_a_rows: Vec::new(),
            internal_only_b_rows: Vec::new(),
            address_rows: Vec::new(),
            type_rows: Vec::new(),
            connection_rows: Vec::new(),
        },
        alarms: AlarmDiff {
            in_both: 4,
            only_a: 0,
            only_b: 0,
            trigger_differs: 0,
            acknowledge_differs: 0,
            text_differs: 0,
            spaces_only: 0,
            not_understood_a: 0,
            not_understood_b: 0,
            only_a_rows: Vec::new(),
            only_b_rows: Vec::new(),
            trigger_rows: Vec::new(),
            acknowledge_rows: Vec::new(),
            text_rows: Vec::new(),
            spaces_only_rows: Vec::new(),
        },
        text_lists: TextListDiff {
            a_count: 2,
            b_count: 2,
            same: 2,
            probably: 0,
            not_paired: 0,
            only_a: 0,
            only_b: 0,
            only_in_project: 0,
            repeated: 0,
            entries_differ: 0,
            not_understood_a: 0,
            not_understood_b: 0,
            same_rows: Vec::new(),
            probably_rows: Vec::new(),
            not_paired_a_rows: Vec::new(),
            not_paired_b_rows: Vec::new(),
            only_a_rows: Vec::new(),
            only_b_rows: Vec::new(),
            only_in_project_rows: Vec::new(),
            differ_rows: Vec::new(),
        },
        languages: LanguageDiff {
            in_both: 2,
            only_a: 0,
            only_b: 0,
            name_differs: 0,
            only_a_rows: Vec::new(),
            only_b_rows: Vec::new(),
            differ_rows: Vec::new(),
        },
        connections: ConnectionDiff {
            in_both: 1,
            only_a: 0,
            only_b: 0,
            differs: 0,
            only_a_rows: Vec::new(),
            only_b_rows: Vec::new(),
            differ_rows: Vec::new(),
        },
        screens: Some(ScreenDiff {
            in_both: 3,
            only_a: 0,
            only_b: 0,
            differs: 0,
            only_a_rows: Vec::new(),
            only_b_rows: Vec::new(),
            differ_rows: Vec::new(),
            pairs: Vec::new(),
            widgets_paired_in_order: 0,
            widget_pairs: Vec::new(),
        }),
        events: Some(EventDiff {
            in_both: 5,
            only_a: 0,
            only_b: 0,
            differs: 0,
            rows: Vec::new(),
            unread_a: 0,
            unread_b: 0,
            unread_sections: Default::default(),
        }),
        limits: None,
        recipes: None,
        explanations: Vec::new(),
        not_compared: Vec::new(),
        not_understood: Vec::new(),
        differs: false,
        exit_code: 0,
    }
}

fn meta(name: &str, size_bytes: u64, sha256: &str) -> FileMeta {
    FileMeta {
        name: name.to_owned(),
        size_bytes,
        sha256: sha256.to_owned(),
    }
}

#[test]
fn equal_report_with_not_compared_does_not_say_equal() {
    let mut r = empty_report();
    r.not_compared.push(NotCompared {
        what: "recipes, pictures".to_owned(),
        only_in: Some("B"),
        sections: vec!["recipes"],
    });
    let html = render(
        &r,
        &meta("/secret/dir/panel_a.hmi", 1024, "aaa"),
        &meta("C:\\dir\\panel_b.psb", 2048, "bbb"),
        "2026-12-31",
    );
    let (verdict, cls) = verdict_sentence(&r);
    assert_eq!(cls, "has-gap");
    assert!(
        !verdict.to_ascii_lowercase().contains("equal"),
        "verdict must not say equal when items were not compared: {verdict}"
    );
    assert!(
        html.contains("No difference was found in what was compared, but 1 item was not compared.")
    );
    // Not compared appears before Tags section
    let nc_pos = html
        .find("id=\"not-compared\"")
        .expect("not-compared section");
    let tags_pos = html.find("id=\"tags\"").expect("tags section");
    assert!(nc_pos < tags_pos, "not compared must be near the top");
    // No full paths leaked
    assert!(!html.contains("/secret/dir/"));
    assert!(!html.contains("C:\\dir\\"));
    assert!(html.contains("panel_a.hmi"));
    assert!(html.contains("panel_b.psb"));
}

#[test]
fn clean_equal_report_says_equal_and_sections_are_one_line() {
    let r = empty_report();
    let (verdict, cls) = verdict_sentence(&r);
    assert_eq!(cls, "is-equal");
    assert!(verdict.contains("equal"));
    let html = render(
        &r,
        &meta("a.fwx", 10, "111"),
        &meta("b.fwx", 10, "222"),
        "2026-12-31",
    );
    assert!(html.contains("class=\"sec-ok\""));
    assert!(html.contains("No differences (10 in both)."));
    assert!(!html.contains("http://"));
    assert!(!html.contains("https://"));
}

#[test]
fn escapes_untrusted_text_in_all_sections() {
    let mut r = empty_report();
    r.differs = true;
    r.exit_code = 1;
    r.tags.only_a = 1;
    r.tags.only_a_rows.push(TagRow {
        name: "<script>alert(1)</script>".to_owned(),
        address: "DB1.DBW0".to_owned(),
        type_text: "Int & <Word>".to_owned(),
        connection: Some("PLC\"1".to_owned()),
        internal: false,
    });
    r.alarms.text_differs = 1;
    r.alarms.text_rows.push(AlarmTextDiff {
        number: 7,
        lcid: Some(0x0409),
        language: "en-US".to_owned(),
        a: Some("Stop <now> & wait".to_owned()),
        b: Some("Start 'now' & go".to_owned()),
    });
    r.alarms.only_b = 1;
    r.alarms.only_b_rows.push(AlarmRow {
        number: 8,
        trigger: Some("M0.0".to_owned()),
        acknowledge: None,
        texts: Vec::new(),
    });
    r.screens.as_mut().unwrap().differs = 1;
    r.screens
        .as_mut()
        .unwrap()
        .differ_rows
        .push(ScreenFieldDiff {
            number: Some(1),
            name: "Main <1>".to_owned(),
            fields: vec![FieldPair {
                name: "caption".to_owned(),
                a: "Old & \"bad\"".to_owned(),
                b: "New & 'ok'".to_owned(),
            }],
        });
    r.events.as_mut().unwrap().differs = 1;
    r.events.as_mut().unwrap().rows.push(EventRow {
        screen: Some("1 Main".to_owned()),
        key: "F1".to_owned(),
        trigger: "press".to_owned(),
        a: Some("SetBit(<a>)".to_owned()),
        b: Some("ResetBit(<b>)".to_owned()),
    });
    r.not_compared.push(NotCompared {
        what: "unsafe <tag> & \"q\"".to_owned(),
        only_in: None,
        sections: vec!["screens"],
    });
    r.not_understood.push(NotUnderstoodRow {
        side: "A",
        kind: "record",
        number: Some(9),
        name: Some("<b>x</b>".to_owned()),
        section: Some("SEC&1".to_owned()),
        reason: "bad <reason>".to_owned(),
    });

    let html = render(
        &r,
        &meta("<a&1>.hmi", 100, "abc"),
        &meta("\"b\".psb", 200, "def"),
        "2026-12-31",
    );
    assert!(!html.contains("<script>alert(1)</script>"));
    assert!(html.contains("&lt;script&gt;alert(1)&lt;/script&gt;"));
    assert!(html.contains("&lt;a&amp;1&gt;.hmi"));
    assert!(html.contains("&quot;b&quot;.psb"));
    assert!(html.contains("Stop <mark class=\"chg-a\">") || html.contains("chg-a"));
    assert!(html.contains("unsafe &lt;tag&gt; &amp; &quot;q&quot;"));
    assert!(html.contains("&lt;b&gt;x&lt;/b&gt;"));
    assert!(html.contains("Differences were found in what was compared"));
    // Print CSS removes height and overflow limits
    assert!(html.contains("max-height: none !important;"));
    assert!(html.contains("overflow: visible !important;"));
}

#[test]
fn write_new_refuses_existing_file() {
    let dir = std::env::temp_dir().join(format!("sclbench-hmi-html-test-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join("out.html");
    std::fs::write(&path, "original").expect("seed file");

    let r = empty_report();
    let err = write_new(&path, &r, &meta("a.fwx", 1, "x"), &meta("b.fwx", 1, "y"))
        .expect_err("existing file must be refused");
    assert!(err.message().contains("already exists"));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "original");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn diff_bounds_handles_utf8_and_highlights_middle() {
    let (p, ae, be) = diff_bounds("Größe 12 °C", "Größe 14 °C");
    assert_eq!(&"Größe 12 °C"[p..ae], "2");
    assert_eq!(&"Größe 14 °C"[p..be], "4");
}

#[test]
fn a_blank_added_on_one_side_marks_only_that_blank() {
    let (mut left, mut right) = (String::new(), String::new());
    render_marked_pair_left(&mut left, "Bags:", "Bags: ");
    render_marked_pair_right(&mut right, "Bags:", "Bags: ");
    assert_eq!(left, "Bags:");
    assert_eq!(right, "Bags:<mark class=\"chg-b\">·</mark>");
}
