//! STEP 7 in memory for the import of a build (`ops::import_build`): one program's blocks and
//! sources, the projects blocks are copied from, the Standard Library, and every call that
//! changes the project in `calls`, in order. A compiled source writes each block it declares,
//! unless that block's part says `NOT_COMPILED` (an STL source then writes none at all) or
//! `NEEDS X` of a block X the program lacks.

use crate::blocks::encode_cp1252;
use crate::desktop::selection::ProgramRef;
use crate::sources::{BlockDecl, defined_blocks};
use crate::step7::{BlockFrom, BlockInfo, GenBlock, Generated, ProgramBlocks, Step7, WantedKind};
use crate::symbols::ImportFlag;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

pub(crate) fn program() -> ProgramRef {
    ProgramRef {
        name: "S7 Program".into(),
        parent: "CPU314".into(),
    }
}

pub(crate) struct Studio {
    /// The program's blocks: name, compiled from SCL.
    pub blocks: BTreeMap<String, bool>,
    /// The Sources folder: each source's file.
    pub sources: BTreeMap<String, PathBuf>,
    pub has_sources: bool,
    /// Programs beside the import's (another station's).
    pub more_programs: Vec<ProgramBlocks>,
    /// The projects blocks are copied from (the original, the upload): their programs.
    pub projects: BTreeMap<PathBuf, Vec<ProgramBlocks>>,
    pub library: BTreeSet<String>,
    /// Blocks GenerateSource fails for (`E_FAIL`).
    pub fail_gen: BTreeSet<String>,
    /// `code_facts` fails after `compile restamp` has run.
    pub fail_facts_after_restamp: bool,
    /// `copy_blocks` fails for these blocks.
    pub fail_copy_back: BTreeSet<String>,
    /// `copy_blocks` fails this many times for a block, then succeeds.
    pub fail_copy_times: BTreeMap<String, usize>,
    /// What GenerateSource writes for a block (else an empty FC or FB of its number).
    pub gen_text: BTreeMap<String, String>,
    /// Compiles that answer `E_FAIL` before the next one goes.
    pub e_fail: usize,
    /// Compiles that answer ok and write nothing.
    pub lie: usize,
    /// Names STEP 7 refuses for a source (too long).
    pub refused_names: BTreeSet<String>,
    /// Generic Add failures left for a source name (then the next Add goes).
    pub add_failures: BTreeMap<String, usize>,
    /// Source files added: logical name and path basename stem.
    pub added_stems: Vec<(String, String)>,
    /// Names STEP 7 refuses as a source already deleted (a deleted S7CONTAI record).
    pub taken_names: BTreeSet<String>,
    /// Source file object names STEP 7 refuses because one already exists
    /// (for example `FB34` while a source is still held as `fb34`), whatever
    /// logical source name is asked for.
    pub source_files_taken: BTreeSet<String>,
    /// The compiler's pane written into the helper's folder when a compile writes nothing.
    pub pane: Option<String>,
    /// Blocks whose interface a compiled source declared (a `VAR_INPUT` section) and a
    /// bare copy from a project lacks.
    pub signatures: BTreeSet<String>,
    /// Each block's interface bytes in the program (empty when not set).
    pub interfaces: BTreeMap<String, Vec<u8>>,
    /// Each block's interface bytes in a project it is copied from.
    pub original_interfaces: BTreeMap<String, Vec<u8>>,
    /// Interface bytes a compiled source writes for a block.
    pub compiled_interfaces: BTreeMap<String, Vec<u8>>,
    /// Blocks whose normal compile writes an 8-byte empty interface record (a failed
    /// online interface, though the block is there).
    pub empty_interface_blocks: BTreeSet<String>,
    /// Write a compiler pane naming the line of each block part that did not compile
    /// (`NOT_COMPILED`, or `NEEDS` a block the program lacks).
    pub compile_error_lines: bool,
    /// With `compile_error_lines`, report only the first failing part's line.
    pub compile_error_first: bool,
    /// STEP 7 does not list the project yet (a fresh copy): `list_project` puts it there.
    pub unlisted: bool,
    /// No program at all (an error in `programs`): the import says so.
    pub hide_programs: bool,
    /// Blocks a source compiled again over itself (`restamp…`) writes with other MC7.
    pub drift: BTreeSet<String>,
    /// Blocks a stamp-recompile source (`stamps…`) writes with no code.
    pub stamp_empty: BTreeSet<String>,
    /// Blocks a stamp-recompile source (`stamps…`) writes with other MC7.
    pub stamp_drift: BTreeSet<String>,
    /// Blocks a stamp-recompile source writes no block for (the main pass writes them).
    pub stamp_no_write: BTreeSet<String>,
    /// Blocks whose removal fails and leaves them in the program.
    pub remove_fails: BTreeSet<String>,
    /// Blocks damaged (empty code) by any stamp-recompile source (`stamps…`), even if not in it.
    pub stamp_collateral: BTreeSet<String>,
    /// Blocks damaged (empty code) by a generated restamp source (`restamp…`).
    pub restamp_collateral: BTreeSet<String>,
    /// The compiler pane a stamp-recompile source reports even when the wrapper says ok.
    pub stamp_pane: Option<String>,
    /// Blocks a stamp-recompile source (`stamps…`) removes from the program.
    pub stamp_lost: BTreeSet<String>,
    /// Blocks whose original project facts differ from the current block.
    pub original_drift: BTreeSet<String>,
    /// Blocks a copy from a project turns into other MC7 than the original.
    pub copy_wrong: BTreeSet<String>,
    /// `code_facts` fails on every call.
    pub fail_facts: bool,
    /// `code_facts_from` fails on every call.
    pub fail_original_facts: bool,
    /// Blocks left out of `code_facts`.
    pub omit_facts: BTreeSet<String>,
    /// Blocks written with other MC7 than the original's, until copied back.
    changed: BTreeSet<String>,
    /// Blocks whose compiled source differs from the block a put-back restores.
    pub differs_from_source: BTreeSet<String>,
    /// Blocks a compiled source writes with no code (its code subblock empty).
    pub empty_body_blocks: BTreeSet<String>,
    /// Blocks whose code is empty now, until removed or copied back from a project.
    empty_code: BTreeSet<String>,
    /// What STEP 7 lists for a block instead of the language the compiled source names.
    pub delivers: BTreeMap<String, BlockInfo>,
    /// Each block's code stamp: 0 the original's, then one more for each write.
    stamps: BTreeMap<String, u32>,
    /// Blocks whose interface a compile over them changes (a new interface stamp).
    pub moves: BTreeSet<String>,
    iface: BTreeMap<String, u32>,
    written: u32,
    /// Dependency edges `(used, kind)` per `user` block for `stamp_conflicts` simulation.
    pub deps: BTreeMap<String, Vec<(String, sclbench_stamps::Kind)>>,
    /// Instance DBs whose interface stamp is equal to their FB's (modeled apart from conflicts).
    pub matching_instance_dbs: BTreeSet<String>,
    /// Matching instance DBs no longer equal after a stamp-recompile compile writes a block
    /// (the FB changed in the same pass).
    pub unmatch_matching_after_stamp_compile: BTreeSet<String>,
    /// The original project's conflicts, as `stamp_conflicts_from` returns them.
    pub original_conflicts: Vec<sclbench_stamps::Conflict>,
    /// `stamp_conflicts_from` fails.
    pub fail_original_conflicts: bool,
    /// The compile call on which the helper session's pipe closes (1-based).
    pub end_at_compile: Option<usize>,
    /// Compile calls so far.
    pub compile_calls: usize,
    /// The helper session's fatal error while the import runs.
    pub session_error: Option<String>,
    /// `begin_import` was called.
    pub began_import: bool,
    pub calls: Vec<String>,
}

