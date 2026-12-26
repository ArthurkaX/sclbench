use super::before::Before;
use super::callers::{
    CallerFail, CatchUpCtx, Place, catch_up_after_rollback, compile_callers, undo_callers,
};
use super::notes::{format_errors_inline, fresh_log, latest_item_stamp, missing_udt_note};
use super::*;

/// One block or source written into STEP 7 and checked.
pub(super) struct Write<'a, 's> {
    pub(super) sync: &'a SyncDir,
    pub(super) s7: &'s mut dyn Step7,
    pub(super) guard: &'a dyn Guard,
    pub(super) r: &'a mut Report,
    pub(super) base: &'a mut BaseChanges,
    pub(super) before: &'a Before,
    /// The folder's whole disk, for the callers of an interface change in other sources.
    pub(super) disk: &'a BTreeMap<Key, File>,
    /// The folder's last sync, to tell a pending other source from one that compiles.
    pub(super) base_files: &'a BTreeMap<Key, File>,
    /// The `.sclb`'s word on each write and its record (`sclb`).
    pub(super) edits: &'a mut super::sclb::Edits,
}

impl Write<'_, '_> {
    /// Disk and STEP 7 alike: a source saved but not compiled is compiled, else only the base moves.
    pub(super) fn agreed(
        &mut self,
        k: &str,
        w: &Wanted,
        d: &File,
        s: Option<&File>,
        b: Option<&File>,
    ) -> Result<(), String> {
        let plc = split_key(k).0;
        let defined = resolve_defined_blocks(&d.text, &self.before.syms(k));
        if w.kind == WantedKind::Source
            && source_needs_compile(
                self.before.snap.as_ref(),
                &self.before.plcs,
                plc,
                &w.name,
                &defined,
            )
        {
            return self.disk(k, w, d, s, b);
        }
        self.base.set(k, Some(d), None);
        self.r.item(k, "agreed", "STEP 7 has it already");
        Ok(())
    }

    /// The disk's text into STEP 7.
    pub(super) fn disk(
        &mut self,
        k: &str,
        w: &Wanted,
        d: &File,
        s: Option<&File>,
        b: Option<&File>,
    ) -> Result<(), String> {
        let bf = self.before;
        if let Some(why) = self.edits.refusal(self.sync, k, d, b, s, &bf.syms(k)) {
            self.r.item(k, "refused", why);
            return Ok(());
        }
        // the copied blocks without declaration the changed blocks name: generated first
        let first = match w.kind {
            WantedKind::Source => {
                let edits = &*self.edits;
                super::sclb::first::First::of(edits.needs(k), || edits.original(self.sync))
            }
            _ => None,
        };
        let written = match w.kind {
            WantedKind::Block => self.write_block(k, w, d, s),
            WantedKind::Source => self.write_source(k, w, d, &bf.syms(k), first.as_ref()),
            WantedKind::Symbols => unreachable!("a symbol table goes through symtable::import"),
        };
        self.edits.written(self.r, k);
        written
    }

    fn write_block(
        &mut self,
        k: &str,
        w: &Wanted,
        disk: &File,
        before: Option<&File>,
    ) -> Result<(), String> {
        if let Some(why) = blocks::unwritable(&disk.text) {
            self.r.item(k, "refused", why);
            return Ok(());
        }
        if let Err(why) = self.guard.check(&w.name) {
            self.r.item(k, "refused", why);
            return Ok(());
        }
        let bytes = match encode_cp1252(&to_crlf(&disk.text)) {
            Ok(b) => b,
            Err(c) => {
                self.r.item(
                    k,
                    "refused",
                    format!("the character {c:?} has no place in STEP 7's code page (cp1252)"),
                );
                return Ok(());
            }
        };
        let dir = self.sync.scratch("import");
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let source: PathBuf = dir.join(format!("{}.awl", w.name));
        std::fs::write(&source, bytes).map_err(|e| format!("{}: {e}", source.display()))?;
        let log_dir = fresh_log(self.sync)?;
        let written = self.s7.write(&w.program, &w.name, &source, &log_dir);
        let compile_errors = read_compile_errors(&log_dir, &source_name(&w.name));
        progress::switch(Phase::Verify);
        let generated = self
            .s7
            .generate(Some(std::slice::from_ref(w)), &self.sync.scratch("after"))?;
        let merged = merge_after(self.sync, &generated)?;
        let new_stamp = latest_item_stamp(&mut *self.s7, self.sync, k, w);
        let block_after = BlockAfter {
            before,
            after: merged.files.get(k),
            failed: &merged.failed,
        };
        let result = BlockWriteResult {
            written,
            compile_errors,
            new_stamp: new_stamp.as_deref(),
        };
        self.verify_block_write(k, disk, block_after, result)
    }

