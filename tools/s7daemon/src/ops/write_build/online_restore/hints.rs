//! What the confirmation and the status line of "Take from CPU" say of a block, computed from
//! the project's sources, the block's text and the comparison: no fixed warnings.

use super::common::{hides_code, stl_text};
use super::{SourceState, SourceUpdate};
use crate::desktop::online_diff::{Block, Origin, Report, RestoreHints, Status, Verdict};
use crate::desktop::selection::ProgramRef;
use crate::desktop::title::ProjectRef;
use crate::s7p_read::ProjectSnap;
use crate::sources::SourceKind;
use crate::sync::{self, SyncDir, split_key};
use sclbench_s7p::{Block as S7Block, BlockType, SubblockKind};
use std::path::Path;

/// Adds the restore hints to every block a "Take from CPU" can act on (`differs`, `values` — a
/// DB whose actual values differ — `only CPU`, and `time_only`, which the online window shows as
/// differing when "Ignore time stamps" is off).
pub fn annotate_report(
    project: &ProjectRef,
    program: Option<&ProgramRef>,
    sclbench: Result<&Path, &str>,
    report: &mut Report,
    origin: Origin,
) {
    let dir = project.path.as_deref().map(Path::new);
    let snap = dir.and_then(|d| crate::s7p_read::read_project(d).ok());
    let sync_root = sync::sync_folder(project).map(std::path::PathBuf::from);
    let disk = sync_root.as_deref().map(|r| {
        SyncDir::new(r, "git")
            .read_disk()
            .map(|(f, _)| f)
            .unwrap_or_default()
    });
    if let Some(d) = dir {
        super::status::annotate_sources(d, program, sclbench, snap.as_ref(), report);
    }
    let all: Vec<Block> = report.blocks.clone();
    let mut updates = Vec::new();
    for (i, block) in report.blocks.iter().enumerate() {
        if !matches!(
            block.verdict,
            Verdict::Differs | Verdict::Values | Verdict::OnlyCpu | Verdict::TimeOnly
        ) {
            continue;
        }
        let text = if block.verdict == Verdict::OnlyCpu {
            None
        } else {
            dir.and_then(|d| offline_text(d, block, program, disk.as_ref(), sclbench))
        };
        updates.push((
            i,
            hints_for(block, snap.as_ref(), program, text.as_deref(), &all, origin),
        ));
    }
    for (i, hints) in updates {
        report.blocks[i].restore = hints;
    }
    let marks = super::marks::read_project(project);
    for block in &mut report.blocks {
        block.positional = marks.get(&block.block.to_ascii_uppercase()).cloned();
        match &block.positional {
            Some(mark) if mark.code => {
                block.restore.positional = 0;
                block.restore.code_positional = Some((mark.members, mark.comments, mark.titles));
                block.restore.warnings = warnings_for(&block.restore, origin);
            }
            _ => block.restore.code_positional = None,
        }
    }
    let keeps = sync_root.as_deref().and_then(|root| {
        if !root.join(sync::SETTINGS).is_file() {
            return None;
        }
        let cli = match sclbench {
            Ok(path) => Ok(path.to_path_buf()),
            Err(why) => Err(why.to_string()),
        };
        let sync = SyncDir::new(root, "git").with_sclbench(cli);
        crate::ops::sclb::linked_keeps(&sync)
    });
    let folder = dir.and_then(|d| crate::s7p_read::program_folder(d, program));
    append_keep_warnings(report, keeps.as_ref(), folder.as_deref());
}

/// Adds the linked `.sclb`'s keep warning (or why it could not be asked) to each actionable
/// block's confirmation.
fn append_keep_warnings(
    report: &mut Report,
    keeps: Option<&crate::ops::sclb::LinkedKeeps>,
    folder: Option<&str>,
) {
    let Some(keeps) = keeps else {
        return;
    };
    for block in &mut report.blocks {
        if !matches!(
            block.verdict,
            Verdict::Differs | Verdict::Values | Verdict::OnlyCpu | Verdict::TimeOnly
        ) {
            continue;
        }
        let warning = keeps
            .refusal(folder, &block.block)
            .or_else(|| keeps.unknown_warning(&block.block));
        if let Some(line) = warning
            && !block.restore.warnings.contains(&line)
        {
            block.restore.warnings.push(line);
        }
    }
}