/// Whether the part of `text` for `block` declares interface members.
fn source_declares_in_block(text: &str, block: &str) -> bool {
    let mut current: Option<String> = None;
    let mut part = String::new();
    for line in text.lines() {
        let declared = defined_blocks(line).into_iter().find_map(|d| match d {
            BlockDecl::Block(b) => Some(b),
            BlockDecl::Symbol { .. } => None,
        });
        match declared {
            Some(b) => {
                if current.as_deref() == Some(block) && crate::blocks::source_declares(&part) {
                    return true;
                }
                current = Some(b);
                part.clear();
                part.push_str(line);
                part.push('\n');
            }
            None if current.is_some() => {
                part.push_str(line);
                part.push('\n');
            }
            None => {}
        }
    }
    current.as_deref() == Some(block) && crate::blocks::source_declares(&part)
}

impl Studio {
    pub(crate) fn new(blocks: &[&str]) -> Studio {
        Studio {
            blocks: blocks.iter().map(|b| (b.to_string(), false)).collect(),
            sources: BTreeMap::new(),
            signatures: BTreeSet::new(),
            interfaces: BTreeMap::new(),
            original_interfaces: BTreeMap::new(),
            compiled_interfaces: BTreeMap::new(),
            empty_interface_blocks: BTreeSet::new(),
            has_sources: true,
            more_programs: Vec::new(),
            projects: BTreeMap::new(),
            library: BTreeSet::new(),
            fail_gen: BTreeSet::new(),
            fail_facts_after_restamp: false,
            fail_copy_back: BTreeSet::new(),
            fail_copy_times: BTreeMap::new(),
            gen_text: BTreeMap::new(),
            e_fail: 0,
            lie: 0,
            refused_names: BTreeSet::new(),
            add_failures: BTreeMap::new(),
            added_stems: Vec::new(),
            taken_names: BTreeSet::new(),
            source_files_taken: BTreeSet::new(),
            pane: None,
            compile_error_lines: false,
            compile_error_first: false,
            unlisted: false,
            hide_programs: false,
            drift: BTreeSet::new(),
            stamp_empty: BTreeSet::new(),
            stamp_drift: BTreeSet::new(),
            stamp_no_write: BTreeSet::new(),
            remove_fails: BTreeSet::new(),
            stamp_collateral: BTreeSet::new(),
            restamp_collateral: BTreeSet::new(),
            stamp_pane: None,
            stamp_lost: BTreeSet::new(),
            original_drift: BTreeSet::new(),
            copy_wrong: BTreeSet::new(),
            fail_facts: false,
            fail_original_facts: false,
            omit_facts: BTreeSet::new(),
            changed: BTreeSet::new(),
            differs_from_source: BTreeSet::new(),
            empty_body_blocks: BTreeSet::new(),
            empty_code: BTreeSet::new(),
            delivers: BTreeMap::new(),
            stamps: BTreeMap::new(),
            moves: BTreeSet::new(),
            iface: BTreeMap::new(),
            written: 0,
            deps: BTreeMap::new(),
            matching_instance_dbs: BTreeSet::new(),
            unmatch_matching_after_stamp_compile: BTreeSet::new(),
            original_conflicts: Vec::new(),
            fail_original_conflicts: false,
            end_at_compile: None,
            compile_calls: 0,
            session_error: None,
            began_import: false,
            calls: Vec::new(),
        }
    }

