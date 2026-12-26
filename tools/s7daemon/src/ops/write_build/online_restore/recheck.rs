//! What a "Take from CPU/upload" rechecks after the write, instead of repeating the whole
//! comparison: the block taken, the blocks its interface can affect (instance DBs and
//! multi-instances of an FB), and the blocks the take's own time stamp check named. A UDT's
//! users cannot be listed safely by the single-block scan (a declaration in an interface does
//! not name the UDT number), so a UDT take is refused here and the caller repeats the full
//! comparison. Any failed block check is refused the same way; nothing is set `equal` from
//! the write alone. The fresh rows come from the same evidence as the full comparison:
//! `online-list --only` + `online compare --only` (CPU) or `verify --reconcile --only` (upload).

use super::status;
use crate::desktop::online_diff::{Block, Origin};
use crate::desktop::selection::ProgramRef;
use crate::desktop::title::ProjectRef;
use sclbench_s7p::{Block as S7Block, BlockType, Project, SubblockKind};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// The log line of a finished single-block recheck (`recheck DB5: N ms`).
pub fn recheck_timing_line(block: &str, ms: u128) -> String {
    format!("recheck {block}: {ms} ms")
}

/// The log line when the single-block recheck did not run, before the full comparison.
pub fn recheck_failure_line(block: &str, ms: u128, why: &str) -> String {
    format!("recheck {block}: {ms} ms failed: {why}; full comparison")
}

/// What a recheck reads: the project and program, the taken block, the take's stamp result
/// and the executable; `check` below is the evidence command for all names at once.
pub struct RecheckRequest<'a> {
    pub project: &'a ProjectRef,
    pub program: Option<&'a ProgramRef>,
    pub block: &'a str,
    pub origin: Origin,
    pub sclbench: Result<&'a Path, &'a str>,
    pub stamp_conflicts: &'a [String],
    /// `(user, used)` of every conflict when known; `None` keeps every `stamp_conflicts`
    /// name (the conflict cannot be narrowed to ones the take caused).
    pub stamp_pairs: Option<&'a [(String, String)]>,
    pub stamp_failure: Option<&'a str>,
    pub progress: &'a mut dyn FnMut(&str),
}

