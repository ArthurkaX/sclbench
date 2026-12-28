use super::*;
use crate::desktop::selection::ProgramRef;
use crate::s7p_read::{BlockInfo, BlockSnap, ProgramBlocks, ProgramSnap, SourceSnap};
use crate::sources::resolve_defined_blocks;
use crate::step7::BlockFrom;
use std::path::{Path, PathBuf};

pub(crate) struct FakeSource {
    pub(super) kind: SourceKind,
    pub(super) text: String,
    pub(super) stamp_ver: u32,
    pub(super) timestamp_ms: Option<i64>,
}

/// STEP 7 in memory: blocks and sources of one program (also the write's copy in
/// `write_build`'s tests).
pub(crate) struct Fake {
    pub(crate) blocks: BTreeMap<String, String>,
    pub(super) symbols: BTreeMap<String, String>,
    pub(crate) sources: BTreeMap<String, FakeSource>,
    pub(super) scl_blocks: BTreeSet<String>,
    pub(super) block_seq: BTreeMap<String, u32>,
    pub(super) block_ts: BTreeMap<String, i64>,
    pub(super) open: Vec<String>,
    pub(super) open_sources: Vec<String>,
    pub(super) reformat: bool,
    pub(crate) fail_gen: Vec<String>,
    pub(super) compile_lies: bool,
    pub(super) compile_output: Option<String>,
    pub(super) writes: Vec<String>,
    pub(super) source_writes: Vec<String>,
    /// The sources `compile_source` compiled, in order.
    pub(crate) compiles: Vec<String>,
    /// `add_source` answers as the C helper does: it needs s7com32.
    pub(super) add_refused: bool,
    pub(super) generate_calls: usize,
    pub(super) generated_requests: Vec<Vec<String>>,
    pub(super) use_snapshot: bool,
    pub(super) change_on_reread: Option<String>,
    pub(super) unlisted: bool,
    /// The symbol table: its rows in STEP 7's record order.
    pub(crate) table: Vec<crate::symbols::Row>,
    /// A row STEP 7 adds to the table while it generates blocks' sources (`CTU` for an
    /// instance DB of SFB 0).
    pub(crate) generate_adds: Option<crate::symbols::Row>,
    /// Whether the project's files give the table (else only COM's export does).
    pub(super) table_in_files: bool,
    /// Each `SymbolTable.Import`: its flag and number of rows.
    pub(super) symbol_imports: Vec<(u8, usize)>,
    /// The run's stage at each generate and write (`progress`).
    pub(super) stages: Vec<String>,
    /// The error pane of an editor window a failed compile left open, as the helper before dlib
    /// read it again on every later write (`None`: no window left).
    pub(super) left_pane: Option<String>,
    /// Every write, source compile, symbol import and copy, in order (`write_build`'s tests).
    pub(crate) seen: std::sync::Arc<std::sync::Mutex<Vec<String>>>,
    /// The run's meter at each source compile and copy: `compile 1/1 fb2_Motor`.
    pub(crate) meter: std::sync::Arc<std::sync::Mutex<Vec<String>>>,
    /// The blocks the helper's `COPY` does not find.
    pub(crate) fail_copy: Vec<String>,
    /// A source whose first compile fails (the pane an error left: a caller that does not
    /// fit), once: the compile after it succeeds.
    pub(crate) fail_compile_once: Vec<String>,
    /// A source whose compile answers Ok but rewrites no block (STEP 7's pane keeps the errors),
    /// once: the compile after it works.
    pub(crate) compile_lies_once: Vec<String>,
    pub(crate) panic_on_source: Option<String>,
    /// Compile calls (1-based) whose editor fails to start (a leftover window), once.
    pub(crate) start_fail_at: Vec<usize>,
    /// How many `compile_source` calls were made.
    pub(crate) compile_calls: usize,
    /// The blocks a `COPY` fails on for another reason (a locked project).
    pub(crate) break_copy: Vec<String>,
    /// The blocks a put-back `COPY` from an original project fails on (a locked project).
    pub(crate) break_back: Vec<String>,
    /// `copy_blocks` calls: the project copied from, and the blocks asked for in one call.
    pub(crate) copy_batches: Vec<(Option<PathBuf>, Vec<String>)>,
    /// Each generate's blocks noted in `seen` too (`generate FC1 FB2`).
    pub(crate) note_generate: bool,
    /// System blocks (`SFB*`/`SFC*`) reported as upload stubs without declarations.
    pub(crate) undeclared_sfb: Vec<String>,
    /// Per-program undeclared stubs, when the test needs different programs to differ.
    pub(crate) undeclared_by_program: BTreeMap<String, Vec<String>>,
    /// The project folder the library interface graph reads (none: like a test without a project).
    pub(crate) project_dir: Option<PathBuf>,
    /// Blocks whose compiled source differs from the block a put-back restores.
    pub(crate) differs_from_source: BTreeSet<String>,
    /// Projects other than this one, as `programs(Some(path))` lists them.
    pub(crate) projects: BTreeMap<PathBuf, Vec<ProgramBlocks>>,
}

