//! 1 Disk -> STEP 7 of a source that holds many blocks, few of them changed: a build writes its
//! blocks as batches of some 60, and compiling a whole batch for one comment line fails on every
//! block that calls a block STEP 7 holds without a declaration (an upload's copied block, put
//! back after the build's compile). Only the changed blocks go through a temporary source of
//! their own (named like a block's, `s7sync_NAME`, never exported); the named source then gets
//! the full disk text without a compile, so STEP 7's source is what the sync folder compares.
//!
//! The changed blocks are those whose part of the source differs from the last sync's (the
//! parts of `ops::sclb`, with the text before each block, where its option line is). A changed
//! block whose declaration part changed (its interface: the sections from the block header to
//! `BEGIN`, a FUNCTION's return type, the FB or UDT a DATA_BLOCK is of) has the other pieces of
//! the same source that name it compiled again with it, or STEP 7 keeps a time stamp conflict
//! (a callee's interface newer than its caller's code). Needs the helper's `add_source` and
//! `compile_source` (s7com32); without them the caller writes the source whole as before.

use crate::desktop::selection::ProgramRef;
use crate::s7p_read::ProjectSnap;
use crate::sources::{SourceKind, resolve_defined_blocks, strip_comments};
use crate::step7::{Step7, source_name};
use crate::sync::{File, Key, is_block_key, source_name_of_key, split_key};
use sclbench_awl::{Decl, DeclSection, parse_declarations};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// One block's part of a source: the text before it (option line, comments) and the block.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Piece {
    block: Option<String>,
    text: String,
    /// The part is not what the last sync's part of the block was.
    changed: bool,
}

/// What of a source many blocks long is written: the pieces that go through the temporary
/// source, in the source's order (the changed ones, and the unchanged ones that name a block
/// whose interface changed), and the last sync's text of the same blocks for the rollback.
#[derive(Debug)]
pub struct Plan {
    compiled: Vec<Piece>,
    base: Vec<Piece>,
    /// How many blocks the source holds, for the note.
    total: usize,
    /// The blocks the compile follows an interface change of.
    iface: IfaceChanged,
}

fn pieces(text: &str, symbols: &BTreeMap<String, String>) -> Option<Vec<Piece>> {
    let split = sclbench_awl::split_source(text.as_bytes());
    if !split.diagnostics.is_empty() {
        return None;
    }
    let mut out = Vec::new();
    for (unit, (from, _)) in split.units.iter().zip(&split.gaps) {
        let piece = text.get(*from..unit.byte_end)?;
        out.push(Piece {
            block: resolve_defined_blocks(piece, symbols).into_iter().next(),
            text: piece.to_string(),
            changed: false,
        });
    }
    Some(out)
}

/// The plan for `disk` against the last sync's `base`, when STEP 7 still holds the base's text
/// (`step7`: a disk-only change) and the source has more than one block; `None`: write it whole.
pub fn plan(
    disk: &str,
    step7: Option<&str>,
    base: Option<&str>,
    symbols: &BTreeMap<String, String>,
) -> Option<Plan> {
    let (base, step7) = (base?, step7?);
    if base != step7 {
        return None;
    }
    let mut now = pieces(disk, symbols)?;
    if now.len() < 2 {
        return None;
    }
    let before = pieces(base, symbols)?;
    let total = now.len();
    mark_changed(&mut now, &before);
    let iface = interface_changes(&now, &before, symbols);
    let compiled = if iface.targets.is_empty() {
        now.into_iter().filter(|p| p.changed).collect()
    } else {
        now.into_iter()
            .filter(|p| p.changed || (p.block.is_some() && mentions(&p.text, &iface.targets)))
            .collect()
    };
    Some(Plan {
        compiled,
        base: before,
        total,
        iface,
    })
}

/// Marks the pieces of `now` that are not the last sync's part of their block.
fn mark_changed(now: &mut [Piece], before: &[Piece]) {
    for piece in now {
        let same = piece.block.is_some()
            && before
                .iter()
                .any(|b| b.block == piece.block && b.text.trim() == piece.text.trim());
        piece.changed = !same;
    }
}

