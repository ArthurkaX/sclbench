//! Which source units were proved equal to their blocks when s7daemon updated a
//! source: the updated block (checked before the write) and the other units of
//! that source whose bytes did not change and whose blocks were in step before
//! the update. Kept in the sync folder's persistent state
//! (`.git/s7sync/source-matches.tsv`, beside `positional.tsv`, no git history),
//! so a fresh status after a daemon restart does not call those untouched
//! blocks stale only because the source file's save time moved. Each record
//! hashes the normalized unit text and carries a content fingerprint of the
//! block (its MC7 code and interface, for a DB its values and layout), bound
//! to the program and source file: a later edit of that unit, or a block that
//! is no longer the one the evidence was made for, no longer matches and shows
//! stale again. A block that cannot be read has no evidence. A record in the
//! old three-column form has no program or block fingerprint and is ignored.
//!
//! Beside it (`.git/s7sync/source-not-updated.tsv`) are blocks a take replaced without
//! updating their source: program, source file, block, unit hash, block content and the
//! reason (a refusal's text, or `block taken without its source`). A fresh status shows such a
//! block stale while the unit and block content still match, whatever the time stamps say, and
//! a successful source update or an edit of unit or block ends the record.

use super::common::{unit_block_name, unit_text};
use crate::blocks::{decode, normalize};
use crate::desktop::selection::ProgramRef;
use crate::s7p_read::{ProgramSnap, ProjectSnap};
use sclbench_awl::split_source;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// The evidence file under `.git/s7sync/`.
pub const SOURCE_MATCHES: &str = "source-matches.tsv";
/// Blocks taken without their source, beside the match evidence.
pub const SOURCE_NOT_UPDATED: &str = "source-not-updated.tsv";
pub(super) const NOT_UPDATED_DETAIL: &str = "block taken without its source";

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Match {
    program: String,
    parent: String,
    file: String,
    block: String,
    hash: String,
    content: String,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct NotUpdated {
    program: String,
    parent: String,
    file: String,
    block: String,
    hash: String,
    content: String,
    detail: String,
}

/// The block fingerprints read after a successful update, with the program as the project's
/// files name it; the session memory is bound to the same fingerprint.
pub(super) struct Recorded {
    pub(super) program: ProgramRef,
    pub(super) contents: BTreeMap<String, String>,
}

fn file(root: &Path) -> PathBuf {
    root.join(".git").join("s7sync").join(SOURCE_MATCHES)
}

fn not_updated_file(root: &Path) -> PathBuf {
    root.join(".git").join("s7sync").join(SOURCE_NOT_UPDATED)
}

fn sync_root(project_dir: &Path) -> Option<PathBuf> {
    let project = crate::desktop::title::ProjectRef::from_path(&project_dir.display().to_string());
    crate::sync::sync_folder(&project).map(PathBuf::from)
}

fn same_program(m: &Match, program: &ProgramRef) -> bool {
    m.program.eq_ignore_ascii_case(&program.name) && m.parent.eq_ignore_ascii_case(&program.parent)
}

fn same_file(m: &Match, program: &ProgramRef, file: &str) -> bool {
    same_program(m, program) && m.file.eq_ignore_ascii_case(file)
}

fn same_program_not_updated(m: &NotUpdated, program: &ProgramRef) -> bool {
    m.program.eq_ignore_ascii_case(&program.name) && m.parent.eq_ignore_ascii_case(&program.parent)
}

fn same_file_not_updated(m: &NotUpdated, program: &ProgramRef, file: &str) -> bool {
    same_program_not_updated(m, program) && m.file.eq_ignore_ascii_case(file)
}

fn program_matches(program: &str, parent: &str, want: &ProgramRef) -> bool {
    program.eq_ignore_ascii_case(&want.name)
        && (want.parent.is_empty() || parent.eq_ignore_ascii_case(&want.parent))
}

/// The evidence beside the project folder, for every program of the project.
pub(super) fn read_for_project(project_dir: &Path) -> Vec<Match> {
    sync_root(project_dir)
        .map(|root| read(&root))
        .unwrap_or_default()
}

fn read(root: &Path) -> Vec<Match> {
    let Ok(text) = std::fs::read_to_string(file(root)) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for line in text.lines() {
        let parts: Vec<&str> = line.split('\t').collect();
        let [program, parent, source, block, hash, content] = parts.as_slice() else {
            continue;
        };
        if program.trim().is_empty()
            || source.trim().is_empty()
            || block.trim().is_empty()
            || hash.trim().is_empty()
            || content.trim().is_empty()
        {
            continue;
        }
        out.push(Match {
            program: program.trim().to_string(),
            parent: parent.trim().to_string(),
            file: source.trim().to_string(),
            block: block.trim().to_ascii_uppercase(),
            hash: hash.trim().to_ascii_lowercase(),
            content: content.trim().to_string(),
        });
    }
    out
}

fn write(root: &Path, all: &[Match]) -> Result<(), String> {
    let path = file(root);
    if all.is_empty() {
        return match std::fs::remove_file(&path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                Err(format!("{}: {e}", path.display()))
            }
            _ => Ok(()),
        };
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    let mut text = String::new();
    let mut sorted: Vec<&Match> = all.iter().collect();
    sorted.sort();
    for m in sorted {
        text.push_str(&format!(
            "{}\t{}\t{}\t{}\t{}\t{}\n",
            m.program, m.parent, m.file, m.block, m.hash, m.content
        ));
    }
    std::fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))
}

