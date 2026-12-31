use super::*;
use s7daemon::desktop::branches::Branches;
use s7daemon::desktop::menu::{Action, Busy, ProjectInfo, RunResult};
use s7daemon::desktop::quick;
use s7daemon::desktop::title::ProjectRef;

fn info(name: &str, changed: usize) -> ProjectInfo {
    ProjectInfo {
        project: ProjectRef {
            name: name.into(),
            path: Some(format!(r"C:\p\{name}")),
            online: false,
        },
        sync: Some(format!(r"C:\p\{name}-s7sync")),
        status: "main".into(),
        branch: "main".into(),
        changed,
        synced: true,
        context: None,
        freshness: Default::default(),
        sclb: None,
        sclbench: None,
        build: None,
        upload: None,
    }
}

fn nav(changed: usize) -> Nav {
    let (pages, first) = quick::pages(
        &[info("a", changed), info("b", 0)],
        Some(0),
        &Busy::default(),
        true,
    );
    let settings = quick::settings_rows(&quick::Settings {
        ini: r"C:\bin\s7daemon.ini".into(),
        config: Default::default(),
        hotkey_problem: None,
        reloaded: None,
        sclbench: Ok(PathBuf::from(r"C:\bin\sclbench.exe")),
    });
    Nav::new(pages, first)
        .with_settings(settings, Some(Note::info("ini")))
        .with_sclbench(Ok(PathBuf::from(r"C:\bin\sclbench.exe")))
}

#[test]
fn a_failed_runs_line_leaves_enter_to_the_row_and_goes_with_esc() {
    let i = info("a", 0);
    let report = r"C:\p\a-s7sync\reports\import-1.txt";
    let busy = Busy {
        result: Some(RunResult {
            what: "Import of a".into(),
            ok: false,
            text: "fc100: line 1: Unknown identifier\nClick for the report.".into(),
            project: Some(i.project.key()),
            open: Some(report.into()),
        }),
        ..Busy::default()
    };
    let (pages, first) = quick::pages(&[i], Some(0), &busy, false);
    assert_eq!(pages[0].report.as_deref(), Some(report));
    assert!(pages[0].note.as_deref().unwrap().contains("fc100: line 1"));
    let mut n = Nav::new(pages, first).with_sclbench(Ok(PathBuf::from(r"C:\bin\sclbench.exe")));
    assert_eq!(n.press(Key::Esc), Outcome::DismissReport);
    assert!(matches!(n.press(Key::Enter), Outcome::Run(_)));
    n.pages[0].report = None;
    assert_eq!(n.press(Key::Esc), Outcome::Hide);
}
#[test]
fn no_project_page() {
    let (pages, first) = quick::pages(&[], None, &Busy::default(), false);
    let mut n = Nav::new(pages, first);
    assert_eq!(key(&n), '8');
    assert_eq!(n.press(Key::Down), Outcome::Redraw);
    assert_eq!(n.click(1), Outcome::Run(Command::Quit));
    assert_eq!(n.press(Key::Char('Q')), Outcome::Run(Command::Quit));
    assert_eq!(n.press(Key::Char('8')), Outcome::Redraw);
    assert_eq!(n.view, Some(Sub::Settings));
    assert_eq!(n.press(Key::Left), Outcome::Redraw);
    assert_eq!((n.view, key(&n)), (None, '8'));
    // no More page, no branches, no folder to open
    assert_eq!(n.press(Key::Char('0')), Outcome::Ignored);
    assert_eq!(n.open_folder(), Outcome::Ignored);
}

fn key(n: &Nav) -> char {
    n.rows()[n.selected].key
}

#[test]
fn key_names() {
    let table = [
        ("1", Some(Key::Char('1'))),
        ("o", Some(Key::Char('O'))),
        ("escape", Some(Key::Esc)),
        ("enter", Some(Key::Enter)),
        ("f5", None),
        ("-", None),
    ];
    for (name, want) in table {
        assert_eq!(Key::from_name(name), want, "{name}");
    }
}