/// The interface-changed blocks of a write: the names and symbols a caller is found by
/// (lower case), and the blocks themselves as they stand, for a failure's message.
#[derive(Debug, Default)]
pub struct IfaceChanged {
    pub targets: BTreeSet<String>,
    pub names: Vec<String>,
}

/// The interface changes of `disk` against the last sync's text `base`, the rule a plan
/// follows, for a source written whole (no plan): no last sync's text or a text that does not
/// split, no change said (as a new block).
pub fn interface_changes_of(
    disk: &str,
    base: Option<&str>,
    symbols: &BTreeMap<String, String>,
) -> IfaceChanged {
    let (Some(base), Some(mut now)) = (base, pieces(disk, symbols)) else {
        return IfaceChanged::default();
    };
    let Some(before) = pieces(base, symbols) else {
        return IfaceChanged::default();
    };
    mark_changed(&mut now, &before);
    interface_changes(&now, &before, symbols)
}

/// The part of `text` that defines `block`, as a source is split into pieces (its option line
/// and comments before it included), when `text` holds it.
pub fn block_piece(text: &str, block: &str, symbols: &BTreeMap<String, String>) -> Option<String> {
    pieces(text, symbols)?
        .into_iter()
        .find(|p| p.block.as_deref() == Some(block))
        .map(|p| p.text)
}

/// Replace `block`'s section inside `batch` with `replacement`.
pub fn replace_block(
    batch: &str,
    block: &str,
    replacement: &str,
    symbols: &BTreeMap<String, String>,
) -> Option<String> {
    let mut ps = pieces(batch, symbols)?;
    let target = ps.iter_mut().find(|p| p.block.as_deref() == Some(block))?;
    target.text = replacement.to_string();
    Some(join(&ps))
}

/// The blocks of `now` whose declaration part the last sync's block does not have: their
/// numbers and the symbols the program's table names them by. A block the part
/// names that the base does not hold (new here) is no interface change; a part that cannot be
/// read counts as one (an extra compile costs seconds, a missed one a conflict).
fn interface_changes(
    now: &[Piece],
    before: &[Piece],
    symbols: &BTreeMap<String, String>,
) -> IfaceChanged {
    let mut out = IfaceChanged::default();
    for piece in now.iter().filter(|p| p.changed) {
        let Some(block) = piece.block.as_ref() else {
            continue;
        };
        let base = before.iter().find(|b| b.block.as_ref() == Some(block));
        if !interface_changed(&piece.text, base.map(|b| b.text.as_str())) {
            continue;
        }
        out.targets.insert(block.to_ascii_lowercase());
        if !out.names.contains(block) {
            out.names.push(block.clone());
        }
        out.targets.extend(symbols_of(block, symbols));
    }
    out
}

fn interface_changed(disk: &str, base: Option<&str>) -> bool {
    let Some(base) = base else {
        return false;
    };
    match (interface(disk), interface(base)) {
        (Some(disk), Some(base)) => disk != base,
        // unsure (no block read): the change counts
        _ => true,
    }
}

/// A block's interface as awl's declaration reader sees its part: the sections from the header
/// to `BEGIN` (a DATA_BLOCK's values after it are no interface), a FUNCTION's return type and
/// the FB or UDT a DB is of; comments blanked, whitespace folded, the header's own lines
/// outside every section, ignored.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Interface {
    sections: Vec<DeclSection>,
    return_type: Option<Vec<u8>>,
    reference: Option<Vec<u8>>,
}

fn interface(text: &str) -> Option<Interface> {
    let bytes = text.as_bytes();
    let split = sclbench_awl::split_source(bytes);
    if !split.diagnostics.is_empty() {
        return None;
    }
    let unit = split.units.first()?;
    let tree = parse_declarations(unit, bytes).tree;
    Some(Interface {
        sections: tree
            .sections
            .iter()
            .map(|s| DeclSection {
                name: fold(&s.name),
                declarations: s.declarations.iter().map(norm_decl).collect(),
            })
            .collect(),
        return_type: tree.return_type.as_ref().map(|t| fold(t)),
        reference: tree.reference.as_ref().map(|r| fold(r)),
    })
}

