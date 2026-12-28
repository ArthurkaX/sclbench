//! The online listing and upload: `Program.ModuleState` and `Program.OnlineBlocks` (property
//! reads), the blocks' `Name`, `Modified`, `Size` and `Language` (property reads),
//! `CompareOnlineOfflineEx` on an OFFLINE block (STEP 7's own compare: it reads the CPU's
//! block), and with `online_upload` only the COPY project's online block `.Upload(1)`, which
//! reads the CPU's block into that scratch copy. Nothing here writes to the CPU: no download,
//! delete, compress, reset, start, stop, time, password or property put exists in this file.
//! A test in `crates/cli/src/project/online.rs` and `s7com`'s `never` test read this file and
//! fail on any such call.

use super::com::{Disp, Variant};
use super::project::{Session, blocks_folder, parent_name};
use s7com::protocol::{
    Done, OnlineCompare, OnlineList, OnlineProps, OnlineRow, OnlineUpload, Outcome, Program,
};
use s7com::rules::{
    NO_CPU_BLOCKS, SCRATCH_MARKER, ole_date_text, one_line, online_name, program_matches,
};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::time::Instant;

/// A block's properties as the listing shows them: the code time, work memory size and
/// language. A property STEP 7 does not implement (an SFC's size) stays empty.
fn props(x: &Disp) -> OnlineProps {
    OnlineProps {
        modified: x.date("Modified").map(ole_date_text).unwrap_or_default(),
        size: x.get("Size").ok().and_then(|v| v.as_int()),
        language: x.text("Language"),
    }
}

/// Blocks of one side by name, only the names a CPU loads (OB, FC, FB, DB, SFC, SFB).
fn named(items: Vec<Disp>) -> BTreeMap<String, Disp> {
    items
        .into_iter()
        .filter_map(|x| {
            let name = x.text("Name");
            online_name(&name).then_some((name, x))
        })
        .collect()
}

/// The blocks of a program's Blocks folder (the offline side).
fn offline(pr: &Disp) -> BTreeMap<String, Disp> {
    named(
        blocks_folder(pr)
            .map(|b| b.members("Next"))
            .unwrap_or_default(),
    )
}

fn block_count(pr: &Disp) -> usize {
    blocks_folder(pr)
        .map(|b| b.members("Next").len())
        .unwrap_or(0)
}

struct PickedProgram {
    program: Program,
    pr: Disp,
    log_path: String,
}

/// The S7 program of the session's project: the one asked for (by name and parent), else the
/// one with the most blocks. Every program's LogPath and block count is logged, as the script
/// did.
fn pick_program(s: &mut Session, want: Option<&Program>) -> Result<PickedProgram, String> {
    let programs: Vec<(Program, Disp)> = {
        let p = s.opened()?;
        p.programs
            .iter()
            .map(|(program, _, disp)| (program.clone(), disp.clone()))
            .collect()
    };
    if programs.is_empty() {
        return Err(format!("project {} has no S7 program", s.opened()?.name));
    }
    let mut best: Option<((Program, Disp), usize)> = None;
    for (program, pr) in &programs {
        let count = block_count(pr);
        let log_path = pr.text("LogPath");
        s.log.say(&format!("program {log_path} blocks {count}"));
        if let Some(w) = want
            && !program_matches(w, &program.name, &program.parent)
        {
            continue;
        }
        if best.as_ref().is_none_or(|(_, n)| count > *n) {
            best = Some(((program.clone(), pr.clone()), count));
        }
    }
    match best {
        Some(((program, pr), _)) => {
            let log_path = pr.text("LogPath");
            Ok(PickedProgram {
                program,
                pr,
                log_path,
            })
        }
        None => Err(match want {
            Some(w) => format!("no S7 program {}", w.name),
            None => "no S7 program".into(),
        }),
    }
}