pub(crate) fn program() -> ProgramRef {
    ProgramRef {
        name: "S7 Program".into(),
        parent: "CPU314".into(),
    }
}

impl Fake {
    pub(crate) fn new(blocks: &[(&str, &str)]) -> Fake {
        Fake {
            blocks: blocks
                .iter()
                .map(|(b, t)| (b.to_string(), t.to_string()))
                .collect(),
            symbols: BTreeMap::new(),
            sources: BTreeMap::new(),
            scl_blocks: BTreeSet::new(),
            block_seq: blocks.iter().map(|(b, _)| (b.to_string(), 1)).collect(),
            block_ts: BTreeMap::new(),
            open: vec![],
            open_sources: vec![],
            reformat: false,
            fail_gen: vec![],
            compile_lies: false,
            compile_output: None,
            writes: vec![],
            source_writes: vec![],
            compiles: vec![],
            add_refused: false,
            generate_calls: 0,
            generated_requests: vec![],
            use_snapshot: false,
            change_on_reread: None,
            unlisted: false,
            table: Vec::new(),
            table_in_files: true,
            generate_adds: None,
            symbol_imports: Vec::new(),
            stages: Vec::new(),
            left_pane: None,
            seen: Default::default(),
            meter: Default::default(),
            fail_copy: Vec::new(),
            fail_compile_once: Vec::new(),
            compile_lies_once: Vec::new(),
            panic_on_source: None,
            start_fail_at: Vec::new(),
            compile_calls: 0,
            break_copy: Vec::new(),
            break_back: Vec::new(),
            copy_batches: Vec::new(),
            note_generate: false,
            undeclared_sfb: Vec::new(),
            undeclared_by_program: BTreeMap::new(),
            project_dir: None,
            differs_from_source: BTreeSet::new(),
            projects: BTreeMap::new(),
        }
    }

    /// A project this fake lists for `programs(Some(path))`, with one program of `name`.
    pub(crate) fn project(&mut self, path: &Path, name: &str, blocks: &[&str]) {
        let blocks = blocks
            .iter()
            .map(|b| BlockInfo {
                name: (*b).to_owned(),
                is_scl: false,
                language: None,
                family: String::new(),
                author: String::new(),
                version: String::new(),
            })
            .collect();
        let p = ProgramBlocks {
            program: ProgramRef {
                name: name.into(),
                parent: "CPU314".into(),
            },
            station: String::new(),
            cpu: "CPU314".into(),
            folder: Some("1".into()),
            blocks: Some(blocks),
            has_sources: true,
        };
        self.projects.entry(path.to_path_buf()).or_default().push(p);
    }

    /// A source in the Sources folder, as STEP 7 holds it.
    pub(crate) fn add_source(&mut self, name: &str, kind: SourceKind, text: &str) {
        let source = FakeSource {
            kind,
            text: text.to_string(),
            stamp_ver: 1,
            timestamp_ms: None,
        };
        self.sources.insert(name.to_string(), source);
    }

