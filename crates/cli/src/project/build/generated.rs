//! The source a build writes for one block when no edit of it is in force, for
//! `sclbench edit`: computed as `build` does ([`generated`], the whole
//! program prepared and built), or read from a build already written
//! ([`from_build`], no lift).

use super::order::{Input, compile_order, named_blocks};
use super::{
    Built, COPY, Edits, LIBRARY, ORDER, PUT_BACK, Prepared, RECORD, REGENERATE, Stale, TextCache,
    build_with_prepared, chosen, default_stl_sources, patch, prepare, stored_edits, wrap,
};
use crate::exit::Failure;
use crate::project::core::subblocks::code_subblock;
use crate::project::stl::source::Source as StlSource;
use crate::project::{
    platform::canonicalize,
    rendered::{hash_of, io, plcs, read_record},
    view::{PreparedLifted, ProgramView, ProjectView},
};
use sclbench_lift::Block as LiftedBlock;
use sclbench_s7p::{BlockType, Language};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

/// The source a build writes for one block without its own edit.
pub struct Generated {
    /// The block folder holding the block.
    pub folder: String,
    pub kind: BlockType,
    /// The file name in the program's folder of the build.
    pub file: String,
    /// The text, LF line ends.
    pub text: String,
    /// Upper-case symbol -> block, as the build reads the program's symbols.
    pub symbols: BTreeMap<String, String>,
}

/// A block `generated` found in one folder, with the source the build writes for it.
struct Found {
    folder: String,
    kind: BlockType,
    /// Compiled from its source for its users, the original put back after.
    put_back: bool,
    /// The file and its text, LF line ends; none for a block the build copies.
    source: Option<(String, String)>,
    symbols: BTreeMap<String, String>,
}

/// What the build of `path` writes for `block` when no edit of it is in force,
/// for `sclbench edit`: refused for a block the build copies, as there is
/// no source to edit (the lifter refuses it, or it is STL, an OB, a system
/// block, a DB copied for its values). It prepares and builds the whole
/// program as `build` does: a block's text depends on the others (the UDTs
/// the calls show, the member names of the DBs passed whole, the names left
/// out of a copied block, the cycles), so on a real upload it takes ~11 s; [`from_build`]
/// reads a build already written instead.
pub fn generated(
    path: &Path,
    folder: Option<&str>,
    block: &str,
    proposed: bool,
) -> Result<Generated, Failure> {
    Session::open(path, folder, proposed)?.generated(block)
}

/// The programs of a `.sclb` prepared once as `build` prepares them, for the
/// questions `edit` asks of one block: its generated source, and what
/// `build` would refuse with a new text of it.
pub struct Session {
    project: ProjectView,
    folder: Option<String>,
    /// The edits in force, by block folder.
    edits: BTreeMap<String, Edits>,
    /// By block folder and block, the copied blocks the build without that
    /// block's own edit leaves stale (the other edits'): what
    /// [`Session::generated`] built already.
    before: BTreeMap<(String, String), Vec<Stale>>,
    /// Build with `--stl-sources`: how the `.sclb`'s last build was made,
    /// or the build folder a command reads.
    stl_sources: bool,
    /// The lifted blocks and refusals preparation read, by block folder.
    lifted: BTreeMap<String, crate::project::view::PreparedLifted>,
    /// The texts the first build of a block folder read, by block folder.
    texts: BTreeMap<String, Option<TextCache>>,
}

impl Session {
    pub fn open(path: &Path, folder: Option<&str>, proposed: bool) -> Result<Self, Failure> {
        let path = &canonicalize(path).map_err(|e| io(path, e))?;
        let stl_sources = default_stl_sources(path);
        Self::open_with(path, folder, proposed, stl_sources)
    }

    /// [`Session::open`] with the mode a build folder was built in.
    pub fn open_with(
        path: &Path,
        folder: Option<&str>,
        proposed: bool,
        stl_sources: bool,
    ) -> Result<Self, Failure> {
        let path = &canonicalize(path).map_err(|e| io(path, e))?;
        let Prepared {
            project, lifted, ..
        } = prepare(path, folder, proposed, stl_sources)?;
        Ok(Self {
            project,
            folder: folder.map(str::to_owned),
            edits: stored_edits(path)?,
            before: BTreeMap::new(),
            stl_sources,
            lifted,
            texts: BTreeMap::new(),
        })
    }

    /// The mode this session builds with (`--stl-sources`).
    pub fn stl_sources(&self) -> bool {
        self.stl_sources
    }

    /// The edits in force of program `id` but `block`'s own.
    fn others(&self, id: &str, block: &str) -> Edits {
        let mut others = self.edits.get(id).cloned().unwrap_or_default();
        others.remove(block);
        others
    }

    /// The declaration texts of program `folder`'s UDTs, the restored ones included:
    /// what resolves UDT references in a DB text laid out for comparison.
    pub fn udts(&self, folder: &str) -> BTreeMap<u16, String> {
        self.project
            .programs
            .iter()
            .find(|p| p.id() == folder)
            .map(|p| p.all_udts())
            .unwrap_or_default()
    }

    /// [`generated`] on the prepared programs.
    pub fn generated(&mut self, block: &str) -> Result<Generated, Failure> {
        let mut found = Vec::new();
        for (_, program) in chosen(&self.project, self.folder.as_deref())? {
            // a UDT the build writes from a DB's layout or from the calls is no
            // block of the folder, and a source the build writes all the same
            let kind = match program.entry(block) {
                Some(entry) => entry.kind,
                None if block.starts_with("UDT") => BlockType::Udt,
                None => continue,
            };
            // the other blocks' edits in force, as `build` writes the block: an
            // instance DB's values follow its FB's edited declarations
            let mut edits = self.edits.get(program.id()).cloned().unwrap_or_default();
            edits.remove(block);
            let id = program.id().to_owned();
            let (program, prepared) = prepared_program(&self.project, &self.lifted, &id)?;
            let texts = self.texts.entry(id).or_default();
            let built = build_with_prepared(program, &edits, self.stl_sources, prepared, texts);
            // a DB compiled from its source only for the SCL naming it goes back
            // as the original after: an edit of it would not stay
            let put_back = built.puts_back(block);
            let source = built.source_of(block).filter(|_| !put_back);
            if program.entry(block).is_none() && source.is_none() {
                continue;
            }
            let key = (program.id().to_owned(), block.to_owned());
            self.before.insert(key, built.stale);
            found.push(Found {
                folder: program.id().to_owned(),
                kind,
                put_back,
                source,
                symbols: program.blocks_by_symbol(),
            });
        }
        let Found {
            folder,
            kind,
            put_back,
            source,
            symbols,
        } = one(found, block)?;
        let Some((file, text)) = source else {
            return Err(Failure::input(not_editable(block, put_back)));
        };
        Ok(Generated {
            folder,
            kind,
            file,
            text,
            symbols,
        })
    }