    fn verify_block_write(
        &mut self,
        k: &str,
        disk: &File,
        ba: BlockAfter<'_>,
        res: BlockWriteResult<'_>,
    ) -> Result<(), String> {
        let err_note = format_errors_inline(&res.compile_errors);
        let why = res
            .written
            .as_ref()
            .err()
            .map(|e| format!(" ({e})"))
            .unwrap_or_default();
        let said = res
            .written
            .as_ref()
            .ok()
            .filter(|s| !s.is_empty())
            .map(|s| format!(" [{s}]"))
            .unwrap_or_default();
        match ba.after {
            Some(a)
                if a.text == disk.text && res.compile_errors.is_empty() && res.written.is_ok() =>
            {
                self.base.set(k, Some(disk), res.new_stamp);
                self.r.item(
                    k,
                    "verified",
                    format!("written, STEP 7 gives back the disk's text{said}"),
                );
            }
            Some(a) if ba.before.is_some_and(|b| b.text == a.text) => {
                self.r.item_with_errors(
                    k,
                    "not-written",
                    format!("STEP 7 still has the old block{why}: open in an editor, or the source did not compile? (see the Manager){err_note}"),
                    res.compile_errors,
                );
            }
            Some(a) => {
                if res.written.is_err() || !res.compile_errors.is_empty() {
                    self.r.item_with_errors(
                        k,
                        "error",
                        format!("the block changed, but the write reported{why}{err_note}; the disk file is kept; 3 Compare shows both"),
                        res.compile_errors,
                    );
                } else {
                    let path = if has_symbol(&a.path) {
                        a.path.clone()
                    } else {
                        disk.path.clone()
                    };
                    let a = File {
                        path,
                        text: a.text.clone(),
                    };
                    self.sync.write_file(&a, Some(&disk.path))?;
                    self.base.set(k, Some(&a), res.new_stamp);
                    self.r.item(k, "normalized", format!("written; STEP 7 gives back another text (its formatting): the disk file now has STEP 7's{said}"));
                }
            }
            None => {
                let e = ba
                    .failed
                    .get(k)
                    .map(|e| format!(": {e}"))
                    .unwrap_or_default();
                self.r.item_with_errors(
                    k,
                    "not-written",
                    format!("STEP 7 has no source of the block after the write{why}{e}{err_note}"),
                    res.compile_errors,
                );
            }
        }
        Ok(())
    }

    /// A source into STEP 7: the copied blocks without declaration its changed blocks name generated
    /// first and put back from the original after, whatever the compile said (`first`), the compile
    /// itself in [`write_compiled`].
    fn write_source(
        &mut self,
        k: &str,
        w: &Wanted,
        disk: &File,
        sym_map: &BTreeMap<String, String>,
        first: Option<&super::sclb::first::First>,
    ) -> Result<(), String> {
        let defined = resolve_defined_blocks(&disk.text, sym_map);
        if let Err(why) = self.guard.check_source(&w.name, &defined) {
            self.r.item(k, "refused", why);
            return Ok(());
        }
        // nothing is written before this: the blocks could not go back
        if let Some(why) = first.and_then(super::sclb::first::First::refusal) {
            self.r.item(k, "refused", why);
            return Ok(());
        }
        let made = first
            .as_ref()
            .map(|f| super::sclb::first::generate(&mut *self.s7, self.sync, &w.program, f));
        let written = self.write_compiled(k, w, disk, sym_map);
        let back = match (first.as_ref(), made.as_ref()) {
            (Some(f), Some(m)) => {
                super::sclb::first::put_back(&mut *self.s7, self.sync, &w.program, f, m)
            }
            _ => Vec::new(),
        };
        if let Some(m) = made.as_ref() {
            super::sclb::first::report(&mut *self.r, k, m, &back);
        }
        written
    }

