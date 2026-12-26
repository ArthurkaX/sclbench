//! A patch into the copy written before, against the fake STEP 7 (`ops::tests::Fake`, its sync
//! folder made by a real 2 STEP 7 → Disk) and the fake sclbench of the write's tests.

use super::super::tests::{Bench, step_names};
use super::super::*;
use crate::ops::tests::Fake;
use crate::symbols::Row;
use std::sync::{Arc, Mutex};

const PATCH: &str = "SFC1\tlibrary\nFC1\tcopy\nFC3\trestore\nFB2\tfb2_Motor.scl\n";
const FB2: &str =
    "FUNCTION_BLOCK FB2\nVAR_INPUT\n  run : BOOL;\nEND_VAR\nBEGIN\nEND_FUNCTION_BLOCK\n";

struct Patch {
    b: Bench,
    /// The fake STEP 7's writes, compiles and copies, in order.
    seen: Arc<Mutex<Vec<String>>>,
    /// The run's meter at each of them.
    meter: Arc<Mutex<Vec<String>>>,
    sync: SyncDir,
}

impl Patch {
    /// The copy a first write made (its sync folder linked to the .sclb, committed) and a
    /// build whose `patch.txt` is `patch`.
    fn new(tag: &str, patch: &str) -> Patch {
        Patch::holding(tag, patch, &[])
    }

    /// `new` with STEP 7's symbol table holding `table` when the first write's sync read it.
    fn holding(tag: &str, patch: &str, table: &[Row]) -> Patch {
        Patch::with(tag, patch, |fake| fake.table = table.to_vec())
    }

    /// `new` with STEP 7 as `change` makes it before the first write's sync reads it.
    fn with(tag: &str, patch: &str, change: impl FnOnce(&mut Fake)) -> Patch {
        let mut b = Bench::new(tag);
        let copy = b.request.copy_to.clone();
        std::fs::create_dir_all(copy.join("ombstx")).unwrap();
        std::fs::write(copy.join("plant.s7p"), "s7p").unwrap();
        std::fs::write(copy.join("ombstx/SUBBLK.DBF"), "blocks").unwrap();
        b.request.existing = true;
        b.request.order = PATCH_ORDER.into();
        let mut fake = Fake::new(&[
            ("FC1", "FUNCTION FC 1\nEND_FUNCTION\n"),
            ("FB2", "FUNCTION_BLOCK FB 2\nEND_FUNCTION_BLOCK\n"),
        ]);
        if let Some(original) = b.request.original.clone() {
            fake.project(&original, "S7 Program", &["FC1", "FB2", "SFC1"]);
        }
        change(&mut fake);
        let sync = SyncDir::new(&b.request.sync_dir(), "git");
        sync.prepare(&copy.display().to_string()).unwrap();
        let project = Run::target(&b.request);
        let skip = &mut Always(Resolution::Skip);
        let exported = ops::export(&sync, &project, &mut fake, skip, None).unwrap();
        assert!(exported.ok, "{}", exported.summary);
        let mut settings = sync.settings();
        settings.sclb = Some(b.request.sclb.display().to_string());
        sync.save_settings(&settings).unwrap();
        sync.git.commit_all("written from plant.sclb").unwrap();
        let plc = b.request.plc_dir();
        std::fs::write(plc.join(PATCH_ORDER), patch).unwrap();
        std::fs::write(plc.join("fb2_Motor.scl"), FB2.replace('\n', "\r\n")).unwrap();
        let (seen, meter) = (fake.seen.clone(), fake.meter.clone());
        b.host.fake = Some(fake);
        b.cli.verifies = vec![
            json!({"blocks": [
                {"block": "FB2", "status": "differs"}, {"block": "FC1", "status": "equal"},
                {"block": "FC3", "status": "equal"}, {"block": "SFC1", "status": "extra"}]}),
            json!({"summary": {"code_equal": 2, "code_total": 4, "data_equal": 0, "data_total": 0},
                   "blocks": [{"block": "FB2", "status": "differs"}, {"block": "SFC1", "status": "extra"}],
                   "expected_changed": {"expected": ["FB2", "SFC1"]}, "passes": true}),
        ];
        Patch {
            b,
            seen,
            meter,
            sync,
        }
    }

    fn seen(&self) -> Vec<String> {
        self.seen.lock().unwrap().clone()
    }
}

