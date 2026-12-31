//! The project report commands: real S7 program names in `project folders`
//! and `status`, the report's lift count against the build's copies, and the
//! DB `diff-text` note pointing to `project stl`.

mod common;

use common::{
    Blk, CODE, Folder, Sub, import, named_project, sclbench, scratch, write_programs,
    write_programs_and_links, write_project, write_sources,
};
use std::fs;

fn json(args: &[&str]) -> serde_json::Value {
    let mut all = args.to_vec();
    all.push("--json");
    let ran = sclbench(&all);
    assert_eq!(ran.code, 0, "{all:?}: {}{}", ran.out, ran.err);
    serde_json::from_str(&ran.out).unwrap()
}

/// A recovered project's program id (2), link page id and source container
/// id (3) differ: the source folder and the live block folder (6) are found
/// through the paired program, not through the block folder id.
#[test]
fn project_sources_read_a_program_whose_link_moved_to_its_live_folder() {
    let dir = scratch("project-sources-moved");
    let root = dir.join("plant");
    write_project(
        &root,
        &[
            Folder {
                id: 4,
                blocks: Vec::new(),
            },
            Folder {
                id: 6,
                blocks: vec![Blk::fc(7, CODE, &[])],
            },
        ],
    );
    write_programs_and_links(&root, &[("Line A", 2)], &[(3, 6)]);
    write_sources(
        &root,
        &[(
            3,
            &[(
                "Main",
                "00000001.SCL",
                "FUNCTION FC7 : VOID\nBEGIN\nEND_FUNCTION\n",
            )],
        )],
    );
    let p = root.to_str().unwrap();

    let folders = json(&["project", "folders", p]);
    assert_eq!(folders[0]["id"], "00000006");
    assert_eq!(folders[0]["name"], "Line A");

    let ran = sclbench(&["project", "sources", p]);
    assert!(ran.out.contains("source Main"), "{}{}", ran.out, ran.err);
    assert!(!ran.err.contains("no S7 program"), "{}{}", ran.out, ran.err);
}

#[test]
fn dump_defaults_to_the_code_subblock_and_names_it() {
    let dir = scratch("dump-code-subblock");
    let root = dir.join("plant");
    let fb = Blk {
        typ: 14,
        number: 3,
        // an offline block can list its info subblock before the code subblock
        subs: vec![
            Sub::new(18, &[0xaa, 0xbb], &[]).with_extra(&[0xcc]),
            Sub::new(14, &[0xde, 0xad, 0xbe, 0xef], &[0x11, 0x22]).with_extra(&[0x33]),
        ],
    };
    write_project(
        &root,
        &[Folder {
            id: 1,
            blocks: vec![fb],
        }],
    );
    let p = root.to_str().unwrap();

    let ran = sclbench(&["project", "dump", p, "FB3"]);
    assert_eq!(ran.code, 0, "{}{}", ran.out, ran.err);
    let mut lines = ran.out.lines();
    assert_eq!(lines.next(), Some("subblock 14"), "{}", ran.out);
    assert!(ran.out.contains("de ad be ef"), "{}", ran.out);
    assert!(ran.out.contains("11 22"), "{}", ran.out);
    assert!(ran.out.contains("33 "), "{}", ran.out);
    assert!(!ran.out.contains("aa bb"), "{}", ran.out);

    let info = sclbench(&["project", "dump", p, "FB3", "--subblock", "18"]);
    assert_eq!(info.code, 0, "{}{}", info.out, info.err);
    assert_eq!(info.out.lines().next(), Some("subblock 18"), "{}", info.out);
    assert!(info.out.contains("aa bb"), "{}", info.out);
    assert!(!info.out.contains("de ad"), "{}", info.out);
}

#[test]
fn folders_and_status_show_the_s7_program_name() {
    let dir = scratch("project-s7-names");
    let root = dir.join("plant");
    write_project(
        &root,
        &[
            Folder {
                id: 2,
                blocks: vec![Blk::fc(7, CODE, &[])],
            },
            Folder {
                id: 3,
                blocks: Vec::new(),
            },
        ],
    );
    write_programs(&root, &[("Line A", 7, 2)]);
    let p = root.to_str().unwrap();

    let folders = json(&["project", "folders", p]);
    assert_eq!(folders[0]["id"], "00000002");
    assert_eq!(folders[0]["name"], "Line A");
    // a folder no S7 program links to keeps its own name
    assert_eq!(folders[1]["id"], "00000003");
    assert_eq!(folders[1]["name"], "Blocks");

    let ran = sclbench(&["project", "folders", p]);
    assert_eq!(ran.code, 0, "{}", ran.err);
    assert!(
        ran.out.lines().any(|l| l.starts_with("00000002 Line A")),
        "{}",
        ran.out
    );

    let status = json(&["status", p]);
    let programs = status["programs"].as_array().unwrap();
    let named = |id: &str| {
        programs
            .iter()
            .find(|p| p["id"] == id)
            .map(|p| p["name"].as_str().unwrap().to_owned())
    };
    assert_eq!(named("00000002").as_deref(), Some("Line A"));
    assert_eq!(named("00000003").as_deref(), Some("Blocks"));

    let ran = sclbench(&["status", p]);
    assert_eq!(ran.code, 0, "{}", ran.err);
    assert!(
        ran.out.contains("program\t00000002\tLine A\t"),
        "{}",
        ran.out
    );

    // the same names from a .sclb keeping the project
    let store = dir.join("plant.sclb");
    import(&root, &store);
    let folders = json(&["project", "folders", store.to_str().unwrap()]);
    assert_eq!(folders[0]["name"], "Line A");
    let status = json(&["status", store.to_str().unwrap()]);
    let programs = status["programs"].as_array().unwrap();
    assert_eq!(
        programs.iter().find(|p| p["id"] == "00000002").unwrap()["name"],
        "Line A"
    );
}

#[test]
fn db_diff_text_points_to_its_begin_actual_values() {
    let dir = scratch("diff-text-db-note");
    let root = dir.join("plant");
    // a DB whose declaration text and actual values differ only in the values
    let int_interface: &[u8] = &[5, 0, 0, 5, 0, 0, 0, 0x11, 4, 1, 5, 4];
    let text = "DATA_BLOCK DB 20\nTITLE =\nVERSION : 0.1\nSTRUCT\n   Run : INT := 1;\nEND_STRUCT ;\nBEGIN\n   Run := 1;\nEND_DATA_BLOCK\n";
    let mut db = Blk::db(20, int_interface, &[0, 0]);
    db = db.with(common::Sub::new(1, text.as_bytes(), &[]));
    common::write_project(
        &root,
        &[Folder {
            id: 1,
            blocks: vec![Blk::fc(7, CODE, &[]), db],
        }],
    );
    let p = root.to_str().unwrap();
    let args = ["project", "diff-text", p, "DB20", "--folder", "1"];
    let ran = sclbench(&args);
    assert_eq!(ran.code, 0, "{}{}", ran.out, ran.err);
    assert!(ran.out.contains("END_DATA_BLOCK"), "{}", ran.out);
    assert!(
        ran.out.contains("BEGIN actual values are not shown here"),
        "{}",
        ran.out
    );
    assert!(
        ran.out
            .contains("`sclbench project stl` on DB20 prints them"),
        "{}",
        ran.out
    );

    let answer = json(&args);
    assert_eq!(answer["kind"], "db");
    let text = answer["text"].as_str().unwrap();
    assert!(text.contains("BEGIN actual values"), "{text}");
    assert!(text.contains("project stl"), "{text}");
}

