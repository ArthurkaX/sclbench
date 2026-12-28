//! A sync folder linked to a `.sclb`, against the fake STEP 7 and a fake sclbench: what the
//! `.sclb` refuses is not written, what is written is kept as an edit, a change made in STEP 7
//! too, and what sclbench cannot take waits in the queue.

#![cfg(unix)]

use super::*;
use crate::ops::sclb;

/// A `sclbench` answering `edit --check --json` and `edit --from --note` as the real one does:
/// a text with `STALE` is refused as stale, one with `REFUSE` refused at `--from`, a block named
/// in `copied` is one the `.sclb` copies; while `locked` exists it cannot open the `.sclb`.
pub(super) fn fake_sclbench(dir: &Path) -> PathBuf {
    let exe = dir.join("sclbench");
    let script = format!(
        r#"#!/bin/sh
if [ "$2" = stamps ]; then
  printf '%s\n' "$*" >> "{dir}/stamps.log"
  test -e "{dir}/stamps.exit" && exit "$(cat "{dir}/stamps.exit")"
  if [ -e "{dir}/stamps.seq" ]; then
    head -n 1 "{dir}/stamps.seq"
    sed -i '1d' "{dir}/stamps.seq"
    exit 0
  fi
  if [ -e "{dir}/stamps.json" ]; then cat "{dir}/stamps.json"; fi
  exit 0
fi
if [ "$1" = keep-original ]; then
  test -e "{dir}/locked" && {{ echo "error: $2: database is locked" >&2; exit 1; }}
  test -e "{dir}/keep-fail" && {{ echo "error: cannot ask $2" >&2; exit 1; }}
  if [ -e "{dir}/kept.json" ]; then cat "{dir}/kept.json"; else printf '{{"blocks":[],"count":0}}\n'; fi
  exit 0
fi
echo "$@" >> "{dir}/cli.log"
if [ "$1" = project ]; then
  if [ -e "{dir}/norestore" ]; then echo "error: restore refused" >&2; exit 1; fi
  mkdir -p "$4"; touch "$4/plant.s7p"; echo '{{"files":3}}'; exit 0
fi
if [ -e "{dir}/locked" ]; then echo "error: $2: database is locked" >&2; exit 1; fi
block="$3"; file="$5"; check=no; over=no; over_file=; prev=
for a in "$@"; do
  [ "$a" = --check ] && check=yes
  if [ "$prev" = --over ]; then over_file="$a"; over=yes; fi
  prev="$a"
done
if [ $check = yes ]; then
  if grep -qx "$block" "{dir}/copied" 2>/dev/null; then
    printf '{{"block":"%s","ok":false,"refused":"block","reason":"%s is copied by the build: no source of it to edit","stale":[]}}\n' "$block" "$block"; exit 1
  fi
  if grep -q KEPT "$file"; then
    printf '{{"block":"%s","ok":false,"refused":"kept","reason":"%s has its original kept and cannot be edited; take the keep back with `sclbench keep-original plant.sclb %s --withdraw`","stale":[]}}\n' "$block" "$block" "$block"; exit 1
  fi
  if grep -q MOVED "$file"; then
    printf '{{"block":"%s","ok":false,"refused":"stale","reason":"an edit changing what copied blocks were compiled against","stale":[{{"block":"%s","copied":["OB1"],"against":"IN1 (byte 2.0)"}}]}}\n' "$block" "$block"; exit 1
  fi
  if grep -q STALE "$file"; then
    if [ $over = yes ] && grep -q ALREADY "$over_file"; then
      printf '{{"block":"%s","ok":true,"refused":null,"stale":[],"already_stale":[{{"block":"%s","copied":["OB1"],"against":"IN1 (byte 2.0)"}}],"folder":"00000001","generate_first":[],"with_them":[]}}\n' "$block" "$block"; exit 0
    fi
    printf '{{"block":"%s","ok":false,"refused":"stale","reason":"an edit changing what copied blocks were compiled against","stale":[{{"block":"%s","copied":["OB1"],"against":"IN1 (byte 2.0)"}}]}}\n' "$block" "$block"; exit 1
  fi
  # a text with NEEDS names blocks the upload holds without declaration
  if grep -q NEEDS "$file"; then
    printf '{{"block":"%s","ok":true,"refused":null,"stale":[],"folder":"00000001","generate_first":["FC12"],"with_them":%s}}\n' "$block" "$(cat "{dir}/with_them" 2>/dev/null || echo '[]')"; exit 0
  fi
  printf '{{"block":"%s","ok":true,"refused":null,"stale":[],"generate_first":[],"with_them":[]}}\n' "$block"; exit 0
fi
if grep -q REFUSE "$file"; then echo "error: $file: the source is of FB9, not of $block; nothing kept" >&2; exit 1; fi
if grep -q KEPT "$file"; then echo "error: $block has its original kept and cannot be edited; take the keep back with \`sclbench keep-original plant.sclb $block --withdraw\`" >&2; exit 1; fi
if [ -e "{dir}/last.$block" ] && cmp -s "$file" "{dir}/last.$block"; then
  printf '00000001\t%s\tthe edit in force is this text already: nothing kept\n' "$block"
  exit 0
fi
n=$(cat "{dir}/n" 2>/dev/null || echo 6); n=$((n+1)); echo $n > "{dir}/n"
cp "$file" "{dir}/last.$block"
printf '00000001\t%s\tedit #%s kept (2 lines changed against the generated x.scl); the next build writes it\n' "$block" "$n"
"#,
        dir = dir.display()
    );
    crate::util::test_script::write_script(&exe, &script);
    let _ = std::fs::remove_file(dir.join("cli.log"));
    let _ = std::fs::remove_file(dir.join("n"));
    if let Ok(entries) = std::fs::read_dir(dir) {
        for e in entries.flatten() {
            if e.file_name().to_string_lossy().starts_with("last.") {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
    exe
}

const FB10: &str = "view/S7_Program/Blocks/fb10.awl";
const FB20: &str = "view/S7_Program/Blocks/fb20.awl";

/// FB10, FB20 and OB1 exported into a folder linked to `plant.sclb` and its build; sclbench
/// beside it, or none.
pub(super) fn linked(tag: &str, with_cli: bool) -> (Tmp, SyncDir, ProjectRef, Fake, PathBuf) {
    let (t, sync, project) = setup(tag);
    let mut s7 = Fake::new(&[
        ("FB10", "FUNCTION_BLOCK FB 10\nBEGIN\nEND_FUNCTION_BLOCK\n"),
        ("FB20", "FUNCTION_BLOCK FB 20\nBEGIN\nEND_FUNCTION_BLOCK\n"),
        (
            "OB1",
            "ORGANIZATION_BLOCK OB 1\nBEGIN\nEND_ORGANIZATION_BLOCK\n",
        ),
        (
            "DB1",
            "DATA_BLOCK DB 1\nVERSION : 0.1\n// ALREADY\nSTRUCT\n STAT0 : INT ;\nEND_STRUCT ;\nBEGIN\n STAT0 := 0;\nEND_DATA_BLOCK\n",
        ),
    ]);
    let (sclb, build, tools) = sclb_files(&t);
    // the first export of a new copy: its base is made, nothing kept as an edit
    let r = export(
        &sync,
        &project,
        &mut s7,
        &mut Always(Resolution::Skip),
        None,
    )
    .unwrap();
    assert!(r.ok, "{r:?}");
    let sync = link(&sync, &sclb, &build, &tools, with_cli);
    (t, sync, project, s7, tools)
}

/// A synthetic STEP 7 project with three block folders (one live program and two backups),
/// and the sync folder's settings pointed at it: `S7 Program` is folder `0000000d`.
fn with_three_program_folders(t: &Tmp, sync: &SyncDir) {
    let dir = t.0.join("project");
    crate::s7p_read::write_test_programs(
        &dir,
        &[
            ("S7 Program", 7, 13),
            ("BackUp A", 11, 21),
            ("BackUp B", 15, 25),
        ],
    )
    .unwrap();
    let mut settings = sync.settings();
    settings.project = dir.display().to_string();
    settings.programs.insert(
        "S7_Program".into(),
        crate::desktop::selection::ProgramRef {
            name: "S7 Program".into(),
            parent: "CPU314".into(),
        },
    );
    sync.save_settings(&settings).unwrap();
}

/// `plant.sclb` and its build's record, and the folder for the fake sclbench, under `t`.
pub(super) fn sclb_files(t: &Tmp) -> (PathBuf, PathBuf, PathBuf) {
    let tools = t.0.join("tools");
    std::fs::create_dir_all(&tools).unwrap();
    let sclb = t.0.join("plant.sclb");
    std::fs::write(&sclb, "sqlite").unwrap();
    let build = t.0.join("plant-build");
    std::fs::create_dir_all(build.join(".sclbench")).unwrap();
    std::fs::write(
        build.join(".sclbench/build.toml"),
        format!(
            "# Written by sclbench build\nproject = {:?}\nnames = \"x\"\nproposed = false\n\n[files]\n",
            sclb.display().to_string()
        ),
    )
    .unwrap();
    (sclb, build, tools)
}

/// `sync` linked to `sclb` and its build, sclbench (the fake in `tools`) beside it, or none.
pub(super) fn link(
    sync: &SyncDir,
    sclb: &Path,
    build: &Path,
    tools: &Path,
    with_cli: bool,
) -> SyncDir {
    let mut settings = sync.settings();
    settings.sclb = Some(sclb.display().to_string());
    settings.build = Some(build.display().to_string());
    sync.save_settings(&settings).unwrap();
    let exe = fake_sclbench(tools);
    SyncDir::new(&sync.root, "git").with_sclbench(match with_cli {
        true => Ok(exe),
        false => Err("none".into()),
    })
}

pub(super) fn log(tools: &Path) -> String {
    std::fs::read_to_string(tools.join("cli.log")).unwrap_or_default()
}

pub(super) fn import_now(sync: &SyncDir, project: &ProjectRef, s7: &mut Fake) -> Report {
    import(
        sync,
        project,
        s7,
        &NoGuard,
        &mut Always(Resolution::Skip),
        false,
    )
    .unwrap()
}

#[test]
fn a_refused_edit_is_not_written() {
    let (_t, sync, project, mut s7, tools) = linked("sclb-refused", true);
    edit(
        &sync,
        FB10,
        "FUNCTION_BLOCK FB 10\nVAR_INPUT STALE : BOOL; END_VAR\nBEGIN\nEND_FUNCTION_BLOCK\n",
    );
    let r = import_now(&sync, &project, &mut s7);
    assert_eq!(outcomes(&r), vec![o("FB10", "refused")]);
    assert!(!r.ok);
    let note = &r.items[0].note;
    assert!(
        note.contains("plant.sclb refuses it as FB10's source"),
        "{note}"
    );
    assert!(note.contains("copied OB1 compiled against IN1"), "{note}");
    assert!(s7.writes.is_empty(), "nothing written: {:?}", s7.writes);
    let log = log(&tools);
    assert!(log.contains("--check --json"), "{log}");
    assert!(!log.contains("--note"), "no edit kept: {log}");
    // the disk keeps the user's text, still changed
    assert!(disk(&sync, FB10).contains("STALE"));
}

/// The same layout as the taken DB STEP 7 holds (the last sync's base): the check is
/// given `--over` with that base text, `already_stale` passes, and the item's line
/// says so instead of staying silent.
#[test]
fn a_layout_step7_holds_already_passes_with_over() {
    let (t, sync, project, mut s7, tools) = linked("sclb-over", true);
    const DB1: &str = "view/S7_Program/Blocks/db1.awl";
    edit(
        &sync,
        DB1,
        "DATA_BLOCK DB 1\nVERSION : 0.1\n// STALE\nSTRUCT\n STAT0 : INT ;\nEND_STRUCT ;\nBEGIN\n STAT0 := 0;\nEND_DATA_BLOCK\n",
    );
    let r = import_now(&sync, &project, &mut s7);
    assert!(r.ok, "{r:?}");
    assert_eq!(outcomes(&r), vec![o("DB1", "verified")]);
    let note = &r.items[0].note;
    assert!(
        note.contains(
            "DB1: layout equal to STEP 7's text; already stale there: DB1 (copied OB1 compiled against IN1 (byte 2.0))"
        ),
        "{note}"
    );
    let log = log(&tools);
    let check = log.lines().find(|l| l.contains("--check")).unwrap();
    assert!(check.contains("--over "), "{check}");
    let over = check
        .split_whitespace()
        .skip_while(|w| *w != "--over")
        .nth(1)
        .unwrap();
    assert!(
        over.contains("DB1.current."),
        "CURRENT is a file of its own: {over}"
    );
    assert!(
        std::fs::read_to_string(over).unwrap().contains("ALREADY"),
        "the last sync's base text is CURRENT"
    );
    assert!(
        !s7.writes
            .iter()
            .any(|w| w.contains("FB10") || w.contains("FB20")),
        "only the DB written: {:?}",
        s7.writes
    );
    assert!(
        s7.compiles
            .iter()
            .all(|c| c.to_ascii_lowercase().contains("db1")),
        "only the DB compiles: {:?}",
        s7.compiles
    );
    // the check did not refuse, so the item was recorded as for any verified write
    assert!(
        note.contains("kept as edit #7 of DB1 in plant.sclb"),
        "{note}"
    );
    let _ = t;
}

/// An initial value of the taken DB moves nothing: the same layout as the base
/// passes with `--over` and is reported.
#[test]
fn an_initial_value_of_a_taken_db_passes_with_over() {
    let (_t, sync, project, mut s7, tools) = linked("sclb-over-value", true);
    const DB1: &str = "view/S7_Program/Blocks/db1.awl";
    edit(
        &sync,
        DB1,
        "DATA_BLOCK DB 1\nVERSION : 0.1\n// STALE\nSTRUCT\n STAT0 : INT ;\nEND_STRUCT ;\nBEGIN\n STAT0 := 7;\nEND_DATA_BLOCK\n",
    );
    let r = import_now(&sync, &project, &mut s7);
    assert!(r.ok, "{r:?}");
    assert_eq!(outcomes(&r), vec![o("DB1", "verified")]);
    let note = &r.items[0].note;
    assert!(note.contains("layout equal to STEP 7's text"), "{note}");
    let log = log(&tools);
    let check = log.lines().find(|l| l.contains("--check")).unwrap();
    assert!(check.contains("--over "), "{check}");
    assert!(
        s7.compiles
            .iter()
            .all(|c| c.to_ascii_lowercase().contains("db1")),
        "only the DB compiles: {:?}",
        s7.compiles
    );
    assert!(
        note.contains("kept as edit #7 of DB1 in plant.sclb"),
        "{note}"
    );
}

/// A member moved further on after a take differs from STEP 7's text: refused
/// as without `--over`, with the copy named, and nothing written or kept.
#[test]
fn a_member_moved_further_on_after_a_take_is_refused_with_over() {
    let (_t, sync, project, mut s7, tools) = linked("sclb-over-moved", true);
    const DB1: &str = "view/S7_Program/Blocks/db1.awl";
    edit(
        &sync,
        DB1,
        "DATA_BLOCK DB 1\nVERSION : 0.1\n// MOVED\nSTRUCT\n STAT0 : INT ;\n STAT1 : INT ;\nEND_STRUCT ;\nBEGIN\n STAT0 := 0;\n STAT1 := 0;\nEND_DATA_BLOCK\n",
    );
    let r = import_now(&sync, &project, &mut s7);
    assert!(!r.ok, "{r:?}");
    assert_eq!(outcomes(&r), vec![o("DB1", "refused")]);
    let note = &r.items[0].note;
    assert!(
        note.contains("plant.sclb refuses it as DB1's source"),
        "{note}"
    );
    assert!(note.contains("copied OB1 compiled against IN1"), "{note}");
    assert!(s7.writes.is_empty(), "nothing written: {:?}", s7.writes);
    let log = log(&tools);
    let check = log.lines().find(|l| l.contains("--check")).unwrap();
    assert!(check.contains("--over "), "{check}");
    assert!(!log.contains("--note"), "no edit kept: {log}");
}

/// No base (a block only on disk): no `--over`, the check refuses as today.
#[test]
fn no_base_gives_no_over_and_the_refusal_stays() {
    let (_t, sync, project, mut s7, tools) = linked("sclb-over-nobase", true);
    edit(
        &sync,
        "view/S7_Program/Blocks/db2.awl",
        "DATA_BLOCK DB 2\nVERSION : 0.1\n// STALE\nSTRUCT\n STAT0 : INT ;\nEND_STRUCT ;\nBEGIN\n STAT0 := 0;\nEND_DATA_BLOCK\n",
    );
    let r = import_now(&sync, &project, &mut s7);
    assert!(!r.ok, "{r:?}");
    assert_eq!(outcomes(&r), vec![o("DB2", "refused")]);
    let note = &r.items[0].note;
    assert!(
        note.contains("plant.sclb refuses it as DB2's source"),
        "{note}"
    );
    assert!(s7.writes.is_empty(), "nothing written: {:?}", s7.writes);
    let log = log(&tools);
    let check = log.lines().find(|l| l.contains("--check")).unwrap();
    assert!(!check.contains("--over"), "{check}");
}

#[test]
fn a_build_written_in_order_is_no_edit() {
    // write_build's patch.txt: the build's sources are the .sclb's own text, so neither the
    // check nor the keep runs, even with sclbench beside the tray
    let (_t, sync, project, mut s7, tools) = linked("sclb-build", true);
    edit(
        &sync,
        FB10,
        "FUNCTION_BLOCK FB 10\nBEGIN\n// built\nEND_FUNCTION_BLOCK\n",
    );
    let r = crate::ops::import_in_order(
        &sync,
        &project,
        &mut s7,
        &NoGuard,
        &mut Always(Resolution::Skip),
        false,
        Some(&["S7_Program/FB10".to_string()]),
    )
    .unwrap();
    assert_eq!(outcomes(&r), vec![o("FB10", "verified")]);
    assert!(!r.items[0].note.contains("edit"), "{}", r.items[0].note);
    assert_eq!(log(&tools), "", "sclbench not asked");
}

#[test]
fn an_edit_names_the_program_folder_in_every_sclbench_call() {
    let (t, sync, project, mut s7, tools) = linked("sclb-folder", true);
    with_three_program_folders(&t, &sync);
    edit(
        &sync,
        FB10,
        "FUNCTION_BLOCK FB 10\nBEGIN\n// folder proof\nEND_FUNCTION_BLOCK\n",
    );
    let r = import_now(&sync, &project, &mut s7);
    assert_eq!(outcomes(&r), vec![o("FB10", "verified")]);
    assert!(r.ok, "{r:?}");
    let log = log(&tools);
    let check = log.lines().find(|l| l.contains("--check")).unwrap();
    let keep = log.lines().find(|l| l.contains("--note")).unwrap();
    assert!(check.contains("--folder 0000000d"), "{check}");
    assert!(keep.contains("--folder 0000000d"), "{keep}");
    assert_eq!(check.matches("--folder").count(), 1, "{check}");
    assert_eq!(keep.matches("--folder").count(), 1, "{keep}");
}

#[test]
fn a_queued_edit_replays_with_the_program_folder() {
    let (t, sync, project, mut s7, tools) = linked("sclb-replay-folder", false);
    with_three_program_folders(&t, &sync);
    edit(
        &sync,
        FB10,
        "FUNCTION_BLOCK FB 10\nBEGIN\n// replay folder proof\nEND_FUNCTION_BLOCK\n",
    );
    let r = import_now(&sync, &project, &mut s7);
    assert_eq!(outcomes(&r), vec![o("FB10", "verified")]);
    assert_eq!(sclb::pending(&sync.root), 1);
    assert_eq!(log(&tools), "");
    // a queue line written before folder resolution existed has six fields
    let queued = std::fs::read_to_string(sync.scratch(sclb::PENDING)).unwrap();
    assert_eq!(queued.lines().next().unwrap().split('\t').count(), 6);
    let sync = SyncDir::new(&sync.root, "git").with_sclbench(Ok(tools.join("sclbench")));
    let r = record_pending(&sync, &project);
    assert_eq!(outcomes(&r), vec![o("FB10", "recorded")]);
    let log = log(&tools);
    let keep = log.lines().find(|l| l.contains("--note")).unwrap();
    assert!(keep.contains("--folder 0000000d"), "{keep}");
}

#[test]
fn a_verified_write_is_kept_as_an_edit() {
    let (t, sync, project, mut s7, tools) = linked("sclb-kept", true);
    edit(
        &sync,
        FB10,
        "FUNCTION_BLOCK FB 10\nBEGIN\n// 95 %\nEND_FUNCTION_BLOCK\n",
    );
    let r = import_now(&sync, &project, &mut s7);
    assert_eq!(outcomes(&r), vec![o("FB10", "verified")]);
    assert!(r.ok, "{r:?}");
    assert!(
        r.items[0]
            .note
            .contains("kept as edit #7 of FB10 in plant.sclb"),
        "{}",
        r.items[0].note
    );
    let base = sync.git.resolve(crate::sync::BASE_REF).unwrap();
    let log = log(&tools);
    let build = t.0.join("plant-build");
    let keep = log.lines().find(|l| l.contains("--note")).unwrap();
    assert!(
        keep.starts_with(&format!(
            "edit {} FB10 --from {}",
            t.0.join("plant.sclb").display(),
            sync.scratch("sclb").join("FB10.awl").display()
        )),
        "{keep}"
    );
    assert!(
        keep.contains(&format!("--build {}", build.display())),
        "{keep}"
    );
    assert!(
        keep.ends_with(&format!("--note s7daemon 1: {}", &base[..10])),
        "{keep}"
    );
    // the header counts it, nothing waits
    let state = crate::ops::state::read(&sync.root, "git");
    let l = state.sclbench.unwrap();
    assert_eq!((l.sclb.as_str(), l.edits, l.pending), ("plant.sclb", 1, 0));
    assert!(
        l.line()
            .starts_with("sclbench: plant.sclb · edits 1 · built "),
        "{}",
        l.line()
    );
}

#[test]
fn a_block_the_sclb_copies_is_written_as_before() {
    let (_t, sync, project, mut s7, tools) = linked("sclb-copied", true);
    std::fs::write(tools.join("copied"), "FB20\n").unwrap();
    edit(
        &sync,
        FB20,
        "FUNCTION_BLOCK FB 20\nBEGIN\n// x\nEND_FUNCTION_BLOCK\n",
    );
    let r = import_now(&sync, &project, &mut s7);
    assert_eq!(outcomes(&r), vec![o("FB20", "verified")]);
    assert!(
        r.items[0].note.contains("FB20 is no edit of plant.sclb"),
        "{}",
        r.items[0].note
    );
    assert!(!log(&tools).contains("--note"));
}

#[test]
fn a_change_made_in_step7_is_kept_too() {
    let (_t, sync, project, mut s7, tools) = linked("sclb-step7", true);
    s7.blocks.insert(
        "FB10".into(),
        "FUNCTION_BLOCK FB 10\nBEGIN\n// from the SCL editor\nEND_FUNCTION_BLOCK\n".into(),
    );
    // a block new in STEP 7 is no edit of a block the .sclb knows
    s7.blocks.insert(
        "FC5".into(),
        "FUNCTION FC 5 : VOID\nBEGIN\nEND_FUNCTION\n".into(),
    );
    let r = export(
        &sync,
        &project,
        &mut s7,
        &mut Always(Resolution::Skip),
        None,
    )
    .unwrap();
    assert_eq!(
        outcomes(&r),
        vec![o("FB10", "written"), o("FC5", "written")]
    );
    assert!(
        r.items[0].note.contains("kept as edit #7 of FB10"),
        "{:?}",
        r.items
    );
    let log = log(&tools);
    let base = sync.git.resolve(crate::sync::BASE_REF).unwrap();
    assert_eq!(log.lines().count(), 1, "{log}");
    assert!(
        log.contains(&format!(
            "--note changed in STEP 7 (s7daemon 2: {})",
            &base[..10]
        )),
        "{log}"
    );
}

#[test]
fn without_sclbench_the_edit_waits_and_r_records_it() {
    let (t, sync, project, mut s7, tools) = linked("sclb-queue", false);
    edit(
        &sync,
        FB10,
        "FUNCTION_BLOCK FB 10\nBEGIN\n// one\nEND_FUNCTION_BLOCK\n",
    );
    edit(
        &sync,
        FB20,
        "FUNCTION_BLOCK FB 20\nBEGIN\n// REFUSE\nEND_FUNCTION_BLOCK\n",
    );
    let r = import_now(&sync, &project, &mut s7);
    // written unchecked: the write into STEP 7 goes on
    assert_eq!(
        outcomes(&r),
        vec![o("FB10", "verified"), o("FB20", "verified")]
    );
    assert!(
        r.items[0].note.contains("FB10 queued for plant.sclb"),
        "{}",
        r.items[0].note
    );
    assert!(
        r.problems
            .iter()
            .any(|p| p.contains("sclbench: 2 edit(s) not recorded"))
    );
    assert_eq!(sclb::pending(&sync.root), 2);
    let l = crate::ops::state::read(&sync.root, "git").sclbench.unwrap();
    assert_eq!(l.line(), "sclbench: 2 edits not recorded");

    // R with sclbench found: in order, the refusal reported and taken off the queue
    let sync = SyncDir::new(&sync.root, "git").with_sclbench(Ok(tools.join("sclbench")));
    std::fs::write(tools.join("locked"), "").unwrap();
    let r = record_pending(&sync, &project);
    assert_eq!(outcomes(&r), vec![o("FB10", "queued"), o("FB20", "queued")]);
    assert_eq!(sclb::pending(&sync.root), 2, "a locked .sclb: they wait");
    assert_eq!(
        log(&tools).lines().count(),
        1,
        "asked once: the rest keep their order"
    );
    std::fs::remove_file(tools.join("locked")).unwrap();
    // a later write while edits wait: checked, then queued behind them
    edit(
        &sync,
        FB10,
        "FUNCTION_BLOCK FB 10\nBEGIN\n// three\nEND_FUNCTION_BLOCK\n",
    );
    let r = import_now(&sync, &project, &mut s7);
    assert_eq!(outcomes(&r), vec![o("FB10", "verified")]);
    assert!(
        r.items[0].note.contains("edits before it wait"),
        "{}",
        r.items[0].note
    );
    assert_eq!(sclb::pending(&sync.root), 3);
    let r = record_pending(&sync, &project);
    assert_eq!(
        outcomes(&r),
        vec![
            o("FB10", "recorded"),
            o("FB20", "refused"),
            o("FB10", "recorded")
        ]
    );
    assert!(!r.ok);
    assert!(
        r.items[1].note.contains("taken off the queue"),
        "{}",
        r.items[1].note
    );
    assert_eq!(sclb::pending(&sync.root), 0);
    let kept: Vec<_> = (log(&tools).lines())
        .filter(|l| l.contains("--note"))
        .map(|l| l.split(' ').nth(2).unwrap().to_string())
        .collect();
    // the first: the try while the .sclb was locked
    assert_eq!(
        kept,
        ["FB10", "FB10", "FB20", "FB10"],
        "in the queue's order"
    );
    assert!(log(&tools).contains(&format!("edit {} FB10", t.0.join("plant.sclb").display())));
    // nothing left: R again changes nothing
    let r = record_pending(&sync, &project);
    assert!(r.items.is_empty() && r.ok);
    assert_eq!(r.summary, "no edits waiting");
}

#[test]
fn a_moved_sclb_queues_the_edit() {
    let (t, sync, project, mut s7, tools) = linked("sclb-moved", true);
    std::fs::rename(t.0.join("plant.sclb"), t.0.join("moved.sclb")).unwrap();
    edit(
        &sync,
        FB10,
        "FUNCTION_BLOCK FB 10\nBEGIN\n// two\nEND_FUNCTION_BLOCK\n",
    );
    let r = import_now(&sync, &project, &mut s7);
    assert_eq!(outcomes(&r), vec![o("FB10", "verified")]);
    assert!(
        r.items[0].note.contains("plant.sclb not found"),
        "{}",
        r.items[0].note
    );
    assert_eq!(log(&tools), "", "sclbench not asked about a missing .sclb");
    assert_eq!(sclb::pending(&sync.root), 1);
    let queued = std::fs::read_to_string(sync.scratch(sclb::PENDING)).unwrap();
    assert!(queued.contains("\tS7_Program/FB10\tFB10\t"), "{queued}");
    assert!(queued.contains("\ts7daemon 1: "), "{queued}");
    // the window: More gets R, the header's tail is amber
    let info = crate::ops::project_info(&project_of(&sync), "git", None);
    let page = crate::desktop::quick::page(0, &info, &Default::default());
    assert!(page.sclbench_pending);
    assert!(page.more.iter().any(|r| r.key == 'R' && r.enabled()));
}

/// The project whose sync folder is `sync` (`<project>-s7sync` beside it).
fn project_of(sync: &SyncDir) -> ProjectRef {
    let name = sync.root.file_name().unwrap().to_string_lossy();
    let project = sync.root.with_file_name(name.trim_end_matches("-s7sync"));
    ProjectRef::from_path(&project.display().to_string())
}

#[test]
fn row_1_names_the_blocks_kept_as_edits() {
    let (_t, sync, _project, _s7, _tools) = linked("sclb-hint", true);
    edit(
        &sync,
        FB10,
        "FUNCTION_BLOCK FB 10\nBEGIN\n// x\nEND_FUNCTION_BLOCK\n",
    );
    let info = crate::ops::project_info(&project_of(&sync), "git", None);
    assert_eq!(
        info.sclbench.as_ref().map(|l| l.blocks.clone()),
        Some(vec!["FB10".to_string()])
    );
    let page = crate::desktop::quick::page(0, &info, &Default::default());
    let row1 = page.rows.iter().find(|r| r.key == '1').unwrap();
    assert_eq!(row1.hint, "1 changed on disk · FB10 kept as its edit");
    assert!(!page.sclbench_pending);
    assert!(
        page.sclbench.starts_with("sclbench: plant.sclb"),
        "{}",
        page.sclbench
    );
    assert!(!page.more.iter().any(|r| r.key == 'R'));
}

fn killed_import(sync: &SyncDir, project: &ProjectRef, s7: &mut Fake, point: &'static str) {
    sclb::set_kill_at(Some(point));
    let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        import_now(sync, project, s7)
    }));
    sclb::set_kill_at(None);
    assert!(res.is_err(), "expected a kill at {point}");
}