    /// A block STEP 7 holds, with its text.
    pub(crate) fn add_block(&mut self, block: &str, text: &str) {
        self.blocks.insert(block.to_string(), text.to_string());
        self.bump_block(block);
    }

    fn note(&self, what: String) {
        self.seen.lock().unwrap().push(what);
    }

    /// The meter's stage and item now, as a window would read them.
    fn read_meter(&self) {
        let Some(m) = crate::progress::meter() else {
            return;
        };
        let r = m.reading();
        let stage = r.stage.map(|s| s.to_string()).unwrap_or_default();
        let line = format!("{stage} {}", r.item.unwrap_or_default());
        self.meter.lock().unwrap().push(line);
    }

    /// The blocks a compiled source text writes.
    fn compile_blocks(&mut self, text: &str, kind: SourceKind) {
        let sym_map: BTreeMap<String, String> = self
            .symbols
            .iter()
            .map(|(b, s)| (s.to_ascii_lowercase(), b.clone()))
            .collect();
        for b in resolve_defined_blocks(text, &sym_map) {
            if !self.open.contains(&b) {
                if kind == SourceKind::Scl && !b.starts_with("DB") && !b.starts_with("UDT") {
                    self.scl_blocks.insert(b.clone());
                } else if !self.blocks.contains_key(&b) {
                    self.blocks.insert(b.clone(), format!("compiled {b}\n"));
                }
                self.bump_block(&b);
            }
        }
    }

    pub(super) fn bump_block(&mut self, b: &str) {
        let next = self.block_seq.get(b).copied().unwrap_or(0) + 1;
        self.block_seq.insert(b.to_string(), next);
    }
}

impl Step7 for Fake {
    fn snapshot(&mut self, _: &Path) -> Result<Option<ProjectSnap>, String> {
        if !self.use_snapshot {
            return Ok(None);
        }
        let sym_to_block: BTreeMap<String, String> = self
            .symbols
            .iter()
            .map(|(b, s)| (s.to_ascii_lowercase(), b.clone()))
            .collect();
        let mut blks = BTreeMap::new();
        let hash_text = |s: &str| {
            let mut h = crate::util::Sha256::new();
            h.update(s.as_bytes());
            h.finish_hex()
        };
        for (b, text) in &self.blocks {
            let seq = self.block_seq.get(b).copied().unwrap_or(1);
            let sym = self.symbols.get(b).cloned();
            let is_scl = self.scl_blocks.contains(b);
            blks.insert(
                b.clone(),
                BlockSnap {
                    source_flags: Vec::new(),
                    name: b.clone(),
                    symbol: sym.clone(),
                    is_scl,
                    stamp: format!(
                        "fake:{seq}:{}:{}",
                        sym.as_deref().unwrap_or(""),
                        hash_text(text)
                    ),
                    compile_sig: format!("sig:{seq}:{}", text.len()),
                    timestamp_ms: self.block_ts.get(b).copied(),
                    content: Some(hash_text(text)),
                },
            );
        }
        for b in &self.scl_blocks {
            if !blks.contains_key(b) {
                let seq = self.block_seq.get(b).copied().unwrap_or(1);
                let sym = self.symbols.get(b).cloned();
                blks.insert(
                    b.clone(),
                    BlockSnap {
                        source_flags: Vec::new(),
                        name: b.clone(),
                        symbol: sym,
                        is_scl: true,
                        stamp: format!("fake:scl:{seq}"),
                        compile_sig: format!("sig:{seq}"),
                        timestamp_ms: self.block_ts.get(b).copied(),
                        content: Some(hash_text(&format!("scl:{b}"))),
                    },
                );
            }
        }
        let mut srcs = BTreeMap::new();
        for (name, fs) in &self.sources {
            srcs.insert(
                name.clone(),
                SourceSnap {
                    name: name.clone(),
                    kind: fs.kind,
                    stamp: format!(
                        "fake-src:{}:{}:{}",
                        fs.stamp_ver,
                        fs.kind.extension(),
                        hash_text(&fs.text)
                    ),
                    defined_blocks: resolve_defined_blocks(&fs.text, &sym_to_block),
                    text: Some(normalize(&fs.text)),
                    timestamp_ms: fs.timestamp_ms,
                },
            );
        }
        Ok(Some(ProjectSnap {
            programs: vec![ProgramSnap {
                folder: Some("00000001".into()),
                program: program(),
                blocks: blks,
                sources: srcs,
                symbol_to_block: sym_to_block,
                symbols: if self.table_in_files {
                    Ok(crate::symbols::Table::new(self.table.clone()))
                } else {
                    Err("SYMLIST.DBF locked".into())
                },
            }],
            via: "fake",
        }))
    }

