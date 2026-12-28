//! The run's steps with a fake STEP 7 (the host: checks, Projects.Add, the import over an
//! in-memory STEP 7, `ops::tests::Fake` for the sync) and a fake sclbench.

use super::checks::Seen;
use super::sclbench::{Cli, Restored};
use super::*;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

pub(super) type Calls = Rc<RefCell<Vec<String>>>;

pub(super) struct FakeHost {
    pub(super) calls: Calls,
    pub(super) seen: Seen,
    /// Cancel asked while the import starts (its answer kept in `calls`).
    pub(super) stop: Option<Arc<Stop>>,
    /// The copy's `Global\Language` bytes as they were when `add_project` was called.
    pub(super) at_add: Rc<RefCell<Option<Vec<u8>>>>,
    /// The STEP 7 of the target, when a test made it (a patch's); else a new one each time.
    pub(super) fake: Option<crate::ops::tests::Fake>,
    /// The stamps each look at the project gives, in turn; then `same`.
    pub(super) stamps: Vec<String>,
    /// The answer to every conflict of a patch.
    pub(super) answer: Resolution,
    /// The import finds no S7 program, as an empty upload or a wrong project.
    pub(super) no_programs: bool,
}

impl Host for FakeHost {
    fn look(&mut self) -> Seen {
        self.calls.borrow_mut().push("look".into());
        self.seen.clone()
    }

    fn add_project(&mut self, copy: &ProjectRef, _: &Path) -> Result<String, String> {
        self.calls.borrow_mut().push(format!("add {}", copy.name));
        *self.at_add.borrow_mut() = copy
            .path
            .as_deref()
            .and_then(|path| std::fs::read(Path::new(path).join("Global").join("Language")).ok());
        Ok("added".into())
    }

    fn importer(&mut self, job: &ImportJob) -> Result<Box<dyn Step7>, String> {
        let original = job.original.as_ref().map(|p| p.display().to_string());
        self.calls
            .borrow_mut()
            .push(format!("import original={original:?}"));
        if let Some(stop) = &self.stop {
            let answer = stop.cancel().err().unwrap_or_else(|| "taken".into());
            self.calls.borrow_mut().push(format!("cancel: {answer}"));
        }
        let mut studio = crate::ops::tests::studio::Studio::new(&["FC1", "FB2", "SFC1"]);
        studio.library.insert("SFC1".into());
        studio.hide_programs = self.no_programs;
        if let Some(o) = &job.original {
            studio.project(o, "S7 Program", &["FC1", "FB2", "SFC1"]);
        }
        Ok(Box::new(studio))
    }

    fn step7(&mut self, copy: &ProjectRef) -> Box<dyn Step7> {
        self.calls.borrow_mut().push(format!("step7 {}", copy.name));
        if let Some(fake) = self.fake.take() {
            return Box::new(fake);
        }
        Box::new(crate::ops::tests::Fake::new(&[
            ("FC1", "FUNCTION FC 1\nEND_FUNCTION\n"),
            ("FB2", "FUNCTION_BLOCK FB 2\nEND_FUNCTION_BLOCK\n"),
        ]))
    }

    fn git(&self) -> String {
        "git".into()
    }

    fn stamps(&mut self, _: &Path) -> Result<String, String> {
        match self.stamps.is_empty() {
            true => Ok("same".into()),
            false => Ok(self.stamps.remove(0)),
        }
    }

    fn resolver(&mut self, _: &SyncDir, _: &ProjectRef) -> Box<dyn ops::Resolver> {
        Box::new(Always(self.answer))
    }
}

pub(super) struct FakeCli {
    pub(super) calls: Calls,
    pub(super) imported_from: Option<String>,
    pub(super) verify: Value,
    /// The answers of the next verifies, in turn; then `verify`.
    pub(super) verifies: Vec<Value>,
    /// Cancel asked while the import is recorded.
    pub(super) stop: Option<Arc<Stop>>,
    /// `project restore` fails (no original laid out either).
    pub(super) no_restore: bool,
    /// `Global\Language` the restore lays out in the copy.
    pub(super) restore_language: Option<Vec<u8>>,
}