fn two_edited_blocks(sync: &SyncDir) {
    edit(
        sync,
        FB10,
        "FUNCTION_BLOCK FB 10\nBEGIN\n// first\nEND_FUNCTION_BLOCK\n",
    );
    edit(
        sync,
        FB20,
        "FUNCTION_BLOCK FB 20\nBEGIN\n// second\nEND_FUNCTION_BLOCK\n",
    );
}

#[test]
fn a_kill_after_the_queue_leaves_the_parts_for_r_and_the_base_unmoved() {
    let (t, sync, project, mut s7, tools) = linked("kill-after-queue", true);
    two_edited_blocks(&sync);
    let base_before = sync.git.resolve(crate::sync::BASE_REF);
    killed_import(&sync, &project, &mut s7, "after queue");
    assert_eq!(
        sync.git.resolve(crate::sync::BASE_REF),
        base_before,
        "the base did not move"
    );
    assert_eq!(sclb::pending(&sync.root), 2);
    let r = record_pending(&sync, &project);
    assert_eq!(
        outcomes(&r),
        vec![o("FB10", "recorded"), o("FB20", "recorded")]
    );
    assert_eq!(sclb::pending(&sync.root), 0);
    assert_eq!(log(&tools).matches("--note").count(), 2);
    let _ = t;
}