    /// What `text` as the edit of `block` would do: the copied blocks it would
    /// leave compiled against what it changes, and the build without it does
    /// not (`build` refuses without `--allow-stale-callers` because of this
    /// edit; those of the other edits in force are theirs), and the blocks a
    /// patch compiling only it would generate first. `generated` is the
    /// block's generated source, the edit's base.
    pub fn candidate(
        &mut self,
        generated: &Generated,
        block: &str,
        text: &str,
    ) -> Result<Candidate, Failure> {
        let id = &generated.folder;
        let key = (id.clone(), block.to_owned());
        let before = self.before.remove(&key);
        let mut edits = self.others(id, block);
        let stl_sources = self.stl_sources;
        let (program, prepared) = prepared_program(&self.project, &self.lifted, id)?;
        let texts = self.texts.entry(id.clone()).or_default();
        let before = match before {
            Some(before) => before,
            None => {
                build_with_prepared(program, &edits, stl_sources, prepared.clone(), texts).stale
            }
        };
        let candidate = sclbench_db::Edit {
            id: 0,
            folder: id.clone(),
            block: block.to_owned(),
            text: Some(text.to_owned()),
            base: generated.text.clone(),
            note: String::new(),
            at: String::new(),
        };
        edits.insert(block.to_owned(), candidate);
        let after = build_with_prepared(program, &edits, stl_sources, prepared, texts);
        let call_error = after.call_refusal_of(block);
        let first = after.generate_first(block);
        let stale = after
            .into_stale()
            .into_iter()
            .filter(|s| !before.contains(s));
        Ok(Candidate {
            stale: stale.collect(),
            first,
            call_error,
        })
    }

    /// Whether `text` as the edit of `block` names a parameter a called
    /// block, as this session builds, does not have.
    pub fn call_error(
        &mut self,
        generated: &Generated,
        block: &str,
        text: &str,
    ) -> Result<Option<String>, Failure> {
        let id = &generated.folder;
        let mut edits = self.others(id, block);
        edits.insert(
            block.to_owned(),
            sclbench_db::Edit {
                id: 0,
                folder: id.clone(),
                block: block.to_owned(),
                text: Some(text.to_owned()),
                base: generated.text.clone(),
                note: String::new(),
                at: String::new(),
            },
        );
        let stl_sources = self.stl_sources;
        let (program, prepared) = prepared_program(&self.project, &self.lifted, id)?;
        let texts = self.texts.entry(id.clone()).or_default();
        let after = build_with_prepared(program, &edits, stl_sources, prepared, texts);
        Ok(after.call_refusal_of(block))
    }
}

/// What a new text of a block does to the build, see [`Session::candidate`].
pub struct Candidate {
    pub stale: Vec<Stale>,
    /// What a patch compiling only the block generates first, in the order
    /// the build compiles them, and the instance DBs put back with them.
    pub first: GenerateOrder,
    /// The source names a parameter the called block, as this build
    /// compiles it, does not have.
    pub call_error: Option<String>,
}

/// The blocks a patch of one block generates first, and the put-back
/// instance DBs that compile with them, each in compile order.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct GenerateOrder {
    pub generate_first: Vec<String>,
    pub with_them: Vec<String>,
}

impl Built {
    /// [`patch::generate_first`] for a patch compiling only `block`, the
    /// blocks in the order of the build (an FB after the FBs it holds).
    pub(super) fn generate_first(&self, block: &str) -> GenerateOrder {
        let compiles = BTreeSet::from([block.to_owned()]);
        let first =
            patch::generate_first(&self.order, &self.regenerated, &self.put_back, &compiles);
        GenerateOrder {
            generate_first: self.in_order(|b| first.generated.contains(b)),
            with_them: self.in_order(|b| first.back.iter().any(|x| x == b)),
        }
    }

    fn in_order(&self, keep: impl Fn(&str) -> bool) -> Vec<String> {
        (self.order.iter())
            .filter(|i| keep(&i.block))
            .map(|i| i.block.clone())
            .collect()
    }
}

/// Why `block` has no source to edit: the build copies it, or compiles it
/// only for its users and puts the original back.
fn not_editable(block: &str, put_back: bool) -> String {
    match put_back {
        true => format!(
            "{block} compiles from its source only for the blocks naming it, and the import \
             puts the original back after (a DB another package made, an F-DB): an edit of it \
             would not reach the PLC"
        ),
        false => format!(
            "{block} is copied as the project holds it (the lifter refuses it, or it is not \
             SCL, an OB, a system block, a DB copied for its values): the build writes no \
             source of it to edit"
        ),
    }
}

/// `text` as a build writes it, LF line ends: a line too long for STEP 7
/// wrapped ([`wrap::crlf`]). An edit built is in the build in this form.
pub fn as_written(text: &str) -> String {
    wrap::crlf(text).replace("\r\n", "\n")
}

/// What the build in `dir` wrote for `block` (as [`generated`], without a
/// lift): the build's record names this `.sclb` and the same `proposed`,
/// `order.txt` gives the block a source of its own, and the file is as the
/// build wrote it. A build that took an edit holds the edit's text: the
/// caller takes the generated text from that edit's row. The build may be
/// older than the names: the next build says so (an edit made over another
/// generated text). `None` for a UDT the build copies: an unchanged one has a
/// generated source the build wrote nowhere, which [`Session::generated`]
/// gives (and refuses for a UDT copied for another reason).
pub fn from_build(
    path: &Path,
    dir: &Path,
    folder: Option<&str>,
    block: &str,
    proposed: bool,
) -> Result<Option<Generated>, Failure> {
    let path = &canonicalize(path).map_err(|e| io(path, e))?;
    let record = dir.join(RECORD);
    let text = fs::read_to_string(&record)
        .map_err(|e| Failure::input(format!("{}: {e}: not a build", record.display())))?;
    check_record(&text, path, proposed)
        .map_err(|why| Failure::input(format!("{}: {why}", dir.display())))?;
    let hashes = read_record(&text);
    let project = super::super::context::open(path, false)?;
    let mut found = Vec::new();
    for (plc, program) in plcs(&project) {
        if folder.is_some_and(|f| !program.id().eq_ignore_ascii_case(f)) {
            continue;
        }
        let kind = match program.entry(block) {
            Some(entry) => entry.kind,
            // written by the build, not a block of the folder: in its order
            None if block.starts_with("UDT") && written(dir, &plc, block) => BlockType::Udt,
            None => continue,
        };
        found.push((
            plc,
            program.id().to_owned(),
            kind,
            program.blocks_by_symbol(),
        ));
    }
    let (plc, folder, kind, symbols) = one(found, block)?;
    let order = dir.join(&plc).join(ORDER);
    let order = fs::read_to_string(&order).map_err(|e| io(&order, e))?;
    let Some((file, put_back)) = order_line(&order, block) else {
        return Err(Failure::input(format!(
            "{block}: not in {plc}/{ORDER} of {}: a build of another project or before the \
             block was there",
            dir.display()
        )));
    };
    let Some(file) = file.filter(|_| !put_back) else {
        if kind == BlockType::Udt && !put_back {
            return Ok(None);
        }
        return Err(Failure::input(not_editable(block, put_back)));
    };
    let at = dir.join(&plc).join(&file);
    let bytes = fs::read(&at).map_err(|e| io(&at, e))?;
    if hashes.get(&format!("{plc}/{file}")) != Some(&hash_of(&bytes)) {
        return Err(Failure::input(format!(
            "{}: not as the build wrote it (changed in place?): build again, or edit a copy",
            at.display()
        )));
    }
    Ok(Some(Generated {
        folder,
        kind,
        file,
        text: crate::text::read(&bytes).text,
        symbols,
    }))
}

/// Whether the build in `dir` compiles `block` from a source in folder `plc`.
fn written(dir: &Path, plc: &str, block: &str) -> bool {
    fs::read_to_string(dir.join(plc).join(ORDER))
        .is_ok_and(|order| order_line(&order, block).is_some_and(|(file, _)| file.is_some()))
}

