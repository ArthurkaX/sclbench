//! The windows on a made-up project, for a look at them off Windows: what a key would run, or
//! the conflict window's answer, is printed. `conflicts` as the argument shows the conflict window.
//! In the quick window a made-up run goes on for some seconds (its header line follows it); when
//! it ends the window is filled again in place, as the tray does on Windows.

use crate::conflicts::{self, ConflictView};
use crate::nav::Outcome;
use crate::online_diff::{self, OnlineDiffView};
use crate::popup::{self, Host, Popup};
use gpui_kit::*;
use s7daemon::desktop::menu::{Busy, Command, ProjectInfo};
use s7daemon::desktop::online_diff::{
    Block, BlockTexts, Cpu, Field, NameWriteOutcome, Offline, Origin, Report, RestoreHints,
    RestoreState, SourceInfo, SourceState, State, TakeCaller, TakeList, TakeName, Verdict,
    compare_block,
};
use s7daemon::desktop::quick;
use s7daemon::desktop::selection::{Context as Selected, ProgramRef};
use s7daemon::desktop::title::ProjectRef;
use s7daemon::ops::Conflict;
use s7daemon::ops::review::Request;
use s7daemon::progress::{self, Live, Phase};
use s7daemon::sync::File;
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

struct Print;

impl Host for Print {
    fn hide(&self, _: &mut Window) {
        println!("hidden");
    }
    fn hand(&self, outcome: Outcome, _: Option<u32>) {
        println!("{outcome:?}");
    }

    fn ended(&self) {
        println!("the run ended");
    }

    fn commit(&self, command: Command, message: String) {
        println!("commit {:?}: {message}", command.id());
    }

    fn upload(&self, command: Command, choice: &s7daemon::s7p_read::upload::UploadChoice) {
        println!("upload {:?}: {:?}", command.id(), choice);
    }

    fn double_click(&self) -> Duration {
        Duration::from_millis(500)
    }
}

fn demo_info() -> ProjectInfo {
    let mut info = sample();
    if std::env::var_os("S7DAEMON_DEMO_NO_SCLB").is_some() {
        info.sclb = None;
    }
    info
}

fn sample() -> ProjectInfo {
    ProjectInfo {
        project: ProjectRef {
            name: "plant".into(),
            path: Some(r"C:\S7Proj\plant".into()),
            online: false,
        },
        sync: Some(r"C:\S7Proj\plant-s7sync".into()),
        status: "master, 2 changed on disk".into(),
        branch: "master".into(),
        changed: 2,
        synced: true,
        context: Some(Selected {
            program: Some(ProgramRef {
                name: "S7 Program".into(),
                parent: "CPU 315-2 DP".into(),
            }),
            folder: Some("Blocks".into()),
            blocks: vec!["FC12".into()],
            sources: Vec::new(),
            symbols: false,
        }),
        freshness: Default::default(),
        sclb: Some(r"D:\S7\plant.sclb".into()),
        sclbench: None,
        build: None,
        upload: None,
    }
}

impl online_diff::Host for Print {
    fn close(&self, _: &mut Window) {
        println!("online diff: closed");
    }
    fn refresh(&self) {
        println!("online diff: refresh");
    }
    fn show_diff(
        &self,
        block: &str,
        offline: bool,
        ignore_label_names: bool,
    ) -> Result<(), String> {
        println!(
            "online diff: show {block} (project side {offline}, ignore label names {ignore_label_names})"
        );
        Err("the demo window has no CPU: the sample FB20 difference is shown".into())
    }
    fn restore_from_cpu(
        &self,
        block: &str,
        keep_startup: bool,
        update_source: bool,
        source_only: bool,
    ) -> Result<(), String> {
        println!(
            "online diff: take {block} from CPU (keep startup {keep_startup}, update source {update_source}, source only {source_only})"
        );
        Err("the demo window has no CPU: nothing written".into())
    }
    fn change_upload(&self, file: &std::path::Path) -> Result<(), String> {
        println!("online diff: change upload to {}", file.display());
        Err("the demo has no upload project".into())
    }

    fn preview_restore(&self, block: &str) -> Result<bool, String> {
        println!("online diff: startup values of {block} (the demo has no CPU)");
        Ok(false)
    }
    fn name_block(&self, block: &str) -> Result<(), String> {
        println!("online diff: name {block} (the demo has no project)");
        Ok(())
    }
    fn write_taken_names(
        &self,
        block: &str,
        selected: Vec<String>,
        expect: String,
    ) -> Result<(), String> {
        println!(
            "online diff: write {} names of {block} (expect {expect}): {:?}",
            selected.len(),
            selected
        );
        Err("the demo window has no project: nothing written".into())
    }
    fn save_ignore_time(&self, on: bool) -> Result<(), String> {
        println!("online diff: ignore time {on}");
        Ok(())
    }
    fn save_ignore_label_names(&self, on: bool) -> Result<(), String> {
        println!("online diff: ignore label names {on}");
        Ok(())
    }
    fn save_ignore_comments(&self, on: bool) -> Result<(), String> {
        println!("online diff: ignore comments {on}");
        Ok(())
    }
}

impl conflicts::Host for Print {
    fn finish(&self, _: &mut Window, what: &str) {
        println!("{what}");
    }
    fn open_diff(&self, request: &Request, i: usize) {
        println!("open diff of {}", request.conflicts[i].key);
    }