/// The next step for a take whose source update was refused because another block differs:
/// taking that block (and updating its source) then makes R on this block update its source.
/// Only an instance DB of the taken FB (or of an FB that holds it as a multi-instance) helps:
/// taking another differing block changes nothing for this block's source.
pub(super) fn next_step_after_stale(
    project_dir: &Path,
    program: Option<&ProgramRef>,
    block: &str,
    su: &SourceUpdate,
) -> Option<String> {
    let other = stale_other(block, su)?;
    let blocks = project_blocks(project_dir, program)?;
    if is_instance_db_of(&blocks, &other, block) {
        return Some(format!(
            "take {other}, then R on {block} updates the source"
        ));
    }
    let edges = super::common::dependency_edges(&blocks);
    if !super::common::related(&edges, &other, block)
        || !source_group_ready(project_dir, program, block, &other)
    {
        return None;
    }
    next_step_after_stale_in(block, &other, &blocks)
}

/// Whether taking `other` with "Update source" can update `block` too: both are units of the
/// same SCL source, `block` has a current "source not updated" record (which makes it a group
/// member), and their decoded blocks are related by a dependency (checked by the caller).
fn source_group_ready(
    project_dir: &Path,
    program: Option<&ProgramRef>,
    block: &str,
    other: &str,
) -> bool {
    let Some(program) = program else {
        return false;
    };
    let Ok(Some(src)) = super::source::find_for(project_dir, program, block) else {
        return false;
    };
    if src.kind != super::source::SourceKind::Scl {
        return false;
    }
    let symbols = super::source::symbol_map(project_dir, program);
    let has_other = sclbench_awl::split_source(&src.raw)
        .units
        .iter()
        .any(|unit| {
            super::common::unit_is_block(
                &super::common::unit_text(&unit.identifier),
                other,
                Some(&symbols),
            )
        });
    if !has_other {
        return false;
    }
    let snap = crate::s7p_read::read_project(project_dir).ok();
    let records = super::evidence::read_not_updated_for_project(project_dir);
    let valid = super::evidence::valid_not_updated_blocks(
        &records,
        snap.as_ref(),
        Some(program),
        &src.file_name,
    );
    valid.contains(&block.to_ascii_uppercase())
}

fn stale_other(block: &str, su: &SourceUpdate) -> Option<String> {
    if su.updated || su.state != SourceState::Stale {
        return None;
    }
    let rest = su.detail.strip_prefix("recompile differs: ")?;
    let other = rest.split(" differs").next()?.trim();
    if other.eq_ignore_ascii_case(block)
        || crate::blocks::parse_any_block(other).is_none()
        || crate::desktop::online_diff::is_siemens_block(other)
    {
        return None;
    }
    Some(other.to_string())
}

fn next_step_after_stale_in(block: &str, other: &str, blocks: &[S7Block]) -> Option<String> {
    if is_instance_db_of(blocks, other, block) {
        return Some(format!(
            "take {other}, then R on {block} updates the source"
        ));
    }
    let edges = super::common::dependency_edges(blocks);
    super::common::related(&edges, other, block)
        .then(|| format!("take {other} with Update source: it updates both"))
}

pub(super) fn project_blocks(
    project_dir: &Path,
    program: Option<&ProgramRef>,
) -> Option<Vec<S7Block>> {
    let folder = crate::s7p_read::program_folder(project_dir, program)?;
    let files = crate::s7p_read::load_shared_files(project_dir).ok()?;
    let project = sclbench_s7p::Project::from_files(files).ok()?;
    project.blocks(Some(&folder)).ok()
}

