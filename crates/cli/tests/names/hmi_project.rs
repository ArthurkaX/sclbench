//! A kept WinCC flexible `.hmi` project database in a `.sclb`: storage,
//! listing, receipt hash and counts, direct-versus-kept show, status and
//! HTML report, name and kind rules, and other commands naming it as kept.
//! Every byte, name and text here is synthetic and invented.

#[path = "../common/mod.rs"]
mod common;

use common::{Ran, panel_bytes, sclbench, store};
use std::{
    fs,
    path::{Path, PathBuf},
};

fn ok(r: Ran) -> String {
    assert_eq!(r.code, 0, "{}{}", r.out, r.err);
    r.out
}

fn json(r: Ran) -> serde_json::Value {
    assert_eq!(r.code, 0, "{}{}", r.out, r.err);
    serde_json::from_str(&r.out).unwrap_or_else(|e| panic!("{e}: {}", r.out))
}

fn write_file(dir: &Path, name: &str, bytes: &[u8]) -> PathBuf {
    let files = dir.join("files");
    fs::create_dir_all(&files).unwrap();
    let path = files.join(name);
    fs::write(&path, bytes).unwrap();
    path
}

fn sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let mut hash = Sha256::new();
    hash.update(bytes);
    format!("{:x}", hash.finalize())
}

fn project_bytes() -> Vec<u8> {
    sclbench_hmi::wincc::sample::project_with_alarms_and_text_lists()
}

