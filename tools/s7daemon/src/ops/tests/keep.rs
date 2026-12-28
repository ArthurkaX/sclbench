//! `keep-original` in the daemon: the source unit cut, the original copied from a fresh marked
//! scratch copy, sync updated, rollback on failure, and the keep recorded last.

#![cfg(unix)]

use super::*;
use crate::ops::sclbench_exe::Sclbench;
use crate::ops::write_build::Host;
use crate::ops::write_build::checks::Seen;
use crate::ops::write_build::keep::{KeepRequest, require_fingerprint, run_keep_locked};
use crate::ops::write_build::online_restore;
use crate::step7::{BlockFrom, Generated, Step7, Wanted};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

const ORIGINAL: &str = "FUNCTION FC 1 : VOID\nBEGIN\n  SET;\nEND_FUNCTION\n";
const WRITTEN: &str = "FUNCTION FC 1 : VOID\nBEGIN\n  NOP 0;\nEND_FUNCTION\n";
const FC2: &str = "FUNCTION FC 2 : VOID\nBEGIN\n  NOP 0;\nEND_FUNCTION\n";
const SOURCE: &str = "FUNCTION FC 1 : VOID\nBEGIN\n  SET;\nEND_FUNCTION\n\nFUNCTION FC 2 : VOID\nBEGIN\n  NOP 0;\nEND_FUNCTION\n";
const SOURCE_KEY: &str = "S7_Program/Sources/batch";
const SOURCE_PATH: &str = "view/S7_Program/Sources/batch.scl";
const BLOCK_KEY: &str = "S7_Program/FC1";
const BLOCK_PATH: &str = "view/S7_Program/Blocks/fc1.awl";

#[derive(Default)]
struct Fail {
    add_once: Cell<bool>,
    remove_once: Cell<bool>,
    copy_once: Cell<bool>,
    bad_copy_once: Cell<bool>,
    backup_once: Cell<bool>,
    hook: RefCell<Option<Box<dyn FnOnce()>>>,
}

#[derive(Clone)]
struct Handle {
    state: Rc<RefCell<Fake>>,
    original: Rc<BTreeMap<String, String>>,
    written: Rc<BTreeMap<String, String>>,
    fail: Rc<Fail>,
    calls: Rc<RefCell<Vec<String>>>,
    marker_at_write: Rc<RefCell<Vec<bool>>>,
    sync_root: PathBuf,
    copy: bool,
}

struct SharedStep7 {
    h: Handle,
}

impl SharedStep7 {
    fn note(&self, call: String) {
        self.h.calls.borrow_mut().push(call);
        let present = crate::sync::keep_failed(&self.h.sync_root).is_some();
        self.h.marker_at_write.borrow_mut().push(present);
    }
}

impl Step7 for SharedStep7 {
    fn snapshot(&mut self, out: &Path) -> Result<Option<crate::s7p_read::ProjectSnap>, String> {
        self.h.state.borrow_mut().snapshot(out)
    }

    fn reread(&mut self) -> Option<crate::s7p_read::ProjectSnap> {
        self.h.state.borrow_mut().reread()
    }

    fn generate(&mut self, only: Option<&[Wanted]>, out: &Path) -> Result<Generated, String> {
        self.note("generate".into());
        self.h.state.borrow_mut().generate(only, out)
    }

    fn write(
        &mut self,
        p: &ProgramRef,
        block: &str,
        source: &Path,
        out: &Path,
    ) -> Result<String, String> {
        self.h.state.borrow_mut().write(p, block, source, out)
    }

    fn write_source(
        &mut self,
        p: &ProgramRef,
        name: &str,
        source: &Path,
        out: &Path,
    ) -> Result<String, String> {
        self.h.state.borrow_mut().write_source(p, name, source, out)
    }

    fn add_source(
        &mut self,
        p: &ProgramRef,
        name: &str,
        file: &Path,
        out: &Path,
    ) -> Result<(), String> {
        self.note(format!("add_source {name}"));
        if self.h.copy && self.h.fail.add_once.replace(false) {
            return Err(format!("add source {name}: refused"));
        }
        Step7::add_source(&mut *self.h.state.borrow_mut(), p, name, file, out)
    }

    fn remove_source(&mut self, p: &ProgramRef, name: &str, out: &Path) -> Result<String, String> {
        self.note(format!("remove_source {name}"));
        if self.h.copy && self.h.fail.remove_once.replace(false) {
            return Err(format!("remove source {name}: refused"));
        }
        self.h.state.borrow_mut().remove_source(p, name, out)
    }

    fn copy_blocks(
        &mut self,
        p: &ProgramRef,
        from: BlockFrom,
        blocks: &[String],
        out: &Path,
    ) -> Result<Vec<Result<String, String>>, String> {
        self.note(format!("copy_blocks {}", blocks.join(",")));
        if self.h.copy && self.h.fail.copy_once.replace(false) {
            return Err("copy failed".into());
        }
        let mut answers = self
            .h
            .state
            .borrow_mut()
            .copy_blocks(p, from, blocks, out)?;
        if self.h.copy {
            for b in blocks {
                let text = if self.h.fail.bad_copy_once.replace(false) {
                    "FUNCTION FC 1 : VOID\nBEGIN\n  BROKEN;\nEND_FUNCTION\n".to_string()
                } else {
                    self.h
                        .original
                        .get(b)
                        .cloned()
                        .unwrap_or_else(|| format!("copied {b}\n"))
                };
                self.h.state.borrow_mut().add_block(b, &text);
            }
        }
        if answers.len() == blocks.len() {
            for a in &mut answers {
                if a.is_ok() {
                    *a = Ok("copied from the original".into());
                }
            }
        }
        if self.h.copy {
            let hook = self.h.fail.hook.borrow_mut().take();
            if let Some(hook) = hook {
                hook();
            }
        }
        Ok(answers)
    }

    fn copy_block(
        &mut self,
        p: &ProgramRef,
        block: &str,
        from: Option<&Path>,
        out: &Path,
    ) -> Result<String, String> {
        self.note(format!("copy_block {block} from backup"));
        if self.h.copy && self.h.fail.backup_once.replace(false) {
            return Err("copy from backup failed".into());
        }
        if self.h.copy && from.is_some_and(|p| p.to_string_lossy().contains("-s7backup")) {
            let text = self
                .h
                .written
                .get(block)
                .cloned()
                .unwrap_or_else(|| format!("copied {block}\n"));
            self.h.state.borrow_mut().add_block(block, &text);
            return Ok(format!("{block} copied from backup"));
        }
        self.h.state.borrow_mut().copy_block(p, block, from, out)
    }
}