    fn reread(&mut self) -> Option<ProjectSnap> {
        if let Some(block) = self.change_on_reread.take() {
            self.bump_block(&block);
        }
        self.snapshot(Path::new("")).ok().flatten()
    }

    fn generate(&mut self, only: Option<&[Wanted]>, out: &Path) -> Result<Generated, String> {
        if only.is_none_or(|o| o.iter().any(|w| w.kind == WantedKind::Block))
            && let Some(row) = self.generate_adds.take()
        {
            self.table.push(row);
        }
        self.stages
            .extend(crate::progress::current().map(|s| s.to_string()));
        self.generate_calls += 1;
        self.generated_requests.push(
            only.map(|o| {
                o.iter()
                    .map(|w| match w.kind {
                        WantedKind::Block => w.name.clone(),
                        WantedKind::Source => format!("S:{}", w.name),
                        WantedKind::Symbols => "Y:".into(),
                    })
                    .collect()
            })
            .unwrap_or_else(|| vec!["*".into()]),
        );
        if self.note_generate {
            let asked = self.generated_requests.last().cloned().unwrap_or_default();
            self.note(format!("generate {}", asked.join(" ")));
            self.read_meter();
        }
        if self.unlisted {
            return Err(format!(
                "{} C:\\S7\\plant for dev (open it once …)",
                crate::step7::NOT_LISTED
            ));
        }
        let _ = std::fs::remove_dir_all(out);
        std::fs::create_dir_all(out).unwrap();
        let mut g = Generated {
            programs: vec![program()],
            blocks: vec![],
            sources: vec![],
            symbols: vec![],
        };
        if only.is_none_or(|o| o.iter().any(|w| w.kind == WantedKind::Symbols)) {
            // STEP 7 exports in its record order, which the view does not keep
            let f = out.join("0-symbols.sdf");
            let rows: Vec<_> = self.table.iter().rev().cloned().collect();
            std::fs::write(&f, crate::symbols::import_bytes(&rows).unwrap()).unwrap();
            let failing = self.fail_gen.iter().any(|f| f == "Y:");
            g.symbols.push(crate::step7::GenSymbols {
                program: 0,
                result: if failing { Err("E_FAIL".into()) } else { Ok(f) },
            });
        }
        let all_blocks: BTreeSet<String> = self
            .blocks
            .keys()
            .chain(self.scl_blocks.iter())
            .cloned()
            .collect();
        for b in &all_blocks {
            if only.is_some_and(|o| {
                !o.iter()
                    .any(|w| w.kind == WantedKind::Block && w.name == *b)
            }) {
                continue;
            }
            let result = if self.fail_gen.contains(b) || self.scl_blocks.contains(b) {
                Err("GenerateSource failed: 0x80004005 (E_FAIL)".to_string())
            } else {
                let t = &self.blocks[b];
                let f = out.join(format!("0-{b}.awl"));
                std::fs::write(&f, encode_cp1252(&t.replace('\n', "\r\n")).unwrap()).unwrap();
                Ok(f)
            };
            g.blocks.push(crate::step7::GenBlock {
                program: 0,
                block: b.clone(),
                symbol: self.symbols.get(b).cloned(),
                result,
            });
        }
        for (i, (name, fs)) in self.sources.iter().enumerate() {
            if only.is_some_and(|o| {
                !o.iter()
                    .any(|w| w.kind == WantedKind::Source && w.name == *name)
            }) {
                continue;
            }
            let f = out.join(format!("0-src-{i}.{}", fs.kind.extension()));
            std::fs::write(&f, encode_cp1252(&fs.text.replace('\n', "\r\n")).unwrap()).unwrap();
            g.sources.push(crate::step7::GenSource {
                program: 0,
                name: name.clone(),
                kind: fs.kind,
                result: Ok(f),
            });
        }
        Ok(g)
    }