#[test]
fn digits_letters_and_greyed_rows() {
    // nothing changed: 1 is greyed, the first enabled row (2) is selected
    let mut n = nav(0);
    assert_eq!(key(&n), '2');
    assert_eq!(n.press(Key::Char('1')), Outcome::Redraw);
    assert_eq!(key(&n), '1');
    assert_eq!(
        n.press(Key::Char('2')),
        Outcome::Run(Command::Run(0, Action::Export))
    );
    assert_eq!(
        n.press(Key::Char('3')),
        Outcome::Run(Command::Run(0, Action::Compare))
    );
    // 6 compares with the CPU (read-only), enabled on an open project
    assert_eq!(
        n.press(Key::Char('6')),
        Outcome::Run(Command::Run(0, Action::OnlineCompare))
    );
    assert_eq!(key(&n), '6');
    n.press(Key::Down);
    assert_eq!(key(&n), 'U');
    n.press(Key::Down);
    assert_eq!(key(&n), '9');
    n.press(Key::Down);
    assert_eq!(key(&n), '0');
    n.press(Key::Up);
    // O and Q live on the second page and run from the first, as the Win32 mnemonics do
    assert_eq!(
        n.press(Key::Char('O')),
        Outcome::Run(Command::Run(0, Action::OpenSync))
    );
    assert_eq!(n.press(Key::Char('Q')), Outcome::Run(Command::Quit));
    assert_eq!(n.press(Key::Char('Z')), Outcome::Ignored);
    // 4, 7 and 8 moved into More but their digits on the main page go on doing what they did
    assert_eq!(
        n.press(Key::Char('7')),
        Outcome::Run(Command::Run(0, Action::OpenGit))
    );
    assert_eq!(n.press(Key::Char('8')), Outcome::Redraw);
    assert_eq!(n.view, Some(Sub::Settings));
    assert_eq!(n.press(Key::Esc), Outcome::Redraw);
    assert_eq!((n.view, key(&n)), (Some(Sub::More), '8'));
    assert_eq!(n.press(Key::Esc), Outcome::Redraw);
    assert_eq!(n.view, None);
    assert_eq!(n.press(Key::Char('4')), Outcome::LoadBranches(0));
    assert_eq!(n.view, Some(Sub::Branches));
    assert_eq!(n.press(Key::Esc), Outcome::Redraw);
    assert_eq!((n.view, key(&n)), (Some(Sub::More), '4'));
    assert_eq!(n.press(Key::Esc), Outcome::Redraw);
    assert_eq!(n.view, None);
    assert_eq!(n.press(Key::Esc), Outcome::Hide);
}

#[test]
fn arrows_pages_and_projects() {
    let mut n = nav(2);
    assert_eq!(n.selected, 0);
    n.press(Key::Up);
    assert_eq!(key(&n), '0');
    assert_eq!(n.press(Key::Right), Outcome::Redraw);
    assert_eq!(n.view, Some(Sub::More));
    // More keeps 4, 7, 8, E, O and Q
    assert_eq!(key(&n), '4');
    n.press(Key::Down);
    n.press(Key::Down);
    n.press(Key::Down);
    n.press(Key::Down);
    n.press(Key::Down);
    assert_eq!(key(&n), 'Q');
    assert_eq!(n.press(Key::Enter), Outcome::Run(Command::Quit));
    // a digit of the first page is not a letter: not run from the second
    assert_eq!(n.press(Key::Char('2')), Outcome::Ignored);
    assert_eq!(n.press(Key::Esc), Outcome::Redraw);
    assert_eq!(n.view, None);
    assert_eq!(key(&n), '0');
    assert_eq!(
        n.press(Key::Char('1')),
        Outcome::Run(Command::Run(0, Action::Import))
    );
    assert_eq!(n.press(Key::Tab), Outcome::Redraw);
    assert_eq!(n.project, 1);
    assert_eq!(
        n.press(Key::Char('5')),
        Outcome::Run(Command::Run(1, Action::Commit))
    );
    let mut empty = Nav::new(Vec::new(), 3);
    assert_eq!(empty.press(Key::Char('1')), Outcome::Ignored);
    assert_eq!(empty.press(Key::Esc), Outcome::Hide);
}