/// A declaration with its comment out and the rest's whitespace folded: the compare's form.
fn norm_decl(decl: &Decl) -> Decl {
    Decl {
        name: fold(&decl.name),
        ty: fold(&decl.ty),
        initial: decl.initial.as_ref().map(|v| fold(v)),
        comment: None,
        attributes: decl.attributes.iter().map(|a| fold(a)).collect(),
        children: decl.children.iter().map(norm_decl).collect(),
    }
}

/// Whitespace folded to one space, the ends trimmed: what two lines of the same reading stand
/// as, however they were broken.
fn fold(text: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len());
    for &b in text {
        if b.is_ascii_whitespace() {
            if !out.ends_with(b" ") {
                out.push(b' ');
            }
        } else {
            out.push(b);
        }
    }
    out.trim_ascii().to_vec()
}

/// The symbols the program's table names `block` with: what its callers write next to the
/// number (`call "Motor"`, or a DATA_BLOCK's `"Sym" FB 5`).
fn symbols_of(block: &str, symbols: &BTreeMap<String, String>) -> Vec<String> {
    symbols
        .iter()
        .filter(|(_, b)| *b == block)
        .map(|(symbol, _)| symbol.clone())
        .collect()
}

/// The pieces of another source that name the plan's interface-changed names, to compile
/// through that source's own temporary source.
#[derive(Debug, Clone)]
pub struct OtherPiece {
    /// The source's name in STEP 7; its temporary source is `s7sync_<name>`.
    pub name: String,
    /// The extension of its kind (`scl`, `awl`).
    pub ext: &'static str,
    /// The pieces that name a target, each with its text before it (option line, comments),
    /// in the source's order.
    pub text: String,
    /// The blocks the pieces define, for the note and a failure's message.
    pub blocks: Vec<String>,
    /// Each caller block and its part of the source (its option line and comments before it):
    /// what `sclbench edit --check` needs to say which declaration-less blocks it names.
    pub parts: Vec<(String, String)>,
}

/// What the sync folder's other files of `key`'s program do with an interface change of `key`'s
/// source: their callers compile, the waits are said in the note.
#[derive(Debug, Default)]
pub struct OtherCalls {
    /// Each through its own temporary source, in the folder's order.
    pub compile: Vec<OtherPiece>,
    /// A source whose own state is pending: `FC300 (batch004, changed on disk)`.
    pub pending: Vec<String>,
    /// A block without a source that names a target: `FC400`.
    pub blocks: Vec<String>,
}

/// The sync folder's other files of `key`'s program that name one of `targets`. A source
/// compiles its callers when nothing is pending in it: its disk text is the last sync's and
/// STEP 7 still holds that text (the condition `plan` has); with something pending it is said
pub struct CallsCtx<'a> {
    pub disk: &'a BTreeMap<Key, File>,
    pub base_files: &'a BTreeMap<Key, File>,
    pub before_files: &'a BTreeMap<Key, File>,
    pub snap: Option<&'a ProjectSnap>,
}