/// The not-updated records beside the project folder, for every program of the project.
pub(super) fn read_not_updated_for_project(project_dir: &Path) -> Vec<NotUpdated> {
    sync_root(project_dir)
        .map(|root| read_not_updated(&root))
        .unwrap_or_default()
}

fn read_not_updated(root: &Path) -> Vec<NotUpdated> {
    let Ok(text) = std::fs::read_to_string(not_updated_file(root)) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for line in text.lines() {
        let parts: Vec<&str> = line.split('\t').collect();
        let [program, parent, source, block, hash, content, detail] = parts.as_slice() else {
            continue;
        };
        if program.trim().is_empty()
            || source.trim().is_empty()
            || block.trim().is_empty()
            || hash.trim().is_empty()
            || content.trim().is_empty()
        {
            continue;
        }
        let detail = detail.trim();
        out.push(NotUpdated {
            program: program.trim().to_string(),
            parent: parent.trim().to_string(),
            file: source.trim().to_string(),
            block: block.trim().to_ascii_uppercase(),
            hash: hash.trim().to_ascii_lowercase(),
            content: content.trim().to_string(),
            detail: if detail.is_empty() {
                NOT_UPDATED_DETAIL.to_string()
            } else {
                detail.to_string()
            },
        });
    }
    out
}

