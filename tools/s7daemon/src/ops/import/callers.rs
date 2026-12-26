//! The other sources' callers of an interface change: compiled through their own temporary
//! source, checked that STEP 7 really rewrote each block (and its pane read), with the
//! declaration-less blocks they name generated first and put back, and the rollback's catch-up
//! of the conflict users `project stamps` names.

use super::*;

/// The other sources' callers the item was compiled with, and the failure that stopped them.
pub(super) struct CallerFail {
    /// `FC300 (batch004)` for the message.
    pub(super) said: String,
    /// The failing source's name; its temporary source's pane holds the errors.
    pub(super) source: String,
    pub(super) error: String,
    /// The pane's errors (or why a block did not update), for the report's JSON.
    pub(super) errors: Vec<CompileError>,
    /// What compiled up to the failure, it included: compiled again on the rollback.
    pub(super) done: Vec<partial::OtherPiece>,
}

/// The compile signatures of one program's blocks in a snapshot.
fn program_block_sigs(
    snap: &ProjectSnap,
    program: &ProgramRef,
) -> Option<BTreeMap<String, String>> {
    snap.programs
        .iter()
        .find(|p| &p.program == program)
        .map(|p| {
            p.blocks
                .iter()
                .map(|(b, blk)| (b.clone(), blk.compile_sig.clone()))
                .collect()
        })
}

/// The block signatures a snapshot of `program` gives, or `None` when STEP 7 offers none.
fn snapshot_sigs(
    s7: &mut dyn Step7,
    program: &ProgramRef,
    out: &Path,
) -> Option<BTreeMap<String, String>> {
    let snap = s7.snapshot(out).ok().flatten()?;
    program_block_sigs(&snap, program)
}

struct CompiledPiece {
    removed: Option<String>,
    error: Option<String>,
    errors: Vec<CompileError>,
}

/// Compiles `text` through `target`'s temporary source and checks that STEP 7 updated every
/// block: its compile signature moved (when snapshots are there) and its pane holds no errors.
/// Answers the removal's complaint, why it failed (`None`: compiled), and the errors.
fn compile_piece(
    s7: &mut dyn Step7,
    target: &partial::Target,
    text: &str,
    blocks: &[String],
    before: Option<&BTreeMap<String, String>>,
    meta: &Path,
    fresh: bool,
) -> CompiledPiece {
    let compiled = partial::compile_text(s7, target, text, target.log, fresh);
    let temp = partial::temp_name(target.name);
    let mut errors = read_compile_errors(target.log, &temp);
    let (status_err, removed) = match compiled {
        Ok((Ok(()), removed)) => (None, removed),
        Ok((Err(e), removed)) => (Some(e), removed),
        Err(e) => (Some(e), None),
    };
    let after = snapshot_sigs(s7, target.program, meta);
    let unchanged: Vec<String> = match (status_err.is_none(), before, after.as_ref()) {
        (true, Some(before), Some(after)) => blocks
            .iter()
            .filter(|b| match (before.get(*b), after.get(*b)) {
                (Some(was), Some(now)) => was == now,
                (None, Some(_)) => false,
                _ => true,
            })
            .cloned()
            .collect(),
        _ => Vec::new(),
    };
    if status_err.is_none() {
        if !errors.is_empty() {
            return CompiledPiece {
                removed,
                error: Some("compile reported errors".into()),
                errors,
            };
        }
        if !unchanged.is_empty() {
            let message = format!(
                "block(s) {} did not update after compile",
                unchanged.join(", ")
            );
            errors.push(CompileError {
                line: None,
                column: None,
                message: message.clone(),
                block: unchanged.first().cloned(),
            });
            return CompiledPiece {
                removed,
                error: Some(message),
                errors,
            };
        }
    }
    CompiledPiece {
        removed,
        error: status_err,
        errors,
    }
}

/// Where the other sources' callers compile: the item's program and scratch.
#[derive(Clone, Copy)]
pub(super) struct Place<'a> {
    pub(super) program: &'a ProgramRef,
    pub(super) source: &'a Path,
    pub(super) dir: &'a Path,
    pub(super) log: &'a Path,
}

