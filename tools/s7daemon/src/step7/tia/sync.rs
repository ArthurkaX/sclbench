//! Executor for `s7daemon-cli tia sync`: exports into `.git/s7sync/`, plans, applies, commits.

use crate::desktop::title::ProjectRef;
use crate::git::Git;
use crate::step7::tia::protocol::{BlockEntry, ExportOutcome, Progress};
use crate::step7::tia::sync_plan::{self, FileAction, PlanInput, SyncPlan};
use crate::sync::{self, BLOCKS_DIR, SETTINGS, SyncDir, VIEW};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

/// Compute `(project_dir, sync_dir)` for a TIA project path (`C:\Proj\Demo\Demo.ap18` or folder).
pub fn sync_paths(project_path: &str) -> Result<(PathBuf, PathBuf), String> {
    let p = Path::new(project_path);
    let project_dir = if p
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.to_ascii_lowercase().starts_with("ap"))
        || p.is_file()
    {
        p.parent()
            .ok_or_else(|| format!("TIA project path has no parent: {project_path}"))?
            .to_path_buf()
    } else {
        p.to_path_buf()
    };
    let pref = ProjectRef {
        name: project_dir
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default(),
        path: Some(project_dir.to_string_lossy().into_owned()),
        online: false,
    };
    let sync_root = sync::sync_folder(&pref)
        .ok_or_else(|| format!("cannot compute sync folder for {project_path}"))?;
    Ok((project_dir, PathBuf::from(sync_root)))
}

/// Refuse an existing non-sync folder before creating git or modifying anything.
pub fn refuse_foreign_folder(root: &Path, project_dir: &Path) -> Result<(), String> {
    if !root.exists() {
        return Ok(());
    }
    let ini = root.join(SETTINGS);
    if !ini.is_file() {
        let non_empty = fs::read_dir(root)
            .map_err(|e| format!("{}: {e}", root.display()))?
            .next()
            .is_some();
        if non_empty {
            return Err(format!(
                "{} already exists and is not an s7sync folder",
                root.display()
            ));
        }
        return Ok(());
    }
    let text = fs::read_to_string(&ini).map_err(|e| format!("{}: {e}", ini.display()))?;
    let settings = sync::Settings::parse(&text);
    let want = project_dir.to_string_lossy();
    if !settings.project.is_empty() && !same_path(&settings.project, &want) {
        return Err(format!(
            "{} is the sync folder of {}, not of {}",
            root.display(),
            settings.project,
            project_dir.display()
        ));
    }
    Ok(())
}

fn same_path(a: &str, b: &str) -> bool {
    let norm = |s: &str| {
        s.replace('\\', "/")
            .trim_end_matches('/')
            .to_ascii_lowercase()
    };
    norm(a) == norm(b)
}

fn safe_plc_dir_name(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    for c in name.chars() {
        if matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') || c.is_control() {
            out.push('_');
        } else {
            out.push(c);
        }
    }
    let trimmed = out.trim_end_matches(['.', ' ']);
    if trimmed.is_empty() {
        "PLC".to_string()
    } else {
        trimmed.to_string()
    }
}

fn read_dir_files(dir: &Path) -> Result<BTreeMap<String, Vec<u8>>, String> {
    let mut map = BTreeMap::new();
    if !dir.is_dir() {
        return Ok(map);
    }
    for entry in fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))? {
        let entry = entry.map_err(|e| format!("{}: {e}", dir.display()))?;
        let path = entry.path();
        if path.is_file() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let bytes = fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            map.insert(name, bytes);
        }
    }
    Ok(map)
}

/// Read `HEAD:<rel_dir>` using `Git::read_tree` (`-z` + single `cat-file --batch`).
/// Errors reading HEAD are propagated rather than silently treated as empty.
fn read_base_files(sync_dir: &SyncDir, rel_dir: &str) -> Result<BTreeMap<String, Vec<u8>>, String> {
    if sync_dir.git.resolve("HEAD").is_none() {
        return Ok(BTreeMap::new());
    }
    let entries = sync_dir.git.read_tree("HEAD", rel_dir)?;
    let prefix = format!("{rel_dir}/");
    let mut map = BTreeMap::new();
    for (path, bytes) in entries {
        if let Some(name) = path.strip_prefix(&prefix)
            && !name.contains('/')
        {
            map.insert(name.to_string(), bytes);
        }
    }
    Ok(map)
}