/// A kept `.hmi` project database is stored whole, listed with format,
/// size, SHA-256 and project counts, and shown from the store exactly as
/// the file itself; status and the HTML report name it properly.
#[test]
fn hmi_project_is_kept_listed_and_shown_like_the_file() {
    let (dir, store) = store("hmi-project");
    let bytes = project_bytes();
    let hmi = write_file(&dir, "PROJECT_1.hmi", &bytes);
    let fwx = write_file(&dir, "panel_one.fwx", &panel_bytes("PanelOne", false));
    let out = ok(sclbench(&[
        "hmi".as_ref(),
        "add".as_ref(),
        store.as_os_str(),
        hmi.as_os_str(),
        fwx.as_os_str(),
    ]));
    let hash = sha256(&bytes);
    assert!(
        out.contains(&format!("format hmi-project\tsha256 {hash}")),
        "{out}"
    );
    assert!(
        out.contains(
            "tags 5 (1 with comments), alarms 4, text lists 1, not understood 5, warnings 0"
        ),
        "{out}"
    );
    assert!(
        out.contains("user administration")
            && out.contains("passwords")
            && out.contains("share the .sclb"),
        "{out}"
    );
    let receipt = json(sclbench(&[
        "hmi".as_ref(),
        "add".as_ref(),
        store.as_os_str(),
        hmi.as_os_str(),
        "--replace".as_ref(),
        "--json".as_ref(),
    ]));
    assert_eq!(receipt["replaced"], 1, "{receipt}");
    let added = &receipt["panels"][0];
    assert_eq!(added["format"], "hmi-project", "{receipt}");
    assert_eq!(added["sha256"], hash, "{receipt}");
    assert_eq!(added["tags"], 5);
    assert_eq!(added["tags_with_comments"], 1);
    assert_eq!(added["alarms"], 4);
    assert_eq!(added["text_lists"], 1);
    assert_eq!(added["not_understood"], 5);
    assert_eq!(added["warnings"], 0);
    assert!(added.get("connections").is_none(), "{receipt}");
    assert!(
        receipt["notice"]
            .as_str()
            .unwrap()
            .contains("user administration")
            && receipt["notice"].as_str().unwrap().contains("passwords"),
        "{receipt}"
    );
    let listed = json(sclbench(&[
        "hmi".as_ref(),
        "list".as_ref(),
        store.as_os_str(),
        "--json".as_ref(),
    ]));
    assert_eq!(listed["count"], 2, "{listed}");
    let kept = listed["panels"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == "PROJECT_1.hmi")
        .unwrap();
    assert_eq!(kept["format"], "hmi-project");
    assert_eq!(kept["bytes"], bytes.len());
    assert_eq!(kept["sha256"], hash);
    assert_eq!(kept["tags"], 5);
    assert_eq!(kept["tags_with_comments"], 1);
    assert_eq!(kept["alarms"], 4);
    assert_eq!(kept["text_lists"], 1);
    assert_eq!(kept["not_understood"], 5);
    assert_eq!(kept["warnings"], 0);
    assert!(kept.get("connections").is_none(), "{kept}");
    let fwx_kept = listed["panels"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == "panel_one.fwx")
        .unwrap();
    assert_eq!(fwx_kept["format"], "hmi-panel");
    assert_eq!(fwx_kept["sha256"], sha256(&panel_bytes("PanelOne", false)));
    let list_text = ok(sclbench(&[
        "hmi".as_ref(),
        "list".as_ref(),
        store.as_os_str(),
    ]));
    assert!(
        list_text.contains("PROJECT_1.hmi")
            && list_text.contains("hmi-project")
            && list_text.contains(&hash),
        "{list_text}"
    );
    assert!(
        list_text.contains("panel_one.fwx") && list_text.contains("hmi-panel"),
        "{list_text}"
    );

    let direct = json(sclbench(&[
        "hmi".as_ref(),
        "show".as_ref(),
        hmi.as_os_str(),
        "--json".as_ref(),
    ]));
    let from_store = json(sclbench(&[
        "hmi".as_ref(),
        "show".as_ref(),
        store.as_os_str(),
        "--panel".as_ref(),
        "PROJECT_1.hmi".as_ref(),
        "--json".as_ref(),
    ]));
    assert_eq!(direct, from_store);
    let text = ok(sclbench(&[
        "hmi".as_ref(),
        "show".as_ref(),
        store.as_os_str(),
        "--panel".as_ref(),
        "PROJECT_1.hmi".as_ref(),
    ]));
    assert!(
        text.contains("WinCC flexible .hmi project database"),
        "{text}"
    );

    let status = json(sclbench(&[
        "status".as_ref(),
        store.as_os_str(),
        "--json".as_ref(),
    ]));
    assert_eq!(status["panel_count"], 2, "{status}");
    let panel = status["panels"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == "PROJECT_1.hmi")
        .unwrap();
    assert_eq!(panel["format"], "hmi-project");
    assert_eq!(panel["tags"], 5);
    assert_eq!(panel["alarms"], 4);
    assert_eq!(panel["text_lists"], 1);
    assert!(
        panel.get("device").is_none() && panel.get("connections").is_none(),
        "{panel}"
    );
    let status_text = ok(sclbench(&["status".as_ref(), store.as_os_str()]));
    assert!(
        status_text.contains("PROJECT_1.hmi (hmi-project, 5 tags, 4 alarms, 1 text list)"),
        "{status_text}"
    );
    assert!(!status_text.contains("unknown device"), "{status_text}");
    assert!(!status_text.contains("0 connections"), "{status_text}");
    let html = dir.join("report.html");
    ok(sclbench(&[
        "report".as_ref(),
        store.as_os_str(),
        "--out".as_ref(),
        html.as_os_str(),
    ]));
    let html_text = fs::read_to_string(&html).unwrap();
    assert!(
        html_text.contains("hmi-project, 5 tags, 4 alarms, 1 text list")
            && !html_text.contains("unknown device")
            && !html_text.contains("0 connections"),
        "{html_text}"
    );

    // help names the whole kept file, its user administration and password risk
    let help = ok(common::sclbench(&["hmi", "add", "--help"]));
    assert!(
        help.contains("user administration")
            && help.contains("passwords")
            && help.contains("share the .sclb"),
        "{help}"
    );
}