/// in the note. The texts: `disk` has the folder's, `base_files` the last sync's, `before_files`
/// STEP 7's texts of what this run writes and `snap` its whole view.
pub fn other_calls(
    cx: &CallsCtx<'_>,
    program: &ProgramRef,
    key: &str,
    symbols: &BTreeMap<String, String>,
    targets: &BTreeSet<String>,
) -> OtherCalls {
    let (disk, base_files, before_files, snap) = (cx.disk, cx.base_files, cx.before_files, cx.snap);
    let plc = split_key(key).0;
    let snap_sources = snap.and_then(|snap| {
        snap.programs
            .iter()
            .find(|p| &p.program == program)
            .map(|p| &p.sources)
    });
    let mut out = OtherCalls::default();
    for (k, file) in disk.iter() {
        if k == key || split_key(k).0 != plc {
            continue;
        }
        let Some(name) = source_name_of_key(k) else {
            // a block without a source: it stands where it is, the note names it
            if is_block_key(k)
                && mentions(&file.text, targets)
                && !out.blocks.iter().any(|said| said == split_key(k).1)
            {
                out.blocks.push(split_key(k).1.to_string());
            }
            continue;
        };
        let mut waits = |reason: &str| {
            let mut callers = pieces(&file.text, symbols)
                .unwrap_or_default()
                .into_iter()
                .filter_map(|p| mentions(&p.text, targets).then_some(p.block))
                .flatten()
                .collect::<Vec<_>>();
            callers.dedup();
            if callers.is_empty() {
                return;
            }
            out.pending
                .push(format!("{} ({name}, {reason})", callers.join(", ")));
        };
        if let Some(reason) = wait_reason(
            base_files.get(k),
            file,
            before_files.get(k),
            snap_sources
                .and_then(|sources| sources.get(name))
                .and_then(|snap| snap.text.as_deref()),
        ) {
            waits(reason);
            continue;
        }
        if let Some(piece) = other_piece(file, name, symbols, targets) {
            out.compile.push(piece);
        }
    }
    out
}

fn other_piece(
    file: &File,
    name: &str,
    symbols: &BTreeMap<String, String>,
    targets: &BTreeSet<String>,
) -> Option<OtherPiece> {
    let kept = pieces(&file.text, symbols)?
        .into_iter()
        .filter(|p| mentions(&p.text, targets))
        .collect::<Vec<_>>();
    if kept.is_empty() {
        return None;
    }
    let mut blocks = kept
        .iter()
        .filter_map(|p| p.block.clone())
        .collect::<Vec<_>>();
    blocks.dedup();
    let parts = kept
        .iter()
        .filter_map(|p| p.block.clone().map(|b| (b, p.text.clone())))
        .collect();
    Some(OtherPiece {
        name: name.to_string(),
        ext: ext_of(file),
        text: join(&kept),
        blocks,
        parts,
    })
}

fn wait_reason(
    base: Option<&File>,
    file: &File,
    before: Option<&File>,
    snap_text: Option<&str>,
) -> Option<&'static str> {
    let Some(base) = base else {
        return Some("changed on disk");
    };
    if base.text != file.text {
        return Some("changed on disk");
    }
    let step7 = before.map(|f| f.text.as_str()).or(snap_text);
    match step7 {
        None => Some("STEP 7's text is unknown"),
        Some(text) if text.trim() != base.text.trim() => Some("changed in STEP 7"),
        _ => None,
    }
}

/// The extension of a view file: its path's, or the kind read from the text.
fn ext_of(file: &File) -> &'static str {
    file.path
        .rsplit_once('.')
        .and_then(|(_, ext)| SourceKind::from_extension(ext))
        .unwrap_or_else(|| SourceKind::infer_from_text(&file.text))
        .extension()
}

/// [`through_temp`] outside the plan: `text` compiled through the target's temporary source
/// and the source removed again; the compile's answer, then the removal's complaint.
pub fn compile_text(
    s7: &mut dyn Step7,
    t: &Target,
    text: &str,
    log: &Path,
    fresh: bool,
) -> Result<(Result<(), String>, Option<String>), String> {
    through_temp(s7, t, text, log, fresh)
}

/// Does the piece's text name one of `targets` (lowercase): a block's number as its own word
/// (`FB5`, or `UDT 7` with the number kept apart), or a quoted symbol (`"Motor"`); comments and
/// `'literals'` do not name anything, a `"` quoted name is one.
fn mentions(text: &str, targets: &BTreeSet<String>) -> bool {
    let clean = strip_comments(text);
    let b = clean.as_bytes();
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'\'' => i = literal_end(b, i),
            b'"' => {
                // the name between the quotes, however it is broken off
                let end = b[i + 1..]
                    .iter()
                    .position(|c| *c == b'"')
                    .map_or(b.len(), |off| i + 1 + off);
                if targets.contains(&clean[i + 1..end].trim().to_ascii_lowercase()) {
                    return true;
                }
                i = end + 1;
            }
            c if c.is_ascii_alphanumeric() || c == b'_' => {
                let end = b[i..]
                    .iter()
                    .position(|c| !(c.is_ascii_alphanumeric() || *c == b'_'))
                    .map_or(b.len(), |off| i + off);
                if word(&clean[i..end], &b[end..], targets) {
                    return true;
                }
                i = end;
            }
            _ => i += 1,
        }
    }
    false
}