/// The lifter takes the STL FC8 too, but a build lifts only blocks marked SCL
/// and copies FC8: the report must count it as STL/LAD/FBD, not lifted.
#[test]
fn report_counts_only_the_blocks_the_build_lifts() {
    let dir = scratch("report-build-lift");
    let root = dir.join("plant");
    named_project(&root);
    let store = dir.join("plant.sclb");
    import(&root, &store);
    let p = store.to_str().unwrap();
    let html_path = dir.join("report.html");

    let report = sclbench(&["report", p, "--out", html_path.to_str().unwrap()]);
    assert_eq!(report.code, 0, "{}{}", report.out, report.err);
    assert!(report.out.contains("2 blocks (1 lifted)"), "{}", report.out);
    let html = fs::read_to_string(&html_path).unwrap();
    assert!(
        html.contains("1 lifted / 0 not yet / 1 STL-LAD-FBD (2 total)"),
        "{html}"
    );
    let row = html
        .split("data-block=\"FC8\"")
        .nth(1)
        .and_then(|after| after.split("</tr>").next())
        .expect("FC8 row");
    assert!(row.contains("STL/LAD/FBD"), "{row}");
    assert!(!row.contains("Lifted to SCL"), "{row}");

    let out = dir.join("build");
    let built = sclbench(&["build", p, out.to_str().unwrap()]);
    assert_eq!(built.code, 0, "{}{}", built.out, built.err);
    assert!(
        built
            .out
            .contains("1 lifted to SCL, 0 DB and UDT sources, 1 to copy"),
        "{}",
        built.out
    );
    let dirs: Vec<_> = fs::read_dir(&out)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.is_dir())
        .collect();
    let order = dirs
        .iter()
        .map(|d| fs::read_to_string(d.join("order.txt")).unwrap())
        .find(|text| text.contains("FC8\tcopy"))
        .expect("order.txt with FC8 copied");
    assert!(order.contains("FC7\tfc7.scl"), "{order}");
}

/// An empty project (no blocks in any live folder) gets a warning in text
/// output, while JSON stays the same array/object as before.
#[test]
fn an_empty_project_warns_without_changing_json() {
    let dir = scratch("empty-project-warning");
    let root = dir.join("empty");
    write_project(
        &root,
        &[Folder {
            id: 1,
            blocks: Vec::new(),
        }],
    );
    let p = root.to_str().unwrap();

    let folders = sclbench(&["project", "folders", p]);
    assert_eq!(folders.code, 0, "{}{}", folders.out, folders.err);
    assert!(
        folders
            .out
            .lines()
            .any(|l| l == "warning\tproject is empty: no blocks in any live block folder"),
        "{}",
        folders.out
    );
    let folders_json = json(&["project", "folders", p]);
    assert_eq!(folders_json[0]["id"], "00000001");
    assert_eq!(folders_json[0]["deleted"], false);

    let status = sclbench(&["status", p]);
    assert_eq!(status.code, 0, "{}{}", status.out, status.err);
    assert!(
        status
            .out
            .lines()
            .any(|l| l == "warning\tproject is empty: no blocks in any live block folder"),
        "{}",
        status.out
    );
    let status_json = json(&["status", p]);
    assert_eq!(status_json["programs"][0]["blocks"], 0);
    assert!(status_json["symbol_table"].is_object());

    // a project with a block (even one the synthetic BSTCNTOF counts as 0) does not warn
    let full = dir.join("full");
    common::project(&full);
    let f = full.to_str().unwrap();
    assert!(
        !sclbench(&["project", "folders", f])
            .out
            .contains("project is empty")
    );
    assert!(!sclbench(&["status", f]).out.contains("project is empty"));
}

/// `project sources --diff` resolves DB member names through the chosen program's
/// DB interfaces, not through another S7 program's DB of the same number.
#[test]
fn project_sources_diff_uses_the_chosen_programs_db_layout() {
    fn db_interface(number: u16, records: &[u8]) -> Vec<u8> {
        let mut bytes = vec![0x0a, number as u8, (number >> 8) as u8];
        bytes.extend_from_slice(&(records.len() as u16).to_le_bytes());
        bytes.extend_from_slice(&[0, 0]);
        bytes.extend_from_slice(records);
        bytes
    }
    let dir = scratch("sources-diff-two-programs");
    let root = dir.join("plant");
    // FC7: `L DB1.DBD 0`, `BE`; the source names the positional member IN0.
    let code = [0x20, 0x01, 0x7e, 0x43, 0x00, 0x00, 0x65, 0x00];
    let source = "FUNCTION FC 7 : VOID\nBEGIN\n  L DB 1.IN0;\nEND_FUNCTION\n";
    write_project(
        &root,
        &[
            Folder {
                id: 6,
                blocks: vec![
                    Blk::fc(7, &code, &[]),
                    // Program A: DB1.IN0 is a DINT at byte 0.
                    Blk::db(1, &db_interface(1, &[7, 1]), &[]),
                ],
            },
            Folder {
                id: 7,
                blocks: vec![
                    Blk::fc(7, &code, &[]),
                    // Program B: DB1.IN0 is a BOOL at byte 0.
                    Blk::db(1, &db_interface(1, &[1, 1]), &[]),
                ],
            },
        ],
    );
    write_programs_and_links(&root, &[("Line A", 2), ("Line B", 3)], &[(2, 6), (3, 7)]);
    write_sources(
        &root,
        &[
            (2, &[("Main", "00000001.AWL", source)]),
            (3, &[("Main", "00000001.AWL", source)]),
        ],
    );
    let p = root.to_str().unwrap();
    let a = sclbench(&[
        "project", "sources", p, "--folder", "00000006", "--diff", "FC7",
    ]);
    assert_eq!(a.code, 0, "{}{}", a.out, a.err);
    let b = sclbench(&[
        "project", "sources", p, "--folder", "00000007", "--diff", "FC7",
    ]);
    assert_eq!(b.code, 1, "{}{}", b.out, b.err);
    assert!(b.out.contains("line(s) apart"), "{}{}", b.out, b.err);
}

/// `build --target tia` writes one file per block and TIA's order and notes,
/// while the default target still writes its STEP 7 order and symbols.
#[test]
fn build_target_tia_writes_block_files_and_refuses_patch() {
    let dir = scratch("build-target-tia");
    let root = dir.join("plant");
    named_project(&root);
    let store = dir.join("plant.sclb");
    import(&root, &store);
    let p = store.to_str().unwrap();

    let default_out = dir.join("default");
    let def = sclbench(&["build", p, default_out.to_str().unwrap()]);
    assert_eq!(def.code, 0, "{}{}", def.out, def.err);
    assert!(
        fs::read_dir(&default_out)
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p.is_dir())
            .any(|d| d.join("order.txt").is_file() && d.join("Symbols.sdf").is_file()),
        "{}",
        def.out
    );

    let out = dir.join("tia");
    let built = sclbench(&["build", p, out.to_str().unwrap(), "--target", "tia"]);
    assert_eq!(built.code, 0, "{}{}", built.out, built.err);
    let folder = fs::read_dir(&out)
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|p| p.is_dir())
        .expect("program folder");
    let files: Vec<String> = fs::read_dir(&folder)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert!(files.iter().any(|f| f == "FC7.scl"), "{files:?}");
    assert!(files.iter().any(|f| f == "FC8.awl"), "{files:?}");
    assert!(files.iter().any(|f| f == "tia-order.txt"), "{files:?}");
    assert!(files.iter().any(|f| f == "tia-notes.txt"), "{files:?}");
    assert!(!files.iter().any(|f| f == "order.txt"), "{files:?}");
    assert!(!files.iter().any(|f| f == "Symbols.sdf"), "{files:?}");

    let scl = fs::read_to_string(folder.join("FC7.scl")).unwrap();
    assert!(!scl.contains("{Scl_"), "{scl}");
    assert!(scl.starts_with("FUNCTION FC7"), "{scl}");
    let awl = fs::read_to_string(folder.join("FC8.awl")).unwrap();
    assert!(awl.starts_with("FUNCTION FC8"), "{awl}");
    assert!(awl.contains("END_FUNCTION"), "{awl}");
    let order = fs::read_to_string(folder.join("tia-order.txt")).unwrap();
    assert!(order.lines().any(|l| l == "FC7\tFC7.scl"), "{order}");
    assert!(order.lines().any(|l| l == "FC8\tFC8.awl"), "{order}");

    let refused = sclbench(&[
        "build",
        p,
        dir.join("refused").to_str().unwrap(),
        "--target",
        "tia",
        "--patch",
        default_out.to_str().unwrap(),
    ]);
    assert_ne!(refused.code, 0, "{}{}", refused.out, refused.err);
    assert!(
        refused.err.contains("--target tia") && refused.err.contains("--patch"),
        "{}{}",
        refused.out,
        refused.err
    );
}