/// Checks the taken block and the blocks the take can affect with one `check` call for all
/// names, returns their fresh rows. `Err`: the caller repeats the full comparison and logs
/// why.
pub fn recheck_after_take<F>(req: RecheckRequest<'_>, mut check: F) -> Result<Vec<Block>, String>
where
    F: FnMut(&[String]) -> Result<Vec<Block>, String>,
{
    let Some(dir) = req.project.path.as_deref() else {
        return Err("the project title names no folder".into());
    };
    if let Some(why) = req.stamp_failure {
        return Err(format!("time stamps not checked: {why}"));
    }
    if req.origin == Origin::Step7 {
        return Err("no single-block check for the STEP 7 comparison".into());
    }
    let dir = Path::new(dir);
    let dependents = project_dependents(dir, req.program, req.block)?;
    let mut names: BTreeMap<String, String> = BTreeMap::new();
    names.insert(req.block.to_ascii_uppercase(), req.block.to_string());
    for name in dependents {
        names.entry(name.to_ascii_uppercase()).or_insert(name);
    }
    let affected: BTreeSet<String> = names.keys().cloned().collect();
    let conflicts: Vec<String> = match req.stamp_pairs {
        Some(pairs) => pairs
            .iter()
            .filter(|(user, used)| {
                affected.contains(&user.to_ascii_uppercase())
                    || affected.contains(&used.to_ascii_uppercase())
            })
            .map(|(user, _)| user.clone())
            .collect(),
        None => req.stamp_conflicts.to_vec(),
    };
    for name in conflicts {
        let name = name.trim();
        if !name.is_empty() {
            names
                .entry(name.to_ascii_uppercase())
                .or_insert_with(|| name.to_string());
        }
    }
    let requested: Vec<String> = names.into_values().collect();
    (req.progress)(&format!("rechecking {}…", requested.join(", ")));
    let returned = check(&requested)?;
    let mut rows = ordered_rows(&requested, returned)?;
    let snap = crate::s7p_read::read_project(dir).ok();
    status::annotate_blocks_sources(dir, req.program, req.sclbench, snap.as_ref(), &mut rows);
    Ok(rows)
}

fn ordered_rows(requested: &[String], returned: Vec<Block>) -> Result<Vec<Block>, String> {
    let mut rows = Vec::with_capacity(requested.len());
    for name in requested {
        let row = returned
            .iter()
            .find(|b| b.block.eq_ignore_ascii_case(name))
            .cloned()
            .ok_or_else(|| format!("{name}: no row in the single-block comparison"))?;
        rows.push(row);
    }
    Ok(rows)
}

/// The project blocks whose interface or DB origin names an FB/SFB `block` (instance DBs and
/// multi-instances). A UDT is an error: its users also sit in declarations that do not carry
/// its number; a DB, FC, OB takes no structural dependents (time stamp conflicts cover callers).
pub(crate) fn project_dependents(
    dir: &Path,
    program: Option<&ProgramRef>,
    block: &str,
) -> Result<Vec<String>, String> {
    let known = crate::blocks::parse_any_block(block)
        .ok_or_else(|| format!("{block}: not a block name"))?;
    if known.starts_with("UDT") {
        return Err(format!(
            "users of {known} cannot be listed for a single-block recheck"
        ));
    }
    if !known.starts_with("FB") && !known.starts_with("SFB") {
        return Ok(Vec::new());
    }
    let Some(folder) = crate::s7p_read::program_folder(dir, program) else {
        return Err(format!("{}: no S7 program blocks folder", dir.display()));
    };
    let files = crate::s7p_read::load_shared_files(dir)?;
    let project = Project::from_files(files).map_err(|e| format!("{}: {e}", dir.display()))?;
    let blocks = project
        .blocks(Some(&folder))
        .map_err(|e| format!("{}: {e}", dir.display()))?;
    structural_dependents(block, &blocks)
}

/// The pure dependency rule, over already read project blocks.
pub(crate) fn structural_dependents(
    taken: &str,
    blocks: &[S7Block],
) -> Result<Vec<String>, String> {
    let known = crate::blocks::parse_any_block(taken)
        .ok_or_else(|| format!("{taken}: not a block name"))?;
    if known.starts_with("UDT") {
        return Err(format!(
            "users of {known} cannot be listed for a single-block recheck"
        ));
    }
    if !known.starts_with("FB") && !known.starts_with("SFB") {
        return Ok(Vec::new());
    }
    let mut out = BTreeSet::new();
    for b in blocks {
        let Some(name) = crate::s7p_read::any_block_name(b) else {
            continue;
        };
        if name.eq_ignore_ascii_case(&known) {
            continue;
        }
        match b.kind {
            BlockType::Db => {
                let sub = b
                    .subblocks
                    .iter()
                    .find(|s| s.kind == SubblockKind::DbData)
                    .ok_or_else(|| format!("{name}: DB data subblock cannot be read"))?;
                match sclbench_mc7::db_origin(&sub.interface)
                    .ok_or_else(|| format!("{name}: DB origin cannot be read"))?
                {
                    sclbench_mc7::DbOrigin::Fb(number) => {
                        if format!("FB{number}").eq_ignore_ascii_case(&known) {
                            out.insert(name);
                        }
                    }
                    sclbench_mc7::DbOrigin::Sfb(number) => {
                        if format!("SFB{number}").eq_ignore_ascii_case(&known) {
                            out.insert(name);
                        }
                    }
                    sclbench_mc7::DbOrigin::Global => {
                        let iface = sclbench_mc7::Interface::try_from_ssbpart(&sub.interface)
                            .ok_or_else(|| format!("{name}: DB interface cannot be read"))?;
                        if instances_include(&iface, &known).map_err(|e| format!("{name}: {e}"))? {
                            out.insert(name);
                        }
                    }
                    sclbench_mc7::DbOrigin::Udt(_) => {}
                }
            }
            BlockType::Fc | BlockType::Fb | BlockType::Ob => {
                let kind = SubblockKind::code_of(b.kind)
                    .ok_or_else(|| format!("{name}: code subblock kind cannot be read"))?;
                let sub = b
                    .subblocks
                    .iter()
                    .find(|s| s.kind == kind)
                    .ok_or_else(|| format!("{name}: code subblock cannot be read"))?;
                let iface = sclbench_mc7::Interface::try_from_ssbpart(&sub.interface)
                    .ok_or_else(|| format!("{name}: interface cannot be read"))?;
                if instances_include(&iface, &known).map_err(|e| format!("{name}: {e}"))? {
                    out.insert(name);
                }
            }
            _ => {}
        }
    }
    Ok(out.into_iter().collect())
}

fn instances_include(iface: &sclbench_mc7::Interface, known: &str) -> Result<bool, String> {
    for inst in iface.instance_blocks() {
        let name = match inst.kind {
            sclbench_mc7::BlockKind::Fb => format!("FB{}", inst.number),
            sclbench_mc7::BlockKind::Sfb => format!("SFB{}", inst.number),
            _ => return Err("multi-instance is neither FB nor SFB".into()),
        };
        if name.eq_ignore_ascii_case(known) {
            return Ok(true);
        }
    }
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::desktop::online_diff::{Cpu, Offline, RestoreHints, SourceInfo, Verdict};
    use sclbench_s7p::{Language, Subblock};

    fn row(name: &str, verdict: Verdict) -> Block {
        Block {
            block: name.into(),
            verdict,
            fields: Vec::new(),
            cpu: Some(Cpu::default()),
            offline: Some(Offline::default()),
            step7: String::new(),
            notes: Vec::new(),
            restore: RestoreHints::default(),
            source: SourceInfo::default(),
            positional: None,
        }
    }

    fn s7_block(kind: BlockType, number: u32, interface: Vec<u8>) -> S7Block {
        let subkind = match kind {
            BlockType::Db => SubblockKind::DbData,
            BlockType::Fb => SubblockKind::FbCode,
            BlockType::Fc => SubblockKind::FcCode,
            BlockType::Ob => SubblockKind::ObCode,
            _ => SubblockKind::DbData,
        };
        S7Block {
            problems: Vec::new(),
            id: String::new(),
            kind,
            number,
            language: Language::Stl,
            family: Vec::new(),
            name: Vec::new(),
            author: Vec::new(),
            version: Vec::new(),
            subblocks: vec![Subblock {
                attributes: 0,
                password: 0,
                kind: subkind,
                instance_access: None,
                language: Language::Stl,
                lengths: [0, interface.len(), 0],
                local_data_length: 0,
                code: Vec::new(),
                interface,
                extra: Vec::new(),
                timestamp1: Vec::new(),
                timestamp2: Vec::new(),
                author: Vec::new(),
                family: Vec::new(),
                name: Vec::new(),
                version: Vec::new(),
            }],
        }
    }

    #[test]
    fn an_fb_with_an_instance_db_rechecks_the_fb_and_the_db() {
        let db = s7_block(BlockType::Db, 5, vec![0x0a, 5, 0, 0, 0, 0, 0]);
        let other = s7_block(BlockType::Db, 6, vec![0x0a, 6, 0, 0, 0, 0, 0]);
        let fb = s7_block(BlockType::Fb, 5, Vec::new());
        let deps = structural_dependents("FB5", &[fb, db, other]).unwrap();
        assert_eq!(deps, ["DB5"]);
    }

    #[test]
    fn a_udt_take_cannot_list_its_users_and_is_refused_for_the_full_fallback() {
        let db = s7_block(BlockType::Db, 5, vec![0x0c, 9, 0, 0, 0, 0, 0]);
        let err = structural_dependents("UDT9", &[db]).unwrap_err();
        assert!(
            err.contains("UDT9") && err.contains("single-block"),
            "{err}"
        );
        // a DB or FC take has no structural dependents of its own
        assert!(structural_dependents("DB5", &[]).unwrap().is_empty());
        assert!(structural_dependents("FC5", &[]).unwrap().is_empty());
    }

    #[test]
    fn recheck_checks_all_names_in_one_call() {
        let project = ProjectRef {
            name: "plant".into(),
            path: Some("/tmp".into()),
            online: false,
        };
        let mut progress = |text: &str| assert!(text.starts_with("rechecking "), "{text}");
        let mut calls = 0;
        let mut seen = Vec::new();
        let rows = recheck_after_take(
            RecheckRequest {
                project: &project,
                program: None,
                block: "DB5",
                origin: Origin::Cpu,
                sclbench: Err("none"),
                stamp_conflicts: &["FC7".into()],
                stamp_pairs: None,
                stamp_failure: None,
                progress: &mut progress,
            },
            |names| {
                calls += 1;
                seen.push(names.to_vec());
                Ok(names.iter().map(|n| row(n, Verdict::Equal)).collect())
            },
        )
        .unwrap();
        assert_eq!(calls, 1);
        assert_eq!(seen, [vec!["DB5".to_string(), "FC7".to_string()]]);
        assert_eq!(rows.len(), 2);
    }

    #[test]
    fn recheck_keeps_only_the_stamp_conflicts_the_take_can_have_caused() {
        let project = ProjectRef {
            name: "plant".into(),
            path: Some("/tmp".into()),
            online: false,
        };
        let pairs = [
            ("FC10".to_string(), "DB5".to_string()),
            ("FC11".to_string(), "FC9".to_string()),
        ];
        let mut progress = |_text: &str| {};
        let mut seen = Vec::new();
        let rows = recheck_after_take(
            RecheckRequest {
                project: &project,
                program: None,
                block: "DB5",
                origin: Origin::Cpu,
                sclbench: Err("none"),
                stamp_conflicts: &["FC10".into(), "FC11".into()],
                stamp_pairs: Some(&pairs),
                stamp_failure: None,
                progress: &mut progress,
            },
            |names| {
                seen.push(names.to_vec());
                Ok(names.iter().map(|n| row(n, Verdict::Equal)).collect())
            },
        )
        .unwrap();
        assert_eq!(seen, [vec!["DB5".to_string(), "FC10".to_string()]]);
        assert_eq!(rows.len(), 2);
    }

    #[test]
    fn recheck_keeps_all_conflicts_when_their_pairs_are_unknown() {
        let project = ProjectRef {
            name: "plant".into(),
            path: Some("/tmp".into()),
            online: false,
        };
        let mut progress = |_text: &str| {};
        let mut seen = Vec::new();
        recheck_after_take(
            RecheckRequest {
                project: &project,
                program: None,
                block: "DB5",
                origin: Origin::Cpu,
                sclbench: Err("none"),
                stamp_conflicts: &["FC10".into(), "FC11".into()],
                stamp_pairs: None,
                stamp_failure: None,
                progress: &mut progress,
            },
            |names| {
                seen.push(names.to_vec());
                Ok(names.iter().map(|n| row(n, Verdict::Equal)).collect())
            },
        )
        .unwrap();
        assert_eq!(
            seen,
            [vec![
                "DB5".to_string(),
                "FC10".to_string(),
                "FC11".to_string()
            ]]
        );
    }

    #[test]
    fn a_missing_row_among_several_refuses_the_single_check() {
        let rows = vec![row("FB5", Verdict::Equal), row("FC7", Verdict::Equal)];
        let err = ordered_rows(&["DB5".into(), "FB5".into(), "FC7".into()], rows).unwrap_err();
        assert!(err.contains("DB5") && err.contains("no row"), "{err}");
    }

    #[test]
    fn a_failed_batch_check_refuses_the_single_check() {
        let project = ProjectRef {
            name: "plant".into(),
            path: Some("/tmp".into()),
            online: false,
        };
        let mut progress = |_text: &str| {};
        let mut calls = 0;
        let err = recheck_after_take(
            RecheckRequest {
                project: &project,
                program: None,
                block: "DB5",
                origin: Origin::Cpu,
                sclbench: Err("none"),
                stamp_conflicts: &[],
                stamp_pairs: None,
                stamp_failure: None,
                progress: &mut progress,
            },
            |_names| {
                calls += 1;
                Err("timeout".into())
            },
        )
        .unwrap_err();
        assert!(err.contains("timeout"), "{err}");
        assert_eq!(calls, 1);
    }

    #[test]
    fn a_failed_stamp_check_or_step7_origin_refuses_the_single_check() {
        let project = ProjectRef {
            name: "plant".into(),
            path: Some("/tmp".into()),
            online: false,
        };
        let mut progress = |_text: &str| {};
        let err = recheck_after_take(
            RecheckRequest {
                project: &project,
                program: None,
                block: "DB5",
                origin: Origin::Cpu,
                sclbench: Err("none"),
                stamp_conflicts: &[],
                stamp_pairs: None,
                stamp_failure: Some("sclbench stamps failed"),
                progress: &mut progress,
            },
            |names| Ok(names.iter().map(|n| row(n, Verdict::Equal)).collect()),
        )
        .unwrap_err();
        assert!(err.contains("time stamps not checked"), "{err}");
        let mut progress = |_text: &str| {};
        let err = recheck_after_take(
            RecheckRequest {
                project: &project,
                program: None,
                block: "DB5",
                origin: Origin::Step7,
                sclbench: Err("none"),
                stamp_conflicts: &[],
                stamp_pairs: None,
                stamp_failure: None,
                progress: &mut progress,
            },
            |names| Ok(names.iter().map(|n| row(n, Verdict::Equal)).collect()),
        )
        .unwrap_err();
        assert!(err.contains("no single-block check"), "{err}");
    }

    #[test]
    fn a_udt_take_falls_back_without_running_a_check() {
        let project = ProjectRef {
            name: "plant".into(),
            path: Some("/tmp".into()),
            online: false,
        };
        let mut seen = Vec::new();
        let mut progress = |_text: &str| {};
        let err = recheck_after_take(
            RecheckRequest {
                project: &project,
                program: None,
                block: "UDT9",
                origin: Origin::Upload,
                sclbench: Err("none"),
                stamp_conflicts: &[],
                stamp_pairs: None,
                stamp_failure: None,
                progress: &mut progress,
            },
            |names| {
                seen.push(names.to_vec());
                Ok(names.iter().map(|n| row(n, Verdict::Equal)).collect())
            },
        )
        .unwrap_err();
        assert!(err.contains("users of UDT9"), "{err}");
        assert!(seen.is_empty(), "{seen:?}");
    }

    #[test]
    fn an_unreadable_neighbour_names_the_block_in_the_fallback_log() {
        let fb = s7_block(BlockType::Fb, 5, Vec::new());
        let bad = s7_block(BlockType::Fc, 7, vec![0xff; 3]);
        let err = structural_dependents("FB5", &[fb, bad]).unwrap_err();
        assert!(err.contains("FC7"), "{err}");
        let line = recheck_failure_line("FB5", 3, &err);
        assert!(
            line.contains("FC7") && line.contains("full comparison"),
            "{line}"
        );
    }

    #[test]
    fn the_recheck_log_names_the_block_and_milliseconds() {
        assert_eq!(recheck_timing_line("DB5", 42), "recheck DB5: 42 ms");
        assert_eq!(
            recheck_failure_line("DB5", 7, "timeout"),
            "recheck DB5: 7 ms failed: timeout; full comparison"
        );
    }
}