    fn open_editor(&self, request: &Request, i: usize) -> Result<String, String> {
        let key = &request.conflicts[i].key;
        println!("open {key} in STEP 7");
        Ok(format!("Opening {key} in STEP 7…"))
    }
}

fn file(path: &str, text: &str) -> Option<File> {
    Some(File {
        path: path.into(),
        text: text.into(),
    })
}

/// A block, a source and the symbol table, each changed on both sides.
fn sample_conflicts() -> Vec<Conflict> {
    let fc = "view/S7_Program/Blocks/fc12_Valve.awl";
    let body = |extra: &str| {
        format!(
            "FUNCTION FC 12 : VOID\nTITLE =Valve\nVERSION : 0.1\n\nVAR_INPUT\n  open : BOOL ;\nEND_VAR\nBEGIN\nNETWORK\nTITLE =\n      A     #open;\n{extra}      =     Q      4.0;\n      A     M     10.1;\n      =     Q      4.1;\nEND_FUNCTION\n"
        )
    };
    let src = "view/S7_Program/Sources/station.scl";
    let scl = |v: &str| {
        format!(
            "FUNCTION_BLOCK FB20\nVAR\n  t : TON;\n  n : INT;\nEND_VAR\n  t(IN := TRUE, PT := T#{v});\n  n := n + 1;\nEND_FUNCTION_BLOCK\n"
        )
    };
    let sdf = "view/S7_Program/Symbols/Symbols.sdf";
    let table = |c: &str| {
        format!("\"Valve\",\"FC 12\",\"FC 12\",\"\"\r\n\"Pump on\",\"Q 4.0\",\"BOOL\",\"{c}\"\r\n")
    };
    let at = |k: &str, b: Option<File>, d: Option<File>, s: Option<File>| Conflict {
        key: k.into(),
        disk: d,
        step7: s,
        base: b,
        disk_time: Some("2026-12-10 14:02".into()),
        step7_time: (!k.ends_with("Symbols")).then(|| "2026-12-10 13:55".into()),
        base_time: Some("2026-12-10 12:00".into()),
    };
    vec![
        at(
            "S7_Program/FC12",
            file(fc, &body("")),
            file(fc, &body("      AN    M     10.0;\n")),
            file(fc, &body("      A     M     10.2;\n")),
        ),
        at(
            "S7_Program/Sources/station",
            file(src, &scl("5S")),
            file(src, &scl("4S")),
            file(src, &scl("6S")),
        ),
        at(
            "S7_Program/Symbols",
            file(sdf, &table("")),
            file(sdf, &table("main pump")),
            file(sdf, &table("pump 1")),
        ),
    ]
}

/// The conflict window on made-up conflicts.
fn run_conflicts() -> Result<(), String> {
    let failed = Rc::new(RefCell::new(None));
    let failed_in = failed.clone();
    application().run(move |cx| {
        gpui_kit::init(cx);
        let (tx, _rx) = std::sync::mpsc::channel();
        let request = Request {
            action: "import".into(),
            project: "plant".into(),
            conflicts: sample_conflicts(),
            manager: None,
            diff: String::new(),
            scratch: std::env::temp_dir(),
            answer: tx,
        };
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::centered(
                size(px(conflicts::WIDTH), px(conflicts::HEIGHT)),
                cx,
            )),
            titlebar: Some(TitlebarOptions {
                title: Some(request.title().into()),
                ..Default::default()
            }),
            ..Default::default()
        };
        let opened = cx.open_window(options, |window, cx| {
            let view = cx.new(|cx| {
                let mut v = ConflictView::new(Rc::new(Print), cx);
                v.fill(request);
                v
            });
            let focus = view.read(cx).focus_handle().clone();
            window.focus(&focus, cx);
            view
        });
        if let Err(e) = opened {
            *failed_in.borrow_mut() = Some(format!("window not made: {e:#}"));
            cx.quit();
        }
    });
    failed.take().map_or(Ok(()), Err)
}

const DB130_POSITIONAL: usize = 46;