/// Whether `other` is an instance DB of `taken` or of an FB that holds `taken` as a
/// multi-instance.
fn is_instance_db_of(blocks: &[S7Block], other: &str, taken: &str) -> bool {
    let block_name = |b: &S7Block| crate::s7p_read::any_block_name(b);
    let Some(db) = blocks
        .iter()
        .find(|b| block_name(b).is_some_and(|name| name.eq_ignore_ascii_case(other)))
    else {
        return false;
    };
    if db.kind != BlockType::Db {
        return false;
    }
    let Some(data) = db.subblocks.iter().find(|s| s.kind == SubblockKind::DbData) else {
        return false;
    };
    let Some(origin) = sclbench_mc7::db_origin(&data.interface) else {
        return false;
    };
    let origin_name = match origin {
        sclbench_mc7::DbOrigin::Fb(number) => format!("FB{number}"),
        sclbench_mc7::DbOrigin::Sfb(number) => format!("SFB{number}"),
        sclbench_mc7::DbOrigin::Global | sclbench_mc7::DbOrigin::Udt(_) => return false,
    };
    if origin_name.eq_ignore_ascii_case(taken) {
        return true;
    }
    let Some(holder) = blocks.iter().find(|b| {
        b.kind == BlockType::Fb
            && block_name(b).is_some_and(|name| name.eq_ignore_ascii_case(&origin_name))
    }) else {
        return false;
    };
    let Some(code) = holder
        .subblocks
        .iter()
        .find(|s| s.kind == SubblockKind::FbCode)
    else {
        return false;
    };
    let Some(iface) = sclbench_mc7::Interface::try_from_ssbpart(&code.interface) else {
        return false;
    };
    iface.instance_blocks().iter().any(|inst| match inst.kind {
        sclbench_mc7::BlockKind::Fb => format!("FB{}", inst.number).eq_ignore_ascii_case(taken),
        sclbench_mc7::BlockKind::Sfb => format!("SFB{}", inst.number).eq_ignore_ascii_case(taken),
        _ => false,
    })
}

/// The offline text of `block`: the sync folder's file when it has one, else `sclbench project
/// stl` (the complete generated text, header included).
fn offline_text(
    project_dir: &Path,
    block: &Block,
    program: Option<&ProgramRef>,
    disk: Option<&std::collections::BTreeMap<String, sync::File>>,
    sclbench: Result<&Path, &str>,
) -> Option<String> {
    if let Some(files) = disk
        && let Some((_, f)) = files
            .iter()
            .find(|(k, _)| split_key(k).1.eq_ignore_ascii_case(&block.block))
    {
        return Some(f.text.clone());
    }
    let exe = sclbench.ok()?;
    let folder = crate::s7p_read::program_folder(project_dir, program);
    stl_text(exe, project_dir, &block.block, folder.as_deref())
}

/// The hints of one block (`text`: its offline text when it has one).
pub fn hints_for(
    block: &Block,
    snap: Option<&ProjectSnap>,
    program: Option<&ProgramRef>,
    text: Option<&str>,
    all: &[Block],
    origin: Origin,
) -> RestoreHints {
    let in_project = block.verdict != Verdict::OnlyCpu;
    let is_db = block.block.to_ascii_uppercase().starts_with("DB");
    let source = if in_project {
        source_of(block, snap, program)
    } else {
        None
    };
    let source_note = source.as_deref().and_then(|src| {
        (block.block.to_ascii_uppercase().starts_with("OB") && src.starts_with("SCL "))
            .then(|| OB_SCL_NOTE.to_string())
    });
    let instance_fb = if is_db {
        text.and_then(instance_fb)
    } else {
        None
    };
    let fb_differs = instance_fb.as_deref().is_some_and(|fb| {
        all.iter()
            .find(|b| b.block.eq_ignore_ascii_case(fb))
            .is_none_or(|b| b.status() != Status::Equal)
    });
    let know_how_protect = in_project && text.is_some_and(hides_code);
    let mut hints = RestoreHints {
        in_project,
        db: is_db,
        source: source.clone(),
        source_note,
        instance_fb: instance_fb.clone(),
        fb_differs,
        know_how_protect,
        positional: 0,
        code_positional: None,
        warnings: Vec::new(),
    };
    hints.warnings = warnings_for(&hints, origin);
    hints
}

fn source_of(
    block: &Block,
    snap: Option<&ProjectSnap>,
    program: Option<&ProgramRef>,
) -> Option<String> {
    let snap = snap?;
    let p = snap.programs.iter().find(|p| {
        program.is_none_or(|want| {
            p.program.name.eq_ignore_ascii_case(&want.name)
                && (want.parent.is_empty() || p.program.parent.eq_ignore_ascii_case(&want.parent))
        })
    })?;
    for src in p.sources.values() {
        if src
            .defined_blocks
            .iter()
            .any(|b| b.eq_ignore_ascii_case(&block.block))
        {
            let kind = match src.kind {
                SourceKind::Scl => "SCL",
                SourceKind::Awl => "STL",
            };
            return Some(format!("{kind} {}.{}", src.name, src.kind.extension()));
        }
    }
    None
}