/// The byte after the `'` literal that opens at `b[quote]`: its closing quote, or the line's
/// end (`'a := 5'` is no code); `$'` takes the next byte with it.
fn literal_end(b: &[u8], quote: usize) -> usize {
    let mut i = quote + 1;
    while i < b.len() && b[i] != b'\n' {
        i += match b[i] {
            b'$' => 2,
            b'\'' => return i + 1,
            _ => 1,
        }
    }
    i
}

/// The word is a target itself (`FB5`), or a kind of the family a build names a block by with
/// its number kept apart in the rest (`UDT 7`, or a DATA_BLOCK's reference ` FB 10`).
fn word(word: &str, rest: &[u8], targets: &BTreeSet<String>) -> bool {
    if targets.contains(&word.to_ascii_lowercase()) {
        return true;
    }
    for kind in ["OB", "FC", "FB", "SFC", "SFB", "UDT", "DB"] {
        if word.eq_ignore_ascii_case(kind) {
            let Some(after) = rest.iter().position(|c| !matches!(c, b' ' | b'\t')) else {
                continue;
            };
            let digits: Vec<u8> = rest[after..]
                .iter()
                .copied()
                .take_while(|c| c.is_ascii_digit())
                .collect();
            if !digits.is_empty()
                && targets.contains(
                    &format!("{kind}{}", String::from_utf8_lossy(&digits)).to_ascii_lowercase(),
                )
            {
                return true;
            }
        }
    }
    false
}

impl Plan {
    /// The blocks that are compiled, in the source's order: the changed ones and those an
    /// interface change pulls in (the rollback puts the same list back as the base had them).
    pub fn blocks(&self) -> Vec<String> {
        self.compiled
            .iter()
            .filter_map(|p| p.block.clone())
            .collect()
    }

    /// The blocks whose interface change the compile follows.
    pub fn iface(&self) -> &IfaceChanged {
        &self.iface
    }

    /// `batch002: FC233 compiled (1 of 61 blocks changed); interface changed, compiled with
    /// it: FC240, FB12`.
    pub fn note(&self, source: &str) -> String {
        let changed: Vec<&str> = self
            .compiled
            .iter()
            .filter(|p| p.changed)
            .filter_map(|p| p.block.as_deref())
            .collect();
        let n = self.compiled.iter().filter(|p| p.changed).count();
        if n == 0 {
            return format!("{source}: no block changed, none compiled");
        }
        let mut out = format!(
            "{source}: {} compiled ({n} of {} blocks changed)",
            changed.join(", "),
            self.total
        );
        let extra: Vec<&str> = self
            .compiled
            .iter()
            .filter(|p| !p.changed)
            .filter_map(|p| p.block.as_deref())
            .collect();
        if !extra.is_empty() {
            out += &format!(
                "; interface changed, compiled with it: {}",
                extra.join(", ")
            );
        }
        out
    }

    fn text(&self) -> String {
        join(&self.compiled)
    }
}

fn join(pieces: &[Piece]) -> String {
    let mut out = String::new();
    for p in pieces {
        out.push_str(&p.text);
        if !out.ends_with('\n') {
            out.push('\n');
        }
    }
    out
}

/// Where a partial write goes.
#[derive(Clone, Copy)]
pub struct Target<'a> {
    pub program: &'a ProgramRef,
    /// The source of the sync folder.
    pub name: &'a str,
    /// The whole disk text, cp1252, as the file the source gets.
    pub full: &'a Path,
    pub dir: &'a Path,
    /// The extension of the source's kind (`scl`, `awl`).
    pub ext: &'a str,
    pub log: &'a Path,
}

impl Target<'_> {
    /// The same target with the compile output going to `log`.
    pub fn with_log<'b>(&'b self, log: &'b Path) -> Target<'b> {
        Target { log, ..*self }
    }
}