struct KeepHost {
    copy: Handle,
    scratch: Handle,
    copy_dir: PathBuf,
    seen: Seen,
    look_calls: Rc<Cell<usize>>,
}

impl Host for KeepHost {
    fn look(&mut self) -> Seen {
        self.look_calls.set(self.look_calls.get() + 1);
        self.seen.clone()
    }

    fn add_project(&mut self, _: &ProjectRef, _: &Path) -> Result<String, String> {
        Err("not used".into())
    }

    fn importer(
        &mut self,
        _: &crate::ops::write_build::ImportJob,
    ) -> Result<Box<dyn Step7>, String> {
        Err("not used".into())
    }

    fn step7(&mut self, copy: &ProjectRef) -> Box<dyn Step7> {
        let path = copy.path.clone().unwrap_or_default();
        let handle = if path == self.copy_dir.display().to_string() {
            self.copy.clone()
        } else {
            self.scratch.clone()
        };
        Box::new(SharedStep7 { h: handle })
    }

    fn git(&self) -> String {
        "git".into()
    }
}

fn ready() -> Seen {
    Seen {
        processes: vec![("s7tgtopx.exe".into(), 400)],
        windows: vec!["SIMATIC Manager - plant".into()],
        step7_dir: Some(r"C:\Program Files (x86)\Siemens\Step7".into()),
        unwritable: Vec::new(),
    }
}

fn fake_sclbench(dir: &Path) -> PathBuf {
    let exe = dir.join("sclbench");
    let script = format!(
        r#"#!/bin/sh
echo "$@" >> "{dir}/log"
if [ "$1" = accept-diff ]; then
  copy=$(cat "{dir}/copy_path")
  printf '{{"copy":"%s","folder":"00000001","rows":[],"kept":0,"kept_not_written":0,"problem":null}}\n' "$copy"
  exit 0
fi
if [ "$1" = keep-original ] && [ "$2" = list ]; then
  if [ -e "{dir}/keep_list_fail" ]; then echo "error: cannot ask plant.sclb" >&2; exit 1; fi
  if [ -e "{dir}/kept.json" ]; then cat "{dir}/kept.json"; else printf '{{"blocks":[],"count":0}}\n'; fi
  exit 0
fi
if [ "$1" = keep-original ]; then
  if [ -e "{dir}/refuse_keep" ]; then echo "error: only FC and FB blocks can be kept" >&2; exit 1; fi
  for a in "$@"; do
    if [ "$a" = --dry-run ]; then
      if [ -e "{dir}/original_b" ]; then
        printf '{{"dry_run":true,"folder":"00000001","block":"FC1","content_hash":"hash-b","hash_version":1}}\n'
      else
        printf '{{"dry_run":true,"folder":"00000001","block":"FC1","content_hash":"hash-a","hash_version":1}}\n'
      fi
      exit 0
    fi
  done
  if [ -e "{dir}/after_commit" ]; then sh "{dir}/after_commit" || exit 1; fi
  if [ -e "{dir}/fail_keep" ]; then echo "error: keep store failed" >&2; exit 1; fi
  echo kept >> "{dir}/kept"
  printf '{{"ok":true,"folder":"00000001","block":"FC1"}}\n'
  exit 0
fi
if [ "$1" = project ] && [ "$2" = restore ]; then
  if [ -e "{dir}/fail_restore" ]; then echo "error: restore refused" >&2; exit 1; fi
  mkdir -p "$4"
  cp -R "{dir}/template/." "$4/"
  printf '{{"files":3}}\n'
  exit 0
fi
if [ "$1" = project ] && [ "$2" = stl ]; then
  printf 'FUNCTION FC 1 : VOID\nBEGIN\n  SET;\nEND_FUNCTION\n'
  exit 0
fi
if [ "$1" = verify ]; then
  if [ -e "{dir}/fail_verify" ]; then echo "error: verify could not read the copy" >&2; exit 2; fi
  printf '{{"ok":true,"equal":1,"rows":[]}}\n'
  exit 0
fi
echo "unexpected sclbench command: $*" >&2
exit 2
"#,
        dir = dir.display()
    );
    crate::util::test_script::write_script(&exe, &script);
    let _ = std::fs::remove_file(dir.join("log"));
    exe
}

struct Fixture {
    t: Tmp,
    sync: SyncDir,
    copy_dir: PathBuf,
    project: ProjectRef,
    tools: PathBuf,
    exe: PathBuf,
    host: KeepHost,
    keep: Handle,
    scratch: Handle,
}