/// The FB an instance DB's text names (`FB 114`, `FB114` in its header before the declarations).
pub(crate) fn instance_fb(text: &str) -> Option<String> {
    for line in text.lines().map(str::trim) {
        let upper = line.to_ascii_uppercase();
        if upper.starts_with("VAR") || upper == "BEGIN" || upper == "STRUCT" {
            break;
        }
        let words: Vec<&str> = upper.split_whitespace().collect();
        for (i, w) in words.iter().enumerate() {
            let digits = if *w == "FB" {
                words.get(i + 1).copied()
            } else {
                w.strip_prefix("FB")
            };
            if let Some(d) = digits
                && !d.is_empty()
                && d.bytes().all(|b| b.is_ascii_digit())
            {
                return Some(format!("FB{}", d.trim_start_matches('0')));
            }
        }
    }
    None
}

/// The reason a take cannot refresh a source through the lifter: it lifts only FCs and FBs.
pub const OB_SCL_NOTE: &str =
    "an OB in SCL cannot be updated from the taken block (only FCs and FBs are lifted)";

/// The warnings of the confirmation, in words; computed from [`RestoreHints`].
pub fn warnings(h: &RestoreHints) -> Vec<String> {
    warnings_for(h, Origin::Cpu)
}

/// The warnings for the comparison `origin` shows: the same facts, with the source called
/// `upload` instead of `CPU` for the upload comparison.
pub fn warnings_for(h: &RestoreHints, origin: Origin) -> Vec<String> {
    let word = origin.take_source();
    let the = format!("the {word}");
    let mut out = Vec::new();
    if let Some(src) = &h.source {
        if let Some(note) = &h.source_note {
            out.push(format!(
                "block has source {src} in Sources: {note}; checkbox 'Update source' is off"
            ));
        } else {
            out.push(format!(
                "block has source {src} in Sources: the block's fragment can be updated (checkbox 'Update source')"
            ));
        }
    }
    if h.db {
        if h.in_project {
            out.push(format!(
                "DB: structure and attributes come from {the}; with project startup values kept, members with matching path and type keep the project's values and {the}'s current values are not transferred; without it the whole DB comes from {the}, including its current values ({word} initial values unavailable)"
            ));
        } else {
            out.push(format!(
                "DB only in {word}: no project startup values to keep; the whole DB comes from {the}, including its current values ({word} initial values unavailable)"
            ));
        }
    }
    if let Some(fb) = &h.instance_fb {
        if h.fb_differs {
            out.push(format!(
                "instance DB of {fb}, and {fb} differs from {the}: a time stamp conflict is possible"
            ));
        } else {
            out.push(format!("instance DB of {fb}: {fb} matches {the}"));
        }
    }
    if h.know_how_protect {
        out.push("KNOW_HOW_PROTECT: protection kept (info)".into());
    }
    if h.positional > 0 {
        out.push(positional_warning_for(h.positional, origin));
    }
    if let Some((names, comments, titles)) = h.code_positional {
        out.push(code_positional_warning(names, comments, titles));
    }
    out
}

/// The warning of a DB whose written structure takes the source's positional names.
pub fn positional_warning(count: usize) -> String {
    positional_warning_for(count, Origin::Cpu)
}

pub fn positional_warning_for(count: usize, origin: Origin) -> String {
    format!(
        "{count} members get positional names (STATn): the {} layout is not in the project",
        origin.take_source()
    )
}

