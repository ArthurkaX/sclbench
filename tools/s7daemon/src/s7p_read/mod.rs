//! Fast, read-only snapshot of an offline STEP 7 project folder using `sclbench_s7p`.
//!
//! Reads the project's dBase tables and source files directly from disk with read+write sharing
//! (SIMATIC Manager holds those files open while running), producing per-block and per-source
//! stamps, symbolic names, SCL flags, and source->block mappings in milliseconds without invoking
//! STEP 7 COM (`GenerateSource` / `Export`).
//!
//! What `s7p` exposes vs what we read via `s7p`'s `Dbf` / `Files` or fall back to COM for:
//! - Exposed directly by `s7p::Project`: `programs()` (`id`, `name`, `blocks`, `sources`,
//!   `placement`), `blocks()` (`kind`, `number`, `language`, `family`, `name`, `author`, `version`,
//!   `subblocks` including `code`/`interface`/`extra`/`lengths`/`timestamp1`/`timestamp2`),
//!   `sources()` (`name`, `path`, `extension()`), and `source_text()`.
//! - Not exposed on `s7p::Block`/`s7p::Source` directly: block `SymbolicName` (stored in
//!   `YDBs/*/SYMLIST.DBF`) and `S7CONTAI.DBF` `TYPE`/`CRDATE1`/`CRDATE2`. We read `SYMLIST.DBF`
//!   and `S7CONTAI.DBF` through `s7p::Dbf::parse` + `project.read`; if reading the project tables
//!   fails for any reason, the caller falls back to a single batch COM metadata call (`META`).

pub mod upload;

use crate::blocks::{self, parse_any_block, parse_block};
use crate::desktop::selection::ProgramRef;
use crate::sources::{SourceKind, resolve_defined_blocks};
use crate::symbols::{Row, Table};
use crate::util::Sha256;
use sclbench_s7p::{Block, BlockType, Dbf, Files, Language, Project, S7Program, Timestamp, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::OpenOptions;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlockSnap {
    /// Checked during a file export without changing the stamp stored by earlier syncs.
    pub source_flags: Vec<(u32, Option<sclbench_s7p::InstanceAccess>)>,
    pub name: String,
    pub symbol: Option<String>,
    /// True for OB/FB/FC compiled from SCL (`Language::Scl`), where `GenerateSource` always returns `E_FAIL`.
    pub is_scl: bool,
    pub stamp: String,
    /// Timestamp + size fingerprint used to verify whether `Compile()` actually rewrote the block.
    pub compile_sig: String,
    /// Latest code/interface timestamp (`TIMESTAMP1`/`TIMESTAMP2`) in ms since 1984-01-01 local time.
    pub timestamp_ms: Option<i64>,
    /// Content fingerprint of the block's own subblock (`MC5CODE`, `SSBPART`, local data):
    /// MC7 code and interface for a code block, values and layout for a DB, text for a UDT;
    /// `None` when only COM metadata was read or the block lacks its content subblock.
    pub content: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceSnap {
    pub name: String,
    pub kind: SourceKind,
    pub stamp: String,
    pub defined_blocks: Vec<String>,
    /// Normalized source text read directly from `s7p` (`None` when encrypted or unavailable).
    pub text: Option<String>,
    /// `CRDATE1`/`CRDATE2` from `S7CONTAI.DBF` in ms since 1984-01-01 local time.
    pub timestamp_ms: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProgramSnap {
    /// Exact offline Blocks folder. COM metadata cannot supply it.
    pub folder: Option<String>,
    pub program: ProgramRef,
    pub blocks: BTreeMap<String, BlockSnap>,
    pub sources: BTreeMap<String, SourceSnap>,
    pub symbol_to_block: BTreeMap<String, String>,
    /// The program's symbol table, or why it was not read (then COM exports it).
    pub symbols: Result<Table, String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProjectSnap {
    pub programs: Vec<ProgramSnap>,
    /// How it was read: `s7p` (project files) or `com-meta` (one COM metadata call); a report fact.
    pub via: &'static str,
}

/// Top-level subdirectories needed by `s7p` (`Project::programs`, `blocks`, `sources`) and `SYMLIST`.
const NEEDED_DIRS: [&str; 5] = ["ombstx", "hrs", "homsave7", "s7asrcom", "ydbs"];

pub(crate) fn read_shared(path: &Path) -> Result<Vec<u8>, std::io::Error> {
    let mut opts = OpenOptions::new();
    opts.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt as _;
        // FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE: SIMATIC Manager keeps project tables open
        opts.share_mode(0x7);
    }
    let mut f = opts.open(path)?;
    let mut buf = Vec::new();
    f.read_to_end(&mut buf)?;
    Ok(buf)
}

fn should_skip_file(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.ends_with(".lck")
        || lower.ends_with(".mdx")
        || lower.ends_with(".id")
        || lower.ends_with(".res")
}

/// Reads only the STEP 7 project tables/sources needed for a snapshot into memory with shared access.
pub fn load_shared_files(root: &Path) -> Result<Files, String> {
    let mut map = BTreeMap::<String, Vec<u8>>::new();
    let entries = std::fs::read_dir(root).map_err(|e| format!("{}: {e}", root.display()))?;
    let mut stack: Vec<(PathBuf, String)> = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let path = entry.path();
        if path.is_dir() && NEEDED_DIRS.iter().any(|d| d.eq_ignore_ascii_case(&name)) {
            stack.push((path, name));
        } else if path.is_file() && name.to_ascii_lowercase().ends_with(".s7p") {
            // marker entry for `Project::file_name()` without opening `.s7p` if locked
            map.insert(name, Vec::new());
        }
    }
    while let Some((dir, rel)) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in rd.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let path = entry.path();
            let child_rel = format!("{rel}/{name}");
            if path.is_dir() {
                // Skip OMBSTX/ONLINE: we only inspect offline blocks
                if rel.eq_ignore_ascii_case("ombstx") && name.eq_ignore_ascii_case("online") {
                    continue;
                }
                stack.push((path, child_rel));
            } else if path.is_file() && !should_skip_file(&name) {
                let bytes = read_shared(&path).map_err(|e| format!("{}: {e}", path.display()))?;
                map.insert(child_rel, bytes);
            }
        }
    }
    Ok(Files::Stored {
        label: root.to_path_buf(),
        files: Arc::new(map),
    })
}

/// One block of a program as the import of a build needs it: its name (`SFC20` too) and whether
/// it was compiled from SCL (STEP 7 generates no source for such a block: `E_FAIL`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlockInfo {
    pub name: String,
    pub is_scl: bool,
    /// The block's programming language when read from the project's files (`None` when
    /// only COM's block names are known).
    pub language: Option<Language>,
    pub family: String,
    pub author: String,
    pub version: String,
}

/// An S7 program with its blocks, in STEP 7's order of programs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProgramBlocks {
    pub program: ProgramRef,
    /// The station name from the project's files (`PLACEMENT`), empty when unknown.
    pub station: String,
    /// The CPU name from the project's files (`PLACEMENT`), empty when unknown.
    pub cpu: String,
    /// The program's Blocks folder id in the project, when it has one.
    pub folder: Option<String>,
    /// `None`: the program has no Blocks folder.
    pub blocks: Option<Vec<BlockInfo>>,
    /// The program has a Sources folder.
    pub has_sources: bool,
}

/// Finds the unique program named `want` among `programs` (ignoring programs without a Blocks
/// folder when another sharing the name has one). Returns `Err` when two or more programs with
/// that name hold a Blocks folder.
pub(crate) fn unique_program_blocks<'p>(
    programs: &'p [ProgramBlocks],
    want: &str,
    where_: &str,
    ignore_case: bool,
) -> Result<Option<&'p ProgramBlocks>, String> {
    use s7com::rules::{UniqueProgram, ambiguous_program_error, unique_program};
    match unique_program(
        programs
            .iter()
            .map(|p| (p.program.name.as_str(), p.blocks.is_some())),
        want,
        ignore_case,
    ) {
        UniqueProgram::One(i) => Ok(Some(&programs[i])),
        UniqueProgram::None => Ok(None),
        UniqueProgram::Many(count) => Err(ambiguous_program_error(where_, want, count)),
    }
}