/// The help names where `merged-db` is allowed and that `vm import --folder`
/// is the build's program directory name, not the block folder id.
#[test]
fn help_explains_merge_set_and_vm_import_folder() {
    let set = sclbench(&["merge", "set", "--help"]);
    assert_eq!(set.code, 0, "{}{}", set.out, set.err);
    assert!(set.out.contains("db_values_only"), "{}", set.out);
    assert!(set.out.contains("db_layout_differs"), "{}", set.out);
    assert!(set.out.contains("merged-db"), "{}", set.out);

    let build = sclbench(&["build", "--help"]);
    assert_eq!(build.code, 0, "{}{}", build.out, build.err);
    assert!(build.out.contains("Bausteine_00000012"), "{}", build.out);
    assert!(build.out.contains("vm import --folder"), "{}", build.out);
    assert!(build.out.contains("--stl-sources"), "{}", build.out);

    let vm = sclbench(&["vm", "import", "--help"]);
    assert_eq!(vm.code, 0, "{}{}", vm.out, vm.err);
    assert!(vm.out.contains("Bausteine_00000012"), "{}", vm.out);
    assert!(vm.out.contains("not the block folder id"), "{}", vm.out);
}

/// Help states the factual HMI limits, the export layout and that merge
/// conflicts are not resolved automatically (and there is no `merge plan`).
#[test]
fn help_states_hmi_limits_export_layout_and_merge_conflicts() {
    let hmi = sclbench(&["hmi", "--help"]);
    assert_eq!(hmi.code, 0, "{}{}", hmi.out, hmi.err);
    for word in ["show", "add", "list", "propose", "extract"] {
        assert!(hmi.out.contains(word), "{word}: {}", hmi.out);
    }
    let show = sclbench(&["hmi", "show", "--help"]);
    assert_eq!(show.code, 0, "{}{}", show.out, show.err);
    assert!(show.out.contains(".hmi"), "{}", show.out);
    assert!(
        show.out.contains("keeps a .hmi project database whole"),
        "{}",
        show.out
    );
    assert!(show.out.contains("do not use it yet"), "{}", show.out);
    assert!(show.out.contains("OP277 ProSave"), "{}", show.out);

    let export = sclbench(&["export", "--help"]);
    assert_eq!(export.code, 0, "{}{}", export.out, export.err);
    assert!(export.out.contains("Bausteine_"), "{}", export.out);
    assert!(export.out.contains("empty live folders"), "{}", export.out);

    let merge = sclbench(&["merge", "--help"]);
    assert_eq!(merge.code, 0, "{}{}", merge.out, merge.err);
    assert!(merge.out.contains("merge plan"), "{}", merge.out);
    assert!(merge.out.contains("merge status"), "{}", merge.out);
    let build = sclbench(&["merge", "build", "--help"]);
    assert_eq!(build.code, 0, "{}{}", build.out, build.err);
    assert!(
        build.out.contains("not changed automatically"),
        "{}",
        build.out
    );
    let set = sclbench(&["merge", "set", "--help"]);
    assert_eq!(set.code, 0, "{}{}", set.out, set.err);
    assert!(set.out.contains("no automatic cascade"), "{}", set.out);

    let names = sclbench(&["names-from", "--help"]);
    assert_eq!(names.code, 0, "{}{}", names.out, names.err);
    assert!(names.out.contains("SYMBOLS"), "{}", names.out);
    assert!(names.out.contains("symbol table"), "{}", names.out);
}

/// One live folder with blocks among empty ones is the program: listed
/// first, used without --folder by sources, lift and io, and the default
/// in a .sclb too.
#[test]
fn a_single_nonempty_folder_is_listed_first_and_used_by_default() {
    let dir = scratch("unique-nonempty-folder");
    let root = dir.join("plant");
    write_project(
        &root,
        &[
            Folder {
                id: 1,
                blocks: Vec::new(),
            },
            Folder {
                id: 3,
                blocks: Vec::new(),
            },
            Folder {
                id: 2,
                blocks: vec![Blk::fc(7, CODE, &[])],
            },
        ],
    );
    let p = root.to_str().unwrap();
    let folders = json(&["project", "folders", p]);
    let ids: Vec<&str> = folders
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["00000002", "00000001", "00000003"]);
    let status = json(&["status", p]);
    assert_eq!(status["programs"][0]["id"], "00000002");
    assert_eq!(status["programs"][0]["blocks"], 1);

    let sources = sclbench(&["project", "sources", p]);
    assert!(
        sources.out.contains("FC7"),
        "{}{}",
        sources.out,
        sources.err
    );
    assert!(
        !sources.err.contains("several block folders"),
        "{}",
        sources.err
    );
    let lift = sclbench(&["project", "lift", p, "FC7"]);
    assert!(!lift.err.contains("several block folders"), "{}", lift.err);

    let store = dir.join("plant.sclb");
    import(&root, &store);
    let s = store.to_str().unwrap();
    let folders = json(&["project", "folders", s]);
    assert_eq!(folders[0]["id"], "00000002");
    let status = json(&["status", s]);
    assert_eq!(status["programs"][0]["id"], "00000002");
    let out = dir.join("io.csv");
    let io = sclbench(&["io", "template", s, out.to_str().unwrap()]);
    assert_eq!(io.code, 0, "{}{}", io.out, io.err);
    assert!(fs::read_to_string(&out).unwrap().contains("I 0.0"));
}

/// One synthetic network record of an info subblock body: title NUL,
/// comment NUL, then the statement entries.
fn network_record(title: &[u8], comment: &[u8], entries: &[u8]) -> Vec<u8> {
    let comment_at = 7 + title.len();
    let entries_at = comment_at + comment.len() + 1;
    assert!(comment_at <= 255 && entries_at <= 65535);
    let mut record = vec![
        6,
        comment_at as u8,
        0,
        (entries_at & 0xff) as u8,
        (entries_at >> 8) as u8,
        6,
    ];
    record.extend_from_slice(title);
    record.push(0);
    record.extend_from_slice(comment);
    record.push(0);
    record.extend_from_slice(entries);
    record
}

/// One statement entry: distance from the previous statement, the kind and
/// its comment payload.
fn statement_entry(distance: u16, kind: [u8; 2], payload: &[u8]) -> Vec<u8> {
    let mut entry = Vec::new();
    entry.extend_from_slice(&(payload.len() as u16).to_le_bytes());
    entry.extend_from_slice(&distance.to_le_bytes());
    entry.extend_from_slice(&kind);
    entry.extend_from_slice(payload);
    entry
}

/// The info subblock's SSBPART: the block title and block comment.
fn block_heading(title: &[u8], comment: &[u8]) -> Vec<u8> {
    let comment_at = 4 + title.len();
    assert!(comment_at <= 65535);
    let mut heading = vec![3];
    heading.extend_from_slice(&(comment_at as u16).to_le_bytes());
    heading.extend_from_slice(title);
    heading.push(0);
    heading.extend_from_slice(comment);
    heading.push(0);
    heading
}

fn record_lengths(records: &[&[u8]]) -> Vec<u8> {
    let mut extra = (records.len() as u16).to_le_bytes().to_vec();
    for record in records {
        extra.extend_from_slice(&(record.len() as u16).to_le_bytes());
    }
    extra
}