/// The warning of a marked code block whose project backup holds names, comments and titles
/// `M` brings back.
pub fn code_positional_warning(names: usize, comments: usize, titles: usize) -> String {
    format!(
        "{names} names, {comments} comments, {titles} titles are in the project backup, M brings them back"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::desktop::online_diff::{Cpu, Offline, RestoreHints};
    fn block(name: &str, verdict: Verdict) -> Block {
        Block {
            block: name.into(),
            verdict,
            fields: vec![],
            cpu: Some(Cpu::default()),
            offline: (verdict != Verdict::OnlyCpu).then(Offline::default),
            step7: String::new(),
            notes: Vec::new(),
            restore: RestoreHints::default(),
            source: Default::default(),
            positional: None,
        }
    }

    #[test]
    fn warnings_are_computed_from_the_facts() {
        let h = RestoreHints {
            in_project: true,
            db: true,
            source: Some("SCL pump.scl".into()),
            source_note: None,
            instance_fb: Some("FB10".into()),
            fb_differs: true,
            know_how_protect: true,
            positional: 3,
            code_positional: None,
            warnings: vec![],
        };
        let w = warnings(&h);
        assert!(w[0].contains("SCL pump.scl") && w[0].contains("Update source"));
        let awl = RestoreHints {
            source: Some("STL batch001.awl".into()),
            ..RestoreHints::default()
        };
        assert!(warnings(&awl)[0].contains("Update source"));
        assert!(w[1].contains("project startup values"));
        assert!(w[2].contains("FB10") && w[2].contains("differs"));
        assert!(w[3].contains("KNOW_HOW_PROTECT") && w[3].contains("protection kept"));
        assert_eq!(
            w[4],
            "3 members get positional names (STATn): the CPU layout is not in the project"
        );
        let only = RestoreHints {
            in_project: false,
            db: true,
            ..RestoreHints::default()
        };
        assert!(warnings(&only)[0].contains("DB only in CPU"));
        assert!(warnings(&RestoreHints::default()).is_empty());
        let u = warnings_for(&h, Origin::Upload);
        assert!(u[1].contains("structure and attributes come from the upload"));
        assert!(u[2].contains("differs from the upload"));
        assert!(u[4].ends_with("the upload layout is not in the project"));
        let code = RestoreHints {
            in_project: true,
            code_positional: Some((3, 2, 1)),
            ..RestoreHints::default()
        };
        assert_eq!(
            warnings(&code),
            vec!["3 names, 2 comments, 1 titles are in the project backup, M brings them back"]
        );
        assert_eq!(
            warnings_for(&code, Origin::Upload),
            vec!["3 names, 2 comments, 1 titles are in the project backup, M brings them back"]
        );
    }

    #[test]
    fn the_instance_fb_is_read_from_the_db_header() {
        let text = "DATA_BLOCK DB 126\nTITLE =\nVERSION : 0.0\n FB 114\n VAR_INPUT\n";
        assert_eq!(instance_fb(text).as_deref(), Some("FB114"));
        assert_eq!(
            instance_fb("DATA_BLOCK DB 126 FB114\nBEGIN\n").as_deref(),
            Some("FB114")
        );
        assert_eq!(instance_fb("DATA_BLOCK DB 126\nTITLE =\nBEGIN\n"), None);
    }

    #[test]
    fn a_block_of_the_report_keeps_its_hints_by_name() {
        let all = [
            block("FB114", Verdict::OnlyCpu),
            block("DB126", Verdict::OnlyCpu),
        ];
        let db = &all[1];
        let text = "DATA_BLOCK DB 126\nTITLE =\n FB 114\nBEGIN\n";
        let h = hints_for(db, None, None, Some(text), &all, Origin::Cpu);
        assert!(h.db && !h.in_project && h.fb_differs);
        assert_eq!(h.instance_fb.as_deref(), Some("FB114"));
    }

    #[test]
    fn a_source_that_cannot_be_updated_says_so_before_the_take() {
        let h = RestoreHints {
            in_project: true,
            source: Some("SCL 90_10_ob.scl".into()),
            source_note: Some(OB_SCL_NOTE.into()),
            ..RestoreHints::default()
        };
        let lines = warnings(&h);
        assert!(
            lines[0].contains("cannot be updated from the taken block")
                && lines[0].contains("only FCs and FBs are lifted")
                && lines[0].contains("checkbox 'Update source' is off"),
            "{lines:?}"
        );
    }
    fn s7_block(
        kind: BlockType,
        number: u32,
        sub_kind: SubblockKind,
        interface: Vec<u8>,
    ) -> S7Block {
        S7Block {
            problems: Vec::new(),
            id: String::new(),
            kind,
            number,
            language: sclbench_s7p::Language::Stl,
            family: Vec::new(),
            name: Vec::new(),
            author: Vec::new(),
            version: Vec::new(),
            subblocks: vec![sclbench_s7p::Subblock {
                attributes: 0,
                password: 0,
                kind: sub_kind,
                instance_access: None,
                language: sclbench_s7p::Language::Stl,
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

    fn db_block(number: u32, interface: Vec<u8>) -> S7Block {
        s7_block(BlockType::Db, number, SubblockKind::DbData, interface)
    }

    fn stale_update(detail: &str) -> SourceUpdate {
        SourceUpdate {
            state: SourceState::Stale,
            detail: detail.into(),
            updated: false,
            file: Some("batch005.scl".into()),
            with: Vec::new(),
        }
    }

    #[test]
    fn a_stale_source_names_the_next_take_and_r_step() {
        let su = stale_update("recompile differs: DB226 differs: LAYOUT, VALUES");
        let blocks = [db_block(226, vec![0x0a, 0xc9, 0, 0])];
        assert_eq!(
            next_step_after_stale_in("FB201", "DB226", &blocks).as_deref(),
            Some("take DB226, then R on FB201 updates the source")
        );
        let own = SourceUpdate {
            detail: "recompile differs: FB201 differs: MC5CODE".into(),
            ..su.clone()
        };
        assert_eq!(stale_other("FB201", &own), None);
        let lift = SourceUpdate {
            detail: "a declaration of type STAT39, not supported yet".into(),
            ..su.clone()
        };
        assert_eq!(stale_other("FB201", &lift), None);
        let updated = SourceUpdate {
            updated: true,
            state: SourceState::Match,
            ..su
        };
        assert_eq!(stale_other("FB201", &updated), None);
    }

    #[test]
    fn a_hint_is_not_given_for_an_equal_other_block_that_is_no_instance_db() {
        let su = stale_update("recompile differs: FC215 differs: MC5CODE");
        let blocks = [
            db_block(226, vec![0x0a, 0xc9, 0, 0]),
            db_block(220, vec![0x0a, 0xca, 0, 0]),
        ];
        assert_eq!(stale_other("FB203", &su).as_deref(), Some("FC215"));
        assert_eq!(next_step_after_stale_in("FB203", "FC215", &blocks), None);
        // an instance DB of another FB is no help either
        let other_db = stale_update("recompile differs: DB220 differs: LAYOUT, VALUES");
        assert_eq!(stale_other("FB201", &other_db).as_deref(), Some("DB220"));
        assert_eq!(next_step_after_stale_in("FB201", "DB220", &blocks), None);
    }

    #[test]
    fn a_hint_is_given_for_an_instance_db_of_an_fb_holding_the_taken_fb() {
        // FB 300 holds FB 201 as a multi-instance; DB 300 is its instance DB.
        let holder = s7_block(
            BlockType::Fb,
            300,
            SubblockKind::FbCode,
            vec![
                0x01, 0x00, 0x00, 0x10, 0x00, 0x00, 0x00, 0x05, 0x01, 0x05, 0x02, 0x15, 0xc9, 0x00,
                0x11, 0x04, 0x03, 0x05, 0x01, 0x05, 0x02, 0x05, 0x04, 0x00,
            ],
        );
        let blocks = [holder, db_block(300, vec![0x0a, 0x2c, 0x01, 0])];
        assert_eq!(
            next_step_after_stale_in("FB201", "DB300", &blocks).as_deref(),
            Some("take DB300, then R on FB201 updates the source")
        );
    }
    #[test]
    fn the_confirmation_names_a_kept_block_and_an_unasked_store() {
        use crate::ops::sclb::{KeepRow, LinkedKeeps};
        let report = || Report {
            listed: None,
            cpu_project: None,
            program: None,
            module_state: None,
            counts: Default::default(),
            stale_offline_columns: Vec::new(),
            upload: None,
            upload_compared: None,
            blocks: vec![block("FC1", Verdict::Differs)],
        };
        let keeps = LinkedKeeps {
            sclb: "PLANT.sclb".into(),
            blocks: vec![KeepRow {
                folder: "00000001".into(),
                block: "FC1".into(),
            }],
            why_not: None,
        };
        let mut r = report();
        append_keep_warnings(&mut r, Some(&keeps), Some("00000001"));
        assert_eq!(
            r.blocks[0].restore.warnings,
            [
                "FC1 is kept as the original in PLANT.sclb: use the restored source again (withdraw) first"
            ]
        );
        let unknown = LinkedKeeps {
            sclb: "PLANT.sclb".into(),
            blocks: Vec::new(),
            why_not: Some("database is locked".into()),
        };
        let mut r = report();
        append_keep_warnings(&mut r, Some(&unknown), Some("00000001"));
        let warning = &r.blocks[0].restore.warnings[0];
        assert!(warning.contains("FC1"), "{warning}");
        assert!(warning.contains("PLANT.sclb"), "{warning}");
        assert!(warning.contains("database is locked"), "{warning}");
        assert!(warning.contains("not checked"), "{warning}");
    }
}
