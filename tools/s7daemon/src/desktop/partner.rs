//! sclbench-gui as the tray sees it (SPEC gint 2.3, 3.2, 3.3): where its exe is (9 Open in
//! sclbench is greyed without it), what 9 opens, and the tray's model as the channel's `projects`
//! answer.

use crate::desktop::menu::{Busy, Freshness, ProjectInfo};
use sclbench_link as link;
use std::path::{Path, PathBuf};

/// The GUI's exe, beside s7daemon.exe in the pack (`tools/win_pack.py`).
pub const GUI_EXE: &str = "sclbench-gui.exe";

/// sclbench.exe: the writes from sclbench run its `project restore`, `runs add` and `verify`.
pub const SCLBENCH_EXE: &str = "sclbench.exe";

/// sclbench-gui.exe: `configured` (`sclbench_gui =` in s7daemon.ini) when set, else beside
/// s7daemon.exe; why not, when it is not there.
pub fn gui_exe(
    configured: &str,
    exe_dir: &Path,
    exists: &dyn Fn(&Path) -> bool,
) -> Result<PathBuf, String> {
    partner_exe(configured, "sclbench_gui", GUI_EXE, exe_dir, exists)
}

/// sclbench.exe, as [`gui_exe`] (`sclbench =` in s7daemon.ini).
pub fn sclbench_exe(
    configured: &str,
    exe_dir: &Path,
    exists: &dyn Fn(&Path) -> bool,
) -> Result<PathBuf, String> {
    partner_exe(configured, "sclbench", SCLBENCH_EXE, exe_dir, exists)
}

fn partner_exe(
    configured: &str,
    setting: &str,
    file: &str,
    exe_dir: &Path,
    exists: &dyn Fn(&Path) -> bool,
) -> Result<PathBuf, String> {
    if !configured.is_empty() {
        let path = PathBuf::from(configured);
        return if exists(&path) {
            Ok(path)
        } else {
            Err(format!(
                "{configured} not found ({setting} in s7daemon.ini)"
            ))
        };
    }
    let path = exe_dir.join(file);
    if exists(&path) {
        Ok(path)
    } else {
        Err(format!("{file} not beside s7daemon.exe"))
    }
}

/// What 9 opens in the GUI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenTarget {
    /// The linked `.sclb`, else the project folder (the GUI then opens the `.sclb` beside it or
    /// makes one: its step 1).
    pub path: String,
    /// The block selected in the Manager.
    pub block: Option<String>,
}

impl OpenTarget {
    /// `sclbench-gui.exe`'s arguments: `--open PATH [BLOCK]`.
    pub fn args(&self) -> Vec<String> {
        let mut args = vec!["--open".to_string(), self.path.clone()];
        args.extend(self.block.clone());
        args
    }
}

/// What 9 opens for the project; none without a `.sclb` or a project folder.
pub fn open_target(info: &ProjectInfo) -> Option<OpenTarget> {
    let path = info.sclb.clone().or_else(|| info.project.path.clone())?;
    let block = info
        .context
        .as_ref()
        .and_then(|c| c.blocks.first().cloned());
    Some(OpenTarget { path, block })
}

/// The file name of a Windows or Unix path.
fn file_name(path: &str) -> &str {
    path.rsplit(['\\', '/']).next().unwrap_or(path)
}

/// 9's hint: `FB110 in plant.sclb`, `plant.sclb`, or that the GUI starts on the project.
pub fn row_hint(info: &ProjectInfo) -> String {
    let Some(target) = open_target(info) else {
        return "reconstruct this project".into();
    };
    match (&info.sclb, &target.block) {
        (Some(sclb), Some(block)) => format!("{block} in {}", file_name(sclb)),
        (Some(sclb), None) => file_name(sclb).to_string(),
        (None, _) => "reconstruct this project".into(),
    }
}

/// The tray's model as `projects` answers it; `quiet`: no run, and neither the Manager nor an
/// editor shows a dialog or a window.
pub fn projects(
    infos: &[ProjectInfo],
    active: Option<usize>,
    busy: &Busy,
    quiet: bool,
    manager_open: bool,
) -> link::Projects {
    let projects = infos
        .iter()
        .enumerate()
        .map(|(i, info)| project(info, Some(i) == active, quiet))
        .collect();
    let running = busy.running.as_ref().map(|what| link::Running {
        what: what.clone(),
        line: busy.running_line().unwrap_or_default(),
        seconds: busy.running_s,
        run: busy.running_id.clone(),
    });
    link::Projects {
        manager: manager_open,
        projects,
        running,
    }
}