#[test]
fn project_stl_prints_stored_titles_comments_and_line_comments() {
    let dir = scratch("project-stl-titles-comments");
    let root = dir.join("plant");
    let code: &[u8] = &[0x68, 0x1d, 0x68, 0x1c];
    let code_extra: &[u8] = &[2, 0, 2, 0, 2, 0];
    let heading = block_heading(b"T\xedtle \xe4", b" Block note \xf6\n\nThird\n");
    let first = network_record(
        b"Pump \xe4",
        b" Line one\nLine \xf6",
        &statement_entry(1, [0x80, 0x28], b" first note"),
    );
    let second = network_record(
        b"",
        b"Only second",
        &statement_entry(1, [0x80, 0x28], b"second note"),
    );
    let info_extra = record_lengths(&[first.as_slice(), second.as_slice()]);
    let info = Sub::new(19, &[first, second].concat(), &heading).with_extra(&info_extra);
    let mut block = Blk::fc(1, code, &[]);
    block.subs[0].extra = code_extra.to_vec();
    let block = block.with(info);
    write_project(
        &root,
        &[Folder {
            id: 1,
            blocks: vec![block],
        }],
    );
    let p = root.to_str().unwrap();
    let ran = sclbench(&["project", "stl", p, "FC1"]);
    assert_eq!(ran.code, 0, "{}{}", ran.out, ran.err);
    assert_eq!(
        ran.out,
        "TITLE =T\u{ed}tle \u{e4}\n// Block note \u{f6}\n//\n//Third\n\nNETWORK\nTITLE =Pump \u{e4}\n// Line one\n//Line \u{f6}\n      SET  // first note\nNETWORK\nTITLE =\n//Only second\n      CLR  //second note\n"
    );
    let diff = sclbench(&["project", "diff-text", p, "FC1"]);
    assert_eq!(diff.code, 0, "{}{}", diff.out, diff.err);
    assert_eq!(diff.out, ran.out);
}

#[test]
fn project_stl_prints_empty_offline_fields_and_leaves_an_upload_as_before() {
    let dir = scratch("project-stl-empty-heading");
    let root = dir.join("plant");
    let code: &[u8] = &[0x68, 0x1d, 0x68, 0x1c];
    let code_extra: &[u8] = &[2, 0, 2, 0, 2, 0];
    let heading = block_heading(b"", b"");
    let record = network_record(b"", b"", &[]);
    let info_extra = record_lengths(&[record.as_slice()]);
    let empty_offline =
        Blk::fc(1, code, &[]).with(Sub::new(19, &record, &heading).with_extra(&info_extra));
    let mut empty_offline = empty_offline;
    empty_offline.subs[0].extra = code_extra.to_vec();
    let upload = {
        let mut block = Blk::fc(2, code, &[]);
        block.subs[0].extra = code_extra.to_vec();
        block
    };
    write_project(
        &root,
        &[Folder {
            id: 1,
            blocks: vec![empty_offline, upload],
        }],
    );
    let p = root.to_str().unwrap();
    let offline = sclbench(&["project", "stl", p, "FC1"]);
    assert_eq!(offline.code, 0, "{}{}", offline.out, offline.err);
    assert_eq!(
        offline.out,
        "TITLE =\n\nNETWORK\nTITLE =\n      SET\nNETWORK\nTITLE =\n      CLR\n"
    );
    let uploaded = sclbench(&["project", "stl", p, "FC2"]);
    assert_eq!(uploaded.code, 0, "{}{}", uploaded.out, uploaded.err);
    assert_eq!(
        uploaded.out,
        "NETWORK\nTITLE =\n      SET\nNETWORK\nTITLE =\n      CLR\n"
    );
}

#[test]
fn an_unreadable_title_record_prints_no_wrong_text() {
    let dir = scratch("project-stl-bad-record");
    let root = dir.join("plant");
    let code: &[u8] = &[0x68, 0x1d];
    let code_extra: &[u8] = &[1, 0, 2, 0];
    let heading = block_heading(b"Heading", b"");
    let bad = vec![6, 0xff, 0, 5, 0, b'L', b'e', b'a', b'k'];
    let info_extra = record_lengths(&[bad.as_slice()]);
    let mut block =
        Blk::fc(1, code, &[]).with(Sub::new(19, &bad, &heading).with_extra(&info_extra));
    block.subs[0].extra = code_extra.to_vec();
    write_project(
        &root,
        &[Folder {
            id: 1,
            blocks: vec![block],
        }],
    );
    let ran = sclbench(&["project", "stl", root.to_str().unwrap(), "FC1"]);
    assert_eq!(ran.code, 0, "{}{}", ran.out, ran.err);
    assert_eq!(ran.out, "TITLE =Heading\n\nNETWORK\nTITLE =\n      SET\n");
    assert!(
        !ran.out.contains("Leak") && !ran.out.contains("Bad"),
        "{}",
        ran.out
    );
}

#[test]
fn project_stl_prints_standalone_comments_blank_lines_and_every_kind_high_byte() {
    let dir = scratch("project-stl-entry-kinds");
    let root = dir.join("plant");
    let code: &[u8] = &[0x68, 0x1d, 0x68, 0x1c, 0x68, 0x1d, 0x68, 0x1c];
    let code_extra: &[u8] = &[1, 0, 8, 0];
    let heading = block_heading(b"Heading", b"");
    let mut entries = statement_entry(0, [0x00, 0x36], b"top");
    entries.extend(statement_entry(0, [0x20, 0x36], b""));
    entries.extend(statement_entry(1, [0x80, 0x36], b" one"));
    entries.extend(statement_entry(0, [0x20, 0x00], b""));
    entries.extend(statement_entry(1, [0x80, 0x38], b" two"));
    entries.extend(statement_entry(0, [0x00, 0x00], b""));
    entries.extend(statement_entry(1, [0x20, 0xff], b""));
    entries.extend(statement_entry(0, [0x80, 0x28], b" three"));
    entries.extend(statement_entry(1, [0x80, 0x2e], b" four"));
    entries.extend(statement_entry(0, [0x20, 0x36], b""));
    entries.extend(statement_entry(0, [0x00, 0x36], b"end"));
    let record = network_record(b"Net", b"", &entries);
    let info_extra = record_lengths(&[record.as_slice()]);
    let mut block =
        Blk::fc(1, code, &[]).with(Sub::new(19, &record, &heading).with_extra(&info_extra));
    block.subs[0].extra = code_extra.to_vec();
    write_project(
        &root,
        &[Folder {
            id: 1,
            blocks: vec![block],
        }],
    );
    let p = root.to_str().unwrap();
    let ran = sclbench(&["project", "stl", p, "FC1"]);
    assert_eq!(ran.code, 0, "{}{}", ran.out, ran.err);
    assert_eq!(
        ran.out,
        "TITLE =Heading\n\nNETWORK\nTITLE =Net\n//top\n\n      SET  // one\n\n      CLR  // two\n//\n      SET  // three\n\n      CLR  // four\n\n//end\n"
    );
    let diff = sclbench(&["project", "diff-text", p, "FC1"]);
    assert_eq!(diff.code, 0, "{}{}", diff.out, diff.err);
    assert_eq!(diff.out, ran.out);
}

#[test]
fn project_stl_places_a_calls_entries_on_its_argument_lines() {
    let dir = scratch("project-stl-call-entries");
    let root = dir.join("plant");
    let call: &[u8] = &[
        0x10, 0x01, 0x41, 0x60, 0x00, 0x52, 0x30, 0x03, 0x00, 0x05, 0x7E, 0x66, 0x00, 0x53, 0x3D,
        0x67, 0x70, 0x0B, 0x00, 0x04, 0x87, 0x00, 0x02, 0x98, 0x10, 0x02,
    ];
    let code_extra: &[u8] = &[1, 0, call.len() as u8, 0];
    let heading = block_heading(b"Heading", b"");
    let mut entries = statement_entry(0, [0x00, 0x36], b"top");
    entries.extend(statement_entry(1, [0x80, 0x36], b" call"));
    entries.extend(statement_entry(0, [0x00, 0x36], b" after call"));
    entries.extend(statement_entry(1, [0x80, 0x36], b" arg"));
    entries.extend(statement_entry(0, [0x20, 0x36], b""));
    let record = network_record(b"Call", b"", &entries);
    let info_extra = record_lengths(&[record.as_slice()]);
    let mut caller =
        Blk::fc(1, call, &[]).with(Sub::new(19, &record, &heading).with_extra(&info_extra));
    caller.subs[0].extra = code_extra.to_vec();
    let callee = Blk::fc(103, &[0x65, 0x00], &[1, 0, 0, 2, 0, 0, 0, 5, 1]);
    write_project(
        &root,
        &[Folder {
            id: 1,
            blocks: vec![caller, callee],
        }],
    );
    let p = root.to_str().unwrap();
    let ran = sclbench(&["project", "stl", p, "FC1"]);
    assert_eq!(ran.code, 0, "{}{}", ran.out, ran.err);
    assert_eq!(
        ran.out,
        "TITLE =Heading\n\nNETWORK\nTITLE =Call\n//top\n      CALL FC 103 (  // call\n// after call\nIN0 := 5)  // arg\n\n"
    );
}