    /// The source written whole again with the last text STEP 7 had (`prev`, through `to`): the
    /// note's part.
    fn restore_whole(
        s7: &mut dyn Step7,
        w: &Wanted,
        prev: &str,
        to: &Path,
        log: &Path,
    ) -> Result<String, String> {
        let bytes = match encode_cp1252(&to_crlf(prev)) {
            Ok(bytes) => bytes,
            Err(c) => return Ok(format!("; previous source not restored (non-cp1252 {c:?})")),
        };
        std::fs::write(to, bytes).map_err(|e| format!("{}: {e}", to.display()))?;
        Ok(match s7.write_source(&w.program, &w.name, to, log) {
            Ok(_) => "; previous source restored in STEP 7".to_string(),
            Err(e) => format!("; restoring previous source failed ({e})"),
        })
    }

    fn write_compiled(
        &mut self,
        k: &str,
        w: &Wanted,
        disk: &File,
        sym_map: &BTreeMap<String, String>,
    ) -> Result<(), String> {
        let sync = self.sync;
        let bf = self.before;
        let base_files = self.base_files;
        let before = bf.files.get(k);
        let base_file = base_files.get(k);
        let have_before_snap = bf.snap.is_some();
        let before_sigs = &bf.sigs;
        let defined = resolve_defined_blocks(&disk.text, sym_map);
        let Some(cs) = prepare_and_compile(
            sync,
            &mut *self.s7,
            &mut *self.r,
            k,
            w,
            CompileFiles {
                disk,
                before,
                base_file,
            },
            sym_map,
        )?
        else {
            return Ok(());
        };
        let after = generate_after_compile(sync, &mut *self.s7, w)?;
        let run = CompileRun {
            k,
            w,
            disk,
            sym_map,
            defined,
            before,
            base_file,
            have_before_snap,
            before_sigs,
            cs,
            after,
        };
        self.finish_compiled(run)
    }

    fn finish_compiled(&mut self, run: CompileRun<'_>) -> Result<(), String> {
        let mut checks = check_compiled(&run, self.sync);
        if checks.bad_compile || checks.after.is_none() || checks.kept_old {
            return self.rollback_compiled(rollback_check(&run, &checks));
        }
        let target = partial::Target {
            program: &run.w.program,
            name: &run.w.name,
            full: &run.cs.source,
            dir: &run.cs.dir,
            ext: run.cs.ext,
            log: &run.cs.log_dir,
        };
        let cm = commit_ctx(&run, &mut checks, &target);
        self.commit_compiled(cm)
    }
}

/// The before, base and after texts of one source compile.
struct CompileFiles<'a> {
    disk: &'a File,
    before: Option<&'a File>,
    base_file: Option<&'a File>,
}

/// One source compile run, before its result is checked and committed or rolled back.
struct CompileRun<'a> {
    k: &'a str,
    w: &'a Wanted,
    disk: &'a File,
    sym_map: &'a BTreeMap<String, String>,
    defined: Vec<String>,
    before: Option<&'a File>,
    base_file: Option<&'a File>,
    have_before_snap: bool,
    before_sigs: &'a BTreeMap<Key, String>,
    cs: CompiledSource,
    after: AfterCompile,
}

struct CompiledSource {
    dir: PathBuf,
    source: PathBuf,
    log_dir: PathBuf,
    restore_log: PathBuf,
    safe: String,
    ext: &'static str,
    plan: Option<partial::Plan>,
    written: Result<String, String>,
    compile_errors: Vec<CompileError>,
}

/// The files and failures read back after a compile, and the project's snapshot.
struct AfterCompile {
    files: BTreeMap<Key, File>,
    failed: BTreeMap<Key, String>,
    snap: Option<ProjectSnap>,
}

/// The files and failures a `generate` call gives, with the program PLC assignment saved.
struct GeneratedFiles {
    files: BTreeMap<Key, File>,
    failed: BTreeMap<Key, String>,
}