/// Whether a build's record is of the `.sclb` at `path`, built with or
/// without the proposals as `proposed` asks.
fn check_record(text: &str, path: &Path, proposed: bool) -> Result<(), String> {
    let value = |key: &str| {
        text.lines()
            .take_while(|line| line.trim() != "[files]")
            .find_map(|line| line.strip_prefix(key)?.trim_start().strip_prefix("= "))
            .map(|v| v.trim().trim_matches('"').to_owned())
    };
    let built = value("project").unwrap_or_default();
    let same = canonicalize(Path::new(&built)).is_ok_and(|built| built == path);
    if !same {
        return Err(format!("built from {built}, not from {}", path.display()));
    }
    let was = value("proposed").is_some_and(|v| v == "true");
    match (was, proposed) {
        (true, false) => Err("built with --proposed: give --proposed too".to_owned()),
        (false, true) => Err("built without --proposed: leave --proposed out".to_owned()),
        _ => Ok(()),
    }
}

/// The block's line of an `order.txt`: its file when it compiles from its
/// own source (none for a copy, a library block, a generated source), and
/// whether its original goes back after. The last line of the block: an FB
/// in a cycle compiles first from a stub of its declarations (`_decl.scl`,
/// the lifted block's, which an edit does not change), its own source later.
fn order_line(order: &str, block: &str) -> Option<(Option<String>, bool)> {
    order.lines().rev().find_map(|line| {
        let mut words = line.split('\t').map(str::trim);
        if words.next()? != block {
            return None;
        }
        let how = words.next()?;
        let back = words.next() == Some(PUT_BACK);
        let source = ![COPY, LIBRARY, REGENERATE].contains(&how);
        Some((source.then(|| how.to_owned()), back))
    })
}

/// Prepared program `id` with the lifted blocks its preparation read; a
/// folder that was not prepared is the same missing-folder error as one the
/// project does not hold.
fn prepared_program<'a>(
    project: &'a ProjectView,
    lifted: &BTreeMap<String, PreparedLifted>,
    id: &str,
) -> Result<(&'a ProgramView, PreparedLifted), Failure> {
    let missing = || Failure::input(format!("folder {id} not found"));
    let program = (project.programs.iter())
        .find(|p| p.id() == id)
        .ok_or_else(missing)?;
    let prepared = lifted.get(id).cloned().ok_or_else(missing)?;
    Ok((program, prepared))
}

/// The one item found, or why not one.
fn one<T>(mut found: Vec<T>, block: &str) -> Result<T, Failure> {
    match (found.pop(), found.is_empty()) {
        (None, _) => Err(Failure::input(format!("{block}: no such block"))),
        (Some(item), true) => Ok(item),
        (Some(_), false) => Err(Failure::input(format!(
            "{block} is in several block folders: give --folder"
        ))),
    }
}

/// What `--target tia` wrote for one program.
pub(super) struct TiaBuild {
    /// Files under the program's folder, already encoded.
    pub(super) files: BTreeMap<String, Vec<u8>>,
    pub(super) report: Vec<String>,
    /// Blocks written as files.
    pub(super) written: usize,
    /// Blocks named `not written` in `tia-notes.txt`.
    pub(super) not_written: usize,
    /// Written blocks with another note in `tia-notes.txt`.
    pub(super) noted: usize,
}

fn protected_siemens(block: &sclbench_s7p::Block) -> bool {
    code_subblock(block).is_some_and(|code| code.attributes & 0x40 != 0)
        && crate::project::core::blocks::siemens_author(block)
}

fn failsafe_reason(block: &sclbench_s7p::Block) -> String {
    format!(
        "failsafe block (header language {}): make it again in STEP 7 Safety",
        block.language.code()
    )
}

/// A Siemens communication library block calling one of SFC 131-134
/// (the T_SEND family): TIA has its own blocks and refuses this text.
fn comm_library(
    block: &sclbench_s7p::Block,
    text: &str,
    symbols: &BTreeMap<String, String>,
) -> bool {
    crate::project::core::blocks::field(&block.family).eq_ignore_ascii_case("COMM")
        && crate::project::core::blocks::siemens_author(block)
        && named_blocks(text, symbols)
            .iter()
            .any(|name| matches!(name.as_str(), "SFC131" | "SFC132" | "SFC133" | "SFC134"))
}

const COMM_REASON: &str = "Siemens communication library block calling SFC 131-134 \
                           (FAMILY COMM, AUTHOR SIMATIC): TIA has its own";

fn standard_set(block: &sclbench_s7p::Block) -> bool {
    code_subblock(block).is_some_and(|code| code.attributes & 0x02 != 0)
}

/// The formal names of every written FC, in the order its written interface
/// declares them, by block name and quoted block symbol.
fn written_fc_formals(
    names: &[String],
    program: &ProgramView,
    selection: &crate::project::stl::Selection<'_>,
    lifted: &BTreeMap<String, LiftedBlock>,
) -> BTreeMap<String, Vec<String>> {
    let mut out = BTreeMap::new();
    for name in names {
        if target_kind(name, program) != Some(BlockType::Fc) {
            continue;
        }
        let Some(block) = program.block(name) else {
            continue;
        };
        if protected_siemens(block) {
            continue;
        }
        let formals: Option<Vec<String>> = if let Some(block) = lifted.get(name) {
            Some(
                block
                    .inputs
                    .iter()
                    .chain(block.outputs.iter())
                    .chain(block.in_outs.iter())
                    .map(|decl| decl.name.clone())
                    .collect(),
            )
        } else {
            code_subblock(block).map(|code| {
                selection
                    .interface(block, code)
                    .declarations()
                    .iter()
                    .filter(|decl| {
                        matches!(
                            decl.section,
                            sclbench_mc7::Section::In
                                | sclbench_mc7::Section::Out
                                | sclbench_mc7::Section::InOut
                        )
                    })
                    .map(|decl| decl.name.clone())
                    .collect()
            })
        };
        let Some(formals) = formals else {
            continue;
        };
        out.insert(name.clone(), formals.clone());
        if let Some(entry) = program.entries().find(|entry| entry.name == *name)
            && let Some(symbol) = program.block_symbol(entry)
        {
            let quoted = if symbol.starts_with('"') {
                symbol
            } else {
                format!("\"{symbol}\"")
            };
            out.entry(quoted).or_insert(formals);
        }
    }
    out
}