fn fixture(tag: &str) -> Fixture {
    let root = std::env::temp_dir().join(format!("s7daemon-keep-{tag}-{}", crate::util::unique()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let copy_dir = root.join("copy");
    std::fs::create_dir_all(&copy_dir).unwrap();
    let tools = root.join("tools");
    std::fs::create_dir_all(&tools).unwrap();
    let template = tools.join("template");
    crate::s7p_read::write_test_programs(&template, &[("S7 Program", 1, 1)]).unwrap();
    let exe = fake_sclbench(&tools);
    std::fs::write(tools.join("copy_path"), copy_dir.display().to_string()).unwrap();
    let sclb = root.join("plant.sclb");
    std::fs::write(&sclb, "sqlite").unwrap();

    let sync = SyncDir::new(&root.join("copy-s7sync"), "git").with_sclbench(Ok(exe.clone()));
    assert!(sync.prepare(&copy_dir.display().to_string()).unwrap());
    let mut settings = sync.settings();
    settings.sclb = Some(sclb.display().to_string());
    settings.programs.insert(
        "S7_Program".into(),
        crate::desktop::selection::ProgramRef {
            name: "S7 Program".into(),
            parent: "CPU314".into(),
        },
    );
    sync.save_settings(&settings).unwrap();
    let source_file = sync::File {
        path: SOURCE_PATH.into(),
        text: blocks::normalize(SOURCE),
    };
    // A block defined by a source has no Blocks/ view file: only the source is in the sync.
    sync.write_file(&source_file, None).unwrap();
    sync.update_base(&[(SOURCE_KEY.into(), Some(source_file))], "test base")
        .unwrap();
    sync.git.commit_all("test sync").unwrap();

    let mut copy_fake = Fake::new(&[("FC1", WRITTEN), ("FC2", FC2)]);
    copy_fake.use_snapshot = true;
    copy_fake.add_source("batch", SourceKind::Scl, SOURCE);
    let mut scratch_fake = Fake::new(&[("FC1", ORIGINAL)]);
    scratch_fake.use_snapshot = true;

    let fail = Rc::new(Fail::default());
    let calls = Rc::new(RefCell::new(Vec::new()));
    let marker_at_write = Rc::new(RefCell::new(Vec::new()));
    let sync_root = sync.root.clone();
    let original = Rc::new(BTreeMap::from([("FC1".into(), ORIGINAL.into())]));
    let written = Rc::new(BTreeMap::from([
        ("FC1".into(), WRITTEN.into()),
        ("FC2".into(), FC2.into()),
    ]));
    let copy = Handle {
        state: Rc::new(RefCell::new(copy_fake)),
        original: original.clone(),
        written: written.clone(),
        fail: fail.clone(),
        calls: calls.clone(),
        marker_at_write: marker_at_write.clone(),
        sync_root: sync_root.clone(),
        copy: true,
    };
    let scratch = Handle {
        state: Rc::new(RefCell::new(scratch_fake)),
        original: original.clone(),
        written: written.clone(),
        fail: fail.clone(),
        calls: calls.clone(),
        marker_at_write,
        sync_root,
        copy: false,
    };
    let project = ProjectRef::from_path(&copy_dir.display().to_string());
    let host = KeepHost {
        copy: copy.clone(),
        scratch: scratch.clone(),
        copy_dir: copy_dir.clone(),
        seen: ready(),
        look_calls: Rc::new(Cell::new(0)),
    };
    Fixture {
        t: Tmp(root),
        sync,
        copy_dir,
        project,
        tools,
        exe,
        host,
        keep: copy,
        scratch,
    }
}

fn run(
    f: &mut Fixture,
    dry_run: bool,
) -> Result<crate::ops::write_build::keep::KeepOutcome, String> {
    let sclb = f.t.0.join("plant.sclb");
    let mut progress = |_: &str| {};
    let mut step = |_: &str, _: &str| {};
    let req = KeepRequest {
        sclb: &sclb,
        block: "FC1",
        reason: "mine",
        plc: None,
        dry_run,
        expect_fingerprint: None,
        progress: &mut progress,
        step: &mut step,
    };
    let mut scl = Sclbench { exe: f.exe.clone() };
    run_keep_locked(req, &mut f.host, &mut scl)
}

fn source_text(h: &Handle) -> String {
    h.state
        .borrow()
        .sources
        .get("batch")
        .map(|s| s.text.clone())
        .unwrap_or_default()
}

fn block_text(h: &Handle) -> String {
    h.state
        .borrow()
        .blocks
        .get("FC1")
        .cloned()
        .unwrap_or_default()
}

fn sync_log(f: &Fixture) -> String {
    std::fs::read_to_string(f.tools.join("log")).unwrap_or_default()
}

fn sync_head(f: &Fixture) -> (Option<String>, Option<String>) {
    (
        f.sync.git.resolve("HEAD"),
        f.sync.git.resolve(sync::BASE_REF),
    )
}

fn assert_same_as_backup(
    f: &Fixture,
    before_head: &(Option<String>, Option<String>),
    before_source: &str,
) {
    assert_eq!(block_text(&f.keep), WRITTEN);
    assert_eq!(source_text(&f.keep), before_source);
    assert_eq!(&sync_head(f), before_head);
    assert_eq!(
        crate::blocks::normalize(&crate::blocks::decode(
            &std::fs::read(f.sync.root.join(SOURCE_PATH)).unwrap()
        )),
        crate::blocks::normalize(before_source)
    );
    assert!(!f.sync.root.join(BLOCK_PATH).exists());
    assert!(sync::keep_failed(&f.sync.root).is_none());
    let backups = std::fs::read_dir(f.t.0.join(".copy-s7backup")).unwrap();
    assert!(backups.count() > 0);
}

#[test]
fn dry_run_writes_nothing_and_prints_the_plan() {
    let mut f = fixture("dry");
    let before = sync_head(&f);
    let out = run(&mut f, true).unwrap();
    assert!(out.dry_run && out.ok);
    assert_eq!(out.block, "FC1");
    assert_eq!(out.sources.len(), 1);
    assert_eq!(out.sources[0].source, "batch");
    assert!(
        out.sources[0].unit.contains("unit 1 of 2"),
        "{:?}",
        out.sources[0].unit
    );
    assert!(!out.backup.is_empty());
    let log = sync_log(&f);
    assert!(log.contains("accept-diff list"), "{log}");
    assert!(
        log.contains("keep-original") && log.contains("--dry-run"),
        "{log}"
    );
    assert!(!log.contains("project restore"), "{log}");
    assert!(!log.contains("verify"), "{log}");
    assert!(!log.contains("kept"), "{log}");
    assert!(
        f.keep.calls.borrow().is_empty(),
        "{:?}",
        f.keep.calls.borrow()
    );
    assert_eq!(sync_head(&f), before);
    assert_eq!(source_text(&f.keep), SOURCE);
    assert_eq!(block_text(&f.keep), WRITTEN);
    assert_eq!(block_text(&f.scratch), ORIGINAL);
    assert!(!f.t.0.join(".copy-s7backup").exists());
    assert!(!f.sync.root.join(".git/s7sync/keep-original").exists());
    assert!(!f.sync.root.join(".git/s7sync/keep-original-work").exists());
}

#[test]
fn success_cuts_the_unit_copies_the_original_records_sync_and_keeps_last() {
    let mut f = fixture("ok");
    let expected_cut = crate::ops::export::fragment::remove_unit_with_options(
        SOURCE.as_bytes(),
        "FC1",
        &BTreeMap::new(),
    )
    .unwrap();
    let expected_text = crate::blocks::normalize(&String::from_utf8_lossy(&expected_cut));
    let before_head = sync_head(&f);
    let out = run(&mut f, false).unwrap();
    assert!(out.ok, "{}", out.summary());
    assert_eq!(block_text(&f.keep), ORIGINAL);
    assert_eq!(source_text(&f.keep), expected_text);
    assert!(!source_text(&f.keep).contains("FC 1"));
    // every other unit and the comment/gap stayed; source stays on disk when units remain
    assert!(f.keep.state.borrow().sources.contains_key("batch"));
    // sync disk and base carry the cut source and original block
    assert_eq!(
        crate::blocks::normalize(&crate::blocks::decode(
            &std::fs::read(f.sync.root.join(SOURCE_PATH)).unwrap()
        )),
        expected_text
    );
    let base = f.sync.read_base_with_stamps().unwrap();
    assert_eq!(base.files[SOURCE_KEY].text, expected_text);
    assert_eq!(
        base.files[BLOCK_KEY].text,
        crate::blocks::normalize(ORIGINAL)
    );
    assert!(base.stamps.contains_key(SOURCE_KEY));
    assert!(base.stamps.contains_key(BLOCK_KEY));
    // sync committed and keep recorded last
    assert_ne!(sync_head(&f).0, before_head.0);
    let log = sync_log(&f);
    let verify = log.find("verify").unwrap();
    let keep_final = log.rfind("keep-original").unwrap();
    assert!(verify < keep_final, "{log}");
    assert!(
        log.lines().last().unwrap().starts_with("keep-original"),
        "{log}"
    );
    assert!(f.tools.join("kept").exists());
    assert!(f.t.0.join(".copy-s7backup").exists());
    let calls = f.keep.calls.borrow().clone();
    let add = calls
        .iter()
        .position(|c| c.starts_with("add_source"))
        .unwrap();
    let copy = calls
        .iter()
        .position(|c| c.starts_with("copy_blocks"))
        .unwrap();
    let generate = calls.iter().position(|c| c == "generate").unwrap();
    assert!(add < copy && copy < generate, "{calls:?}");
    assert!(f.keep.state.borrow().compiles.is_empty());
    assert!(f.keep.state.borrow().writes.is_empty());
    assert!(sync::keep_failed(&f.sync.root).is_none());
    assert!(
        f.keep.marker_at_write.borrow().iter().all(|m| *m)
            && !f.keep.marker_at_write.borrow().is_empty(),
        "the marker must be present at every fake write and gone at the end"
    );
    // backup contains the whole copy, the original source bytes and the sync backup
    let backup = std::path::PathBuf::from(&out.backup);
    assert!(backup.join(crate::step7::online::MARKER).is_file());
    assert!(
        backup
            .join("source-backup")
            .read_dir()
            .unwrap()
            .next()
            .is_some()
    );
    assert!(backup.join("s7sync-backup").join(SOURCE_PATH).is_file());
    // next status/import/export neither revive the old source nor report a conflict
    let status = crate::ops::status(&f.sync, &f.project).unwrap();
    assert!(status.items.is_empty(), "{:?}", status.items);
    let mut s7 = Step7For(&f.keep);
    let mut skip = Always(Resolution::Skip);
    let exported = crate::ops::export(&f.sync, &f.project, &mut s7, &mut skip, None).unwrap();
    assert!(
        !exported
            .items
            .iter()
            .any(|i| i.outcome == "conflict" || i.outcome == "error"),
        "{:?}",
        exported.items
    );
    assert_eq!(source_text(&f.keep), expected_text);
    let imported = crate::ops::import(
        &f.sync,
        &f.project,
        &mut s7,
        &crate::ops::NoGuard,
        &mut skip,
        false,
    )
    .unwrap();
    assert!(
        !imported
            .items
            .iter()
            .any(|i| i.outcome == "conflict" || i.outcome == "error"),
        "{:?}",
        imported.items
    );
    assert_eq!(source_text(&f.keep), expected_text);
    assert_eq!(block_text(&f.keep), ORIGINAL);
}

struct Step7For<'a>(&'a Handle);
impl Step7 for Step7For<'_> {
    fn generate(&mut self, only: Option<&[Wanted]>, out: &Path) -> Result<Generated, String> {
        self.0.state.borrow_mut().generate(only, out)
    }
    fn write(&mut self, p: &ProgramRef, b: &str, s: &Path, o: &Path) -> Result<String, String> {
        self.0.state.borrow_mut().write(p, b, s, o)
    }
    fn write_source(
        &mut self,
        p: &ProgramRef,
        n: &str,
        s: &Path,
        o: &Path,
    ) -> Result<String, String> {
        self.0.state.borrow_mut().write_source(p, n, s, o)
    }
    fn snapshot(&mut self, out: &Path) -> Result<Option<crate::s7p_read::ProjectSnap>, String> {
        self.0.state.borrow_mut().snapshot(out)
    }
    fn reread(&mut self) -> Option<crate::s7p_read::ProjectSnap> {
        self.0.state.borrow_mut().reread()
    }
    fn add_source(&mut self, p: &ProgramRef, n: &str, f: &Path, o: &Path) -> Result<(), String> {
        Step7::add_source(&mut *self.0.state.borrow_mut(), p, n, f, o)
    }
    fn remove_source(&mut self, p: &ProgramRef, n: &str, o: &Path) -> Result<String, String> {
        self.0.state.borrow_mut().remove_source(p, n, o)
    }
}

