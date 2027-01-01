#[cfg(unix)]
use crate::step7::tia::client::TiaClient;
use crate::step7::tia::protocol::{
    BlockEntry, ExportOutcome, Hello, PROTOCOL, ProcessInfo, ProgramInfo, TiaError,
};
use crate::step7::tia::select::pick_process;
#[cfg(unix)]
use std::fs;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
#[cfg(unix)]
use std::path::PathBuf;

#[cfg(unix)]
fn fake_script(name: &str, body: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("s7tia-client-test-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let p = dir.join("fake-s7tia.sh");
    // dash's own `echo` reads `\\` as an escape and would break the JSON lines.
    let echo = r#"echo() { printf '%s\n' "$*"; }"#;
    fs::write(&p, format!("#!/bin/sh\n{echo}\n{body}\n")).unwrap();
    let mut perms = fs::metadata(&p).unwrap().permissions();
    perms.set_mode(0o755);
    fs::set_permissions(&p, perms).unwrap();
    p
}

#[test]
fn protocol_round_trip_with_real_shaped_lines() {
    let hello: Hello = serde_json::from_str(
        r#"{"protocol":2,"version":"0.2.0","pointer_bits":64,"openness":[{"version":"V18","path":"C:\\Program Files\\Siemens\\Automation\\Portal V18\\PublicAPI\\V18"}],"warnings":[]}"#,
    )
    .unwrap();
    assert_eq!(hello.protocol, PROTOCOL);
    assert_eq!(hello.openness[0].version, "V18");

    let proc_info: ProcessInfo = serde_json::from_str(
        r#"{"pid":1234,"project_path":"C:\\Proj\\Demo\\Demo.ap18","mode":"WithUserInterface"}"#,
    )
    .unwrap();
    assert_eq!(proc_info.pid, 1234);

    let prog: ProgramInfo = serde_json::from_str(
        r#"{"id":"Demo/Station/PLC1#0","name":"PLC1","order_number":"6ES7 315-2EH14-0AB0","firmware":"V3.2","family":"S7-300"}"#,
    )
    .unwrap();
    assert_eq!(prog.family, "S7-300");

    let blk: BlockEntry = serde_json::from_str(
        r#"{"name":"FC1","kind":"FC","number":1,"language":"SCL","folder":"App","consistent":true,"know_how":false,"modified":"2026-12-30T12:00:00","code_modified":"2026-12-30T12:00:00"}"#,
    )
    .unwrap();
    assert_eq!(blk.name, "FC1");

    let out: ExportOutcome = serde_json::from_str(
        r#"{"name":"FB2","kind":"FB","error":"know-how protected","know_how":true}"#,
    )
    .unwrap();
    assert!(out.know_how);
}

#[test]
fn pick_process_rules() {
    let empty: Vec<ProcessInfo> = vec![];
    assert_eq!(pick_process(&empty, None), Err(TiaError::NoTiaRunning));

    let no_proj = vec![ProcessInfo {
        pid: 10,
        project_path: "".into(),
        mode: "WithUserInterface".into(),
    }];
    assert_eq!(pick_process(&no_proj, None), Err(TiaError::NoProjectOpen));
    assert_eq!(
        pick_process(&no_proj, Some(10)),
        Err(TiaError::NoProjectOpen)
    );

    let one = vec![ProcessInfo {
        pid: 20,
        project_path: r"C:\Proj\One.ap18".into(),
        mode: "WithUserInterface".into(),
    }];
    assert_eq!(pick_process(&one, None).unwrap().pid, 20);
    assert_eq!(pick_process(&one, Some(20)).unwrap().pid, 20);
    assert!(matches!(
        pick_process(&one, Some(99)),
        Err(TiaError::Other(_))
    ));

    let many = vec![
        ProcessInfo {
            pid: 20,
            project_path: r"C:\Proj\One.ap18".into(),
            mode: "WithUserInterface".into(),
        },
        ProcessInfo {
            pid: 30,
            project_path: r"C:\Proj\Two.ap18".into(),
            mode: "WithUserInterface".into(),
        },
    ];
    let err = pick_process(&many, None).unwrap_err();
    assert!(err.to_string().contains("20") && err.to_string().contains("30"));
    assert_eq!(pick_process(&many, Some(30)).unwrap().pid, 30);
}

#[cfg(unix)]
#[test]
fn fake_child_progress_refusal_broken_and_eof() {
    let script = fake_script(
        "ok",
        r#"
read -r line
echo '{"id":1,"ok":{"protocol":2,"version":"0.2.0","pointer_bits":64,"openness":[],"warnings":[]}}'
read -r line
echo '{"id":2,"err":"permission refused: user declined"}'
read -r line
echo '{"id":3,"progress":{"phase":"generate","done":1,"total":2,"item":"FC1"}}'
echo '{"id":3,"progress":{"phase":"generate","done":2,"total":2,"item":"FB2"}}'
echo '{"id":3,"ok":[{"name":"FC1","kind":"FC","ok":"C:\\out\\FC1.scl"},{"name":"FB2","kind":"FB","error":"know-how protected","know_how":true}]}'
read -r line
echo '{not valid json'
read -r line
exit 0
"#,
    );
    let mut client =
        TiaClient::spawn(std::path::Path::new("/bin/sh"), &[script.to_str().unwrap()]).unwrap();

    let err = client.attach(123).unwrap_err();
    assert!(matches!(err, TiaError::PermissionRefused(_)), "got {err:?}");

    let mut seen = Vec::new();
    let res = client
        .export("PLC1", &["FC1".into(), "FB2".into()], r"C:\out", &mut |p| {
            seen.push((p.done, p.total, p.item.clone()));
        })
        .unwrap();
    assert_eq!(seen.len(), 2);
    assert_eq!(res.len(), 2);
    assert!(res[1].know_how);

    let broken = client.programs().unwrap_err();
    assert!(broken.to_string().contains("bad JSON"), "got {broken:?}");

    let eof = client.processes().unwrap_err();
    assert!(
        eof.to_string().contains("ended without replying"),
        "got {eof:?}"
    );

    let _ = fs::remove_dir_all(script.parent().unwrap());
}

#[test]
fn cli_usage_errors_exit_2() {
    use crate::step7::tia::cli::{self, parse_sub_args};
    for bad in [
        vec![],
        vec!["bogus".into()],
        vec!["list".into(), "--unknown".into()],
        vec!["export".into()],
        vec!["blocks".into(), "--pid".into(), "abc".into()],
        vec!["sync".into(), "--pid".into()],
    ] {
        assert!(
            parse_sub_args(&bad).is_err(),
            "expected usage err for {bad:?}"
        );
        assert_eq!(cli::main(&bad), 2, "expected exit 2 for {bad:?}");
    }
    assert!(parse_sub_args(&["sync".into(), "--json".into()]).is_ok());
    let created = parse_sub_args(&[
        "create".into(),
        "--build".into(),
        "B".into(),
        "--into".into(),
        "O".into(),
        "--keep-numbers".into(),
    ])
    .unwrap();
    assert!(created.keep_numbers, "--keep-numbers turns the renames off");
    let with_names = parse_sub_args(&[
        "create".into(),
        "--build".into(),
        "B".into(),
        "--into".into(),
        "O".into(),
    ])
    .unwrap();
    assert!(!with_names.keep_numbers, "renames are on by default");
}

#[test]
fn create_cli_prints_rename_counts_and_refusals() {
    use crate::step7::tia::create::{graphic_text, rename_counts_line, rename_refusal_lines};
    use crate::step7::tia::protocol::{CreateResult, RenameOutcome};
    let res = CreateResult {
        renames: vec![
            RenameOutcome {
                block: "FC10".into(),
                name: "Start".into(),
                ok: true,
                error: None,
            },
            RenameOutcome {
                block: "FB5".into(),
                name: "Motor".into(),
                ok: false,
                error: Some("already exists in this CPU".into()),
            },
        ],
        ..CreateResult::default()
    };
    assert_eq!(
        rename_counts_line(&res).as_deref(),
        Some("1 blocks renamed, 1 kept their number")
    );
    let refusals = rename_refusal_lines(&res);
    assert_eq!(
        refusals,
        vec!["NAME REFUSED FB5 -> Motor: already exists in this CPU (block keeps its number name)"]
    );
    let blocks = vec![
        crate::step7::tia::create::GraphicBlock {
            name: "FC10".into(),
            language: crate::step7::tia::create::GraphicLanguage::Lad,
        },
        crate::step7::tia::create::GraphicBlock {
            name: "FB5".into(),
            language: crate::step7::tia::create::GraphicLanguage::Fbd,
        },
    ];
    let text = graphic_text(&blocks, "6ES7 315-2EH14-0AB0/V3.2", &res.renames).unwrap();
    assert!(text.contains("LAD (Start)"), "{text}");
    assert!(text.contains("FBD (FB5)"), "{text}");
    assert_eq!(
        rename_counts_line(&CreateResult::default()),
        None,
        "no name file, no rename line"
    );
}

#[test]
fn sync_plan_table() {
    use crate::step7::tia::sync_plan::{FileAction, PlanInput, plan};
    use std::collections::BTreeMap;

    let blk = |name: &str, know_how: bool| BlockEntry {
        name: name.into(),
        kind: "FC".into(),
        number: 1,
        language: "SCL".into(),
        folder: "".into(),
        consistent: true,
        know_how,
        modified: "".into(),
        code_modified: "".into(),
    };
    let mut exported = BTreeMap::new();
    exported.insert("Added.scl".into(), b"new".to_vec());
    exported.insert("Changed.scl".into(), b"v2".to_vec());
    exported.insert("Same.scl".into(), b"same".to_vec());
    exported.insert("Edited.scl".into(), b"tia".to_vec());

    let mut disk = BTreeMap::new();
    disk.insert("Changed.scl".into(), b"v1".to_vec());
    disk.insert("Same.scl".into(), b"same".to_vec());
    disk.insert("Edited.scl".into(), b"user".to_vec());
    disk.insert("Gone.scl".into(), b"old".to_vec());
    disk.insert("GoneEdited.scl".into(), b"user-kept".to_vec());
    disk.insert("Prot.scl".into(), b"prot-old".to_vec());
    disk.insert("Fail.scl".into(), b"fail-old".to_vec());

    let mut base = BTreeMap::new();
    base.insert("Changed.scl".into(), b"v1".to_vec());
    base.insert("Same.scl".into(), b"same".to_vec());
    base.insert("Edited.scl".into(), b"orig".to_vec());
    base.insert("Gone.scl".into(), b"old".to_vec());
    base.insert("GoneEdited.scl".into(), b"old".to_vec());
    base.insert("Prot.scl".into(), b"prot-old".to_vec());
    base.insert("Fail.scl".into(), b"fail-old".to_vec());

    let p = plan(&PlanInput {
        blocks: vec![
            blk("Added", false),
            blk("Changed", false),
            blk("Same", false),
            blk("Edited", false),
            blk("Prot", true),
            blk("Fail", false),
        ],
        outcomes: vec![
            ExportOutcome {
                name: "Prot".into(),
                kind: "FC".into(),
                ok: None,
                error: Some("know-how protected".into()),
                know_how: true,
            },
            ExportOutcome {
                name: "Fail".into(),
                kind: "FC".into(),
                ok: None,
                error: Some("compile failed".into()),
                know_how: false,
            },
        ],
        exported,
        disk,
        base,
    });

    assert_eq!(p.added, 1);
    assert_eq!(p.changed, 1);
    assert_eq!(p.unchanged, 1);
    assert_eq!(p.removed, 1);
    assert_eq!(p.protected, vec!["Prot"]);
    assert_eq!(p.failed, vec![("Fail".into(), "compile failed".into())]);
    assert_eq!(p.kept_edited, vec!["Edited.scl", "GoneEdited.scl"]);
    assert!(p.actions.contains(&FileAction::Remove {
        file: "Gone.scl".into()
    }));
    assert!(!p.actions.contains(&FileAction::Remove {
        file: "Prot.scl".into()
    }));
    assert!(!p.actions.contains(&FileAction::Remove {
        file: "Fail.scl".into()
    }));
    assert!(p.has_changes() && p.has_errors());
    assert_eq!(
        p.summary_line(),
        "1 added, 1 changed, 1 removed, 1 unchanged"
    );
    assert_eq!(
        p.kept_edited_lines(),
        vec![
            "Edited kept: edited on disk",
            "GoneEdited kept: edited on disk"
        ]
    );
    assert_eq!(
        crate::step7::tia::sync_plan::SyncPlan {
            unchanged: 130,
            ..Default::default()
        }
        .summary_line(),
        "no changes, 130 blocks"
    );
}

#[cfg(unix)]
#[test]
fn execute_sync_git_round_trip_and_guards() {
    use crate::step7::tia::sync::{execute_sync, sync_paths};
    use std::path::Path;

    let tmp_root = std::env::temp_dir().join(format!("tia-sync-test-{}", std::process::id()));
    let proj_dir = tmp_root.join("Demo");
    let proj_file = proj_dir.join("Demo.ap18");
    let _ = fs::remove_dir_all(&tmp_root);
    fs::create_dir_all(&proj_dir).unwrap();
    fs::write(&proj_file, b"").unwrap();
    let proj_str = proj_file.to_string_lossy().into_owned();

    let (pd, sr) = sync_paths(&proj_str).unwrap();
    assert_eq!(pd, proj_dir);
    assert_eq!(sr, tmp_root.join("Demo-s7sync"));

    let blocks = vec![BlockEntry {
        name: "FC1".into(),
        kind: "FC".into(),
        number: 1,
        language: "SCL".into(),
        folder: "".into(),
        consistent: true,
        know_how: false,
        modified: "".into(),
        code_modified: "".into(),
    }];

    // 1. First sync writes FC1.scl and commits
    let r1 = execute_sync(&proj_str, "PLC1", "git", &blocks, |scratch: &Path, _| {
        let dest = scratch.join("FC1.scl");
        fs::write(&dest, b"v1\n").unwrap();
        Ok(vec![ExportOutcome {
            name: "FC1".into(),
            kind: "FC".into(),
            ok: Some(dest.to_string_lossy().into_owned()),
            error: None,
            know_how: false,
        }])
    })
    .unwrap();
    assert!(r1.committed && r1.plan.added == 1);

    // 2. Second sync with identical text -> no commit
    let r2 = execute_sync(&proj_str, "PLC1", "git", &blocks, |scratch: &Path, _| {
        let dest = scratch.join("FC1.scl");
        fs::write(&dest, b"v1\n").unwrap();
        Ok(vec![ExportOutcome {
            name: "FC1".into(),
            kind: "FC".into(),
            ok: Some(dest.to_string_lossy().into_owned()),
            error: None,
            know_how: false,
        }])
    })
    .unwrap();
    assert!(!r2.committed && r2.plan.unchanged == 1);

    // 3. Export error leaves view untouched
    let err = execute_sync(&proj_str, "PLC1", "git", &blocks, |_, _| {
        Err("connection lost".into())
    })
    .unwrap_err();
    assert!(err.contains("connection lost"));
    assert_eq!(
        fs::read(sr.join("view/PLC1/Blocks/FC1.scl")).unwrap(),
        b"v1\n"
    );

    // 4. User edit on disk is never overwritten
    fs::write(sr.join("view/PLC1/Blocks/FC1.scl"), b"user edit\n").unwrap();
    let r4 = execute_sync(&proj_str, "PLC1", "git", &blocks, |scratch: &Path, _| {
        let dest = scratch.join("FC1.scl");
        fs::write(&dest, b"v2\n").unwrap();
        Ok(vec![ExportOutcome {
            name: "FC1".into(),
            kind: "FC".into(),
            ok: Some(dest.to_string_lossy().into_owned()),
            error: None,
            know_how: false,
        }])
    })
    .unwrap();
    assert!(!r4.committed && r4.plan.kept_edited == vec!["FC1.scl"]);
    assert_eq!(
        fs::read(sr.join("view/PLC1/Blocks/FC1.scl")).unwrap(),
        b"user edit\n"
    );

    // 5. Foreign non-sync folder refused before any change
    let other_dir = tmp_root.join("Other");
    let other_file = other_dir.join("Other.ap18");
    let other_sync = tmp_root.join("Other-s7sync");
    fs::create_dir_all(&other_dir).unwrap();
    fs::write(&other_file, b"").unwrap();
    fs::create_dir_all(&other_sync).unwrap();
    fs::write(other_sync.join("random.txt"), b"keep me").unwrap();
    let ferr = execute_sync(
        &other_file.to_string_lossy(),
        "PLC1",
        "git",
        &blocks,
        |_, _| Ok(vec![]),
    )
    .unwrap_err();
    assert!(ferr.contains("not an s7sync folder"), "got {ferr}");
    assert!(!other_sync.join(".git").exists());

    let _ = fs::remove_dir_all(&tmp_root);
}

#[cfg(unix)]
#[test]
fn review_fixes_all_six_cases() {
    use crate::git::Git;
    use crate::step7::tia::sync::execute_sync;
    use crate::step7::tia::sync_plan::{FileAction, PlanInput, plan};
    use std::collections::BTreeMap;
    use std::path::Path;

    // Item 2: safe-name mapping, no-outcome live block, duplicate _2, and extension switch
    let blk = |name: &str, know_how: bool| BlockEntry {
        name: name.into(),
        kind: "FC".into(),
        number: 1,
        language: "SCL".into(),
        folder: "".into(),
        consistent: true,
        know_how,
        modified: "".into(),
        code_modified: "".into(),
    };
    let mut exported = BTreeMap::new();
    exported.insert("FC3.scl".into(), b"scl".to_vec());
    exported.insert("FC4.scl".into(), b"interrupted".to_vec());
    exported.insert("FC5.scl".into(), b"same-in-head".to_vec());

    let mut disk = BTreeMap::new();
    disk.insert("Motor_1.scl".into(), b"safe-prot".to_vec());
    disk.insert("Motor_1_2.scl".into(), b"safe-dup".to_vec());
    disk.insert("NoOutcome.scl".into(), b"keep-me".to_vec());
    disk.insert("FC3.awl".into(), b"old-awl".to_vec());
    disk.insert("FC4.scl".into(), b"interrupted".to_vec());

    let mut base = BTreeMap::new();
    base.insert("Motor_1.scl".into(), b"safe-prot".to_vec());
    base.insert("Motor_1_2.scl".into(), b"safe-dup".to_vec());
    base.insert("NoOutcome.scl".into(), b"keep-me".to_vec());
    base.insert("FC3.awl".into(), b"old-awl".to_vec());
    base.insert("FC5.scl".into(), b"same-in-head".to_vec());

    let p = plan(&PlanInput {
        blocks: vec![
            blk("Motor/1", true),
            blk("Motor:1", true),
            blk("NoOutcome", false),
            blk("FC3", false),
            blk("FC4", false),
            blk("FC5", false),
        ],
        outcomes: vec![],
        exported,
        disk,
        base,
    });
    assert!(!p.actions.contains(&FileAction::Remove {
        file: "Motor_1.scl".into()
    }));
    assert!(!p.actions.contains(&FileAction::Remove {
        file: "Motor_1_2.scl".into()
    }));
    assert!(!p.actions.contains(&FileAction::Remove {
        file: "NoOutcome.scl".into()
    }));
    assert!(p.actions.contains(&FileAction::Remove {
        file: "FC3.awl".into()
    }));
    // Item 3: interrupted run stages existing file without calling it edited
    assert!(p.actions.contains(&FileAction::StageExisting {
        file: "FC4.scl".into()
    }));
    assert!(p.kept_edited.is_empty());
    // Item 6: missing on disk but in HEAD with same text -> restore, stage=false
    assert!(p.actions.contains(&FileAction::Write {
        file: "FC5.scl".into(),
        bytes: b"same-in-head".to_vec(),
        added: false,
        stage: false,
    }));

    // Real git test for items 1, 4, 5, 6
    let tmp_root = std::env::temp_dir().join(format!("tia-sync-review-{}", std::process::id()));
    let proj_dir = tmp_root.join("Proj");
    let proj_file = proj_dir.join("Proj.ap18");
    let _ = fs::remove_dir_all(&tmp_root);
    fs::create_dir_all(&proj_dir).unwrap();
    fs::write(&proj_file, b"").unwrap();
    let proj_str = proj_file.to_string_lossy().into_owned();
    let sync_root = tmp_root.join("Proj-s7sync");
    let u_name = "\u{0411}\u{043b}\u{043e}\u{043a}_1";
    let u_file = format!("{u_name}.scl");
    let blocks = vec![blk("FC1", false), blk("FC2", false), blk(u_name, false)];

    let write_all = |scratch: &Path, fc1: &[u8], fc2: &[u8]| {
        let mut outs = Vec::new();
        for (name, file, data) in [
            ("FC1", "FC1.scl", fc1),
            ("FC2", "FC2.scl", fc2),
            (u_name, u_file.as_str(), b"uni\n".as_slice()),
        ] {
            let dest = scratch.join(file);
            fs::write(&dest, data).unwrap();
            outs.push(ExportOutcome {
                name: name.into(),
                kind: "FC".into(),
                ok: Some(dest.to_string_lossy().into_owned()),
                error: None,
                know_how: false,
            });
        }
        Ok(outs)
    };

    // Seed initial commit
    let r0 = execute_sync(&proj_str, "PLC1", "git", &blocks, |s, _| {
        write_all(s, b"fc1-v1\n", b"fc2-v1\n")
    })
    .unwrap();
    assert!(r0.committed);

    // Item 4: non-ASCII file is recognized as unchanged via read_tree(-z)
    let r_same = execute_sync(&proj_str, "PLC1", "git", &blocks, |s, _| {
        write_all(s, b"fc1-v1\n", b"fc2-v1\n")
    })
    .unwrap();
    assert!(!r_same.committed && r_same.plan.unchanged == 3);

    // Item 1: user edits FC1.scl and stages staged.txt; FC2 changes in TIA twice
    let git = Git::new("git", &sync_root);
    fs::write(sync_root.join("view/PLC1/Blocks/FC1.scl"), b"user-edit\n").unwrap();
    fs::write(sync_root.join("staged.txt"), b"staged-by-user\n").unwrap();
    git.run(&["add", "staged.txt"]).unwrap();

    let r1 = execute_sync(&proj_str, "PLC1", "git", &blocks, |s, _| {
        write_all(s, b"fc1-tia-v2\n", b"fc2-v2\n")
    })
    .unwrap();
    assert!(r1.committed && r1.plan.kept_edited == vec!["FC1.scl"]);
    assert_eq!(
        fs::read(sync_root.join("view/PLC1/Blocks/FC1.scl")).unwrap(),
        b"user-edit\n"
    );
    let head_fc1 = git.run(&["show", "HEAD:view/PLC1/Blocks/FC1.scl"]).unwrap();
    assert_eq!(head_fc1, "fc1-v1\n");
    assert!(git.run(&["cat-file", "-e", "HEAD:staged.txt"]).is_err());

    let r2 = execute_sync(&proj_str, "PLC1", "git", &blocks, |s, _| {
        write_all(s, b"fc1-tia-v3\n", b"fc2-v3\n")
    })
    .unwrap();
    assert!(r2.committed && r2.plan.kept_edited == vec!["FC1.scl"]);
    assert_eq!(
        fs::read(sync_root.join("view/PLC1/Blocks/FC1.scl")).unwrap(),
        b"user-edit\n"
    );
    let head_fc1_2 = git.run(&["show", "HEAD:view/PLC1/Blocks/FC1.scl"]).unwrap();
    assert_eq!(head_fc1_2, "fc1-v1\n");
    assert!(git.run(&["cat-file", "-e", "HEAD:staged.txt"]).is_err());

    // Item 6: restore missing FC2.scl from TIA when HEAD already matches, no commit
    fs::remove_file(sync_root.join("view/PLC1/Blocks/FC2.scl")).unwrap();
    let r6 = execute_sync(&proj_str, "PLC1", "git", &blocks, |s, _| {
        write_all(s, b"fc1-tia-v3\n", b"fc2-v3\n")
    })
    .unwrap();
    assert!(!r6.committed && r6.plan.restored == 1);
    assert_eq!(
        fs::read(sync_root.join("view/PLC1/Blocks/FC2.scl")).unwrap(),
        b"fc2-v3\n"
    );

    let _ = fs::remove_dir_all(&tmp_root);
}

#[cfg(unix)]
#[test]
fn client_create_streams_progress_and_returns_result() {
    let dir = std::env::temp_dir().join(format!("s7daemon-tia-create-cli-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let script = dir.join("fake-s7tia.sh");
    let body = r#"#!/bin/sh
while IFS= read -r line; do
  case "$line" in
    *'"op":"hello"'*)
      printf '%s\n' '{"id":1,"ok":{"protocol":2,"version":"0.2.0","pointer_bits":64,"openness":[],"warnings":[]}}'
      ;;
    *'"op":"create"'*)
      case "$line" in *'"renames":[{"block":"FB205","name":"Motor"}]'*) ;; *) echo "rename missing in request: $line" >&2; exit 9;; esac
      printf '%s\n' '{"id":2,"progress":{"phase":"import","done":1,"total":2,"item":"FB205"}}'
      printf '%s\n' '{"id":2,"ok":{"project_path":"C:\\Work\\P\\P.ap18","compile_state":"Success","errors":0,"warnings":1,"messages":[],"blocks":[{"name":"FB205","ok":true},{"name":"DB221","ok":false,"error":"skipped: missing FB205"}],"renames":[{"block":"FB205","name":"Motor","ok":false,"error":"already exists in this CPU"}]}}'
      ;;
    *'"op":"quit"'*)
      printf '%s\n' '{"id":3,"ok":"bye"}'
      exit 0
      ;;
  esac