/// The made-up comparison the online screen shows: every status and several differing fields.
fn sample_online() -> Report {
    let at = |modified: &str, size: u32| Cpu {
        modified: Some(modified.into()),
        size: Some(size),
        language: Some("STL".into()),
    };
    let off = |modified: &str, size: u32| Offline {
        modified: Some(modified.into()),
        size: Some(size),
    };
    let hints = |name: &str| {
        let mut h = match name {
            "FB20" => RestoreHints {
                in_project: true,
                source: Some("SCL fb20.scl".into()),
                ..RestoreHints::default()
            },
            "FC12" => RestoreHints {
                in_project: true,
                source: Some("STL batch001.awl".into()),
                ..RestoreHints::default()
            },
            "FC40" => RestoreHints {
                in_project: true,
                source: Some("STL batch002.awl".into()),
                know_how_protect: true,
                ..RestoreHints::default()
            },
            "FC77" => RestoreHints {
                in_project: false,
                ..RestoreHints::default()
            },
            "DB130" => RestoreHints {
                in_project: false,
                db: true,
                instance_fb: Some("FB130".into()),
                fb_differs: true,
                ..RestoreHints::default()
            },
            _ => RestoreHints::default(),
        };
        h.warnings = s7daemon::ops::write_build::online_restore::hints::warnings(&h);
        h
    };
    let source = |name: &str| match name {
        "DB1" => SourceInfo {
            state: SourceState::Match,
            file: Some("batch001.awl".into()),
            kind: Some("AWL".into()),
            detail: "by time stamps".into(),
        },
        "FC12" => SourceInfo {
            state: SourceState::Stale,
            file: Some("batch001.awl".into()),
            kind: Some("AWL".into()),
            detail: "2 line(s) apart of 12 and 13 after normalization".into(),
        },
        "FB20" => SourceInfo {
            state: SourceState::Stale,
            file: Some("fb20.scl".into()),
            kind: Some("SCL".into()),
            detail: "source newer (not compiled)".into(),
        },
        "FC40" => SourceInfo {
            state: SourceState::Unchecked,
            file: Some("batch002.awl".into()),
            kind: Some("AWL".into()),
            detail: "KNOW_HOW_PROTECT".into(),
        },
        _ => SourceInfo::default(),
    };
    let block = |name: &str, verdict, fields: Vec<Field>, cpu, offline, step7: &str| Block {
        block: name.into(),
        verdict,
        fields,
        cpu,
        offline,
        step7: step7.into(),
        notes: Vec::new(),
        restore: hints(name),
        source: source(name),
        positional: (name == "DB130").then(|| s7daemon::desktop::online_diff::PositionalMark {
            members: DB130_POSITIONAL,
            backup: Some(r"C:\Temp\backup-1-DB130".into()),
            comments: 0,
            titles: 0,
            code: false,
        }),
    };
    Report {
        listed: Some("2026-12-15 20:00:00".into()),
        cpu_project: Some(r"C:\S7Proj\plant".into()),
        program: Some(r"C:\S7Proj\plant\S7Prog".into()),
        module_state: Some("256".into()),
        counts: Default::default(),
        stale_offline_columns: vec![],
        upload: Some(Box::new(s7daemon::desktop::online_diff::UploadCheck {
            at: "upl_PLC1 folder 00000001".into(),
            blocks: 1341,
            oldest: Some("2015-01-16 01:01:37".into()),
            newest: Some("2024-05-18 12:00:00".into()),
            checked: 4,
            layout_differs: 1,
            unchecked: 0,
            unchecked_missing: 0,
            unchecked_newer: 0,
        })),
        upload_compared: None,
        blocks: vec![
            block(
                "DB1",
                Verdict::Equal,
                vec![],
                Some(at("2026-12-10 12:15:28", 44)),
                Some(off("2026-12-10 12:15:28", 44)),
                "equal",
            ),
            block(
                "FC12",
                Verdict::TimeOnly,
                vec![],
                Some(at("2026-12-10 12:15:28", 44)),
                Some(off("2026-12-10 12:17:03", 44)),
                "same code, time stamps differ",
            ),
            block(
                "FB20",
                Verdict::Differs,
                vec![Field::CodeTime, Field::Size, Field::Step7],
                Some(at("2026-12-10 12:15:28", 38)),
                Some(off("2026-12-10 12:17:03", 40)),
                "differs",
            ),
            block(
                "FC40",
                Verdict::Differs,
                vec![Field::CodeTime, Field::Step7],
                Some(at("2026-12-11 09:02:11", 44)),
                Some(off("2026-12-10 12:17:03", 44)),
                "differs",
            ),
            block(
                "FC77",
                Verdict::OnlyCpu,
                vec![],
                Some(at("2026-12-11 09:05:44", 52)),
                None,
                "no offline block",
            ),
            block(
                "DB130",
                Verdict::OnlyCpu,
                vec![],
                Some(at("2026-12-11 09:06:10", 128)),
                None,
                "no offline block",
            ),
            block(
                "DB90",
                Verdict::OnlyOffline,
                vec![],
                None,
                Some(off("2026-12-10 12:17:03", 36)),
                "no CPU block",
            ),
        ],
    }
}