const SOURCE2: &str = "FUNCTION FC 1 : VOID\nBEGIN\n  NOP 0;\nEND_FUNCTION\n\nFUNCTION FC 3 : VOID\nBEGIN\n  SET;\nEND_FUNCTION\n";
const SOURCE2_KEY: &str = "S7_Program/Sources/batch2";
const SOURCE2_PATH: &str = "view/S7_Program/Sources/batch2.scl";

fn add_second_source(f: &mut Fixture, text: &str) {
    f.keep
        .state
        .borrow_mut()
        .add_source("batch2", SourceKind::Scl, text);
    let file = sync::File {
        path: SOURCE2_PATH.into(),
        text: blocks::normalize(text),
    };
    f.sync.write_file(&file, None).unwrap();
    f.sync
        .update_base(&[(SOURCE2_KEY.into(), Some(file))], "second source")
        .unwrap();
    f.sync.git.commit_all("second source").unwrap();
}

#[test]
fn a_block_in_two_sources_is_cut_from_both_and_returned_on_failure() {
    let mut f = fixture("two");
    add_second_source(&mut f, SOURCE2);
    let status = crate::ops::status(&f.sync, &f.project).unwrap();
    assert!(
        status
            .problems
            .iter()
            .any(|p| p.contains("defined by") || p.contains("FC1")),
        "{:?}",
        status.problems
    );
    let before_head = sync_head(&f);
    let out = run(&mut f, false).unwrap();
    let names: Vec<&str> = out.sources.iter().map(|s| s.source.as_str()).collect();
    assert_eq!(names, vec!["batch", "batch2"]);
    assert!(!source_text(&f.keep).contains("FC 1"));
    let s2 = f
        .keep
        .state
        .borrow()
        .sources
        .get("batch2")
        .unwrap()
        .text
        .clone();
    assert!(!s2.contains("FC 1") && s2.contains("FC 3"), "{s2}");
    let base = f.sync.read_base_with_stamps().unwrap();
    assert!(!base.files[SOURCE_KEY].text.contains("FC 1"));
    assert!(!base.files[SOURCE2_KEY].text.contains("FC 1"));
    assert_eq!(base.files[BLOCK_KEY].text, blocks::normalize(ORIGINAL));
    assert_ne!(sync_head(&f).0, before_head.0);

    // a failure returns both sources and both sync files
    let mut f = fixture("two-fail");
    add_second_source(&mut f, SOURCE2);
    let before_head = sync_head(&f);
    f.keep.fail.bad_copy_once.set(true);
    let err = run(&mut f, false).unwrap_err();
    assert!(err.contains("put back"), "{err}");
    assert_eq!(source_text(&f.keep), blocks::normalize(SOURCE));
    assert_eq!(
        f.keep.state.borrow().sources.get("batch2").unwrap().text,
        blocks::normalize(SOURCE2)
    );
    let base = f.sync.read_base_with_stamps().unwrap();
    assert_eq!(base.files[SOURCE_KEY].text, blocks::normalize(SOURCE));
    assert_eq!(base.files[SOURCE2_KEY].text, blocks::normalize(SOURCE2));
    assert!(!base.files.contains_key(BLOCK_KEY));
    assert_eq!(sync_head(&f).0, before_head.0);
    assert!(sync::keep_failed(&f.sync.root).is_none());
}