/// Commit only `paths` using a temporary `GIT_INDEX_FILE` and NUL-delimited stdin pathspecs
/// (files the user staged or edited stay as they are; no command-line length limit). Returns `Ok(false)` when the resulting tree matches `HEAD`.
fn commit_planned_paths(
    git: &Git,
    scratch: &Path,
    paths: &[String],
    message: &str,
) -> Result<bool, String> {
    if paths.is_empty() {
        return Ok(false);
    }
    fs::create_dir_all(scratch).map_err(|e| format!("{}: {e}", scratch.display()))?;
    let index = scratch.join("tia-sync.index");
    let index_s = index.display().to_string();
    let env = [("GIT_INDEX_FILE", index_s.as_str())];

    let old = git.resolve("HEAD");
    match &old {
        Some(c) => git.run_with(&["read-tree", c], &env, None)?,
        None => git.run_with(&["read-tree", "--empty"], &env, None)?,
    };

    let mut pathspec = Vec::new();
    for p in paths {
        pathspec.extend_from_slice(p.as_bytes());
        pathspec.push(0);
    }
    git.run_with(
        &[
            "--literal-pathspecs",
            "add",
            "-A",
            "--pathspec-from-file=-",
            "--pathspec-file-nul",
        ],
        &env,
        Some(&pathspec),
    )?;

    let new_tree = git
        .run_with(&["write-tree"], &env, None)?
        .trim()
        .to_string();
    let _ = fs::remove_file(&index);

    if let Some(old_commit) = &old {
        let old_tree = git
            .run(&["rev-parse", &format!("{old_commit}^{{tree}}")])?
            .trim()
            .to_string();
        if new_tree == old_tree {
            return Ok(false);
        }
    }

    let mut args = vec!["commit-tree", new_tree.as_str(), "-m", message];
    if let Some(old_commit) = old.as_deref() {
        args.push("-p");
        args.push(old_commit);
    }
    let id_flags = git.run(&["config", "user.name"]).ok();
    let id_email = git.run(&["config", "user.email"]).ok();
    let has_id = id_flags.is_some_and(|v| !v.trim().is_empty())
        && id_email.is_some_and(|v| !v.trim().is_empty());
    let commit = if has_id {
        git.run(&args)?.trim().to_string()
    } else {
        let mut owned = vec![
            "-c",
            "user.name=s7daemon",
            "-c",
            "user.email=s7daemon@localhost",
        ];
        owned.extend(args);
        git.run(&owned)?.trim().to_string()
    };

    match &old {
        Some(o) => git.run(&["update-ref", "HEAD", &commit, o])?,
        None => git.run(&["update-ref", "HEAD", &commit])?,
    };
    // The user's index still holds the old texts of these paths: a plain `git commit` would bring them back.
    git.run_with(
        &[
            "--literal-pathspecs",
            "reset",
            "-q",
            "--pathspec-from-file=-",
            "--pathspec-file-nul",
            "HEAD",
        ],
        &[],
        Some(&pathspec),
    )?;
    Ok(true)
}

#[derive(Debug)]
pub struct SyncResult {
    pub sync_root: PathBuf,
    pub view_rel: String,
    pub plan: SyncPlan,
    pub committed: bool,
}