/// The temporary source the changed blocks compile through.
pub fn temp_name(name: &str) -> String {
    source_name(name)
}

/// The helper cannot add a source (the C helper): nothing compiles through a temporary one.
pub fn helper_missing(e: &str) -> bool {
    e.contains("needs the 32-bit helper")
}

fn encode(text: &str) -> Result<Vec<u8>, String> {
    crate::blocks::encode_cp1252(&crate::blocks::to_crlf(text))
        .map_err(|c| format!("the character {c:?} has no place in STEP 7's code page (cp1252)"))
}

/// Compiles `text` as the temporary source of the target and removes it again; the answer of
/// the compile, then the removal's complaint.
fn through_temp(
    s7: &mut dyn Step7,
    t: &Target,
    text: &str,
    log: &Path,
    fresh: bool,
) -> Result<(Result<(), String>, Option<String>), String> {
    let temp = temp_name(t.name);
    let file = t.dir.join(format!("{temp}.{}", t.ext));
    std::fs::write(&file, encode(text)?).map_err(|e| format!("{}: {e}", file.display()))?;
    s7.add_source(t.program, &temp, &file, log)?;
    let compiled = s7.compile_source(t.program, &temp, fresh, log);
    let removed = s7.remove_source(t.program, &temp, log).err();
    Ok((compiled, removed))
}

/// Writes the plan: the changed blocks compiled through the temporary source, then the whole
/// text into the source of the sync folder, not compiled. `None`: the helper cannot do it, the
/// caller writes the whole source. `Err`: the source in STEP 7 is as it was (a compile that
/// failed after some blocks compiled is for [`rollback`]).
pub fn write(s7: &mut dyn Step7, t: &Target, plan: &Plan) -> Option<Result<String, String>> {
    let mut note = String::new();
    if !plan.compiled.is_empty() {
        match through_temp(s7, t, &plan.text(), t.log, false) {
            Err(_) => return None,
            Ok((Err(e), _)) => return Some(Err(e)),
            Ok((Ok(()), removed)) => {
                if let Some(e) = removed {
                    note = format!("the temporary source stays ({e})");
                }
            }
        }
    }
    match s7.add_source(t.program, t.name, t.full, t.log) {
        Ok(()) => Some(Ok(note)),
        Err(e) if plan.compiled.is_empty() && helper_missing(&e) => None,
        Err(e) => Some(Err(format!(
            "the blocks are compiled, but the source {} was not put into STEP 7: {e}",
            t.name
        ))),
    }
}

/// After a failed write, STEP 7 as it was: the blocks that compiled anyway compiled again from
/// the last sync's text, and the source of the sync folder (when the write had already put the
/// whole text into it) as `prev`. The note for the report.
pub fn rollback(
    s7: &mut dyn Step7,
    t: &Target,
    plan: &Plan,
    compiled: &[String],
    prev: Option<(&str, bool)>,
) -> String {
    let mut note = String::new();
    let back: Vec<Piece> = (plan.base.iter())
        .filter(|p| p.block.as_ref().is_some_and(|b| compiled.contains(b)))
        .cloned()
        .collect();
    if !back.is_empty() {
        match through_temp(s7, t, &join(&back), t.log, false) {
            Ok((Ok(()), _)) => {
                note += "; the compiled blocks were put back as the last sync had them"
            }
            Ok((Err(e), _)) | Err(e) => {
                note += &format!("; putting the compiled blocks back failed ({e})");
            }
        }
    }
    // `replaced`: the write got as far as the source, which then holds the text that failed
    let Some((text, true)) = prev else {
        return note;
    };
    let file = t.dir.join(format!("{}.restore.{}", t.name, t.ext));
    let put = encode(text)
        .and_then(|b| std::fs::write(&file, b).map_err(|e| format!("{}: {e}", file.display())))
        .and_then(|()| s7.add_source(t.program, t.name, &file, t.log));
    match put {
        Ok(()) => note + "; previous source restored in STEP 7",
        Err(e) => note + &format!("; restoring previous source failed ({e})"),
    }
}