/// The made-up upload comparison: the shared window with the upload origin (`[Offline
/// project | upload upl_PLC1]`), a differing code block, a DB values row, a layout difference
/// and the one-sided rows.
fn sample_upload_online() -> Report {
    let at = |when: &str, size: u32| Cpu {
        modified: Some(when.into()),
        size: Some(size),
        language: None,
    };
    let off = |when: &str, size: u32| Offline {
        modified: Some(when.into()),
        size: Some(size),
    };
    let db_hints = RestoreHints {
        in_project: true,
        db: true,
        ..RestoreHints::default()
    };
    Report {
        listed: None,
        cpu_project: Some(r"C:\S7Proj\plant".into()),
        program: Some("S7 Program".into()),
        module_state: None,
        counts: Default::default(),
        stale_offline_columns: vec![],
        upload: None,
        upload_compared: Some(Box::new(s7daemon::desktop::online_diff::UploadCompared {
            name: "upl_PLC1".into(),
            path: r"D:\S7Case\upl_PLC1".into(),
            folder: "00000002".into(),
            project_path: r"C:\S7Proj\plant".into(),
            project_program: "S7 Program".into(),
            project_parent: "CPU 1".into(),
            program: "S7 Program".into(),
            parent: "CPU 1".into(),
            oldest: Some("2024-05-18 12:00:00".into()),
            newest: Some("2024-05-18 12:00:00".into()),
            udt_only_offline: 3,
        })),
        blocks: vec![
            Block {
                block: "DB1".into(),
                verdict: Verdict::Equal,
                fields: vec![],
                cpu: Some(at("2024-05-18 12:00:00", 44)),
                offline: Some(off("2024-05-18 12:00:00", 44)),
                step7: String::new(),
                notes: vec![],
                restore: RestoreHints::default(),
                source: SourceInfo::default(),
                positional: None,
            },
            Block {
                block: "FC12".into(),
                verdict: Verdict::Differs,
                fields: vec![Field::Code, Field::Interface, Field::LocalData],
                cpu: Some(at("2024-05-18 12:00:00", 48)),
                offline: Some(off("2026-12-10 12:17:03", 40)),
                step7: String::new(),
                notes: vec!["SSBPART-pad: 2".into()],
                restore: RestoreHints::default(),
                source: SourceInfo::default(),
                positional: None,
            },
            Block {
                block: "DB10".into(),
                verdict: Verdict::Values,
                fields: vec![Field::Values],
                cpu: Some(at("2024-05-18 12:00:00", 80)),
                offline: Some(off("2026-12-10 12:17:03", 80)),
                step7: String::new(),
                notes: vec![],
                restore: db_hints.clone(),
                source: SourceInfo::default(),
                positional: None,
            },
            Block {
                block: "DB20".into(),
                verdict: Verdict::Differs,
                fields: vec![Field::Layout, Field::Values],
                cpu: Some(at("2024-05-18 12:00:00", 84)),
                offline: Some(off("2026-12-10 12:17:03", 80)),
                step7: String::new(),
                notes: vec![],
                restore: db_hints,
                source: SourceInfo::default(),
                positional: None,
            },
            Block {
                block: "FB3".into(),
                verdict: Verdict::OnlyCpu,
                fields: vec![],
                cpu: Some(at("2024-05-18 12:00:00", 60)),
                offline: None,
                step7: String::new(),
                notes: vec!["possibly renumbered: FB33".into()],
                restore: RestoreHints::default(),
                source: SourceInfo::default(),
                positional: None,
            },
            Block {
                block: "DB90".into(),
                verdict: Verdict::OnlyOffline,
                fields: vec![],
                cpu: None,
                offline: Some(off("2026-12-10 12:17:03", 36)),
                step7: String::new(),
                notes: vec![],
                restore: RestoreHints::default(),
                source: SourceInfo::default(),
                positional: None,
            },
        ],
    }
}

/// Made-up project and CPU texts for the online diff pane: one changed instruction whose long
/// comment differs in a few chars (shown with the inner highlight), and an added line.
fn sample_block_diff() -> BlockTexts {
    BlockTexts {
        project: "FUNCTION_BLOCK FB 20\nTITLE =Valve\nVERSION : 0.1\n\nVAR_INPUT\n  open : BOOL ;\nEND_VAR\nBEGIN\nNETWORK\nTITLE =\n      A     #open;\n      =     Q     4.0;\n      A     M    10.3; // Valve feedback from the old plant\n      A     M    10.1; // Enable output when the pressure and temperature checks have passed and the valve is in position 1 (0-22%)\n      =     Q     4.1;\nEND_FUNCTION_BLOCK\n".into(),
        cpu: "FUNCTION_BLOCK FB 20\nTITLE =Valve\nVERSION : 0.1\n\nVAR_INPUT\n  open : BOOL ;\nEND_VAR\nBEGIN\nNETWORK\nTITLE =\n      A     #open;\n      =     Q     4.0;\n      A     M    10.3; // Valve feedback from the new plant\n      A     M    10.2; // Enable output when the pressure and temperature checks have passed and the valve is in position 2 (0-21%)\n      =     Q     4.1;\n      S     M    10.0;\nEND_FUNCTION_BLOCK\n".into(),
        initial_values_missing: false,
        names_from_offline: true,
        names_interface_differs: false,
    }
}

/// Made-up CPU DB structure (no actual `BEGIN` values; initial values unavailable).
fn sample_db_diff() -> BlockTexts {
    BlockTexts {
        project: String::new(),
        cpu: "DATA_BLOCK DB 130\nTITLE =\nVERSION : 0.0\n\n FB 130\nVAR_INPUT\n  IN0 : WORD ;\t\n  IN1 : BOOL ;\t\nEND_VAR\nVAR\n  STAT2 : ARRAY  [1 .. 2 ] OF INT ;\t\nEND_VAR\nEND_DATA_BLOCK\n".into(),
        initial_values_missing: true,
        names_from_offline: false,
        names_interface_differs: true,
    }
}