/// A synthetic project with FC7 (and optionally other blocks) in live
/// folder 6, linked to source container 3.
fn extraction_project(
    name: &str,
    blocks: Vec<Blk>,
    sources: &[(&str, &str, &str)],
) -> (std::path::PathBuf, std::path::PathBuf) {
    let dir = scratch(name);
    let root = dir.join("plant");
    write_project(
        &root,
        &[
            Folder {
                id: 4,
                blocks: Vec::new(),
            },
            Folder { id: 6, blocks },
        ],
    );
    write_programs_and_links(&root, &[("Line A", 2)], &[(3, 6)]);
    write_sources(&root, &[(3, sources)]);
    (root, dir)
}

#[test]
fn project_sources_extracts_the_exact_awl_slice_and_refuses_an_existing_file() {
    let source = "FUNCTION FC 7 : VOID\r\nTITLE =\r\nBEGIN\r\n  U E 1.0;\r\nEND_FUNCTION\r\nFUNCTION FC 8 : VOID\r\nBEGIN\r\nEND_FUNCTION\r\n";
    let (root, dir) = extraction_project(
        "extract-slice",
        vec![Blk::fc(7, CODE, &[])],
        &[("Source A", "00000001.AWL", source)],
    );
    let p = root.to_str().unwrap();
    let out = dir.join("fc7.awl");

    let ran = sclbench(&[
        "project",
        "sources",
        p,
        "--extract",
        "FC7",
        "--out",
        out.to_str().unwrap(),
    ]);
    assert_eq!(ran.code, 0, "{}{}", ran.out, ran.err);
    assert!(ran.out.is_empty(), "{}", ran.out);
    assert_eq!(
        fs::read(&out).unwrap(),
        source.split("FUNCTION FC 8").next().unwrap().as_bytes()
    );

    let again = sclbench(&[
        "project",
        "sources",
        p,
        "--extract",
        "FC7",
        "--out",
        out.to_str().unwrap(),
    ]);
    assert_eq!(again.code, 1, "{}{}", again.out, again.err);
    assert!(again.err.contains("already exists"), "{}", again.err);
    assert_eq!(
        fs::read(&out).unwrap(),
        source.split("FUNCTION FC 8").next().unwrap().as_bytes()
    );
}

#[test]
fn project_sources_extract_translates_german_stl_and_prints_pair_counts() {
    let source = "FUNCTION FC 7 : VOID\nBEGIN\n  U E 1.0;\n  SPB end;\nend: BE;\nEND_FUNCTION\n";
    let (root, dir) = extraction_project(
        "extract-translate",
        vec![Blk::fc(7, CODE, &[])],
        &[("Source A", "00000001.AWL", source)],
    );
    let p = root.to_str().unwrap();
    let out = dir.join("fc7_en.awl");

    let ran = sclbench(&[
        "project",
        "sources",
        p,
        "--extract",
        "FC7",
        "--out",
        out.to_str().unwrap(),
        "--mnemonics",
        "english",
    ]);
    assert_eq!(ran.code, 0, "{}{}", ran.out, ran.err);
    let text = fs::read_to_string(&out).unwrap();
    assert_eq!(
        text,
        "FUNCTION FC 7 : VOID\nBEGIN\n  A I 1.0;\n  JC end;\nend: BE;\nEND_FUNCTION\n"
    );
    assert!(ran.out.contains("FC7: 2 statements changed"), "{}", ran.out);
    assert!(ran.out.lines().any(|l| l == "U -> A 1"), "{}", ran.out);
    assert!(ran.out.lines().any(|l| l == "E -> I 1"), "{}", ran.out);
    assert!(ran.out.lines().any(|l| l == "SPB -> JC 1"), "{}", ran.out);
}

#[test]
fn project_sources_extract_refuses_bad_sources_and_writes_no_file() {
    let (root, dir) = extraction_project(
        "extract-refusals",
        vec![Blk::fc(7, CODE, &[]), Blk::fc(8, CODE, &[])],
        &[
            (
                "German",
                "00000001.AWL",
                "FUNCTION FC 7 : VOID\nBEGIN\n  L Y 1.0;\nEND_FUNCTION\n",
            ),
            (
                "English",
                "00000002.AWL",
                "FUNCTION FC 8 : VOID\nBEGIN\n  A I 1.0;\nEND_FUNCTION\n",
            ),
        ],
    );
    let p = root.to_str().unwrap();
    let out = dir.join("out.awl");

    let unknown = sclbench(&[
        "project",
        "sources",
        p,
        "--extract",
        "FC7",
        "--out",
        out.to_str().unwrap(),
        "--mnemonics",
        "english",
    ]);
    assert_eq!(unknown.code, 1, "{}{}", unknown.out, unknown.err);
    assert!(
        unknown.err.contains("source German line 3"),
        "{}",
        unknown.err
    );
    assert!(
        unknown.err.contains("unknown operand 'Y'"),
        "{}",
        unknown.err
    );
    assert!(!out.exists());

    let english = sclbench(&[
        "project",
        "sources",
        p,
        "--extract",
        "FC8",
        "--out",
        out.to_str().unwrap(),
        "--mnemonics",
        "english",
    ]);
    assert_eq!(english.code, 1, "{}{}", english.out, english.err);
    assert!(
        english.err.contains("source English line 3"),
        "{}",
        english.err
    );
    assert!(
        english.err.contains("already in English"),
        "{}",
        english.err
    );
    assert!(!out.exists());

    let bad_language = sclbench(&[
        "project",
        "sources",
        p,
        "--extract",
        "FC7",
        "--out",
        out.to_str().unwrap(),
        "--mnemonics",
        "french",
    ]);
    assert_eq!(
        bad_language.code, 1,
        "{}{}",
        bad_language.out, bad_language.err
    );
    assert!(
        bad_language.err.contains("only english is supported"),
        "{}",
        bad_language.err
    );
    assert!(!out.exists());
}