    /// A project to copy from, with one program of `name` holding `blocks`.
    pub(crate) fn project(&mut self, path: &Path, name: &str, blocks: &[&str]) {
        let program = ProgramRef {
            name: name.into(),
            parent: "CPU".into(),
        };
        let p = ProgramBlocks {
            program,
            station: String::new(),
            cpu: "CPU".into(),
            folder: Some("1".into()),
            blocks: Some(info(blocks.iter().map(|b| (b.to_string(), false)))),
            has_sources: true,
        };
        self.projects.entry(path.to_path_buf()).or_default().push(p);
    }

    fn call(&mut self, what: String) {
        self.calls.push(what);
    }

    /// The helper session is alive: `None` once its pipe has closed.
    pub(crate) fn live(&self) -> Result<(), String> {
        match &self.session_error {
            Some(why) => Err(why.clone()),
            None => Ok(()),
        }
    }

    /// The blocks a source's text writes.
    fn compile_text(&self, text: &str, stl: bool) -> Vec<String> {
        // a protected or library header compiles to no block (oracle awlp1)
        let header = text
            .lines()
            .take_while(|l| l.trim() != "BEGIN" && !l.trim_start().starts_with("VAR"));
        if header
            .clone()
            .any(|l| matches!(l.trim(), "KNOW_HOW_PROTECT" | "STANDARD"))
        {
            return Vec::new();
        }
        let mut parts: Vec<(String, String)> = Vec::new();
        for line in text.lines() {
            let declared = defined_blocks(line).into_iter().find_map(|d| match d {
                BlockDecl::Block(b) => Some(b),
                BlockDecl::Symbol { .. } => None,
            });
            match (declared, parts.last_mut()) {
                (Some(b), _) => parts.push((b, String::new())),
                (None, Some((_, body))) => {
                    body.push_str(line);
                    body.push('\n');
                }
                (None, None) => {}
            }
        }
        let ok = |body: &str| {
            !body.contains("NOT_COMPILED")
                && (body.lines())
                    .filter_map(|l| l.split("NEEDS ").nth(1))
                    .all(|b| self.blocks.contains_key(b.trim()))
                && (body.lines())
                    .filter_map(|l| l.trim_start().strip_prefix("INTERFACE "))
                    .all(|b| self.signatures.contains(b.trim()))
        };
        if stl && parts.iter().any(|(_, body)| !ok(body)) {
            return Vec::new();
        }
        (parts.into_iter())
            .filter(|(_, body)| ok(body))
            .map(|(b, _)| b)
            .collect()
    }