/// Made-up old-name list of DB130 for the demo: 36 rows (32 sure, 4 unsure),
/// synthetic names, comments and reasons; with the 32 sure ticked, 14 of the
/// 46 positional names stay.
fn sample_take_list() -> TakeList {
    let member = |i: usize, sure: bool| TakeName {
        var: format!("STAT{i}"),
        old: if sure {
            format!("OldName{i}")
        } else {
            format!("OldUnsure{i}")
        },
        old_path: if sure {
            format!("OldName{i}")
        } else {
            format!("OldUnsure{i}")
        },
        ty: "INT".into(),
        size: 2,
        byte: i * 2,
        bit: 0,
        address: format!("DBW{}", i * 2),
        comment: (sure && i.is_multiple_of(6)).then(|| format!("synthetic comment {i}")),
        left: true,
        sure,
        reason: (!sure).then(|| "at member 14: Spare against STAT32".into()),
    };
    let members: Vec<TakeName> = (0..36).map(|i| member(i, i < 32)).collect();
    TakeList {
        block: "DB130".into(),
        folder: "00000001".into(),
        backup: r"C:\Temp\backup-1-DB130".into(),
        text_hash: "3f7a9c21d4e8b6057a1c2d3e4f5061728394a5b6c7d8e9f0011223344556677".into(),
        sure: 32,
        unsure: 4,
        left: DB130_POSITIONAL,
        members,
        callers: vec![TakeCaller {
            block: Some("FB20".into()),
            edit: Some(3),
            file: None,
            line: 12,
            path: "STAT17".into(),
            text: "DB130.STAT17 := 0;".into(),
        }],
        first_difference: Some(
            "Records.Entry: at member 14: Spare @ byte 42 (STRUCT) against STAT32 @ byte 42 (INT)"
                .into(),
        ),
        reason: None,
        sync_only: false,
    }
}

/// The made-up STEP 7 against disk comparison: shared window's STEP 7 origin.
fn sample_step7_online() -> Report {
    Report {
        listed: None,
        cpu_project: None,
        program: None,
        module_state: None,
        counts: Default::default(),
        stale_offline_columns: vec![],
        upload: None,
        upload_compared: None,
        blocks: vec![
            compare_block("FC12", "disk", "changed on disk"),
            compare_block("FB20", "step7", "deleted on disk"),
            compare_block("FC77", "step7", "new in STEP 7"),
            compare_block("DB90", "disk", "new on disk"),
            compare_block("FC40", "error", "not read: timeout"),
        ],
    }
}

/// The online-diff window on made-up data. With `S7DAEMON_DEMO_STEP7=1` it shows the
/// STEP 7 against disk origin of the shared comparison window; with
/// `S7DAEMON_DEMO_UPLOAD=1` the upload origin.
fn run_online() -> Result<(), String> {
    let upload = std::env::var_os("S7DAEMON_DEMO_UPLOAD").is_some();
    let step7 = !upload && std::env::var_os("S7DAEMON_DEMO_STEP7").is_some();
    let origin = if upload {
        Origin::Upload
    } else if step7 {
        Origin::Step7
    } else {
        Origin::Cpu
    };
    let failed = Rc::new(RefCell::new(None));
    let failed_in = failed.clone();
    application().run(move |cx| {
        gpui_kit::init(cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::centered(
                size(px(online_diff::WIDTH), px(online_diff::HEIGHT)),
                cx,
            )),
            titlebar: Some(TitlebarOptions {
                title: Some(format!("s7daemon: {} — plant", origin.title()).into()),
                ..Default::default()
            }),
            ..Default::default()
        };
        let opened = cx.open_window(options, |window, cx| {
            let view = cx.new(|cx| {
                let mut v = OnlineDiffView::new(Rc::new(Print), true, true, std::env::var_os("S7DAEMON_DEMO_COMMENTS").is_none(), cx);
                if upload {
                    v.update_from(
                        "plant".into(),
                        Origin::Upload,
                        State::Connected(sample_upload_online()),
                    );
                    v.seed_diff("FC12", sample_block_diff());
                } else if step7 {
                    v.update_from("plant".into(), Origin::Step7, State::Connected(sample_step7_online()));
                    v.seed_diff("FC12", sample_block_diff());
                } else {
                    v.update("plant".into(), State::Connected(sample_online()));
                    v.seed_diff("FB20", sample_block_diff());
                    v.seed_diff("DB130", sample_db_diff());
                }
                match std::env::var("S7DAEMON_DEMO_TAKE").as_deref() {
                    Ok("list") | Ok("partial") => {
                        v.select_named("DB130");
                        v.apply_restore(
                            "plant",
                            "DB130",
                            RestoreState::NameList {
                                list: sample_take_list(),
                            },
                        );
                        if std::env::var("S7DAEMON_DEMO_TAKE").as_deref() == Ok("partial") {
                            v.untick_take("STAT0");
                            v.untick_take("STAT1");
                        }
                    }
                    Ok("result") => {
                        v.select_named("DB130");
                        v.apply_restore(
                            "plant",
                            "DB130",
                            RestoreState::NameWritten(NameWriteOutcome {
                                block: "DB130".into(),
                                summary: "32 names written as edit #2 (14 left); name the rest with `sclbench edit`"
                                    .into(),
                                warnings: vec![
                                    "comment left out (cp1252): STAT0: degree sign".into(),
                                    "other sources still name positional members".into(),
                                ],
                                error: false,
                                left: Some(14),
                                backup: Some(r"C:\Temp\backup-1-DB130".into()),
                                edit: Some(2),
                                names_taken: 32,
                                sync_file_updated: Some(true),
                            }),
                        );
                    }
                    _ => {}
                }
                v
            });
            let focus = view.read(cx).focus_handle().clone();
            window.focus(&focus, cx);
            view
        });
        if let Err(e) = opened {
            *failed_in.borrow_mut() = Some(format!("window not made: {e:#}"));
            cx.quit();
        }
    });
    failed.take().map_or(Ok(()), Err)
}