impl Cli for FakeCli {
    fn restore(&mut self, _: &Path, dir: &Path) -> Result<Restored, String> {
        self.calls.borrow_mut().push("restore".into());
        if self.no_restore {
            return Err("sclbench project restore: refused".into());
        }
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(dir.join("plant.s7p"), "s7p").unwrap();
        if let Some(language) = &self.restore_language {
            std::fs::create_dir_all(dir.join("Global")).unwrap();
            std::fs::write(dir.join("Global").join("Language"), language).unwrap();
        }
        Ok(Restored {
            files: 3,
            imported_from: self.imported_from.clone(),
        })
    }

    fn record(&mut self, _: &Path, import_json: &Path, note: &str) -> Result<String, String> {
        let file = import_json.file_name().unwrap().to_string_lossy();
        self.calls
            .borrow_mut()
            .push(format!("record {file} {note}"));
        if let Some(stop) = &self.stop {
            stop.cancel().unwrap();
        }
        Ok("17".into())
    }

    fn verify(
        &mut self,
        _: &Path,
        _: &Path,
        record: Option<&Path>,
        expect: &[String],
    ) -> Result<Value, String> {
        let mut call = "verify".to_string();
        if record.is_none() {
            call += " (not recorded)";
        }
        if !expect.is_empty() {
            call += &format!(" --expect-changed {}", expect.join(","));
        }
        self.calls.borrow_mut().push(call);
        match self.verifies.is_empty() {
            true => Ok(self.verify.clone()),
            false => Ok(self.verifies.remove(0)),
        }
    }
}

const ORDER: &str = "FC1\tfc1.scl\nFB2\tfb2.scl\nSFC1\tlibrary\n";

pub(super) struct Bench {
    pub(super) root: PathBuf,
    pub(super) request: Request,
    pub(super) calls: Calls,
    pub(super) host: FakeHost,
    pub(super) cli: FakeCli,
}

impl Bench {
    pub(super) fn new(tag: &str) -> Bench {
        let root = test_dir(tag);
        let original = root.join("Plant");
        std::fs::create_dir_all(&original).unwrap();
        std::fs::write(original.join("plant.s7p"), "s7p").unwrap();
        let build = root.join("build");
        std::fs::create_dir_all(build.join("PLC")).unwrap();
        std::fs::write(build.join("PLC").join("order.txt"), ORDER).unwrap();
        let scl = |text: &str| -> Vec<u8> { text.replace('\n', "\r\n").into_bytes() };
        std::fs::write(
            build.join("PLC").join("fc1.scl"),
            scl("FUNCTION FC1 : VOID\nBEGIN\nEND_FUNCTION\n"),
        )
        .unwrap();
        std::fs::write(
            build.join("PLC").join("fb2.scl"),
            scl("FUNCTION_BLOCK FB2\nBEGIN\nEND_FUNCTION_BLOCK\n"),
        )
        .unwrap();
        let sclb = root.join("plant.sclb");
        std::fs::write(&sclb, "sqlite").unwrap();
        let calls: Calls = Rc::default();
        let verify = json!({"summary": {"code_equal": 2, "code_total": 2, "data_equal": 0, "data_total": 0},
                            "blocks": [{"block": "FC1", "status": "equal", "notes": []}]});
        Bench {
            request: Request {
                sclb,
                build,
                plc: "PLC".into(),
                copy_to: root.join("Plant_R"),
                existing: false,
                name: "Plant_R".into(),
                order: FIRST_ORDER.into(),
                verify: true,
                original: Some(original),
            },
            host: FakeHost {
                calls: calls.clone(),
                seen: Seen {
                    step7_dir: Some("C:\\Step7".into()),
                    ..Seen::default()
                },
                stop: None,
                at_add: Rc::default(),
                fake: None,
                stamps: Vec::new(),
                answer: Resolution::Skip,
                no_programs: false,
            },
            cli: FakeCli {
                calls: calls.clone(),
                imported_from: None,
                verify,
                verifies: Vec::new(),
                stop: None,
                no_restore: false,
                restore_language: None,
            },
            calls,
            root,
        }
    }

    pub(super) fn go(&mut self, stop: &Stop) -> (Outcome, Vec<link::Event>) {
        let events = std::sync::Mutex::new(Vec::new());
        let out = Run {
            run: "w1".into(),
            host: &mut self.host,
            cli: &mut self.cli,
            stop,
            work: self.root.join("work"),
            marker: Some(self.root.join("writing.txt")),
        }
        .go(self.request.clone(), &|e| events.lock().unwrap().push(e));
        (out, events.into_inner().unwrap())
    }

    pub(super) fn calls(&self) -> Vec<String> {
        self.calls.borrow().clone()
    }
}