#[test]
fn two_units_in_one_source_are_both_cut() {
    let mut f = fixture("two-units");
    let both = "FUNCTION FC 1 : VOID\nBEGIN\n  SET;\nEND_FUNCTION\n\nFUNCTION FC 2 : VOID\nBEGIN\n  NOP 0;\nEND_FUNCTION\n\nFUNCTION FC 1 : VOID\nBEGIN\n  SET;\nEND_FUNCTION\n";
    {
        let mut st = f.keep.state.borrow_mut();
        st.sources.clear();
        st.add_source("batch", SourceKind::Scl, both);
    }
    f.sync
        .write_file(
            &sync::File {
                path: SOURCE_PATH.into(),
                text: blocks::normalize(both),
            },
            None,
        )
        .unwrap();
    f.sync
        .update_base(
            &[(
                SOURCE_KEY.into(),
                Some(sync::File {
                    path: SOURCE_PATH.into(),
                    text: blocks::normalize(both),
                }),
            )],
            "both units",
        )
        .unwrap();
    f.sync.git.commit_all("both units").unwrap();
    let out = run(&mut f, false).unwrap();
    assert_eq!(out.sources[0].units.len(), 2);
    let left = source_text(&f.keep);
    assert!(!left.contains("FC 1"), "{left}");
    assert!(left.contains("FC 2"), "{left}");
}

#[test]
fn unsynced_changes_in_the_copy_sync_folder_are_refused() {
    let mut f = fixture("dirty");
    let mut text = crate::blocks::normalize(SOURCE);
    text.push_str("// dirty\n");
    crate::ops::tests::edit(&f.sync, SOURCE_PATH, &text);
    let err = run(&mut f, false).unwrap_err();
    assert!(err.contains("changes not yet synced"), "{err}");
}

#[test]
fn uncommitted_sync_changes_with_a_clean_base_ask_to_commit_first() {
    let mut f = fixture("uncommitted");
    let text = crate::blocks::normalize(SOURCE) + "// uncommitted\n";
    let file = sync::File {
        path: SOURCE_PATH.into(),
        text: text.clone(),
    };
    f.sync.write_file(&file, None).unwrap();
    f.sync
        .update_base(&[(SOURCE_KEY.into(), Some(file))], "base moved")
        .unwrap();
    let err = run(&mut f, false).unwrap_err();
    assert!(err.contains("commit the sync folder first"), "{err}");
    assert!(!err.contains("changes not yet synced"), "{err}");
}

#[test]
fn a_setting_s7daemon_stored_itself_does_not_stop_a_keep_and_stays() {
    let mut f = fixture("settings");
    f.sync.git.commit_all("settings").unwrap();
    crate::sync::save_upload(&f.sync.root, "upload").unwrap();
    let settings = std::fs::read(f.sync.root.join(crate::sync::SETTINGS)).unwrap();
    let changed = format!(" M {}", crate::sync::SETTINGS);
    let status = |f: &Fixture| f.sync.git.run(&["status", "--porcelain"]).unwrap();
    assert_eq!(status(&f).trim_end(), changed);
    run(&mut f, false).unwrap();
    assert_eq!(status(&f).trim_end(), changed, "left uncommitted as it was");
    assert_eq!(
        std::fs::read(f.sync.root.join(crate::sync::SETTINGS)).unwrap(),
        settings
    );
}

#[test]
fn sclbench_keep_refusals_are_refused_before_writing() {
    let mut f = fixture("cli-refuse");
    std::fs::write(f.tools.join("refuse_keep"), "1").unwrap();
    let err = run(&mut f, false).unwrap_err();
    assert!(err.contains("only FC and FB blocks"), "{err}");
    assert!(f.keep.calls.borrow().is_empty());
    assert!(!f.t.0.join(".copy-s7backup").exists());
}

#[test]
fn take_refusals_stop_before_writing() {
    let mut f = fixture("take-refuse");
    f.host.seen.processes.push(("s7wsvapx.exe".into(), 100));
    let err = run(&mut f, false).unwrap_err();
    assert!(err.contains("PLCSIM"), "{err}");
    assert!(f.keep.calls.borrow().is_empty());
}

#[test]
fn failures_at_steps_3_4_and_5_return_everything() {
    for step in ["3", "4", "5"] {
        let mut f = fixture(&format!("fail-{step}"));
        let before_head = sync_head(&f);
        let before_source = source_text(&f.keep);
        match step {
            "3" => f.keep.fail.add_once.set(true),
            "4" => std::fs::write(f.tools.join("fail_restore"), "1").unwrap(),
            "5" => f.keep.fail.bad_copy_once.set(true),
            _ => unreachable!(),
        }
        let err = run(&mut f, false).unwrap_err();
        assert!(err.contains("put back"), "{step}: {err}");
        assert!(!err.contains("FAILED"), "{step}: {err}");
        assert_same_as_backup(&f, &before_head, &before_source);
        assert!(!f.tools.join("kept").exists(), "{step}");
        assert!(sync::keep_failed(&f.sync.root).is_none(), "{step}");
        assert!(
            f.keep.marker_at_write.borrow().iter().all(|m| *m),
            "{step}: a write happened without the marker"
        );
    }
}