/// Execute a full read-only sync into `<project>-s7sync/view/<plc>/Blocks`.
pub fn execute_sync<F>(
    project_path: &str,
    plc_name: &str,
    git_program: &str,
    blocks: &[BlockEntry],
    mut export_into: F,
) -> Result<SyncResult, String>
where
    F: FnMut(&Path, &mut dyn FnMut(&Progress)) -> Result<Vec<ExportOutcome>, String>,
{
    let (project_dir, sync_root) = sync_paths(project_path)?;
    refuse_foreign_folder(&sync_root, &project_dir)?;

    let sync_dir = SyncDir::new(&sync_root, git_program);
    sync_dir.prepare(&project_dir.to_string_lossy())?;

    let plc_dir = safe_plc_dir_name(plc_name);
    let view_rel = format!("{VIEW}/{plc_dir}/{BLOCKS_DIR}");
    let view_abs = sync_root.join(&view_rel);

    let stamp = std::process::id();
    let scratch = sync_dir.scratch(&format!("tia-export-{stamp}"));
    let _ = fs::remove_dir_all(&scratch);
    fs::create_dir_all(&scratch).map_err(|e| format!("{}: {e}", scratch.display()))?;

    let outcomes = match export_into(&scratch, &mut |p| {
        eprint!(
            "\rexport {}/{}: {}",
            p.done,
            p.total,
            p.item.as_deref().unwrap_or("")
        );
    }) {
        Ok(o) => {
            eprintln!();
            o
        }
        Err(e) => {
            eprintln!();
            let _ = fs::remove_dir_all(&scratch);
            return Err(e);
        }
    };

    let exported = read_dir_files(&scratch)?;
    let _ = fs::remove_dir_all(&scratch);

    let disk = read_dir_files(&view_abs)?;
    let base = read_base_files(&sync_dir, &view_rel)?;

    let plan = sync_plan::plan(&PlanInput {
        blocks: blocks.to_vec(),
        outcomes,
        exported,
        disk,
        base,
    });

    if plan.has_changes() {
        fs::create_dir_all(&view_abs).map_err(|e| format!("{}: {e}", view_abs.display()))?;
        for action in &plan.actions {
            match action {
                FileAction::Write { file, bytes, .. } => {
                    let dest = view_abs.join(file);
                    fs::write(&dest, bytes).map_err(|e| format!("{}: {e}", dest.display()))?;
                }
                FileAction::Remove { file } => {
                    let dest = view_abs.join(file);
                    if dest.exists() {
                        fs::remove_file(&dest).map_err(|e| format!("{}: {e}", dest.display()))?;
                    }
                }
                FileAction::StageExisting { .. } | FileAction::KeepEdited { .. } => {}
            }
        }
    }

    let committed = if plan.has_commit_changes() {
        let mut stage_paths = Vec::new();
        for action in &plan.actions {
            match action {
                FileAction::Write {
                    file, stage: true, ..
                }
                | FileAction::StageExisting { file }
                | FileAction::Remove { file } => {
                    stage_paths.push(format!("{view_rel}/{file}"));
                }
                FileAction::Write { stage: false, .. } | FileAction::KeepEdited { .. } => {}
            }
        }
        let msg = format!(
            "tia sync {plc_dir}: +{} ~{} -{}",
            plan.added, plan.changed, plan.removed
        );
        let idx_scratch = sync_dir.scratch("tia-index");
        commit_planned_paths(&sync_dir.git, &idx_scratch, &stage_paths, &msg)?
    } else {
        false
    };

    Ok(SyncResult {
        sync_root,
        view_rel,
        plan,
        committed,
    })
}

/// Shared live sync used by both `s7daemon-cli tia sync` and the TIA quick menu:
/// lists processes, attaches (reporting the permission prompt first), picks program, exports,
/// plans, applies and commits.
pub fn sync_live(
    pid: Option<u32>,
    program: Option<&str>,
    git_program: &str,
    on_status: &mut dyn FnMut(&str),
    on_progress: &mut dyn FnMut(&Progress),
) -> Result<SyncResult, crate::step7::tia::protocol::TiaError> {
    use crate::step7::tia::client::TiaClient;
    use crate::step7::tia::protocol::TiaError;
    use crate::step7::tia::select::pick_process;

    let procs = {
        let mut lister = TiaClient::spawn_beside_exe()?;
        let p = lister.processes()?;
        lister.quit();
        p
    };
    let proc_info = pick_process(&procs, pid)?.clone();
    on_status("TIA Portal asks for permission: answer Yes there");
    let mut client = TiaClient::spawn_beside_exe()?;
    client.attach(proc_info.pid)?;
    let progs = client.programs()?;
    let picked = crate::step7::tia::select::pick_program(&progs, program)?;
    let target = if let Some(w) = program {
        w.to_string()
    } else if picked.id.is_empty() {
        picked.name.clone()
    } else {
        picked.id.clone()
    };
    let blocks = client.blocks(&target)?;
    let res = execute_sync(
        &proc_info.project_path,
        &picked.name,
        git_program,
        &blocks,
        |scratch, prog| {
            let dir = scratch.to_string_lossy();
            client
                .export(&target, &[], &dir, &mut |p| {
                    on_progress(p);
                    prog(p);
                })
                .map_err(|e| e.to_string())
        },
    )
    .map_err(TiaError::Other);
    client.quit();
    res
}