#[test]
fn a_patch_writes_its_sources_in_order_and_verifies_what_changed() {
    let mut p = Patch::new("wb-patch", PATCH);
    let (out, events) = p.b.go(&Stop::default());
    assert!(out.ok(), "{}", out.text());
    let steps = step_names(&events);
    assert_eq!(steps[0], "checks ok");
    assert!(
        steps[1].starts_with("before 2 files copied into "),
        "{steps:?}"
    );
    assert!(
        steps[2].starts_with("sources 1 sources, sclbench made from "),
        "{steps:?}"
    );
    assert!(steps[3].starts_with("import 1 compiled; "), "{steps:?}");
    assert_eq!(
        steps[4],
        "verify 2 changed as written (FB2 SFC1) · 2 of 4 equal"
    );
    // the restore and library lines first, then only the patch's source; FC1 (copy) untouched
    assert_eq!(
        p.seen(),
        [
            "copy SFC1 from the Standard Library",
            "copy FC3 from Plant",
            "source fb2_Motor",
            "copy SFC1 from Plant"
        ]
    );
    // each object counted on the run's meter (the tray's tip, the heartbeat's events): the
    // copies before the compiles, the source as the import's one item, the put-back after
    assert_eq!(
        *p.meter.lock().unwrap(),
        [
            "prepare 1/4 SFC1",
            "prepare 3/4 FC3",
            "compile 1/1 fb2_Motor",
            "put-back 1/1 SFC1"
        ]
    );
    // the run's steps are the ones the card lists for a patch
    let ids: Vec<&str> = (events.iter())
        .filter_map(|e| match e {
            link::Event::Step(s) => Some(s.name.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(ids, link::words::PATCH);
    // the build's source on the branch sclbench, committed, owning its block
    let git = &p.sync.git;
    assert_eq!(git.branch(), "sclbench");
    let subject = git.run(&["log", "-1", "--format=%s", "sclbench"]).unwrap();
    assert_eq!(subject.trim(), "build w1");
    let source = p.sync.root.join("view/S7_Program/Sources/fb2_Motor.scl");
    assert_eq!(
        std::fs::read_to_string(source).unwrap(),
        FB2.replace('\n', "\r\n")
    );
    assert_eq!(
        p.sync.settings().owner_of("S7_Program", "FB2"),
        Some("fb2_Motor")
    );
    // the copy before is verify's ORIG; it asks for the written blocks that changed
    let before = out.before.clone().unwrap();
    assert!(before.starts_with(p.sync.root.join(".git/s7sync/before")));
    assert!(before.join("ombstx/SUBBLK.DBF").is_file());
    let calls = p.b.calls();
    // one STEP 7 for the whole patch: with `helper = rust` one s7com32 process, the project
    // opened once, for the copies, every source, the generated blocks and the put-backs
    let opened: Vec<&String> = calls.iter().filter(|c| c.starts_with("step7 ")).collect();
    assert_eq!(opened.len(), 1, "{calls:?}");
    assert!(
        calls.ends_with(&[
            "record import.json s7daemon: changes written into ".to_string()
                + &p.b.request.copy_to.display().to_string(),
            "verify (not recorded)".into(),
            "verify --expect-changed FB2,SFC1".into(),
        ]),
        "{calls:?}"
    );
    assert!(
        !calls
            .iter()
            .any(|c| c == "restore" || c.starts_with("add "))
    );
    // import.json as `ops::import_build` writes it, for runs add and the next build --patch
    let text = std::fs::read_to_string(p.b.request.plc_dir().join(IMPORT_JSON)).unwrap();
    let summary: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(
        (&summary["kind"], &summary["compiled"], &summary["failed"]),
        (&json!("import"), &json!(1), &json!(0))
    );
    let items: Vec<(String, String)> = (summary["blocks"].as_array().unwrap().iter())
        .map(|b| {
            (
                b["item"].as_str().unwrap().into(),
                b["outcome"].as_str().unwrap().into(),
            )
        })
        .collect();
    let want = [
        ("SFC1", "kept"),
        ("FC1", "kept"),
        ("FC3", "kept"),
        ("FB2", "compiled"),
        ("SFC1", "put-back"),
    ];
    assert_eq!(items, want.map(|(a, b)| (a.to_string(), b.to_string())));
    assert_eq!(out.json()["mode"], "patch");
}

/// The build's symbol table goes in before its sources, as `ops::import_build` imports it first.
#[test]
fn the_symbol_table_comes_first() {
    let mut p = Patch::new("wb-patch-sdf", "FB2\tfb2_Motor.scl\n");
    let rows = [Row {
        name: "Motor".into(),
        address: "FB 2".into(),
        data_type: "FB 2".into(),
        comment: String::new(),
    }];
    let sdf = crate::symbols::import_bytes(&rows).unwrap();
    std::fs::write(p.b.request.plc_dir().join("Symbols.sdf"), sdf).unwrap();
    let (out, _) = p.b.go(&Stop::default());
    assert_eq!(out.end, End::Written, "{}", out.text());
    let seen = p.seen();
    assert_eq!(seen.last().unwrap(), "source fb2_Motor", "{seen:?}");
    assert!(seen[0].starts_with("symbols 1"), "{seen:?}");
}

/// A library block the original lacks stays as copied from the Standard Library (holdout D: the
/// upload holds no SFB4); without an original too. Neither fails the write.
#[test]
fn a_library_block_the_original_lacks_stays_copied() {
    let mut p = Patch::new("wb-patch-lib", "SFC1\tlibrary\nFB2\tfb2_Motor.scl\n");
    p.b.host.fake.as_mut().unwrap().fail_copy = vec!["SFC1".into()];
    let (out, _) = p.b.go(&Stop::default());
    // the fake fails both copies of SFC1: the library's is a failed line, the put-back is none
    assert_eq!(out.progress.failed, ["SFC1"]);
    let text = std::fs::read_to_string(p.b.request.plc_dir().join(IMPORT_JSON)).unwrap();
    assert!(
        text.contains("stays as copied from the Standard Library"),
        "{text}"
    );
    assert!(
        out.summary().contains(": 1 compiled, 1 failed"),
        "{}",
        out.summary()
    );

    let mut p = Patch::new("wb-patch-lib-alone", "SFC1\tlibrary\nFB2\tfb2_Motor.scl\n");
    p.b.request.original = None;
    p.b.cli.no_restore = true;
    let (out, _) = p.b.go(&Stop::default());
    assert!(out.progress.failed.is_empty(), "{:?}", out.progress.errors);
    assert_eq!(
        p.seen(),
        ["copy SFC1 from the Standard Library", "source fb2_Motor"]
    );
}

/// The project's symbols the build does not name (a system block's, added by STEP 7 with its
/// copy from the library) stay in the view: the import cannot delete them, and a row left out
/// read as a failed deletion (holdout D, 12-11).
#[test]
fn the_symbols_the_build_lacks_stay_in_the_view() {
    let mut p = Patch::new("wb-patch-held", "FB2\tfb2_Motor.scl\n");
    let row = |name: &str, address: &str| Row {
        name: name.into(),
        address: address.into(),
        data_type: address.into(),
        comment: String::new(),
    };
    let view = p
        .sync
        .root
        .join(crate::sync::symbols_view_path("S7_Program"));
    std::fs::create_dir_all(view.parent().unwrap()).unwrap();
    let held = [row("TON", "SFB 4"), row("FB2", "FB 2")];
    std::fs::write(&view, crate::symbols::import_bytes(&held).unwrap()).unwrap();
    p.sync.git.commit_all("held symbols").unwrap();
    let build = [row("Motor", "FB 2")];
    let sdf = crate::symbols::import_bytes(&build).unwrap();
    std::fs::write(p.b.request.plc_dir().join("Symbols.sdf"), sdf).unwrap();
    let (out, _) = p.b.go(&Stop::default());
    assert_eq!(out.end, End::Written, "{}", out.text());
    assert!(out.progress.failed.is_empty(), "{:?}", out.progress.errors);
    let text = std::fs::read_to_string(&view).unwrap();
    let rows = crate::symbols::parse(&text).unwrap();
    let names: Vec<&str> = rows.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(names, ["Motor", "TON"]);

    // a view that lost the row (a write before this rule) while the base, STEP 7's table as the
    // first write's sync read it, still has it: the base's row comes back
    let mut p = Patch::holding("wb-patch-based", "FB2\tfb2_Motor.scl\n", &held);
    let view = p
        .sync
        .root
        .join(crate::sync::symbols_view_path("S7_Program"));
    let read = |view: &std::path::Path| {
        let rows = crate::symbols::parse(&std::fs::read_to_string(view).unwrap()).unwrap();
        rows.into_iter().map(|r| r.name).collect::<Vec<_>>()
    };
    assert_eq!(read(&view), ["FB2", "TON"]);
    std::fs::write(&view, crate::symbols::import_bytes(&held[1..]).unwrap()).unwrap();
    p.sync.git.commit_all("a row lost").unwrap();
    let sdf = crate::symbols::import_bytes(&build).unwrap();
    std::fs::write(p.b.request.plc_dir().join("Symbols.sdf"), sdf).unwrap();
    let (out, _) = p.b.go(&Stop::default());
    assert!(out.progress.failed.is_empty(), "{:?}", out.progress.errors);
    assert_eq!(read(&view), ["Motor", "TON"]);
}

/// A row STEP 7 added after the first sync read its table (holdout D, 12-11: `CTU` while the
/// sync generated an instance DB's source): the patch's table is a conflict, the disk's wins and
/// every row of the build goes in, but the row the build lacks stays (`not-removed`). A warning,
/// not a failed line: the view takes STEP 7's table in a commit of its own, nothing kept in failed.
#[test]
fn a_row_only_step7_holds_is_a_warning() {
    let mut p = Patch::new("wb-patch-step7-row", "FB2\tfb2_Motor.scl\n");
    let row = |name: &str, address: &str| Row {
        name: name.into(),
        address: address.into(),
        data_type: address.into(),
        comment: String::new(),
    };
    p.b.host.answer = Resolution::Disk;
    let fake = p.b.host.fake.as_mut().unwrap();
    fake.table.push(row("CTU", "SFB 0"));
    let sdf = crate::symbols::import_bytes(&[row("Motor", "FB 2")]).unwrap();
    std::fs::write(p.b.request.plc_dir().join("Symbols.sdf"), sdf).unwrap();
    let (out, _) = p.b.go(&Stop::default());
    assert_eq!(out.end, End::Written, "{}", out.text());
    assert!(out.progress.failed.is_empty(), "{:?}", out.progress.errors);
    assert!(
        out.problems
            .iter()
            .any(|w| w.starts_with("not-removed: ") && w.contains("CTU")),
        "{:?}",
        out.problems
    );
    let view = p
        .sync
        .root
        .join(crate::sync::symbols_view_path("S7_Program"));
    let rows = crate::symbols::parse(&std::fs::read_to_string(&view).unwrap()).unwrap();
    let mut names: Vec<&str> = rows.iter().map(|r| r.name.as_str()).collect();
    names.sort();
    assert_eq!(names, ["CTU", "Motor"]);
    let git = &p.sync.git;
    let log = git.run(&["log", "-1", "--format=%s", "sclbench"]).unwrap();
    assert!(log.starts_with("symbols as STEP 7 holds them: "), "{log}");
    assert_eq!(git.run(&["status", "--porcelain"]).unwrap().trim(), "");
    assert!(!p.sync.scratch("failed").exists());
}

/// A restore that finds no block, and no original: failed lines, the rest written; the run not ok.
#[test]
fn a_restore_without_its_block_fails_that_line() {
    let mut p = Patch::new("wb-patch-restore", PATCH);
    p.b.host.fake.as_mut().unwrap().fail_copy = vec!["FC3".into()];
    let (out, _) = p.b.go(&Stop::default());
    assert_eq!(out.end, End::Written);
    assert!(!out.ok());
    assert_eq!(out.progress.failed, ["FC3"]);
    assert!(
        out.progress.errors[0]
            .1
            .starts_with("COPY FAILED FC3 is not in"),
        "{:?}",
        out.progress.errors
    );

    let mut p = Patch::new("wb-patch-orphan", PATCH);
    p.b.request.original = None;
    p.b.cli.no_restore = true;
    let (out, _) = p.b.go(&Stop::default());
    assert_eq!(out.progress.failed, ["FC3"]);
    assert!(!p.seen().iter().any(|s| s.starts_with("copy FC3")));
}

/// Stamps that change while the project is copied: tried again; the third time refused, with
/// nothing written into STEP 7 nor the sync folder's branch.
#[test]
fn a_project_that_changes_while_copied_is_refused() {
    let mut p = Patch::new("wb-patch-busy", PATCH);
    p.b.host.stamps = ["a", "b", "c", "d", "e", "f"].map(String::from).to_vec();
    let (out, events) = p.b.go(&Stop::default());
    assert_eq!(out.end, End::Refused);
    assert_eq!(out.why.as_deref(), Some(before::CHANGES));
    assert_eq!(step_names(&events), ["checks ok", "before refused"]);
    assert!(p.seen().is_empty());
    assert_ne!(p.sync.git.branch(), "sclbench");

    let mut p = Patch::new("wb-patch-retry", PATCH);
    p.b.host.stamps = ["a", "b", "c", "c"].map(String::from).to_vec();
    let (out, _) = p.b.go(&Stop::default());
    assert!(out.ok(), "{}", out.text());
}

#[test]
fn what_a_patch_refuses() {
    type Change = Box<dyn Fn(&mut Patch)>;
    let table: Vec<(&str, Change, &str)> = vec![
        (
            "merged",
            Box::new(|p| {
                let order = p.b.request.plc_dir().join(PATCH_ORDER);
                std::fs::write(order, "FB7\tcopy-other\n").unwrap();
            }),
            "a merged build (FB7 copy-other)",
        ),
        (
            "nothing",
            Box::new(|p| {
                let order = p.b.request.plc_dir().join(PATCH_ORDER);
                std::fs::write(order, "FC1\tcopy\n").unwrap();
            }),
            "compiles nothing",
        ),
        (
            "another .sclb",
            Box::new(|p| {
                let mut s = p.sync.settings();
                s.sclb = Some("/elsewhere/other.sclb".into());
                p.sync.save_settings(&s).unwrap();
            }),
            "was not written from",
        ),
        (
            "not a project",
            Box::new(|p| std::fs::remove_file(p.b.request.copy_to.join("plant.s7p")).unwrap()),
            "no STEP 7 project folder",
        ),
        (
            "the original",
            Box::new(|p| p.b.request.original = Some(p.b.request.copy_to.clone())),
            "the original is never written into",
        ),
    ];
    for (case, change, want) in table {
        let mut p = Patch::new("wb-patch-refuse", PATCH);
        change(&mut p);
        let (out, events) = p.b.go(&Stop::default());
        assert_eq!(out.end, End::Refused, "{case}: {}", out.text());
        let why = out.why.clone().unwrap_or_default();
        assert!(why.contains(want), "{case}: {why:?}");
        assert_eq!(step_names(&events), ["checks refused"], "{case}");
        assert!(p.seen().is_empty(), "{case}");
    }
    // changes in the sync folder no commit holds: refused before any write into STEP 7
    let mut p = Patch::new("wb-patch-dirty", PATCH);
    std::fs::write(p.sync.root.join("view/notes.txt"), "x").unwrap();
    let (out, events) = p.b.go(&Stop::default());
    assert_eq!(out.end, End::Refused);
    assert!(out.why.unwrap().contains("1 uncommitted"));
    assert_eq!(step_names(&events).last().unwrap(), "sources refused");
    assert!(p.seen().is_empty());
}

/// order.txt into a project there that verify finds equal to the original (the user's Save As):
/// the import of a first write, no restore, no Projects.Add; refused when it is not equal.
#[test]
fn the_users_copy_of_the_original() {
    let mut p = Patch::new("wb-user-copy", PATCH);
    let mut s = p.sync.settings();
    s.sclb = None;
    p.sync.save_settings(&s).unwrap();
    p.sync.git.commit_all("not linked").unwrap();
    p.b.request.order = FIRST_ORDER.into();
    p.b.cli.verifies = vec![json!({"summary": {"code_equal": 2, "code_total": 2}, "passes": true})];
    let (out, events) = p.b.go(&Stop::default());
    assert!(out.ok(), "{}", out.text());
    let steps = step_names(&events);
    assert_eq!(
        steps[..2],
        ["checks ok", "same equal to the original: 2 of 2 equal"]
    );
    assert!(steps[2].starts_with("before "), "{steps:?}");
    assert_eq!(steps[3], "import 2 compiled");
    let calls = p.b.calls();
    assert_eq!(calls[1], "verify (not recorded)");
    assert!(calls.iter().any(|c| c.starts_with("import original=Some")));
    assert!(
        !calls
            .iter()
            .any(|c| c == "restore" || c.starts_with("add "))
    );
    assert_eq!(out.json()["mode"], "user-copy");

    let mut p = Patch::new("wb-user-other", PATCH);
    let mut s = p.sync.settings();
    s.sclb = None;
    p.sync.save_settings(&s).unwrap();
    p.b.request.order = FIRST_ORDER.into();
    p.b.cli.verifies = vec![json!({"summary": {"code_equal": 1, "code_total": 2},
        "blocks": [{"block": "FC1", "status": "differs"}], "passes": false})];
    let (out, _) = p.b.go(&Stop::default());
    assert_eq!(out.end, End::Refused);
    assert!(out.why.unwrap().contains("is not a copy of the original"));
    assert!(!p.b.calls().iter().any(|c| c.starts_with("import")));

    // the copy this .sclb wrote takes only its changes
    let mut p = Patch::new("wb-user-ours", PATCH);
    p.b.request.order = FIRST_ORDER.into();
    let (out, _) = p.b.go(&Stop::default());
    assert!(
        out.why
            .unwrap()
            .contains("write the changes since that write")
    );
}

/// A block in STEP 7: `(name, text)`.
const KNOW_HOW: &str = "FUNCTION FC 1 : VOID\nTITLE =\nKNOW_HOW_PROTECT\nVERSION : 0.1\n\nVAR_INPUT\n  IN0 : BOOL ;\nEND_VAR\nBEGIN\nNETWORK\nTITLE =\n\nEND_FUNCTION\n";

impl Patch {
    /// The build's `decl/FC1.txt` (and `FC1.ret`).
    fn declare(&self, decl: &str, ret: Option<&str>) {
        let dir = self.b.request.plc_dir().join("decl");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("FC1.txt"), decl).unwrap();
        if let Some(ret) = ret {
            std::fs::write(dir.join("FC1.ret"), ret).unwrap();
        }
    }

    /// The source a `generate` line compiled from, in the run's scratch folder.
    fn generated(&self, file: &str) -> String {
        let path = self.sync.scratch("generated").join("w1").join(file);
        std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
    }

    /// import.json's lines of `item`: verb, outcome, note.
    fn lines_of(&self, item: &str) -> Vec<(String, String, String)> {
        let text = std::fs::read_to_string(self.b.request.plc_dir().join(IMPORT_JSON)).unwrap();
        let summary: Value = serde_json::from_str(&text).unwrap();
        let s = |v: &Value| v.as_str().unwrap().to_string();
        (summary["blocks"].as_array().unwrap().iter())
            .filter(|b| b["item"] == item)
            .map(|b| (s(&b["verb"]), s(&b["outcome"]), s(&b["note"])))
            .collect()
    }

    /// What STEP 7 was asked, without the import's own reads of what it writes.
    fn asked(&self) -> Vec<String> {
        (self.seen().into_iter())
            .filter(|s| !s.starts_with("generate ") || !s.contains(':'))
            .collect()
    }
}

/// A `generate` line (holdout D: FB100–FB120 through FC100): STEP 7's own source of the block
/// generated once, before any compile, compiled in its line's place between the sources, its
/// original put back at the end; the text is scratch, not a file of the view.
#[test]
fn a_generated_block_compiles_in_its_place_and_goes_back() {
    let patch = "FB4\tfb4_Pump.scl\nFC1\tgenerate\nFB2\tfb2_Motor.scl\n";
    let mut p = Patch::new("wb-gen", patch);
    p.b.host.fake.as_mut().unwrap().note_generate = true;
    let fb4 = "FUNCTION_BLOCK FB4\r\nBEGIN\r\nEND_FUNCTION_BLOCK\r\n";
    std::fs::write(p.b.request.plc_dir().join("fb4_Pump.scl"), fb4).unwrap();
    let (out, _) = p.b.go(&Stop::default());
    assert!(out.ok(), "{}", out.text());
    assert_eq!(
        p.asked(),
        [
            "generate FC1",
            "source fb4_Pump",
            "block FC1",
            "source fb2_Motor",
            "copy FC1 from Plant"
        ]
    );
    // the generate (its count is the read helper's) and the compile of its text on the run's
    // meter; between them each import's own read of the sync folder (`generate 0/1`) and the
    // read-back of what it wrote
    assert_eq!(
        *p.meter.lock().unwrap(),
        [
            "generate (1) ",
            "generate 0/1 ",
            "compile 1/1 fb4_Pump",
            "verify 1/1 fb4_Pump",
            "generated 1/1 FC1",
            "generate 0/1 ",
            "compile 1/1 fb2_Motor",
            "verify 1/1 fb2_Motor",
            "put-back 1/1 FC1"
        ]
    );
    assert_eq!(
        p.generated("FC1.awl"),
        "FUNCTION FC 1\r\nEND_FUNCTION\r\n",
        "STEP 7's text as it is"
    );
    // the generated text is scratch: the sync folder has nothing to commit
    let status = p.sync.git.run(&["status", "--porcelain"]).unwrap();
    assert_eq!(status.trim(), "");
    let lines = p.lines_of("FC1");
    let lines: Vec<(&str, &str)> = lines
        .iter()
        .map(|(v, o, _)| (v.as_str(), o.as_str()))
        .collect();
    assert_eq!(lines, [("generate", "kept"), ("generate", "put-back")]);
    // a generated block went back as it was: it is no block the write changed
    assert_eq!(p.b.calls().last().unwrap(), "verify --expect-changed FB2");
}

/// A know-how protected block's text gets the build's declarations; STEP 7 giving no text, the
/// declarations with an empty body; without them the line is not compiled, the reason said.
#[test]
fn a_generated_block_takes_the_builds_declarations_where_needed() {
    let decl = "VAR_INPUT\r\n  run : BOOL ;\r\nEND_VAR\r\n";
    let patch = "FC1\tgenerate\nFB2\tfb2_Motor.scl\n";
    let mut p = Patch::with("wb-gen-khp", patch, |f| {
        f.add_block("FC1", KNOW_HOW);
    });
    p.declare(decl, None);
    let (out, _) = p.b.go(&Stop::default());
    assert!(out.ok(), "{}", out.text());
    let text = p.generated("FC1.awl");
    assert!(
        !text.contains("KNOW_HOW_PROTECT") && !text.contains("IN0"),
        "{text}"
    );
    assert!(
        text.contains("  run : BOOL ;\r\nEND_VAR\r\nBEGIN\r\nNETWORK"),
        "{text}"
    );

    let mut p = Patch::new("wb-gen-none", patch);
    p.b.host.fake.as_mut().unwrap().fail_gen = vec!["FC1".into()];
    p.declare(decl, Some("INT"));
    let (out, _) = p.b.go(&Stop::default());
    assert!(out.ok(), "{}", out.text());
    assert!(
        p.generated("FC1.awl")
            .starts_with("FUNCTION FC 1 : INT\r\nTITLE =\r\n"),
        "{}",
        p.generated("FC1.awl")
    );
    // written past the helper's precheck, which fails for it as GenerateSource did (holdout D's
    // FC244, 12-11), and put back
    let lines = p.lines_of("FC1");
    assert_eq!(lines[0].2, "generated: ok", "{lines:?}");
    assert_eq!(lines[1].1, "put-back", "{lines:?}");

    let mut p = Patch::new("wb-gen-bare", patch);
    p.b.host.fake.as_mut().unwrap().fail_gen = vec!["FC1".into()];
    let (out, _) = p.b.go(&Stop::default());
    assert!(out.ok(), "{}", out.text());
    assert!(
        !p.seen()
            .iter()
            .any(|s| s == "block FC1" || s.starts_with("copy FC1"))
    );
    let (verb, outcome, note) = p.lines_of("FC1").remove(0);
    assert_eq!((verb.as_str(), outcome.as_str()), ("generate", "kept"));
    assert!(
        note.contains("the build has no declarations for it (decl/FC1.txt)"),
        "{note}"
    );
}

/// A generate block with the build's declarations compiles from its stub at once; its
/// original goes back all the same.
#[test]
fn a_generated_source_writing_no_block_compiles_as_its_declarations() {
    let patch = "FC1\tgenerate\nFB2\tfb2_Motor.scl\n";
    let mut p = Patch::with("wb-gen-stub", patch, |f| {
        f.add_block(
            "FC1",
            "FUNCTION FC 1 : VOID\nNOT_COMPILED\nBEGIN\nEND_FUNCTION\n",
        );
    });
    p.declare("VAR_TEMP\r\n  t : INT ;\r\nEND_VAR\r\n", Some("VOID"));
    let (out, _) = p.b.go(&Stop::default());
    assert!(out.ok(), "{}", out.text());
    let blocks: Vec<String> = (p.seen().into_iter())
        .filter(|s| s.contains("FC1"))
        .collect();
    assert_eq!(blocks, ["block FC1", "copy FC1 from Plant"]);
    let text = p.generated("FC1.awl");
    assert!(text.contains("FUNCTION FC 1 : VOID\r\n"), "{text}");
    assert!(
        text.contains("VAR_TEMP\r\n  t : INT ;\r\nEND_VAR\r\n"),
        "{text}"
    );
    assert!(!text.contains("NOT_COMPILED"), "{text}");
    let (_, _, note) = p.lines_of("FC1").remove(0);
    assert_eq!(note, "generated: ok");
}

/// A source STEP 7 does not take: STEP 7 keeps its previous source, and so does the sync
/// folder, in a commit of its own on `sclbench`; the build's text is kept beside it and the
/// write says where. A new source that fails goes from the view, its block back to its owner.
#[test]
fn a_failed_source_is_rolled_back_in_the_sync_folder() {
    let old = "FUNCTION_BLOCK FB2\nBEGIN\nEND_FUNCTION_BLOCK\n";
    let mut p = Patch::with("wb-rollback", "FB2\tfb2_Motor.scl\n", |f| {
        f.add_source("fb2_Motor", crate::sources::SourceKind::Scl, old);
    });
    let broken = "FUNCTION_BLOCK FB2\r\nNOT_COMPILED\r\nBEGIN\r\nEND_FUNCTION_BLOCK\r\n";
    std::fs::write(p.b.request.plc_dir().join("fb2_Motor.scl"), broken).unwrap();
    let view = p.sync.root.join("view/S7_Program/Sources/fb2_Motor.scl");
    let held = std::fs::read(&view).unwrap();
    let (out, _) = p.b.go(&Stop::default());
    assert_eq!(out.end, End::Written, "{}", out.text());
    assert_eq!(out.progress.failed, ["FB2"]);
    assert_eq!(
        std::fs::read(&view).unwrap(),
        held,
        "the view as STEP 7 holds it"
    );
    let git = &p.sync.git;
    let log = git.run(&["log", "-2", "--format=%s", "sclbench"]).unwrap();
    let subjects: Vec<&str> = log.lines().collect();
    assert!(subjects[0].starts_with("rollback FB2: "), "{subjects:?}");
    assert_eq!(subjects[1], "build w1");
    assert_eq!(git.run(&["status", "--porcelain"]).unwrap().trim(), "");
    let kept = p.sync.scratch("failed").join("w1").join("fb2_Motor.scl");
    assert_eq!(std::fs::read_to_string(&kept).unwrap(), broken);
    let said = format!(
        "FB2 not written: the sync folder keeps STEP 7's text, yours is in {}",
        kept.display()
    );
    assert!(out.problems.contains(&said), "{:?}", out.problems);
    assert!(
        out.progress.errors[0].1.ends_with(&said),
        "{:?}",
        out.progress.errors
    );
    assert!(p.lines_of("FB2")[0].2.ends_with(&said));

    // a new source: out of the view, the block's owner as before the write
    let mut p = Patch::new("wb-rollback-new", "FB2\tfb2_Motor.scl\n");
    std::fs::write(p.b.request.plc_dir().join("fb2_Motor.scl"), broken).unwrap();
    let owner = p
        .sync
        .settings()
        .owner_of("S7_Program", "FB2")
        .map(str::to_string);
    let (out, _) = p.b.go(&Stop::default());
    assert_eq!(out.progress.failed, ["FB2"]);
    assert!(!view_of(&p).exists());
    // STEP 7 added the source before it failed to compile it: gone from there too
    let seen = p.seen();
    let tail: Vec<&str> = seen
        .iter()
        .rev()
        .take(2)
        .rev()
        .map(String::as_str)
        .collect();
    assert_eq!(
        tail,
        ["source fb2_Motor", "remove source fb2_Motor"],
        "{seen:?}"
    );
    assert!(
        !out.problems.iter().any(|w| w.contains("stays in STEP 7")),
        "{:?}",
        out.problems
    );
    assert_eq!(
        p.sync
            .settings()
            .owner_of("S7_Program", "FB2")
            .map(str::to_string),
        owner
    );
    assert_eq!(
        p.sync.git.run(&["status", "--porcelain"]).unwrap().trim(),
        ""
    );
}

fn view_of(p: &Patch) -> std::path::PathBuf {
    p.sync.root.join("view/S7_Program/Sources/fb2_Motor.scl")
}

#[test]
fn the_parts_of_an_order() {
    use super::{Laid, Part, parts};
    let lines = order::parse(
        "SFC1\tlibrary\nFB4\tfb4.scl\nFC1\tgenerate\nFC2\tgenerate\nFB2\tfb2.scl\nFB3\tfb3.scl\n",
    )
    .unwrap();
    let k = |s: &str| s.to_string();
    let table = crate::sync::symbols_key("S");
    let laid = Laid {
        order: vec![table.clone(), k("S/FB4"), k("S/FB2"), k("S/FB3")],
        blocks: vec![
            (k("S/FB4"), k("FB4")),
            (k("S/FB2"), k("FB2")),
            (k("S/FB3"), k("FB3")),
        ],
        branch: String::new(),
        commit: None,
        notes: Vec::new(),
    };
    // the table first, every generated source then, the lines in their order
    assert_eq!(
        parts(&lines, &laid),
        [
            Part::Import(vec![table]),
            Part::Prepare(vec![k("FC1"), k("FC2")]),
            Part::Import(vec![k("S/FB4")]),
            Part::Generated(vec![k("FC1"), k("FC2")]),
            Part::Import(vec![k("S/FB2"), k("S/FB3")]),
        ]
    );
    // without a generate line, one import of the whole order
    let plain = order::parse("FB4\tfb4.scl\n").unwrap();
    assert_eq!(parts(&plain, &laid), [Part::Import(laid.order.clone())]);
}

#[test]
fn synthesized_udt_compiles_then_drops_without_staying_in_sync() {
    let mut p = Patch::new(
        "wb-patch-udt-drop",
        "UDT3\tudt3.awl\nFB2\tfb2_Motor.scl\nUDT3\tdrop\n",
    );
    std::fs::write(
        p.b.request.plc_dir().join("udt3.awl"),
        "TYPE UDT 3\nEND_TYPE\n",
    )
    .unwrap();
    let (out, _) = p.b.go(&Stop::default());
    assert_eq!(out.end, End::Written, "{}", out.text());
    assert!(out.progress.failed.is_empty(), "{:?}", out.progress.errors);
    let seen = p.seen();
    let src = seen.iter().position(|s| s == "source udt3").unwrap();
    let imp = seen.iter().position(|s| s == "source fb2_Motor").unwrap();
    let rem = seen.iter().position(|s| s == "remove UDT3").unwrap();
    assert!(src < imp && imp < rem, "{seen:?}");
    assert!(
        !p.b.request
            .sync_dir()
            .join("view/PLC/Sources/udt3.awl")
            .exists(),
        "temporary synthesized UDT should not stay in sync folder"
    );
    let json = std::fs::read_to_string(p.b.request.plc_dir().join(IMPORT_JSON)).unwrap();
    assert!(json.contains("\"dropped\": 1"), "{json}");
}

#[test]
fn block_in_existing_batch_compiles_via_partial_without_new_source() {
    let mut p = Patch::new("patch-batch-partial", "FB2\tfb2_Motor.scl\n");
    {
        let batch = "FUNCTION_BLOCK \"Motor\"\r\nBEGIN\r\nEND_FUNCTION_BLOCK\r\nFUNCTION FC3 : VOID\r\nBEGIN\r\nEND_FUNCTION\r\n".to_string();
        let sync = crate::sync::SyncDir::new(&p.b.request.sync_dir(), "git");
        let path = sync.root.join("view/S7_Program/Sources/batch004.scl");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, batch.as_bytes()).unwrap();
        let sdf = sync.root.join("view/S7_Program/Symbols/Symbols.sdf");
        std::fs::create_dir_all(sdf.parent().unwrap()).unwrap();
        std::fs::write(&sdf, "\"Motor\",\"FB 2\",\"FB 2\",\"\"\r\n").unwrap();
        let _ = crate::step7::Step7::write_symbols(
            p.b.host.fake.as_mut().unwrap(),
            &crate::ops::tests::program(),
            &sdf,
            crate::symbols::ImportFlag::AddressLeading,
            &p.b.request.plc_dir(),
        );
        let mut s = sync.settings();
        s.set_owner("S7_Program", "FB2", "batch004");
        s.set_owner("S7_Program", "FC99", "batch004");
        sync.save_settings(&s).unwrap();
        sync.git.commit_all("seed batch004").unwrap();
        let _ = crate::step7::Step7::write_source(
            p.b.host.fake.as_mut().unwrap(),
            &crate::ops::tests::program(),
            "batch004",
            &path,
            &p.b.request.plc_dir(),
        );
    }
    let (out, _) = p.b.go(&Stop::default());
    assert_eq!(out.end, End::Written, "{}", out.text());
    let seen = p.seen();
    assert!(
        seen.iter().any(|c| c.contains("batch004"))
            && !seen.iter().any(|c| c.contains("fb2_Motor")),
        "expected compile via batch004 without fb2_Motor, got {seen:?}"
    );
    assert!(
        !p.b.request
            .sync_dir()
            .join("view/PLC/Sources/fb2_Motor.scl")
            .exists(),
        "separate fb2_Motor.scl should not be created"
    );
}

#[test]
fn generated_block_with_missing_instance_db_compiles_and_cleans_up() {
    let mut p = Patch::new("gen-inst-missing", "FC1\tgenerate\nFB2\tfb2_Motor.scl\n");
    p.b.host.fake.as_mut().unwrap().blocks.insert(
        "FC1".into(),
        "FUNCTION FC 1 : VOID\nBEGIN\n  CALL SFB 12, DB 12;\nEND_FUNCTION\n".into(),
    );
    let (out, _) = p.b.go(&Stop::default());
    assert_eq!(out.end, End::Written, "{}", out.text());
    let seen = p.seen();
    let rem_db = seen
        .iter()
        .position(|s| s == "remove DB12")
        .expect("DB12 removed");
    let rem_src = seen
        .iter()
        .position(|s| s == "remove source gen_instances")
        .expect("gen_instances source removed");
    assert!(rem_db < rem_src, "{seen:?}");
}

#[test]
fn generated_block_without_missing_instance_db_skips_instances() {
    let mut p = Patch::new("gen-inst-none", "FC1\tgenerate\nFB2\tfb2_Motor.scl\n");
    let (out, _) = p.b.go(&Stop::default());
    assert_eq!(out.end, End::Written, "{}", out.text());
    let seen = p.seen();
    assert!(
        !seen.iter().any(|s| s.contains("gen_inst")),
        "unexpected instance source in {seen:?}"
    );
}

#[test]
fn two_blocks_in_same_batch_both_keep_their_edits() {
    let mut p = Patch::new(
        "patch-two-in-batch",
        "FB2\tfb2_Motor.scl\nFC3\tfc3_Help.scl\n",
    );
    std::fs::write(
        p.b.request.plc_dir().join("fc3_Help.scl"),
        "FUNCTION FC3 : VOID\r\nBEGIN\r\n  // edited fc3\r\nEND_FUNCTION\r\n",
    )
    .unwrap();
    let sync = crate::sync::SyncDir::new(&p.b.request.sync_dir(), "git");
    let batch_path = sync.root.join("view/S7_Program/Sources/batch004.scl");
    std::fs::create_dir_all(batch_path.parent().unwrap()).unwrap();
    std::fs::write(
        &batch_path,
        "FUNCTION_BLOCK \"Motor\"\r\nBEGIN\r\nEND_FUNCTION_BLOCK\r\nFUNCTION FC3 : VOID\r\nBEGIN\r\nEND_FUNCTION\r\n",
    )
    .unwrap();
    let sdf = sync.root.join("view/S7_Program/Symbols/Symbols.sdf");
    std::fs::create_dir_all(sdf.parent().unwrap()).unwrap();
    std::fs::write(&sdf, "\"Motor\",\"FB 2\",\"FB 2\",\"\"\r\n").unwrap();
    let mut s = sync.settings();
    s.set_owner("S7_Program", "FB2", "batch004");
    s.set_owner("S7_Program", "FC3", "batch004");
    sync.save_settings(&s).unwrap();
    sync.git.commit_all("seed batch004").unwrap();

    let (out, _) = p.b.go(&Stop::default());
    assert_eq!(out.end, End::Written, "{}", out.text());
    let updated = std::fs::read_to_string(&batch_path).unwrap();
    assert!(
        updated.contains("FUNCTION_BLOCK FB2") && updated.contains("// edited fc3"),
        "expected both FB2 and FC3 edits in batch004, got:\n{updated}"
    );
}

#[test]
fn dropped_source_does_not_shift_generated_part_after_its_users() {
    let mut p = Patch::new(
        "patch-drop-gen-order",
        "FC10\tfc10.scl\nFC10\tdrop\nFC1\tgenerate\nFB2\tfb2_Motor.scl\n",
    );
    p.b.host.fake.as_mut().unwrap().note_generate = true;
    std::fs::write(
        p.b.request.plc_dir().join("fc10.scl"),
        "FUNCTION FC10 : VOID\r\nBEGIN\r\nEND_FUNCTION\r\n",
    )
    .unwrap();
    let (out, _) = p.b.go(&Stop::default());
    assert!(out.ok(), "{}", out.text());
    let asked = p.asked();
    let gen_at = asked
        .iter()
        .position(|s| s == "block FC1")
        .unwrap_or_else(|| panic!("no block FC1 in {asked:?}"));
    let fb2_at = asked
        .iter()
        .position(|s| s == "source fb2_Motor")
        .unwrap_or_else(|| panic!("no source fb2_Motor in {asked:?}"));
    assert!(gen_at < fb2_at, "{asked:?}");
}

/// A patch's `original` line compiles its source then puts the original
/// back; when the two differ, its summary says the block was put back and
/// differs from what the source gave.
#[test]
fn a_differing_patch_put_back_is_reported_in_its_summary() {
    let mut p = Patch::new("wb-putback-diff", "FB2\tfb2_Motor.scl\toriginal\n");
    p.b.host
        .fake
        .as_mut()
        .unwrap()
        .differs_from_source
        .insert("FB2".into());
    p.b.cli.verifies = vec![
        json!({"blocks": [{"block": "FB2", "status": "differs"}]}),
        json!({
            "summary": {"code_equal": 0, "code_total": 1, "data_equal": 0, "data_total": 0},
            "blocks": [{"block": "FB2", "status": "differs"}],
            "expected_changed": {"expected": ["FB2"]},
            "passes": true
        }),
    ];
    let (out, _) = p.b.go(&Stop::default());
    assert!(out.ok(), "{}", out.text());
    let lines = p.lines_of("FB2");
    let put_back = lines
        .iter()
        .find(|(_, outcome, _)| outcome == "put-back")
        .unwrap_or_else(|| panic!("no put-back in {lines:?}"));
    assert_eq!(
        put_back.2,
        "the original put back; differs from what the source gave"
    );
}