#[test]
fn a_kill_after_the_base_leaves_the_parts_for_r() {
    let (t, sync, project, mut s7, tools) = linked("kill-after-base", true);
    two_edited_blocks(&sync);
    let base_before = sync.git.resolve(crate::sync::BASE_REF);
    killed_import(&sync, &project, &mut s7, "after base");
    assert_ne!(
        sync.git.resolve(crate::sync::BASE_REF),
        base_before,
        "the base moved"
    );
    assert_eq!(sclb::pending(&sync.root), 2);
    assert_eq!(log(&tools).matches("--note").count(), 0, "not recorded yet");
    let r = record_pending(&sync, &project);
    assert_eq!(
        outcomes(&r),
        vec![o("FB10", "recorded"), o("FB20", "recorded")]
    );
    assert_eq!(sclb::pending(&sync.root), 0);
    let _ = t;
}

#[test]
fn a_kill_between_two_records_leaves_only_the_second_in_the_queue() {
    let (t, sync, project, mut s7, tools) = linked("kill-between-records", true);
    two_edited_blocks(&sync);
    killed_import(&sync, &project, &mut s7, "between records");
    assert_eq!(sclb::pending(&sync.root), 1);
    assert_eq!(log(&tools).matches("--note").count(), 1, "one recorded");
    assert_eq!(
        std::fs::read_to_string(tools.join("n")).unwrap().trim(),
        "7",
        "one edit kept"
    );
    let r = record_pending(&sync, &project);
    assert_eq!(r.items.len(), 1);
    assert_eq!(sclb::pending(&sync.root), 0);
    assert_eq!(log(&tools).matches("--note").count(), 2);
    let _ = t;
}