fn project(info: &ProjectInfo, active: bool, quiet: bool) -> link::Project {
    let context = info.context.as_ref();
    link::Project {
        name: info.project.name.clone(),
        path: info.project.path.clone(),
        online: info.project.online,
        active,
        program: context
            .and_then(|c| c.program.as_ref())
            .map(|p| link::Program {
                name: p.name.clone(),
                parent: p.parent.clone(),
            }),
        selected: context.map(|c| c.blocks.clone()).unwrap_or_default(),
        sync: info.sync.clone(),
        sclb: info.sclb.clone(),
        build: info.build.clone(),
        changed: (info.synced && info.freshness != Freshness::Unread).then_some(info.changed),
        quiet,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::desktop::selection::{Context, ProgramRef};
    use crate::desktop::title::ProjectRef;

    fn info(sclb: Option<&str>, blocks: &[&str]) -> ProjectInfo {
        ProjectInfo {
            project: ProjectRef {
                name: "plant_R".into(),
                path: Some(r"D:\S7\plant_R".into()),
                online: false,
            },
            sync: Some(r"D:\S7\plant_R-s7sync".into()),
            status: "main".into(),
            branch: "main".into(),
            changed: 1,
            synced: true,
            context: (!blocks.is_empty()).then(|| Context {
                program: Some(ProgramRef {
                    name: "S7 Program(1)".into(),
                    parent: "CPU 315-2 DP".into(),
                }),
                folder: Some("Blocks".into()),
                blocks: blocks.iter().map(|b| b.to_string()).collect(),
                sources: vec![],
                symbols: false,
            }),
            freshness: Freshness::Current,
            sclb: sclb.map(Into::into),
            sclbench: None,
            build: None,
            upload: None,
        }
    }

    #[test]
    fn where_the_gui_is() {
        let dir = Path::new(r"C:\pack");
        let beside = dir.join(GUI_EXE);
        let only_beside = |p: &Path| p == beside;
        assert_eq!(gui_exe("", dir, &only_beside), Ok(beside.clone()));
        assert_eq!(
            gui_exe("", dir, &|_| false),
            Err("sclbench-gui.exe not beside s7daemon.exe".into())
        );
        // the setting wins over the pack, and is not looked for elsewhere
        let set = r"D:\tools\sclbench-gui.exe";
        assert_eq!(gui_exe(set, dir, &|_| true), Ok(PathBuf::from(set)));
        assert_eq!(
            gui_exe(set, dir, &only_beside),
            Err(format!("{set} not found (sclbench_gui in s7daemon.ini)"))
        );
        // sclbench.exe alike, under its own setting
        let cli = dir.join(SCLBENCH_EXE);
        assert_eq!(sclbench_exe("", dir, &|p| p == cli), Ok(cli.clone()));
        assert_eq!(
            sclbench_exe(r"D:\x\sclbench.exe", dir, &|_| false),
            Err(r"D:\x\sclbench.exe not found (sclbench in s7daemon.ini)".into())
        );
    }

    #[test]
    fn what_nine_opens() {
        let linked = info(Some(r"D:\S7\plant.sclb"), &["FB110", "FC2"]);
        let t = open_target(&linked).unwrap();
        assert_eq!(t.args(), ["--open", r"D:\S7\plant.sclb", "FB110"]);
        assert_eq!(row_hint(&linked), "FB110 in plant.sclb");
        let no_block = info(Some(r"D:\S7\plant.sclb"), &[]);
        assert_eq!(
            open_target(&no_block).unwrap().args(),
            ["--open", r"D:\S7\plant.sclb"]
        );
        assert_eq!(row_hint(&no_block), "plant.sclb");
        // not linked: the project folder, the GUI's step 1
        let alone = info(None, &["FB110"]);
        assert_eq!(
            open_target(&alone).unwrap().args(),
            ["--open", r"D:\S7\plant_R", "FB110"]
        );
        assert_eq!(row_hint(&alone), "reconstruct this project");
        let mut nowhere = info(None, &[]);
        nowhere.project.path = None;
        assert_eq!(open_target(&nowhere), None);
    }

    #[test]
    fn model_as_the_channel_answers() {
        let busy = Busy {
            running: Some("STEP 7 -> Disk of plant_R".into()),
            running_s: 18,
            ..Busy::default()
        };
        let mut unread = info(None, &[]);
        unread.freshness = Freshness::Unread;
        let p = projects(
            &[info(Some(r"D:\S7\plant.sclb"), &["FB110"]), unread],
            Some(0),
            &busy,
            false,
            true,
        );
        assert!(p.manager);
        assert_eq!(p.active().unwrap().name, "plant_R");
        let first = &p.projects[0];
        assert_eq!(
            (first.active, first.changed, first.sclb.as_deref()),
            (true, Some(1), Some(r"D:\S7\plant.sclb"))
        );
        assert_eq!(first.selected, ["FB110"]);
        assert_eq!(first.program.as_ref().unwrap().parent, "CPU 315-2 DP");
        // a state being read for the first time is not known yet
        assert_eq!((p.projects[1].active, p.projects[1].changed), (false, None));
        let run = p.running.unwrap();
        assert_eq!(run.line, "running: STEP 7 -> Disk of plant_R · 18 s");
    }
}