    fn write(
        &mut self,
        p: &ProgramRef,
        block: &str,
        source: &Path,
        out: &Path,
    ) -> Result<String, String> {
        let _ = p;
        self.stages
            .extend(crate::progress::current().map(|s| s.to_string()));
        // the output an earlier write left is not removed here: the import removes it (dlib)
        let _ = std::fs::create_dir_all(out);
        self.writes.push(block.to_string());
        self.note(format!("block {block}"));
        self.read_meter();
        if self.open.iter().any(|b| b == block) {
            return Ok("compiled".into());
        }
        // the helper's precheck: a block STEP 7 gives no source of is not written (s7write.c)
        if self.fail_gen.iter().any(|b| b == block) && self.blocks.contains_key(block) {
            return Err(format!(
                "{block} not written: STEP 7 gives no source of it (E_FAIL): is it open in an editor?"
            ));
        }
        let text = blocks::decode(&std::fs::read(source).unwrap()).replace("\r\n", "\n");
        // a text STEP 7 does not compile: the block stays, its source's window and pane stay open
        if text.contains("NOT_COMPILED") {
            let src = crate::step7::source_name(block);
            let pane = format!(
                "Compile: plant\\S7 Program\\Sources Files\\{src}\nE Ln 000003 Col 001: Unknown keyword.\nCompiler result: 1 Error(s), 0 Warning(s)\n"
            );
            std::fs::write(out.join(crate::step7::COMPILE_OUTPUT_FILE), &pane).unwrap();
            self.left_pane = Some(pane);
            return Err(format!("{block} compile error"));
        }
        if let Some(pane) = &self.left_pane {
            std::fs::write(out.join(crate::step7::COMPILE_OUTPUT_FILE), pane).unwrap();
        }
        let text = if self.reformat {
            text.replace("  ", " ")
        } else {
            text
        };
        self.blocks.insert(block.to_string(), text);
        self.bump_block(block);
        Ok("compiled".into())
    }

    fn write_stub(
        &mut self,
        p: &ProgramRef,
        block: &str,
        source: &Path,
        out: &Path,
    ) -> Result<String, String> {
        let held = std::mem::take(&mut self.fail_gen);
        let written = self.write(p, block, source, out);
        self.fail_gen = held;
        written
    }

    fn remove_source(&mut self, p: &ProgramRef, name: &str, _out: &Path) -> Result<String, String> {
        assert_eq!(p, &program());
        self.note(format!("remove source {name}"));
        self.sources.remove(name);
        Ok(format!("{name} removed"))
    }