/// Every S7 program of the project folder `dir` with every block of its Blocks folder (`SFC20`
/// and `SFB4` too, which a snapshot leaves out), for the import of a build.
pub fn program_blocks(dir: &Path) -> Result<Vec<ProgramBlocks>, String> {
    let files = load_shared_files(dir)?;
    let project = Project::from_files(files).map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for prog in &project.programs() {
        let (station, cpu) = match prog.placement.as_ref() {
            Some(p) => (decode_field(&p.station), decode_field(&p.cpu)),
            None => (String::new(), String::new()),
        };
        let program = ProgramRef {
            name: decode_field(&prog.name),
            parent: cpu.clone(),
        };
        let blocks = match prog.blocks.is_some() {
            false => None,
            true => {
                let raw = (project.blocks(prog.blocks.as_deref())).map_err(|e| e.to_string())?;
                let named = raw.iter().filter_map(|b| {
                    let name = any_block_name(b)?;
                    let is_scl = matches!(b.kind, BlockType::Ob | BlockType::Fb | BlockType::Fc)
                        && b.language == Language::Scl;
                    Some(BlockInfo {
                        name,
                        is_scl,
                        language: Some(b.language),
                        family: decode_field(&b.family),
                        author: decode_field(&b.author),
                        version: version_text(&b.version),
                    })
                });
                Some(named.collect())
            }
        };
        out.push(ProgramBlocks {
            program,
            station,
            cpu,
            folder: prog.blocks.clone(),
            blocks,
            has_sources: prog.sources.is_some(),
        });
    }
    Ok(out)
}

/// What tells a code block compiled again from its source from the block it was, and its two
/// time stamps: its code subblock's MC7, local data length and interface (a recompile that keeps
/// them is the same block to the CPU and to `sclbench verify`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodeFacts {
    pub code: Vec<u8>,
    pub local_data: u32,
    pub interface: Vec<u8>,
    pub code_stamp: Vec<u8>,
    pub interface_stamp: Vec<u8>,
}

impl CodeFacts {
    /// The block runs as before and its callers' stamps still hold: MC7, local data, interface
    /// and the interface's stamp as they were.
    pub fn same_block(&self, before: &CodeFacts) -> bool {
        self.code == before.code
            && self.local_data == before.local_data
            && self.interface == before.interface
            && self.interface_stamp == before.interface_stamp
    }
}

/// The block folder id `project stamps --folder` wants for `program` in the project `dir`:
/// the S7 program named like it (several under one name: the one on the program's CPU), else
/// the only program that has a Blocks folder. `None`: the project's files name nothing (then
/// `project stamps --json` runs without `--folder` and answers for the one folder a project
/// has, or fails if it has several).
pub fn program_folder(dir: &Path, program: Option<&ProgramRef>) -> Option<String> {
    program_folder_from_files(load_shared_files(dir).ok()?, program)
}

/// Matches `want` against `programs` (preferring an exact name match; when several share a
/// name, disambiguating by CPU/parent; when none match and only one program has blocks, picking
/// that one).
pub(crate) fn find_program<'a>(
    programs: &'a [S7Program],
    want: &ProgramRef,
) -> Option<&'a S7Program> {
    let foldered: Vec<&S7Program> = programs.iter().filter(|p| p.blocks.is_some()).collect();
    let named: Vec<&S7Program> = foldered
        .iter()
        .copied()
        .filter(|p| decode_field(&p.name).eq_ignore_ascii_case(&want.name))
        .collect();
    if let [p] = named.as_slice() {
        return Some(p);
    }
    if named.len() > 1 && !want.parent.is_empty() {
        // several programs under one name: station\cpu or CPU tells it apart
        let (want_station, want_cpu) = match want.parent.rsplit_once('\\') {
            Some((st, cpu)) => (Some(st), cpu),
            None => (None, want.parent.as_str()),
        };
        let on_cpu: Vec<&S7Program> = named
            .iter()
            .copied()
            .filter(|p| {
                p.placement.as_ref().is_some_and(|pl| {
                    let cpu = decode_field(&pl.cpu);
                    let cpu_ok = cpu.eq_ignore_ascii_case(&want.parent)
                        || cpu.eq_ignore_ascii_case(want_cpu);
                    let st_ok = match want_station {
                        Some(st) if !st.is_empty() => {
                            decode_field(&pl.station).eq_ignore_ascii_case(st)
                        }
                        _ => true,
                    };
                    cpu_ok && st_ok
                })
            })
            .collect();
        if let [p] = on_cpu.as_slice() {
            return Some(p);
        }
        return None;
    }
    match named.as_slice() {
        // the sync folder's name is of no program here: one program only is still it
        [] if foldered.len() == 1 => Some(foldered[0]),
        _ => None,
    }
}

/// The program whose block folder is `folder` in the project folder `dir`, when the
/// project's files tell it: the reverse of [`program_folder`].
pub fn program_of_folder(dir: &Path, folder: &str) -> Option<ProgramRef> {
    let files = load_shared_files(dir).ok()?;
    let project = Project::from_files(files).ok()?;
    let want = sclbench_s7p::normalize_folder_id(folder);
    project.programs().into_iter().find_map(|p| {
        let blocks = p.blocks.as_deref()?;
        sclbench_s7p::normalize_folder_id(blocks)
            .eq_ignore_ascii_case(&want)
            .then(|| ProgramRef {
                name: decode_field(&p.name),
                parent: p
                    .placement
                    .as_ref()
                    .map(|pl| decode_field(&pl.cpu))
                    .unwrap_or_default(),
            })
    })
}

/// [`program_folder`] from the project's files read already (a test's or another caller's).
pub fn program_folder_from_files(files: Files, program: Option<&ProgramRef>) -> Option<String> {
    let project = Project::from_files(files).ok()?;
    let programs = project.programs();
    let Some(want) = program else {
        let foldered: Vec<&S7Program> = programs.iter().filter(|p| p.blocks.is_some()).collect();
        return match foldered.as_slice() {
            [p] => p.blocks.clone(),
            _ => None,
        };
    };
    find_program(&programs, want).and_then(|p| p.blocks.clone())
}

/// The block folder `sclbench online compare` compares: that of the program the selection
/// names, else that of the program `online-list` compared over COM (the `LogPath` of its
/// answer). A project with several block folders thus needs no `--folder`, which the UI cannot
/// give. `None`: neither names a program the project's files hold.
pub fn compared_folder(dir: &Path, program: Option<&ProgramRef>, listed: &str) -> Option<String> {
    compared_folder_from_files(load_shared_files(dir).ok()?, program, listed)
}

/// [`compared_folder`] from the project's files read already.
pub fn compared_folder_from_files(
    files: Files,
    program: Option<&ProgramRef>,
    listed: &str,
) -> Option<String> {
    let project = Project::from_files(files).ok()?;
    let programs = project.programs();
    let selected = program
        .and_then(|p| find_program(&programs, p))
        .and_then(|p| p.blocks.clone());
    selected
        .or_else(|| {
            let listed = ProgramRef::from_log_path(listed)?;
            find_program(&programs, &listed).and_then(|p| p.blocks.clone())
        })
        .or_else(|| {
            // neither named it: one block folder is still that one (the old rule)
            let foldered: Vec<&S7Program> =
                programs.iter().filter(|p| p.blocks.is_some()).collect();
            match foldered.as_slice() {
                [p] => p.blocks.clone(),
                _ => None,
            }
        })
}

fn program_from_s7(prog: &S7Program) -> ProgramRef {
    ProgramRef {
        name: decode_field(&prog.name),
        parent: prog
            .placement
            .as_ref()
            .map(|p| decode_field(&p.cpu))
            .unwrap_or_default(),
    }
}

fn raw_program_blocks_and_ref(
    dir: &Path,
    program: &ProgramRef,
) -> Result<(ProgramRef, Vec<Block>), String> {
    let files = load_shared_files(dir)?;
    let project = Project::from_files(files).map_err(|e| e.to_string())?;
    let programs = project.programs();
    let prog = find_program(&programs, program)
        .ok_or_else(|| format!("{}: no program {}", dir.display(), program.name))?;
    let program = program_from_s7(prog);
    let blocks = project
        .blocks(prog.blocks.as_deref())
        .map_err(|e| e.to_string())?;
    Ok((program, blocks))
}

fn raw_program_blocks(dir: &Path, program: &ProgramRef) -> Result<Vec<Block>, String> {
    Ok(raw_program_blocks_and_ref(dir, program)?.1)
}

/// A block's content fingerprint: its own subblock's MC7 code (a DB's values image), interface
/// (SSBPART layout) and local data length. Time stamps, names and comments are left out, so a
/// recompile or copy that keeps the content keeps the fingerprint and an edit changes it.
fn content_fingerprint(b: &Block) -> Option<String> {
    let kind = sclbench_s7p::SubblockKind::code_of(b.kind).or_else(|| {
        sclbench_s7p::SubblockKind::text_of(b.kind).filter(|_| b.kind == BlockType::Udt)
    })?;
    let sub = b.subblocks.iter().find(|s| s.kind == kind)?;
    let mut h = Sha256::new();
    h.update_u32(b.kind.code());
    h.update_u32(b.number);
    h.update_u32(sub.kind.code());
    h.update_u32(sub.local_data_length);
    h.update_len_bytes(&sub.code);
    h.update_len_bytes(&sub.interface);
    Some(format!("s7p:{}", h.finish_hex()))
}