#[test]
fn a_part_recorded_but_still_queued_keeps_nothing_the_second_time() {
    let (t, sync, project, mut s7, tools) = linked("kill-after-recorded", true);
    edit(
        &sync,
        FB10,
        "FUNCTION_BLOCK FB 10\nBEGIN\n// once\nEND_FUNCTION_BLOCK\n",
    );
    killed_import(&sync, &project, &mut s7, "after recorded");
    assert_eq!(sclb::pending(&sync.root), 1, "still in the queue");
    assert_eq!(
        std::fs::read_to_string(tools.join("n")).unwrap().trim(),
        "7",
        "the first record kept edit #7"
    );
    let r = record_pending(&sync, &project);
    assert_eq!(outcomes(&r), vec![o("FB10", "recorded")]);
    assert!(
        r.items[0].note.contains("nothing kept"),
        "{}",
        r.items[0].note
    );
    assert_eq!(sclb::pending(&sync.root), 0);
    assert_eq!(
        std::fs::read_to_string(tools.join("n")).unwrap().trim(),
        "7",
        "no second edit"
    );
    let _ = t;
}

#[test]
fn an_unwritable_queue_stops_before_the_base_moves() {
    use std::os::unix::fs::PermissionsExt;
    let (_t, sync, project, mut s7, tools) = linked("queue-unwritable", true);
    edit(
        &sync,
        FB10,
        "FUNCTION_BLOCK FB 10\nBEGIN\n// no queue\nEND_FUNCTION_BLOCK\n",
    );
    let base_before = sync.git.resolve(crate::sync::BASE_REF);
    let queue = sync.root.join(".git/s7sync").join(sclb::PENDING);
    std::fs::write(&queue, "").unwrap();
    std::fs::set_permissions(&queue, std::fs::Permissions::from_mode(0o444)).unwrap();
    let err = import(
        &sync,
        &project,
        &mut s7,
        &NoGuard,
        &mut Always(Resolution::Skip),
        false,
    )
    .unwrap_err();
    std::fs::set_permissions(&queue, std::fs::Permissions::from_mode(0o644)).unwrap();
    assert!(
        err.contains("could not queue edits for plant.sclb"),
        "{err}"
    );
    assert!(err.contains("the base was not moved"), "{err}");
    assert_eq!(
        sync.git.resolve(crate::sync::BASE_REF),
        base_before,
        "the base did not move"
    );
    assert!(
        !log(&tools).contains("--note"),
        "no edit asked before queue"
    );
}