impl<'a> Place<'a> {
    pub(super) fn with_log(self, log: &'a Path) -> Place<'a> {
        Place { log, ..self }
    }

    fn target<'b>(&'b self, piece: &'b partial::OtherPiece) -> partial::Target<'b> {
        partial::Target {
            program: self.program,
            name: &piece.name,
            full: self.source,
            dir: self.dir,
            ext: piece.ext,
            log: self.log,
        }
    }
}

/// The other sources' callers of an interface change compiled, one source at a time, until
/// one fails: the note's part (`; in other sources: ...`, the waits) and the failure.
pub(super) fn compile_callers(
    s7: &mut dyn Step7,
    place: &Place,
    calls: partial::OtherCalls,
) -> (String, Option<CallerFail>) {
    let (mut said, mut stays, mut failed) = (Vec::new(), Vec::new(), None);
    let mut waits = calls.pending.clone();
    let meta_before = place.dir.join("callers-before");
    let meta_after = place.dir.join("callers-after");
    let before = snapshot_sigs(s7, place.program, &meta_before);
    for (at, piece) in calls.compile.iter().enumerate() {
        let who = format!("{} ({})", piece.blocks.join(", "), piece.name);
        let CompiledPiece {
            removed,
            error,
            errors,
        } = compile_piece(
            s7,
            &place.target(piece),
            &piece.text,
            &piece.blocks,
            before.as_ref(),
            &meta_after,
            false,
        );
        let Some(error) = error else {
            if let Some(e) = removed {
                stays.push(format!(
                    "the temporary source of {} stays ({e})",
                    piece.name
                ));
            }
            said.push(who);
            continue;
        };
        if partial::helper_missing(&error) {
            // the C helper adds no source: no caller compiles, none failed either
            let rest = calls.compile[at..].iter();
            waits.extend(
                rest.map(|p| format!("{} ({}, needs helper = rust)", p.blocks.join(", "), p.name)),
            );
            break;
        }
        failed = Some(CallerFail {
            said: who,
            source: piece.name.clone(),
            error,
            errors,
            done: calls.compile[..=at].to_vec(),
        });
        break;
    }
    let mut note = String::new();
    if !said.is_empty() {
        note += &format!("; in other sources: {}", said.join(", "));
    }
    if !stays.is_empty() {
        note += &format!("; {}", stays.join("; "));
    }
    if !waits.is_empty() {
        note += &format!(
            "; callers in other sources not compiled: {}",
            waits.join(", ")
        );
    }
    if !calls.blocks.is_empty() {
        note += &format!(
            "; blocks without source not compiled: {}",
            calls.blocks.join(", ")
        );
    }
    (note, failed)
}

/// After the item went back: the callers compiled before the failure (it included) compiled
/// again from the same text, against the interface they were written for. The note's part.
pub(super) fn undo_callers(
    s7: &mut dyn Step7,
    place: &Place,
    done: &[partial::OtherPiece],
) -> String {
    let (mut note, mut back) = (String::new(), Vec::new());
    for piece in done {
        match partial::compile_text(s7, &place.target(piece), &piece.text, place.log, false) {
            Ok((Ok(()), _)) => back.push(piece.name.clone()),
            Ok((Err(e), _)) | Err(e) => {
                note += &format!("; putting the callers of {} back failed ({e})", piece.name);
            }
        }
    }
    if !back.is_empty() {
        note += &format!(
            "; the callers of {} were compiled again as they had been",
            back.join(", ")
        );
    }
    note
}

struct UserPiece {
    name: String,
    text: String,
    ext: &'static str,
}

/// The piece of a sync source that defines `block` in the program `plc`: the source's name in
/// STEP 7, its text and the extension of its kind. Searches the last sync's texts first (what
/// STEP 7 holds after a rollback), then the disk's.
fn user_piece(
    block: &str,
    plc: &str,
    base_files: &BTreeMap<Key, File>,
    disk_files: &BTreeMap<Key, File>,
    symbols: &BTreeMap<String, String>,
) -> Option<UserPiece> {
    for files in [base_files, disk_files] {
        for (k, file) in files {
            if split_key(k).0 != plc {
                continue;
            }
            let Some(name) = source_name_of_key(k) else {
                continue;
            };
            let Some(piece) = partial::block_piece(&file.text, block, symbols) else {
                continue;
            };
            let ext = file
                .path
                .rsplit_once('.')
                .and_then(|(_, e)| SourceKind::from_extension(e))
                .unwrap_or_else(|| SourceKind::infer_from_text(&file.text))
                .extension();
            return Some(UserPiece {
                name: name.to_string(),
                text: piece,
                ext,
            });
        }
    }
    None
}

pub(super) struct CatchUpCtx<'a> {
    pub sync: &'a SyncDir,
    pub w: &'a Wanted,
    pub k: &'a str,
    pub source: &'a Path,
    pub dir: &'a Path,
    pub log: &'a Path,
    pub disk_files: &'a BTreeMap<Key, File>,
    pub base_files: &'a BTreeMap<Key, File>,
    pub sym_map: &'a BTreeMap<String, String>,
    pub edits: &'a super::sclb::Edits,
}