fn write_not_updated(root: &Path, all: &[NotUpdated]) -> Result<(), String> {
    let path = not_updated_file(root);
    if all.is_empty() {
        return match std::fs::remove_file(&path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                Err(format!("{}: {e}", path.display()))
            }
            _ => Ok(()),
        };
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    let mut text = String::new();
    let mut sorted: Vec<&NotUpdated> = all.iter().collect();
    sorted.sort();
    for m in sorted {
        text.push_str(&format!(
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
            m.program, m.parent, m.file, m.block, m.hash, m.content, m.detail
        ));
    }
    std::fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Keeps a "source not updated" record after a take whose block content changed but whose
/// source was not updated (unticked, refused or failed). The same content before and after
/// leaves the file alone (an existing record stays); `after` must be readable to record it.
#[allow(clippy::too_many_arguments)]
pub(super) fn record_not_updated(
    project_dir: &Path,
    program: &ProgramRef,
    file: &str,
    block: &str,
    hash: &str,
    before: Option<&str>,
    after: Option<&str>,
    detail: Option<&str>,
) -> Result<(), String> {
    let Some(after) = after else {
        return Ok(());
    };
    if before == Some(after) {
        return Ok(());
    }
    if !project_dir.is_dir() {
        return Ok(());
    }
    let Some(root) = sync_root(project_dir) else {
        return Ok(());
    };
    let detail = detail
        .map(one_line)
        .filter(|d| !d.is_empty())
        .unwrap_or_else(|| NOT_UPDATED_DETAIL.to_string());
    let mut all = read_not_updated(&root);
    all.retain(|m| !(same_program_not_updated(m, program) && m.block.eq_ignore_ascii_case(block)));
    all.push(NotUpdated {
        program: program.name.clone(),
        parent: program.parent.clone(),
        file: file.to_string(),
        block: block.to_ascii_uppercase(),
        hash: hash.to_ascii_lowercase(),
        content: after.to_string(),
        detail,
    });
    write_not_updated(&root, &all)
}

/// Ends a not-updated record after a successful source update of `block`.
pub(super) fn clear_not_updated(
    project_dir: &Path,
    program: &ProgramRef,
    file: Option<&str>,
    block: &str,
) -> Result<(), String> {
    if !project_dir.is_dir() {
        return Ok(());
    }
    let Some(root) = sync_root(project_dir) else {
        return Ok(());
    };
    let mut all = read_not_updated(&root);
    let before = all.len();
    all.retain(|m| {
        !(program_matches(&m.program, &m.parent, program)
            && m.block.eq_ignore_ascii_case(block)
            && file.is_none_or(|f| m.file.eq_ignore_ascii_case(f)))
    });
    if all.len() == before {
        return Ok(());
    }
    write_not_updated(&root, &all)
}

/// The normalized-text hash of one unit.
pub(super) fn unit_hash(raw: &[u8]) -> String {
    let text = normalize(&decode(raw));
    let mut h = crate::util::Sha256::new();
    h.update(text.as_bytes());
    h.finish_hex()
}

/// Every recognised block of a source and its unit's hash.
pub(super) fn unit_hashes(
    raw: &[u8],
    symbols: &BTreeMap<String, String>,
) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for unit in split_source(raw).units {
        let ident = unit_text(&unit.identifier);
        if let Some(name) = unit_block_name(&ident, symbols) {
            out.insert(name.to_ascii_uppercase(), unit_hash(&unit.source));
        }
    }
    out
}

fn snap_program<'a>(
    snap: &'a ProjectSnap,
    program: Option<&ProgramRef>,
) -> Option<&'a ProgramSnap> {
    snap.programs.iter().find(|p| {
        program.is_none_or(|want| {
            p.program.name.eq_ignore_ascii_case(&want.name)
                && (want.parent.is_empty() || p.program.parent.eq_ignore_ascii_case(&want.parent))
        })
    })
}

fn unit_hash_in_prog(prog: &ProgramSnap, file: &str, block: &str) -> Option<String> {
    let text = prog
        .sources
        .values()
        .find(|src| format!("{}.{}", src.name, src.kind.extension()).eq_ignore_ascii_case(file))
        .and_then(|src| src.text.as_deref())?;
    for unit in split_source(text.as_bytes()).units {
        let ident = unit_text(&unit.identifier);
        if unit_block_name(&ident, &prog.symbol_to_block)
            .is_some_and(|name| name.eq_ignore_ascii_case(block))
        {
            return Some(unit_hash(&unit.source));
        }
    }
    None
}

/// Whether the persisted evidence still matches `block`'s current unit in `file` and its
/// current content fingerprint in `program`.
pub(super) fn matches(
    all: &[Match],
    program: &ProgramRef,
    file: &str,
    block: &str,
    hash: &str,
    content: &str,
) -> bool {
    all.iter().any(|m| {
        same_file(m, program, file)
            && m.block.eq_ignore_ascii_case(block)
            && m.hash.eq_ignore_ascii_case(hash)
            && m.content.eq_ignore_ascii_case(content)
    })
}

/// Whether the persisted evidence accepts `block` in `file` from the project snapshot: the
/// program, source unit text and block content must all still be what the evidence recorded.
pub(super) fn matches_snap(
    all: &[Match],
    snap: Option<&ProjectSnap>,
    program: Option<&ProgramRef>,
    file: &str,
    block: &str,
) -> bool {
    let Some((program, hash, content)) = snap_match_parts(snap, program, file, block) else {
        return false;
    };
    matches(all, &program, file, block, &hash, &content)
}