/// Write the TIA sources of one program: all its FCs, FBs, OBs, DBs and
/// UDTs (and the UDTs the build synthesized), never SFCs or SFBs. A block
/// whose source cannot be rendered is not written as a placeholder.
pub(super) fn tia_build(
    plc: &str,
    project: Option<&sclbench_s7p::Project>,
    program: &ProgramView,
    built: &Built,
    lifted: &BTreeMap<String, LiftedBlock>,
) -> Result<TiaBuild, Failure> {
    let selection = program.selection();
    let symbols = program.blocks_by_symbol();
    let mut names = Vec::new();
    let mut seen = BTreeSet::new();
    for block in built.tia_order_names() {
        if target_kind(&block, program).is_some() && seen.insert(block.clone()) {
            names.push(block);
        }
    }
    for entry in program.entries() {
        if target_kind(&entry.name, program).is_some() && seen.insert(entry.name.clone()) {
            names.push(entry.name.clone());
        }
    }
    let callees = written_fc_formals(&names, program, &selection, lifted);

    let mut texts: BTreeMap<String, (String, String)> = BTreeMap::new();
    let mut notes: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut left_out: Vec<(String, String)> = Vec::new();
    let mut left_out_reason: BTreeMap<String, String> = BTreeMap::new();
    let mut report = Vec::new();
    let mut not_written = 0usize;
    let mut failsafe_left_out = 0usize;
    let push_note = |notes: &mut BTreeMap<String, Vec<String>>, block: &str, text: String| {
        let list = notes.entry(block.to_owned()).or_default();
        if !list.contains(&text) {
            list.push(text);
        }
    };
    for name in &names {
        let block = program.block(name);
        if let Some(block) = block
            && crate::project::core::blocks::failsafe_language(block)
        {
            failsafe_left_out += 1;
            let reason = failsafe_reason(block);
            left_out_reason.insert(name.clone(), reason.clone());
            left_out.push((name.clone(), reason));
            not_written += 1;
            continue;
        }
        if block.is_some_and(protected_siemens) {
            push_note(
                &mut notes,
                name,
                "not written: protected Siemens block, take it from TIA's library".to_owned(),
            );
            not_written += 1;
            continue;
        }
        let kind = target_kind(name, program).expect("target block kind");
        let rendered: Result<(String, String, Vec<String>), String> = match kind {
            BlockType::Fc | BlockType::Fb | BlockType::Ob => {
                if let Some(block) = lifted.get(name) {
                    let (text, notes) = block.tia_text_with(&callees);
                    if text.trim().is_empty() {
                        Err("source cannot be written: the SCL source is empty".to_owned())
                    } else {
                        Ok((format!("{name}.scl"), text, notes))
                    }
                } else {
                    match program.tia_stl_source_in(&selection, name) {
                        Ok(StlSource { text, notes }) if !text.trim().is_empty() => {
                            Ok((format!("{name}.awl"), text, notes))
                        }
                        Ok(_) => {
                            Err("source cannot be written: the STL source is empty".to_owned())
                        }
                        Err(why) => Err(format!("STL source cannot be written: {why}")),
                    }
                }
            }
            BlockType::Db => data_text(program, built, name, false)
                .map(|text| (format!("{name}.db"), text, Vec::new())),
            BlockType::Udt => data_text(program, built, name, true)
                .map(|text| (format!("{name}.udt"), text, Vec::new())),
            _ => continue,
        };
        match rendered {
            Ok((filename, text, mut block_notes)) => {
                if block.is_some_and(|b| comm_library(b, &text, &symbols)) {
                    left_out_reason.insert(name.clone(), COMM_REASON.to_owned());
                    left_out.push((name.clone(), COMM_REASON.to_owned()));
                    not_written += 1;
                    continue;
                }
                if block.is_some_and(standard_set) {
                    block_notes.push("STANDARD attribute set".to_owned());
                }
                note_rounded_reals(&text, &mut block_notes);
                texts.insert(name.clone(), (filename, text));
                for note in block_notes {
                    push_note(&mut notes, name, note);
                }
            }
            Err(why) => {
                push_note(&mut notes, name, format!("not written: {why}"));
                not_written += 1;
            }
        }
    }

    // An instance DB whose FB is not written is silently accepted by TIA
    // without its FB and loses all start values: omit it too.
    let dropped_dbs: Vec<String> = texts
        .keys()
        .filter_map(|name| {
            let db = name.strip_prefix("DB")?.parse::<u16>().ok()?;
            let fb = program.instance_fb(db)?;
            let fb_name = format!("FB{fb}");
            (!texts.contains_key(&fb_name)).then(|| name.clone())
        })
        .collect();
    for name in dropped_dbs {
        texts.remove(&name);
        notes.remove(&name);
        push_note(
            &mut notes,
            &name,
            "not written: its FB is not written".to_owned(),
        );
        not_written += 1;
    }

    let mut needs: BTreeMap<String, BTreeSet<String>> = texts
        .iter()
        .map(|(block, (_, text))| (block.clone(), named_blocks(text, &symbols)))
        .collect();
    let tia_symbols = super::declared::tia_symbols::TiaSymbols::of(program);
    tia_symbols.rewrite(&mut texts);
    let db_names_note = super::declared::tia_names::rewrite(&mut texts)
        .map_err(|why| Failure::input(format!("TIA DB names: {why}")))?;
    push_note(&mut notes, "tia-db-names", db_names_note);
    super::declared::tia_access::add(&mut texts);
    let inputs: Vec<Input> = texts
        .iter()
        .map(|(block, (file, _))| Input {
            block: block.clone(),
            file: Some(file.clone()),
            needs: needs.remove(block).unwrap_or_default(),
        })
        .collect();
    let (ordered, _cycles) = compile_order(&inputs);
    let ordered_names: Vec<String> = ordered.iter().map(|input| input.block.clone()).collect();

    // A user's own block that names a left-out block stays in the order, but
    // its note names what it cannot find.
    for input in &ordered {
        let missing: Vec<String> = input
            .needs
            .iter()
            .filter_map(|need| {
                left_out_reason
                    .get(need)
                    .map(|reason| format!("{need} ({reason})"))
            })
            .collect();
        if !missing.is_empty() {
            push_note(
                &mut notes,
                &input.block,
                format!("missing left-out {}", missing.join(", ")),
            );
        }
    }

    let mut files = BTreeMap::new();
    for name in &ordered_names {
        let (file, text) = &texts[name];
        add_file(&mut files, &mut report, plc, file, text);
    }
    let mut order_text = String::new();
    for input in &ordered {
        order_text.push_str(&format!(
            "{}\t{}\n",
            input.block,
            input.file.as_deref().unwrap_or_default()
        ));
    }
    add_file(&mut files, &mut report, plc, "tia-order.txt", &order_text);

    let mut graphic = String::new();
    let mut graphic_lad = 0usize;
    let mut graphic_fbd = 0usize;
    for name in &ordered_names {
        let Some(block) = program.block(name) else {
            continue;
        };
        if !matches!(block.kind, BlockType::Fc | BlockType::Fb | BlockType::Ob) {
            continue;
        }
        let language = match block.language {
            Language::Lad => "LAD",
            Language::Fbd => "FBD",
            _ => continue,
        };
        graphic.push_str(&format!("{name}\t{language}\n"));
        if language == "LAD" {
            graphic_lad += 1;
        } else {
            graphic_fbd += 1;
        }
    }
    if !graphic.is_empty() {
        add_file(&mut files, &mut report, plc, "tia-graphic.txt", &graphic);
        report.push(format!(
            "tia-graphic\t{plc}\t{} LAD/FBD blocks: {graphic_lad} LAD, {graphic_fbd} FBD",
            graphic_lad + graphic_fbd
        ));
    }

    if !left_out.is_empty() {
        let mut left_out_text = String::new();
        for (name, reason) in &left_out {
            left_out_text.push_str(&format!("{name}\t{reason}\n"));
        }
        add_file(
            &mut files,
            &mut report,
            plc,
            "tia-left-out.txt",
            &left_out_text,
        );
    }

    let tag_table = tia_tags_table(plc, &program.sdf_rows());
    let tag_names: BTreeSet<String> = tag_table
        .tags
        .iter()
        .map(|tag| tag.name.to_ascii_uppercase())
        .collect();
    if let Some(text) = tag_table.text() {
        files.insert(format!("{plc}/tia-tags.txt"), text.into_bytes());
    }
    for (name, reason) in tag_table.notes {
        push_note(&mut notes, &name, reason);
    }
    if let Some(line) = tag_table.report {
        report.push(line);
    }

    let block_names = tia_block_names(plc, program, &ordered_names, &tag_names);
    if let Some(text) = block_names.text() {
        // UTF-8 as tia-tags.txt: `tia create` reads both.
        files.insert(format!("{plc}/tia-block-names.txt"), text.into_bytes());
    }
    for (name, reason) in block_names.notes {
        push_note(&mut notes, &name, reason);
    }
    if let Some(line) = block_names.report {
        report.push(line);
    }

    if let Some(project) = project {
        match project.cpu_device(program.id()) {
            Ok(Ok(device)) => {
                add_file(
                    &mut files,
                    &mut report,
                    plc,
                    "tia-device.txt",
                    &format!("{device}\n"),
                );
            }
            Ok(Err(why)) => {
                push_note(&mut notes, "device", format!("no tia-device.txt: {why}"));
            }
            Err(why) => {
                push_note(&mut notes, "device", format!("no tia-device.txt: {why}"));
            }
        }
    }

    let mut note_text = String::new();
    let mut noted = 0usize;
    for name in &ordered_names {
        if let Some(reasons) = notes.get(name) {
            noted += 1;
            let joined: Vec<&str> = reasons.iter().map(String::as_str).collect();
            note_text.push_str(&format!("{name}\t{}\n", joined.join("; ")));
        }
    }
    for (name, reasons) in &notes {
        if texts.contains_key(name) {
            continue;
        }
        let joined: Vec<&str> = reasons.iter().map(String::as_str).collect();
        note_text.push_str(&format!("{name}\t{}\n", joined.join("; ")));
    }
    add_file(&mut files, &mut report, plc, "tia-notes.txt", &note_text);

    let written = ordered_names.len();
    report.insert(
        0,
        format!("tia\t{plc}\t{written} written, {not_written} not written, {noted} noted"),
    );
    if failsafe_left_out > 0 {
        report.push(format!(
            "{failsafe_left_out} failsafe blocks left out: make them again in STEP 7 Safety; list and print them with `sclbench project failsafe`"
        ));
    }
    Ok(TiaBuild {
        files,
        report,
        written,
        not_written,
        noted,
    })
}