#[test]
fn failure_at_step_6_returns_everything_and_keeps_none() {
    for flag in ["fail_verify", "fail_keep"] {
        let mut f = fixture(&format!("fail-6-{flag}"));
        let before_head = sync_head(&f);
        let before_source = source_text(&f.keep);
        std::fs::write(f.tools.join(flag), "1").unwrap();
        let err = run(&mut f, false).unwrap_err();
        assert!(err.contains("put back"), "{flag}: {err}");
        assert_same_as_backup(&f, &before_head, &before_source);
        assert!(!f.tools.join("kept").exists(), "{flag}");
        assert!(sync::keep_failed(&f.sync.root).is_none(), "{flag}");
        assert!(
            f.keep.marker_at_write.borrow().iter().all(|m| *m),
            "{flag}: a write happened without the marker"
        );
        // the copy's sync folder is usable again after the rollback
        let status = crate::ops::status(&f.sync, &f.project).unwrap();
        assert!(status.items.is_empty(), "{flag}: {:?}", status.items);
    }
}

fn add_committed_user_files(f: &Fixture) {
    let root = &f.sync.root;
    std::fs::write(root.join("user-tracked.txt"), b"tracked before\n").unwrap();
    std::fs::write(root.join("user-staged.txt"), b"staged before\n").unwrap();
    f.sync.git.run(&["add", "-A"]).unwrap();
    f.sync.git.commit_all("user files").unwrap();
}

#[test]
fn user_files_changed_during_a_failed_keep_survive_rollback() {
    for failure in ["bad_copy", "fail_keep"] {
        let mut f = fixture(&format!("user-files-{failure}"));
        add_committed_user_files(&f);
        let before_head = sync_head(&f);
        let root = f.sync.root.clone();
        let git = f.sync.git.clone();
        let hook_root = root.clone();
        *f.keep.fail.hook.borrow_mut() = Some(Box::new(move || {
            std::fs::write(hook_root.join("user-tracked.txt"), b"tracked after\n").unwrap();
            std::fs::write(hook_root.join("user-staged.txt"), b"staged after\n").unwrap();
            git.run(&["add", "user-staged.txt"]).unwrap();
            std::fs::write(hook_root.join("user-untracked.txt"), b"untracked after\n").unwrap();
        }));
        match failure {
            "bad_copy" => f.keep.fail.bad_copy_once.set(true),
            "fail_keep" => std::fs::write(f.tools.join("fail_keep"), "1").unwrap(),
            _ => unreachable!(),
        }
        let err = run(&mut f, false).unwrap_err();
        assert!(err.contains("put back"), "{failure}: {err}");
        assert!(
            !err.contains("PUTTING EVERYTHING BACK FAILED"),
            "{failure}: {err}"
        );
        assert_eq!(
            std::fs::read(root.join("user-tracked.txt")).unwrap(),
            b"tracked after\n",
            "{failure}"
        );
        assert_eq!(
            std::fs::read(root.join("user-staged.txt")).unwrap(),
            b"staged after\n",
            "{failure}"
        );
        assert_eq!(
            std::fs::read(root.join("user-untracked.txt")).unwrap(),
            b"untracked after\n",
            "{failure}"
        );
        let status = f.sync.git.run(&["status", "--porcelain"]).unwrap();
        let lines: Vec<&str> = status.lines().collect();
        assert!(
            lines.contains(&" M user-tracked.txt"),
            "{failure}: {status:?}"
        );
        assert!(
            lines.contains(&"M  user-staged.txt"),
            "{failure}: {status:?}"
        );
        assert!(
            lines.contains(&"?? user-untracked.txt"),
            "{failure}: {status:?}"
        );
        assert!(!root.join(BLOCK_PATH).exists(), "{failure}");
        assert_eq!(sync_head(&f), before_head, "{failure}");
        assert!(sync::keep_failed(&root).is_none(), "{failure}");
    }
}

#[test]
fn a_user_edit_to_a_keep_written_file_is_left_and_keeps_the_marker() {
    for failure in ["bad_copy", "fail_keep"] {
        let mut f = fixture(&format!("own-edit-{failure}"));
        let before_head = sync_head(&f);
        let root = f.sync.root.clone();
        let path = root.join(SOURCE_PATH);
        let hook_path = path.clone();
        let user = b"FUNCTION FC 1 : VOID\r\nBEGIN\r\n  // user edit\r\nEND_FUNCTION\r\n";
        *f.keep.fail.hook.borrow_mut() = Some(Box::new(move || {
            std::fs::write(&hook_path, user).unwrap();
        }));
        match failure {
            "bad_copy" => f.keep.fail.bad_copy_once.set(true),
            "fail_keep" => std::fs::write(f.tools.join("fail_keep"), "1").unwrap(),
            _ => unreachable!(),
        }
        let err = run(&mut f, false).unwrap_err();
        assert!(
            err.contains("PUTTING EVERYTHING BACK FAILED"),
            "{failure}: {err}"
        );
        assert!(err.contains(SOURCE_PATH), "{failure}: {err}");
        assert!(err.contains("left as it is"), "{failure}: {err}");
        assert_eq!(std::fs::read(&path).unwrap(), user, "{failure}");
        let marker = sync::keep_failed(&root).expect("marker");
        assert!(marker.contains(SOURCE_PATH), "{failure}: {marker}");
        assert_eq!(sync_head(&f), before_head, "{failure}");
        let status = f.sync.git.run(&["status", "--porcelain"]).unwrap();
        assert!(
            status
                .lines()
                .any(|line| line == format!(" M {SOURCE_PATH}")),
            "{failure}: {status:?}"
        );
    }
}

#[test]
fn refs_changed_after_the_keep_are_left_and_named() {
    let mut f = fixture("refs-moved");
    let root = f.sync.root.display().to_string();
    let script = format!(
        "#!/bin/sh\nset -e\ngit -C '{root}' -c user.name=user -c user.email=user@localhost commit -q --allow-empty -m 'user commit'\ngit -C '{root}' update-ref refs/s7sync/base HEAD\n"
    );
    std::fs::write(f.tools.join("after_commit"), script).unwrap();
    std::fs::write(f.tools.join("fail_keep"), "1").unwrap();
    let err = run(&mut f, false).unwrap_err();
    assert!(err.contains("PUTTING EVERYTHING BACK FAILED"), "{err}");
    assert!(err.contains("sync branch"), "{err}");
    assert!(err.contains("sync base"), "{err}");
    assert!(err.contains("left as it is"), "{err}");
    assert!(sync::keep_failed(&f.sync.root).is_some());
    let subject = f.sync.git.run(&["log", "-1", "--format=%s"]).unwrap();
    assert_eq!(subject.trim(), "user commit");
}