/// `batch002` of FC1, FC2 and FB3 (as `partial`'s) in a folder linked to `plant.sclb`; STEP 7
/// holds FC12 too, a copied block of an upload without declaration that FC2's new text names.
pub(super) fn linked_batch(tag: &str) -> (Tmp, SyncDir, ProjectRef, Fake, PathBuf) {
    let (t, sync, project, mut s7) = super::partial::batch_named(tag);
    s7.add_block("FC12", "FUNCTION FC 12 : VOID\nBEGIN\nEND_FUNCTION\n");
    s7.note_generate = true;
    let (sclb, build, tools) = sclb_files(&t);
    let sync = link(&sync, &sclb, &build, &tools, true);
    (t, sync, project, s7, tools)
}

fn needs_fc12() -> String {
    use super::partial::BASE;
    BASE.replace(
        "FUNCTION FC2 : VOID\nBEGIN\n",
        "FUNCTION FC2 : VOID\nBEGIN\n// NEEDS FC12\n",
    )
}

/// The position of the first of `seen` that starts with `what`.
fn at(seen: &[String], what: &str) -> usize {
    seen.iter()
        .position(|l| l.starts_with(what))
        .unwrap_or_else(|| panic!("{what} not in {seen:?}"))
}

/// A changed block naming a block the upload holds without declaration: FC12 is generated first
/// (compiled from STEP 7's source), the changed block compiles, the original of FC12 and of the
/// instance DB that goes with it goes back, in that order, and the item's line says so.
#[test]
fn a_block_without_declaration_is_generated_first_and_put_back() {
    let (t, sync, project, mut s7, tools) = linked_batch("first-ok");
    std::fs::write(tools.join("with_them"), r#"["DB121"]"#).unwrap();
    edit(&sync, super::partial::SRC, &needs_fc12());
    let r = import_now(&sync, &project, &mut s7);
    assert!(r.ok, "{r:?}");
    assert_eq!(outcomes(&r), vec![o("Sources/batch002", "verified")]);
    assert!(
        r.items[0].note.contains(
            "batch002: FC2 compiled (1 of 3 blocks changed); FC12 generated first and put back"
        ),
        "{}",
        r.items[0].note
    );
    let seen = s7.seen.lock().unwrap().clone();
    let (made, compiled) = (
        at(&seen, "block FC12"),
        at(&seen, "compile s7sync_batch002"),
    );
    let (back, db) = (
        at(&seen, "copy FC12 from plant-"),
        at(&seen, "copy DB121 from plant-"),
    );
    assert!(made < compiled && compiled < back && back < db, "{seen:?}");
    assert_eq!(s7.blocks["FC12"], "copied FC12\n");
    // the original is the one laid out of the .sclb, once
    assert!(log(&tools).contains("project restore"), "{}", log(&tools));
    assert!(sync.scratch("originals").is_dir());
    // the whole text, the temporary source gone
    assert_eq!(s7.sources["batch002"].text, needs_fc12());
    assert_eq!(s7.sources.len(), 1);
    drop(t);
}

/// The same with the whole source written (no Rust helper): FC12 first, the original back.
#[test]
fn the_whole_source_write_generates_first_too() {
    let (_t, sync, project, mut s7, _tools) = linked_batch("first-whole");
    s7.add_refused = true;
    edit(&sync, super::partial::SRC, &needs_fc12());
    let r = import_now(&sync, &project, &mut s7);
    assert!(r.ok, "{r:?}");
    assert_eq!(s7.source_writes, ["batch002"]);
    let seen = s7.seen.lock().unwrap().clone();
    assert!(
        at(&seen, "block FC12") < at(&seen, "copy FC12 from plant-"),
        "{seen:?}"
    );
    assert!(
        r.items[0]
            .note
            .contains("FC12 generated first and put back"),
        "{}",
        r.items[0].note
    );
    assert_eq!(s7.blocks["FC12"], "copied FC12\n");
}

/// A compile that fails (and the rollback after it) still has the original of FC12 put back.
#[test]
fn a_failed_compile_puts_the_generated_block_back_too() {
    let (_t, sync, project, mut s7, _tools) = linked_batch("first-failed");
    edit(
        &sync,
        super::partial::SRC,
        &needs_fc12().replacen("// NEEDS FC12\n", "// NEEDS FC12\nNOT_COMPILED\n", 1),
    );
    let r = import_now(&sync, &project, &mut s7);
    assert_eq!(outcomes(&r), vec![o("Sources/batch002", "not-written")]);
    assert_eq!(s7.sources["batch002"].text, super::partial::BASE);
    assert_eq!(s7.blocks["FC12"], "copied FC12\n");
    assert!(
        r.items[0]
            .note
            .contains("FC12 generated first and put back"),
        "{}",
        r.items[0].note
    );
}

/// FC12 know-how protected (an IEC function of the library): STEP 7's source of it has no code
/// and the build keeps its declarations (`<folder>/decl/FC12.txt`), which take the place of the
/// generated declarations, as the import of the build does (holdout D: FC8, DT_TOD).
#[test]
fn a_know_how_protected_block_takes_the_builds_declarations() {
    let (t, sync, project, mut s7, _tools) = linked_batch("first-khp");
    s7.add_block(
        "FC12",
        "FUNCTION FC 12 : VOID\nKNOW_HOW_PROTECT\nVERSION : 0.1\nBEGIN\nEND_FUNCTION\n",
    );
    let decl = t.0.join("plant-build/00000001/decl");
    std::fs::create_dir_all(&decl).unwrap();
    std::fs::write(decl.join("FC12.txt"), "VAR_INPUT\n  IN : INT;\nEND_VAR\n").unwrap();
    edit(&sync, super::partial::SRC, &needs_fc12());
    let r = import_now(&sync, &project, &mut s7);
    assert!(r.ok, "{r:?}");
    let note = &r.items[0].note;
    assert!(note.contains("FC12 generated first and put back"), "{note}");
    let written =
        std::fs::read_to_string(sync.scratch("generate-first").join("src/FC12.awl")).unwrap();
    assert!(
        written.contains("IN : INT;") && !written.contains("KNOW_HOW_PROTECT"),
        "{written}"
    );
}

/// No original to put FC12 back from: refused before anything is written.
#[test]
fn without_an_original_the_item_is_refused_before_a_write() {
    let (_t, sync, project, mut s7, tools) = linked_batch("first-none");
    std::fs::write(tools.join("norestore"), "").unwrap();
    let new = needs_fc12();
    edit(&sync, super::partial::SRC, &new);
    let r = import_now(&sync, &project, &mut s7);
    assert_eq!(outcomes(&r), vec![o("Sources/batch002", "refused")]);
    let note = &r.items[0].note;
    assert!(
        note.starts_with(
            "FC2 needs FC12 declared, generated first and put back from the original; no original here: "
        ),
        "{note}"
    );
    assert!(note.contains("restore refused"), "{note}");
    assert!(s7.writes.is_empty() && s7.compiles.is_empty() && s7.source_writes.is_empty());
    assert_eq!(s7.sources["batch002"].text, super::partial::BASE);
    assert_eq!(disk(&sync, super::partial::SRC).replace("\r\n", "\n"), new);
}

/// A put back that fails makes the item an error that says so.
#[test]
fn a_put_back_that_fails_is_said() {
    let (_t, sync, project, mut s7, _tools) = linked_batch("first-break");
    s7.break_copy.push("FC12".into());
    edit(&sync, super::partial::SRC, &needs_fc12());
    let r = import_now(&sync, &project, &mut s7);
    assert!(!r.ok);
    assert_eq!(outcomes(&r), vec![o("Sources/batch002", "error")]);
    assert!(
        r.items[0]
            .note
            .contains("FC12: PUT BACK FAILED FC12: the project is locked"),
        "{}",
        r.items[0].note
    );
}

/// A changed block that names nothing without declaration: no original laid out, nothing
/// generated, the write as before.
#[test]
fn a_block_naming_nothing_missing_writes_as_before() {
    let (_t, sync, project, mut s7, tools) = linked_batch("first-empty");
    let new = super::partial::BASE.replace(
        "FUNCTION FC2 : VOID\nBEGIN\n",
        "FUNCTION FC2 : VOID\nBEGIN\n// SFB0 SFB3 SFB4\n",
    );
    edit(&sync, super::partial::SRC, &new);
    let r = import_now(&sync, &project, &mut s7);
    assert!(r.ok, "{r:?}");
    assert!(
        !r.items[0].note.contains("generated first"),
        "{}",
        r.items[0].note
    );
    let seen = s7.seen.lock().unwrap().clone();
    assert!(
        !seen
            .iter()
            .any(|l| l.starts_with("copy ") || l.contains("FC12")),
        "{seen:?}"
    );
    assert!(!log(&tools).contains("project restore"));
    assert!(!sync.scratch("originals").exists());
}

#[test]
fn undeclared_system_blocks_are_swapped_from_library_and_put_back() {
    let (_t, sync, project, mut s7, _tools) = linked_batch("sfb-swap");
    s7.undeclared_sfb = vec!["SFB0".into(), "SFB3".into(), "SFB4".into()];
    let new = super::partial::BASE.replace(
        "FUNCTION FC2 : VOID\nBEGIN\n",
        "FUNCTION FC2 : VOID\nBEGIN\n// SFB0 SFB3 SFB4\n",
    );
    edit(&sync, super::partial::SRC, &new);
    let r = import_now(&sync, &project, &mut s7);
    assert!(r.ok, "{r:?}");
    assert!(
        r.items[0].note.contains(
            "SFB0, SFB3, SFB4 taken from the Standard Library for the compile and put back"
        ),
        "{}",
        r.items[0].note
    );
    let seen = s7.seen.lock().unwrap().clone();
    let ws = seen
        .iter()
        .position(|l| l.starts_with("compile ") || l.starts_with("source "))
        .unwrap_or_else(|| panic!("no compile in seen: {seen:?}"));
    let lib_before: Vec<&str> = seen[..ws]
        .iter()
        .filter(|l| l.contains("from the Standard Library"))
        .map(String::as_str)
        .collect();
    assert_eq!(
        lib_before,
        [
            "copy SFB0 from the Standard Library",
            "copy SFB3 from the Standard Library",
            "copy SFB4 from the Standard Library",
        ]
    );
    let back_after: Vec<&str> = seen[ws + 1..]
        .iter()
        .filter(|l| l.starts_with("copy ") && !l.contains("from the Standard Library"))
        .map(String::as_str)
        .collect();
    assert_eq!(back_after.len(), 3, "{seen:?}");
    assert_eq!(s7.copy_batches.len(), 2, "{:?}", s7.copy_batches);
    let want = ["SFB0", "SFB3", "SFB4"].map(String::from).to_vec();
    assert_eq!(s7.copy_batches[0], (None, want.clone()));
    assert!(s7.copy_batches[1].0.is_some());
    assert_eq!(s7.copy_batches[1].1, want);
}

/// One failed library copy rolls the others back in one call and names the failed block.
#[test]
fn a_failed_library_copy_returns_the_others_and_names_the_block() {
    let (_t, sync, project, mut s7, _tools) = linked_batch("sfb-swap-partial");
    s7.undeclared_sfb = vec!["SFB0".into(), "SFB3".into(), "SFB4".into()];
    s7.break_copy.push("SFB3".into());
    let new = super::partial::BASE.replace(
        "FUNCTION FC2 : VOID\nBEGIN\n",
        "FUNCTION FC2 : VOID\nBEGIN\n// SFB0 SFB3 SFB4\n",
    );
    edit(&sync, super::partial::SRC, &new);
    let r = import_now(&sync, &project, &mut s7);
    assert_eq!(outcomes(&r), vec![o("Sources/batch002", "refused")]);
    assert!(
        r.items[0]
            .note
            .contains("SFB3 COPY FAILED SFB3: the project is locked"),
        "{}",
        r.items[0].note
    );
    assert_eq!(s7.copy_batches.len(), 2, "{:?}", s7.copy_batches);
    assert_eq!(
        s7.copy_batches[0],
        (None, ["SFB0", "SFB3", "SFB4"].map(String::from).to_vec())
    );
    assert!(s7.copy_batches[1].0.is_some(), "{:?}", s7.copy_batches);
    assert_eq!(
        s7.copy_batches[1].1,
        ["SFB0", "SFB4"].map(String::from).to_vec()
    );
    assert!(s7.compiles.is_empty(), "{:?}", s7.compiles);
}

/// One failed put-back does not stop the others; the item reports the block and fails.
#[test]
fn a_partial_put_back_returns_the_rest_and_reports_the_block() {
    let (_t, sync, project, mut s7, _tools) = linked_batch("sfb-swap-back-partial");
    s7.undeclared_sfb = vec!["SFB0".into(), "SFB3".into(), "SFB4".into()];
    s7.break_back.push("SFB3".into());
    let new = super::partial::BASE.replace(
        "FUNCTION FC2 : VOID\nBEGIN\n",
        "FUNCTION FC2 : VOID\nBEGIN\n// SFB0 SFB3 SFB4\n",
    );
    edit(&sync, super::partial::SRC, &new);
    let r = import_now(&sync, &project, &mut s7);
    assert!(!r.ok, "{r:?}");
    assert_eq!(outcomes(&r), vec![o("Sources/batch002", "error")]);
    let note = &r.items[0].note;
    assert!(
        note.contains(
            "SFB0, SFB3, SFB4 taken from the Standard Library for the compile and put back"
        ),
        "{note}"
    );
    assert!(
        note.contains("SFB3: PUT BACK FAILED SFB3: the project is locked"),
        "{note}"
    );
    assert!(!note.contains("SFB0: PUT BACK FAILED"), "{note}");
    assert!(!note.contains("SFB4: PUT BACK FAILED"), "{note}");
    assert_eq!(s7.copy_batches.len(), 2, "{:?}", s7.copy_batches);
    assert_eq!(
        s7.copy_batches[1].1,
        ["SFB0", "SFB3", "SFB4"].map(String::from).to_vec()
    );
}

#[test]
fn undeclared_system_blocks_are_put_back_when_compile_fails() {
    let (_t, sync, project, mut s7, _tools) = linked_batch("sfb-swap-fail");
    s7.undeclared_sfb = vec!["SFB0".into(), "SFB3".into(), "SFB4".into()];
    s7.compile_lies = true;
    s7.compile_output = Some("E: L 00004 C 00009: Non-existent function block.\n".into());
    let new = super::partial::BASE.replace(
        "FUNCTION FC2 : VOID\nBEGIN\n",
        "FUNCTION FC2 : VOID\nBEGIN\n// SFB0 SFB3 SFB4\n",
    );
    edit(&sync, super::partial::SRC, &new);
    let r = import_now(&sync, &project, &mut s7);
    assert!(!r.ok, "{r:?}");
    assert!(
        r.items[0].note.contains(
            "SFB0, SFB3, SFB4 taken from the Standard Library for the compile and put back"
        ),
        "{}",
        r.items[0].note
    );
    let seen = s7.seen.lock().unwrap().clone();
    let back_after: Vec<&str> = seen
        .iter()
        .filter(|l| l.starts_with("copy ") && !l.contains("from the Standard Library"))
        .map(String::as_str)
        .collect();
    assert_eq!(back_after.len(), 3, "{seen:?}");
}

#[test]
fn without_undeclared_system_blocks_nothing_is_copied_from_library() {
    let (_t, sync, project, mut s7, tools) = linked_batch("sfb-none");
    let new = super::partial::BASE.replace(
        "FUNCTION FC2 : VOID\nBEGIN\n",
        "FUNCTION FC2 : VOID\nBEGIN\n// clean\n",
    );
    edit(&sync, super::partial::SRC, &new);
    let r = import_now(&sync, &project, &mut s7);
    assert!(r.ok, "{r:?}");
    assert!(
        !r.items[0].note.contains("Standard Library"),
        "{}",
        r.items[0].note
    );
    let seen = s7.seen.lock().unwrap().clone();
    assert!(!seen.iter().any(|l| l.starts_with("copy ")), "{seen:?}");
    assert!(!log(&tools).contains("project restore"));
}

#[test]
fn order_mode_swaps_undeclared_sfb_without_recording_edits() {
    let (_t, sync, project, mut s7, tools) = linked_batch("sfb-swap-order");
    s7.undeclared_sfb = vec!["SFB0".into(), "SFB4".into()];
    let new = super::partial::BASE.replace(
        "FUNCTION FC2 : VOID\nBEGIN\n",
        "FUNCTION FC2 : VOID\nBEGIN\n// SFB0 SFB4\n",
    );
    edit(&sync, super::partial::SRC, &new);
    let r = crate::ops::import_in_order(
        &sync,
        &project,
        &mut s7,
        &NoGuard,
        &mut Always(Resolution::Skip),
        false,
        Some(&["S7_Program/Sources/batch002".to_string()]),
    )
    .unwrap();
    assert!(r.ok, "{r:?}");
    assert_eq!(r.items[0].outcome, "verified", "{r:?}");
    assert!(
        r.items[0]
            .note
            .contains("SFB0, SFB4 taken from the Standard Library for the compile and put back"),
        "{}",
        r.items[0].note
    );
    assert!(!r.items[0].note.contains("edit"), "{}", r.items[0].note);
    let seen = s7.seen.lock().unwrap().clone();
    let ws = seen
        .iter()
        .position(|l| l.starts_with("compile ") || l.starts_with("source "))
        .unwrap_or_else(|| panic!("no compile in seen: {seen:?}"));
    let lib_before: Vec<&str> = seen[..ws]
        .iter()
        .filter(|l| l.contains("from the Standard Library"))
        .map(String::as_str)
        .collect();
    assert_eq!(
        lib_before,
        [
            "copy SFB0 from the Standard Library",
            "copy SFB4 from the Standard Library",
        ]
    );
    let back_after: Vec<&str> = seen[ws + 1..]
        .iter()
        .filter(|l| l.starts_with("copy ") && !l.contains("from the Standard Library"))
        .map(String::as_str)
        .collect();
    assert_eq!(back_after.len(), 2, "{seen:?}");
    let tool_log = log(&tools);
    assert!(tool_log.contains("project restore"), "{tool_log}");
    assert!(!tool_log.contains("edit "), "{tool_log}");
}

#[test]
fn source_calling_fb_with_multi_instance_sfb_swaps_undeclared() {
    let (_t, sync, project, mut s7, _tools) = linked_batch("sfb-transitive");
    s7.undeclared_sfb = vec!["SFB0".into(), "SFB3".into(), "SFB4".into()];
    // Source names only FB108.DB300; FB108 holds SFB0/SFB3/SFB4 as multi-instances.
    let new = super::partial::BASE.replace(
        "FUNCTION FC2 : VOID\nBEGIN\n",
        "FUNCTION FC2 : VOID\nBEGIN\n  FB108.DB300(IN0 := FALSE);\n",
    );
    edit(&sync, super::partial::SRC, &new);
    let r = import_now(&sync, &project, &mut s7);
    assert!(r.ok, "{r:?}");
    assert!(
        r.items[0].note.contains(
            "SFB0, SFB3, SFB4 taken from the Standard Library for the compile and put back"
        ),
        "{}",
        r.items[0].note
    );
    let seen = s7.seen.lock().unwrap().clone();
    let ws = seen
        .iter()
        .position(|l| l.starts_with("compile ") || l.starts_with("source "))
        .unwrap_or_else(|| panic!("no compile in seen: {seen:?}"));
    let lib_before: Vec<&str> = seen[..ws]
        .iter()
        .filter(|l| l.contains("from the Standard Library"))
        .map(String::as_str)
        .collect();
    assert_eq!(
        lib_before,
        [
            "copy SFB0 from the Standard Library",
            "copy SFB3 from the Standard Library",
            "copy SFB4 from the Standard Library",
        ]
    );
}

#[test]
fn symbolic_sfb_name_triggers_swap() {
    let (_t, sync, project, mut s7, _tools) = linked_batch("sfb-sym");
    s7.undeclared_sfb = vec!["SFB4".into()];
    let sdf = sync.root.join("view/S7_Program/Symbols/Symbols.sdf");
    std::fs::create_dir_all(sdf.parent().unwrap()).unwrap();
    std::fs::write(&sdf, "\"TON\",\"SFB 4\",\"SFB 4\",\"\"\r\n").unwrap();
    sync.git.commit_all("seed symbols").unwrap();
    let new = super::partial::BASE.replace(
        "FUNCTION FC2 : VOID\nBEGIN\n",
        "FUNCTION FC2 : VOID\nBEGIN\n// TON\n",
    );
    edit(&sync, super::partial::SRC, &new);
    let _r = import_now(&sync, &project, &mut s7);
    let seen = s7.seen.lock().unwrap().clone();
    assert!(
        seen.iter()
            .any(|l| l.contains("SFB4") && l.contains("from the Standard Library")),
        "{seen:?}"
    );
}

#[test]
fn two_sources_swap_once() {
    let (_t, sync, project, mut s7, _tools) = linked_batch("sfb-two");
    s7.undeclared_sfb = vec!["SFB4".into()];
    let new1 = super::partial::BASE.replace(
        "FUNCTION FC2 : VOID\nBEGIN\n",
        "FUNCTION FC2 : VOID\nBEGIN\n// SFB4\n",
    );
    edit(&sync, super::partial::SRC, &new1);
    let src2 = sync.root.join("view/S7_Program/Sources/fc9_Other.scl");
    std::fs::write(&src2, "FUNCTION FC9 : VOID\nBEGIN\n// SFB4\nEND_FUNCTION\n").unwrap();
    let _r = import_now(&sync, &project, &mut s7);
    let seen = s7.seen.lock().unwrap().clone();
    let lib_copies = seen
        .iter()
        .filter(|l| l.contains("SFB4") && l.contains("from the Standard Library"))
        .count();
    assert_eq!(lib_copies, 1, "expected 1 swap for 2 sources: {seen:?}");
}

#[test]
fn second_source_compile_error_still_puts_back() {
    let (_t, sync, project, mut s7, _tools) = linked_batch("sfb-two-err");
    s7.undeclared_sfb = vec!["SFB4".into()];
    s7.compile_lies = true;
    s7.compile_output = Some("E: L 00001 C 00001: Syntax error.\n".into());
    let new1 = super::partial::BASE.replace(
        "FUNCTION FC2 : VOID\nBEGIN\n",
        "FUNCTION FC2 : VOID\nBEGIN\n// SFB4\n",
    );
    edit(&sync, super::partial::SRC, &new1);
    let src2 = sync.root.join("view/S7_Program/Sources/fc9_Other.scl");
    std::fs::write(&src2, "FUNCTION FC9 : VOID\nBEGIN\n// SFB4\nEND_FUNCTION\n").unwrap();
    let r = import_now(&sync, &project, &mut s7);
    assert!(!r.ok, "{r:?}");
    let seen = s7.seen.lock().unwrap().clone();
    assert!(
        seen.iter()
            .any(|l| l.starts_with("copy SFB4 from ") && !l.contains("Standard Library")),
        "expected put_back on compile error: {seen:?}"
    );
}

#[test]
fn symbolic_sfb_with_spaces_triggers_swap() {
    let (_t, sync, project, mut s7, _tools) = linked_batch("sfb-sym-space");
    s7.undeclared_sfb = vec!["SFB4".into()];
    let sdf = sync.root.join("view/S7_Program/Symbols/Symbols.sdf");
    std::fs::create_dir_all(sdf.parent().unwrap()).unwrap();
    std::fs::write(&sdf, "\"My Timer\",\"SFB 4\",\"SFB 4\",\"\"\r\n").unwrap();
    sync.git.commit_all("seed symbols").unwrap();
    let new = super::partial::BASE.replace(
        "FUNCTION FC2 : VOID\nBEGIN\n",
        "FUNCTION FC2 : VOID\nBEGIN\n// \"My Timer\"\n",
    );
    edit(&sync, super::partial::SRC, &new);
    let _r = import_now(&sync, &project, &mut s7);
    let seen = s7.seen.lock().unwrap().clone();
    assert!(
        seen.iter()
            .any(|l| l.contains("SFB4") && l.contains("from the Standard Library")),
        "{seen:?}"
    );
}

#[test]
fn two_programs_each_swap_their_own_sfb() {
    let (_t, sync, project, mut s7, _tools) = linked_batch("sfb-two-progs");
    s7.undeclared_sfb = vec!["SFB4".into()];
    let new1 = super::partial::BASE.replace(
        "FUNCTION FC2 : VOID\nBEGIN\n",
        "FUNCTION FC2 : VOID\nBEGIN\n// SFB4\n",
    );
    edit(&sync, super::partial::SRC, &new1);
    let src2 = sync.root.join("view/Other_Prog/Sources/fc9_Other.scl");
    std::fs::create_dir_all(src2.parent().unwrap()).unwrap();
    std::fs::write(&src2, "FUNCTION FC9 : VOID\nBEGIN\n// SFB4\nEND_FUNCTION\n").unwrap();
    let mut s = sync.settings();
    s.programs.insert(
        "Other_Prog".into(),
        crate::desktop::selection::ProgramRef {
            name: "Other_Prog".into(),
            parent: "CPU 315".into(),
        },
    );
    sync.save_settings(&s).unwrap();
    let _r = import_now(&sync, &project, &mut s7);
    let seen = s7.seen.lock().unwrap().clone();
    let lib_copies = seen
        .iter()
        .filter(|l| l.contains("SFB4") && l.contains("from the Standard Library"))
        .count();
    assert_eq!(lib_copies, 2, "expected 1 swap per program: {seen:?}");
}

#[test]
fn panic_during_second_source_compile_still_puts_back() {
    let (_t, sync, project, mut s7, _tools) = linked_batch("sfb-panic");
    s7.undeclared_sfb = vec!["SFB4".into()];
    s7.panic_on_source = Some("fc9_Other".into());
    let new1 = super::partial::BASE.replace(
        "FUNCTION FC2 : VOID\nBEGIN\n",
        "FUNCTION FC2 : VOID\nBEGIN\n// SFB4\n",
    );
    edit(&sync, super::partial::SRC, &new1);
    let src2 = sync.root.join("view/S7_Program/Sources/fc9_Other.scl");
    std::fs::write(&src2, "FUNCTION FC9 : VOID\nBEGIN\n// SFB4\nEND_FUNCTION\n").unwrap();
    let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        import_now(&sync, &project, &mut s7)
    }));
    assert!(res.is_err(), "expected panic from second source");
    let seen = s7.seen.lock().unwrap().clone();
    assert!(
        seen.iter()
            .any(|l| l.starts_with("copy SFB4 from ") && !l.contains("Standard Library")),
        "expected put_back on panic: {seen:?}"
    );
}

