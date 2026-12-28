//! `sclbench project folders`: the S7 program folders and their counts.

use crate::{exit::Failure, text::text};
use std::path::Path;

/// The ids of the live block folders holding blocks.
fn nonempty_ids(project: &sclbench_s7p::Project) -> std::collections::BTreeSet<String> {
    let mut nonempty = std::collections::BTreeSet::new();
    for f in project.live_folders() {
        if crate::project::project_blocks(project, Some(&f.id))
            .is_ok_and(|blocks| !blocks.is_empty())
        {
            nonempty.insert(f.id.clone());
        }
    }
    nonempty
}

/// The block folders in the order the command lists them: live folders
/// holding blocks, then other live folders, then deleted ones.
fn ordered_with<'a>(
    project: &'a sclbench_s7p::Project,
    nonempty: &std::collections::BTreeSet<String>,
) -> Vec<&'a sclbench_s7p::Folder> {
    let mut folders: Vec<_> = project.folders().collect();
    folders.sort_by_key(|f| match (f.deleted, nonempty.contains(&f.id)) {
        (false, true) => 0,
        (false, false) => 1,
        (true, _) => 2,
    });
    folders
}

pub(crate) fn ordered(project: &sclbench_s7p::Project) -> Vec<&sclbench_s7p::Folder> {
    let nonempty = nonempty_ids(project);
    ordered_with(project, &nonempty)
}

pub fn run(project: &Path, json: bool) -> Result<(), Failure> {
    let p = super::super::open(project)?;
    let programs = super::super::s7_program_names(&p);
    let name = |f: &sclbench_s7p::Folder| {
        programs
            .get(&f.id)
            .cloned()
            .unwrap_or_else(|| text(&f.name, "windows-1251").trim().to_owned())
    };
    let nonempty = nonempty_ids(&p);
    let folders = ordered_with(&p, &nonempty);
    if json {
        let rows = folders
            .iter()
            .map(|f| {
                serde_json::json!({
                    "id": f.id, "name": name(f),
                    "counts": f.counts, "deleted": f.deleted
                })
            })
            .collect::<Vec<_>>();
        outln!("{}", serde_json::Value::from(rows))?;
    } else {
        for f in &folders {
            outln!(
                "{}{} {} {:?}",
                f.id,
                if f.deleted { " [deleted]" } else { "" },
                name(f),
                f.counts
            )?;
        }
        if nonempty.is_empty() {
            outln!("warning\tproject is empty: no blocks in any live block folder")?;
        }
    }
    Ok(())
}