/// The TIA block name limit: at most this many characters.
const TIA_BLOCK_NAME_LIMIT: usize = 125;

/// What one program's block symbols give for `tia-block-names.txt`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
struct TiaBlockNames {
    entries: Vec<(String, String)>,
    notes: Vec<(String, String)>,
    report: Option<String>,
    /// At least one block of the build has a symbol, so the file is written.
    present: bool,
}

impl TiaBlockNames {
    fn text(&self) -> Option<String> {
        if !self.present {
            return None;
        }
        let mut text = String::new();
        for (block, name) in &self.entries {
            text.push_str(&format!("{block}\t{name}\n"));
        }
        Some(text)
    }
}

/// The symbol name of every written OB, FC, FB and DB that has one: the
/// name `tia create` gives the block in TIA Portal. A name TIA would refuse
/// or that would collide with another block or tag is left out with a note;
/// the block keeps its number name then.
fn tia_block_names(
    plc: &str,
    program: &ProgramView,
    written: &[String],
    tag_names: &BTreeSet<String>,
) -> TiaBlockNames {
    let mut out = TiaBlockNames::default();
    let number_names: BTreeSet<String> = written
        .iter()
        .map(|name| name.to_ascii_uppercase())
        .collect();
    let mut candidates: Vec<(String, String)> = Vec::new();
    for block in written {
        let kind = target_kind(block, program);
        if !matches!(
            kind,
            Some(BlockType::Ob | BlockType::Fc | BlockType::Fb | BlockType::Db)
        ) {
            continue;
        }
        let Some(entry) = program.entry(block) else {
            continue;
        };
        let Some(symbol) = program.block_symbol(entry) else {
            continue;
        };
        out.present = true;
        let name = symbol.trim();
        let reason = if name.is_empty() {
            Some("empty name".to_owned())
        } else if name.chars().count() > TIA_BLOCK_NAME_LIMIT {
            Some(format!(
                "name is {} characters (TIA limit {TIA_BLOCK_NAME_LIMIT})",
                name.chars().count()
            ))
        } else if name.chars().any(|c| c.is_control() || c == '"') {
            Some("name has a control character or a quote".to_owned())
        } else if number_names.contains(&name.to_ascii_uppercase()) {
            Some(format!("{name} is a block number name of the build"))
        } else if tag_names.contains(&name.to_ascii_uppercase()) {
            Some(format!("{name} is a tag in tia-tags.txt"))
        } else {
            None
        };
        match reason {
            Some(why) => out
                .notes
                .push((block.clone(), format!("tia-block-names: {why}"))),
            None => candidates.push((block.clone(), name.to_owned())),
        }
    }
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for (_, name) in &candidates {
        *counts.entry(name.to_ascii_uppercase()).or_default() += 1;
    }
    let mut named = 0usize;
    for (block, name) in candidates {
        if counts[&name.to_ascii_uppercase()] > 1 {
            out.notes.push((
                block,
                format!("tia-block-names: {name} is the name of another block"),
            ));
            continue;
        }
        out.entries.push((block, name));
        named += 1;
    }
    if out.present {
        let left_out = out.notes.len();
        out.report = Some(format!(
            "tia-block-names\t{plc}\t{named} named, {left_out} left out"
        ));
    }
    out
}

fn target_kind(name: &str, program: &ProgramView) -> Option<BlockType> {
    if let Some(entry) = program.entries().find(|entry| entry.name == name) {
        return matches!(
            entry.kind,
            BlockType::Fc | BlockType::Fb | BlockType::Ob | BlockType::Db | BlockType::Udt
        )
        .then_some(entry.kind);
    }
    let kind = if name.starts_with("UDT") {
        BlockType::Udt
    } else if name.starts_with("FC") {
        BlockType::Fc
    } else if name.starts_with("FB") {
        BlockType::Fb
    } else if name.starts_with("DB") {
        BlockType::Db
    } else if name.starts_with("OB") {
        BlockType::Ob
    } else {
        return None;
    };
    Some(kind)
}

/// A DB's or UDT's source: the build's written source or the project's own
/// text. `Err` is why it cannot be rendered; no placeholder is written.
fn data_text(
    program: &ProgramView,
    built: &Built,
    name: &str,
    udt: bool,
) -> Result<String, String> {
    if let Some((_file, text)) = built.source_of(name)
        && !text.trim().is_empty()
    {
        return Ok(text);
    }
    if !udt && let Some(why) = program.db_declaration_error(name) {
        return Err(format!("source cannot be written: {why}"));
    }
    if udt
        && let Some(block) = program.block(name)
        && let Some(text) = crate::project::core::subblocks::udt_declaration_text_subblock(block)
        && crate::text::stored_text(&text.code).trim().is_empty()
    {
        return Err("source cannot be written: the UDT declaration is empty".to_owned());
    }
    match program.stl(name) {
        Ok(parts) => {
            let text = if parts.code.is_empty() {
                parts.declarations
            } else {
                format!("{}\n{}", parts.declarations, parts.code)
            };
            if text.trim().is_empty() {
                Err("source cannot be written: the source is empty".to_owned())
            } else {
                Ok(text)
            }
        }
        Err(why) => Err(format!("source cannot be written: {why}")),
    }
}