#[test]
fn project_sources_extract_refuses_scl_no_source_and_two_sources() {
    let scl = "FUNCTION FC 7 : VOID\nBEGIN\nEND_FUNCTION\n";
    let (root, dir) = extraction_project(
        "extract-scl",
        vec![Blk::fc(7, CODE, &[])],
        &[("Scl", "00000001.SCL", scl)],
    );
    let p = root.to_str().unwrap();
    let out = dir.join("scl.awl");
    let ran = sclbench(&[
        "project",
        "sources",
        p,
        "--extract",
        "FC7",
        "--out",
        out.to_str().unwrap(),
    ]);
    assert_eq!(ran.code, 1, "{}{}", ran.out, ran.err);
    assert!(ran.err.contains("source Scl line 1"), "{}", ran.err);
    assert!(ran.err.contains("SCL source"), "{}", ran.err);
    assert!(!out.exists());

    let (root, dir) = extraction_project(
        "extract-none",
        vec![Blk::fc(8, CODE, &[])],
        &[("Scl", "00000001.SCL", scl)],
    );
    let p = root.to_str().unwrap();
    let out = dir.join("none.awl");
    let ran = sclbench(&[
        "project",
        "sources",
        p,
        "--extract",
        "FC8",
        "--out",
        out.to_str().unwrap(),
    ]);
    assert_eq!(ran.code, 1, "{}{}", ran.out, ran.err);
    assert!(ran.err.contains("no source defines it"), "{}", ran.err);
    assert!(!out.exists());

    let awl = "FUNCTION FC 7 : VOID\nBEGIN\nEND_FUNCTION\n";
    let other = "FUNCTION FC 7 : VOID\nBEGIN\n  U E 1.0;\nEND_FUNCTION\n";
    let (root, dir) = extraction_project(
        "extract-two",
        vec![Blk::fc(7, CODE, &[])],
        &[("One", "00000001.AWL", awl), ("Two", "00000002.AWL", other)],
    );
    let p = root.to_str().unwrap();
    let out = dir.join("two.awl");
    let ran = sclbench(&[
        "project",
        "sources",
        p,
        "--extract",
        "FC7",
        "--out",
        out.to_str().unwrap(),
    ]);
    assert_eq!(ran.code, 1, "{}{}", ran.out, ran.err);
    assert!(ran.err.contains("two sources define it"), "{}", ran.err);
    assert!(ran.err.contains("source One lines 1-3"), "{}", ran.err);
    assert!(ran.err.contains("source Two lines 1-4"), "{}", ran.err);
    assert!(ran.err.contains("no time"), "{}", ran.err);
    assert!(
        ran.err.contains("same as the block") || ran.err.contains("differs from the block"),
        "{}",
        ran.err
    );
    assert!(
        ran.err.lines().last().unwrap().contains("--source"),
        "{}",
        ran.err
    );
    assert!(!out.exists());
}

#[test]
fn project_sources_extract_source_picks_each_slice_and_ignores_case() {
    let one = "FUNCTION FC 7 : VOID\nBEGIN\n  U E 1.0;\nEND_FUNCTION\n";
    let two = "FUNCTION FC 7 : VOID\nBEGIN\n  U E 2.0;\nEND_FUNCTION\n";
    let other = "FUNCTION FC 8 : VOID\nBEGIN\n  U E 3.0;\nEND_FUNCTION\n";
    let (root, dir) = extraction_project(
        "extract-source",
        vec![Blk::fc(7, CODE, &[]), Blk::fc(8, CODE, &[])],
        &[
            ("One", "00000001.AWL", one),
            ("Two", "00000002.AWL", two),
            ("Other", "00000003.AWL", other),
        ],
    );
    let p = root.to_str().unwrap();

    let out = dir.join("one.awl");
    let ran = sclbench(&[
        "project",
        "sources",
        p,
        "--extract",
        "FC7",
        "--out",
        out.to_str().unwrap(),
        "--source",
        "One",
    ]);
    assert_eq!(ran.code, 0, "{}{}", ran.out, ran.err);
    assert_eq!(fs::read(&out).unwrap(), one.as_bytes());

    let out = dir.join("two.awl");
    let ran = sclbench(&[
        "project",
        "sources",
        p,
        "--extract",
        "FC7",
        "--out",
        out.to_str().unwrap(),
        "--source",
        "two",
    ]);
    assert_eq!(ran.code, 0, "{}{}", ran.out, ran.err);
    assert_eq!(fs::read(&out).unwrap(), two.as_bytes());

    let out = dir.join("unknown.awl");
    let ran = sclbench(&[
        "project",
        "sources",
        p,
        "--extract",
        "FC7",
        "--out",
        out.to_str().unwrap(),
        "--source",
        "Missing",
    ]);
    assert_eq!(ran.code, 1, "{}{}", ran.out, ran.err);
    assert!(ran.err.contains("no such source"), "{}", ran.err);
    assert!(ran.err.contains("source One lines 1-4"), "{}", ran.err);
    assert!(ran.err.contains("source Two lines 1-4"), "{}", ran.err);
    assert!(!out.exists());

    let out = dir.join("other.awl");
    let ran = sclbench(&[
        "project",
        "sources",
        p,
        "--extract",
        "FC7",
        "--out",
        out.to_str().unwrap(),
        "--source",
        "Other",
    ]);
    assert_eq!(ran.code, 1, "{}{}", ran.out, ran.err);
    assert!(ran.err.contains("does not define FC7"), "{}", ran.err);
    assert!(ran.err.contains("source One lines 1-4"), "{}", ran.err);
    assert!(ran.err.contains("source Two lines 1-4"), "{}", ran.err);
    assert!(!out.exists());
}

#[test]
fn project_sources_extract_identical_slices_extract_and_say_which_agree() {
    let lf = "FUNCTION FC 7 : VOID\nBEGIN\n  U E 2.0;\nEND_FUNCTION\n";
    let crlf = lf.replace('\n', "\r\n");
    let (root, dir) = extraction_project(
        "extract-identical",
        vec![Blk::fc(7, CODE, &[])],
        &[
            ("One", "00000001.AWL", crlf.as_str()),
            ("Two", "00000002.AWL", lf),
        ],
    );
    let p = root.to_str().unwrap();
    let out = dir.join("same.awl");
    let ran = sclbench(&[
        "project",
        "sources",
        p,
        "--extract",
        "FC7",
        "--out",
        out.to_str().unwrap(),
    ]);
    assert_eq!(ran.code, 0, "{}{}", ran.out, ran.err);
    assert!(ran.out.is_empty(), "{}", ran.out);
    assert!(ran.err.contains("One"), "{}", ran.err);
    assert!(ran.err.contains("Two"), "{}", ran.err);
    assert!(ran.err.contains("agree"), "{}", ran.err);
    assert_eq!(fs::read(&out).unwrap(), crlf.as_bytes());
}

#[test]
fn project_sources_extract_source_is_looked_up_in_the_chosen_program() {
    let dir = scratch("extract-two-programs");
    let root = dir.join("plant");
    let one = "FUNCTION FC 7 : VOID\nBEGIN\n  U E 1.0;\nEND_FUNCTION\n";
    let two = "FUNCTION FC 7 : VOID\nBEGIN\n  U E 2.0;\nEND_FUNCTION\n";
    write_project(
        &root,
        &[
            Folder {
                id: 6,
                blocks: vec![Blk::fc(7, CODE, &[])],
            },
            Folder {
                id: 7,
                blocks: vec![Blk::fc(7, CODE, &[])],
            },
        ],
    );
    write_programs_and_links(&root, &[("Line A", 2), ("Line B", 3)], &[(2, 6), (3, 7)]);
    write_sources(
        &root,
        &[
            (2, &[("Shared", "00000001.AWL", one)]),
            (3, &[("Shared", "00000001.AWL", two)]),
        ],
    );
    let p = root.to_str().unwrap();
    for (folder, text) in [("00000006", one), ("00000007", two)] {
        let out = dir.join(format!("{folder}.awl"));
        let ran = sclbench(&[
            "project",
            "sources",
            p,
            "--folder",
            folder,
            "--extract",
            "FC7",
            "--out",
            out.to_str().unwrap(),
            "--source",
            "shared",
        ]);
        assert_eq!(ran.code, 0, "{}{}", ran.out, ran.err);
        assert_eq!(fs::read(&out).unwrap(), text.as_bytes());
    }
}

#[test]
fn project_sources_extract_mnemonics_english_with_source() {
    let one = "FUNCTION FC 7 : VOID\nBEGIN\n  U E 1.0;\n  SPB end;\nend: BE;\nEND_FUNCTION\n";
    let two = "FUNCTION FC 7 : VOID\nBEGIN\n  U E 2.0;\n  SPB stop;\nstop: BE;\nEND_FUNCTION\n";
    let (root, dir) = extraction_project(
        "extract-source-en",
        vec![Blk::fc(7, CODE, &[])],
        &[("One", "00000001.AWL", one), ("Two", "00000002.AWL", two)],
    );
    let p = root.to_str().unwrap();
    let out = dir.join("two_en.awl");
    let ran = sclbench(&[
        "project",
        "sources",
        p,
        "--extract",
        "FC7",
        "--out",
        out.to_str().unwrap(),
        "--source",
        "Two",
        "--mnemonics",
        "english",
    ]);
    assert_eq!(ran.code, 0, "{}{}", ran.out, ran.err);
    let text = fs::read_to_string(&out).unwrap();
    assert_eq!(
        text,
        "FUNCTION FC 7 : VOID\nBEGIN\n  A I 2.0;\n  JC stop;\nstop: BE;\nEND_FUNCTION\n"
    );
    assert!(ran.out.contains("FC7: 2 statements changed"), "{}", ran.out);
    assert!(ran.out.lines().any(|l| l == "U -> A 1"), "{}", ran.out);
    assert!(ran.out.lines().any(|l| l == "E -> I 1"), "{}", ran.out);
    assert!(ran.out.lines().any(|l| l == "SPB -> JC 1"), "{}", ran.out);
}