done
"#;
    fs::write(&script, body).unwrap();
    let mut client =
        TiaClient::spawn(std::path::Path::new("/bin/sh"), &[script.to_str().unwrap()]).unwrap();
    let files = vec![
        crate::step7::tia::protocol::CreateFileInput {
            name: "FB205".into(),
            path: "/tmp/FB205.awl".into(),
            needs: None,
        },
        crate::step7::tia::protocol::CreateFileInput {
            name: "DB221".into(),
            path: "/tmp/DB221.db".into(),
            needs: Some("FB205".into()),
        },
    ];
    let mut seen = Vec::new();
    let renames = vec![crate::step7::tia::protocol::BlockRename {
        block: "FB205".into(),
        name: "Motor".into(),
    }];
    let res = client
        .create_with_tags(
            "C:\\Work",
            "P",
            "6ES7 315-2EH14-0AB0/V3.2",
            &files,
            &[],
            &renames,
            &mut |p| {
                seen.push((p.done, p.total, p.item.clone().unwrap_or_default()));
            },
        )
        .unwrap();
    client.quit();
    assert_eq!(seen, vec![(1, 2, "FB205".to_string())]);
    assert_eq!(res.compile_state, "Success");
    assert_eq!(res.warnings, 1);
    assert_eq!(res.blocks.len(), 2);
    assert!(res.blocks[0].ok);
    assert!(!res.blocks[1].ok);
    assert_eq!(
        res.blocks[1].error.as_deref(),
        Some("skipped: missing FB205")
    );
    assert_eq!(res.renames.len(), 1);
    assert_eq!(res.renames[0].block, "FB205");
    assert_eq!(res.renames[0].name, "Motor");
    assert!(!res.renames[0].ok);
    assert_eq!(
        res.renames[0].error.as_deref(),
        Some("already exists in this CPU")
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn line_ends_are_no_edit_and_a_gone_numbered_block_is_removed() {
    use crate::step7::tia::sync_plan::{FileAction, PlanInput, plan};
    let map = |rows: &[(&str, &[u8])]| {
        rows.iter()
            .map(|(n, b)| (n.to_string(), b.to_vec()))
            .collect()
    };
    let block = |name: &str| -> BlockEntry {
        serde_json::from_str(&format!(r#"{{"name":"{name}"}}"#)).unwrap()
    };
    let p = plan(&PlanInput {
        blocks: vec![block("FC1"), block("FC2"), block("Motor")],
        outcomes: vec![],
        exported: map(&[
            ("FC1.scl", b"a\r\nb\r\n"),
            ("FC2.scl", b"new\r\n"),
            ("Motor.scl", b"m\r\n"),
        ]),
        disk: map(&[
            ("FC1.scl", b"a\r\nb\r\n"),
            ("FC2.scl", b"old\r\n"),
            ("Motor.scl", b"m\r\n"),
            ("Motor_2.scl", b"gone\r\n"),
        ]),
        base: map(&[
            ("FC1.scl", b"a\nb\n"),
            ("FC2.scl", b"old\n"),
            ("Motor.scl", b"m\n"),
            ("Motor_2.scl", b"gone\n"),
        ]),
    });
    assert_eq!((p.unchanged, p.changed, p.removed), (2, 1, 1));
    assert!(p.kept_edited.is_empty());
    assert!(p.actions.contains(&FileAction::Remove {
        file: "Motor_2.scl".into()
    }));
}

#[cfg(unix)]
#[test]
fn crlf_texts_sync_twice_and_leave_git_clean() {
    use crate::git::Git;
    use crate::step7::tia::sync::execute_sync;
    let root = std::env::temp_dir().join(format!("tia-sync-crlf-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let project = root.join("Proj");
    fs::create_dir_all(&project).unwrap();
    let path = project.join("Proj.ap18").to_string_lossy().into_owned();
    let block: BlockEntry = serde_json::from_str(r#"{"name":"FC1"}"#).unwrap();
    let git = Git::new("git", &root.join("Proj-s7sync"));
    for (text, committed) in [("a\r\n", true), ("a\r\n", false), ("b\r\n", true)] {
        let r = execute_sync(
            &path,
            "PLC1",
            "git",
            std::slice::from_ref(&block),
            |dir, _| {
                fs::write(dir.join("FC1.scl"), text).unwrap();
                Ok(vec![])
            },
        )
        .unwrap();
        assert_eq!(
            (r.committed, r.plan.kept_edited.len()),
            (committed, 0),
            "{text:?}"
        );
        assert_eq!(git.run(&["status", "--porcelain"]).unwrap(), "");
    }
    let _ = fs::remove_dir_all(&root);
}