pub(super) fn step_names(events: &[link::Event]) -> Vec<String> {
    events
        .iter()
        .filter_map(|e| match e {
            link::Event::Step(s) => Some(format!("{} {}", s.name, s.outcome)),
            _ => None,
        })
        .collect()
}

#[test]
fn a_write_goes_step_by_step() {
    let mut b = Bench::new("wb-order");
    let (out, events) = b.go(&Stop::default());
    assert_eq!(out.end, End::Written, "{}", out.text());
    assert!(out.ok(), "{}", out.text());
    let original = b.request.original.clone().unwrap().display().to_string();
    assert_eq!(
        b.calls(),
        [
            "look".to_string(),
            "restore".into(),
            "add Plant_R".into(),
            format!("import original=Some({original:?})"),
            "record import.json s7daemon: written into ".to_string()
                + &b.request.copy_to.display().to_string(),
            "verify".into(),
            "step7 Plant_R".into(),
        ]
    );
    let steps = step_names(&events);
    assert_eq!(
        steps[..5],
        [
            "checks ok",
            "copy 3 files",
            "list ok",
            "import 2 compiled",
            "verify 2 of 2 equal"
        ]
    );
    assert!(steps[5].starts_with("sync "), "{steps:?}");
    // the import's log leaves its count of the order file's two sources on the run
    assert_eq!((out.progress.done, out.progress.total), (2, 2));
    // the run's steps are the ones the card lists for a new copy, and every phase sent has words
    let ids: Vec<&str> = (events.iter())
        .filter_map(|e| match e {
            link::Event::Step(s) => Some(s.name.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(ids, link::words::NEW_COPY);
    for e in &events {
        if let link::Event::Progress(p) = e {
            assert_ne!(link::words::phase(&p.phase), p.phase, "{p:?}");
        }
    }
    // the sync folder: linked to the .sclb, committed with the ledger's run
    let sync = SyncDir::new(&b.request.sync_dir(), "git");
    let settings = sync.settings();
    assert_eq!(settings.target_of.as_deref(), Some("17"));
    assert_eq!(
        settings.sclb.as_deref(),
        Some(b.request.sclb.display().to_string().as_str())
    );
    let message = sync.git.run(&["log", "-1", "--format=%s"]).unwrap();
    assert_eq!(message.trim(), "written from plant.sclb, build 17");
    assert!(b.request.sync_dir().join("view").is_dir());
    assert!(!b.root.join("writing.txt").exists(), "the marker stays");
    let json = out.json();
    assert_eq!(json["end"], "written");
    assert_eq!(json["verify"]["line"], "2 of 2 equal");
}

/// GenerateSource fails with E_FAIL on some OBs of an upload: the first write still makes the
/// sync folder's base and commits it, and the card says plainly which blocks have no text.
#[test]
fn blocks_without_text_leave_the_sync_folder_made() {
    let mut b = Bench::new("wb-efail");
    let mut fake = crate::ops::tests::Fake::new(&[
        ("FC1", "FUNCTION FC 1\nEND_FUNCTION\n"),
        ("OB10", "ORGANIZATION_BLOCK OB 10\nEND_ORGANIZATION_BLOCK\n"),
        ("OB80", "ORGANIZATION_BLOCK OB 80\nEND_ORGANIZATION_BLOCK\n"),
    ]);
    fake.fail_gen = vec!["OB10".into(), "OB80".into()];
    b.host.fake = Some(fake);
    let (out, events) = b.go(&Stop::default());
    assert_eq!(out.end, End::Written, "{}", out.text());
    let steps = step_names(&events);
    assert_eq!(
        steps[5], "sync sync folder made; STEP 7 gave no text for 2 blocks: OB10 OB80",
        "{steps:?}"
    );
    let sync = SyncDir::new(&b.request.sync_dir(), "git");
    assert!(
        sync.git.resolve("refs/s7sync/base").is_some(),
        "the base is made"
    );
    let message = sync.git.run(&["log", "-1", "--format=%s"]).unwrap();
    assert_eq!(message.trim(), "written from plant.sclb, build 17");
    let status = sync.git.run(&["status", "--porcelain"]).unwrap();
    assert!(status.trim().is_empty(), "all committed: {status}");
}

#[test]
fn refusals_come_before_anything_is_written() {
    type Change = Box<dyn Fn(&mut Bench)>;
    let write = |path: PathBuf, text: &str| {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    let order = |b: &Bench| b.request.plc_dir().join("order.txt");
    let table: Vec<(&str, Change, &str)> = vec![
        (
            "not empty",
            Box::new(move |b| write(b.request.copy_to.join("x.txt"), "x")),
            "is not empty",
        ),
        (
            "the original",
            Box::new(|b| b.request.copy_to = b.request.original.clone().unwrap()),
            "the original is never written into",
        ),
        (
            "inside the original",
            Box::new(|b| b.request.copy_to = b.request.original.clone().unwrap().join("R")),
            "the original is never written into",
        ),
        (
            "around the original",
            Box::new(|b| {
                b.request.original = Some(b.request.copy_to.join("Plant"));
            }),
            "the original is never written into",
        ),
        (
            "copy-other",
            Box::new(move |b| write(order(b), "FB1\tcopy-other\nFC1\tfc1.scl\n")),
            "a merged build (FB1 copy-other)",
        ),
        (
            "generate-other",
            Box::new(move |b| write(order(b), "FC1\tfc1.scl\nFB3\tgenerate-other\n")),
            "a merged build (FB3 generate-other)",
        ),
        (
            "merge mark",
            Box::new(move |b| write(order(b), "# sclbench merge build of x\nFC1\tfc1.scl\n")),
            "sclbench vm import --other",
        ),
        (
            "a patch",
            Box::new(move |b| {
                write(b.request.plc_dir().join("patch.txt"), "FB2\tfb2.scl\n");
                b.request.order = "patch.txt".into()
            }),
            "goes into the copy this .sclb wrote before",
        ),
        (
            "no build",
            Box::new(move |b| std::fs::remove_file(order(b)).unwrap()),
            "build the program first",
        ),
        (
            "sync folder",
            Box::new(move |b| write(b.request.sync_dir().join("s7sync.ini"), "x")),
            "sync folder) is not empty",
        ),
        (
            "an editor",
            Box::new(|b| b.host.seen.processes.push(("s7sclapx.exe".into(), 42))),
            "PID 42",
        ),
    ];
    for (case, change, want) in table {
        let mut b = Bench::new("wb-refuse");
        change(&mut b);
        let (out, events) = b.go(&Stop::default());
        assert_eq!(out.end, End::Refused, "{case}: {}", out.text());
        let why = out.why.clone().unwrap_or_default();
        assert!(why.contains(want), "{case}: {why:?}");
        assert!(
            b.calls().iter().all(|c| c == "look"),
            "{case}: {:?}",
            b.calls()
        );
        assert_eq!(step_names(&events), ["checks refused"], "{case}");
    }
}

#[test]
fn a_target_already_there_and_an_older_side() {
    let w: link::WriteBuild = serde_json::from_value(json!({
        "sclb": "a.sclb", "build": "b", "plc": "PLC", "order": "order.txt", "verify": true,
        "target": {"copy_to": "C:\\S7\\A_R", "name": "A_R"}
    }))
    .unwrap();
    // a side without `original` still writes
    let r = Request::from_link(&w).unwrap();
    assert_eq!((r.original.clone(), r.name.as_str()), (None, "A_R"));
    assert_eq!(r.sync_dir(), PathBuf::from("C:\\S7\\A_R-s7sync"));
    let mut path = w.clone();
    path.target = link::Target::Path {
        path: "C:\\S7\\A_R".into(),
    };
    let r = Request::from_link(&path).unwrap();
    assert_eq!((r.name.as_str(), r.existing), ("A_R", true));
    assert_eq!(r.mode(), Mode::UserCopy);
    path.order = "patch.txt".into();
    assert_eq!(Request::from_link(&path).unwrap().mode(), Mode::Patch);
}

#[test]
fn a_failed_import_stops_the_write() {
    let mut b = Bench::new("wb-fail");
    b.host.no_programs = true;
    let (out, events) = b.go(&Stop::default());
    assert_eq!(out.end, End::Failed);
    let why = out.why.clone().unwrap();
    assert!(
        why.starts_with("no S7 program with a Blocks folder; the copy stays"),
        "{why}"
    );
    assert!(
        !b.calls()
            .iter()
            .any(|c| c.starts_with("record") || c == "verify")
    );
    assert_eq!(step_names(&events).last().unwrap(), "import failed");
}

#[test]
fn failed_blocks_keep_their_originals_and_the_write_goes_on() {
    let mut b = Bench::new("wb-blocks");
    std::fs::write(
        b.request.plc_dir().join("fb2.scl"),
        "FUNCTION_BLOCK FB2\r\nBEGIN\r\nNOT_COMPILED\r\nEND_FUNCTION_BLOCK\r\n",
    )
    .unwrap();
    let (out, _) = b.go(&Stop::default());
    assert_eq!(out.end, End::Written);
    assert!(!out.ok());
    assert_eq!(out.progress.failed, ["FB2"]);
    assert!(out.put_back);
    let summary = out.summary();
    assert!(
        summary.contains("1 compiled, 1 failed (original kept): FB2"),
        "{summary}"
    );
    assert!(b.calls().contains(&"verify".to_string()));
}

#[test]
fn cancel_waits_for_the_import_and_stops_the_rest() {
    let mut b = Bench::new("wb-cancel");
    let stop = Arc::new(Stop::default());
    b.host.stop = Some(stop.clone());
    b.cli.stop = Some(stop.clone());
    let (out, events) = b.go(&stop);
    let calls = b.calls();
    assert!(
        calls.contains(&format!("cancel: {IMPORT_GOES_ON}")),
        "{calls:?}"
    );
    assert_eq!(out.end, End::Cancelled);
    assert_eq!(
        out.why.as_deref(),
        Some(
            format!(
                "written into {}, not compared: cancelled by the user",
                b.request.copy_to.display()
            )
            .as_str()
        )
    );
    assert_eq!(out.ledger.as_deref(), Some("17"));
    assert!(!out.ok());
    assert!(!calls.contains(&"verify".to_string()));
    assert!(!calls.iter().any(|c| c.starts_with("step7 ")));
    assert_eq!(step_names(&events).last().unwrap(), "verify cancelled");
    // cancelled before anything: nothing written
    let mut b = Bench::new("wb-cancel-early");
    let stop = Stop::default();
    stop.cancel().unwrap();
    let (out, _) = b.go(&stop);
    assert_eq!(out.end, End::Cancelled);
    assert_eq!(b.calls(), ["look"]);
}

#[test]
fn without_an_original_here_the_project_files_is_laid_out_and_put_back_from() {
    let mut b = Bench::new("wb-noorig");
    b.request.original = None;
    b.cli.imported_from = Some("/elsewhere/Plant".into());
    let (out, _) = b.go(&Stop::default());
    // a kept block compiled from its generated source (an empty body where STEP 7 generates
    // none) would stay so without an original: the .sclb's own is laid out for the import
    assert!(out.put_back);
    let calls = b.calls();
    let laid = (calls.iter())
        .find(|c| c.starts_with("import original=Some(") && c.contains("originals"))
        .unwrap_or_else(|| panic!("{calls:?}"));
    assert!(laid.contains("plant-"), "{laid}");
    assert_eq!(
        calls.iter().filter(|c| *c == "restore").count(),
        2,
        "{calls:?}"
    );
    assert!(
        out.problems[0].contains("laid out from the project file"),
        "{:?}",
        out.problems
    );
    // the folder the .sclb was imported from, when it is here
    let mut b = Bench::new("wb-from");
    let from = b.request.original.take().unwrap();
    b.cli.imported_from = Some(from.display().to_string());
    let (out, _) = b.go(&Stop::default());
    assert!(out.put_back);
}

#[test]
fn a_marker_left_says_the_daemon_stopped() {
    let dir = test_dir("wb-marker");
    let marker = dir.join("running.txt");
    assert_eq!(left_marker(&marker), None);
    std::fs::write(&marker, "w1\tC:\\S7\\A_R\tC:\\b\\PLC\\import.log\n").unwrap();
    assert_eq!(
        left_marker(&marker).unwrap(),
        "s7daemon stopped during the write w1: the copy C:\\S7\\A_R is not verified nor in the \
         ledger, and may be half written (an import already started goes on alone); its log: \
         C:\\b\\PLC\\import.log"
    );
}

/// A first write that wrote every block: verify's blocks that differ from the original are its
/// result, a warning (holdout D's known 6); a block missing from the copy fails it.
#[test]
fn blocks_that_differ_after_a_first_write_are_a_warning() {
    let differ = json!({"summary": {"code_equal": 1, "code_total": 2, "data_equal": 0, "data_total": 0},
                        "blocks": [{"block": "FB2", "status": "differs"}]});
    let mut b = Bench::new("wb-differ");
    b.cli.verify = differ;
    let (out, _) = b.go(&Stop::default());
    assert!(out.ok(), "{}", out.text());
    assert!(out.warned());
    assert_eq!(out.json()["warned"], true);
    let first = out.text().lines().next().unwrap().to_string();
    assert_eq!(
        first,
        "write_build ok, verify: blocks differ from the original (a warning)"
    );
    assert!(
        out.summary().ends_with("verify: 1 of 2 equal · 1 differ"),
        "{}",
        out.summary()
    );

    let mut b = Bench::new("wb-missing");
    b.cli.verify = json!({"summary": {"code_equal": 1, "code_total": 2},
                          "blocks": [{"block": "FB2", "status": "missing"}]});
    let (out, _) = b.go(&Stop::default());
    assert!(!out.ok());
    assert!(out.text().starts_with("write_build FAILED"));

    let mut b = Bench::new("wb-equal");
    let (out, _) = b.go(&Stop::default());
    assert!(out.ok() && !out.warned());
}

/// The import runs in the daemon over the host's STEP 7; its log and `import.json` are the same
/// the ledger, verify and the card read.
#[test]
fn the_import_runs_here_over_the_session_helper() {
    let mut b = Bench::new("wb-here");
    let plc = b.request.plc_dir();
    std::fs::write(
        plc.join("fc1.scl"),
        "FUNCTION FC1 : VOID\r\nBEGIN\r\nEND_FUNCTION\r\n",
    )
    .unwrap();
    std::fs::write(
        plc.join("fb2.scl"),
        "FUNCTION_BLOCK FB2\r\nBEGIN\r\nEND_FUNCTION_BLOCK\r\n",
    )
    .unwrap();
    let (out, events) = b.go(&Stop::default());
    assert_eq!(out.end, End::Written, "{}", out.text());
    assert!(out.ok(), "{}", out.text());
    assert_eq!(out.exit, Some(0));
    assert_eq!((out.progress.done, out.progress.failed.len()), (2, 0));
    let steps = step_names(&events);
    assert_eq!(steps[3], "import 2 compiled", "{steps:?}");
    let calls = b.calls();
    assert!(
        calls.iter().any(|c| c.starts_with("record import.json")),
        "{calls:?}"
    );
    assert!(calls.contains(&"verify".to_string()), "{calls:?}");
    let json: Value =
        serde_json::from_str(&std::fs::read_to_string(plc.join(IMPORT_JSON)).unwrap()).unwrap();
    assert_eq!(
        (json["compiled"].as_u64(), json["kind"].as_str()),
        (Some(2), Some("import"))
    );
    let log = std::fs::read_to_string(b.request.log()).unwrap();
    assert!(log.contains("FC1 ok (fc1.scl)"), "{log}");
}

#[test]
fn the_original_of_a_sclb_has_one_folder() {
    let work = Path::new("/d/write/w1");
    let a = super::originals_dir(work, Path::new("/p/a/plant.sclb"));
    assert_eq!(a.parent(), Some(Path::new("/d/write/originals")));
    assert!(
        a.file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("plant-")
    );
    // the next run's folder, another case of the same path: the same folder; another place: not
    let next = super::originals_dir(Path::new("/d/write/w2"), Path::new("/P/A/Plant.sclb"));
    assert_eq!(
        a.file_name().unwrap().to_string_lossy().to_lowercase(),
        next.file_name().unwrap().to_string_lossy().to_lowercase()
    );
    assert_ne!(a, super::originals_dir(work, Path::new("/p/b/plant.sclb")));
}

const RUSSIAN_LANGUAGE: &[u8] =
    b"0\r\n1049\r\n204\r\n1251\r\n866\r\n\xd0\xf3\xf1\xf1\xea\xe8\xe9 (\xd0\xee\xf1\xf1\xe8\xff)\r\n";
const ENGLISH_LANGUAGE: &[u8] = b"0\r\n1033\r\n0\r\n1252\r\n437\r\nEnglish (United States)\r\n";

/// The new copy has the language fix before `Projects.Add`, its line is in the run's log,
/// and the original keeps its file.
#[test]
fn a_new_copy_gets_an_installed_language_before_projects_add() {
    let mut b = Bench::new("wb-language");
    let original = b.request.original.clone().unwrap();
    std::fs::create_dir_all(original.join("Global")).unwrap();
    std::fs::write(original.join("Global/Language"), RUSSIAN_LANGUAGE).unwrap();
    b.cli.restore_language = Some(RUSSIAN_LANGUAGE.to_vec());
    let (out, _) = b.go(&Stop::default());
    assert_eq!(out.end, End::Written, "{}", out.text());
    let at_add = b
        .host
        .at_add
        .borrow()
        .clone()
        .expect("a language file in the copy when it is added");
    assert!(at_add.starts_with(ENGLISH_LANGUAGE), "{at_add:?}");
    assert!(at_add.ends_with(RUSSIAN_LANGUAGE), "{at_add:?}");
    let calls = b.calls();
    let restore = calls.iter().position(|c| c == "restore").unwrap();
    let add = calls.iter().position(|c| c == "add Plant_R").unwrap();
    assert!(restore < add, "{calls:?}");
    assert_eq!(
        std::fs::read(original.join("Global/Language")).unwrap(),
        RUSSIAN_LANGUAGE
    );
    let log = std::fs::read_to_string(b.request.log()).unwrap();
    assert!(
        log.contains("Global\\Language in the copy starts with 1049")
            && log.contains("put English (1033) first"),
        "{log}"
    );
}

/// No language file, or one that already starts with an installed language: the copy is
/// left alone and nothing is logged.
#[test]
fn a_copy_without_a_language_file_or_with_an_installed_one_is_left_alone() {
    let mut b = Bench::new("wb-language-none");
    let (out, _) = b.go(&Stop::default());
    assert_eq!(out.end, End::Written, "{}", out.text());
    assert!(b.host.at_add.borrow().is_none());
    assert!(
        !std::fs::read_to_string(b.request.log())
            .unwrap()
            .contains("Global\\Language")
    );

    let mut b = Bench::new("wb-language-installed");
    b.cli.restore_language = Some(ENGLISH_LANGUAGE.to_vec());
    let (out, _) = b.go(&Stop::default());
    assert_eq!(out.end, End::Written, "{}", out.text());
    assert_eq!(b.host.at_add.borrow().as_deref(), Some(ENGLISH_LANGUAGE));
    assert_eq!(
        std::fs::read(b.request.copy_to.join("Global/Language")).unwrap(),
        ENGLISH_LANGUAGE
    );
    assert!(
        !std::fs::read_to_string(b.request.log())
            .unwrap()
            .contains("Global\\Language")
    );
}

/// A language file that cannot be read ends the write at the copy with its text, before any
/// `Projects.Add`.
#[test]
fn a_bad_language_file_stops_the_new_copy_before_list() {
    let mut b = Bench::new("wb-language-bad");
    b.cli.restore_language = Some(b"not a language\r\n".to_vec());
    let (out, events) = b.go(&Stop::default());
    assert_eq!(out.end, End::Failed, "{}", out.text());
    let why = out.why.clone().unwrap_or_default();
    assert!(why.contains("Global") && why.contains("Language"), "{why}");
    assert_eq!(step_names(&events), ["checks ok", "copy failed"]);
    assert!(
        !b.calls().iter().any(|c| c.starts_with("add ")),
        "{:?}",
        b.calls()
    );
}

/// The user's own copy (`--into`) is not one this run made: the write leaves its language file
/// untouched and does not add it to the list.
#[test]
fn a_user_copy_language_file_is_untouched() {
    let mut b = Bench::new("wb-language-user");
    let user = b.root.join("Plant_User");
    std::fs::create_dir_all(user.join("Global")).unwrap();
    std::fs::write(user.join("plant.s7p"), "s7p").unwrap();
    std::fs::write(user.join("Global/Language"), RUSSIAN_LANGUAGE).unwrap();
    b.request.copy_to = user.clone();
    b.request.name = "Plant_User".into();
    b.request.existing = true;
    b.request.order = FIRST_ORDER.into();
    let (out, _) = b.go(&Stop::default());
    assert_eq!(out.end, End::Written, "{}", out.text());
    assert_eq!(
        std::fs::read(user.join("Global/Language")).unwrap(),
        RUSSIAN_LANGUAGE
    );
    assert!(
        !b.calls()
            .iter()
            .any(|c| c.starts_with("add ") || c == "restore"),
        "{:?}",
        b.calls()
    );
    assert!(
        !std::fs::read_to_string(b.request.log())
            .unwrap()
            .contains("Global\\Language")
    );
}