#[test]
fn project_sources_extract_conflicts_with_diff_and_json() {
    let awl = "FUNCTION FC 7 : VOID\nBEGIN\nEND_FUNCTION\n";
    let (root, dir) = extraction_project(
        "extract-conflicts",
        vec![Blk::fc(7, CODE, &[])],
        &[("One", "00000001.AWL", awl)],
    );
    let p = root.to_str().unwrap();
    let out = dir.join("conflict.awl");
    for extra in ["--diff", "--json"] {
        let mut args = vec![
            "project",
            "sources",
            p,
            "--extract",
            "FC7",
            "--out",
            out.to_str().unwrap(),
        ];
        if extra == "--diff" {
            args.extend(["--diff", "FC7"]);
        } else {
            args.push("--json");
        }
        let ran = sclbench(&args);
        assert_ne!(ran.code, 0, "{}{}", ran.out, ran.err);
        assert!(!out.exists());
    }
    let missing_out = sclbench(&["project", "sources", p, "--extract", "FC7"]);
    assert_ne!(
        missing_out.code, 0,
        "{}{}",
        missing_out.out, missing_out.err
    );
    let no_extract = sclbench(&["project", "sources", p, "--source", "One"]);
    assert_ne!(no_extract.code, 0, "{}{}", no_extract.out, no_extract.err);
}

/// `sclbench sysif`: the Standard Library interface table made from a
/// synthetic library project and kept in the user's cache.
mod sysif_cases {
    use super::common;
    use common::{Blk, Folder, Sub};
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::process::Command;

    const HEADER: &str = "# Interfaces of the SFCs and SFBs of STEP 7's Standard Library, from tools/gen_sysif.py.\n";

    const SFC60_TEXT: &str =
        "VAR_INPUT\n   go : BOOL;\nEND_VAR\nVAR_OUTPUT\n   done : INT;\nEND_VAR\n";
    const SFC60_OTHER: &str =
        "VAR_INPUT\n   start : BOOL;\nEND_VAR\nVAR_OUTPUT\n   done : INT;\nEND_VAR\n";
    const SFB77_TEXT: &str = "VAR_INPUT\n   go : BOOL;\nEND_VAR\nVAR_OUTPUT\n   done : INT;\nEND_VAR\nVAR\n   state : BYTE;\nEND_VAR\n";

    /// An SFC record: one BOOL input, one INT output.
    fn sfc(number: u32, text: &str) -> Blk {
        let record = [1, 0, 0, 4, 0, 0, 0, 1, 1, 5, 2];
        Blk {
            typ: 13,
            number,
            subs: vec![
                Sub::new(13, &[0x65, 0], &record),
                Sub::new(7, text.as_bytes(), &[]),
            ],
        }
    }

    /// An SFB record: one BOOL input, one INT output, one BYTE static.
    fn sfb(number: u32, text: &str) -> Blk {
        let record = [1, 0, 0, 6, 0, 0, 0, 1, 1, 5, 2, 2, 4];
        Blk {
            typ: 15,
            number,
            subs: vec![
                Sub::new(15, &[0x65, 0], &record),
                Sub::new(9, text.as_bytes(), &[]),
            ],
        }
    }

    fn library(root: &Path, folders: &[Folder]) {
        common::write_project(root, folders);
    }