fn snap_match_parts(
    snap: Option<&ProjectSnap>,
    program: Option<&ProgramRef>,
    file: &str,
    block: &str,
) -> Option<(ProgramRef, String, String)> {
    let snap = snap?;
    let prog = snap_program(snap, program)?;
    let content = prog
        .blocks
        .get(&block.to_ascii_uppercase())
        .and_then(|b| b.content.as_deref())?;
    let hash = unit_hash_in_prog(prog, file, block)?;
    Some((prog.program.clone(), hash, content.to_string()))
}

/// Whether a "source not updated" record still matches `block`'s unit text and block content;
/// returns the reason to show.
pub(super) fn matches_not_updated(
    all: &[NotUpdated],
    program: &ProgramRef,
    file: &str,
    block: &str,
    hash: &str,
    content: &str,
) -> Option<String> {
    all.iter()
        .find(|m| {
            same_file_not_updated(m, program, file)
                && m.block.eq_ignore_ascii_case(block)
                && m.hash.eq_ignore_ascii_case(hash)
                && m.content.eq_ignore_ascii_case(content)
        })
        .map(|m| m.detail.clone())
}

/// The reason from a "source not updated" record matching the snapshot's current unit text
/// and block content, if any.
pub(super) fn matches_not_updated_snap(
    all: &[NotUpdated],
    snap: Option<&ProjectSnap>,
    program: Option<&ProgramRef>,
    file: &str,
    block: &str,
) -> Option<String> {
    let (program, hash, content) = snap_match_parts(snap, program, file, block)?;
    matches_not_updated(all, &program, file, block, &hash, &content)
}

/// The blocks of `file` whose "source not updated" record still matches the snapshot's unit
/// text and block content: the units a grouped source update can lift.
pub(super) fn valid_not_updated_blocks(
    all: &[NotUpdated],
    snap: Option<&ProjectSnap>,
    program: Option<&ProgramRef>,
    file: &str,
) -> BTreeSet<String> {
    let Some(snap) = snap else {
        return BTreeSet::new();
    };
    let Some(prog) = snap_program(snap, program) else {
        return BTreeSet::new();
    };
    let mut out = BTreeSet::new();
    for m in all {
        if !same_file_not_updated(m, &prog.program, file) {
            continue;
        }
        let Some(hash) = unit_hash_in_prog(prog, file, &m.block) else {
            continue;
        };
        let Some(content) = prog
            .blocks
            .get(&m.block.to_ascii_uppercase())
            .and_then(|b| b.content.as_deref())
        else {
            continue;
        };
        if m.hash.eq_ignore_ascii_case(&hash) && m.content.eq_ignore_ascii_case(content) {
            out.insert(m.block.to_ascii_uppercase());
        }
    }
    out
}

/// Whether the snapshot can check `block`'s unit hash and content in `file` (program,
/// block and source present).
pub(super) fn snap_has_block(
    snap: Option<&ProjectSnap>,
    program: Option<&ProgramRef>,
    file: &str,
    block: &str,
) -> bool {
    snap_match_parts(snap, program, file, block).is_some()
}

/// Whether any "source not updated" record names `block`, whatever its unit hash or block
/// content (the conservative answer when the project snapshot cannot be read).
pub(super) fn has_not_updated(all: &[NotUpdated], program: &ProgramRef, block: &str) -> bool {
    all.iter().any(|m| {
        program_matches(&m.program, &m.parent, program) && m.block.eq_ignore_ascii_case(block)
    })
}

/// Whether any evidence record names `block` of `file` in `program`.
#[cfg(test)]
pub(super) fn contains(all: &[Match], program: &ProgramRef, file: &str, block: &str) -> bool {
    all.iter()
        .any(|m| same_file(m, program, file) && m.block.eq_ignore_ascii_case(block))
}

#[cfg(test)]
pub(super) fn contains_not_updated(
    all: &[NotUpdated],
    program: &ProgramRef,
    file: &str,
    block: &str,
) -> bool {
    all.iter()
        .any(|m| same_file_not_updated(m, program, file) && m.block.eq_ignore_ascii_case(block))
}