    /// The source lines of the parts that do not compile.
    fn failing_lines(&self, text: &str, stl: bool) -> Vec<usize> {
        let mut parts: Vec<(usize, String)> = Vec::new();
        for (n, line) in text.lines().enumerate() {
            let declared = defined_blocks(line).into_iter().find_map(|d| match d {
                BlockDecl::Block(_) => Some(n + 1),
                BlockDecl::Symbol { .. } => None,
            });
            match (declared, parts.last_mut()) {
                (Some(n), _) => parts.push((n, String::new())),
                (None, Some((_, body))) => {
                    body.push_str(line);
                    body.push('\n');
                }
                (None, None) => {}
            }
        }
        let ok = |body: &str| {
            !body.contains("NOT_COMPILED")
                && (body.lines())
                    .filter_map(|l| l.split("NEEDS ").nth(1))
                    .all(|b| self.blocks.contains_key(b.trim()))
                && (body.lines())
                    .filter_map(|l| l.trim_start().strip_prefix("INTERFACE "))
                    .all(|b| self.signatures.contains(b.trim()))
        };
        let failed: Vec<(usize, &str)> = (parts.iter())
            .filter(|(_, body)| !ok(body))
            .map(|(n, body)| (*n, body.as_str()))
            .collect();
        if !stl && failed.len() == parts.iter().filter(|(_, b)| !ok(b)).count() && failed.is_empty()
        {
            return Vec::new();
        }
        let mut lines = Vec::new();
        for (start, body) in failed {
            let offset = body
                .lines()
                .position(|l| {
                    l.contains("NOT_COMPILED")
                        || l.split("NEEDS ")
                            .nth(1)
                            .is_some_and(|b| !self.blocks.contains_key(b.trim()))
                        || l.trim_start()
                            .strip_prefix("INTERFACE ")
                            .is_some_and(|b| !self.signatures.contains(b.trim()))
                })
                .unwrap_or(0);
            lines.push(start + offset + 1);
            if self.compile_error_first {
                break;
            }
        }
        lines
    }
}

fn info(blocks: impl Iterator<Item = (String, bool)>) -> Vec<BlockInfo> {
    blocks
        .map(|(name, is_scl)| BlockInfo {
            name,
            is_scl,
            language: None,
            family: String::new(),
            author: String::new(),
            version: String::new(),
        })
        .collect()
}

impl Step7 for Studio {
    fn begin_import(&mut self) {
        self.began_import = true;
    }