pub(super) fn note_rounded_reals(text: &str, notes: &mut Vec<String>) {
    let mut found = Vec::new();
    let mut in_block_comment = false;
    for (idx, raw_line) in text.lines().enumerate() {
        let lineno = idx + 1;
        let line = strip_comments(raw_line, &mut in_block_comment);
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let path_for_line = || {
            if let Some((lhs, _)) = trimmed.split_once(":=") {
                let lhs = lhs.trim();
                let lhs = lhs.split_once(':').map_or(lhs, |(name, _)| name.trim());
                if !lhs.is_empty() {
                    return lhs.to_owned();
                }
            }
            format!("line {lineno}")
        };
        for lit in real_literals(&line) {
            if real_changes_at_7_digits(&lit) {
                found.push((path_for_line(), lit));
            }
        }
    }
    const LIMIT: usize = 5;
    for (path, lit) in found.iter().take(LIMIT) {
        notes.push(format!("REAL rounded by TIA: {path} {lit}"));
    }
    if found.len() > LIMIT {
        notes.push(format!(
            "REAL rounded by TIA: and {} more",
            found.len() - LIMIT
        ));
    }
}

fn strip_comments(line: &str, in_block_comment: &mut bool) -> String {
    let mut out = String::with_capacity(line.len());
    let bytes = line.as_bytes();
    let mut i = 0;
    let mut in_single = false;
    let mut in_double = false;
    while i < bytes.len() {
        if *in_block_comment {
            if i + 1 < bytes.len() && bytes[i] == b'*' && bytes[i + 1] == b')' {
                *in_block_comment = false;
                i += 2;
            } else {
                i += 1;
            }
            continue;
        }
        if !in_single && !in_double {
            if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'/' {
                break;
            }
            if i + 1 < bytes.len() && bytes[i] == b'(' && bytes[i + 1] == b'*' {
                *in_block_comment = true;
                i += 2;
                continue;
            }
        }
        let ch = line[i..].chars().next().unwrap();
        let len = ch.len_utf8();
        if ch == '\'' && !in_double {
            in_single = !in_single;
            out.push(' ');
        } else if ch == '"' && !in_single {
            in_double = !in_double;
            out.push(' ');
        } else if in_single || in_double {
            out.push(' ');
        } else {
            out.push(ch);
        }
        i += len;
    }
    out
}

fn real_literals(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let bytes = line.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let sign_start = if matches!(bytes[i], b'-' | b'+') {
            let prev_ok = i == 0
                || !matches!(
                    bytes[i - 1],
                    b'0'..=b'9' | b'a'..=b'z' | b'A'..=b'Z' | b'_' | b')' | b']' | b'.'
                );
            prev_ok && i + 1 < bytes.len() && bytes[i + 1].is_ascii_digit()
        } else {
            false
        };
        let is_start = sign_start
            || (bytes[i].is_ascii_digit()
                && (i == 0
                    || !matches!(
                        bytes[i - 1],
                        b'a'..=b'z' | b'A'..=b'Z' | b'_' | b'#' | b'.'
                    )));
        if !is_start {
            i += 1;
            continue;
        }
        let start = i;
        if sign_start {
            i += 1;
        }
        let mut int_digits = 0usize;
        while i < bytes.len() && bytes[i].is_ascii_digit() {
            int_digits += 1;
            i += 1;
        }
        if i >= bytes.len()
            || bytes[i] != b'.'
            || i + 1 >= bytes.len()
            || !bytes[i + 1].is_ascii_digit()
        {
            continue;
        }
        i += 1; // skip '.'
        let mut frac_digits = 0usize;
        while i < bytes.len() && bytes[i].is_ascii_digit() {
            frac_digits += 1;
            i += 1;
        }
        let mut has_exp = false;
        if i < bytes.len() && matches!(bytes[i], b'e' | b'E') {
            let exp_start = i;
            let mut j = i + 1;
            if j < bytes.len() && matches!(bytes[j], b'+' | b'-') {
                j += 1;
            }
            let mut exp_digits = 0usize;
            while j < bytes.len() && bytes[j].is_ascii_digit() {
                exp_digits += 1;
                j += 1;
            }
            if exp_digits > 0 {
                has_exp = true;
                i = j;
            } else {
                i = exp_start;
            }
        }
        let after_ok =
            i == bytes.len() || !matches!(bytes[i], b'a'..=b'z' | b'A'..=b'Z' | b'_' | b'0'..=b'9');
        if after_ok && (has_exp || int_digits + frac_digits >= 7) {
            out.push(line[start..i].to_owned());
        }
    }
    out
}

fn real_changes_at_7_digits(literal: &str) -> bool {
    let Ok(value) = literal.parse::<f32>() else {
        return false;
    };
    if !value.is_finite() || value == 0.0 {
        return false;
    }
    let rounded = format!("{value:.6e}");
    let Ok(parsed) = rounded.parse::<f32>() else {
        return false;
    };
    value.to_bits() != parsed.to_bits()
}

fn add_file(
    files: &mut BTreeMap<String, Vec<u8>>,
    report: &mut Vec<String>,
    plc: &str,
    file: &str,
    text: &str,
) {
    let (bytes, missing) = super::tia_file_bytes(text);
    if missing > 0 {
        report.push(format!(
            "warning\t{plc}/{file}\t{missing} characters neither cp1252 nor cp1251 has, written as ?"
        ));
    }
    files.insert(format!("{plc}/{file}"), bytes);
}

use crate::symbols::TableRow;

/// One row of `tia-tags.txt`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TiaTag {
    name: String,
    data_type: String,
    address: String,
    comment: String,
}

/// What one program's symbol rows give for the TIA tag table.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct TiaTagTable {
    pub(crate) tags: Vec<TiaTag>,
    pub(crate) notes: Vec<(String, String)>,
    pub(crate) report: Option<String>,
}

