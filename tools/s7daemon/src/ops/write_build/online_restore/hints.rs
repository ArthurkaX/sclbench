//! What the confirmation and the status line of "Take from CPU" say of a block, computed from
//! the project's sources, the block's text and the comparison: no fixed warnings.

use super::common::{hides_code, stl_text};
use crate::desktop::online_diff::{Block, Origin, Report, RestoreHints, Status, Verdict};
use crate::desktop::selection::ProgramRef;
use crate::desktop::title::ProjectRef;
use crate::s7p_read::ProjectSnap;
use crate::sources::SourceKind;
use crate::sync::{self, SyncDir, split_key};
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
                block.restore.code_positional = Some((mark.members, mark.comments));
                block.restore.warnings = warnings_for(&block.restore, origin);
            }
            _ => block.restore.code_positional = None,
        }
    }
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
        out.push(format!(
            "block has source {src} in Sources: the block's fragment can be updated (checkbox 'Update source')"
        ));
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
    if let Some((names, comments)) = h.code_positional {
        out.push(code_positional_warning(names, comments, origin));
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

/// The warning of a marked code block whose backup holds names and comments `M` brings back.
pub fn code_positional_warning(names: usize, comments: usize, origin: Origin) -> String {
    let backup = match origin {
        Origin::Upload => "the upload backup",
        _ => "the backup",
    };
    format!("{names} names and {comments} comments are in {backup}, M brings them back")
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
            code_positional: Some((3, 2)),
            ..RestoreHints::default()
        };
        assert_eq!(
            warnings(&code),
            vec!["3 names and 2 comments are in the backup, M brings them back"]
        );
        assert_eq!(
            warnings_for(&code, Origin::Upload),
            vec!["3 names and 2 comments are in the upload backup, M brings them back"]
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
}