fn merge_after(sync: &SyncDir, generated: &Generated) -> Result<GeneratedFiles, String> {
    let plcs = save_program_plcs(sync, &generated.programs)?;
    let mut files = BTreeMap::new();
    let mut failed = BTreeMap::new();
    let mut syms = BTreeMap::new();
    merge_generated(generated, &plcs, &mut files, &mut failed, &mut syms)?;
    Ok(GeneratedFiles { files, failed })
}

struct BlockAfter<'a> {
    before: Option<&'a File>,
    after: Option<&'a File>,
    failed: &'a BTreeMap<Key, String>,
}

struct BlockWriteResult<'a> {
    written: Result<String, String>,
    compile_errors: Vec<CompileError>,
    new_stamp: Option<&'a str>,
}

/// The checks on a compile run: what moved, what is said, and whether it has to roll back.
struct CompiledChecks<'a> {
    checked: Vec<String>,
    unchanged_blocks: Vec<String>,
    new_stamp: Option<String>,
    after: Option<&'a File>,
    said: String,
    compiled_note: String,
    bad_compile: bool,
    kept_old: bool,
}

fn check_compiled<'a>(run: &'a CompileRun<'_>, sync: &SyncDir) -> CompiledChecks<'a> {
    let plc = split_key(run.k).0;
    let checked: Vec<String> = run
        .cs
        .plan
        .as_ref()
        .map_or_else(|| run.defined.clone(), partial::Plan::blocks);
    let unchanged_blocks = if run.have_before_snap
        && let Some(snap) = &run.after.snap
    {
        unchanged_blocks_of(sync, snap, plc, &checked, run.before_sigs)
    } else {
        Vec::new()
    };
    let new_stamp = run
        .after
        .snap
        .as_ref()
        .and_then(|snap| source_stamp_of(sync, snap, plc, &run.w.name));
    let after = run.after.files.get(run.k);
    let said = run
        .cs
        .written
        .as_ref()
        .ok()
        .filter(|s| !s.is_empty())
        .map(|s| format!(" [{s}]"))
        .unwrap_or_default();
    let compiled_note = if let Some(p) = &run.cs.plan {
        format!("; {}", p.note(&run.w.name))
    } else if run.defined.is_empty() {
        String::new()
    } else {
        format!("; compiled {}", run.defined.join(", "))
    };
    let bad_compile = run.cs.written.is_err()
        || !unchanged_blocks.is_empty()
        || !run.cs.compile_errors.is_empty();
    let kept_old = run.cs.plan.is_none()
        && after.is_some_and(|a| {
            run.before
                .is_some_and(|b| b.text == a.text && b.text != run.disk.text)
        });
    CompiledChecks {
        checked,
        unchanged_blocks,
        new_stamp,
        after,
        said,
        compiled_note,
        bad_compile,
        kept_old,
    }
}

fn rollback_check<'a>(run: &'a CompileRun<'_>, checks: &'a CompiledChecks<'_>) -> CompileCheck<'a> {
    CompileCheck {
        k: run.k,
        w: run.w,
        disk: run.disk,
        before: run.before,
        base_file: run.base_file,
        after: checks.after,
        a_failed: &run.after.failed,
        sym_map: run.sym_map,
        plan: run.cs.plan.as_ref(),
        checked: &checks.checked,
        unchanged_blocks: &checks.unchanged_blocks,
        compile_errors: run.cs.compile_errors.clone(),
        written: run.cs.written.clone(),
        kept_old: checks.kept_old,
        source: &run.cs.source,
        dir: &run.cs.dir,
        log_dir: &run.cs.log_dir,
        restore_log: &run.cs.restore_log,
        safe: &run.cs.safe,
        ext: run.cs.ext,
    }
}

fn commit_ctx<'a>(
    run: &'a CompileRun<'_>,
    checks: &'a mut CompiledChecks<'_>,
    target: &'a partial::Target<'a>,
) -> CommitCtx<'a> {
    let new_stamp = checks.new_stamp.as_deref();
    let said = checks.said.as_str();
    let compiled_note = &mut checks.compiled_note;
    let a = checks.after.expect("checked above");
    CommitCtx {
        k: run.k,
        w: run.w,
        disk: run.disk,
        before: run.before,
        base_file: run.base_file,
        a,
        sym_map: run.sym_map,
        plan: run.cs.plan.as_ref(),
        target,
        new_stamp,
        compiled_note,
        said,
        source: &run.cs.source,
        dir: &run.cs.dir,
        log_dir: &run.cs.log_dir,
        restore_log: &run.cs.restore_log,
        safe: &run.cs.safe,
        ext: run.cs.ext,
    }
}