/// Records the evidence after s7daemon successfully updated `target` in `file`: the target
/// (its write was verified) and every other unit whose bytes did not change, whose block was
/// either in step before the update or already covered by evidence for the same unit text,
/// and whose block still has the content fingerprint that evidence was made for. The target's
/// block fingerprint is read now (after the copy and the source update); a block that cannot
/// be read is left without evidence.
#[allow(clippy::too_many_arguments)]
pub(super) fn record_update(
    project_dir: &Path,
    program: &ProgramRef,
    file: &str,
    old_raw: &[u8],
    new_raw: &[u8],
    target: &str,
    symbols: &BTreeMap<String, String>,
    before_in_step: &BTreeSet<String>,
) -> Result<Recorded, String> {
    let targets: BTreeSet<String> = [target.to_ascii_uppercase()].into_iter().collect();
    record_update_targets(
        project_dir,
        program,
        file,
        old_raw,
        new_raw,
        &targets,
        symbols,
        before_in_step,
    )
}

/// Like [`record_update`] for a grouped update: every member in `targets` is recorded and its
/// "source not updated" record is ended.
#[allow(clippy::too_many_arguments)]
pub(super) fn record_update_targets(
    project_dir: &Path,
    program: &ProgramRef,
    file: &str,
    old_raw: &[u8],
    new_raw: &[u8],
    targets: &BTreeSet<String>,
    symbols: &BTreeMap<String, String>,
    before_in_step: &BTreeSet<String>,
) -> Result<Recorded, String> {
    let (program, contents) = match crate::s7p_read::block_fingerprints(project_dir, program) {
        Ok(found) => found,
        Err(why) => {
            if project_dir.is_dir()
                && let Some(root) = sync_root(project_dir)
            {
                let previous = read(&root);
                let kept: Vec<Match> = previous
                    .into_iter()
                    .filter(|m| {
                        !(m.program.eq_ignore_ascii_case(&program.name)
                            && (program.parent.is_empty()
                                || m.parent.eq_ignore_ascii_case(&program.parent))
                            && m.file.eq_ignore_ascii_case(file))
                    })
                    .collect();
                if let Err(e) = write(&root, &kept) {
                    return Err(format!("{why}; clearing evidence: {e}"));
                }
                for target in targets {
                    if let Err(e) = clear_not_updated(project_dir, program, Some(file), target) {
                        crate::ops::sclbench_exe::daemon_log(&format!(
                            "source not updated evidence: {e}"
                        ));
                    }
                }
            }
            return Err(why);
        }
    };
    if project_dir.is_dir()
        && let Some(root) = sync_root(project_dir)
    {
        record_into(
            &root,
            &program,
            file,
            old_raw,
            new_raw,
            targets,
            symbols,
            before_in_step,
            &contents,
        )?;
    }
    Ok(Recorded { program, contents })
}

#[cfg(test)]
#[allow(clippy::too_many_arguments)]
pub(super) fn record_update_with(
    project_dir: &Path,
    program: &ProgramRef,
    file: &str,
    old_raw: &[u8],
    new_raw: &[u8],
    target: &str,
    symbols: &BTreeMap<String, String>,
    before_in_step: &BTreeSet<String>,
    contents: &BTreeMap<String, String>,
) -> Result<(), String> {
    if !project_dir.is_dir() {
        return Ok(());
    }
    let Some(root) = sync_root(project_dir) else {
        return Ok(());
    };
    let targets: BTreeSet<String> = [target.to_ascii_uppercase()].into_iter().collect();
    record_into(
        &root,
        program,
        file,
        old_raw,
        new_raw,
        &targets,
        symbols,
        before_in_step,
        contents,
    )
}