    fn write_source(
        &mut self,
        p: &ProgramRef,
        name: &str,
        source: &Path,
        out: &Path,
    ) -> Result<String, String> {
        let _ = p;
        // the output an earlier write left is not removed here: the import removes it (dlib)
        let _ = std::fs::create_dir_all(out);
        self.source_writes.push(name.to_string());
        self.note(format!("source {name}"));
        if self.panic_on_source.as_deref() == Some(name) {
            panic!("boom in {name}");
        }
        self.read_meter();
        if self.open_sources.iter().any(|s| s == name) {
            return Err(format!("{name}: open in editor"));
        }
        let kind = source
            .extension()
            .and_then(|e| SourceKind::from_extension(&e.to_string_lossy()))
            .unwrap_or(SourceKind::Scl);
        let text = blocks::decode(&std::fs::read(source).unwrap()).replace("\r\n", "\n");
        // a source STEP 7 does not compile: its blocks stay as they were, the source as added
        // (Sources.Add before Compile, VM 12-11); the import puts a previous source back
        if text.contains("NOT_COMPILED") {
            let pane = format!(
                "Compile: plant\\S7 Program\\Sources Files\\{name}\nE Ln 000003 Col 001: Unknown keyword.\nCompiler result: 1 Error(s), 0 Warning(s)\n"
            );
            std::fs::write(out.join(crate::step7::COMPILE_OUTPUT_FILE), &pane).unwrap();
            let next_ver = self.sources.get(name).map_or(1, |s| s.stamp_ver + 1);
            self.sources.insert(
                name.to_string(),
                FakeSource {
                    kind,
                    text,
                    stamp_ver: next_ver,
                    timestamp_ms: None,
                },
            );
            return Err(format!("{name} compile error"));
        }
        let text = if self.reformat {
            text.replace("  ", " ")
        } else {
            text
        };
        let next_ver = self.sources.get(name).map_or(1, |s| s.stamp_ver + 1);
        let prev_ts = self.sources.get(name).and_then(|s| s.timestamp_ms);
        self.sources.insert(
            name.to_string(),
            FakeSource {
                kind,
                text: text.clone(),
                stamp_ver: next_ver,
                timestamp_ms: prev_ts,
            },
        );
        if self.compile_lies {
            if let Some(msg) = &self.compile_output {
                std::fs::write(out.join(crate::step7::COMPILE_OUTPUT_FILE), msg.as_bytes())
                    .unwrap();
            }
        } else {
            self.compile_blocks(&text, kind);
        }
        Ok("compiled".into())
    }

    /// The helper's Sources.Add: the file as the source `name`, not compiled.
    fn add_source(
        &mut self,
        p: &ProgramRef,
        name: &str,
        file: &Path,
        _: &Path,
    ) -> Result<(), String> {
        assert_eq!(p, &program());
        if self.add_refused {
            return Err(crate::step7::needs_s7com32("adding a source"));
        }
        self.note(format!("add source {name}"));
        let kind = file
            .extension()
            .and_then(|e| SourceKind::from_extension(&e.to_string_lossy()))
            .unwrap_or(SourceKind::Scl);
        let text = blocks::decode(&std::fs::read(file).unwrap()).replace("\r\n", "\n");
        let next_ver = self.sources.get(name).map_or(1, |s| s.stamp_ver + 1);
        let source = FakeSource {
            kind,
            text,
            stamp_ver: next_ver,
            timestamp_ms: None,
        };
        self.sources.insert(name.to_string(), source);
        Ok(())
    }

    fn compile_source(
        &mut self,
        p: &ProgramRef,
        name: &str,
        _fresh: bool,
        out: &Path,
    ) -> Result<(), String> {
        assert_eq!(p, &program());
        let _ = std::fs::create_dir_all(out);
        self.note(format!("compile {name}"));
        self.compiles.push(name.to_string());
        self.compile_calls += 1;
        if let Some(at) = self
            .start_fail_at
            .iter()
            .position(|n| *n == self.compile_calls)
        {
            self.start_fail_at.remove(at);
            return Err(format!(
                "{name} compile error: Compile failed: 0x80004005 An error occurred during start of the application."
            ));
        }
        let (kind, text) = match self.sources.get(name) {
            Some(s) => (s.kind, s.text.clone()),
            None => return Err(format!("{name}: no such source")),
        };
        if let Some(at) = self.fail_compile_once.iter().position(|s| {
            name.eq_ignore_ascii_case(s)
                || name
                    .to_ascii_lowercase()
                    .ends_with(&format!("_{}", s.to_ascii_lowercase()))
        }) {
            self.fail_compile_once.remove(at);
            let pane = format!(
                "Compile: plant\\S7 Program\\Sources Files\\{name}\nE Ln 000003 Col 001: Unknown keyword.\nCompiler result: 1 Error(s), 0 Warning(s)\n"
            );
            std::fs::write(out.join(crate::step7::COMPILE_OUTPUT_FILE), &pane).unwrap();
            return Err(format!("{name} compile error"));
        }
        if let Some(at) = self.compile_lies_once.iter().position(|s| s == name) {
            self.compile_lies_once.remove(at);
            if let Some(msg) = &self.compile_output {
                std::fs::write(out.join(crate::step7::COMPILE_OUTPUT_FILE), msg.as_bytes())
                    .unwrap();
            }
            return Ok(());
        }
        if text.contains("NOT_COMPILED") {
            let pane = format!(
                "Compile: plant\\S7 Program\\Sources Files\\{name}\nE Ln 000003 Col 001: Unknown keyword.\nCompiler result: 1 Error(s), 0 Warning(s)\n"
            );
            std::fs::write(out.join(crate::step7::COMPILE_OUTPUT_FILE), &pane).unwrap();
            return Err(format!("{name} compile error"));
        }
        if self.compile_lies {
            if let Some(msg) = &self.compile_output {
                std::fs::write(out.join(crate::step7::COMPILE_OUTPUT_FILE), msg.as_bytes())
                    .unwrap();
            }
            return Ok(());
        }
        self.compile_blocks(&text, kind);
        Ok(())
    }