fn prepare_and_compile(
    sync: &SyncDir,
    s7: &mut dyn Step7,
    r: &mut Report,
    k: &str,
    w: &Wanted,
    files: CompileFiles<'_>,
    sym_map: &BTreeMap<String, String>,
) -> Result<Option<CompiledSource>, String> {
    let CompileFiles {
        disk,
        before,
        base_file,
    } = files;
    let bytes = match encode_cp1252(&to_crlf(&disk.text)) {
        Ok(b) => b,
        Err(c) => {
            r.item(
                k,
                "refused",
                format!("the character {c:?} has no place in STEP 7's code page (cp1252)"),
            );
            return Ok(None);
        }
    };
    let ext = disk
        .path
        .rsplit_once('.')
        .and_then(|(_, e)| SourceKind::from_extension(e))
        .unwrap_or_else(|| SourceKind::infer_from_text(&disk.text))
        .extension();
    let dir = sync.scratch("import");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let safe = source_file_name(&w.name).unwrap_or_else(|| "source".into());
    let source: PathBuf = dir.join(format!("{safe}.{ext}"));
    std::fs::write(&source, bytes).map_err(|e| format!("{}: {e}", source.display()))?;
    let log_dir = fresh_log(sync)?;
    let restore_log = sync.scratch("restore-log");
    let plan = partial::plan(
        &disk.text,
        before.map(|b| b.text.as_str()),
        base_file.map(|b| b.text.as_str()),
        sym_map,
    );
    let target = partial::Target {
        program: &w.program,
        name: &w.name,
        full: &source,
        dir: &dir,
        ext,
        log: &log_dir,
    };
    let (written, plan) = match plan.and_then(|p| partial::write(s7, &target, &p).map(|r| (r, p))) {
        Some((written, p)) => (written, Some(p)),
        None => (
            s7.write_source(&w.program, &w.name, &source, &log_dir),
            None,
        ),
    };
    let compiled_source = plan
        .as_ref()
        .map_or_else(|| w.name.clone(), |_| partial::temp_name(&w.name));
    let compile_errors = read_compile_errors(&log_dir, &compiled_source);
    Ok(Some(CompiledSource {
        dir,
        source,
        log_dir,
        restore_log,
        safe,
        ext,
        plan,
        written,
        compile_errors,
    }))
}

fn generate_after_compile(
    sync: &SyncDir,
    s7: &mut dyn Step7,
    w: &Wanted,
) -> Result<AfterCompile, String> {
    progress::switch(Phase::Verify);
    let after_gen = s7.generate(Some(std::slice::from_ref(w)), &sync.scratch("after"))?;
    let merged = merge_after(sync, &after_gen)?;
    let snap = s7.snapshot(&sync.scratch("after-meta"))?;
    Ok(AfterCompile {
        files: merged.files,
        failed: merged.failed,
        snap,
    })
}

fn unchanged_blocks_of(
    sync: &SyncDir,
    snap: &ProjectSnap,
    plc: &str,
    checked: &[String],
    before_sigs: &BTreeMap<Key, String>,
) -> Vec<String> {
    let snap_plcs = assign_plcs(
        &mut sync.settings(),
        &snap
            .programs
            .iter()
            .map(|p| p.program.clone())
            .collect::<Vec<_>>(),
    );
    let after_ps = snap_plcs
        .iter()
        .position(|p| p == plc)
        .map(|i| &snap.programs[i]);
    checked
        .iter()
        .filter(|b| {
            let bk = key(plc, b);
            let before_sig = before_sigs.get(&bk);
            let after_sig = after_ps
                .and_then(|ps| ps.blocks.get(*b))
                .map(|blk| &blk.compile_sig);
            match (before_sig, after_sig) {
                (Some(b_sig), Some(a_sig)) => b_sig == a_sig,
                (_, None) => true,
                (None, Some(_)) => false,
            }
        })
        .cloned()
        .collect()
}