/// The content fingerprints of every block of `program` in the project folder `dir`, by
/// upper-cased block name, and the program as the project's files name it. A block whose
/// content subblock cannot be read is left out.
pub fn block_fingerprints(
    dir: &Path,
    program: &ProgramRef,
) -> Result<(ProgramRef, BTreeMap<String, String>), String> {
    let (program, raw) = raw_program_blocks_and_ref(dir, program)?;
    let mut out = BTreeMap::new();
    for b in &raw {
        let Some(name) = any_block_name(b) else {
            continue;
        };
        if let Some(fingerprint) = content_fingerprint(b) {
            out.insert(name.to_ascii_uppercase(), fingerprint);
        }
    }
    Ok((program, out))
}

/// Whether `block` in `program` here differs from the block of that name in `program` of
/// the project `from`, by kind and by the code, interface and local data of its subblocks;
/// `None` when either project or block cannot be read.
pub fn block_differs(
    dir: &Path,
    program: &ProgramRef,
    block: &str,
    from: &Path,
    from_program: &str,
) -> Option<bool> {
    let there_ref = ProgramRef {
        name: from_program.to_owned(),
        parent: String::new(),
    };
    block_differs_ref(dir, program, block, from, &there_ref)
}

/// Like [`block_differs`], taking a full [`ProgramRef`] for the source project so an ambiguous
/// name can carry `station\cpu` in `parent`.
pub fn block_differs_ref(
    dir: &Path,
    program: &ProgramRef,
    block: &str,
    from: &Path,
    from_program: &ProgramRef,
) -> Option<bool> {
    let prefix = |kind: BlockType| match kind {
        BlockType::Db => Some("DB"),
        BlockType::Fc => Some("FC"),
        BlockType::Fb => Some("FB"),
        BlockType::Sfc => Some("SFC"),
        BlockType::Sfb => Some("SFB"),
        BlockType::Ob => Some("OB"),
        BlockType::Udt => Some("UDT"),
        BlockType::Vat => Some("VAT"),
        BlockType::Unknown(_) => None,
    };
    let find = |dir: &Path, program: &ProgramRef| -> Option<Block> {
        let blocks = raw_program_blocks(dir, program).ok()?;
        blocks.into_iter().find(|b| {
            prefix(b.kind).is_some_and(|p| block.eq_ignore_ascii_case(&format!("{p}{}", b.number)))
        })
    };
    let here = find(dir, program)?;
    let there = find(from, from_program)?;
    let content = |b: &Block| {
        let mut subs: Vec<_> = (b.subblocks.iter())
            .filter(|s| {
                !matches!(
                    s.kind,
                    sclbench_s7p::SubblockKind::ObInfo
                        | sclbench_s7p::SubblockKind::FbInfo
                        | sclbench_s7p::SubblockKind::FcInfo
                        | sclbench_s7p::SubblockKind::Other(_)
                )
            })
            .map(|s| {
                (
                    s.kind.code(),
                    s.code.clone(),
                    s.interface.clone(),
                    s.local_data_length,
                )
            })
            .collect::<Vec<_>>();
        subs.sort_by_key(|s| s.0);
        (b.kind, b.number, subs)
    };
    Some(content(&here) != content(&there))
}

/// Time stamp conflicts of `program` in `dir` and its block dependency edges (`user -> used`),
/// read with the same rules as `sclbench project stamps`.
pub fn stamp_conflicts(
    dir: &Path,
    program: &ProgramRef,
) -> Result<(sclbench_stamps::Stamps, BTreeMap<String, BTreeSet<String>>), String> {
    let raw = raw_program_blocks(dir, program)?;
    Ok((
        sclbench_stamps::Stamps::of(&raw),
        sclbench_stamps::dependencies(&raw),
    ))
}

/// The [`CodeFacts`] of the code blocks `names` (OB, FC, FB) of `program` in the project folder
/// `dir`; a name the program lacks is left out.
pub fn code_facts(
    dir: &Path,
    program: &ProgramRef,
    names: &[String],
) -> Result<BTreeMap<String, CodeFacts>, String> {
    let raw = raw_program_blocks(dir, program)?;
    let mut out = BTreeMap::new();
    for b in &raw {
        let Some(name) = block_name(b).filter(|n| names.contains(n)) else {
            continue;
        };
        // a UDT has no code: its stamps are those of its text, as `sclbench project stamps` reads
        let kind = (sclbench_s7p::SubblockKind::code_of(b.kind)).or_else(|| {
            sclbench_s7p::SubblockKind::text_of(b.kind).filter(|_| b.kind == BlockType::Udt)
        });
        let Some(kind) = kind else {
            continue;
        };
        if let Some(s) = b.subblocks.iter().find(|s| s.kind == kind) {
            let facts = CodeFacts {
                code: s.code.clone(),
                local_data: s.local_data_length,
                interface: s.interface.clone(),
                code_stamp: s.timestamp1.clone(),
                interface_stamp: s.timestamp2.clone(),
            };
            out.insert(name, facts);
        }
    }
    Ok(out)
}

/// A block's name, system blocks too (`SFC20`); none for a VAT or an unknown kind.
pub(crate) fn any_block_name(b: &Block) -> Option<String> {
    let prefix = match b.kind {
        BlockType::Sfc => "SFC",
        BlockType::Sfb => "SFB",
        _ => return block_name(b),
    };
    Some(format!("{prefix}{}", b.number))
}

pub fn read_project(dir: &Path) -> Result<ProjectSnap, String> {
    let files = load_shared_files(dir)?;
    read_project_from_files(files)
}

fn read_program_blocks(
    project: &Project,
    prog: &S7Program,
    block_symbols: &BTreeMap<String, String>,
) -> Result<BTreeMap<String, BlockSnap>, String> {
    let mut blocks = BTreeMap::new();
    if prog.blocks.is_none() {
        return Ok(blocks);
    }
    let raw_blocks = project
        .blocks(prog.blocks.as_deref())
        .map_err(|e| e.to_string())?;
    for b in &raw_blocks {
        let Some(bname) = block_name(b) else { continue };
        let symbol = block_symbols.get(&bname).cloned();
        let is_scl = matches!(b.kind, BlockType::Ob | BlockType::Fb | BlockType::Fc)
            && b.language == Language::Scl;
        let stamp = block_stamp(b, symbol.as_deref());
        let compile_sig = block_compile_sig(b);
        let timestamp_ms = block_timestamp_ms(b);
        let content = content_fingerprint(b);
        blocks.insert(
            bname.clone(),
            BlockSnap {
                source_flags: b
                    .subblocks
                    .iter()
                    .map(|s| (s.attributes, s.instance_access))
                    .collect(),
                name: bname,
                symbol,
                is_scl,
                stamp,
                compile_sig,
                timestamp_ms,
                content,
            },
        );
    }
    Ok(blocks)
}

pub fn read_project_from_files(files: Files) -> Result<ProjectSnap, String> {
    let project = Project::from_files(files).map_err(|e| e.to_string())?;
    let programs = project.programs();
    if programs.is_empty() {
        return Err("s7p found no S7 programs".into());
    }
    let single_program = programs.len() == 1;
    let mut out = Vec::with_capacity(programs.len());
    for prog in &programs {
        let program_ref = program_from_s7(prog);

        let ProgramSymbols {
            block_to_sym: block_symbols,
            sym_to_block: symbol_to_block,
            table: symbols,
        } = read_program_symbols(&project, prog.id, single_program);
        let blocks = read_program_blocks(&project, prog, &block_symbols)?;

        let mut sources = BTreeMap::new();
        if prog.sources.is_some() {
            let src_meta = read_source_meta(&project, prog);
            for src in project.sources(prog).map_err(|e| e.to_string())? {
                let sname = decode_field(&src.name);
                if sname.is_empty() || sname.starts_with("s7sync_") {
                    continue;
                }
                let meta = src_meta.get(&sname);
                let encrypted = meta.is_some_and(|m| m.encrypted);
                let kind = meta
                    .and_then(|m| m.kind)
                    .or_else(|| SourceKind::from_extension(&src.extension()));
                let Some(kind) = kind else { continue };
                let bytes = project.source_text(&src).map_err(|e| e.to_string())?;
                let (text, defined_blocks) = if encrypted {
                    (None, Vec::new())
                } else {
                    let norm = blocks::normalize(&blocks::decode(&bytes));
                    let defs = resolve_defined_blocks(&norm, &symbol_to_block);
                    (Some(norm), defs)
                };
                let mut h = Sha256::new();
                h.update_len_bytes(sname.as_bytes());
                h.update_len_bytes(kind.extension().as_bytes());
                h.update_len_bytes(&bytes);
                let stamp = format!("s7p:{}", h.finish_hex());
                sources.insert(
                    sname.clone(),
                    SourceSnap {
                        name: sname,
                        kind,
                        stamp,
                        defined_blocks,
                        text,
                        timestamp_ms: meta.and_then(|m| m.timestamp_ms),
                    },
                );
            }
        }

        out.push(ProgramSnap {
            folder: prog.blocks.clone(),
            program: program_ref,
            blocks,
            sources,
            symbol_to_block,
            symbols,
        });
    }
    Ok(ProjectSnap {
        programs: out,
        via: "s7p",
    })
}