#[allow(clippy::too_many_arguments)]
fn record_into(
    root: &Path,
    program: &ProgramRef,
    file: &str,
    old_raw: &[u8],
    new_raw: &[u8],
    targets: &BTreeSet<String>,
    symbols: &BTreeMap<String, String>,
    before_in_step: &BTreeSet<String>,
    contents: &BTreeMap<String, String>,
) -> Result<(), String> {
    let targets: BTreeSet<String> = targets.iter().map(|t| t.to_ascii_uppercase()).collect();
    let previous = read(root);
    let mut not_updated = read_not_updated(root);
    not_updated.retain(|m| {
        !(same_file_not_updated(m, program, file)
            && targets.contains(&m.block.to_ascii_uppercase()))
    });
    write_not_updated(root, &not_updated)?;
    let old = unit_hashes(old_raw, symbols);
    let new = unit_hashes(new_raw, symbols);
    let mut all: Vec<Match> = previous
        .iter()
        .filter(|m| !same_file(m, program, file))
        .cloned()
        .collect();
    for (block, hash) in &new {
        let Some(content) = contents.get(block) else {
            continue;
        };
        let target_block = targets.contains(&block.to_ascii_uppercase());
        let source_not_updated = not_updated.iter().any(|m| {
            same_file_not_updated(m, program, file)
                && m.block.eq_ignore_ascii_case(block)
                && m.hash == *hash
                && m.content == *content
        });
        let carried = old.get(block) == Some(hash)
            && (before_in_step.contains(block)
                || previous.iter().any(|m| {
                    same_file(m, program, file)
                        && m.block.eq_ignore_ascii_case(block)
                        && m.hash == *hash
                        && m.content == *content
                }));
        if target_block || (carried && !source_not_updated) {
            all.push(Match {
                program: program.name.clone(),
                parent: program.parent.clone(),
                file: file.to_string(),
                block: block.clone(),
                hash: hash.clone(),
                content: content.clone(),
            });
        }
    }
    write(root, &all)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn program(name: &str, parent: &str) -> ProgramRef {
        ProgramRef {
            name: name.into(),
            parent: parent.into(),
        }
    }

    fn source_file() -> String {
        "FUNCTION FC 2 : VOID\nBEGIN\n  x := 1;\nEND_FUNCTION\n\nFUNCTION_BLOCK FB 2\nBEGIN\n  y := 2;\nEND_FUNCTION_BLOCK\n".into()
    }

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "evidence-{name}-{}-{}",
            std::process::id(),
            crate::util::unique()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn contents(entries: &[(&str, &str)]) -> BTreeMap<String, String> {
        entries
            .iter()
            .map(|(b, c)| (b.to_string(), c.to_string()))
            .collect()
    }

    #[test]
    fn an_old_three_column_record_is_ignored() {
        let project = temp("old-form");
        let root = sync_root(&project).unwrap();
        let path = file(&root);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "FC2\tbatch.scl\tabcdef\n").unwrap();
        assert!(read_for_project(&project).is_empty());
        let all = read_for_project(&project);
        assert!(!matches(
            &all,
            &program("S7 Program", "CPU314"),
            "batch.scl",
            "FC2",
            "abcdef",
            "content"
        ));
        let _ = std::fs::remove_dir_all(&project);
    }

    #[test]
    fn two_programs_with_the_same_block_and_file_keep_separate_evidence() {
        let project = temp("programs");
        let a = program("Program A", "CPU314");
        let b = program("Program B", "CPU314");
        let old = source_file();
        let new = source_file().replace("x := 1;", "x := 9;");
        let before: BTreeSet<String> = ["FC2", "FB2"].into_iter().map(String::from).collect();
        let ca = contents(&[("FC2", "content-a-2"), ("FB2", "content-a-b")]);
        let cb = contents(&[("FC2", "content-b-2"), ("FB2", "content-b-b")]);
        record_update_with(
            &project,
            &a,
            "batch.scl",
            old.as_bytes(),
            new.as_bytes(),
            "FC2",
            &BTreeMap::new(),
            &before,
            &ca,
        )
        .unwrap();
        record_update_with(
            &project,
            &b,
            "batch.scl",
            old.as_bytes(),
            new.as_bytes(),
            "FC2",
            &BTreeMap::new(),
            &before,
            &cb,
        )
        .unwrap();
        let all = read_for_project(&project);
        assert!(contains(&all, &a, "batch.scl", "FC2"));
        assert!(contains(&all, &a, "batch.scl", "FB2"));
        assert!(contains(&all, &b, "batch.scl", "FC2"));
        assert!(contains(&all, &b, "batch.scl", "FB2"));
        let h2 = unit_hash(b"FUNCTION FC 2 : VOID\nBEGIN\n  x := 9;\nEND_FUNCTION\n");
        assert!(matches(&all, &a, "batch.scl", "FC2", &h2, "content-a-2"));
        assert!(!matches(&all, &b, "batch.scl", "FC2", &h2, "content-a-2"));
        let _ = std::fs::remove_dir_all(&project);
    }

    #[test]
    fn unchanged_block_content_keeps_the_not_updated_record_as_it_was() {
        let project = temp("not-updated-same");
        let prog = program("S7 Program", "CPU314");
        record_not_updated(
            &project,
            &prog,
            "batch.scl",
            "FC2",
            "hash1",
            Some("block-old"),
            Some("block-new"),
            None,
        )
        .unwrap();
        let all = read_not_updated_for_project(&project);
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].detail, NOT_UPDATED_DETAIL);
        assert_eq!(
            matches_not_updated(&all, &prog, "batch.scl", "FC2", "hash1", "block-new"),
            Some(NOT_UPDATED_DETAIL.to_string())
        );
        assert_eq!(
            matches_not_updated(&all, &prog, "batch.scl", "FC2", "hash2", "block-new"),
            None
        );
        // Same content before and after: no new record, the existing one stays untouched.
        record_not_updated(
            &project,
            &prog,
            "batch.scl",
            "FC2",
            "hash1",
            Some("block-new"),
            Some("block-new"),
            Some("another reason"),
        )
        .unwrap();
        let all = read_not_updated_for_project(&project);
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].detail, NOT_UPDATED_DETAIL);
        // With nothing recorded yet, the same content before and after creates no record.
        record_not_updated(
            &project,
            &prog,
            "batch.scl",
            "FB3",
            "hash3",
            Some("same"),
            Some("same"),
            None,
        )
        .unwrap();
        let all = read_not_updated_for_project(&project);
        assert_eq!(all.len(), 1);
        assert!(!contains_not_updated(&all, &prog, "batch.scl", "FB3"));
        let _ = std::fs::remove_dir_all(&project);
    }

    #[test]
    fn a_not_updated_record_keeps_its_refusal_reason() {
        let project = temp("not-updated-reason");
        let prog = program("S7 Program", "CPU314");
        record_not_updated(
            &project,
            &prog,
            "batch.scl",
            "FC2",
            "hash1",
            Some("block-old"),
            Some("block-new"),
            Some("neighbour\tFC3\tstill differs"),
        )
        .unwrap();
        let all = read_not_updated_for_project(&project);
        let reason =
            matches_not_updated(&all, &prog, "batch.scl", "FC2", "hash1", "block-new").unwrap();
        assert_eq!(reason, "neighbour FC3 still differs");
        let _ = std::fs::remove_dir_all(&project);
    }

    #[test]
    fn record_update_never_treats_a_source_not_updated_block_as_in_step() {
        let project = temp("not-updated-in-step");
        let prog = program("S7 Program", "CPU314");
        let old = source_file();
        let new = source_file().replace("x := 1;", "x := 9;");
        let newer = source_file().replace("x := 1;", "x := 10;");
        let before: BTreeSet<String> = ["FC2", "FB2"].into_iter().map(String::from).collect();
        let contents = contents(&[("FC2", "fc2-v1"), ("FB2", "fb2-v1")]);
        record_update_with(
            &project,
            &prog,
            "batch.scl",
            old.as_bytes(),
            new.as_bytes(),
            "FC2",
            &BTreeMap::new(),
            &before,
            &contents,
        )
        .unwrap();
        let fb2_hash = unit_hashes(new.as_bytes(), &BTreeMap::new())
            .get("FB2")
            .unwrap()
            .clone();
        record_not_updated(
            &project,
            &prog,
            "batch.scl",
            "FB2",
            &fb2_hash,
            Some("fb2-old"),
            Some("fb2-v1"),
            None,
        )
        .unwrap();
        // Passing FB2 in `before_in_step` (as a stamp-based check might) must not record it
        // as match evidence while the not-updated record still matches.
        record_update_with(
            &project,
            &prog,
            "batch.scl",
            new.as_bytes(),
            newer.as_bytes(),
            "FC2",
            &BTreeMap::new(),
            &before,
            &contents,
        )
        .unwrap();
        let all = read_for_project(&project);
        assert!(contains(&all, &prog, "batch.scl", "FC2"));
        assert!(!contains(&all, &prog, "batch.scl", "FB2"));
        assert!(contains_not_updated(
            &all_not_updated(&project),
            &prog,
            "batch.scl",
            "FB2"
        ));
        let _ = std::fs::remove_dir_all(&project);
    }

    fn all_not_updated(project: &Path) -> Vec<NotUpdated> {
        read_not_updated_for_project(project)
    }

    #[test]
    fn a_successful_source_update_clears_its_not_updated_record() {
        let project = temp("not-updated-cleared");
        let prog = program("S7 Program", "CPU314");
        let old = source_file();
        let new = source_file().replace("x := 1;", "x := 9;");
        let hashes = unit_hashes(new.as_bytes(), &BTreeMap::new());
        for block in ["FC2", "FB2"] {
            record_not_updated(
                &project,
                &prog,
                "batch.scl",
                block,
                hashes.get(block).unwrap(),
                Some("old"),
                Some("new"),
                None,
            )
            .unwrap();
        }
        let before: BTreeSet<String> = ["FC2"].into_iter().map(String::from).collect();
        let contents = contents(&[("FC2", "fc2-v1"), ("FB2", "fb2-v1")]);
        record_update_with(
            &project,
            &prog,
            "batch.scl",
            old.as_bytes(),
            new.as_bytes(),
            "FC2",
            &BTreeMap::new(),
            &before,
            &contents,
        )
        .unwrap();
        let stale = read_not_updated_for_project(&project);
        assert!(!contains_not_updated(&stale, &prog, "batch.scl", "FC2"));
        assert!(contains_not_updated(&stale, &prog, "batch.scl", "FB2"));
        let _ = std::fs::remove_dir_all(&project);
    }

    #[test]
    fn a_block_without_a_fingerprint_gets_no_evidence() {
        let project = temp("no-fingerprint");
        let prog = program("S7 Program", "CPU314");
        let old = source_file();
        let new = source_file().replace("x := 1;", "x := 9;");
        let before: BTreeSet<String> = ["FC2", "FB2"].into_iter().map(String::from).collect();
        let only_fb2 = contents(&[("FB2", "fb2-v1")]);
        record_update_with(
            &project,
            &prog,
            "batch.scl",
            old.as_bytes(),
            new.as_bytes(),
            "FC2",
            &BTreeMap::new(),
            &before,
            &only_fb2,
        )
        .unwrap();
        let all = read_for_project(&project);
        assert!(!contains(&all, &prog, "batch.scl", "FC2"));
        assert!(contains(&all, &prog, "batch.scl", "FB2"));
        let _ = std::fs::remove_dir_all(&project);
    }

    #[test]
    fn carry_over_stops_when_the_block_content_changed() {
        let project = temp("carry");
        let prog = program("S7 Program", "CPU314");
        let old = source_file();
        let new = source_file().replace("x := 1;", "x := 9;");
        let before: BTreeSet<String> = ["FC2", "FB2"].into_iter().map(String::from).collect();
        let first = contents(&[("FC2", "fc2-v1"), ("FB2", "fb2-v1")]);
        record_update_with(
            &project,
            &prog,
            "batch.scl",
            old.as_bytes(),
            new.as_bytes(),
            "FC2",
            &BTreeMap::new(),
            &before,
            &first,
        )
        .unwrap();
        // FB2 was edited in STEP 7 (content changed) and another unit is updated.
        let changed = contents(&[("FC2", "fc2-v2"), ("FB2", "fb2-v2")]);
        let newer = source_file().replace("x := 1;", "x := 10;");
        record_update_with(
            &project,
            &prog,
            "batch.scl",
            new.as_bytes(),
            newer.as_bytes(),
            "FC2",
            &BTreeMap::new(),
            &BTreeSet::new(),
            &changed,
        )
        .unwrap();
        let all = read_for_project(&project);
        assert!(contains(&all, &prog, "batch.scl", "FC2"));
        assert!(!contains(&all, &prog, "batch.scl", "FB2"));
        let _ = std::fs::remove_dir_all(&project);
    }
}