fn source_stamp_of(sync: &SyncDir, snap: &ProjectSnap, plc: &str, name: &str) -> Option<String> {
    let mut settings = sync.settings();
    let snap_plcs = assign_plcs(
        &mut settings,
        &snap
            .programs
            .iter()
            .map(|p| p.program.clone())
            .collect::<Vec<_>>(),
    );
    let idx = snap_plcs.iter().position(|p| p == plc)?;
    snap.programs[idx]
        .sources
        .get(name)
        .map(|s| s.stamp.clone())
}

struct CompileCheck<'a> {
    k: &'a str,
    w: &'a Wanted,
    disk: &'a File,
    before: Option<&'a File>,
    base_file: Option<&'a File>,
    after: Option<&'a File>,
    a_failed: &'a BTreeMap<Key, String>,
    sym_map: &'a BTreeMap<String, String>,
    plan: Option<&'a partial::Plan>,
    checked: &'a [String],
    unchanged_blocks: &'a [String],
    compile_errors: Vec<CompileError>,
    written: Result<String, String>,
    kept_old: bool,
    source: &'a Path,
    dir: &'a Path,
    log_dir: &'a Path,
    restore_log: &'a Path,
    safe: &'a str,
    ext: &'a str,
}

impl<'a, 's> Write<'a, 's> {
    fn rollback_compiled(&mut self, cc: CompileCheck<'_>) -> Result<(), String> {
        let sync = self.sync;
        let s7 = &mut *self.s7;
        let r = &mut *self.r;
        let disk_files = self.disk;
        let base_files = self.base_files;
        let edits = &*self.edits;
        let bf = self.before;
        let before_sigs = &bf.sigs;
        let err_note = format_errors_inline(&cc.compile_errors);
        let why = cc
            .written
            .as_ref()
            .err()
            .map(|e| format!(" ({e})"))
            .unwrap_or_default();
        let restore_note = if let Some(p) = cc.plan {
            let compiled: Vec<String> = (cc.checked.iter())
                .filter(|b| !cc.unchanged_blocks.contains(b))
                .cloned()
                .collect();
            let prev = cc
                .before
                .or(cc.base_file)
                .map(|f| (f.text.as_str(), cc.written.is_ok()));
            let target = partial::Target {
                program: &cc.w.program,
                name: &cc.w.name,
                full: cc.source,
                dir: cc.dir,
                ext: cc.ext,
                log: cc.restore_log,
            };
            let mut note = partial::rollback(s7, &target, p, &compiled, prev);
            note += &catch_up_after_rollback(
                &CatchUpCtx {
                    sync,
                    w: cc.w,
                    k: cc.k,
                    source: cc.source,
                    dir: cc.dir,
                    log: cc.log_dir,
                    disk_files,
                    base_files,
                    sym_map: cc.sym_map,
                    edits,
                },
                s7,
            );
            note
        } else if !cc.kept_old
            && let Some(prev) = cc.before.or(cc.base_file)
            && cc.after.is_none_or(|a| a.text != prev.text)
        {
            let to = cc.dir.join(format!("{}.restore.{}", cc.safe, cc.ext));
            Self::restore_whole(s7, cc.w, &prev.text, &to, cc.restore_log)?
        } else if cc.before.is_none() && cc.after.is_some() {
            match s7.remove_source(&cc.w.program, &cc.w.name, cc.restore_log) {
                Ok(_) => "; new source removed".to_string(),
                Err(e) => format!("; removing new source failed ({e})"),
            }
        } else {
            String::new()
        };
        let msg = Self::rollback_message(&cc, &why, &err_note, &restore_note);
        let (plc, _) = split_key(cc.k);
        let msg = format!("{msg}{}", missing_udt_note(&cc.disk.text, plc, before_sigs));
        r.item_with_errors(cc.k, "not-written", msg, cc.compile_errors);
        Ok(())
    }