fn block_name(b: &Block) -> Option<String> {
    let prefix = match b.kind {
        BlockType::Ob => "OB",
        BlockType::Db => "DB",
        BlockType::Fc => "FC",
        BlockType::Fb => "FB",
        BlockType::Udt => "UDT",
        _ => return None,
    };
    Some(format!("{prefix}{}", b.number))
}

/// What a block's files say before STEP 7 is asked: its language and whether it holds its
/// declarations (a block uploaded from a CPU has none, and STEP 7 then generates no source with
/// its parameters' names).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlockFacts {
    pub language: Language,
    pub declared: bool,
}

/// The facts of every block of `program` in the project at `dir`, by block name (`FC12`).
pub fn block_facts(
    dir: &Path,
    program: &ProgramRef,
) -> Result<BTreeMap<String, BlockFacts>, String> {
    use sclbench_s7p::SubblockKind as K;
    let project = Project::from_files(load_shared_files(dir)?).map_err(|e| e.to_string())?;
    let programs = project.programs();
    let prog = find_program(&programs, program).ok_or_else(|| {
        format!(
            "s7p finds no S7 program {} under {}",
            program.name, program.parent
        )
    })?;
    let mut out = BTreeMap::new();
    if prog.blocks.is_none() {
        return Ok(out);
    }
    for b in &project
        .blocks(prog.blocks.as_deref())
        .map_err(|e| e.to_string())?
    {
        let Some(name) = any_block_name(b) else {
            continue;
        };
        let declared = b.subblocks.iter().any(|sb| {
            matches!(
                sb.kind,
                K::UdtText
                    | K::ObText
                    | K::FbText
                    | K::FcText
                    | K::DbText
                    | K::SfcText
                    | K::SfbText
            )
        });
        out.insert(
            name,
            BlockFacts {
                language: b.language,
                declared,
            },
        );
    }
    Ok(out)
}

fn block_stamp(b: &Block, symbol: Option<&str>) -> String {
    let mut h = Sha256::new();
    h.update_u32(b.kind.code());
    h.update_u32(b.number);
    h.update_u32(b.language.code());
    h.update_len_bytes(&b.family);
    h.update_len_bytes(&b.name);
    h.update_len_bytes(&b.author);
    h.update_len_bytes(&b.version);
    h.update_len_bytes(symbol.unwrap_or("").as_bytes());
    h.update_u32(b.subblocks.len() as u32);
    for s in &b.subblocks {
        h.update_u32(s.kind.code());
        h.update_u32(s.language.code());
        h.update_u32(s.local_data_length);
        for len in s.lengths {
            h.update_u32(len as u32);
        }
        h.update_len_bytes(&s.timestamp1);
        h.update_len_bytes(&s.timestamp2);
        h.update_len_bytes(&s.author);
        h.update_len_bytes(&s.family);
        h.update_len_bytes(&s.name);
        h.update_len_bytes(&s.version);
        h.update_len_bytes(&s.code);
        h.update_len_bytes(&s.interface);
        h.update_len_bytes(&s.extra);
    }
    format!("s7p:{}", h.finish_hex())
}

fn block_compile_sig(b: &Block) -> String {
    let mut h = Sha256::new();
    for s in &b.subblocks {
        h.update_u32(s.kind.code());
        h.update_len_bytes(&s.timestamp1);
        h.update_len_bytes(&s.timestamp2);
        for len in s.lengths {
            h.update_u32(len as u32);
        }
    }
    h.finish_hex()
}

/// Days between 1601-01-01 (Windows FILETIME epoch) and 1984-01-01 (STEP 7 timestamp epoch).
const FILETIME_DAYS_TO_1984: i64 = 139_887;
const TICKS_PER_MS: i64 = 10_000;
const MS_PER_DAY: i64 = 86_400_000;

fn timestamp_to_1984_ms(raw: &[u8]) -> Option<i64> {
    Timestamp::decode(raw)?;
    let ms = i64::from(u32::from_be_bytes([raw[0], raw[1], raw[2], raw[3]]));
    let days = i64::from(u16::from_be_bytes([raw[4], raw[5]]));
    Some(days * MS_PER_DAY + ms)
}

fn block_timestamp_ms(b: &Block) -> Option<i64> {
    b.subblocks
        .iter()
        .flat_map(|s| {
            [
                timestamp_to_1984_ms(&s.timestamp1),
                timestamp_to_1984_ms(&s.timestamp2),
            ]
        })
        .flatten()
        .max()
}

/// Converts Windows `FILETIME` (`CRDATE1` = signed low 32 bits, `CRDATE2` = signed high 32 bits)
/// from UTC to local milliseconds since 1984-01-01.
pub fn crdate_to_1984_ms(crdate1: i32, crdate2: i32) -> Option<i64> {
    let (lo, hi) = (crdate1 as u32, crdate2 as u32);
    if lo == 0 && hi == 0 {
        return None;
    }
    #[cfg(windows)]
    let ft_local = {
        use windows_sys::Win32::Foundation::FILETIME;
        use windows_sys::Win32::Storage::FileSystem::FileTimeToLocalFileTime;
        let utc = FILETIME {
            dwLowDateTime: lo,
            dwHighDateTime: hi,
        };
        let mut local = FILETIME {
            dwLowDateTime: 0,
            dwHighDateTime: 0,
        };
        if unsafe { FileTimeToLocalFileTime(&utc, &mut local) } != 0 {
            (u64::from(local.dwHighDateTime) << 32) | u64::from(local.dwLowDateTime)
        } else {
            (u64::from(hi) << 32) | u64::from(lo)
        }
    };
    #[cfg(not(windows))]
    let ft_local = (u64::from(hi) << 32) | u64::from(lo);
    let ms_since_1601 = (ft_local / TICKS_PER_MS as u64) as i64;
    Some(ms_since_1601 - FILETIME_DAYS_TO_1984 * MS_PER_DAY)
}

#[derive(Debug, Clone, Copy)]
struct SourceMeta {
    kind: Option<SourceKind>,
    encrypted: bool,
    timestamp_ms: Option<i64>,
}

const CONCRETE_AWL_ENC: i32 = 1_139_210;
const CONCRETE_SCL_ENC: i32 = 1_139_211;

fn read_source_meta(project: &Project, prog: &S7Program) -> BTreeMap<String, SourceMeta> {
    let mut map = BTreeMap::new();
    let Some(dir) = &prog.sources else { return map };
    let Ok(Some(path)) = project.locate(dir, "S7CONTAI.DBF") else {
        return map;
    };
    let Ok(bytes) = project.read(&path) else {
        return map;
    };
    let Ok(dbf) = Dbf::parse(&bytes) else {
        return map;
    };
    for r in dbf.records.iter().filter(|r| !r.deleted) {
        let name = dbf_field_str(r, "NAME");
        if name.is_empty() {
            continue;
        }
        let ct: Option<i32> = dbf_field_str(r, "TYPE").parse().ok();
        let (kind, encrypted) = match ct {
            Some(CONCRETE_AWL_ENC) => (Some(SourceKind::Awl), true),
            Some(CONCRETE_SCL_ENC) => (Some(SourceKind::Scl), true),
            Some(c) => (SourceKind::from_concrete_type(c), false),
            None => (None, false),
        };
        let c1: Option<i32> = dbf_field_str(r, "CRDATE1").parse().ok();
        let c2: Option<i32> = dbf_field_str(r, "CRDATE2").parse().ok();
        let created = c1.zip(c2).and_then(|(lo, hi)| crdate_to_1984_ms(lo, hi));
        // `CRDATE` is the creation time only: `Ctrl+S` in the SCL editor leaves it alone and writes
        // the save time into `RES03` as a STEP 7 timestamp (local time). On the VM (vmtest3) the field
        // held 6 blanks, the 6-byte timestamp, then blanks; blanks never decode (ms >= one day), so
        // every 6-byte slot is tried and the latest valid one wins.
        let saved = dbf_field_raw(r, "RES03").and_then(|b| {
            b.as_chunks::<6>()
                .0
                .iter()
                .filter_map(|c| timestamp_to_1984_ms(c))
                .max()
        });
        let timestamp_ms = created.max(saved);
        map.insert(
            name,
            SourceMeta {
                kind,
                encrypted,
                timestamp_ms,
            },
        );
    }
    map
}

pub(crate) fn decode_field(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    blocks::decode(&bytes[..end]).trim().to_string()
}