/// A made-up `sclbench.exe` for the demo: `hmi list --json` and `hmi add --json` read and
/// write two made-up panels in a state file, `export` does nothing; a file named `broken`
/// is refused, as a bad backup is.
#[cfg(unix)]
fn fake_sclbench() -> Result<PathBuf, String> {
    use std::os::unix::fs::PermissionsExt;
    let dir = std::env::temp_dir().join("s7daemon-demo-sclbench");
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let panels = dir.join("panels.txt");
    std::fs::write(
        &panels,
        "line1|PanelOne|2026-12-12\nline2|PanelTwo|2026-12-18\n",
    )
    .map_err(|e| format!("{}: {e}", panels.display()))?;
    let _ = std::fs::remove_file(dir.join("io.txt"));
    let _ = std::fs::remove_file(dir.join("docs.txt"));
    let exe = dir.join("sclbench");
    let script = r##"#!/bin/sh
dir=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
case "$1" in
  export)
    exit 0
    ;;
  status)
    printf '{"originals":['
    if [ -f "$dir/io.txt" ]; then
      printf '{"kind":"io-list","name":"io.csv","bytes":120,"at":"2026-12-19T00:00:00Z"}'
    fi
    printf '],"documents":['
    if [ -f "$dir/docs.txt" ]; then
      printf '{"name":"manual.txt","bytes":90,"encoding":"utf-8","lines":3}'
    fi
    printf ']}\n'
    ;;
  io)
    touch "$dir/io.txt"
    printf '{"file":"io.csv","rows":3,"counts":{"proposed":2,"already":0,"name_needed":0,"blank":0,"conflicts":0,"duplicates":0,"skipped":0,"truncated":0},"blocks_left_out":0}\n'
    ;;
  docs)
    touch "$dir/docs.txt"
    printf '{"added":1,"replaced":0,"already":0,"refused":0,"lines":[{"file":"manual.txt","name":"manual.txt","action":"kept","detail":"#1","bytes":90,"encoding":"utf-8","lines":3}]}\n'
    ;;
  names-from)
    printf '{"dry_run":false,"names":4,"counts":{"blocks":2,"proposed":4,"already":0,"refused":0,"skipped":0},"blocks":[]}\n'
    ;;
  hmi)
    case "$2" in
      list)
        printf '{"panels":['
        first=1
        while IFS='|' read -r name device date; do
          [ -z "$name" ] && continue
          [ "$first" = 0 ] && printf ','
          first=0
          printf '{"name":"%s","device":"%s","imported_at":"%s"}' "$name" "$device" "$date"
        done < "$dir/panels.txt"
        printf ']}\n'
        ;;
      add)
        sclb=$4
        file=$5
        name=$7
        if [ -e "$dir/slow" ]; then sleep 5; fi
        case "$(basename -- "$file")" in
          *broken*)
            printf 'not a WinCC flexible PDATA.FWX file (expected magic ef be 0c 00); a .psb panel project is not a PDATA.FWX\n' >&2
            exit 1
            ;;
        esac
        if grep -q "^$name|" "$dir/panels.txt"; then
          printf '%s holds an hmi panel named %s; pass --replace to replace it\n' "$sclb" "$name" >&2
          exit 1
        fi
        printf '%s|PanelThree|2026-12-19\n' "$name" >> "$dir/panels.txt"
        printf '{"kept":1,"replaced":0,"panels":[{"action":"kept","name":"%s","file":"%s","bytes":20480,"device":"PanelThree","tags":12,"connections":2}],"notice":""}\n' "$name" "$file"
        ;;
      *)
        exit 1
        ;;
    esac
    ;;
  *)
    exit 1
    ;;
esac
"##;
    std::fs::write(&exe, script).map_err(|e| format!("{}: {e}", exe.display()))?;
    let mut perms = std::fs::metadata(&exe)
        .map_err(|e| format!("{}: {e}", exe.display()))?
        .permissions();
    perms.set_mode(0o755);
    std::fs::set_permissions(&exe, perms).map_err(|e| format!("{}: {e}", exe.display()))?;
    Ok(exe)
}

#[cfg(not(unix))]
fn fake_sclbench() -> Result<PathBuf, String> {
    Err("the demo's fake sclbench is a shell script".into())
}

/// For the demo's `A`: no system dialog off Windows, two made-up files back — one good,
/// one bad, as a bad backup is reported and the good one still added.
pub fn pick_panels(
    _owner: usize,
    _initial_dir: Option<&std::path::Path>,
) -> Result<Vec<PathBuf>, String> {
    let dir = std::env::temp_dir().join("s7daemon-demo-backups");
    Ok(vec![dir.join("line3.psb"), dir.join("broken.fwx")])
}

pub fn pick_io(
    _owner: usize,
    _initial_dir: Option<&std::path::Path>,
) -> Result<Vec<PathBuf>, String> {
    let dir = std::env::temp_dir().join("s7daemon-demo-io");
    Ok(vec![dir.join("io.csv")])
}