    fn rollback_message(
        cc: &CompileCheck<'_>,
        why: &str,
        err_note: &str,
        restore_note: &str,
    ) -> String {
        if cc.after.is_none() {
            let e = cc
                .a_failed
                .get(cc.k)
                .map(|e| format!(": {e}"))
                .unwrap_or_default();
            format!("STEP 7 has no source after the write{why}{e}{err_note}{restore_note}")
        } else if cc.kept_old && cc.written.is_err() {
            format!("STEP 7 still has the old source{why}: open in an editor?{err_note}")
        } else if !cc.unchanged_blocks.is_empty() {
            let joined = cc.unchanged_blocks.join(", ");
            if cc.written.is_err() {
                format!(
                    "the write failed, block(s) {joined} unchanged{why}{err_note}{restore_note}"
                )
            } else {
                format!(
                    "compile failed or did not update block(s) {joined}{err_note}{restore_note}"
                )
            }
        } else if !cc.compile_errors.is_empty() {
            format!("compile reported errors{err_note}{restore_note}")
        } else if cc.written.is_err() {
            format!("compile reported{why}{err_note}{restore_note}")
        } else {
            format!("STEP 7 still has the old source{why}: open in an editor?{err_note}")
        }
    }
}

struct CommitCtx<'a> {
    k: &'a str,
    w: &'a Wanted,
    disk: &'a File,
    before: Option<&'a File>,
    base_file: Option<&'a File>,
    a: &'a File,
    sym_map: &'a BTreeMap<String, String>,
    plan: Option<&'a partial::Plan>,
    target: &'a partial::Target<'a>,
    new_stamp: Option<&'a str>,
    compiled_note: &'a mut String,
    said: &'a str,
    source: &'a Path,
    dir: &'a Path,
    log_dir: &'a Path,
    restore_log: &'a Path,
    safe: &'a str,
    ext: &'a str,
}

impl<'a, 's> Write<'a, 's> {
    fn commit_compiled(&mut self, mut cm: CommitCtx<'_>) -> Result<(), String> {
        // the interface change's callers of the folder's other sources, compiled only when the
        // source's own write is in and its blocks moved: a source whose own state is pending
        // compiles nothing and is said in the note, so does a block without a source
        let whole;
        let iface = match cm.plan {
            Some(p) => p.iface(),
            None => {
                whole = partial::interface_changes_of(
                    &cm.disk.text,
                    cm.base_file.map(|f| f.text.as_str()),
                    cm.sym_map,
                );
                &whole
            }
        };
        if !iface.targets.is_empty() && self.compile_interface_callers(&mut cm, iface)? {
            return Ok(());
        }
        if cm.a.text == cm.disk.text {
            self.base.set(cm.k, Some(cm.disk), cm.new_stamp);
            self.r.item(
                cm.k,
                "verified",
                format!(
                    "written and compiled, STEP 7 gives back the disk's text{}{}",
                    cm.compiled_note, cm.said
                ),
            );
        } else {
            self.base.set(cm.k, Some(cm.a), cm.new_stamp);
            self.r.item(
                cm.k,
                "normalized",
                format!(
                    "written and compiled; STEP 7 gives back another text (its formatting){}{}",
                    cm.compiled_note, cm.said
                ),
            );
        }
        Ok(())
    }

    fn compile_interface_callers(
        &mut self,
        cm: &mut CommitCtx<'_>,
        iface: &partial::IfaceChanged,
    ) -> Result<bool, String> {
        let sync = self.sync;
        let s7 = &mut *self.s7;
        let disk_files = self.disk;
        let base_files = self.base_files;
        let bf = self.before;
        let edits = &*self.edits;
        let k = cm.k;
        let w = cm.w;
        let sym_map = cm.sym_map;
        let source = cm.source;
        let dir = cm.dir;
        let log_dir = cm.log_dir;
        let calls = partial::other_calls(
            &partial::CallsCtx {
                disk: disk_files,
                base_files,
                before_files: &bf.files,
                snap: bf.snap.as_ref(),
            },
            &w.program,
            k,
            sym_map,
            &iface.targets,
        );
        let place = Place {
            program: &w.program,
            source,
            dir,
            log: log_dir,
        };
        // the declaration-less blocks the callers name: generated first and put back after
        let mut caller_needs = super::sclb::Needs::default();
        for piece in &calls.compile {
            caller_needs.add(edits.caller_needs(sync, &w.program, &piece.parts));
        }
        let caller_first = super::sclb::first::First::of(caller_needs, || edits.original(sync));
        let caller_made = (caller_first.as_ref())
            .filter(|f| f.refusal().is_none())
            .map(|f| super::sclb::first::generate(s7, sync, &w.program, f));
        let (said_callers, failed) = compile_callers(s7, &place, calls);
        *cm.compiled_note += &said_callers;
        if let Some(f) = failed {
            let failure = CallerFailure {
                iface,
                place,
                caller_first: &caller_first,
                caller_made: &caller_made,
                fail: f,
            };
            self.handle_failed_caller(cm, failure)?;
            return Ok(true);
        }
        if let Some((first, made)) = caller_first.as_ref().zip(caller_made.as_ref()) {
            let (back_note, bad) =
                super::sclb::first::put_back_callers(s7, sync, &w.program, first, made);
            *cm.compiled_note += &back_note;
            if bad {
                *cm.compiled_note += "; putting the callers' declarations back failed";
            }
        }
        Ok(false)
    }

