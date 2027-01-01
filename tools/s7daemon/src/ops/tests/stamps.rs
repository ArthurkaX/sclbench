//! `project stamps` at the end of a run of 1 Disk -> STEP 7, against the fake sclbench: the
//! summary's tail when the run wrote, nothing asked when it wrote nothing, and no line when
//! sclbench is not there or cannot answer.

#![cfg(unix)]

use super::sclb::fake_sclbench;
use super::*;

/// Two blocks, the base made by one export, sclbench (the fake) under `t/tools`, or none.
fn linked(tag: &str, with_sclbench: bool) -> (Tmp, SyncDir, ProjectRef, Fake, PathBuf) {
    let (t, sync, project) = setup(tag);
    let mut s7 = Fake::new(&[
        ("FC1", "FUNCTION FC 1\nEND_FUNCTION\n"),
        ("FC2", "FUNCTION FC 2\nEND_FUNCTION\n"),
    ]);
    s7.symbols.insert("FC1".into(), "Motor".into());
    export(
        &sync,
        &project,
        &mut s7,
        &mut Always(Resolution::Skip),
        None,
    )
    .unwrap();
    let tools = t.0.join("tools");
    std::fs::create_dir_all(&tools).unwrap();
    let sync = match with_sclbench {
        true => SyncDir::new(&sync.root, "git").with_sclbench(Ok(fake_sclbench(&tools))),
        false => sync,
    };
    (t, sync, project, s7, tools)
}

/// FC1 changed on disk, so the run writes it (and STEP 7 gives the text back).
fn change_and_import(sync: &SyncDir, project: &ProjectRef, s7: &mut Fake) -> Report {
    edit(sync, FC1, "FUNCTION FC 1\n  NOP 1;\nEND_FUNCTION\n");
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

fn stamps_log(tools: &Path) -> Option<String> {
    std::fs::read_to_string(tools.join("stamps.log")).ok()
}

fn wrote_stamps(tools: &Path, json: &str) {
    std::fs::write(tools.join("stamps.json"), json).unwrap();
    let _ = std::fs::remove_file(tools.join("stamps.exit"));
}

#[test]
fn nothing_asked_when_the_run_wrote_nothing() {
    let (_t, sync, project, mut s7, tools) = linked("stamps-idle", true);
    let r = import(
        &sync,
        &project,
        &mut s7,
        &NoGuard,
        &mut Always(Resolution::Skip),
        false,
    )
    .unwrap();
    assert!(r.items.is_empty());
    assert!(!r.summary.contains("time stamps"));
    assert!(
        stamps_log(&tools).is_none(),
        "nothing written: no stamps run"
    );
}

#[test]
fn no_conflict_said_short_after_a_writing_run() {
    let (_t, sync, project, mut s7, tools) = linked("stamps-clean", true);
    wrote_stamps(&tools, r#"{"conflicts":[],"checked":12,"open":[]}"#);
    let r = change_and_import(&sync, &project, &mut s7);
    assert_eq!(outcomes(&r), vec![o("FC1", "verified")]);
    assert!(r.ok);
    assert_eq!(r.summary, "verified 1; time stamps: no conflict");
    let log = stamps_log(&tools).unwrap();
    assert_eq!(log.lines().count(), 1);
    // the project is known by its folder, and it has one: no `--folder` of an id asked
    assert_eq!(log.trim(), r#"project stamps C:\S7\plant --json"#);
}

#[test]
fn conflicts_listed_as_the_blocks_to_open() {
    let (_t, sync, project, mut s7, tools) = linked("stamps-conflict", true);
    wrote_stamps(
        &tools,
        r#"{"conflicts":[{"user":"FC240"},{"user":"FB12"},{"user":"DB233"}],"open":["FC240","FB12","DB233"]}"#,
    );
    let r = change_and_import(&sync, &project, &mut s7);
    assert!(r.ok, "the stamps are a warning, not a failure: {r:?}");
    assert_eq!(
        r.summary,
        "verified 1; time stamps: 3 conflicts, open and save: FC240, FB12, DB233"
    );
}

#[test]
fn no_line_when_the_answer_cannot_be_read() {
    let (_t, sync, project, mut s7, tools) = linked("stamps-bad", true);
    // an answer of another shape: the fake's `project restore` answer, no conflicts list
    wrote_stamps(&tools, r#"{"files":3}"#);
    let r = change_and_import(&sync, &project, &mut s7);
    assert_eq!(r.summary, "verified 1");
    assert!(
        stamps_log(&tools).is_some(),
        "the run asked, the answer just is not usable"
    );
}

#[test]
fn no_line_when_the_command_ends_with_another_exit_code() {
    let (_t, sync, project, mut s7, tools) = linked("stamps-code", true);
    wrote_stamps(&tools, r#"{"conflicts":[{"user":"FC1"}],"open":["FC1"]}"#);
    std::fs::write(tools.join("stamps.exit"), "3").unwrap();
    let r = change_and_import(&sync, &project, &mut s7);
    assert_eq!(r.summary, "verified 1");
}

#[test]
fn no_line_when_sclbench_is_not_there() {
    let (_t, sync, project, mut s7, _tools) = linked("stamps-none", false);
    let r = change_and_import(&sync, &project, &mut s7);
    assert_eq!(outcomes(&r), vec![o("FC1", "verified")]);
    assert!(!r.summary.contains("time stamps"));
}