#[test]
fn a_failed_return_blocks_later_writes_and_names_the_backup() {
    let _serial = online_restore::RESTORE_LOCK.lock().unwrap();
    let mut f = fixture("fail-back");
    std::fs::write(f.tools.join("fail_restore"), "1").unwrap();
    f.keep.fail.backup_once.set(true);
    let err = run(&mut f, false).unwrap_err();
    assert!(err.contains("PUTTING EVERYTHING BACK FAILED"), "{err}");
    assert!(err.contains("-s7backup"), "{err}");
    let marker = sync::keep_failed(&f.sync.root).expect("marker");
    assert!(marker.contains("-s7backup"), "{marker}");
    let refused = run(&mut f, true).unwrap_err();
    assert!(refused.contains("previous keep-original"), "{refused}");
    let refused = sync::refuse_keep_failed_beside(&f.copy_dir).unwrap_err();
    assert!(refused.contains("-s7backup"), "{refused}");
    // a take into the same copy is refused too
    let err = online_restore::retry_busy(|| {
        online_restore::restore_from_cpu(online_restore::RestoreRequest {
            project: &f.project,
            program: None,
            block: "FC1",
            keep_startup: false,
            update_source: false,
            source_only: false,
            scratch: &f.t.0.join("scratch-take"),
            backup: &f.t.0.join("backup-take"),
            setup: crate::step7::ComSetup::default(),
            sclbench: Ok(std::path::PathBuf::from("sclbench")),
            seen: &ready(),
            progress: &mut |_: &str| {},
        })
    })
    .unwrap_err();
    assert!(err.contains("previous keep-original"), "{err}");
}

#[test]
fn only_unit_in_a_source_removes_the_source() {
    let mut f = fixture("only");
    let only = "FUNCTION FC 1 : VOID\nBEGIN\n  SET;\nEND_FUNCTION\n";
    {
        let mut st = f.keep.state.borrow_mut();
        st.sources.clear();
        st.add_source("batch", SourceKind::Scl, only);
        st.add_block("FC1", WRITTEN);
        st.add_block("FC2", FC2);
    }
    // sync source must match the new source
    f.sync
        .write_file(
            &sync::File {
                path: SOURCE_PATH.into(),
                text: crate::blocks::normalize(only),
            },
            None,
        )
        .unwrap();
    f.sync
        .update_base(
            &[(
                SOURCE_KEY.into(),
                Some(sync::File {
                    path: SOURCE_PATH.into(),
                    text: crate::blocks::normalize(only),
                }),
            )],
            "only base",
        )
        .unwrap();
    f.sync.git.commit_all("only").unwrap();
    run(&mut f, false).unwrap();
    assert!(!f.keep.state.borrow().sources.contains_key("batch"));
    assert!(!f.sync.root.join(SOURCE_PATH).exists());
    let base = f.sync.read_base_with_stamps().unwrap();
    assert!(!base.files.contains_key(SOURCE_KEY));
}

#[test]
fn a_confirmed_keep_needs_the_fingerprint_of_its_dry_run() {
    assert!(require_fingerprint(true, None).is_ok());
    assert!(require_fingerprint(false, Some("fp")).is_ok());
    assert!(
        require_fingerprint(false, None)
            .unwrap_err()
            .contains("fingerprint")
    );
    assert!(
        require_fingerprint(false, Some("   "))
            .unwrap_err()
            .contains("fingerprint")
    );
}

/// The stored original in the `.sclb` is part of what the dry run checked: replacing it with
/// another version that points to the same unchanged copy changes the fingerprint and refuses
/// the old confirmation before any backup.
#[test]
fn a_stored_original_changed_between_the_dry_run_and_the_keep_is_refused() {
    let mut f = fixture("stale-original");
    let dry = run(&mut f, true).unwrap();
    let fingerprint = dry.fingerprint.clone();
    assert!(!fingerprint.is_empty());
    // another stored original in the .sclb: same copy, another content hash
    std::fs::write(f.tools.join("original_b"), "another original").unwrap();
    let dry_after = run(&mut f, true).unwrap();
    assert_ne!(fingerprint, dry_after.fingerprint);
    let before_head = sync_head(&f);
    let before_source = source_text(&f.keep);
    let sclb = f.t.0.join("plant.sclb");
    let mut progress = |_: &str| {};
    let mut step = |_: &str, _: &str| {};
    let req = KeepRequest {
        sclb: &sclb,
        block: "FC1",
        reason: "mine",
        plc: None,
        dry_run: false,
        expect_fingerprint: Some(&fingerprint),
        progress: &mut progress,
        step: &mut step,
    };
    let mut scl = Sclbench { exe: f.exe.clone() };
    let why = run_keep_locked(req, &mut f.host, &mut scl).unwrap_err();
    assert_eq!(why, "the copy changed since the check: check again");
    assert_eq!(block_text(&f.keep), WRITTEN);
    assert_eq!(source_text(&f.keep), before_source);
    assert_eq!(sync_head(&f), before_head);
    assert!(!f.t.0.join(".copy-s7backup").exists());
}

#[test]
fn a_source_changed_between_the_dry_run_and_the_keep_is_refused() {
    let mut f = fixture("stale");
    let dry = run(&mut f, true).unwrap();
    let fingerprint = dry.fingerprint.clone();
    assert!(!fingerprint.is_empty());
    // the backup's unique name is not part of the fingerprint
    let dry_again = run(&mut f, true).unwrap();
    assert_eq!(fingerprint, dry_again.fingerprint);
    assert_ne!(dry.backup, dry_again.backup);
    // a source of the copy changed between check and confirmation
    let changed = format!("{SOURCE}\n// a later edit\n");
    f.keep
        .state
        .borrow_mut()
        .add_source("batch", crate::sources::SourceKind::Scl, &changed);
    let before_head = sync_head(&f);
    let before_source = source_text(&f.keep);
    let sclb = f.t.0.join("plant.sclb");
    let mut progress = |_: &str| {};
    let mut step = |_: &str, _: &str| {};
    let req = KeepRequest {
        sclb: &sclb,
        block: "FC1",
        reason: "mine",
        plc: None,
        dry_run: false,
        expect_fingerprint: Some(&fingerprint),
        progress: &mut progress,
        step: &mut step,
    };
    let mut scl = Sclbench { exe: f.exe.clone() };
    let why = run_keep_locked(req, &mut f.host, &mut scl).unwrap_err();
    assert_eq!(why, "the copy changed since the check: check again");
    // nothing was backed up or written
    assert_eq!(block_text(&f.keep), WRITTEN);
    assert_eq!(source_text(&f.keep), before_source);
    assert_eq!(sync_head(&f), before_head);
    assert!(!f.t.0.join(".copy-s7backup").exists());
}