    fn handle_failed_caller(
        &mut self,
        cm: &CommitCtx<'_>,
        failure: CallerFailure<'_>,
    ) -> Result<(), String> {
        let mut note = format!(
            "{} does not compile against the new interface of {}: {}",
            failure.fail.said,
            failure.iface.names.join(", "),
            failure.fail.error
        );
        note += &self.restore_failed_caller(cm, &failure)?;
        note += &self.undo_failed_caller(cm, &failure);
        let errors = if failure.fail.errors.is_empty() {
            read_compile_errors(cm.log_dir, &partial::temp_name(&failure.fail.source))
        } else {
            failure.fail.errors
        };
        let err_note = format_errors_inline(&errors);
        self.r
            .item_with_errors(cm.k, "not-written", format!("{note}{err_note}"), errors);
        Ok(())
    }

    fn restore_failed_caller(
        &mut self,
        cm: &CommitCtx<'_>,
        failure: &CallerFailure<'_>,
    ) -> Result<String, String> {
        let sync = self.sync;
        let s7 = &mut *self.s7;
        let prev = cm.before.or(cm.base_file);
        let restored = match cm.plan {
            Some(p) => {
                let prev = prev.map(|prev| (prev.text.as_str(), true));
                Ok(partial::rollback(
                    s7,
                    &cm.target.with_log(cm.restore_log),
                    p,
                    &p.blocks(),
                    prev,
                ))
            }
            None => match prev {
                Some(prev) => {
                    let to = cm.dir.join(format!("{}.restore.{}", cm.safe, cm.ext));
                    Self::restore_whole(s7, cm.w, &prev.text, &to, cm.restore_log)
                }
                None => Ok(String::new()),
            },
        };
        match restored {
            Ok(s) => Ok(s),
            Err(e) => {
                let _ = put_back_caller_first(s7, sync, cm.w, failure);
                Err(e)
            }
        }
    }

    fn undo_failed_caller(&mut self, cm: &CommitCtx<'_>, failure: &CallerFailure<'_>) -> String {
        let sync = self.sync;
        let disk_files = self.disk;
        let base_files = self.base_files;
        let edits = &*self.edits;
        let s7 = &mut *self.s7;
        let place = failure.place;
        let mut note = undo_callers(s7, &place.with_log(cm.restore_log), &failure.fail.done);
        if cm.plan.is_some() {
            note += &catch_up_after_rollback(
                &CatchUpCtx {
                    sync,
                    w: cm.w,
                    k: cm.k,
                    source: cm.source,
                    dir: cm.dir,
                    log: cm.log_dir,
                    disk_files,
                    base_files,
                    sym_map: cm.sym_map,
                    edits,
                },
                s7,
            );
        }
        note += &put_back_caller_first(s7, sync, cm.w, failure);
        note
    }
}

struct CallerFailure<'a> {
    iface: &'a partial::IfaceChanged,
    place: Place<'a>,
    caller_first: &'a Option<super::sclb::first::First>,
    caller_made: &'a Option<super::sclb::first::Made>,
    fail: CallerFail,
}

fn put_back_caller_first(
    s7: &mut dyn Step7,
    sync: &SyncDir,
    w: &Wanted,
    failure: &CallerFailure<'_>,
) -> String {
    let (Some(first), Some(made)) = (failure.caller_first, failure.caller_made) else {
        return String::new();
    };
    let (note, _) = super::sclb::first::put_back_callers(s7, sync, &w.program, first, made);
    note
}