/// A kept block refuses the edit check as `kept` (not `block`, which the daemon
/// would take as nothing to keep and write anyway), naming withdraw.
#[test]
fn a_kept_block_is_refused_by_the_check_and_not_written() {
    let (_t, sync, project, mut s7, tools) = linked("sclb-kept-check", true);
    edit(
        &sync,
        FB10,
        "FUNCTION_BLOCK FB 10\nBEGIN\n// KEPT\nEND_FUNCTION_BLOCK\n",
    );
    let r = import_now(&sync, &project, &mut s7);
    assert_eq!(outcomes(&r), vec![o("FB10", "refused")]);
    assert!(!r.ok);
    let note = &r.items[0].note;
    assert!(note.contains("refuses it as FB10's source"), "{note}");
    assert!(
        note.contains("keep-original") && note.contains("--withdraw"),
        "{note}"
    );
    assert!(s7.writes.is_empty(), "nothing written: {:?}", s7.writes);
    let log = log(&tools);
    assert!(log.contains("--check --json"), "{log}");
    assert!(!log.contains("--note"), "no edit kept: {log}");
}

/// The queued `edit --from` path refuses a kept block and names withdraw too.
#[test]
fn a_kept_block_is_refused_by_the_edit_from_path() {
    let (_t, sync, project, mut s7, tools) = linked("sclb-kept-from", false);
    edit(
        &sync,
        FB10,
        "FUNCTION_BLOCK FB 10\nBEGIN\n// KEPT\nEND_FUNCTION_BLOCK\n",
    );
    let r = import_now(&sync, &project, &mut s7);
    assert_eq!(outcomes(&r), vec![o("FB10", "verified")]);
    assert_eq!(sclb::pending(&sync.root), 1);
    let sync = SyncDir::new(&sync.root, "git").with_sclbench(Ok(tools.join("sclbench")));
    let r = record_pending(&sync, &project);
    assert_eq!(outcomes(&r), vec![o("FB10", "refused")]);
    assert!(!r.ok);
    let note = &r.items[0].note;
    assert!(
        note.contains("keep-original") && note.contains("--withdraw"),
        "{note}"
    );
    assert_eq!(sclb::pending(&sync.root), 0);
}