#[test]
fn taking_a_kept_block_is_refused_before_the_backup_or_a_write() {
    let _serial = online_restore::RESTORE_LOCK.lock().unwrap();
    let f = fixture("take-kept");
    crate::s7p_read::write_test_programs(&f.copy_dir, &[("S7 Program", 1, 1)]).unwrap();
    std::fs::write(
        f.tools.join("kept.json"),
        r#"{"blocks":[{"folder":"00000001","block":"FC1"}],"count":1}"#,
    )
    .unwrap();
    let mut project = f.project.clone();
    project.name = format!("copy-kept-{}", crate::util::unique());
    let backup = f.t.0.join("backup-take");
    let scratch = f.t.0.join("scratch-take");
    let mut progress = |_: &str| {};
    let err = online_restore::retry_busy(|| {
        online_restore::restore_from_cpu(online_restore::RestoreRequest {
            project: &project,
            program: None,
            block: "FC1",
            keep_startup: false,
            update_source: false,
            source_only: false,
            scratch: &scratch,
            backup: &backup,
            setup: crate::step7::ComSetup::default(),
            sclbench: Ok(f.exe.clone()),
            seen: &ready(),
            progress: &mut progress,
        })
    })
    .unwrap_err();
    assert_eq!(
        err,
        "FC1 is kept as the original in plant.sclb: use the restored source again (withdraw) first"
    );
    assert!(!backup.exists(), "no backup before the refusal");
    assert!(!scratch.exists(), "no scratch before the refusal");
    assert!(
        f.keep.calls.borrow().is_empty(),
        "nothing read or written through STEP 7: {:?}",
        f.keep.calls.borrow()
    );

    let program = ProgramRef {
        name: "S7 Program".into(),
        parent: "CPU314".into(),
    };
    let backup = f.t.0.join("backup-upload");
    let scratch = f.t.0.join("scratch-upload");
    let err = online_restore::retry_busy(|| {
        online_restore::restore_from_upload(
            online_restore::RestoreRequest {
                project: &project,
                program: None,
                block: "FC1",
                keep_startup: false,
                update_source: false,
                source_only: false,
                scratch: &scratch,
                backup: &backup,
                setup: crate::step7::ComSetup::default(),
                sclbench: Ok(f.exe.clone()),
                seen: &ready(),
                progress: &mut progress,
            },
            online_restore::UploadRestore {
                folder: &f.t.0.join("no-upload"),
                program: &program,
                program_folder: Some("00000001"),
            },
        )
    })
    .unwrap_err();
    assert_eq!(
        err,
        "FC1 is kept as the original in plant.sclb: use the restored source again (withdraw) first"
    );
    assert!(!backup.exists(), "no upload backup before the refusal");
    assert!(!scratch.exists(), "no upload scratch before the refusal");
    assert!(f.keep.calls.borrow().is_empty());
}

fn touch_same_bytes(path: &Path) {
    let bytes = std::fs::read(path).unwrap();
    std::fs::write(path, bytes).unwrap();
}

#[test]
fn a_successful_keep_commits_what_git_add_would_and_leaves_the_tree_clean() {
    let mut f = fixture("commit-filtered");
    let expected_cut = crate::ops::export::fragment::remove_unit_with_options(
        SOURCE.as_bytes(),
        "FC1",
        &BTreeMap::new(),
    )
    .unwrap();
    let expected_text = crate::blocks::normalize(&String::from_utf8_lossy(&expected_cut));
    run(&mut f, false).unwrap();
    let source = f.sync.root.join(SOURCE_PATH);
    let block = f.sync.root.join(BLOCK_PATH);
    touch_same_bytes(&source);
    touch_same_bytes(&block);
    let status = f.sync.git.run(&["status", "--porcelain"]).unwrap();
    assert_eq!(status, "", "after keep: {status:?}");
    let source_blob = f
        .sync
        .git
        .run(&["show", &format!("HEAD:{SOURCE_PATH}")])
        .unwrap();
    assert!(
        !source_blob.contains('\r'),
        "source blob kept CRLF: {source_blob:?}"
    );
    let block_blob = f
        .sync
        .git
        .run(&["show", &format!("HEAD:{BLOCK_PATH}")])
        .unwrap();
    assert!(
        !block_blob.contains('\r'),
        "block blob kept CRLF: {block_blob:?}"
    );
    assert_eq!(crate::blocks::normalize(&source_blob), expected_text);
    assert_eq!(
        crate::blocks::normalize(&block_blob),
        blocks::normalize(ORIGINAL)
    );
    let numstat = f
        .sync
        .git
        .run(&["show", "--numstat", "--format=", "HEAD"])
        .unwrap();
    let source_line = numstat
        .lines()
        .find(|l| l.ends_with(SOURCE_PATH))
        .unwrap_or_else(|| panic!("no source in numstat: {numstat:?}"));
    let fields: Vec<&str> = source_line.split('\t').collect();
    let old_lines = blocks::normalize(SOURCE).lines().count();
    let new_lines = expected_text.lines().count();
    let cut_lines = (old_lines - new_lines).to_string();
    assert_eq!(
        (fields[0], fields[1]),
        ("0", cut_lines.as_str()),
        "only the cut lines: {numstat:?}"
    );
}

#[test]
fn a_rollback_leaves_the_tree_clean_with_or_without_the_commit() {
    for (failure, flag) in [
        ("before-commit", "fail_verify"),
        ("after-commit", "fail_keep"),
    ] {
        let mut f = fixture(&format!("rollback-clean-{failure}"));
        std::fs::write(f.tools.join(flag), "1").unwrap();
        let err = run(&mut f, false).unwrap_err();
        assert!(err.contains("put back"), "{failure}: {err}");
        let source = f.sync.root.join(SOURCE_PATH);
        touch_same_bytes(&source);
        let status = f.sync.git.run(&["status", "--porcelain"]).unwrap();
        assert_eq!(status, "", "{failure} status: {status:?}");
        assert_eq!(
            f.sync.git.run(&["diff", "--stat"]).unwrap(),
            "",
            "{failure} unstaged diff"
        );
        assert_eq!(
            f.sync.git.run(&["diff", "--cached", "--stat"]).unwrap(),
            "",
            "{failure} staged diff"
        );
    }
}