#[test]
fn mouse_and_keys_share_the_selection() {
    let mut n = nav(2);
    // the pointer over 6, then a key goes on from there
    assert_eq!(n.hover(4), Outcome::Redraw);
    assert_eq!(key(&n), '6');
    assert_eq!(n.hover(4), Outcome::Ignored);
    n.press(Key::Down);
    assert_eq!(key(&n), 'U');
    assert_eq!(n.hover(99), Outcome::Ignored);
    // a click on 6 compares with the CPU, as its key does
    assert_eq!(
        n.click(4),
        Outcome::Run(Command::Run(0, Action::OnlineCompare))
    );
    assert_eq!(key(&n), '6');
    assert_eq!(n.click(0), Outcome::Run(Command::Run(0, Action::Import)));
    assert_eq!(n.click(42), Outcome::Ignored);
    // 0 More by a click, ← back by a click
    assert_eq!(n.click(7), Outcome::Redraw);
    assert_eq!(n.view, Some(Sub::More));
    assert_eq!(n.back(), Outcome::Redraw);
    assert_eq!((n.view, key(&n)), (None, '0'));
    assert_eq!(n.back(), Outcome::Ignored);
    assert_eq!(
        n.open_folder(),
        Outcome::Run(Command::Run(0, Action::OpenSync))
    );
}

