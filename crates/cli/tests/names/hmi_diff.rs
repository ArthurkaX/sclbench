//! `sclbench hmi diff A B`: reads a synthetic `.hmi` project database and
//! synthetic PDATA.FWX panels, prints counts first, JSON complete, and
//! returns the compare exit codes without writing anything.

#[path = "../common/mod.rs"]
mod common;

use common::{Ran, panel_bytes, sclbench, store};
use std::fs;

fn json(r: Ran) -> (i32, serde_json::Value) {
    let value = serde_json::from_str(&r.out).unwrap_or_else(|e| panic!("{e}: {}", r.out));
    (r.code, value)
}

#[test]
fn a_file_with_itself_shows_nothing_differs_for_each_format() {
    let (dir, _) = store("hmi-diff-self");
    let files = dir.join("files");
    fs::create_dir_all(&files).unwrap();
    let hmi = files.join("PROJECT_1.hmi");
    fs::write(
        &hmi,
        sclbench_hmi::wincc::sample::project_with_alarms_and_text_lists(),
    )
    .unwrap();
    let fwx = files.join("panel.fwx");
    fs::write(&fwx, panel_bytes("PanelOne", false)).unwrap();
    for file in [&hmi, &fwx] {
        let out = sclbench(&[
            "hmi".as_ref(),
            "diff".as_ref(),
            file.as_os_str(),
            file.as_os_str(),
        ]);
        assert_eq!(out.code, 0, "{}{}", out.out, out.err);
        assert!(out.out.starts_with("A: "), "{}", out.out);
        assert!(out.out.contains("tags in both"), "{}", out.out);
        let (_, value) = json(sclbench(&[
            "hmi".as_ref(),
            "diff".as_ref(),
            file.as_os_str(),
            file.as_os_str(),
            "--json".as_ref(),
        ]));
        assert_eq!(value["differs"], false);
        assert_eq!(value["exit_code"], 0);
    }
    // The invented database has rows the reader does not understand; they
    // are listed, with their reasons, and still do not make it differ.
    let (_, value) = json(sclbench(&[
        "hmi".as_ref(),
        "diff".as_ref(),
        hmi.as_os_str(),
        hmi.as_os_str(),
        "--json".as_ref(),
    ]));
    assert!(!value["not_understood"].as_array().unwrap().is_empty());
    for row in value["not_understood"].as_array().unwrap() {
        assert!(row["reason"].as_str().is_some_and(|r| !r.is_empty()));
    }
}

#[test]
fn a_project_against_a_panel_reports_differences_and_what_is_not_compared() {
    let (dir, _) = store("hmi-diff-pair");
    let files = dir.join("files");
    fs::create_dir_all(&files).unwrap();
    let hmi = files.join("PROJECT_1.hmi");
    fs::write(
        &hmi,
        sclbench_hmi::wincc::sample::project_with_alarms_and_text_lists(),
    )
    .unwrap();
    let fwx = files.join("panel.fwx");
    fs::write(&fwx, panel_bytes("PanelOne", false)).unwrap();
    let before = fs::read(&hmi).unwrap();
    let ran = sclbench(&[
        "hmi".as_ref(),
        "diff".as_ref(),
        hmi.as_os_str(),
        fwx.as_os_str(),
    ]);
    assert_eq!(ran.code, 1, "{}{}", ran.out, ran.err);
    assert!(ran.out.contains("Tags: "), "{}", ran.out);
    assert!(ran.out.contains("Alarms: "), "{}", ran.out);
    assert!(ran.out.contains("Text lists: "), "{}", ran.out);
    assert!(ran.out.contains("Screens: "), "{}", ran.out);
    assert!(ran.out.contains("Keys and buttons: "), "{}", ran.out);
    assert!(ran.out.contains("Limits: "), "{}", ran.out);
    assert!(ran.out.contains("not compared:"), "{}", ran.out);
    assert!(ran.out.contains("only in"), "{}", ran.out);
    let (code, value) = json(sclbench(&[
        "hmi".as_ref(),
        "diff".as_ref(),
        hmi.as_os_str(),
        fwx.as_os_str(),
        "--json".as_ref(),
    ]));
    assert_eq!(code, 1);
    assert_eq!(value["differs"], true);
    assert_eq!(value["exit_code"], 1);
    assert_eq!(value["a"]["format"], "hmi-project");
    assert_eq!(value["b"]["format"], "fwx");
    assert_eq!(value["b"]["device"], "PanelOne");
    assert!(value["screens"].is_object());
    assert!(value["events"].is_object());
    assert!(value["limits"].is_object());
    assert!(value["recipes"].is_null());
    assert!(value["explanations"].is_array());
    let not_compared = value["not_compared"].as_array().unwrap();
    assert!(
        not_compared.iter().any(|row| {
            row["sections"]
                .as_array()
                .unwrap()
                .iter()
                .any(|key| matches!(key.as_str(), Some("screens" | "events" | "limits")))
        }),
        "{not_compared:?}"
    );
    assert!(
        not_compared
            .iter()
            .all(|row| row["what"].as_str().is_some_and(|what| !what.is_empty()))
    );
    assert_eq!(fs::read(&hmi).unwrap(), before);
    // --all prints the same counts and no cut notice when the section is short.
    let all = sclbench(&[
        "hmi".as_ref(),
        "diff".as_ref(),
        hmi.as_os_str(),
        fwx.as_os_str(),
        "--all".as_ref(),
    ]);
    assert_eq!(all.code, 1);
    assert!(!all.out.contains("more (--all)"), "{}", all.out);
}

#[test]
fn two_panels_compare_screens_limits_and_recipes_too() {
    let (dir, _) = store("hmi-diff-panels");
    let files = dir.join("files");
    fs::create_dir_all(&files).unwrap();
    let one = files.join("one.fwx");
    let two = files.join("two.fwx");
    fs::write(&one, panel_bytes("PanelOne", false)).unwrap();
    fs::write(&two, panel_bytes("PanelTwo", true)).unwrap();
    let ran = sclbench(&[
        "hmi".as_ref(),
        "diff".as_ref(),
        one.as_os_str(),
        two.as_os_str(),
        "--json".as_ref(),
    ]);
    let (code, value) = json(ran);
    assert_eq!(code, 1);
    assert!(value["screens"].is_object());
    assert!(value["limits"].is_object());
    assert!(value["recipes"].is_object());
    assert!(
        value["not_compared"]
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row["only_in"].is_null())
    );
}