#[test]
fn the_linked_store_says_which_blocks_it_keeps_or_why_it_cannot_be_asked() {
    let (_t, sync, _project, _s7, tools) = linked("keeps-query", true);
    let empty = sclb::linked_keeps(&sync).unwrap();
    assert!(empty.blocks.is_empty());
    assert!(empty.why_not.is_none());
    std::fs::write(
        tools.join("kept.json"),
        r#"{"blocks":[{"folder":"0000000d","block":"FC1"}],"count":1}"#,
    )
    .unwrap();
    let keeps = sclb::linked_keeps(&sync).unwrap();
    assert_eq!(
        keeps.refusal(Some("0000000d"), "fc1").as_deref(),
        Some(
            "FC1 is kept as the original in plant.sclb: use the restored source again (withdraw) first"
        )
    );
    assert!(keeps.refusal(Some("00000001"), "FC1").is_none());
    assert!(keeps.unknown_warning("FC1").is_none());
    std::fs::write(tools.join("keep-fail"), "1").unwrap();
    let unknown = sclb::linked_keeps(&sync).unwrap();
    assert!(unknown.refusal(None, "FC1").is_none());
    let warning = unknown.unknown_warning("FC1").unwrap();
    assert!(warning.contains("could not ask plant.sclb"), "{warning}");
    assert!(warning.contains("not checked"), "{warning}");
}