/// After a rollback: asks `project stamps` of the program and catches up the conflict users it
/// names (compiles their block from the source's last text, with the declaration-less blocks
/// they name generated first and put back), again until no conflict is left or no new user can
/// be compiled; answers the note's part, naming what still has to be opened and saved.
pub(super) fn catch_up_after_rollback(cx: &CatchUpCtx<'_>, s7: &mut dyn Step7) -> String {
    let (sync, k, disk_files, base_files, sym_map) =
        (cx.sync, cx.k, cx.disk_files, cx.base_files, cx.sym_map);
    let settings = sync.settings();
    if settings.project.is_empty() {
        return String::new();
    }
    let project = PathBuf::from(&settings.project);
    let plc = split_key(k).0.to_string();
    let mut attempted = BTreeSet::new();
    let mut extras = String::new();
    let mut passes = 0;
    loop {
        passes += 1;
        let detail = match super::sclbench_exe::stamps_of(sync, &plc, &project) {
            Ok(detail) => detail,
            Err(_) => return String::new(),
        };
        if detail.open.is_empty() {
            return format!("{extras}; {}", detail.line);
        }
        let fresh: Vec<String> = detail
            .open
            .iter()
            .filter(|b| !attempted.contains(*b))
            .cloned()
            .collect();
        if fresh.is_empty() {
            return format!("{extras}; {}", detail.line);
        }
        let mut progressed = false;
        for block in fresh {
            let Some(piece) = user_piece(&block, &plc, base_files, disk_files, sym_map) else {
                attempted.insert(block);
                continue;
            };
            let (error, extra) = compile_catchup_block(cx, s7, &block, &piece);
            extras += &extra;
            match &error {
                None => {
                    progressed = true;
                    attempted.insert(block);
                }
                Some(e) if editor_did_not_start(e) => {
                    // the editor could not start (a leftover window): try the block again
                    // once the other blocks of this pass have compiled
                }
                Some(_) => {
                    attempted.insert(block);
                }
            }
        }
        if !progressed || passes >= 64 {
            return format!("{extras}; {}", detail.line);
        }
    }
}

fn compile_catchup_block(
    cx: &CatchUpCtx<'_>,
    s7: &mut dyn Step7,
    block: &str,
    piece: &UserPiece,
) -> (Option<String>, String) {
    let mut needs = super::sclb::Needs::default();
    needs.add(cx.edits.caller_needs(
        cx.sync,
        &cx.w.program,
        &[(block.to_string(), piece.text.clone())],
    ));
    let first = super::sclb::first::First::of(needs, || cx.edits.original(cx.sync));
    let made = (first.as_ref())
        .filter(|f| f.refusal().is_none())
        .map(|f| super::sclb::first::generate(s7, cx.sync, &cx.w.program, f));
    let target = partial::Target {
        program: &cx.w.program,
        name: &piece.name,
        full: cx.source,
        dir: cx.dir,
        ext: piece.ext,
        log: cx.log,
    };
    let before = snapshot_sigs(s7, &cx.w.program, &cx.dir.join("catchup-before"));
    let meta = cx.dir.join("catchup-after");
    let blocks = [block.to_string()];
    let mut res = compile_piece(
        s7,
        &target,
        &piece.text,
        &blocks,
        before.as_ref(),
        &meta,
        false,
    );
    if res.error.as_deref().is_some_and(editor_did_not_start) {
        // a leftover editor window: start the editor anew and try once more
        res = compile_piece(
            s7,
            &target,
            &piece.text,
            &blocks,
            before.as_ref(),
            &meta,
            true,
        );
    }
    let mut extra = String::new();
    if let (Some(first), Some(made)) = (&first, &made) {
        let (note, back_failed) =
            super::sclb::first::put_back_callers(s7, cx.sync, &cx.w.program, first, made);
        if back_failed || !note.is_empty() {
            extra += &note;
        }
    }
    (res.error, extra)
}

/// Whether a caller compile failed because STEP 7's editor did not start (a leftover window of
/// the compile before), not because the source itself failed: such a block is tried again.
fn editor_did_not_start(error: &str) -> bool {
    error.contains("An error occurred during start of the application.")
        || error.contains("Compile failed: 0x80004005")
}