/// Names are unique over both HMI kinds; replace is only the same kind;
/// content is recognised regardless of extension, and a bad last file in
/// a batch keeps nothing.
#[test]
fn hmi_project_names_kinds_content_and_batch_failure() {
    let (dir, store) = store("hmi-project-rules");
    let project = project_bytes();
    let fwx_bytes = panel_bytes("PanelOne", false);
    let hmi = write_file(&dir, "PROJECT_1.dat", &project);
    let fwx = write_file(&dir, "panel_one.fwx", &fwx_bytes);
    let bad = write_file(&dir, "broken.hmi", b"not a database");
    let before = sclbench(&[
        "hmi".as_ref(),
        "list".as_ref(),
        store.as_os_str(),
        "--json".as_ref(),
    ]);
    let before = json(before);
    assert_eq!(before["count"], 0, "{before}");

    // a bad last file keeps nothing, even though the first two parse
    let failed = sclbench(&[
        "hmi".as_ref(),
        "add".as_ref(),
        store.as_os_str(),
        hmi.as_os_str(),
        fwx.as_os_str(),
        bad.as_os_str(),
    ]);
    assert_ne!(failed.code, 0);
    let after = json(sclbench(&[
        "hmi".as_ref(),
        "list".as_ref(),
        store.as_os_str(),
        "--json".as_ref(),
    ]));
    assert_eq!(after["count"], 0, "{after}");

    // a .dat file with database contents is kept as hmi-project
    let receipt = json(sclbench(&[
        "hmi".as_ref(),
        "add".as_ref(),
        store.as_os_str(),
        hmi.as_os_str(),
        "--json".as_ref(),
    ]));
    let added = &receipt["panels"][0];
    assert_eq!(added["format"], "hmi-project", "{receipt}");
    assert_eq!(added["name"], "PROJECT_1.dat");
    assert_eq!(added["tags"], 5);
    assert!(
        receipt["notice"]
            .as_str()
            .unwrap()
            .contains("user administration"),
        "{receipt}"
    );
    assert!(
        receipt["notice"].as_str().unwrap().contains("passwords"),
        "{receipt}"
    );

    // the other kind under the same name is refused, even with --replace
    let clash = sclbench(&[
        "hmi".as_ref(),
        "add".as_ref(),
        store.as_os_str(),
        fwx.as_os_str(),
        "--name".as_ref(),
        "PROJECT_1.dat".as_ref(),
        "--replace".as_ref(),
    ]);
    assert_ne!(clash.code, 0);
    assert!(
        clash.err.contains("hmi-project")
            && clash.err.contains("hmi-panel")
            && clash.err.contains("--name"),
        "{}",
        clash.err
    );
    // same kind under a new name goes in, then replaces only its own kind
    let fwx_named = write_file(&dir, "other.fwx", &panel_bytes("PanelOther", false));
    let receipt = json(sclbench(&[
        "hmi".as_ref(),
        "add".as_ref(),
        store.as_os_str(),
        fwx_named.as_os_str(),
        "--name".as_ref(),
        "P".as_ref(),
        "--json".as_ref(),
    ]));
    assert_eq!(receipt["panels"][0]["format"], "hmi-panel", "{receipt}");
    let replaced = json(sclbench(&[
        "hmi".as_ref(),
        "add".as_ref(),
        store.as_os_str(),
        fwx.as_os_str(),
        "--name".as_ref(),
        "P".as_ref(),
        "--replace".as_ref(),
        "--json".as_ref(),
    ]));
    assert_eq!(replaced["replaced"], 1, "{replaced}");
    assert_eq!(
        replaced["panels"][0]["sha256"],
        sha256(&fwx_bytes),
        "{replaced}"
    );
    let replaced = json(sclbench(&[
        "hmi".as_ref(),
        "add".as_ref(),
        store.as_os_str(),
        hmi.as_os_str(),
        "--replace".as_ref(),
        "--json".as_ref(),
    ]));
    assert_eq!(replaced["replaced"], 1, "{replaced}");
    assert_eq!(
        replaced["panels"][0]["sha256"],
        sha256(&project),
        "{replaced}"
    );

    // duplicate names in one batch are refused before anything is kept
    let other_dir = dir.join("files2");
    fs::create_dir_all(&other_dir).unwrap();
    let same_a = other_dir.join("same.hmi");
    let same_b = dir.join("other").join("same.hmi");
    fs::create_dir_all(same_b.parent().unwrap()).unwrap();
    fs::write(&same_a, &project).unwrap();
    fs::write(&same_b, &project).unwrap();
    let dup = sclbench(&[
        "hmi".as_ref(),
        "add".as_ref(),
        store.as_os_str(),
        same_a.as_os_str(),
        same_b.as_os_str(),
    ]);
    assert_ne!(dup.code, 0);
    assert!(dup.err.contains("given twice"), "{}", dup.err);
    let listed = json(sclbench(&[
        "hmi".as_ref(),
        "list".as_ref(),
        store.as_os_str(),
        "--json".as_ref(),
    ]));
    assert_eq!(listed["count"], 2, "{listed}");
}