pub fn pick_documents(
    _owner: usize,
    _initial_dir: Option<&std::path::Path>,
) -> Result<Vec<PathBuf>, String> {
    let dir = std::env::temp_dir().join("s7daemon-demo-docs");
    Ok(vec![dir.join("manual.txt")])
}

pub fn pick_offline(_owner: usize) -> Result<Vec<PathBuf>, String> {
    let dir = std::env::temp_dir().join("s7daemon-demo-offline");
    Ok(vec![dir.join("offline.sclb")])
}

pub fn pick_upload(
    _owner: usize,
    _initial: Option<&std::path::Path>,
) -> Result<Vec<PathBuf>, String> {
    let dir = std::env::temp_dir()
        .join("s7daemon-demo-upload")
        .join("upl_PLC1");
    let _ = std::fs::create_dir_all(&dir);
    let s7p = dir.join("upl_PLC1.s7p");
    let _ = std::fs::write(&s7p, b"demo");
    Ok(vec![s7p])
}

pub fn pick_tia_order(
    _owner: usize,
    _initial: Option<&std::path::Path>,
) -> Result<Vec<PathBuf>, String> {
    let dir = std::env::temp_dir().join("s7daemon-demo-tia-build");
    let _ = std::fs::create_dir_all(&dir);
    let order = dir.join("tia-order.txt");
    let _ = std::fs::write(&order, b"FC1\tFC1.scl\n");
    Ok(vec![order])
}

/// A run of 2 on 446 blocks, about ten seconds.
fn made_up_run() -> Live {
    let live = Live::new("STEP 7 → Disk of plant");
    let meter = live.meter.clone();
    std::thread::spawn(move || {
        let _run = progress::attach(meter);
        progress::phase(Phase::Snapshot);
        std::thread::sleep(Duration::from_secs(1));
        for done in 0..=446 {
            progress::step(Phase::Generate, Some(done), 446);
            std::thread::sleep(Duration::from_millis(18));
        }
        progress::phase(Phase::Git);
        std::thread::sleep(Duration::from_secs(1));
    });
    live
}

fn run_tia() -> Result<(), String> {
    use s7daemon::desktop::menu::TiaMenuState;
    let mode = std::env::var("S7DAEMON_DEMO_TIA").unwrap_or_else(|_| "ready".into());
    let (state, busy, live) = match mode.as_str() {
        "running" => (
            TiaMenuState::Ready {
                project: "DemoPlant".into(),
                project_path: r"C:\TiaProj\DemoPlant\DemoPlant.ap18".into(),
                sync_dir: r"C:\TiaProj\DemoPlant-s7sync".into(),
                sync_exists: true,
                pid: 4242,
                note: Some("TIA Portal asks for permission: answer Yes there".into()),
            },
            Busy {
                running: Some("Export to disk: DemoPlant".into()),
                ..Busy::default()
            },
            None,
        ),
        "result" => (
            TiaMenuState::Ready {
                project: "DemoPlant".into(),
                project_path: r"C:\TiaProj\DemoPlant\DemoPlant.ap18".into(),
                sync_dir: r"C:\TiaProj\DemoPlant-s7sync".into(),
                sync_exists: true,
                pid: 4242,
                note: Some("+3 ~1 -0, 126 unchanged, 2 restored; protected: FB9".into()),
            },
            Busy::default(),
            None::<Live>,
        ),
        "disabled" | "no-project" => (
            TiaMenuState::Disabled {
                project: None,
                reason: "no project is open in TIA Portal".into(),
                pid: Some(4242),
            },
            Busy::default(),
            None,
        ),
        "confirm" => (
            TiaMenuState::Create {
                pid: 4242,
                build_dir: r"C:\Builds\line1\00000001".into(),
                block_count: 136,
                device: Some("6ES7 315-2EH14-0AB0/V3.2".into()),
                device_file: r"C:\Builds\line1\00000001\tia-device.txt".into(),
                target_dir: r"C:\Builds\line1\line1-tia".into(),
                note: None,
            },
            Busy::default(),
            None,
        ),
        "confirm-long" => (
            TiaMenuState::Create {
                pid: 4242,
                build_dir: r"C:\S7Proj\sclb\builds\plant_north\line1\00000001".into(),
                block_count: 550,
                device: Some("6ES7 315-2EH14-0AB0/V3.2".into()),
                device_file: r"C:\S7Proj\sclb\builds\plant_north\line1\00000001\tia-device.txt".into(),
                target_dir: r"C:\S7Proj\sclb\projects\production_archive\plant_north\packaging_line1\packaging_line1-tia-2".into(),
                note: None,
            },
            Busy::default(),
            None,
        ),
        "no-cpu" => (
            TiaMenuState::Create {
                pid: 4242,
                build_dir: r"C:\Builds\line1\00000001".into(),
                block_count: 136,
                device: None,
                device_file: r"C:\Builds\line1\00000001\tia-device.txt".into(),
                target_dir: r"C:\Builds\line1\line1-tia".into(),
                note: None,
            },
            Busy::default(),
            None,
        ),
        "create-running" => (
            TiaMenuState::Create {
                pid: 4242,
                build_dir: r"C:\Builds\line1\00000001".into(),
                block_count: 136,
                device: Some("6ES7 315-2EH14-0AB0/V3.2".into()),
                device_file: r"C:\Builds\line1\00000001\tia-device.txt".into(),
                target_dir: r"C:\Builds\line1\line1-tia".into(),
                note: Some("TIA Portal asks for permission: answer Yes there".into()),
            },
            Busy {
                running: Some("import 42/136: FB205".into()),
                ..Busy::default()
            },
            None,
        ),
        _ => (
            TiaMenuState::Ready {
                project: "DemoPlant".into(),
                project_path: r"C:\TiaProj\DemoPlant\DemoPlant.ap18".into(),
                sync_dir: r"C:\TiaProj\DemoPlant-s7sync".into(),
                sync_exists: false,
                pid: 4242,
                note: None,
            },
            Busy::default(),
            None,
        ),
    };
    let failed = Rc::new(RefCell::new(None));
    let failed_in = failed.clone();
    application().run(move |cx| {
        gpui_kit::init(cx);
        let (pages, first) = quick::tia_pages(&state, &busy);
        let settings = quick::Settings {
            ini: r"C:\S7Proj\bin\s7daemon.ini".into(),
            config: Default::default(),
            hotkey_problem: None,
            reloaded: None,
            sclbench: Ok(PathBuf::from("sclbench")),
        };
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::centered(size(px(popup::WIDTH), px(340.)), cx)),
            ..Default::default()
        };
        let opened = cx.open_window(options, move |window, cx| {
            let view = cx.new(|cx| {
                let mut p = Popup::new(Rc::new(Print), cx);
                p.fill(pages, first, &settings);
                if let Some(live) = live {
                    p.follow(Some(live), cx);
                }
                p
            });
            let focus = view.read(cx).focus_handle().clone();
            window.focus(&focus, cx);
            let height = view.read(cx).height();
            crate::resize(window, height, cx);
            view
        });
        if let Err(e) = opened {
            *failed_in.borrow_mut() = Some(format!("window not made: {e:#}"));
            cx.quit();
        }
    });
    failed.take().map_or(Ok(()), Err)
}