/// The online listing: the CPU's blocks beside the offline project's, with STEP 7's own
/// compare of each block on both sides unless `no_compare`. Read-only for the CPU.
pub fn online_list(
    s: &mut Session,
    want: Option<&Program>,
    no_compare: bool,
    only: &[String],
) -> Result<OnlineList, String> {
    let PickedProgram { pr, log_path, .. } = pick_program(s, want)?;
    let project = s.opened()?.path.clone();
    let module_state = pr.get("ModuleState").ok().and_then(|v| v.as_int());

    let t = Instant::now();
    let online = named(
        pr.object("OnlineBlocks")
            .map_err(|e| format!("OnlineBlocks: {e}"))?
            .items_result()
            .map_err(|e| format!("OnlineBlocks: {e}"))?,
    );
    // a CPU always lists its system blocks: an empty answer means no connection, not a CPU
    // without blocks (a wanted subset of blocks is a different case, handled by `only` below)
    if online.is_empty() {
        return Err(NO_CPU_BLOCKS.into());
    }
    s.log.say(&format!(
        "cpu blocks {} in {} ms",
        online.len(),
        t.elapsed().as_millis()
    ));
    let offline = offline(&pr);
    s.log.say(&format!("offline blocks {}", offline.len()));

    let t = Instant::now();
    let wanted: BTreeSet<String> = only
        .iter()
        .map(|name| name.trim().to_ascii_uppercase())
        .filter(|name| !name.is_empty())
        .collect();
    for name in &wanted {
        if !online
            .keys()
            .chain(offline.keys())
            .any(|known| known.eq_ignore_ascii_case(name))
        {
            return Err(format!("{name}: not in the CPU or the offline project"));
        }
    }
    let names: BTreeSet<String> = online
        .keys()
        .chain(offline.keys())
        .filter(|name| wanted.is_empty() || wanted.contains(&name.to_ascii_uppercase()))
        .cloned()
        .collect();
    let mut rows = Vec::with_capacity(names.len());
    let mut compared = 0usize;
    for name in names {
        let on = online.get(&name);
        let off = offline.get(&name);
        let step7 = match (on, off) {
            (Some(_), Some(off)) if !no_compare => {
                // CompareOnlineOfflineEx takes an [in,out] int: the answer comes back through
                // the pointer. It reads the CPU's block and changes neither side.
                compared += 1;
                Some(match off.call_ref_i32("CompareOnlineOfflineEx", -9) {
                    Ok(code) => OnlineCompare::Code(code),
                    Err(e) => OnlineCompare::Error(one_line(&e.0)),
                })
            }
            _ => None,
        };
        rows.push(OnlineRow {
            name,
            cpu: on.map(props),
            offline: off.map(props),
            step7,
        });
    }
    s.log.say(&format!(
        "rows {}, compared {} in {} ms",
        rows.len(),
        compared,
        t.elapsed().as_millis()
    ));
    Ok(OnlineList {
        project,
        program: log_path,
        module_state,
        rows,
        compared,
    })
}

/// The copy project's program: the one with the main program's LogPath, else the one with its
/// name and parent (a copied project may carry a different folder in LogPath).
fn copy_program(cp: &Disp, want: &Program, log_path: &str) -> Option<Disp> {
    let programs = cp.members("Programs");
    if let Some(pr) = programs.iter().find(|p| p.text("LogPath") == log_path) {
        return Some(pr.clone());
    }
    let project_name = cp.text("Name");
    programs
        .into_iter()
        .find(|p| program_matches(want, &p.text("Name"), &parent_name(p, &project_name)))
}

fn path_key(path: &str) -> String {
    path.replace('/', "\\")
        .trim_end_matches('\\')
        .to_ascii_lowercase()
}

/// `Upload(1)` of `blocks` from the CPU into the scratch copy `into`: the CPU is only read,
/// and the block goes into the copy project, never the project the session opened.
pub fn online_upload(
    s: &mut Session,
    want: Option<&Program>,
    blocks: &[String],
    into: &str,
) -> Result<OnlineUpload, String> {
    let PickedProgram {
        program, log_path, ..
    } = pick_program(s, want)?;
    let project = s.opened()?.path.clone();
    let pk = path_key(&project);
    let ik = path_key(into);
    if ik == pk || ik.strip_prefix(&format!("{pk}\\")).is_some() {
        return Err(format!("upload target must be outside the project: {into}"));
    }
    if !Path::new(into).join(SCRATCH_MARKER).is_file() {
        return Err(format!(
            "{into} is not a scratch copy made by online-upload (no {SCRATCH_MARKER})"
        ));
    }
    let cp = s.other_project(into)?;
    let cpr = copy_program(&cp, &program, &log_path)
        .ok_or_else(|| format!("no program {log_path} in {into}"))?;
    let cpu: BTreeMap<String, Disp> = cpr
        .object("OnlineBlocks")
        .map_err(|e| format!("OnlineBlocks of {into}: {e}"))?
        .items()
        .into_iter()
        .map(|x| (x.text("Name"), x))
        .collect();
    // Upload(1) over a block the copy already holds asks "Block 'X' already exists. Do you
    // want to overwrite it?" in a dialog nobody sees (UnattendedServerMode is never set).
    // Taking the copy's block out first makes the upload add it with no dialog; this touches
    // only the scratch copy's offline block, never the CPU.
    let dest = blocks_folder(&cpr)
        .ok_or_else(|| format!("program {log_path} of {into} has no Blocks folder"))?;
    let mut done = Vec::with_capacity(blocks.len());
    for raw in blocks {
        let name = raw.to_ascii_uppercase();
        let outcome = match cpu.get(&name) {
            None => Done::Error("not in the CPU".into()),
            Some(ob) => match super::write::drop_named(&dest, &name, &s.log) {
                Err(why) => Done::Error(format!(
                    "{name} not removed from the copy before the upload: {why}"
                )),
                Ok(_) => match ob.call("Upload", vec![Variant::int(1)]) {
                    Ok(_) => Done::Ok("ok".into()),
                    Err(e) => Done::Error(one_line(&e.0)),
                },
            },
        };
        let said = match &outcome {
            Done::Ok(what) => what.as_str(),
            Done::Error(why) => why.as_str(),
        };
        s.log.say(&format!("upload {name} : {said}"));
        done.push(Outcome {
            name,
            done: outcome,
        });
    }
    s.log.say(&format!("uploaded into {into}"));
    Ok(OnlineUpload {
        project,
        program: log_path,
        into: into.to_string(),
        blocks: done,
    })
}