#[test]
fn upload_row_picks_once_or_asks_for_a_missing_upload() {
    let mut n = nav(0);
    // no upload remembered: U opens the file dialog; Shift+U opens it too
    assert_eq!(n.press(Key::Char('U')), Outcome::PickUpload(0));
    assert_eq!(n.shift_u(), Outcome::PickUpload(0));
    assert_eq!(n.upload_picked(Ok(Vec::new())), Outcome::Redraw);
    let tmp = std::env::temp_dir().join(format!("s7nav-upload-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    let txt = tmp.join("not.zip");
    std::fs::write(&txt, b"x").unwrap();
    assert_eq!(n.upload_picked(Ok(vec![txt])), Outcome::Redraw);
    assert!(n.note().unwrap().text.starts_with("upload:"));
    // a picked .s7p whose folder is no readable project is a warning, not a run
    let upload = tmp.join("upl_PLC1");
    std::fs::create_dir_all(&upload).unwrap();
    let s7p = upload.join("upl_PLC1.s7p");
    std::fs::write(&s7p, b"x").unwrap();
    assert_eq!(n.upload_picked(Ok(vec![s7p])), Outcome::Redraw);
    assert!(n.note().unwrap().text.starts_with("upload:"));
    // a remembered folder that still exists is tried at once; a missing one opens the picker
    n.pages[0].info.upload = Some(upload.display().to_string());
    assert_eq!(n.press(Key::Char('U')), Outcome::Redraw);
    assert!(n.note().unwrap().text.starts_with("upload:"));
    n.pages[0].info.upload = Some(tmp.join("gone").display().to_string());
    assert_eq!(n.press(Key::Char('U')), Outcome::PickUpload(0));
    assert_eq!(n.shift_u(), Outcome::PickUpload(0));
    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn branch_page() {
    let mut n = nav(0);
    assert_eq!(n.press(Key::Char('4')), Outcome::LoadBranches(0));
    assert_eq!(n.view, Some(Sub::Branches));
    assert!(n.rows().is_empty());
    assert_eq!(n.note(), Some(Note::info("reading the branches…")));
    // nothing to choose while it reads; Esc still goes back
    assert_eq!(n.press(Key::Enter), Outcome::Ignored);
    let b = Branches {
        current: Some("main".into()),
        names: vec!["feature".into(), "main".into()],
        uncommitted: Vec::new(),
    };
    let read = || Ok(quick::branch_rows(&b, &Busy::default()));
    // a page left meanwhile keeps nothing
    assert_eq!(n.branches_read(1, read()), Outcome::Ignored);
    assert_eq!(n.branches_read(0, read()), Outcome::Redraw);
    assert_eq!(n.note(), None);
    // the branch on disk selected first
    assert_eq!((key(&n), n.rows()[n.selected].current), ('2', true));
    assert_eq!(n.press(Key::Char('2')), Outcome::Redraw);
    assert_eq!(n.click(0), Outcome::Checkout(0, "feature".into()));
    // while it runs, the rows wait
    assert_eq!(n.press(Key::Char('1')), Outcome::Ignored);
    assert_eq!(n.hover(1), Outcome::Ignored);
    let after = Branches {
        current: Some("feature".into()),
        ..b.clone()
    };
    let mut page = n.pages[0].clone();
    page.changed = "changed: disk 3".into();
    assert_eq!(
        n.switched(
            0,
            Some(page),
            Ok(quick::branch_rows(&after, &Busy::default())),
            Note::info("switched to feature")
        ),
        Outcome::Redraw
    );
    assert_eq!(n.pages[0].changed, "changed: disk 3");
    assert_eq!(n.note(), Some(Note::info("switched to feature")));
    assert_eq!(key(&n), '1');
    assert!(n.rows()[0].current);
    assert_eq!(n.press(Key::Left), Outcome::Redraw);
    assert_eq!((n.view, key(&n)), (Some(Sub::More), '4'));
    // a read that failed: its reason over an empty page
    n.press(Key::Char('4'));
    assert_eq!(n.branches_read(0, Err("no git".into())), Outcome::Redraw);
    assert_eq!(n.note(), Some(Note::warn("no git")));
}

#[test]
fn settings_page() {
    let mut n = nav(0);
    // 8 from the main page opens the settings page (the row is in More)
    assert_eq!(n.press(Key::Char('8')), Outcome::Redraw);
    assert_eq!(n.view, Some(Sub::Settings));
    assert_eq!(n.note(), Some(Note::info("ini")));
    assert_eq!(key(&n), '1');
    assert_eq!(n.press(Key::Char('1')), Outcome::Run(Command::OpenSettings));
    assert_eq!(
        n.press(Key::Char('8')),
        Outcome::Run(Command::ReloadSettings)
    );
    // no letter of the menu's pages from here
    assert_eq!(n.press(Key::Char('Q')), Outcome::Ignored);
    assert_eq!(n.press(Key::Esc), Outcome::Redraw);
    // back goes to More, the row that opened the page selected
    assert_eq!((n.view, key(&n)), (Some(Sub::More), '8'));
    // Tab from a page: the next project's menu
    n.press(Key::Char('8'));
    assert_eq!(n.view, Some(Sub::Settings));
    assert_eq!(n.press(Key::Tab), Outcome::Redraw);
    assert_eq!((n.project, n.view), (1, None));
}

#[test]
fn refresh_keeps_the_page_of_the_same_projects() {
    let mut n = nav(0);
    n.press(Key::Char('8'));
    assert_eq!(n.view, Some(Sub::Settings));
    n.hover(3);
    let again = |changed| {
        quick::pages(
            &[info("a", changed), info("b", 0)],
            Some(0),
            &Busy::default(),
            true,
        )
    };
    // a state read while the settings show: the page and the selection stay
    let (pages, first) = again(2);
    n.refresh(pages, first);
    assert_eq!((n.view, n.selected), (Some(Sub::Settings), 3));
    assert_eq!(n.pages[0].info.changed, 2);
    // other projects: the menu again, the settings still there
    let (pages, first) = quick::pages(&[info("c", 0)], Some(0), &Busy::default(), true);
    n.refresh(pages, first);
    assert_eq!((n.project, n.view), (0, None));
    n.press(Key::Char('8'));
    assert_eq!(n.view, Some(Sub::Settings));
    assert_eq!(n.note(), Some(Note::info("ini")));
    // 8 Reload: the rows again, the line says what it said; a later refresh keeps that line
    let rows = n.settings.clone();
    n.settings_again(rows.clone(), Some(Note::info("read again: hotkey Alt+Q")));
    assert_eq!(n.note(), Some(Note::info("read again: hotkey Alt+Q")));
    n.settings_again(rows, None);
    assert_eq!(n.note(), Some(Note::info("read again: hotkey Alt+Q")));
    assert_eq!(n.view, Some(Sub::Settings));
}

#[test]
fn a_runs_line_follows_it() {
    let busy = Busy {
        running: Some("Compare of a".into()),
        ..Busy::default()
    };
    let (pages, first) = quick::pages(&[info("a", 0)], Some(0), &busy, true);
    let mut n = Nav::new(pages, first);
    n.running("running: Compare of a · git · 3 s");
    assert_eq!(
        n.pages[0].note.as_deref(),
        Some("running: Compare of a · git · 3 s")
    );
}

#[test]
fn a_commit_prompt_edits_trims_and_rejects_empty_text() {
    let mut p = CommitPrompt::new("sync: plant");
    assert_eq!(p.message(), Some("sync: plant"));
    while !p.value.is_empty() {
        p.backspace();
    }
    assert_eq!(p.message(), None);
    p.insert(' ');
    assert_eq!(p.message(), None);
    p.insert('x');
    p.insert('\n');
    assert_eq!(p.value, " x");
    assert_eq!(p.message(), Some("x"));
    let spaced = CommitPrompt::new("  fix plant  ");
    assert_eq!(spaced.message(), Some("fix plant"));
}

#[test]
fn an_ok_result_is_an_information_line() {
    let mut n = nav(0);
    let mut page = n.pages[0].clone();
    page.note = Some("ok: Export of plant · written 3".into());
    n.refresh(vec![page], 0);
    assert_eq!(
        n.note(),
        Some(Note::info("ok: Export of plant · written 3"))
    );
}

#[test]
fn evidence_page_flows() {
    let mut n = nav(0);
    let a = n.evidence_key(0).unwrap();
    let b = n.evidence_key(1).unwrap();
    // E in More opens the page; without a .sclb no list is read
    assert_eq!(n.press(Key::Char('0')), Outcome::Redraw);
    assert_eq!(n.view, Some(Sub::More));
    assert_eq!(n.press(Key::Char('E')), Outcome::Redraw);
    assert_eq!(n.view, Some(Sub::Evidence));
    assert_eq!(n.evidence.header_line(), "nothing yet · no .sclb linked");
    let keys: String = n.rows().iter().map(|r| r.key).collect();
    assert_eq!(keys, "AIDOCN");
    for row in &n.rows()[..5] {
        assert_eq!(row.hint, "no .sclb linked", "{}", row.key);
    }
    assert!(n.rows()[5].enabled());
    // back returns to More, E selected
    assert_eq!(n.press(Key::Esc), Outcome::Redraw);
    assert_eq!((n.view, key(&n)), (Some(Sub::More), 'E'));
    // C copies the line for an agent when there is a .sclb
    n.pages[0].info.sclb = Some(r"D:\S7\plant.sclb".into());
    assert_eq!(n.press(Key::Char('E')), Outcome::LoadEvidence(0));
    assert_eq!(n.view, Some(Sub::Evidence));
    assert_eq!(
        n.press(Key::Char('C')),
        Outcome::CopyAgent(s7daemon::desktop::evidence::agent_line(r"D:\S7\plant.sclb"))
    );
    // the evidence lists read: the first line says what is kept
    let kept = vec![s7daemon::desktop::evidence::Kept {
        name: "line1".into(),
        device: "PanelOne".into(),
        date: "2026-12-19".into(),
    }];
    let lists = s7daemon::desktop::evidence::EvidenceLists {
        panels: kept.clone(),
        ..Default::default()
    };
    assert_eq!(n.evidence_loaded(&b, Ok(lists.clone())), Outcome::Ignored);
    assert_eq!(n.evidence_loaded(&a, Ok(lists)), Outcome::Redraw);
    assert_eq!(n.evidence.header_line(), "1 HMI panel · plant.sclb");
    assert_eq!(n.rows().len(), 5);
    // A picks files (the dialog); an add keeps its lines and the notice on the page
    assert_eq!(n.press(Key::Char('A')), Outcome::PickPanels(0));
    assert_eq!(n.press(Key::Char('I')), Outcome::PickIoList(0));
    assert_eq!(n.press(Key::Char('D')), Outcome::PickDocuments(0));
    assert_eq!(n.press(Key::Char('O')), Outcome::PickOffline(0));
    let out = s7daemon::desktop::evidence::AddOutcome {
        lines: vec![s7daemon::desktop::evidence::AddLine::Kept {
            replaced: false,
            name: "line2".into(),
            format: "hmi-panel".into(),
            device: "PanelTwo".into(),
            tags: 3,
            connections: 1,
        }],
        added: true,
        export_error: None,
        panels: Some(kept),
        list_error: None,
    };
    assert_eq!(n.evidence_added(&a, out), Outcome::Redraw);
    assert_eq!(n.evidence.results.len(), 1);
    assert!(n.evidence.notice);
    assert_eq!(n.rows().len(), 5);

    // without a .sclb, row N asks first: Enter confirms, Esc cancels, and a failure says so
    n.pages[0].info.sclb = None;
    n.evidence_memory.clear();
    n.press(Key::Esc);
    assert_eq!(n.press(Key::Char('E')), Outcome::Redraw);
    assert_eq!(n.press(Key::Char('N')), Outcome::PrepareSclb(0));
    assert_eq!(
        n.evidence_prepared(
            &a,
            Ok(Prepare::Create {
                path: r"D:\S7\plant.sclb".into()
            })
        ),
        Outcome::Redraw
    );
    assert!(n.evidence.confirm.is_some());
    assert!(
        n.evidence
            .confirm
            .as_ref()
            .unwrap()
            .text()
            .contains(r"D:\S7\plant.sclb")
    );
    assert_eq!(n.press(Key::Char('A')), Outcome::Ignored);
    assert_eq!(n.press(Key::Esc), Outcome::Redraw);
    assert!(n.evidence.confirm.is_none());
    // N again, Enter: the import runs
    assert_eq!(n.press(Key::Char('N')), Outcome::PrepareSclb(0));
    n.evidence_prepared(
        &a,
        Ok(Prepare::Create {
            path: r"D:\S7\plant.sclb".into(),
        }),
    );
    assert_eq!(n.press(Key::Enter), Outcome::ConfirmSclb(0));
    // a failed create leaves the page without a .sclb and says why
    assert_eq!(n.begin_evidence(&a, "creating the .sclb"), Ok(()));
    assert_eq!(
        n.evidence_linked(&a, Err("STEP 7 not running".into())),
        Outcome::Redraw
    );
    assert!(n.evidence.sclb.is_none());
    assert_eq!(n.evidence.said.as_deref(), Some("STEP 7 not running"));
    // success links it: the page first line has it and N is gone
    assert_eq!(
        n.evidence_linked(&a, Ok((r"D:\S7\plant.sclb".into(), Some(Vec::new())))),
        Outcome::Redraw
    );
    assert_eq!(n.evidence.header_line(), "nothing yet · plant.sclb");
    let keys: String = n.rows().iter().map(|r| r.key).collect();
    assert_eq!(keys, "AIDOC");
}

fn evidence_out() -> AddOutcome {
    AddOutcome {
        lines: vec![s7daemon::desktop::evidence::AddLine::Kept {
            replaced: false,
            name: "line2".into(),
            format: "hmi-panel".into(),
            device: "PanelTwo".into(),
            tags: 3,
            connections: 1,
        }],
        added: true,
        export_error: None,
        panels: None,
        list_error: None,
    }
}

#[test]
fn evidence_state_is_kept_by_folder_across_fill_and_refresh() {
    let mut n = nav(0);
    let a = n.evidence_key(0).unwrap();
    n.pages[0].info.sclb = Some(r"D:\S7\plant.sclb".into());
    assert_eq!(n.press(Key::Char('E')), Outcome::LoadEvidence(0));
    assert_eq!(n.begin_evidence(&a, "adding 2 panel backups"), Ok(()));
    assert_eq!(
        n.begin_evidence(&a, "adding 2 panel backups"),
        Err("wait: busy".into())
    );
    assert_eq!(n.rows()[0].hint, "wait: busy");
    // a refresh with other projects keeps project a's operation by its folder
    let (pages, first) = quick::pages(&[info("c", 0)], Some(0), &Busy::default(), true);
    n.refresh(pages, first);
    assert_eq!(n.view, None);
    let (pages, first) = quick::pages(
        &[info("a", 0), info("b", 0)],
        Some(0),
        &Busy::default(),
        true,
    );
    n.refresh(pages, first);
    assert_eq!(n.press(Key::Char('E')), Outcome::LoadEvidence(0));
    assert_eq!(n.evidence.busy.as_deref(), Some("adding 2 panel backups"));
    assert_eq!(n.rows()[0].hint, "wait: busy");
    // the result finishes while the page shows
    let out = evidence_out();
    assert_eq!(n.evidence_added(&a, out), Outcome::Redraw);
    assert_eq!(n.evidence.results.len(), 1);
    assert!(n.evidence.notice);
    let extra = s7daemon::desktop::evidence::ExtraOutcome {
        lines: vec![s7daemon::desktop::evidence::ResultLine::info(
            "io.csv: 3 rows, 2 names proposed",
        )],
        changed: true,
        export_error: None,
        lists: Some(s7daemon::desktop::evidence::EvidenceLists {
            panels: vec![],
            io_lists: vec![s7daemon::desktop::evidence::IoKept {
                name: "io.csv".into(),
                bytes: 120,
                date: "2026-12-19".into(),
            }],
            documents: vec![],
        }),
        list_error: None,
    };
    assert_eq!(n.evidence_extra_added(&a, extra), Outcome::Redraw);
    assert_eq!(n.evidence.extra_results.len(), 1);
    assert_eq!(n.evidence.io_lists.len(), 1);
    assert!(n.evidence.results.is_empty());
    assert!(!n.evidence.notice);
    // hiding and showing (a new Nav fed the memory) keeps the last result
    let mut pages = quick::pages(
        &[info("a", 0), info("b", 0)],
        Some(0),
        &Busy::default(),
        true,
    )
    .0;
    pages[0].info.sclb = Some(r"D:\S7\plant.sclb".into());
    n.refill(
        pages,
        0,
        Vec::new(),
        Note::info("ini"),
        Ok(PathBuf::from(r"C:\bin\sclbench.exe")),
    );
    let mut shown = n;
    assert_eq!(shown.press(Key::Char('E')), Outcome::LoadEvidence(0));
    assert_eq!(shown.evidence.extra_results.len(), 1);
    assert!(shown.evidence.results.is_empty());
    // a completion arriving after a refresh with reordered projects goes by folder, not index
    let a = shown.evidence_key(0).unwrap();
    assert_eq!(shown.begin_evidence(&a, "creating the .sclb"), Ok(()));
    let mut reordered = quick::pages(
        &[info("b", 0), info("a", 0)],
        Some(0),
        &Busy::default(),
        true,
    )
    .0;
    reordered[1].info.sclb = Some(r"D:\S7\plant.sclb".into());
    let (_, first) = quick::pages(
        &[info("b", 0), info("a", 0)],
        Some(0),
        &Busy::default(),
        true,
    );
    shown.refresh(reordered, first);
    // currently shows project b: finishing a's create must not land on b
    let key_a = r"C:\p\a".to_string();
    assert_eq!(
        shown.evidence_linked(&key_a, Ok((r"D:\S7\plant.sclb".into(), Some(Vec::new())))),
        Outcome::Ignored
    );
    assert_eq!(shown.pages[0].info.sclb, None);
    assert_eq!(shown.press(Key::Tab), Outcome::Redraw);
    assert_eq!(shown.press(Key::Char('E')), Outcome::LoadEvidence(1));
    assert_eq!(shown.evidence.sclb.as_deref(), Some(r"D:\S7\plant.sclb"));
}

#[test]
fn while_n_imports_step7_and_sync_rows_wait_and_enter_checks_again() {
    let mut n = nav(2);
    let a = n.evidence_key(0).unwrap();
    // main page rows that touch STEP 7 or the sync folder wait; 7, 8, 9, 0 stay usable
    assert_eq!(n.begin_evidence(&a, "creating the .sclb"), Ok(()));
    let row = |n: &Nav, key: char| {
        n.pages[0]
            .rows
            .iter()
            .chain(&n.pages[0].more)
            .find(|r| r.key == key)
            .unwrap()
            .clone()
    };
    for k in ['1', '2', '3', '5', '6', '4'] {
        let r = row(&n, k);
        assert!(!r.enabled(), "{k}: {r:?}");
        assert_eq!(r.hint, "wait: busy", "{k}");
    }
    for k in ['7', '8', '9', '0'] {
        assert!(row(&n, k).enabled(), "{k}");
    }
    n.pages[0].info.sclb = None;
    assert_eq!(n.press(Key::Char('E')), Outcome::Redraw);
    let keys: String = n.rows().iter().map(|r| r.key).collect();
    assert_eq!(keys, "AIDOCN");
    assert_eq!(n.rows()[0].hint, "no .sclb linked");
    assert_eq!(n.rows()[5].hint, "wait: busy");
    // a second N is refused with its reason
    assert_eq!(n.press(Key::Char('N')), Outcome::Redraw);
    assert_eq!(n.rows()[5].hint, "wait: busy");
    assert_eq!(n.press(Key::Char('A')), Outcome::Redraw);
    assert_eq!(n.evidence.said, None);

    // a confirmation that stood while another run started is refused at Enter
    let mut n3 = nav(2);
    let a3 = n3.evidence_key(0).unwrap();
    let b3 = n3.evidence_key(1).unwrap();
    assert_eq!(n3.press(Key::Char('E')), Outcome::Redraw);
    assert_eq!(n3.press(Key::Char('N')), Outcome::PrepareSclb(0));
    assert_eq!(
        n3.evidence_prepared(
            &a3,
            Ok(Prepare::Create {
                path: r"D:\S7\plant.sclb".into()
            })
        ),
        Outcome::Redraw
    );
    assert!(n3.evidence.confirm.is_some());
    assert_eq!(n3.begin_evidence(&b3, "Compare of plant"), Ok(()));
    assert_eq!(n3.press(Key::Enter), Outcome::Redraw);
    assert!(n3.evidence.confirm.is_none());
    assert_eq!(n3.evidence.said.as_deref(), Some("wait: busy"));

    // a target that appeared meanwhile also refuses at Enter, without running
    let mut n2 = nav(0);
    let key = n2.evidence_key(0).unwrap();
    assert_eq!(n2.press(Key::Char('E')), Outcome::Redraw);
    assert_eq!(n2.press(Key::Char('N')), Outcome::PrepareSclb(0));
    let seen = std::env::temp_dir().join(format!("s7daemon-target-{}.sclb", std::process::id()));
    let _ = std::fs::remove_file(&seen);
    n2.evidence_prepared(
        &key,
        Ok(Prepare::Create {
            path: seen.to_string_lossy().into_owned(),
        }),
    );
    assert!(n2.evidence.confirm.is_some());
    std::fs::write(&seen, b"someone else").unwrap();
    assert_eq!(n2.press(Key::Enter), Outcome::Redraw);
    assert!(n2.evidence.confirm.is_none());
    assert_eq!(
        n2.evidence.said.as_deref(),
        Some(format!("{} exists; not replaced", seen.display()).as_str())
    );
    let _ = std::fs::remove_file(&seen);

    // a link whose file is gone is refused at Enter too
    let missing = std::env::temp_dir().join(format!("s7daemon-gone-{}.sclb", std::process::id()));
    let _ = std::fs::remove_file(&missing);
    n2.evidence_prepared(
        &key,
        Ok(Prepare::Link {
            path: missing.to_string_lossy().into_owned(),
        }),
    );
    assert_eq!(n2.press(Key::Enter), Outcome::Redraw);
    assert!(n2.evidence.confirm.is_none());
    assert!(
        n2.evidence
            .said
            .as_deref()
            .unwrap_or("")
            .contains("is gone; not linked")
    );
}

#[test]
fn tia_create_esc_goes_back() {
    use s7daemon::desktop::menu::{Busy, TiaMenuState};

    let create_state = TiaMenuState::Create {
        pid: 4242,
        build_dir: r"C:\Builds\00000001".into(),
        block_count: 136,
        device: Some("6ES7 315-2EH14-0AB0/V3.2".into()),
        device_file: r"C:\Builds\00000001\tia-device.txt".into(),
        target_dir: r"C:\Builds\00000001-tia".into(),
        note: None,
    };
    let (pages, first) = quick::tia_pages(&create_state, &Busy::default());
    let mut n = Nav::new(pages, first);
    assert_eq!(n.press(Key::Esc), Outcome::Run(Command::TiaCreateBack));

    let no_cpu_state = TiaMenuState::Create {
        pid: 4242,
        build_dir: r"C:\Builds\00000001".into(),
        block_count: 136,
        device: None,
        device_file: r"C:\Builds\00000001\tia-device.txt".into(),
        target_dir: r"C:\Builds\00000001-tia".into(),
        note: None,
    };
    let (pages, first) = quick::tia_pages(&no_cpu_state, &Busy::default());
    let mut n = Nav::new(pages, first);
    assert_eq!(n.press(Key::Esc), Outcome::Run(Command::TiaCreateBack));
}

#[test]
fn tia_first_show_selects_n_when_reading_finishes() {
    use s7daemon::desktop::menu::{Busy, TiaMenuState};

    let (reading, first) = quick::tia_pages(&TiaMenuState::Reading, &Busy::default());
    let mut n = Nav::new(reading, first);
    assert_eq!(n.selected(), 0);

    let disabled = TiaMenuState::Disabled {
        project: None,
        reason: "no project is open in TIA Portal".into(),
        pid: Some(4242),
    };
    let (ready_pages, first) = quick::tia_pages(&disabled, &Busy::default());
    n.refresh(ready_pages, first);
    assert_eq!(n.rows()[n.selected()].key, 'N');
}