    fn list_project(&mut self, _: &Path) -> Result<String, String> {
        self.unlisted = false;
        Ok("listed".into())
    }

    /// The helper's `COPY`: the block of the project `from` (the Standard Library without one).
    fn undeclared_system_blocks(&mut self, p: &ProgramRef) -> Vec<String> {
        self.undeclared_by_program
            .get(&p.name)
            .cloned()
            .unwrap_or_else(|| self.undeclared_sfb.clone())
    }

    fn programs(&mut self, project: Option<&Path>, _: &Path) -> Result<Vec<ProgramBlocks>, String> {
        if let Some(p) = project
            && let Some(projects) = self.projects.get(p)
        {
            return Ok(projects.clone());
        }
        let dir = match project {
            Some(p) => p.to_path_buf(),
            None => self.project_dir().ok_or_else(|| {
                crate::step7::needs_s7com32("listing the blocks of a project without a path")
            })?,
        };
        crate::s7p_read::program_blocks(&dir)
    }

    fn project_dir(&self) -> Option<PathBuf> {
        self.project_dir.clone()
    }

    fn block_differs_from(
        &mut self,
        _: &ProgramRef,
        block: &str,
        _: &Path,
        _: &str,
    ) -> Option<bool> {
        Some(self.differs_from_source.contains(block))
    }

    fn copy_block(
        &mut self,
        p: &ProgramRef,
        block: &str,
        from: Option<&Path>,
        _out: &Path,
    ) -> Result<String, String> {
        let _ = p;
        let whence = from.map_or("the Standard Library".into(), |f| {
            f.file_name().unwrap().to_string_lossy().into_owned()
        });
        self.note(format!("copy {block} from {whence}"));
        self.read_meter();
        if self.break_copy.iter().any(|b| b == block)
            || (from.is_some() && self.break_back.iter().any(|b| b == block))
        {
            return Err(format!("{block}: the project is locked"));
        }
        if self.fail_copy.iter().any(|b| b == block) {
            // the helpers' words
            return Err(format!("{block} is not in {whence}"));
        }
        self.blocks
            .insert(block.to_string(), format!("copied {block}\n"));
        self.bump_block(block);
        Ok(format!("{block} copied from {whence}"))
    }

    fn copy_blocks(
        &mut self,
        p: &ProgramRef,
        from: BlockFrom,
        blocks: &[String],
        _out: &Path,
    ) -> Result<Vec<Result<String, String>>, String> {
        let _ = p;
        let (path, whence): (Option<PathBuf>, String) = match from {
            BlockFrom::Library => (None, "the Standard Library".into()),
            BlockFrom::Project { project, .. } => (
                Some(project.to_path_buf()),
                project.file_name().unwrap().to_string_lossy().into_owned(),
            ),
        };
        self.copy_batches.push((path.clone(), blocks.to_vec()));
        let mut answers = Vec::with_capacity(blocks.len());
        for block in blocks {
            self.note(format!("copy {block} from {whence}"));
            self.read_meter();
            let answer = if self.break_copy.iter().any(|b| b == block)
                || (path.is_some() && self.break_back.iter().any(|b| b == block))
            {
                Err(format!("{block}: the project is locked"))
            } else if self.fail_copy.iter().any(|b| b == block) {
                Err(format!("{block} is not in {whence}"))
            } else {
                self.blocks
                    .insert(block.to_string(), format!("copied {block}\n"));
                self.bump_block(block);
                Ok(format!("{block} copied from {whence}"))
            };
            answers.push(answer);
        }
        Ok(answers)
    }