/// A block's version as STEP 7 shows it: the two nibbles of the stored decimal byte (`38` is
/// `2.6`), or the text itself when it is not one.
fn version_text(bytes: &[u8]) -> String {
    let raw = decode_field(bytes);
    raw.parse::<u8>()
        .map(|value| format!("{}.{}", value >> 4, value & 0x0f))
        .unwrap_or(raw)
}

fn dbf_field_raw<'a>(r: &'a sclbench_s7p::Record, field: &str) -> Option<&'a [u8]> {
    let (_, val) = r
        .fields
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(field))?;
    match val {
        Value::Bytes(b) | Value::Number(b) => Some(b.as_slice()),
        Value::MemoPointer { raw, .. } => Some(raw.as_slice()),
    }
}

fn dbf_field_str(r: &sclbench_s7p::Record, field: &str) -> String {
    let Some((_, val)) = r.fields.iter().find(|(k, _)| k.eq_ignore_ascii_case(field)) else {
        return String::new();
    };
    let bytes = match val {
        Value::Bytes(b) | Value::Number(b) => b.as_slice(),
        Value::MemoPointer { raw, .. } => raw.as_slice(),
    };
    decode_field(bytes)
}

/// What a program's `SYMLIST.DBF` gives: block symbols both ways, and the table itself.
struct ProgramSymbols {
    block_to_sym: BTreeMap<String, String>,
    sym_to_block: BTreeMap<String, String>,
    table: Result<Table, String>,
}

/// Reads the symbol table of `program_id` from `YDBs` (`FC1 -> AD_DT_TM` and every row).
fn read_program_symbols(
    project: &Project,
    program_id: u32,
    single_program: bool,
) -> ProgramSymbols {
    let mut out = ProgramSymbols {
        block_to_sym: BTreeMap::new(),
        sym_to_block: BTreeMap::new(),
        table: Err("no symbol table found in the project's YDBs".into()),
    };
    let Some(path) = project.program_symbol_list(program_id, single_program) else {
        return out;
    };
    let dbf = match project.read(&path) {
        Ok(bytes) => Dbf::parse(&bytes).map_err(|e| format!("{}: {e}", path.display())),
        Err(e) => Err(e.to_string()),
    };
    let rows = match dbf {
        Ok(dbf) => sclbench_s7p::symbol_rows(&dbf),
        Err(e) => {
            out.table = Err(e);
            return out;
        }
    };
    for r in &rows {
        let op: String = decode_field(&r.address).split_whitespace().collect();
        let Some(any_block) = parse_any_block(&op) else {
            continue;
        };
        let sym = decode_field(&r.name);
        if sym.is_empty() {
            continue;
        }
        out.sym_to_block.insert(sym.to_ascii_lowercase(), any_block);
        if let Some(block) = parse_block(&op) {
            out.block_to_sym.insert(block, sym);
        }
    }
    let table = rows.iter().filter_map(Row::from_symlist).collect();
    out.table = Ok(Table::new(table));
    out
}

