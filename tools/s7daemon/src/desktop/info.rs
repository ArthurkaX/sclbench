//! Pure project-info gathering shared with the Windows tray loop.
//! Runs across worker threads without touching thread-local UI state.

use super::menu::{Freshness, Linked, ProjectInfo};
use super::selection::Context;
use super::title::ProjectRef;
use std::path::{Path, PathBuf};
use std::time::Instant;

pub(crate) struct FolderView {
    pub status: String,
    pub branch: String,
    pub changed: usize,
    pub synced: bool,
    pub sclbench: Option<Linked>,
}

pub(crate) struct CachedFolder<S> {
    pub sync: String,
    pub mark: u64,
    pub mark_ms: f64,
    pub state: S,
    pub fresh: Freshness,
    pub sclb: Option<String>,
}

pub(crate) struct ProjectInput<'a, S> {
    pub project: &'a ProjectRef,
    pub folder: Option<CachedFolder<S>>,
}

pub(crate) struct Gathered<S> {
    pub infos: Vec<ProjectInfo>,
    pub notes: Vec<String>,
    pub to_store: Vec<(PathBuf, u64, S)>,
}

pub(crate) struct InfoOps<'a, S> {
    pub read_state: &'a (dyn Fn(&Path, &str) -> S + Sync),
    pub view_of: &'a (dyn Fn(&S) -> FolderView + Sync),
    pub read_build: &'a (dyn Fn(&str) -> Option<String> + Sync),
    pub read_upload: &'a (dyn Fn(&Path) -> Option<String> + Sync),
}

type FolderStateOut<S> = (Option<S>, Freshness, String, Option<(PathBuf, u64, S)>);

fn folder_state<S: Clone>(
    cached: Option<CachedFolder<S>>,
    git: &str,
    wait: bool,
    read_state: &(dyn Fn(&Path, &str) -> S + Sync),
) -> FolderStateOut<S> {
    let Some(c) = cached else {
        return (None, Freshness::Current, "no sync folder".into(), None);
    };
    match c.fresh {
        Freshness::Current => (
            Some(c.state),
            c.fresh,
            format!("current, mark {:.0} ms", c.mark_ms),
            None,
        ),
        _ if wait => {
            let t = Instant::now();
            let state = read_state(Path::new(&c.sync), git);
            let ms = t.elapsed().as_secs_f64() * 1000.0;
            let note = format!("read {ms:.0} ms, mark {:.0} ms", c.mark_ms);
            let store = (PathBuf::from(&c.sync), c.mark, state.clone());
            (Some(state), Freshness::Current, note, Some(store))
        }
        _ => {
            let what = if c.fresh == Freshness::Stale {
                "stale"
            } else {
                "unread"
            };
            let note = format!("{what}, mark {:.0} ms, read in the background", c.mark_ms);
            (Some(c.state), c.fresh, note, None)
        }
    }
}

pub(crate) struct ProjectInfoResult<S> {
    pub info: ProjectInfo,
    pub note: String,
    pub store: Option<(PathBuf, u64, S)>,
}

pub(crate) fn project_info<S: Clone>(
    input: ProjectInput<'_, S>,
    git: &str,
    context: Option<Context>,
    wait: bool,
    ops: &InfoOps<'_, S>,
) -> ProjectInfoResult<S> {
    let p = input.project;
    let sync = input.folder.as_ref().map(|c| c.sync.clone());
    let sclb = input.folder.as_ref().and_then(|c| c.sclb.clone());
    let (state, freshness, note, store) = folder_state(input.folder, git, wait, ops.read_state);
    // read only for a linked folder: the state goes out on every change of the Manager
    let build = (sclb.as_ref().and(sync.as_deref())).and_then(ops.read_build);
    let upload = sync
        .as_deref()
        .and_then(|dir| (ops.read_upload)(Path::new(dir)));
    let view = state.as_ref().map(ops.view_of);
    let info = ProjectInfo {
        project: p.clone(),
        sync,
        status: view.as_ref().map(|v| v.status.clone()).unwrap_or_default(),
        branch: view.as_ref().map(|v| v.branch.clone()).unwrap_or_default(),
        changed: view.as_ref().map_or(0, |v| v.changed),
        synced: view.as_ref().is_some_and(|v| v.synced),
        context,
        freshness,
        sclb,
        sclbench: view.and_then(|v| v.sclbench),
        build,
        upload,
    };
    ProjectInfoResult {
        info,
        note: format!("{}: {note}", p.name),
        store,
    }
}