    fn session_error(&self) -> Option<&str> {
        self.session_error.as_deref()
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

    fn generate(
        &mut self,
        only: Option<&[crate::step7::Wanted]>,
        out: &Path,
    ) -> Result<Generated, String> {
        self.live()?;
        let wanted: Vec<String> = (only.unwrap_or_default().iter())
            .filter(|w| w.kind == WantedKind::Block)
            .map(|w| w.name.clone())
            .collect();
        self.call(format!("generate {}", wanted.join(" ")));
        std::fs::create_dir_all(out).unwrap();
        let mut g = Generated {
            programs: vec![program()],
            ..Generated::default()
        };
        for b in wanted.iter().filter(|b| self.blocks.contains_key(*b)) {
            let result = match self.fail_gen.contains(b) || self.blocks[b] {
                true => Err("E_FAIL".to_string()),
                false => {
                    let n = b.trim_start_matches(|c: char| c.is_ascii_alphabetic());
                    let text = self.gen_text.get(b).cloned().unwrap_or_else(|| match &b[..2] {
                        "FB" => format!("FUNCTION_BLOCK FB {n}\r\nBEGIN\r\nNETWORK\r\nTITLE =\r\n\r\nEND_FUNCTION_BLOCK\r\n"),
                        _ => format!("FUNCTION FC {n} : VOID\r\nBEGIN\r\nNETWORK\r\nTITLE =\r\n\r\nEND_FUNCTION\r\n"),
                    });
                    let f = out.join(format!("{b}.awl"));
                    std::fs::write(&f, encode_cp1252(&text).unwrap()).unwrap();
                    Ok(f)
                }
            };
            g.blocks.push(GenBlock {
                program: 0,
                block: b.clone(),
                symbol: None,
                result,
            });
        }
        Ok(g)
    }

    fn write(&mut self, _: &ProgramRef, _: &str, _: &Path, _: &Path) -> Result<String, String> {
        unreachable!("the import compiles sources of its own")
    }

    fn write_source(
        &mut self,
        _: &ProgramRef,
        _: &str,
        _: &Path,
        _: &Path,
    ) -> Result<String, String> {
        unreachable!("the import adds and compiles sources apart")
    }

    fn write_symbols(
        &mut self,
        p: &ProgramRef,
        file: &Path,
        flag: ImportFlag,
        _: &Path,
    ) -> Result<String, String> {
        self.live()?;
        assert_eq!(p, &program());
        assert!(file.is_file());
        self.call(format!("symbols {}", flag.code()));
        Ok("3".into())
    }

    fn code_facts(
        &mut self,
        _: &ProgramRef,
        names: &[String],
    ) -> Result<BTreeMap<String, crate::s7p_read::CodeFacts>, String> {
        self.live()?;
        if self.fail_facts_after_restamp && self.calls.iter().any(|c| c == "compile restamp") {
            self.fail_facts_after_restamp = false;
            return Err("facts failed".into());
        }
        if self.fail_facts {
            return Err("facts failed".into());
        }
        let facts = |b: &String| crate::s7p_read::CodeFacts {
            code: match () {
                _ if self.empty_code.contains(b) => Vec::new(),
                _ if self.changed.contains(b) => b"other".to_vec(),
                _ => b"mc7".to_vec(),
            },
            local_data: 0,
            interface: self.interfaces.get(b).cloned().unwrap_or_default(),
            code_stamp: self
                .stamps
                .get(b)
                .copied()
                .unwrap_or(0)
                .to_le_bytes()
                .to_vec(),
            interface_stamp: (self.iface.get(b).copied().unwrap_or(0))
                .to_le_bytes()
                .to_vec(),
        };
        Ok((names.iter())
            .filter(|b| self.blocks.contains_key(*b) && !self.omit_facts.contains(*b))
            .map(|b| (b.clone(), facts(b)))
            .collect())
    }

    fn code_facts_from(
        &mut self,
        project: &Path,
        program: &str,
        names: &[String],
    ) -> Result<BTreeMap<String, crate::s7p_read::CodeFacts>, String> {
        self.live()?;
        if self.fail_facts || self.fail_original_facts {
            return Err("facts failed".into());
        }
        let programs = self
            .projects
            .get(project)
            .ok_or_else(|| format!("{}: no project", project.display()))?;
        let p = programs
            .iter()
            .find(|p| p.program.name == program)
            .ok_or_else(|| format!("no program named {program}"))?;
        let held: BTreeSet<String> = (p.blocks.iter().flatten())
            .map(|b| b.name.clone())
            .collect();
        Ok((names.iter())
            .filter(|b| held.contains(*b) && !self.omit_facts.contains(*b))
            .map(|b| {
                let code = match self.original_drift.contains(b) {
                    true => b"orig".to_vec(),
                    false => b"mc7".to_vec(),
                };
                (
                    b.clone(),
                    crate::s7p_read::CodeFacts {
                        code,
                        local_data: 0,
                        interface: self.original_interfaces.get(b).cloned().unwrap_or_default(),
                        code_stamp: 0u32.to_le_bytes().to_vec(),
                        interface_stamp: 0u32.to_le_bytes().to_vec(),
                    },
                )
            })
            .collect())
    }

    fn stamp_conflicts(
        &mut self,
        _: &ProgramRef,
    ) -> Result<(sclbench_stamps::Stamps, BTreeMap<String, BTreeSet<String>>), String> {
        self.live()?;
        let mut out = sclbench_stamps::Stamps {
            matching_instance_dbs: self.matching_instance_dbs.clone(),
            ..sclbench_stamps::Stamps::default()
        };
        let mut edges: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        let to_ts = |n: u32| sclbench_s7p::Timestamp {
            year: 2026,
            month: 1,
            day: 1,
            hour: 0,
            minute: (n / 60) as u8,
            second: (n % 60) as u8,
            millis: 0,
        };
        for (user, used_list) in &self.deps {
            if !self.blocks.contains_key(user) {
                continue;
            }
            for (used, kind) in used_list {
                edges.entry(user.clone()).or_default().insert(used.clone());
                if !self.blocks.contains_key(used) {
                    out.missing.insert(used.clone());
                    continue;
                }
                let user_n = match kind.user_stamp() {
                    sclbench_stamps::Stamp::Code => self.stamps.get(user).copied().unwrap_or(0),
                    sclbench_stamps::Stamp::Interface => self.iface.get(user).copied().unwrap_or(0),
                };
                let used_n = self.iface.get(used).copied().unwrap_or(0);
                out.checked += 1;
                if used_n > user_n {
                    out.conflicts.push(sclbench_stamps::Conflict {
                        user: user.clone(),
                        used: used.clone(),
                        kind: *kind,
                        user_stamp: kind.user_stamp(),
                        user_time: to_ts(user_n),
                        used_time: to_ts(used_n),
                    });
                }
            }
        }
        Ok((out, edges))
    }

    fn stamp_conflicts_from(
        &mut self,
        project: &Path,
        program: &str,
    ) -> Result<sclbench_stamps::Stamps, String> {
        self.live()?;
        if self.fail_original_conflicts {
            return Err("original conflicts failed".into());
        }
        let programs = self
            .projects
            .get(project)
            .ok_or_else(|| format!("{}: no project", project.display()))?;
        if !programs.iter().any(|p| p.program.name == program) {
            return Err(format!("no program named {program}"));
        }
        Ok(sclbench_stamps::Stamps {
            conflicts: self.original_conflicts.clone(),
            ..sclbench_stamps::Stamps::default()
        })
    }

    fn list_project(&mut self, _: &Path) -> Result<String, String> {
        self.live()?;
        self.unlisted = false;
        self.call("list".into());
        Ok("registered C:\\copy in STEP 7's project list (it was missing)".into())
    }

    fn programs(&mut self, project: Option<&Path>, _: &Path) -> Result<Vec<ProgramBlocks>, String> {
        self.live()?;
        if let Some(p) = project {
            return (self.projects.get(p).cloned())
                .ok_or_else(|| format!("{}: no project", p.display()));
        }
        if self.unlisted {
            return Err(format!("{} C:\\copy for dev", crate::step7::NOT_LISTED));
        }
        if self.hide_programs {
            return Ok(Vec::new());
        }
        let blocks = (self.blocks.iter()).map(|(name, is_scl)| match self.delivers.get(name) {
            Some(info) => BlockInfo {
                name: name.clone(),
                ..info.clone()
            },
            None => BlockInfo {
                name: name.clone(),
                is_scl: *is_scl,
                language: None,
                family: String::new(),
                author: String::new(),
                version: String::new(),
            },
        });
        let mine = ProgramBlocks {
            program: program(),
            station: String::new(),
            cpu: String::new(),
            folder: Some("1".into()),
            blocks: Some(blocks.collect()),
            has_sources: self.has_sources,
        };
        Ok([mine]
            .into_iter()
            .chain(self.more_programs.clone())
            .collect())
    }

    fn copy_blocks(
        &mut self,
        p: &ProgramRef,
        from: BlockFrom,
        blocks: &[String],
        _: &Path,
    ) -> Result<Vec<Result<String, String>>, String> {
        self.live()?;
        assert_eq!(p, &program());
        let (whence, held): (String, BTreeSet<String>) = match from {
            BlockFrom::Library => ("the Standard Library".into(), self.library.clone()),
            BlockFrom::Project {
                project,
                program,
                station,
                cpu,
            } => {
                let programs = self.projects.get(project).cloned().unwrap_or_default();
                let held = (programs.iter())
                    .filter(|p| {
                        p.program.name == program
                            && (cpu.is_empty() || p.cpu == cpu)
                            && (station.is_empty() || p.station == station)
                    })
                    .flat_map(|p| p.blocks.clone().unwrap_or_default())
                    .map(|b| b.name)
                    .collect();
                let name = project.file_name().unwrap().to_string_lossy();
                (format!("{name}/{program}"), held)
            }
        };
        self.call(format!("copy from {whence}: {}", blocks.join(" ")));
        let mut failed_now: BTreeSet<String> = BTreeSet::new();
        for b in blocks {
            if let Some(left) = self.fail_copy_times.get_mut(b)
                && *left > 0
            {
                *left -= 1;
                failed_now.insert(b.clone());
            }
        }
        let one = |b: &String| {
            if self.fail_copy_back.contains(b) || failed_now.contains(b) {
                return Err(format!("{b}: copy failed"));
            }
            match held.contains(b) {
                true => Ok(String::new()),
                false => Err(format!("{b} is not in {whence}")),
            }
        };
        let answers: Vec<Result<String, String>> = blocks.iter().map(one).collect();
        for (b, a) in blocks.iter().zip(&answers) {
            if a.is_ok() {
                self.blocks.insert(b.clone(), false);
                self.changed.remove(b);
                self.empty_code.remove(b);
                self.stamps.remove(b);
                self.iface.remove(b);
                self.signatures.remove(b);
                match self.original_interfaces.get(b).cloned() {
                    Some(interface) => {
                        self.interfaces.insert(b.clone(), interface);
                    }
                    None => {
                        self.interfaces.remove(b);
                    }
                }
                if self.copy_wrong.contains(b) {
                    self.changed.insert(b.clone());
                }
            }
        }
        Ok(answers)
    }

    fn remove_blocks(&mut self, p: &ProgramRef, blocks: &[String], _: &Path) -> Result<(), String> {
        self.live()?;
        assert_eq!(p, &program());
        self.call(format!("remove {}", blocks.join(" ")));
        let mut refused = false;
        for b in blocks {
            if self.remove_fails.contains(b) {
                refused = true;
                continue;
            }
            self.blocks.remove(b);
            self.empty_code.remove(b);
        }
        if refused {
            return Err("the block could not be removed".into());
        }
        Ok(())
    }

    fn add_source(
        &mut self,
        p: &ProgramRef,
        name: &str,
        file: &Path,
        _: &Path,
    ) -> Result<(), String> {
        self.live()?;
        assert_eq!(p, &program());
        if self.refused_names.contains(name) {
            self.call(format!("add {name} refused"));
            return Err(format!("{name}: the name is too long"));
        }
        if let Some(left) = self.add_failures.get_mut(name)
            && *left > 0
        {
            *left -= 1;
            self.call(format!("add {name} failed"));
            return Err(format!("{name}: source not added: Add failed: 0x80004005"));
        }
        if self
            .taken_names
            .iter()
            .any(|t| t.eq_ignore_ascii_case(name))
        {
            self.call(format!("add {name} taken"));
            return Err(format!(
                "{name}: source not added: Add failed: 0x80004005 The object has already been deleted."
            ));
        }
        let stem = file
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or_default();
        if self
            .source_files_taken
            .iter()
            .any(|t| t.eq_ignore_ascii_case(stem))
        {
            self.call(format!("add {name} file taken {stem}"));
            return Err(format!(
                "{name}: source not added: Add failed: 0x80004005 Source file object with this name already exists."
            ));
        }
        assert!(file.is_file(), "{}", file.display());
        self.call(format!("add {name}"));
        self.added_stems.push((name.into(), stem.to_string()));
        self.sources.insert(name.into(), file.to_path_buf());
        Ok(())
    }

    fn remove_source(&mut self, p: &ProgramRef, name: &str, _: &Path) -> Result<String, String> {
        self.live()?;
        assert_eq!(p, &program());
        self.call(format!("remove source {name}"));
        self.sources.remove(name);
        Ok(format!("{name} removed"))
    }

    fn compile_source(
        &mut self,
        p: &ProgramRef,
        name: &str,
        fresh: bool,
        out: &Path,
    ) -> Result<(), String> {
        self.live()?;
        assert_eq!(p, &program());
        self.compile_calls += 1;
        if self.end_at_compile == Some(self.compile_calls) {
            let why = "s7com32.exe ended during compile_sources: the pipe closed".to_string();
            self.session_error = Some(why.clone());
            self.call(format!("compile {name} session ended"));
            return Err(why);
        }
        let mark = if fresh { " fresh" } else { "" };
        self.call(format!("compile {name}{mark}"));
        if self.e_fail > 0 {
            self.e_fail -= 1;
            return Err("E_FAIL".into());
        }
        if self.lie > 0 {
            self.lie -= 1;
            return Ok(());
        }
        let file = self.sources.get(name).cloned().expect("an added source");
        let stl = file.extension().is_some_and(|e| e == "awl");
        let text = crate::blocks::decode(&std::fs::read(&file).unwrap());
        let stamping = name.starts_with("stamps");
        let mut written = self.compile_text(&text, stl);
        if stamping {
            written.retain(|b| !self.stamp_no_write.contains(b));
        }
        let declared = self.compile_text(
            &text
                .replace("NOT_COMPILED", "")
                .replace("NEEDS", "-")
                .replace("INTERFACE ", "- "),
            false,
        );
        for b in &written {
            let fresh = self.blocks.insert(b.clone(), !stl).is_none();
            self.written += 1;
            if fresh || self.moves.contains(b) {
                self.iface.insert(b.clone(), self.written);
            }
            self.stamps.insert(b.clone(), self.written);
            if stamping {
                if let Some(interface) = self.compiled_interfaces.get(b).cloned() {
                    self.interfaces.insert(b.clone(), interface);
                }
            } else if self.empty_interface_blocks.contains(b) {
                self.interfaces
                    .insert(b.clone(), vec![1, 0, 0, 0, 0, 0, 0, 0]);
            } else if self.interfaces.get(b).is_none_or(Vec::is_empty)
                && source_declares_in_block(&text, b)
            {
                self.interfaces
                    .insert(b.clone(), vec![1, 0, 0, 2, 0, 0, 0, 1, 1]);
            }
            match self.empty_body_blocks.contains(b) || (stamping && self.stamp_empty.contains(b)) {
                true => {
                    self.empty_code.insert(b.clone());
                }
                false => {
                    self.empty_code.remove(b);
                }
            }
            if text.contains("VAR_INPUT") {
                self.signatures.insert(b.clone());
            }
            if (name.starts_with("restamp") && self.drift.contains(b))
                || (stamping && self.stamp_drift.contains(b))
            {
                self.changed.insert(b.clone());
            }
        }
        if stamping {
            if !written.is_empty() {
                let unmatch: Vec<String> = self
                    .unmatch_matching_after_stamp_compile
                    .iter()
                    .cloned()
                    .collect();
                for b in unmatch {
                    self.matching_instance_dbs.remove(&b);
                }
            }
            let collateral: Vec<String> = self.stamp_collateral.iter().cloned().collect();
            for b in collateral {
                self.empty_code.insert(b);
            }
            let lost: Vec<String> = self.stamp_lost.iter().cloned().collect();
            for b in lost {
                self.blocks.remove(&b);
            }
        }
        if name.starts_with("restamp") {
            let collateral: Vec<String> = self.restamp_collateral.iter().cloned().collect();
            for b in collateral {
                self.empty_code.insert(b);
            }
        }
        if stamping && let Some(pane) = &self.stamp_pane {
            std::fs::create_dir_all(out).unwrap();
            std::fs::write(
                out.join(crate::step7::COMPILE_OUTPUT_FILE),
                pane.replace("SOURCE", name),
            )
            .unwrap();
        }
        if written.len() < declared.len()
            || written
                .iter()
                .any(|b| self.empty_interface_blocks.contains(b))
        {
            let pane = if self.compile_error_lines {
                let lines = self.failing_lines(&text, stl);
                let mut pane = format!("Compile: plant\\S7 Program\\Sources Files\\{name}\r\n");
                for n in &lines {
                    pane.push_str(&format!("E Ln {n:06} Col 001: Unknown keyword.\r\n"));
                }
                pane.push_str(&format!(
                    "Compiler result: {} Error(s), 0 Warning(s)\r\n",
                    lines.len()
                ));
                Some(pane)
            } else {
                self.pane.as_ref().map(|p| p.replace("SOURCE", name))
            };
            if let Some(pane) = pane {
                std::fs::create_dir_all(out).unwrap();
                std::fs::write(out.join(crate::step7::COMPILE_OUTPUT_FILE), pane).unwrap();
            }
        }
        Ok(())
    }
}