    fn remove_blocks(
        &mut self,
        p: &ProgramRef,
        blocks: &[String],
        _out: &Path,
    ) -> Result<(), String> {
        assert_eq!(p, &program());
        self.note(format!("remove {}", blocks.join(" ")));
        for b in blocks {
            self.blocks.remove(b);
        }
        Ok(())
    }

    /// STEP 7's import as seen on the VM: flag 1 updates the row of the same name, flag 2 the
    /// row at the same address, any other row is added; nothing is deleted.
    fn write_symbols(
        &mut self,
        p: &ProgramRef,
        file: &Path,
        flag: crate::symbols::ImportFlag,
        _out: &Path,
    ) -> Result<String, String> {
        use crate::symbols::ImportFlag;
        assert_eq!(p, &program());
        let text = blocks::decode_cp1252(&std::fs::read(file).unwrap());
        let rows = crate::symbols::parse(&text).unwrap();
        self.symbol_imports.push((flag.code(), rows.len()));
        self.note(format!("symbols {}", rows.len()));
        for mut r in rows {
            r.address = step7_address(&r.address);
            let hit = self.table.iter_mut().find(|t| match flag {
                ImportFlag::NameLeading => t.name == r.name,
                ImportFlag::AddressLeading => t.address_key() == r.address_key(),
            });
            match hit {
                Some(t) => *t = r,
                None => self.table.push(r),
            }
        }
        Ok("Error: 0, Warning(s): 0, Conflict(s): 0".into())
    }
}

/// An address as STEP 7's table spells it: the area in 4 places, the byte or number right in 5,
/// then the bit (`M       1.0`, `MW     10`, `FC      1`).
fn step7_address(a: &str) -> String {
    let a: String = a
        .split_whitespace()
        .collect::<String>()
        .to_ascii_uppercase();
    let digits = a.find(|c: char| c.is_ascii_digit()).unwrap_or(a.len());
    let (area, number) = a.split_at(digits);
    let (byte, bit) = match number.split_once('.') {
        Some((b, bit)) => (b, format!(".{bit}")),
        None => (number, String::new()),
    };
    format!("{area:<4}{byte:>5}{bit}")
}

pub(crate) struct Tmp(pub(crate) PathBuf);
impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub(crate) fn setup(tag: &str) -> (Tmp, SyncDir, ProjectRef) {
    let root = std::env::temp_dir().join(format!("s7daemon-test-{tag}-{}", crate::util::unique()));
    let sync = SyncDir::new(&root.join("plant-s7sync"), "git");
    let project = ProjectRef {
        name: "plant".into(),
        path: Some(r"C:\S7\plant".into()),
        online: false,
    };
    assert!(sync.prepare(r"C:\S7\plant").unwrap());
    (Tmp(root), sync, project)
}

pub(crate) fn outcomes(r: &Report) -> Vec<(String, &'static str)> {
    r.items.iter().map(|i| (i.key.clone(), i.outcome)).collect()
}

pub(crate) fn o(k: &str, out: &'static str) -> (String, &'static str) {
    (format!("S7_Program/{k}"), out)
}

pub(crate) fn disk(sync: &SyncDir, path: &str) -> String {
    String::from_utf8(std::fs::read(sync.root.join(path)).unwrap()).unwrap()
}

pub(crate) fn edit(sync: &SyncDir, path: &str, text: &str) {
    let full = sync.root.join(path);
    std::fs::create_dir_all(full.parent().unwrap()).unwrap();
    std::fs::write(full, text.replace('\n', "\r\n")).unwrap();
}

pub(crate) const FC1: &str = "view/S7_Program/Blocks/fc1_Motor.awl";
pub(crate) const FC2: &str = "view/S7_Program/Blocks/fc2.awl";