#[cfg(all(test, unix))]
pub(crate) fn write_test_programs(
    dir: &Path,
    programs_wanted: &[(&str, u32, u32)],
) -> Result<(), String> {
    fn dbf(fields: &[(&str, char, usize)], rows: &[&[&[u8]]]) -> Vec<u8> {
        let record_len = 1 + fields.iter().map(|(_, _, len)| *len).sum::<usize>();
        let header_len = 32 + 32 * fields.len() + 1;
        let mut b = vec![0; 32];
        b[0] = 3;
        b[4..8].copy_from_slice(&(rows.len() as u32).to_le_bytes());
        b[8..10].copy_from_slice(&(header_len as u16).to_le_bytes());
        b[10..12].copy_from_slice(&(record_len as u16).to_le_bytes());
        for (name, kind, len) in fields {
            let mut f = [0u8; 32];
            f[..name.len()].copy_from_slice(name.as_bytes());
            f[11] = *kind as u8;
            f[16] = *len as u8;
            b.extend(f);
        }
        b.push(0x0d);
        for row in rows {
            b.push(b' ');
            for ((_, _, len), val) in fields.iter().zip(*row) {
                let mut cell = vec![b' '; *len];
                let n = val.len().min(*len);
                cell[..n].copy_from_slice(&val[..n]);
                b.extend(cell);
            }
        }
        b.push(0x1a);
        b
    }
    let folder_rows: Vec<Vec<Vec<u8>>> = programs_wanted
        .iter()
        .map(|(_, _, folder)| vec![folder.to_string().into_bytes(), b"Blocks".to_vec()])
        .collect();
    let program_rows: Vec<Vec<Vec<u8>>> = programs_wanted
        .iter()
        .map(|(name, id, _)| vec![id.to_string().into_bytes(), name.as_bytes().to_vec()])
        .collect();
    let folder_cells: Vec<Vec<&[u8]>> = folder_rows
        .iter()
        .map(|row| row.iter().map(|cell| cell.as_slice()).collect())
        .collect();
    let program_cells: Vec<Vec<&[u8]>> = program_rows
        .iter()
        .map(|row| row.iter().map(|cell| cell.as_slice()).collect())
        .collect();
    let folder_refs: Vec<&[&[u8]]> = folder_cells.iter().map(|row| row.as_slice()).collect();
    let program_refs: Vec<&[&[u8]]> = program_cells.iter().map(|row| row.as_slice()).collect();
    let folders = dbf(&[("ID", 'N', 11), ("NAME", 'C', 24)], &folder_refs);
    let programs = dbf(&[("ID", 'N', 11), ("NAME", 'C', 24)], &program_refs);
    let page = |offset: usize, entries: &[(u32, u32, u32)]| {
        const LINK_PAGE: usize = 512;
        let mut p = vec![0u8; LINK_PAGE];
        p[0..4].copy_from_slice(&(offset as u32).to_le_bytes());
        p[8..12].copy_from_slice(&(entries.len() as u32).to_le_bytes());
        let mut at = 24;
        for (kind, id, code) in entries {
            for word in [*kind, *id, *code, 2] {
                p[at..at + 4].copy_from_slice(&word.to_le_bytes());
                at += 4;
            }
            at += 8;
        }
        p
    };
    let mut link = vec![0u8; 512];
    link[0..4].copy_from_slice(b"KNIL");
    let (program, symbols, blocks) = (0x0011_2004u32, 0x0011_3001u32, 0x0011_6001u32);
    for (i, (_, id, folder)) in programs_wanted.iter().enumerate() {
        let entries = [
            (program, *id, 0x62u32),
            (symbols, i as u32 + 1, 0x18),
            (blocks, *folder, 0x1e),
        ];
        link.extend(page((i + 1) * 512, &entries));
    }
    let files: BTreeMap<String, Vec<u8>> = BTreeMap::from([
        ("Plant.s7p".to_string(), Vec::new()),
        ("ombstx/offline/BSTCNTOF.DBF".to_string(), folders),
        ("hrs/S7RESOFF.DBF".to_string(), programs),
        ("hrs/linkhrs.lnk".to_string(), link),
    ]);
    for (rel, bytes) in files {
        let path = dir.join(rel);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
        std::fs::write(&path, bytes).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dbf(fields: &[(&str, char, usize)], rows: &[&[&[u8]]]) -> Vec<u8> {
        let record_len = 1 + fields.iter().map(|(_, _, len)| *len).sum::<usize>();
        let header_len = 32 + 32 * fields.len() + 1;
        let mut b = vec![0; 32];
        b[0] = 3;
        b[4..8].copy_from_slice(&(rows.len() as u32).to_le_bytes());
        b[8..10].copy_from_slice(&(header_len as u16).to_le_bytes());
        b[10..12].copy_from_slice(&(record_len as u16).to_le_bytes());
        for (name, kind, len) in fields {
            let mut f = [0u8; 32];
            f[..name.len()].copy_from_slice(name.as_bytes());
            f[11] = *kind as u8;
            f[16] = *len as u8;
            b.extend(f);
        }
        b.push(0x0d);
        for row in rows {
            b.push(b' ');
            for ((_, _, len), val) in fields.iter().zip(*row) {
                let mut cell = vec![b' '; *len];
                let n = val.len().min(*len);
                cell[..n].copy_from_slice(&val[..n]);
                b.extend(cell);
            }
        }
        b.push(0x1a);
        b
    }

    fn synthetic_files(ts1: &[u8; 6], scl_text: &[u8]) -> Files {
        synthetic_files_with_crdate(ts1, scl_text, b"           ", b"           ", b"1122310")
    }

    fn synthetic_files_with_crdate(
        ts1: &[u8; 6],
        scl_text: &[u8],
        cr1: &[u8],
        cr2: &[u8],
        src_type: &[u8],
    ) -> Files {
        synthetic_files_with_dates(ts1, scl_text, cr1, cr2, src_type, b"")
    }

    fn synthetic_files_with_dates(
        ts1: &[u8; 6],
        scl_text: &[u8],
        cr1: &[u8],
        cr2: &[u8],
        src_type: &[u8],
        res03: &[u8],
    ) -> Files {
        let folders = dbf(&[("ID", 'N', 11), ("NAME", 'C', 24)], &[&[b"1", b"Blocks"]]);
        let programs = dbf(
            &[("ID", 'N', 11), ("NAME", 'C', 24)],
            &[&[b"1", b"S7 Program"]],
        );
        let baustein = dbf(
            &[("ID", 'N', 11), ("TYP", 'C', 5), ("NUMMER", 'C', 5)],
            &[
                &[b"1", b"00012", b"00001"], // FC1 (STL)
                &[b"2", b"00014", b"00010"], // FB10 (SCL)
            ],
        );
        let subblk = dbf(
            &[
                ("OBJECTID", 'N', 11),
                ("BLKLANG", 'C', 5),
                ("SUBBLKTYP", 'C', 5),
                ("TIMESTAMP1", 'C', 6),
                ("TIMESTAMP2", 'C', 6),
                ("LOCDATALEN", 'N', 5),
            ],
            &[
                &[b"1", b"00001", b"00012", ts1, ts1, b"0"],
                &[b"2", b"00004", b"00014", ts1, ts1, b"0"],
            ],
        );
        let sources = dbf(
            &[
                ("ID", 'N', 11),
                ("TYPE", 'N', 11),
                ("NAME", 'C', 24),
                ("CRDATE1", 'N', 11),
                ("CRDATE2", 'N', 11),
                ("FILENAME", 'C', 12),
                ("RES03", 'C', 24),
            ],
            &[&[b"1", src_type, b"drive", cr1, cr2, b"00000001.SCL", res03]],
        );
        let ylnk = dbf(
            &[
                ("SOT", 'N', 11),
                ("SOI", 'N', 11),
                ("TOT", 'N', 11),
                ("TOI", 'N', 11),
            ],
            &[&[b"1126401", b"100", b"1327361", b"1"]],
        );
        let symlists = dbf(
            &[("_ID", 'N', 10), ("_DBPATH", 'C', 24)],
            &[&[b"100", b"S7.001"]],
        );
        let symlist = dbf(
            &[("_SKZ", 'C', 24), ("_OPIEC", 'C', 12)],
            &[&[b"Motor", b"FB     10"], &[b"Helper", b"FC      1"]],
        );
        let files = BTreeMap::from([
            ("Plant.s7p".into(), Vec::new()),
            ("ombstx/offline/BSTCNTOF.DBF".into(), folders),
            ("ombstx/offline/00000001/BAUSTEIN.DBF".into(), baustein),
            ("ombstx/offline/00000001/SUBBLK.DBF".into(), subblk),
            ("hrs/S7RESOFF.DBF".into(), programs),
            ("s7asrcom/00000001/S7CONTAI.DBF".into(), sources),
            ("s7asrcom/00000001/00000001.SCL".into(), scl_text.to_vec()),
            ("YDBs/YLNKLIST.DBF".into(), ylnk),
            ("YDBs/SYMLISTS.DBF".into(), symlists),
            ("YDBs/S7.001/SYMLIST.DBF".into(), symlist),
        ]);
        Files::Stored {
            label: PathBuf::from("plant"),
            files: Arc::new(files),
        }
    }

    fn synthetic_files_with_sfb_symbol(ts: &[u8; 6]) -> Files {
        let Files::Stored { label, files } =
            synthetic_files(ts, b"FUNCTION_BLOCK \"Motor\"\r\nEND_FUNCTION_BLOCK\r\n")
        else {
            unreachable!("synthetic_files stores its files in memory")
        };
        let mut files = Arc::unwrap_or_clone(files);
        files.insert(
            "ombstx/offline/00000001/BAUSTEIN.DBF".into(),
            dbf(
                &[("ID", 'N', 11), ("TYP", 'C', 5), ("NUMMER", 'C', 5)],
                &[
                    &[b"1", b"00012", b"00001"],
                    &[b"2", b"00014", b"00010"],
                    &[b"3", b"00015", b"00004"],
                ],
            ),
        );
        files.insert(
            "ombstx/offline/00000001/SUBBLK.DBF".into(),
            dbf(
                &[
                    ("OBJECTID", 'N', 11),
                    ("BLKLANG", 'C', 5),
                    ("SUBBLKTYP", 'C', 5),
                    ("TIMESTAMP1", 'C', 6),
                    ("TIMESTAMP2", 'C', 6),
                    ("LOCDATALEN", 'N', 5),
                ],
                &[
                    &[b"1", b"00001", b"00012", ts, ts, b"0"],
                    &[b"2", b"00004", b"00014", ts, ts, b"0"],
                    &[b"3", b"00001", b"00015", ts, ts, b"0"],
                ],
            ),
        );
        files.insert(
            "YDBs/S7.001/SYMLIST.DBF".into(),
            dbf(
                &[("_SKZ", 'C', 24), ("_OPIEC", 'C', 12)],
                &[
                    &[b"Motor", b"FB     10"],
                    &[b"Helper", b"FC      1"],
                    &[b"Timer", b"SFB     4"],
                ],
            ),
        );
        Files::Stored {
            label,
            files: Arc::new(files),
        }
    }

    #[test]
    fn system_block_symbol_stays_out_of_block_symbols_and_stamps() {
        let ts = b"\x01\x02\x03\x04\x05\x06";
        let scl = b"FUNCTION_BLOCK \"Motor\"\r\nEND_FUNCTION_BLOCK\r\n";
        let files = synthetic_files_with_sfb_symbol(ts);
        let project = Project::from_files(files.clone()).unwrap();
        let symbols = read_program_symbols(&project, 1, true);
        assert_eq!(symbols.block_to_sym.get("SFB4"), None);
        assert_eq!(
            symbols.block_to_sym.get("FB10").map(String::as_str),
            Some("Motor")
        );
        assert_eq!(
            symbols.sym_to_block.get("timer").map(String::as_str),
            Some("SFB4")
        );

        let snap = read_project_from_files(files).unwrap();
        let p = &snap.programs[0];
        // System blocks stay out of a snapshot, as on main; the SFB symbol only feeds the
        // symbol -> block map the interface graph reads.
        assert!(!p.blocks.contains_key("SFB4"));
        assert_eq!(
            p.symbol_to_block.get("timer").map(String::as_str),
            Some("SFB4")
        );
        assert_eq!(p.blocks["FB10"].symbol.as_deref(), Some("Motor"));
        let table = p.symbols.as_ref().unwrap();
        assert!(
            table
                .rows
                .iter()
                .any(|r| r.name == "Timer" && r.address.contains("SFB"))
        );

        let plain = read_project_from_files(synthetic_files(ts, scl)).unwrap();
        for name in ["FC1", "FB10"] {
            assert_eq!(p.blocks[name].stamp, plain.programs[0].blocks[name].stamp);
        }
    }

    #[test]
    fn content_fingerprint_ignores_time_stamps_and_tracks_code_and_interface() {
        let sub = |kind, code: &[u8], interface: &[u8], stamp: &[u8]| sclbench_s7p::Subblock {
            kind,
            attributes: 0,
            instance_access: None,
            language: Language::Stl,
            code: code.to_vec(),
            interface: interface.to_vec(),
            extra: Vec::new(),
            lengths: [code.len(), interface.len(), 0],
            local_data_length: 0,
            password: 0,
            timestamp1: stamp.to_vec(),
            timestamp2: stamp.to_vec(),
            author: Vec::new(),
            family: Vec::new(),
            name: Vec::new(),
            version: Vec::new(),
        };
        let block = |sub| Block {
            problems: Vec::new(),
            id: String::new(),
            kind: BlockType::Fc,
            number: 1,
            language: Language::Stl,
            family: Vec::new(),
            name: Vec::new(),
            author: Vec::new(),
            version: Vec::new(),
            subblocks: vec![sub],
        };
        let a = content_fingerprint(&block(sub(
            sclbench_s7p::SubblockKind::FcCode,
            b"code",
            b"iface",
            b"t1",
        )))
        .unwrap();
        let other_time = content_fingerprint(&block(sub(
            sclbench_s7p::SubblockKind::FcCode,
            b"code",
            b"iface",
            b"t2",
        )))
        .unwrap();
        assert_eq!(a, other_time);
        let other_code = content_fingerprint(&block(sub(
            sclbench_s7p::SubblockKind::FcCode,
            b"code2",
            b"iface",
            b"t1",
        )))
        .unwrap();
        assert_ne!(a, other_code);
        let other_iface = content_fingerprint(&block(sub(
            sclbench_s7p::SubblockKind::FcCode,
            b"code",
            b"iface2",
            b"t1",
        )))
        .unwrap();
        assert_ne!(a, other_iface);
        // A DB's values image is in the DbData subblock's code.
        let db = Block {
            kind: BlockType::Db,
            number: 1,
            subblocks: vec![sub(
                sclbench_s7p::SubblockKind::DbData,
                b"values1",
                b"layout",
                b"t1",
            )],
            ..block(sub(
                sclbench_s7p::SubblockKind::FcCode,
                b"unused",
                b"unused",
                b"t1",
            ))
        };
        let db_values = content_fingerprint(&db).unwrap();
        let mut db2 = db.clone();
        db2.subblocks[0].code = b"values2".to_vec();
        assert_ne!(db_values, content_fingerprint(&db2).unwrap());
    }

    #[test]
    fn snapshot_reads_stamps_symbols_and_sources() {
        let s1 = read_project_from_files(synthetic_files(
            b"\x01\x02\x03\x04\x05\x06",
            b"FUNCTION_BLOCK \"Motor\"\r\nEND_FUNCTION_BLOCK\r\n",
        ))
        .unwrap();
        let p = &s1.programs[0];
        assert_eq!(p.program.name, "S7 Program");
        assert!(!p.blocks["FC1"].is_scl);
        assert_eq!(p.blocks["FC1"].symbol.as_deref(), Some("Helper"));
        assert!(p.blocks["FB10"].is_scl);
        assert_eq!(p.blocks["FB10"].symbol.as_deref(), Some("Motor"));
        // the table: sorted by address, the fields a record lacks empty
        let table = p.symbols.as_ref().unwrap();
        let names: Vec<&str> = table.rows.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names, ["Motor", "Helper"]);
        assert!(
            table
                .text
                .starts_with("\"Motor                   \",\"FB     10   \",\"          \",")
        );
        assert!(table.text.lines().nth(1).unwrap().starts_with("\"Helper"));
        assert_eq!(p.sources["drive"].kind, SourceKind::Scl);
        assert_eq!(p.sources["drive"].defined_blocks, vec!["FB10"]);
        assert_eq!(
            p.sources["drive"].text.as_deref(),
            Some("FUNCTION_BLOCK \"Motor\"\nEND_FUNCTION_BLOCK\n")
        );

        // Timestamp change changes block stamp & compile_sig, leaves source stamp alone
        let s2 = read_project_from_files(synthetic_files(
            b"\x01\x02\x03\x04\x05\x07",
            b"FUNCTION_BLOCK \"Motor\"\r\nEND_FUNCTION_BLOCK\r\n",
        ))
        .unwrap();
        assert_ne!(
            s1.programs[0].blocks["FB10"].stamp,
            s2.programs[0].blocks["FB10"].stamp
        );
        assert_ne!(
            s1.programs[0].blocks["FB10"].compile_sig,
            s2.programs[0].blocks["FB10"].compile_sig
        );
        assert_eq!(
            s1.programs[0].sources["drive"].stamp,
            s2.programs[0].sources["drive"].stamp
        );

        // Source text change changes source stamp, leaves block stamp alone
        let s3 = read_project_from_files(synthetic_files(
            b"\x01\x02\x03\x04\x05\x06",
            b"FUNCTION_BLOCK \"Motor\"\n// edit\nEND_FUNCTION_BLOCK\n",
        ))
        .unwrap();
        assert_ne!(
            s1.programs[0].sources["drive"].stamp,
            s3.programs[0].sources["drive"].stamp
        );
        assert_eq!(
            s1.programs[0].blocks["FC1"].stamp,
            s3.programs[0].blocks["FC1"].stamp
        );
    }

    #[test]
    fn source_crdate_vs_block_timestamp_and_encrypted_source() {
        // Block timestamp: day 15000 (2025-01-25), ms = 1000
        let ts_blk = [0u8, 0, 0x03, 0xe8, (15000u16 >> 8) as u8, 15000u16 as u8];
        // Source CRDATE: day 15002 (2 days newer, safe across all timezones)
        let ft_new: u64 =
            ((FILETIME_DAYS_TO_1984 + 15002) as u64 * MS_PER_DAY as u64) * TICKS_PER_MS as u64;
        let lo = (ft_new as u32) as i32;
        let hi = ((ft_new >> 32) as u32) as i32;
        let snap = read_project_from_files(synthetic_files_with_crdate(
            &ts_blk,
            b"FUNCTION_BLOCK \"Motor\"\nEND_FUNCTION_BLOCK\n",
            lo.to_string().as_bytes(),
            hi.to_string().as_bytes(),
            b"1122310",
        ))
        .unwrap();
        let p = &snap.programs[0];
        assert!(p.sources["drive"].timestamp_ms > p.blocks["FB10"].timestamp_ms);

        // Encrypted SCL source (1139211) must not expose ciphertext as `text`
        let enc = read_project_from_files(synthetic_files_with_crdate(
            &ts_blk,
            b"ENCRYPTED_BYTES",
            b"0",
            b"0",
            b"1139211",
        ))
        .unwrap();
        assert_eq!(enc.programs[0].sources["drive"].text, None);
    }

    #[test]
    fn source_saved_in_editor_uses_res03() {
        // Block compiled on day 15000; source created on day 14990 (CRDATE) and saved by Ctrl+S on
        // day 15002: the SCL editor keeps CRDATE and writes the save time to RES03 (bytes as on the VM).
        let ts_blk = [0u8, 0, 0x03, 0xe8, (15000u16 >> 8) as u8, 15000u16 as u8];
        let ft_old: u64 =
            ((FILETIME_DAYS_TO_1984 + 14990) as u64 * MS_PER_DAY as u64) * TICKS_PER_MS as u64;
        let (lo, hi) = ((ft_old as u32) as i32, ((ft_old >> 32) as u32) as i32);
        let text = b"FUNCTION_BLOCK \"Motor\"\nEND_FUNCTION_BLOCK\n";
        let mut res03 = [b' '; 24];
        res03[6..12].copy_from_slice(&[
            0x03,
            0xde,
            0x7a,
            0x80,
            (15002u16 >> 8) as u8,
            15002u16 as u8,
        ]);
        let saved = read_project_from_files(synthetic_files_with_dates(
            &ts_blk,
            text,
            lo.to_string().as_bytes(),
            hi.to_string().as_bytes(),
            b"1122310",
            &res03,
        ))
        .unwrap();
        let p = &saved.programs[0];
        assert_eq!(
            p.sources["drive"].timestamp_ms,
            Some(15002 * MS_PER_DAY + 0x03de_7a80)
        );
        assert!(p.sources["drive"].timestamp_ms > p.blocks["FB10"].timestamp_ms);
        // Without RES03 the old CRDATE stays older than the block.
        let fresh = read_project_from_files(synthetic_files_with_dates(
            &ts_blk,
            text,
            lo.to_string().as_bytes(),
            hi.to_string().as_bytes(),
            b"1122310",
            b"",
        ))
        .unwrap();
        let p = &fresh.programs[0];
        assert!(p.sources["drive"].timestamp_ms < p.blocks["FB10"].timestamp_ms);
    }

    #[test]
    fn reads_real_mega_snapshot_if_present() {
        // A copy of testproj/mega's STEP 7 project after its sources compiled, kept outside the
        // repository: the test runs only where S7DAEMON_MEGA_AFTER names it.
        let Some(dir) = std::env::var_os("S7DAEMON_MEGA_AFTER").map(PathBuf::from) else {
            return;
        };
        if !dir.is_dir() {
            return;
        }
        let snap = read_project(&dir).unwrap();
        assert_eq!(snap.programs.len(), 1);
        let p = &snap.programs[0];
        let scl_blocks = p.blocks.values().filter(|b| b.is_scl).count();
        let non_scl = p.blocks.values().filter(|b| !b.is_scl).count();
        assert_eq!(scl_blocks, 315);
        assert_eq!(non_scl, 161);
        assert!(!p.sources.is_empty());
        assert_eq!(p.blocks["FC1"].symbol.as_deref(), Some("AD_DT_TM"));
    }

    #[test]
    fn the_one_program_gives_its_block_folder() {
        let want = ProgramRef {
            name: "S7 Program".into(),
            parent: "CPU314".into(),
        };
        // synthetic_files holds one program linked to the folder 1 (no link file: the fallback)
        for ask in [
            Some(&want),
            // a name of no program here, the only program's folder is still it
            Some(&ProgramRef {
                name: "Another".into(),
                parent: String::new(),
            }),
            None,
        ] {
            assert_eq!(
                program_folder_from_files(synthetic_files(b"\x01\x02\x03\x04\x05\x06", b"A"), ask,)
                    .as_deref(),
                Some("00000001"),
                "{ask:?}"
            );
        }
        let empty: BTreeMap<String, Vec<u8>> = BTreeMap::new();
        assert_eq!(
            program_folder_from_files(
                Files::Stored {
                    label: PathBuf::from("plant"),
                    files: Arc::new(empty),
                },
                Some(&want),
            ),
            None
        );
    }

    /// Two programs, each of its own block folder through the link file's pages; the object
    /// and relation tables of one station for the CPUs of them.
    fn two_programs() -> BTreeMap<String, Vec<u8>> {
        programs_with_folders(&[("Line A", 7, 13), ("Line B", 11, 21)])
    }

    /// One program per entry, each of its own block folder (`0000000d` for 13) through the link
    /// file's pages: a project with several block folders, as an upload's is.
    fn programs_with_folders(programs_wanted: &[(&str, u32, u32)]) -> BTreeMap<String, Vec<u8>> {
        let folder_rows: Vec<Vec<Vec<u8>>> = programs_wanted
            .iter()
            .map(|(_, _, folder)| vec![folder.to_string().into_bytes(), b"Blocks".to_vec()])
            .collect();
        let program_rows: Vec<Vec<Vec<u8>>> = programs_wanted
            .iter()
            .map(|(name, id, _)| vec![id.to_string().into_bytes(), name.as_bytes().to_vec()])
            .collect();
        let folder_cells: Vec<Vec<&[u8]>> = folder_rows
            .iter()
            .map(|row| row.iter().map(|cell| cell.as_slice()).collect())
            .collect();
        let program_cells: Vec<Vec<&[u8]>> = program_rows
            .iter()
            .map(|row| row.iter().map(|cell| cell.as_slice()).collect())
            .collect();
        let folder_refs: Vec<&[&[u8]]> = folder_cells.iter().map(|row| row.as_slice()).collect();
        let program_refs: Vec<&[&[u8]]> = program_cells.iter().map(|row| row.as_slice()).collect();
        let folders = dbf(&[("ID", 'N', 11), ("NAME", 'C', 24)], &folder_refs);
        let programs = dbf(&[("ID", 'N', 11), ("NAME", 'C', 24)], &program_refs);
        // a page's entries as the hierarchy test's link file spells them: the program's type
        // and kind words, the id, the symbols', the block folder's
        let page = |offset: usize, entries: &[(u32, u32, u32)]| {
            const LINK_PAGE: usize = 512;
            let mut p = vec![0u8; LINK_PAGE];
            p[0..4].copy_from_slice(&(offset as u32).to_le_bytes());
            p[8..12].copy_from_slice(&(entries.len() as u32).to_le_bytes());
            let mut at = 24;
            for (kind, id, code) in entries {
                for word in [*kind, *id, *code, 2] {
                    p[at..at + 4].copy_from_slice(&word.to_le_bytes());
                    at += 4;
                }
                at += 8;
            }
            p
        };
        let mut link = vec![0u8; 512];
        link[0..4].copy_from_slice(b"KNIL");
        let (program, symbols, blocks) = (0x0011_2004u32, 0x0011_3001u32, 0x0011_6001u32);
        for (i, (_, id, folder)) in programs_wanted.iter().enumerate() {
            let entries = [
                (program, *id, 0x62u32),
                (symbols, i as u32 + 1, 0x18),
                (blocks, *folder, 0x1e),
            ];
            link.extend(page((i + 1) * 512, &entries));
        }
        BTreeMap::from([
            ("Plant.s7p".to_string(), Vec::new()),
            ("ombstx/offline/BSTCNTOF.DBF".to_string(), folders),
            ("hrs/S7RESOFF.DBF".to_string(), programs),
            ("hrs/linkhrs.lnk".to_string(), link),
        ])
    }

    /// [`two_programs`]' tables as a project's files.
    fn stored(files: BTreeMap<String, Vec<u8>>) -> Files {
        Files::Stored {
            label: PathBuf::from("plant"),
            files: Arc::new(files),
        }
    }

    #[test]
    fn two_programs_take_their_own_folders_by_name() {
        let a = ProgramRef {
            name: "Line A".into(),
            parent: String::new(),
        };
        let b = ProgramRef {
            name: "Line B".into(),
            parent: "of no CPU here".into(),
        };
        let files = stored(two_programs());
        assert_eq!(
            program_folder_from_files(files.clone(), Some(&a)).as_deref(),
            Some("0000000d")
        );
        assert_eq!(
            program_folder_from_files(files.clone(), Some(&b)).as_deref(),
            Some("00000015")
        );
        // a name of no program, and the project has several folders: nothing to name
        let spare = ProgramRef {
            name: "Spare".into(),
            parent: String::new(),
        };
        assert_eq!(
            program_folder_from_files(files.clone(), Some(&spare)).as_deref(),
            None
        );
        assert_eq!(program_folder_from_files(files, None), None);
    }

    /// A project of three block folders (a real upload had three): the program STEP 7
    /// compared names one of them, so a comparison from the UI, which names no folder, still
    /// gets the right one.
    #[test]
    fn the_compared_program_names_its_folder_with_three() {
        let files = stored(programs_with_folders(&[
            ("S7 Program(1)", 7, 1),
            ("BackUp", 11, 2),
            ("backup_20261207", 15, 3),
        ]));
        // the log path STEP 7 gives for the program it compared: PLANT\Station\CPU\Program
        let listed = r"Plant\SIMATIC 300(1)\CPU 319-3 PN/DP\S7 Program(1)";
        assert_eq!(
            compared_folder_from_files(files.clone(), None, listed).as_deref(),
            Some("00000001")
        );
        // a selection names a program: that one, even when the listing compared another
        let selected = ProgramRef {
            name: "BackUp".into(),
            parent: "CPU 319-3 PN/DP".into(),
        };
        assert_eq!(
            compared_folder_from_files(files.clone(), Some(&selected), listed).as_deref(),
            Some("00000002")
        );
        // a selection the project does not hold falls back to the compared program
        let renamed = ProgramRef {
            name: "S7 Program".into(),
            parent: "CPU314".into(),
        };
        assert_eq!(
            compared_folder_from_files(files.clone(), Some(&renamed), listed).as_deref(),
            Some("00000001")
        );
        // neither names a program of the project: nothing to name (the command says so)
        assert_eq!(
            compared_folder_from_files(files, None, r"Plant\S7 Program(9)"),
            None
        );
        // a path with no program component names nothing
        assert_eq!(
            compared_folder_from_files(programs_of_one(), None, "").as_deref(),
            Some("00000001")
        );
    }

    /// The one-program project of [`synthetic_files`], as files.
    fn programs_of_one() -> Files {
        synthetic_files(b"\x01\x02\x03\x04\x05\x06", b"A")
    }

    #[test]
    fn two_programs_of_one_name_by_their_cpus() {
        let mut files = two_programs();
        *files.get_mut("hrs/S7RESOFF.DBF").unwrap() = dbf(
            &[("ID", 'N', 11), ("NAME", 'C', 24)],
            &[&[b"7", b"Line A"], &[b"11", b"Line A"]],
        );
        let object = &[
            ("ID", 'N', 11),
            ("OBJTYP", 'N', 11),
            ("UNITID", 'N', 11),
            ("UNITTYP", 'N', 11),
            ("NAME", 'C', 40),
        ];
        let relation = &[
            ("SOBJID", 'N', 11),
            ("SOBJTYP", 'N', 11),
            ("RELID", 'N', 11),
            ("TOBJID", 'N', 11),
            ("TOBJTYP", 'N', 11),
        ];
        files.insert(
            "hOmSave7/s7hstatx/HOBJECT1.DBF".to_string(),
            dbf(
                object,
                &[&[b"22", b"1314970", b"115", b"1122305", b"Station 1"]],
            ),
        );
        files.insert(
            "hOmSave7/s7hss30x/HOBJECT1.DBF".to_string(),
            dbf(object, &[&[b"202", b"1314866", b"22", b"1314970", b"UR1"]]),
        );
        files.insert(
            "hOmSave7/S7HK41AX/HOBJECT1.DBF".to_string(),
            dbf(
                object,
                &[
                    &[b"4", b"2364736", b"202", b"1314866", b"CPU A"],
                    &[b"6", b"2364736", b"202", b"1314866", b"CPU B"],
                ],
            ),
        );
        files.insert(
            "hOmSave7/S7HK41AX/HRELATI1.DBF".to_string(),
            dbf(
                relation,
                &[
                    &[b"4", b"2364736", b"52", b"7", b"1331969"],
                    &[b"6", b"2364736", b"52", b"11", b"1331969"],
                ],
            ),
        );
        let ask = |parent: &str| {
            program_folder_from_files(
                stored(files.clone()),
                Some(&ProgramRef {
                    name: "Line A".into(),
                    parent: parent.into(),
                }),
            )
        };
        assert_eq!(
            ask("CPU A").as_deref(),
            Some("0000000d"),
            "the CPU tells the programs apart"
        );
        assert_eq!(ask("CPU B").as_deref(), Some("00000015"));
        // no CPU of the name: nothing says which program is it
        assert_eq!(ask("CPU C").as_deref(), None);
        assert_eq!(ask("").as_deref(), None);
    }
}