/// Commands that do not use a kept `.hmi` yet name it as kept and not
/// used, never "no panels"; FWX panels beside it keep working.
#[test]
fn kept_hmi_project_is_named_by_other_commands_and_fwx_still_works() {
    let (dir, store) = store("hmi-project-other");
    let project = project_bytes();
    let hmi = write_file(&dir, "PROJECT_1.hmi", &project);
    ok(sclbench(&[
        "hmi".as_ref(),
        "add".as_ref(),
        store.as_os_str(),
        hmi.as_os_str(),
    ]));
    let note = "PROJECT_1.hmi is kept as a WinCC flexible .hmi project database;";
    // export now writes the project database file and names it in the index
    let out = dir.join("out");
    let export = sclbench(&["export".as_ref(), store.as_os_str(), out.as_os_str()]);
    assert_eq!(export.code, 0, "{}{}", export.out, export.err);
    assert!(
        !export.err.contains("does not use it yet"),
        "{}",
        export.err
    );
    let index = fs::read_to_string(out.join("INDEX.md")).unwrap();
    assert!(
        index.contains("HMI panels and project databases") && index.contains("hmi/PROJECT_1.md"),
        "{index}"
    );
    assert!(!index.contains("not used by this export yet"), "{index}");
    let project_md = fs::read_to_string(out.join("hmi/PROJECT_1.md")).unwrap();
    assert!(
        project_md.contains("# HMI project database `PROJECT_1.hmi`"),
        "{project_md}"
    );
    assert!(project_md.contains("Screens: not read"), "{project_md}");
    assert!(!project_md.contains("0 screens"), "{project_md}");
    let db20 = fs::read_to_string(out.join("db/DB20.db")).unwrap();
    assert!(
        db20.lines()
            .any(|line| line.starts_with("// HMI panel evidence:")
                && line.contains("hmi/PROJECT_1.md")),
        "{db20}"
    );

    // context shows the same project database evidence at the addresses used
    let context = sclbench(&[
        "context".as_ref(),
        store.as_os_str(),
        "DB20".as_ref(),
        "--only".as_ref(),
        "hmi".as_ref(),
    ]);
    assert_eq!(context.code, 0, "{}{}", context.out, context.err);
    assert!(
        context.out.contains("hmi\tPROJECT_1.hmi\tDB20."),
        "{}",
        context.out
    );
    assert!(context.out.contains("Pump value"), "{}", context.out);
    assert!(context.out.contains("rank 6 evidence"), "{}", context.out);
    assert!(
        !context.out.contains("does not use it yet"),
        "{}",
        context.out
    );
    let context_json = json(sclbench(&[
        "context".as_ref(),
        store.as_os_str(),
        "DB20".as_ref(),
        "--json".as_ref(),
    ]));
    assert!(context_json.get("hmi_not_used").is_none(), "{context_json}");
    let hit = context_json["hmi"]
        .as_array()
        .unwrap()
        .iter()
        .find(|hit| {
            hit["panel"] == "PROJECT_1.hmi"
                && hit["detail"]
                    .as_str()
                    .is_some_and(|d| d.contains("Pump value"))
        })
        .expect("project database comment hit");
    assert!(
        hit["detail"].as_str().unwrap().contains("Pump value")
            && hit["detail"].as_str().unwrap().contains("rank 6 evidence"),
        "{hit}"
    );
    assert_eq!(hit["comment"], "Pump value", "{hit}");

    // propose reads the kept project database; dump and extract still name it as kept
    let dump = sclbench(&[
        "hmi".as_ref(),
        "dump".as_ref(),
        store.as_os_str(),
        "--out".as_ref(),
        dir.join("dump").as_os_str(),
    ]);
    assert_ne!(dump.code, 0);
    assert!(
        dump.err.contains(note) && dump.err.contains("hmi dump does not use it yet"),
        "{}",
        dump.err
    );
    let propose = sclbench(&[
        "hmi".as_ref(),
        "propose".as_ref(),
        store.as_os_str(),
        "--dry-run".as_ref(),
    ]);
    assert_eq!(propose.code, 0, "{}{}", propose.out, propose.err);
    assert!(
        !propose.err.contains(note) && !propose.err.contains("does not use it yet"),
        "{}",
        propose.err
    );
    assert!(propose.out.contains("PROJECT_1.hmi:"), "{}", propose.out);
    let extract = sclbench(&[
        "hmi".as_ref(),
        "extract".as_ref(),
        store.as_os_str(),
        "--out".as_ref(),
        dir.join("extracted.fwx").as_os_str(),
    ]);
    assert_ne!(extract.code, 0);
    assert!(
        extract.err.contains(note) && extract.err.contains("hmi extract does not use it yet"),
        "{}",
        extract.err
    );
    assert!(!dir.join("extracted.fwx").exists());
    let selected = sclbench(&[
        "hmi".as_ref(),
        "dump".as_ref(),
        store.as_os_str(),
        "--panel".as_ref(),
        "PROJECT_1.hmi".as_ref(),
        "--out".as_ref(),
        dir.join("dump2").as_os_str(),
    ]);
    assert_ne!(selected.code, 0);
    assert!(
        selected.err.contains(note) && selected.err.contains("hmi dump does not use it yet"),
        "{}",
        selected.err
    );

    // FWX beside it continues: export, context and propose use both, dump names the kept project as not used
    let fwx = write_file(&dir, "panel_one.fwx", &panel_bytes("PanelOne", false));
    ok(sclbench(&[
        "hmi".as_ref(),
        "add".as_ref(),
        store.as_os_str(),
        fwx.as_os_str(),
    ]));
    let out2 = dir.join("out2");
    let export = sclbench(&["export".as_ref(), store.as_os_str(), out2.as_os_str()]);
    assert_eq!(export.code, 0, "{}{}", export.out, export.err);
    assert!(
        !export.err.contains("does not use it yet"),
        "{}",
        export.err
    );
    assert!(out2.join("hmi/panel_one.md").is_file());
    assert!(out2.join("hmi/PROJECT_1.md").is_file());
    let index = fs::read_to_string(out2.join("INDEX.md")).unwrap();
    assert!(
        index.contains("hmi/panel_one.md") && index.contains("hmi/PROJECT_1.md"),
        "{index}"
    );
    let context = ok(sclbench(&[
        "context".as_ref(),
        store.as_os_str(),
        "DB20".as_ref(),
        "--only".as_ref(),
        "hmi".as_ref(),
    ]));
    assert!(context.contains("hmi\tpanel_one.fwx"), "{context}");
    assert!(context.contains("hmi\tPROJECT_1.hmi"), "{context}");
    let dump = sclbench(&[
        "hmi".as_ref(),
        "dump".as_ref(),
        store.as_os_str(),
        "--panel".as_ref(),
        "panel_one.fwx".as_ref(),
        "--out".as_ref(),
        dir.join("dump_fwx").as_os_str(),
    ]);
    assert_eq!(dump.code, 0, "{}{}", dump.out, dump.err);
    assert!(
        dump.err.contains(note) && dump.err.contains("hmi dump does not use it yet"),
        "{}",
        dump.err
    );
    assert!(dir.join("dump_fwx/INDEX.md").is_file());
    let propose = sclbench(&[
        "hmi".as_ref(),
        "propose".as_ref(),
        store.as_os_str(),
        "--panel".as_ref(),
        "panel_one.fwx".as_ref(),
        "--dry-run".as_ref(),
    ]);
    assert_eq!(propose.code, 0, "{}{}", propose.out, propose.err);
    assert!(
        !propose.err.contains(note) && !propose.err.contains("does not use it yet"),
        "{}",
        propose.err
    );
    assert!(propose.out.contains("panel_one.fwx:"), "{}", propose.out);
    let propose_hmi = sclbench(&[
        "hmi".as_ref(),
        "propose".as_ref(),
        store.as_os_str(),
        "--panel".as_ref(),
        "PROJECT_1.hmi".as_ref(),
        "--dry-run".as_ref(),
    ]);
    assert_eq!(
        propose_hmi.code, 0,
        "{}{}",
        propose_hmi.out, propose_hmi.err
    );
    assert!(
        propose_hmi.out.contains("PROJECT_1.hmi:"),
        "{}",
        propose_hmi.out
    );
    let extract = sclbench(&[
        "hmi".as_ref(),
        "extract".as_ref(),
        store.as_os_str(),
        "--out".as_ref(),
        dir.join("extracted.fwx").as_os_str(),
    ]);
    assert_ne!(extract.code, 0);
    assert!(
        extract.err.contains(note) && extract.err.contains("hmi extract does not use it yet"),
        "{}",
        extract.err
    );
    assert!(!dir.join("extracted.fwx").exists());
}