    fn isolated(base: &Path) -> (PathBuf, Vec<(&'static str, String)>) {
        let xdg = base.join("xdg");
        let home = base.join("home");
        fs::create_dir_all(&xdg).unwrap();
        fs::create_dir_all(&home).unwrap();
        let env = vec![
            ("XDG_CACHE_HOME", xdg.display().to_string()),
            ("HOME", home.display().to_string()),
            ("LOCALAPPDATA", base.join("local").display().to_string()),
            ("APPDATA", base.join("roaming").display().to_string()),
            ("USERPROFILE", home.display().to_string()),
        ];
        let cache = if cfg!(windows) {
            base.join("local").join("sclbench").join("cache")
        } else {
            xdg.join("sclbench")
        };
        (cache, env)
    }

    /// A build with the table embedded always uses it, so the kept-table and
    /// no-table cases only run in a build without one; `resolve_with`'s unit tests
    /// cover the choice in both kinds of build.
    fn without_built_in() -> bool {
        sclbench_mc7::built_in_system_library()
    }

    fn run(args: &[&str], env: &[(&str, String)]) -> common::Ran {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_sclbench"));
        cmd.args(args);
        for (k, v) in env {
            cmd.env(k, v);
        }
        let out = cmd.output().unwrap();
        common::Ran {
            code: out.status.code().unwrap(),
            out: String::from_utf8(out.stdout).unwrap(),
            err: String::from_utf8(out.stderr).unwrap(),
        }
    }

    fn two_block_library(root: &Path) {
        library(
            root,
            &[Folder {
                id: 1,
                blocks: vec![
                    sfc(60, SFC60_TEXT),
                    sfb(77, SFB77_TEXT),
                    Blk::fc(7, &[0x65, 0], &[]),
                ],
            }],
        );
    }

    const ORDERED_TABLE: &str = "# Interfaces of the SFCs and SFBs of STEP 7's Standard Library, from tools/gen_sysif.py.\n== SFC60\nVAR_INPUT\n   go : BOOL;\nEND_VAR\nVAR_OUTPUT\n   done : INT;\nEND_VAR\n== SFB77\nVAR_INPUT\n   go : BOOL;\nEND_VAR\nVAR_OUTPUT\n   done : INT;\nEND_VAR\nVAR\n   state : BYTE;\nEND_VAR\n";

    #[test]
    fn every_sfc_and_sfb_once_sfcs_first_other_blocks_left_out() {
        let base = common::scratch("sysif-build-out");
        let lib = base.join("lib");
        two_block_library(&lib);
        let out = base.join("table.txt");
        let r = common::sclbench(&[
            "sysif".as_ref(),
            "build".as_ref(),
            lib.as_os_str(),
            "--out".as_ref(),
            out.as_os_str(),
        ]);
        assert_eq!(r.code, 0, "{}{}", r.out, r.err);
        assert!(r.out.contains("2 blocks, 0 conflicts"), "{}", r.out);
        assert_eq!(fs::read_to_string(&out).unwrap(), ORDERED_TABLE);
        assert!(ORDERED_TABLE.starts_with(HEADER));
    }

    #[test]
    fn a_manual_build_keeps_the_table_in_the_user_cache() {
        if without_built_in() {
            return;
        }
        let base = common::scratch("sysif-kept");
        let lib = base.join("lib");
        two_block_library(&lib);
        let (cache, env) = isolated(&base);
        let r = run(&["sysif", "build", &lib.display().to_string()], &env);
        assert_eq!(r.code, 0, "{}{}", r.out, r.err);
        let table = cache.join("sysif.txt");
        assert_eq!(fs::read_to_string(&table).unwrap(), ORDERED_TABLE);
        let marker = fs::read_to_string(cache.join("sysif.meta")).unwrap();
        assert!(marker.contains("table_sha256"), "{marker}");
        assert!(marker.contains("library"), "{marker}");
        let status = run(&["sysif", "status"], &env);
        assert_eq!(status.code, 0, "{}{}", status.out, status.err);
        assert!(
            status
                .out
                .contains(&format!("table: kept at {}", table.display())),
            "{}{}",
            status.out,
            status.err
        );
        assert!(status.out.contains("blocks: 2"), "{}", status.out);
        assert!(status.err.is_empty(), "{}", status.err);
    }

    #[test]
    fn a_kept_table_is_used_without_a_library() {
        if without_built_in() {
            return;
        }
        let base = common::scratch("sysif-cache-only");
        let lib = base.join("lib");
        two_block_library(&lib);
        let (cache, env) = isolated(&base);
        let build = run(&["sysif", "build", &lib.display().to_string()], &env);
        assert_eq!(build.code, 0, "{}{}", build.out, build.err);
        fs::remove_dir_all(&lib).unwrap();
        let status = run(&["sysif", "status"], &env);
        assert_eq!(status.code, 0, "{}{}", status.out, status.err);
        assert!(
            status.out.contains("table: kept at"),
            "{}{}",
            status.out,
            status.err
        );
        assert!(status.err.is_empty(), "{}", status.err);
        assert!(cache.join("sysif.txt").exists());
    }

    #[test]
    fn a_broken_or_stale_kept_file_is_not_used() {
        if without_built_in() {
            return;
        }
        let base = common::scratch("sysif-broken");
        let lib = base.join("lib");
        two_block_library(&lib);
        let (cache, env) = isolated(&base);
        fs::create_dir_all(&cache).unwrap();
        fs::write(cache.join("sysif.txt"), "not a table\n").unwrap();
        let status = run(&["sysif", "status"], &env);
        assert_eq!(status.code, 0, "{}{}", status.out, status.err);
        assert!(
            status.out.contains("table: none"),
            "{}{}",
            status.out,
            status.err
        );
        assert!(
            status.err.contains("broken")
                && status.err.contains("SFC/SFB stubs keep positional names"),
            "{}",
            status.err
        );
        assert_eq!(status.err.lines().count(), 1, "{}", status.err);

        let build = run(&["sysif", "build", &lib.display().to_string()], &env);
        assert_eq!(build.code, 0, "{}{}", build.out, build.err);
        fs::write(
            cache.join("sysif.txt"),
            format!("{ORDERED_TABLE}   EXTRA : INT;\n"),
        )
        .unwrap();
        let status = run(&["sysif", "status"], &env);
        assert_eq!(status.code, 0, "{}{}", status.out, status.err);
        assert!(
            status.out.contains("table: none"),
            "{}{}",
            status.out,
            status.err
        );
        assert!(status.err.contains("stale"), "{}", status.err);
        assert_eq!(status.err.lines().count(), 1, "{}", status.err);
    }

    #[test]
    fn no_library_works_on_with_one_short_line() {
        if without_built_in() {
            return;
        }
        let base = common::scratch("sysif-none");
        let (_cache, env) = isolated(&base);
        let status = run(&["sysif", "status"], &env);
        assert_eq!(status.code, 0, "{}{}", status.out, status.err);
        assert!(
            status.out.contains("table: none"),
            "{}{}",
            status.out,
            status.err
        );
        assert!(
            status.err.contains("SFC/SFB stubs keep positional names"),
            "{}",
            status.err
        );
        assert!(
            status.err.contains("sclbench sysif build STDLIB"),
            "{}",
            status.err
        );
        assert_eq!(status.err.lines().count(), 1, "{}", status.err);
    }

    #[test]
    fn two_folders_with_different_texts_keep_the_first_and_report_a_conflict() {
        let base = common::scratch("sysif-conflict");
        let lib = base.join("lib");
        // Folder 2 is listed first and holds the plain text.
        library(
            &lib,
            &[
                Folder {
                    id: 2,
                    blocks: vec![sfc(60, SFC60_TEXT)],
                },
                Folder {
                    id: 1,
                    blocks: vec![sfc(60, SFC60_OTHER)],
                },
            ],
        );
        let out = base.join("table.txt");
        let r = common::sclbench(&[
            "sysif".as_ref(),
            "build".as_ref(),
            lib.as_os_str(),
            "--out".as_ref(),
            out.as_os_str(),
        ]);
        assert_eq!(r.code, 1, "{}{}", r.out, r.err);
        assert!(r.err.contains("conflict SFC60"), "{}", r.err);
        assert!(r.err.contains("start : BOOL"), "{}", r.err);
        assert!(r.out.contains("1 blocks, 1 conflicts"), "{}", r.out);
        let text = fs::read_to_string(&out).unwrap();
        assert!(text.contains("   go : BOOL;"), "{text}");
        assert!(!text.contains("start : BOOL"), "{text}");
    }

    #[test]
    fn a_missing_library_names_its_path_and_writes_nothing() {
        let base = common::scratch("sysif-missing");
        let missing = base.join("no-such-library");
        let out = base.join("table.txt");
        let r = common::sclbench(&[
            "sysif".as_ref(),
            "build".as_ref(),
            missing.as_os_str(),
            "--out".as_ref(),
            out.as_os_str(),
        ]);
        assert_eq!(r.code, 1, "{}{}", r.out, r.err);
        assert!(r.err.contains(&missing.display().to_string()), "{}", r.err);
        assert!(!out.exists());
    }

    #[test]
    fn a_built_in_table_wins_over_a_kept_or_broken_one() {
        if !sclbench_mc7::built_in_system_library() {
            return;
        }
        let base = common::scratch("sysif-builtin");
        let (cache, env) = isolated(&base);
        fs::create_dir_all(&cache).unwrap();
        fs::write(cache.join("sysif.txt"), "garbage\n").unwrap();
        let status = run(&["sysif", "status"], &env);
        assert_eq!(status.code, 0, "{}{}", status.out, status.err);
        assert!(
            status.out.contains("table: built-in"),
            "{}{}",
            status.out,
            status.err
        );
        assert!(status.err.is_empty(), "{}", status.err);
    }
}
#[test]
fn diff_text_never_shows_offline_start_values_for_an_upload_without_them() {
    let dir = scratch("diff-text-db-names");
    let interface: &[u8] = &[5, 0, 0, 5, 0, 0, 0, 0x11, 4, 1, 5, 4];
    let text = "DATA_BLOCK DB 20\nTITLE =\nVERSION : 0.1\nSTRUCT\n   Run : INT := 1;\nEND_STRUCT ;\nBEGIN\n   Run := 1;\nEND_DATA_BLOCK\n";
    let offline_db = Blk::db(20, interface, &[0, 0]).with(Sub::new(6, text.as_bytes(), &[]));
    let upload_db = Blk::db(20, interface, &[0, 0]);
    let offline = dir.join("offline");
    let upload = dir.join("upload");
    write_project(
        &offline,
        &[Folder {
            id: 1,
            blocks: vec![offline_db],
        }],
    );
    write_project(
        &upload,
        &[Folder {
            id: 1,
            blocks: vec![upload_db],
        }],
    );
    let donor = format!("{}:00000001", offline.display());
    let up = upload.to_str().unwrap();
    let ran = sclbench(&[
        "project",
        "diff-text",
        up,
        "DB20",
        "--folder",
        "1",
        "--names-from",
        &donor,
        "--json",
    ]);
    assert_eq!(ran.code, 0, "{}{}", ran.out, ran.err);
    let answer: serde_json::Value = serde_json::from_str(&ran.out).unwrap();
    assert_eq!(answer["names_from"], true, "{answer} err={}", ran.err);
    assert_eq!(answer["initial_values"], false, "{answer}");
    let shown = answer["text"].as_str().unwrap();
    assert!(shown.contains("Run : INT ;"), "{shown}");
    assert!(!shown.contains(":= 1"), "{shown}");
    assert!(!shown.contains(":= 5"), "{shown}");

    let answer = json(&["project", "diff-text", up, "DB20", "--folder", "1"]);
    assert_eq!(answer["initial_values"], false, "{answer}");
    let shown = answer["text"].as_str().unwrap();
    assert!(!shown.contains(":="), "{shown}");
    assert!(shown.contains("STAT0 : INT ;"), "{shown}");
}