/// Gathers `ProjectInfo` for every open project. When `inputs.len() > 1`, runs
/// across scoped threads without touching any thread-local state.
pub(crate) fn gather_infos<S: Clone + Send + Sync>(
    inputs: Vec<ProjectInput<'_, S>>,
    active: Option<usize>,
    context: Option<Context>,
    git: &str,
    wait: bool,
    ops: &InfoOps<'_, S>,
) -> Gathered<S> {
    let results: Vec<_> = if inputs.len() <= 1 {
        inputs
            .into_iter()
            .enumerate()
            .map(|(i, input)| {
                let ctx = if Some(i) == active {
                    context.clone()
                } else {
                    None
                };
                project_info(input, git, ctx, wait, ops)
            })
            .collect()
    } else {
        std::thread::scope(|s| {
            let handles: Vec<_> = inputs
                .into_iter()
                .enumerate()
                .map(|(i, input)| {
                    let ctx = if Some(i) == active {
                        context.clone()
                    } else {
                        None
                    };
                    s.spawn(move || project_info(input, git, ctx, wait, ops))
                })
                .collect();
            handles
                .into_iter()
                .map(|h| h.join().expect("project_info thread panicked"))
                .collect()
        })
    };

    let mut infos = Vec::with_capacity(results.len());
    let mut notes = Vec::with_capacity(results.len());
    let mut to_store = Vec::new();
    for result in results {
        infos.push(result.info);
        notes.push(result.note);
        if let Some(s) = result.store {
            to_store.push(s);
        }
    }
    Gathered {
        infos,
        notes,
        to_store,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn proj(name: &str) -> ProjectRef {
        ProjectRef {
            name: name.into(),
            path: None,
            online: false,
        }
    }

    #[test]
    fn gather_infos_two_projects_runs_on_worker_threads_without_state() {
        let p1 = proj("P1");
        let p2 = proj("P2");
        let d1 = std::env::temp_dir().join(format!("s7daemon-twofix-{}", std::process::id()));

        let inputs = vec![
            ProjectInput {
                project: &p1,
                folder: Some(CachedFolder {
                    sync: d1.to_string_lossy().into_owned(),
                    mark: 1,
                    mark_ms: 0.5,
                    state: "old".to_string(),
                    fresh: Freshness::Unread,
                    sclb: None,
                }),
            },
            ProjectInput {
                project: &p2,
                folder: None,
            },
        ];

        let view_of = |s: &String| FolderView {
            status: s.clone(),
            branch: String::new(),
            changed: 0,
            synced: true,
            sclbench: None,
        };

        let ops = InfoOps {
            read_state: &|_, _| "fresh".to_string(),
            view_of: &view_of,
            read_build: &|_| None,
            read_upload: &|_| None,
        };

        // Also run from a fresh thread so no caller thread-local state exists.
        let out = std::thread::scope(|s| {
            s.spawn(|| gather_infos(inputs, Some(0), None, "git", true, &ops))
                .join()
                .unwrap()
        });

        assert_eq!(out.infos.len(), 2);
        assert_eq!(out.infos[0].project.name, "P1");
        assert_eq!(out.infos[0].freshness, Freshness::Current);
        assert_eq!(out.infos[0].status, "fresh");
        assert_eq!(out.infos[1].project.name, "P2");
        assert_eq!(out.notes.len(), 2);
        assert_eq!(out.to_store.len(), 1);
        assert_eq!(out.to_store[0].0, d1);
    }
}