impl TiaTagTable {
    pub(crate) fn text(&self) -> Option<String> {
        if self.tags.is_empty() {
            return None;
        }
        let mut text = String::new();
        for tag in &self.tags {
            text.push_str(&format!(
                "{}\t{}\t{}\t{}\n",
                tag.name, tag.data_type, tag.address, tag.comment
            ));
        }
        Some(text)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TagWidth {
    Bit,
    Byte,
    Word,
    Dword,
    Number,
}

enum ParsedTagAddress {
    Tag {
        key: String,
        area: &'static str,
        width: TagWidth,
    },
    Peripheral {
        key: String,
    },
    Block(&'static str),
    Unknown,
}

fn parse_tag_address(text: &str) -> ParsedTagAddress {
    let compact: String = text
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        .to_ascii_uppercase();
    let compact = compact.trim_start_matches('%');
    let Some(digits) = compact.find(|c: char| c.is_ascii_digit()) else {
        return ParsedTagAddress::Unknown;
    };
    let (letters, rest) = compact.split_at(digits);
    let block = match letters {
        "FB" => Some("FB"),
        "FC" => Some("FC"),
        "DB" => Some("DB"),
        "UDT" => Some("UDT"),
        "SFC" => Some("SFC"),
        "SFB" => Some("SFB"),
        "OB" => Some("OB"),
        "VAT" => Some("VAT"),
        _ => None,
    };
    if let Some(kind) = block {
        if rest.chars().all(|c| c.is_ascii_digit()) {
            return ParsedTagAddress::Block(kind);
        }
        return ParsedTagAddress::Unknown;
    }
    let (area, canonical_area, width, peripheral) = match letters {
        "I" | "E" | "IX" | "EX" => ("I", "I", TagWidth::Bit, false),
        "Q" | "A" | "QX" | "AX" => ("Q", "Q", TagWidth::Bit, false),
        "M" | "MX" => ("M", "M", TagWidth::Bit, false),
        "IB" | "EB" => ("IB", "I", TagWidth::Byte, false),
        "IW" | "EW" => ("IW", "I", TagWidth::Word, false),
        "ID" | "ED" => ("ID", "I", TagWidth::Dword, false),
        "QB" | "AB" => ("QB", "Q", TagWidth::Byte, false),
        "QW" | "AW" => ("QW", "Q", TagWidth::Word, false),
        "QD" | "AD" => ("QD", "Q", TagWidth::Dword, false),
        "MB" => ("MB", "M", TagWidth::Byte, false),
        "MW" => ("MW", "M", TagWidth::Word, false),
        "MD" => ("MD", "M", TagWidth::Dword, false),
        "PIB" | "PEB" => ("PIB", "PI", TagWidth::Byte, true),
        "PIW" | "PEW" => ("PIW", "PI", TagWidth::Word, true),
        "PID" | "PED" => ("PID", "PI", TagWidth::Dword, true),
        "PQB" | "PAB" => ("PQB", "PQ", TagWidth::Byte, true),
        "PQW" | "PAW" => ("PQW", "PQ", TagWidth::Word, true),
        "PQD" | "PAD" => ("PQD", "PQ", TagWidth::Dword, true),
        "T" => ("T", "T", TagWidth::Number, false),
        "C" | "Z" => ("C", "C", TagWidth::Number, false),
        _ => return ParsedTagAddress::Unknown,
    };
    let rest = rest.replace(',', ".");
    let key = match width {
        TagWidth::Bit => {
            let Some((byte, bit)) = rest.split_once('.') else {
                return ParsedTagAddress::Unknown;
            };
            let Ok(byte) = byte.parse::<u16>() else {
                return ParsedTagAddress::Unknown;
            };
            let Ok(bit) = bit.parse::<u8>() else {
                return ParsedTagAddress::Unknown;
            };
            if bit > 7 {
                return ParsedTagAddress::Unknown;
            }
            format!("{canonical_area} {byte}.{bit}")
        }
        _ => {
            if rest.contains('.') {
                return ParsedTagAddress::Unknown;
            }
            let Ok(number) = rest.parse::<u16>() else {
                return ParsedTagAddress::Unknown;
            };
            format!("{area} {number}")
        }
    };
    if peripheral {
        ParsedTagAddress::Peripheral { key }
    } else {
        ParsedTagAddress::Tag { key, area, width }
    }
}

fn tia_type(row_type: &str, width: TagWidth, area: &str) -> Option<(&'static str, bool)> {
    let upper = row_type.trim().to_ascii_uppercase().replace(' ', "_");
    let tia = match upper.as_str() {
        "BOOL" => "Bool",
        "BYTE" => "Byte",
        "WORD" => "Word",
        "DWORD" => "DWord",
        "INT" => "Int",
        "DINT" => "DInt",
        "REAL" => "Real",
        "S5TIME" => "S5Time",
        "TIME" => "Time",
        "DATE" => "Date",
        "TOD" | "TIME_OF_DAY" => "Time_Of_Day",
        "DT" | "DATE_AND_TIME" => "Date_And_Time",
        "CHAR" => "Char",
        "TIMER" => "Timer",
        "COUNTER" => "Counter",
        // types only an S7-1500 has: such tags come from a memory card
        "SINT" => "SInt",
        "USINT" => "USInt",
        "UINT" => "UInt",
        "WCHAR" => "WChar",
        "UDINT" => "UDInt",
        "LREAL" => "LReal",
        "LINT" => "LInt",
        "ULINT" => "ULInt",
        "LWORD" => "LWord",
        "LTIME" => "LTime",
        _ => return None,
    };
    let fits = match width {
        // a 64-bit tag is written at its first bit: `%M24.0` of type LReal (accepted by TIA V18)
        TagWidth::Bit => matches!(
            upper.as_str(),
            "BOOL" | "LREAL" | "LINT" | "ULINT" | "LWORD" | "LTIME"
        ),
        TagWidth::Byte => matches!(upper.as_str(), "BYTE" | "CHAR" | "SINT" | "USINT"),
        TagWidth::Word => matches!(
            upper.as_str(),
            "WORD" | "INT" | "S5TIME" | "DATE" | "UINT" | "WCHAR"
        ),
        TagWidth::Dword => matches!(
            upper.as_str(),
            "DWORD" | "DINT" | "REAL" | "TIME" | "TOD" | "TIME_OF_DAY" | "UDINT"
        ),
        TagWidth::Number => {
            (area == "T" && upper == "TIMER") || (area == "C" && upper == "COUNTER")
        }
    };
    Some((tia, fits))
}

fn tia_address(canonical: &str) -> String {
    let (area, rest) = canonical.split_once(' ').unwrap_or((canonical, ""));
    format!("%{area}{rest}")
}

fn clean_tag_comment(comment: &str) -> String {
    comment.replace(['\t', '\r', '\n'], " ").trim().to_owned()
}

/// Build the tags from the same rows `Symbols.sdf` holds.
pub(crate) fn tia_tags_table(plc: &str, rows: &[TableRow]) -> TiaTagTable {
    let mut out = TiaTagTable::default();
    if rows.is_empty() {
        return out;
    }
    let mut seen_name: BTreeMap<String, String> = BTreeMap::new();
    let mut seen_address: BTreeMap<String, String> = BTreeMap::new();
    let mut non_tag: BTreeMap<&'static str, usize> = BTreeMap::new();
    let mut peripheral = 0usize;
    let mut left_out_non_tag = 0usize;
    for row in rows {
        let name = row.name.trim();
        let raw_address = row.address.trim();
        if name.is_empty() {
            let shown = raw_address.split_whitespace().collect::<Vec<_>>().join(" ");
            out.notes.push((
                "tia-tags".to_owned(),
                format!("symbol with an empty name at {shown} left out"),
            ));
            continue;
        }
        if name.contains('"') {
            out.notes.push((
                name.to_owned(),
                format!("tia-tags: tag name {name} contains a double quote; left out"),
            ));
            continue;
        }
        let (key, area, width) = match parse_tag_address(raw_address) {
            ParsedTagAddress::Block(kind) => {
                *non_tag.entry(kind).or_default() += 1;
                left_out_non_tag += 1;
                continue;
            }
            ParsedTagAddress::Peripheral { key } => {
                peripheral += 1;
                out.notes.push((
                    name.to_owned(),
                    format!(
                        "tia-tags: peripheral symbol {name} at {key} left out: TIA tags have no :P"
                    ),
                ));
                continue;
            }
            ParsedTagAddress::Unknown => {
                out.notes.push((
                    name.to_owned(),
                    format!("tia-tags: address {raw_address} is not a tag address"),
                ));
                continue;
            }
            ParsedTagAddress::Tag { key, area, width } => (key, area, width),
        };
        let Some((tia_type, fits)) = tia_type(row.data_type.trim(), width, area) else {
            out.notes.push((
                name.to_owned(),
                format!(
                    "tia-tags: type {} is not a TIA tag type for {key}",
                    row.data_type.trim()
                ),
            ));
            continue;
        };
        if !fits {
            out.notes.push((
                name.to_owned(),
                format!(
                    "tia-tags: type {} is not taken at {key}",
                    row.data_type.trim()
                ),
            ));
            continue;
        }
        let address = tia_address(&key);
        let name_key = name.to_ascii_lowercase();
        if let Some(first) = seen_name.get(&name_key) {
            out.notes.push((
                name.to_owned(),
                format!("tia-tags: duplicate tag name {name} at {address} (also {first})"),
            ));
            continue;
        }
        if let Some(first) = seen_address.get(&address) {
            out.notes.push((
                name.to_owned(),
                format!("tia-tags: duplicate tag address {address} (also {first})"),
            ));
            continue;
        }
        seen_name.insert(name_key, format!("{name} at {address}"));
        seen_address.insert(address.clone(), name.to_owned());
        out.tags.push(TiaTag {
            name: name.to_owned(),
            data_type: tia_type.to_owned(),
            address,
            comment: clean_tag_comment(&row.comment),
        });
    }
    if peripheral > 0 {
        out.notes.push((
            "tia-tags".to_owned(),
            format!("{peripheral} peripheral symbols left out: TIA tags have no :P"),
        ));
    }
    if left_out_non_tag > 0 {
        let mut parts = Vec::new();
        for kind in ["FB", "FC", "DB", "UDT", "SFC", "SFB", "OB", "VAT"] {
            if let Some(count) = non_tag.get(kind) {
                parts.push(format!("{kind} {count}"));
            }
        }
        out.notes.push((
            "tia-tags".to_owned(),
            format!(
                "{left_out_non_tag} non-tag symbols left out: {}",
                parts.join(", ")
            ),
        ));
    }
    out.report = Some(format!(
        "tia-tags\t{plc}\t{} tags, {left_out_non_tag} non-tag symbols left out, {peripheral} peripheral symbols left out",
        out.tags.len()
    ));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::build::{declared::Stale, stale_refusal, tests::blocks};
    use crate::project::names::Names;
    use crate::project::view::{Language, ProgramView};

    #[test]
    fn an_order_line_gives_the_blocks_own_source() {
        let order = "SFB4\tlibrary\r\nUDT3\tudt3.awl\r\nFC2\tgenerate\r\nDB70\tdb70.awl\toriginal\r\n\
                     FB10\tfb10_Pump_decl.scl\r\nDB10\tdb10.awl\r\nFB10\tfb10_Pump.scl\r\nOB1\tcopy\r\n";
        // block, its file, put back after
        let cases = [
            ("FB10", Some((Some("fb10_Pump.scl"), false))),
            ("UDT3", Some((Some("udt3.awl"), false))),
            ("DB70", Some((Some("db70.awl"), true))),
            ("OB1", Some((None, false))),
            ("FC2", Some((None, false))),
            ("SFB4", Some((None, false))),
            ("FB1", None),
        ];
        for (block, want) in cases {
            let got = order_line(order, block);
            let got = got.as_ref().map(|(f, back)| (f.as_deref(), *back));
            assert_eq!(got, want, "{block}");
        }
    }

    #[test]
    fn a_build_record_names_its_store_and_proposals() {
        let dir = std::env::temp_dir().join(format!("sclb-gen-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let store = canonicalize(&dir).unwrap().join("plant.sclb");
        fs::write(&store, b"").unwrap();
        let record = |proposed: bool| {
            format!(
                "# Written by sclbench build\nproject = {:?}\nnames = \"ids:\"\nproposed = {proposed}\n\n[files]\n",
                store.display().to_string()
            )
        };
        let other = dir.join("other.sclb");
        // record built with --proposed, store, --proposed asked, the refusal
        let cases = [
            (true, &store, true, None),
            (false, &store, false, None),
            (true, &store, false, Some("give --proposed too")),
            (false, &store, true, Some("leave --proposed out")),
            (false, &other, false, Some("not from")),
        ];
        for (built, path, asked, refusal) in cases {
            let got = check_record(&record(built), path, asked);
            match refusal {
                None => assert_eq!(got, Ok(())),
                Some(why) => assert!(got.as_ref().is_err_and(|e| e.contains(why)), "{got:?}"),
            }
        }
        fs::remove_dir_all(&dir).unwrap();
    }

    /// The lifted blocks a session prepared are reused for its builds: an edit
    /// adding a variable to an FB still lays its instance DB out again and still
    /// leaves a copied instance DB stale (the callers' check).
    #[test]
    fn an_edit_of_declarations_changes_the_instance_db_and_callers_check_when_lifted_is_reused() {
        let list = blocks();
        let program = ProgramView::of_blocks(list.clone(), Names::default());
        let mut prepared_view = ProgramView::of_blocks(list, Names::default());
        let (_, _, prepared) = prepared_view.prepare_for_build(false);
        let mut texts = None;
        let plain =
            build_with_prepared(&program, &Edits::new(), false, prepared.clone(), &mut texts);
        let fb10 = plain.files["fb10.scl"].replace("\r\n", "\n");
        let added = fb10
            .replace("STAT5 : REAL := 3.25;", "STAT5 : INT := 3;")
            .replace(
                "  STAT6 : BOOL := TRUE;\n",
                "  STAT6 : BOOL := TRUE;\n  Lead : INT;\n",
            );
        assert_ne!(added, fb10);
        let edit = sclbench_db::Edit {
            id: 1,
            folder: "00000001".into(),
            block: "FB10".into(),
            text: Some(added),
            base: String::new(),
            note: String::new(),
            at: String::new(),
        };
        let edits = Edits::from([("FB10".to_owned(), edit)]);
        let after = build_with_prepared(&program, &edits, false, prepared, &mut texts);
        let report = after.report("PLC").join("\n");
        assert_ne!(
            after.files["db15.awl"], plain.files["db15.awl"],
            "{report}\nORDER:\n{}",
            after.files[ORDER]
        );
        assert!(
            report.contains(
                "FB10\tthe edit changes its declarations: instance DBs DB15 written for them"
            ),
            "{report}"
        );

        let mut copied = blocks();
        copied[2].language = Language::Other(34);
        let program = ProgramView::of_blocks(copied.clone(), Names::default());
        let mut prepared_view = ProgramView::of_blocks(copied, Names::default());
        let (_, _, prepared) = prepared_view.prepare_for_build(false);
        let mut texts = None;
        let plain =
            build_with_prepared(&program, &Edits::new(), false, prepared.clone(), &mut texts);
        assert!(plain.stale.is_empty());
        let after = build_with_prepared(&program, &edits, false, prepared, &mut texts);
        let stale = Stale {
            block: "FB10".to_owned(),
            copied: vec!["DB15".to_owned()],
            against: "its parameters or the variables of its instance DB".to_owned(),
        };
        assert!(after.stale.contains(&stale), "{:?}", after.stale);
        let refusal = stale_refusal(&[("PLC".to_owned(), stale)]);
        assert!(
            refusal.contains("PLC\tFB10\tcopied DB15 compiled against")
                && refusal.contains("--allow-stale-callers"),
            "{refusal}"
        );
    }
}