/// The export and context rules for a `.hmi` project database: comments are
/// rank 6 evidence, repeated comments say on how many addresses, word
/// comments do not go to bits, equal connection labels stay apart, alarms
/// give trigger/acknowledge texts per language, named text lists are apart,
/// tags not understood keep their reason and injected text stays in its row.
#[test]
fn hmi_project_export_and_context_show_comments_connections_and_lists() {
    let (dir, store) = store("hmi-project-3b-rules");
    let rules = write_file(
        &dir,
        "rules.hmi",
        &sclbench_hmi::wincc::sample::project_with_rules(),
    );
    ok(sclbench(&[
        "hmi".as_ref(),
        "add".as_ref(),
        store.as_os_str(),
        rules.as_os_str(),
    ]));
    let out = dir.join("out");
    ok(sclbench(&[
        "export".as_ref(),
        store.as_os_str(),
        out.as_os_str(),
    ]));
    let hmi = fs::read_to_string(out.join("hmi/rules.md")).unwrap();
    assert!(hmi.contains("# HMI project database `rules.hmi`"), "{hmi}");
    assert!(
        hmi.contains("Screens: not read") && !hmi.contains("0 screens"),
        "{hmi}"
    );
    assert!(
        hmi.contains("connection 0: `Line_A` (guid `6b6b6b6b6b6b6b6b6b6b6b6b6b6b6b6b`)"),
        "{hmi}"
    );
    assert!(
        hmi.contains("connection 1: `Line_A` (guid `8c8c8c8c8c8c8c8c8c8c8c8c8c8c8c8c`)"),
        "{hmi}"
    );
    assert!(
        hmi.contains("connection 0 \"Line_A\"") && hmi.contains("connection 1 \"Line_A\""),
        "{hmi}"
    );
    assert!(
        hmi.matches("comment \"Pump value\" (rank 6 evidence")
            .count()
            >= 3,
        "{hmi}"
    );
    assert!(hmi.contains("on 3 addresses"), "{hmi}");
    let alarm_line = hmi
        .lines()
        .find(|line| line.contains("alarm 7 (message 7) trigger"))
        .expect("alarm trigger line");
    assert!(alarm_line.contains("Alpha"), "{alarm_line}");
    assert!(!alarm_line.contains("Pump value"), "{alarm_line}");
    assert!(
        hmi.lines()
            .any(|line| line.contains("alarm 7 (message 7) acknowledge")),
        "{hmi}"
    );
    assert!(hmi.contains("line1\\n\\#\\# Heading \\| \\*x\\*"), "{hmi}");
    assert!(!hmi.lines().any(|line| line == "## Heading | *x*"), "{hmi}");
    assert!(!hmi.contains("\n## Heading | *x*"), "{hmi}");
    assert!(hmi.contains("## Tags not understood"), "{hmi}");
    assert!(
        hmi.contains("Bad_Tag")
            && hmi.contains("BOGUS 1")
            && hmi.contains("unknown address area or width"),
        "{hmi}"
    );
    assert!(hmi.contains("## Named text lists"), "{hmi}");
    assert!(hmi.contains("List_One"), "{hmi}");
    assert!(hmi.contains("range 0 | de-DE: \"Alpha\""), "{hmi}");
    assert!(hmi.contains("range 1..=2"), "{hmi}");
    let lists = hmi.split("## Named text lists").nth(1).unwrap();
    assert!(!lists.contains("tag \""), "{lists}");

    let text = ok(sclbench(&[
        "context".as_ref(),
        store.as_os_str(),
        "DB20".as_ref(),
        "--only".as_ref(),
        "hmi".as_ref(),
    ]));
    assert!(
        text.contains("hmi\trules.hmi\tDB20.DBW0\ttag \"Other_Tag\""),
        "{text}"
    );
    assert!(text.contains("Pump value"), "{text}");
    assert!(text.contains("rank 6 evidence"), "{text}");
    assert!(text.contains("on 3 addresses"), "{text}");
    assert!(text.contains("connection 0 \"Line_A\""), "{text}");
    assert!(text.contains("connection 1 \"Line_A\""), "{text}");
    assert!(text.contains("alarm 7 (message 7) trigger"), "{text}");
    assert!(text.contains("acknowledge"), "{text}");
    let json_value = json(sclbench(&[
        "context".as_ref(),
        store.as_os_str(),
        "DB20".as_ref(),
        "--json".as_ref(),
    ]));
    let hits = json_value["hmi"].as_array().unwrap();
    let other = hits
        .iter()
        .find(|hit| {
            hit["place"]
                .as_str()
                .is_some_and(|place| place.contains("Other_Tag"))
        })
        .expect("Other_Tag hit");
    assert_eq!(other["comment"], "Pump value", "{other}");
    assert_eq!(other["comment_addresses"], 3, "{other}");
    assert_eq!(other["connection"], "connection 1 \"Line_A\"", "{other}");
    assert!(
        other["detail"]
            .as_str()
            .unwrap()
            .contains("comment \"Pump value\""),
        "{other}"
    );
    let symbol = ok(sclbench(&[
        "context".as_ref(),
        store.as_os_str(),
        "DB20".as_ref(),
        "--only".as_ref(),
        "hmi".as_ref(),
    ]));
    assert!(
        symbol.contains("line1\\n\\#\\# Heading \\| \\*x\\*"),
        "{symbol}"
    );
    assert!(
        !symbol.lines().any(|line| line == "## Heading | *x*"),
        "{symbol}"
    );
}