pub fn run() -> Result<(), String> {
    match std::env::args().nth(1).as_deref() {
        Some("conflicts") => return run_conflicts(),
        Some("online") => return run_online(),
        Some("tia") => return run_tia(),
        _ => {}
    }
    let failed = Rc::new(RefCell::new(None));
    let failed_in = failed.clone();
    application().run(move |cx| {
        gpui_kit::init(cx);
        let idle = std::env::var_os("S7DAEMON_DEMO_IDLE").is_some();
        let live = (!idle).then(made_up_run);
        let busy = match &live {
            Some(live) => Busy {
                running: Some(live.what.clone()),
                ..Busy::default()
            },
            None => Busy::default(),
        };
        let (pages, first) = quick::pages(&[demo_info()], Some(0), &busy, true);
        let meter = live.as_ref().map(|live| live.meter.clone());
        let sclbench = fake_sclbench().unwrap_or_else(|why| {
            eprintln!("demo sclbench: {why}");
            PathBuf::from("sclbench")
        });
        let settings = quick::Settings {
            ini: r"C:\S7Proj\bin\s7daemon.ini".into(),
            config: Default::default(),
            hotkey_problem: None,
            reloaded: None,
            sclbench: Ok(sclbench),
        };
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::centered(size(px(popup::WIDTH), px(560.)), cx)),
            ..Default::default()
        };
        let opened = cx.open_window(options, move |window, cx| {
            let view = cx.new(|cx| {
                let mut p = Popup::new(Rc::new(Print), cx);
                p.fill(pages, first, &settings);
                if let Some(live) = live {
                    p.follow(Some(live), cx);
                }
                p
            });
            let weak = view.downgrade();
            let settings = settings.clone();
            if let Some(meter) = meter {
                let weak = weak.clone();
                let settings = settings.clone();
                window
                    .spawn(cx, async move |cx| {
                        while !meter.is_finished() {
                            cx.background_executor()
                                .timer(Duration::from_millis(250))
                                .await;
                        }
                        let (idle, first) =
                            quick::pages(&[demo_info()], Some(0), &Busy::default(), true);
                        let _ = weak.update(cx, |p, cx| {
                            p.refresh(idle, first, &settings);
                            cx.notify();
                        });
                    })
                    .detach();
            }
            if let Some(ms) = std::env::var("S7DAEMON_DEMO_REFILL_MS")
                .ok()
                .and_then(|v| v.parse::<u64>().ok())
            {
                let weak = weak.clone();
                let settings = settings.clone();
                window
                    .spawn(cx, async move |cx| {
                        cx.background_executor()
                            .timer(Duration::from_millis(ms))
                            .await;
                        let (pages, first) =
                            quick::pages(&[demo_info()], Some(0), &Busy::default(), true);
                        let _ = weak.update(cx, |p, cx| {
                            p.fill(pages, first, &settings);
                            cx.notify();
                        });
                    })
                    .detach();
            }
            let focus = view.read(cx).focus_handle().clone();
            window.focus(&focus, cx);
            let height = view.read(cx).height();
            crate::resize(window, height, cx);
            view
        });
        if let Err(e) = opened {
            *failed_in.borrow_mut() = Some(format!("window not made: {e:#}"));
            cx.quit();
        }
    });
    failed.take().map_or(Ok(()), Err)
}