/// The same panel as `.fwx` and `.hmi`: both quoted under their own names,
/// neither wins, and a differing tag name, type or alarm text says they
/// differ at that address without saying which is newer or runs.
#[test]
fn fwx_and_hmi_at_one_address_are_both_quoted_and_differences_are_said() {
    let (dir, store) = store("hmi-project-3b-both");
    let panel = write_file(&dir, "panel.fwx", &panel_bytes("PanelOne", false));
    let rules = write_file(
        &dir,
        "rules.hmi",
        &sclbench_hmi::wincc::sample::project_with_rules(),
    );
    ok(sclbench(&[
        "hmi".as_ref(),
        "add".as_ref(),
        store.as_os_str(),
        panel.as_os_str(),
        rules.as_os_str(),
    ]));
    let out = dir.join("out");
    ok(sclbench(&[
        "export".as_ref(),
        store.as_os_str(),
        out.as_os_str(),
    ]));
    let fwx = fs::read_to_string(out.join("hmi/panel.md")).unwrap();
    let hmi = fs::read_to_string(out.join("hmi/rules.md")).unwrap();
    assert!(
        fwx.lines().any(|line| line.contains("DB20.DBW0")
            && line.contains("differs from rules.hmi")
            && line.contains("Other_Tag")),
        "{fwx}"
    );
    assert!(
        hmi.lines().any(|line| line.contains("DB20.DBW0")
            && line.contains("differs from panel.fwx")
            && line.contains("ExactTag")),
        "{hmi}"
    );
    assert!(
        fwx.lines().any(|line| line.contains("DB21.DBX1.0")
            && line.contains("differs from rules.hmi")
            && line.contains("Alpha")),
        "{fwx}"
    );
    assert!(
        hmi.lines().any(|line| line.contains("DB21.DBX1.0")
            && line.contains("differs from panel.fwx")
            && line.contains("Alarm text")),
        "{hmi}"
    );
    for text in [&fwx, &hmi] {
        assert!(
            !text.contains("is newer") && !text.contains("is running"),
            "{text}"
        );
    }
    let context = ok(sclbench(&[
        "context".as_ref(),
        store.as_os_str(),
        "SYMBOLS".as_ref(),
        "M10.3".as_ref(),
        "--only".as_ref(),
        "hmi".as_ref(),
    ]));
    assert!(context.contains("hmi\tpanel.fwx\tM 10.3"), "{context}");
    assert!(context.contains("hmi\trules.hmi\tM 10.3"), "{context}");
    assert!(context.contains("differs from"), "{context}");
    let hmi_line = context
        .lines()
        .find(|line| line.starts_with("hmi\trules.hmi\tM 10.3"))
        .expect("rules MemoryTag line");
    assert!(
        hmi_line.contains("tag \"MemoryTag\"") && hmi_line.contains("differs from panel.fwx"),
        "{hmi_line}"
    );
    assert!(
        !context.contains("is newer") && !context.contains("is running"),
        "{context}"
    );
    let alarm_context = ok(sclbench(&[
        "context".as_ref(),
        store.as_os_str(),
        "DB21".as_ref(),
        "--only".as_ref(),
        "hmi".as_ref(),
    ]));
    assert!(
        alarm_context.contains("differs from")
            && alarm_context.contains("Alarm text")
            && alarm_context.contains("Alpha"),
        "{alarm_context}"
    );
    let json_value = json(sclbench(&[
        "context".as_ref(),
        store.as_os_str(),
        "SYMBOLS".as_ref(),
        "M10.3".as_ref(),
        "--json".as_ref(),
    ]));
    let hits = json_value["hmi"].as_array().unwrap();
    assert!(
        hits.iter().any(|hit| hit["panel"] == "panel.fwx"
            && hit["differs"]
                .as_str()
                .is_some_and(|differs| differs.contains("differs from rules.hmi"))),
        "{json_value}"
    );
    assert!(
        hits.iter().any(|hit| hit["panel"] == "rules.hmi"
            && hit["differs"]
                .as_str()
                .is_some_and(|differs| differs.contains("differs from panel.fwx"))),
        "{json_value}"
    );
    // a difference left out by the context limit is counted and said
    let capped = json(sclbench(&[
        "context".as_ref(),
        store.as_os_str(),
        "DB20".as_ref(),
        "--only".as_ref(),
        "hmi".as_ref(),
        "--json".as_ref(),
    ]));
    assert!(capped["hmi_left_out"].as_u64().unwrap() > 0, "{capped}");
    assert!(
        capped["hmi_differences_left_out"].as_u64().unwrap() > 0,
        "{capped}"
    );
    let capped_text = ok(sclbench(&[
        "context".as_ref(),
        store.as_os_str(),
        "DB20".as_ref(),
        "--only".as_ref(),
        "hmi".as_ref(),
    ]));
    assert!(
        capped_text.contains("more left out,") && capped_text.contains("with a difference"),
        "{capped_text}"
    );
}
