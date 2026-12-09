//! `sclbench build`: the import sources of the recovered project for
//! STEP 7 (docs/DESIGN.md, Build). Per block folder, one source per block:
//! the lifted SCL of every FC and FB written in SCL that lifts, under the names of the
//! layer and with their comments; the sources of the DBs and UDTs as the
//! view shows them; the symbol table; and the order to compile them in.
//! Every file is cp1252 with CRLF line ends, as STEP 7 reads a source.

mod declared;
mod generated;
mod inflow;
pub mod merge;
mod order;
mod patch;
mod wrap;

use super::udt_layout::UdtLayouts;
use super::{
    folder_view::{block_stem, hash_of, io, names_mark, plcs, read_record},
    view::{BlockEntry, Header, Language, ProgramView, ProjectView},
};
use crate::{exit::Failure, text::ansi};
pub use generated::{Generated, as_written, from_build, generated};
use order::{Cycle, Input, Stub, break_cycles, compile_order, grouped, named_blocks};
pub(crate) use patch::IMPORT_RESULT;
use patch::PATCH;
use sclbench_db::{RunItem, RunKind, Verdict};
use sclbench_lift::Options;
use sclbench_s7p::BlockType;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

/// What a build wrote, with a hash of each file: a folder holding it is a
/// build and may be built over.
pub(super) const RECORD: &str = ".sclbench/build.toml";
/// The compile order in each program's folder.
pub const ORDER: &str = "order.txt";
pub(super) const SDF: &str = "Symbols.sdf";

/// What `sclbench build` is asked.
pub struct Ask<'a> {
    /// The build folder; `build/` beside the `.sclb` when none.
    pub out: Option<&'a Path>,
    /// Only this block folder.
    pub folder: Option<&'a str>,
    /// The proposals waiting taken as accepted.
    pub proposed: bool,
    /// The build imported before: `<plc>/patch.txt` compiles only what
    /// changed since it.
    pub patch: Option<&'a Path>,
    /// Write the build when an edit changes what copied blocks were
    /// compiled against (refused otherwise).
    pub allow_stale_callers: bool,
}

/// A build written: what `run` prints and records, and what `chain` takes on.
pub struct Done {
    dir: PathBuf,
    store: Option<PathBuf>,
    args: String,
    report: Vec<String>,
    files: usize,
    summary: String,
    items: Vec<RunItem>,
}

impl Done {
    /// The build folder, holding a `<plc>/` folder per block folder.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// The ledger's `args` of the build: its folder and options.
    pub fn args(&self) -> &str {
        &self.args
    }

    /// One line, for the ledger.
    pub fn summary(&self) -> &str {
        &self.summary
    }

    /// The lines `run` prints, the last one the folder and its file count.
    pub fn lines(&self) -> Vec<String> {
        let mut lines = self.report.clone();
        lines.push(format!(
            "build\t{}\t{} files",
            self.dir.display(),
            self.files
        ));
        lines
    }

    /// The ledger's items, one per input.
    pub fn into_items(self) -> Vec<RunItem> {
        self.items
    }
}

/// `sclbench build`: writes the build, records it when the project is a
/// `.sclb` and prints its report.
pub fn run(path: &Path, ask: &Ask<'_>) -> Result<(), Failure> {
    let done = build(path, ask)?;
    let lines = done.lines();
    if let Some(store) = &done.store {
        // a build that writes is a build: its cycles and refused blocks are in its items
        crate::project::runs::record(
            store,
            RunKind::Build,
            &done.args,
            Verdict::Ok,
            &done.summary,
            done.items,
        )?;
    }
    for line in lines {
        outln!("{line}")?;
    }
    Ok(())
}

/// Puts the files of `built` into `files` under `plc/`, in the code page
/// STEP 7 reads; a warning for each with characters it cannot hold.
fn encode_files(plc: &str, built: &Built, files: &mut BTreeMap<String, Vec<u8>>) -> Vec<String> {
    let mut warnings = Vec::new();
    for (name, text) in &built.files {
        let (bytes, missing) = ansi(text);
        if missing > 0 {
            warnings.push(format!(
                "warning\t{plc}/{name}\t{missing} characters neither cp1252 nor cp1251 \
                 has, written as ?"
            ));
        }
        files.insert(format!("{plc}/{name}"), bytes);
    }
    warnings
}

/// Writes the build `ask` asks for and says what went into it; records nothing.
pub fn build(path: &Path, ask: &Ask<'_>) -> Result<Done, Failure> {
    let dir = match ask.out {
        Some(dir) => dir.to_owned(),
        None => default_dir(path),
    };
    let previous = previous_build(&dir)?;
    let base = ask.patch.map(patch::Base::read).transpose()?;
    let path = &crate::project::platform::canonicalize(path).map_err(|e| io(path, e))?;
    let Prepared {
        project,
        dropped,
        mut report,
    } = prepare(path, ask.folder, ask.proposed)?;
    let edits = stored_edits(path)?;
    let mut files = BTreeMap::new();
    // proposals today's name checks refuse are not applied: said once each
    for line in &project.refused {
        eprintln!("skip\t{line}");
    }
    let mut items = Vec::new();
    let mut summaries = Vec::new();
    let mut stale = Vec::new();
    let no_edits = Edits::new();
    for (plc, program) in chosen(&project, ask.folder)? {
        let built = build_with(program, edits.get(program.id()).unwrap_or(&no_edits));
        for (block, count) in dropped.get(program.id()).into_iter().flatten() {
            report.push(format!(
                "names\t{plc}\t{block}\t{count} names left out: the block does not lift \
                 and is copied with its own"
            ));
        }
        report.extend(encode_files(&plc, &built, &mut files));
        report.extend(built.report(&plc));
        stale.extend((built.stale.iter()).map(|s| (plc.clone(), s.clone())));
        items.extend(built.items(&plc));
        summaries.push(built.summary());
        if let Some(base) = &base {
            let changed = |file: &str| {
                let path = format!("{plc}/{file}");
                files
                    .get(&path)
                    .is_none_or(|b| base.changed(&path, &hash_of(b)))
            };
            let patch = patch::patch(
                &built.order,
                &built.regenerated,
                &built.put_back,
                changed,
                base.program(&plc),
            );
            let text = order_text(
                &built.order,
                &built.regenerated,
                &built.put_back,
                &built.library,
                |i| patch.compiles.contains(&i.block),
            );
            files.insert(format!("{plc}/{PATCH}"), ansi(&patch.restoring(&text)).0);
            report.extend(patch.report(&plc));
        }
    }
    if !stale.is_empty() && !ask.allow_stale_callers {
        return Err(Failure::input(stale_refusal(&stale)));
    }
    write_files(&dir, &previous, &files)?;
    write_record(&dir, path, ask.proposed, &files)?;
    Ok(Done {
        args: run_args(ask, &dir),
        store: crate::project::is_store(path).then(|| path.clone()),
        dir,
        report,
        files: files.len(),
        summary: match (ask.patch.is_some(), project.refused.len()) {
            (true, 0) => format!(
                "patch of {}: {}",
                ask.patch
                    .map(|p| p.display().to_string())
                    .unwrap_or_default(),
                summaries.join("; ")
            ),
            (true, n) => format!(
                "patch of {}: {}; {n} proposals refused by the name checks, not applied",
                ask.patch
                    .map(|p| p.display().to_string())
                    .unwrap_or_default(),
                summaries.join("; ")
            ),
            (false, 0) => summaries.join("; "),
            (false, n) => format!(
                "{}; {n} proposals refused by the name checks, not applied",
                summaries.join("; ")
            ),
        },
        items,
    })
}

/// Why a build is refused when an edit changes what copied blocks were
/// compiled against: the import copies them as the project holds them, so
/// they keep calling the old parameters, addressing the old members (STEP 7
/// shows a time stamp conflict at best). One line per edited block.
fn stale_refusal(stale: &[(String, declared::Stale)]) -> String {
    let mut lines = vec![
        "build refused, nothing written: an edit changes what copied blocks were compiled \
         against; the import takes them over as the project holds them:"
            .to_owned(),
    ];
    lines.extend((stale.iter()).map(|(plc, s)| {
        format!(
            "  {plc}\t{}\tcopied {} compiled against {}",
            s.block,
            s.copied.join(", "),
            s.against
        )
    }));
    lines.push(
        "Take the edit back (`sclbench edit PLANT BLOCK --revert`), keep the interface in it, or \
         build with --allow-stale-callers and change those blocks in STEP 7 after the import."
            .to_owned(),
    );
    lines.join("\n")
}

/// Where in the old layout of each DB of `moves` the edit starts to move
/// its variables: at the variable named, as the program lays the DB out;
/// from its start when the layout or the variable is not found (nothing is
/// certain then).
fn moved_dbs(
    program: &ProgramView,
    moves: BTreeMap<String, declared::Moves>,
) -> BTreeMap<String, declared::MovedDb> {
    let mut moved = BTreeMap::new();
    for (db, from) in moves {
        let Some(number) = db.strip_prefix("DB").and_then(|n| n.parse().ok()) else {
            continue;
        };
        let layout = program.db_layout(number).ok();
        let start = match from {
            declared::Moves::From { index, count } => (layout.as_ref())
                .and_then(|layout| layout.top_level(index, count))
                .map(|placed| {
                    let bit = usize::from(placed.bit.unwrap_or(0));
                    (placed.byte * 8 + bit, placed.shown.clone())
                }),
            declared::Moves::Whole => None,
        };
        let (from, first) = start.unwrap_or_else(|| (0, "its first variable".to_owned()));
        moved.insert(
            db,
            declared::MovedDb {
                number,
                from,
                first,
            },
        );
    }
    moved
}

/// The edits in force of a store, by block folder and block: a project
/// folder holds none.
pub(super) type Edits = BTreeMap<String, sclbench_db::Edit>;

fn stored_edits(path: &Path) -> Result<BTreeMap<String, Edits>, Failure> {
    if !crate::project::is_store(path) {
        return Ok(BTreeMap::new());
    }
    let store = sclbench_db::Store::open(path).map_err(|e| Failure::input(e.to_string()))?;
    let mut by_folder: BTreeMap<String, Edits> = BTreeMap::new();
    for edit in store
        .edits(None, sclbench_db::Rows::InForce)
        .map_err(|e| Failure::input(e.to_string()))?
    {
        (by_folder.entry(edit.folder.clone()).or_default()).insert(edit.block.clone(), edit);
    }
    Ok(by_folder)
}

/// The project as a build reads it, its programs made ready for sources.
struct Prepared {
    project: ProjectView,
    /// By program, the blocks copied as the project holds them whose names
    /// were left out, with how many.
    dropped: BTreeMap<String, Vec<(String, usize)>>,
    report: Vec<String>,
}

/// Opens the project and readies the programs `folder` picks (all without
/// it) for sources, as `build` and `edit` both see them.
fn prepare(path: &Path, folder: Option<&str>, proposed: bool) -> Result<Prepared, Failure> {
    let mut project = super::context::open(path, proposed)?;
    // the names of a block copied as the project holds it would name what
    // its copy does not have
    let dropped = (project.programs.iter_mut())
        .filter(|p| folder.is_none_or(|f| p.is_folder(f)))
        .map(|p| (p.id().to_owned(), p.drop_copied_names()))
        .collect();
    let mut report = Vec::new();
    // a STRUCT passed whole compiles with the formal's member names only
    for program in (project.programs.iter_mut()).filter(|p| folder.is_none_or(|f| p.is_folder(f))) {
        report.extend(program.type_stored_words());
        report.extend(program.synthesize_udts());
        report.extend(program.align_db_names());
    }
    Ok(Prepared {
        project,
        dropped,
        report,
    })
}

/// The ledger's `args` of a build. A patch is said first, so a ledger line
/// tells at a glance whether the build compiled every source or only what
/// changed since the base.
fn run_args(ask: &Ask<'_>, dir: &Path) -> String {
    let patch = match ask.patch {
        Some(p) => format!("patch = {}", p.display()),
        None => "full".to_owned(),
    };
    let mut args = vec![patch, format!("out = {}", dir.display())];
    args.extend(ask.folder.map(|f| format!("folder = {f}")));
    args.extend(ask.proposed.then(|| "proposed".to_owned()));
    args.join(", ")
}

/// `build/` beside a `.sclb`, inside a project folder.
fn default_dir(path: &Path) -> PathBuf {
    match crate::project::is_store(path) {
        true => path.parent().unwrap_or(Path::new(".")).join("build"),
        false => path.join("build"),
    }
}

/// The programs to build with their folders: all, or the one `folder` names.
fn chosen<'p>(
    project: &'p ProjectView,
    folder: Option<&str>,
) -> Result<Vec<(String, &'p ProgramView)>, Failure> {
    let all = plcs(project);
    let Some(folder) = folder else {
        return Ok(all);
    };
    let one: Vec<_> = all
        .into_iter()
        .filter(|(_, program)| program.id().eq_ignore_ascii_case(folder))
        .collect();
    match one.is_empty() {
        true => Err(Failure::input(format!("folder {folder} not found"))),
        false => Ok(one),
    }
}

/// A program's folder of the build, and what went into it.
struct Built {
    /// By file name in the program's folder.
    files: BTreeMap<String, String>,
    /// The order the inputs compile in.
    order: Vec<Input>,
    lifted: usize,
    sources: usize,
    copied: usize,
    /// The SCL blocks the lifter refuses, copied instead.
    refused: Vec<String>,
    cycles: Vec<Cycle>,
    /// The FBs compiled first from their declarations, by the cycle each breaks.
    stubs: Vec<(Cycle, String)>,
    /// The copied FCs and FBs without their declaration that a source names:
    /// compiled from the source STEP 7 generates for them before it.
    regenerated: BTreeSet<String>,
    /// The instance DBs of those FBs: compiled from source after the FB,
    /// the original put back with the FB's.
    put_back: BTreeSet<String>,
    /// The SFCs and SFBs a source names that the program lacks: taken from
    /// STEP 7's Standard Library first.
    library: BTreeSet<String>,
    /// UDTs written from a DB's layout, and the DBs that could not share one.
    udt_notes: Vec<String>,
    /// The DB values a source cannot give back.
    value_notes: Vec<String>,
    /// The blocks built from the user's source (`sclbench edit`), by the
    /// edit's id.
    edited: BTreeMap<String, i64>,
    /// What the report says of the edits.
    edit_notes: Vec<String>,
    /// The copied blocks compiled against declarations an edit changes, by
    /// the block whose declarations ([`declared::Interfaces::stale`]):
    /// `build` refuses without `--allow-stale-callers`.
    stale: Vec<declared::Stale>,
}

impl Built {
    /// The text written for a block `edit` holds: the user's source when
    /// the build writes one for the block (`has_file`), else the generated
    /// `text` (a copied block keeps no source), said in the report either
    /// way; and when the generated text is not the one the edit was made
    /// over (a name accepted since, a lifter that writes it otherwise), that
    /// too: the edit is built as stored, and the user looks at it again.
    fn take_edit(
        &mut self,
        edit: &sclbench_db::Edit,
        has_file: bool,
        text: Option<String>,
    ) -> Option<String> {
        let block = &edit.block;
        let Some(own) = edit.text.as_ref().filter(|_| has_file) else {
            self.edit_notes.push(format!(
                "{block}\tedit #{} not built: the build copies the block as the project holds it",
                edit.id
            ));
            return text;
        };
        let stale = text
            .as_deref()
            .is_none_or(|t| wrap::crlf(t) != wrap::crlf(&edit.base));
        self.edit_notes.push(match stale {
            false => format!("{block}\tbuilt from edit #{}", edit.id),
            true => format!(
                "{block}\tbuilt from edit #{}, made over another generated text than this \
                 build's (a name accepted since, another lifter): look at it again \
                 (`sclbench edit --show-base`, `--show-generated`)",
                edit.id
            ),
        });
        self.edited.insert(block.clone(), edit.id);
        Some(own.clone())
    }

    /// Says each edit of a block the build holds no input of: it would be
    /// dropped without a word.
    fn unheld_edits(&mut self, edits: &Edits, inputs: &[Input]) {
        for edit in edits.values() {
            if !inputs.iter().any(|i| i.block == edit.block) {
                self.edit_notes.push(format!(
                    "{0}\tedit #{1} not built: the build holds no {0} (a UDT the calls no \
                     longer synthesize under that number, a block gone from the folder); take \
                     it back with `sclbench edit PLANT {0} --revert`",
                    edit.block, edit.id
                ));
            }
        }
    }

    /// The stub of an FB of a cycle built from `edit`: its declarations as
    /// the user wrote them, else the instance DBs and callers compiled
    /// before the FB itself see the lifted ones. The lifted stub, said in
    /// the report, when the edit's text has no body to cut.
    fn edited_stub(&mut self, edit: &sclbench_db::Edit, lifted: &sclbench_lift::Block) -> String {
        match edit.text.as_deref().and_then(declared::stub_of) {
            Some(stub) => stub,
            None => {
                self.edit_notes.push(format!(
                    "{}\tedit #{}: no BEGIN … END_FUNCTION_BLOCK to cut its declarations from: \
                     the stub compiled first has the generated declarations",
                    edit.block, edit.id
                ));
                stub_source(lifted)
            }
        }
    }

    /// The text of a UDT the build writes from a DB's layout or from the
    /// calls (not a block of the folder): the user's source when `edits`
    /// holds one.
    fn written_udt(&mut self, edits: &Edits, block: &str, text: String) -> String {
        match edits.get(block) {
            Some(edit) => self
                .take_edit(edit, true, Some(text.clone()))
                .unwrap_or(text),
            None => text,
        }
    }

    /// Says which values of DB `db` an edit of its FB or of a UDT left out
    /// (`left`); for a DB with an edit of its own, which of its values name
    /// what the FB's edit declares otherwise (its edit is built as written).
    fn left_out(&mut self, db: &str, own_edit: bool, left: &[String]) {
        if left.is_empty() {
            return;
        }
        let paths = left.join(", ");
        self.edit_notes.push(match own_edit {
            false => format!(
                "{db}\tvalues of {paths} left out: the edit of its FB or of a UDT declares them \
                 otherwise, they take the initial values declared"
            ),
            true => format!(
                "{db}\tthe edit of its FB or of a UDT declares {paths} otherwise, and the DB's \
                 own edit still gives them values: look at it again"
            ),
        });
    }

    /// Says what an edit changing the declarations of `block` reaches: the
    /// instance DBs of an FB compile from the edited declarations, and a
    /// copied block naming it or one of them keeps the interface it was
    /// compiled with (STEP 7 shows a time stamp conflict at it); the sources
    /// naming a UDT compile against its edited members.
    fn changed_interface(
        &mut self,
        block: &str,
        instances: &BTreeMap<String, Vec<String>>,
        inputs: &[Input],
    ) {
        if !block.starts_with("FB") {
            let users: Vec<&str> = (inputs.iter())
                .filter(|i| i.file.is_some() && i.block != block && i.needs.contains(block))
                .map(|i| i.block.as_str())
                .collect();
            let mut note = format!("{block}\tthe edit changes its declarations");
            if !users.is_empty() {
                note += &format!(
                    ": sources naming it compile against them: {}",
                    users.join(", ")
                );
            }
            self.edit_notes.push(note);
            return;
        }
        let fb = block;
        let dbs = instances.get(fb).cloned().unwrap_or_default();
        let copied: Vec<&str> = (inputs.iter())
            .filter(|i| i.file.is_none())
            .filter(|i| i.needs.contains(fb) || dbs.iter().any(|db| i.needs.contains(db)))
            .map(|i| i.block.as_str())
            .collect();
        let mut note = format!("{fb}\tthe edit changes its declarations");
        if !dbs.is_empty() {
            note += &format!(": instance DBs {} written for them", dbs.join(", "));
        }
        if !copied.is_empty() {
            note += &format!(
                "; copied blocks naming it keep the interface they were compiled with: {}",
                copied.join(", ")
            );
        }
        self.edit_notes.push(note);
    }

    /// The ledger's items: one per input, how it enters the import.
    fn items(&self, plc: &str) -> Vec<RunItem> {
        let item = |block: &str, outcome: &str, note: String| RunItem {
            item: block.to_owned(),
            outcome: outcome.to_owned(),
            note,
        };
        let library = (self.library.iter()).map(|block| item(block, LIBRARY, plc.to_owned()));
        let inputs = self.order.iter().map(|input| {
            let (outcome, note) = match (&input.file, self.regenerated.contains(&input.block)) {
                (_, true) => (REGENERATE, String::new()),
                (Some(file), _) if file.ends_with(".scl") => ("scl", file.clone()),
                (Some(file), _) => ("awl", file.clone()),
                (None, _) => (COPY, String::new()),
            };
            let edit = (self.edited.get(&input.block)).map(|id| format!(" edit #{id}"));
            item(
                &input.block,
                outcome,
                format!("{plc} {note}{}", edit.unwrap_or_default())
                    .trim()
                    .to_owned(),
            )
        });
        library.chain(inputs).collect()
    }

    fn summary(&self) -> String {
        let summary = format!(
            "{} lifted to SCL, {} DB and UDT sources, {} copied",
            self.lifted, self.sources, self.copied
        );
        match self.edited.len() {
            0 => summary,
            n => format!("{summary}, {n} of them from edits"),
        }
    }

    fn report(&self, plc: &str) -> Vec<String> {
        let mut lines = vec![format!(
            "{plc}\t{} lifted to SCL, {} DB and UDT sources, {} to copy",
            self.lifted, self.sources, self.copied
        )];
        lines.extend(
            self.refused
                .iter()
                .map(|block| format!("copy\t{plc}\t{block}\tSCL the lifter does not lift")),
        );
        lines.extend(self.stubs.iter().map(|(cycle, file)| {
            format!(
                "stub\t{plc}\t{} names {}, which compiles after it: {file} compiles first, \
                 the declarations alone",
                cycle.block, cycle.names
            )
        }));
        lines.extend(self.regenerated.iter().map(|block| {
            format!(
                "generate\t{plc}\t{block} is copied without its declaration, which the SCL \
                 naming it needs: compiled from STEP 7's generated source first, the original \
                 put back after"
            )
        }));
        lines.extend(self.library.iter().map(|block| {
            format!(
                "library\t{plc}\t{block} is named by a source and not in the program, or held \
                 without its declaration (an upload's): taken from STEP 7's Standard Library \
                 first"
            )
        }));
        lines.extend(
            self.udt_notes
                .iter()
                .map(|note| format!("udt\t{plc}\t{note}")),
        );
        lines.extend(
            self.value_notes
                .iter()
                .map(|note| format!("value\t{plc}\t{note}")),
        );
        lines.extend(
            self.edit_notes
                .iter()
                .map(|note| format!("edit\t{plc}\t{note}")),
        );
        lines.extend(self.stale.iter().map(|s| {
            format!(
                "stale\t{plc}\t{}\tcopied {} compiled against {}: they keep the old \
                 interface; change them in STEP 7",
                s.block,
                s.copied.join(", "),
                s.against
            )
        }));
        lines.extend(self.cycles.iter().map(|cycle| {
            format!(
                "cycle\t{plc}\t{} names {}, which compiles after it: no order compiles both",
                cycle.block, cycle.names
            )
        }));
        lines
    }
}

/// The build of `program` with no edit in force.
#[cfg(test)]
fn build_program(program: &ProgramView) -> Built {
    build_with(program, &Edits::new())
}

/// The build of `program`, the user's source of each block `edits` holds
/// written in place of the generated one.
fn build_with(program: &ProgramView, edits: &Edits) -> Built {
    let mut lifted = program.lifted_blocks();
    for (key, block) in &mut lifted {
        program.retype_block(key, block);
    }
    let symbols = program.blocks_by_symbol();
    let layouts = program.udt_layouts();
    let texts = program.texts();
    let synthesized = program.synthesized_udts();
    // what derives from the declarations of an FB, an FC or a UDT comes from its edit
    let interfaces = declared::Interfaces::new(
        declared_sources(program, edits, &lifted, &texts, &layouts, &synthesized).into_iter(),
        copied_declarations(program, edits, &lifted, &texts).into_iter(),
        edits,
        &symbols,
    );
    let mut instances: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut built = Built {
        files: BTreeMap::new(),
        order: Vec::new(),
        lifted: 0,
        sources: 0,
        copied: 0,
        refused: Vec::new(),
        cycles: Vec::new(),
        stubs: Vec::new(),
        regenerated: BTreeSet::new(),
        put_back: BTreeSet::new(),
        library: BTreeSet::new(),
        udt_notes: Vec::new(),
        value_notes: Vec::new(),
        edited: BTreeMap::new(),
        edit_notes: Vec::new(),
        stale: Vec::new(),
    };
    let mut inputs = Vec::new();
    // each UDT's text as the build writes it, by number: the result of an
    // FC is named by the UDT whose layout and member names it has
    let mut udts = BTreeMap::new();
    let mut stems = BTreeMap::new();
    let mut copied_dbs = BTreeMap::new();
    let mut value_copied = BTreeSet::new();
    // DBs whose variables an edit moves: what reads them by address moves
    let mut moves = BTreeMap::new();
    // An instance DB's source compiles against its FB's declaration, which an
    // FB copied from an upload lacks: the source wrote no block (upload gate
    // upg7, import of a rebuilt upload). Its members are the copied FB's own,
    // so the DB is copied too.
    let of_copied_fb = |entry: &BlockEntry| {
        entry.kind == BlockType::Db
            && (u16::try_from(entry.number).ok())
                .and_then(|db| program.instance_fb(db))
                .is_some_and(|fb| !lifted.contains_key(&format!("FB{fb}")))
    };
    // A DB holding a value no source compiles to is copied (an import's
    // source wrote no block), with a note naming the values.
    let uncompilable = |entry: &BlockEntry| {
        entry.kind == BlockType::Db && !program.uncompilable_values(&entry.name).is_empty()
    };
    for (entry, stl) in texts {
        let fb = (entry.kind == BlockType::Db)
            .then(|| u16::try_from(entry.number).ok())
            .flatten()
            .and_then(|db| program.instance_fb(db))
            .map(|fb| format!("FB{fb}"));
        // the values a DB's source gives follow the edited declarations of
        // its FB, or of the UDTs it holds
        let mut left = Vec::new();
        let stl = stl
            .map(|text| with_own_struct(text, &entry.name, &layouts))
            .map(|text| match entry.kind {
                BlockType::Udt => udt_text(program, entry, text),
                _ => program.retype_db(&entry.name, &text),
            })
            .map(|text| match entry.kind {
                BlockType::Db => {
                    let (text, dropped) = interfaces.db_values(&text, fb.as_deref());
                    let edited = edits.get(&entry.name).and_then(|e| e.text.as_deref());
                    if let Some(from) = interfaces.moves_db(&text, edited, fb.as_deref()) {
                        moves.insert(entry.name.clone(), from);
                    }
                    left = dropped;
                    text
                }
                _ => text,
            });
        let stem = block_stem(entry, program.block_symbol(entry).as_deref());
        stems.insert(entry.name.clone(), stem.clone());
        let (file, text) = match (lifted.get(&entry.name), stl) {
            (Some(block), _) => {
                built.lifted += 1;
                (
                    Some(format!("{stem}.scl")),
                    Some(scl_source(block, program.header(&entry.name))),
                )
            }
            (None, Ok(text))
                if (entry.kind == BlockType::Udt || entry.db_from_source())
                    && !of_copied_fb(entry)
                    && !uncompilable(entry) =>
            {
                built.sources += 1;
                (Some(format!("{stem}.awl")), Some(text))
            }
            (None, stl) => {
                built.copied += 1;
                let values = program.uncompilable_values(&entry.name);
                if entry.kind == BlockType::Db && !values.is_empty() {
                    value_copied.insert(entry.name.clone());
                    built.value_notes.push(format!(
                        "{} is copied: no source compiles to {}",
                        entry.name,
                        values.join(", ")
                    ));
                }
                if let (BlockType::Db, Ok(text)) = (entry.kind, &stl) {
                    let copied = (format!("{stem}.awl"), text.clone(), left.clone());
                    copied_dbs.insert(entry.name.clone(), copied);
                }
                if entry.liftable() && entry.language == Language::Scl {
                    built.refused.push(entry.name.clone());
                }
                // a copy still comes after what it names
                (None, stl.ok())
            }
        };
        if let Some(fb) = &fb {
            (instances.entry(fb.clone()).or_default()).push(entry.name.clone());
        }
        if file.is_some() {
            built.left_out(&entry.name, edits.contains_key(&entry.name), &left);
        }
        let text = match edits.get(&entry.name) {
            Some(edit) => built.take_edit(edit, file.is_some(), text),
            None => text,
        };
        let mut needs = text
            .as_deref()
            .map(|t| named_blocks(t, &symbols))
            .unwrap_or_default();
        // an FB reading its own instance DB by address does not need it first
        if entry.kind == BlockType::Fb {
            needs.retain(|need| !program.instance_of(need, entry.number));
        }
        if let (Some(file), Some(text)) = (&file, &text) {
            built.files.insert(file.clone(), wrap::crlf(text));
        }
        if let (BlockType::Udt, Some(text), Ok(udt)) =
            (entry.kind, &text, u16::try_from(entry.number))
        {
            udts.insert(udt, text.clone());
        }
        inputs.push(Input {
            block: entry.name.clone(),
            file,
            needs,
        });
    }
    for (udt, text) in &layouts.sources {
        let (block, file) = (format!("UDT{udt}"), format!("udt{udt}.awl"));
        let text = &built.written_udt(edits, &block, program.retype_udt(*udt, text));
        built.files.insert(file.clone(), wrap::crlf(text));
        udts.insert(*udt, text.clone());
        built.sources += 1;
        built.udt_notes.push(format!(
            "{block} is not in the folder: written from the layout of the DB that names it"
        ));
        inputs.push(Input {
            block,
            file: Some(file),
            needs: named_blocks(text, &symbols),
        });
    }
    for (udt, text) in synthesized {
        let (block, file) = (format!("UDT{udt}"), format!("udt{udt}.awl"));
        let text = built.written_udt(edits, &block, text);
        built.files.insert(file.clone(), wrap::crlf(&text));
        udts.insert(udt, text.clone());
        built.sources += 1;
        // an edit may make it hold another UDT
        let needs = match edits.contains_key(&block) {
            true => named_blocks(&text, &symbols),
            false => BTreeSet::new(),
        };
        inputs.push(Input {
            block,
            file: Some(file),
            needs,
        });
    }
    built.unheld_edits(edits, &inputs);
    for (db, (udt, _)) in &layouts.fallback {
        built.udt_notes.push(format!(
            "{db} names UDT{udt} with another layout than the first DB of it: \
             declared as a STRUCT of its own"
        ));
    }
    built.regenerated = regenerated(&inputs, program);
    built.library = from_library(&inputs, |b| program.declared(b));
    // A know-how protected block's generated source lacks its code and its
    // static variables (upload gate: an FB's statics missing, its users'
    // instance DBs gave no block): the import puts these declarations in.
    // STEP 7 generates no source at all for an uploaded block without its
    // interface text (testproj/mega: FC64, FB105, E_FAIL): the import then
    // writes one of these declarations and an empty body, with the return
    // type of an FC from NAME.ret (the declarations do not show it).
    for block in &built.regenerated {
        // With the initial values the record holds: STEP 7's generated
        // source has none (megaimp9: FB301's 108 bytes of values, lost in
        // the FB that held it as a multi-instance), so the import compiles
        // such a block from this text.
        if let Ok(declarations) = program.declarations_with_values(block) {
            let file = format!("{DECLARATIONS}/{block}.txt");
            built.files.insert(file, wrap::crlf(&declarations.text));
            // the import then compiles the block from these declarations,
            // not from STEP 7's generated source with its positional names
            if declarations.library_names {
                built.files.insert(
                    format!("{DECLARATIONS}/{block}.lib"),
                    "library names\r\n".to_owned(),
                );
            }
            if declarations.unread {
                built.value_notes.push(format!(
                    "{block}: its initial values do not decode, its declarations carry none"
                ));
            }
        }
        let Some(returns) = program.fc_return(block, &udts) else {
            continue;
        };
        built.udt_notes.extend(returns.note(block));
        if let Some(ty) = returns.header() {
            built
                .files
                .insert(format!("{DECLARATIONS}/{block}.ret"), ty);
        }
        // the header names the UDT, which compiles first
        if let (Some(udt), Some(input)) =
            (returns.udt(), inputs.iter_mut().find(|i| i.block == *block))
        {
            input.needs.insert(format!("UDT{udt}"));
        }
    }
    // The instance DB of an FB compiled from its generated source no longer
    // matches it: the SCL calling through the DB asks in a hidden dialog
    // whether to overwrite it (upload gate upg8; import of a rebuilt upload,
    // an FC calling through such a DB). It compiles from its source after the
    // FB, and its original goes back with the FB's. A DB another package
    // made (an F-DB) that a source names compiles from its source too, as
    // SCL reaches the members only of a DB with its declaration (import of a
    // rebuilt upload: "Invalid structured data" at an F-DB's member), and its
    // original goes back at the end, as the source makes a standard DB. So
    // does a DB copied for a value no literal gives (testproj mega DB230, a
    // denormal REAL): the source leaves that line out, the copy keeps it,
    // and the lifted SCL naming its members compiles (the import with the
    // DB only copied: "Invalid structured data" in 12 FCs and FBs).
    let foreign_named = named_foreign_dbs(&inputs, program);
    let named_copies = named_value_copies(&inputs, &value_copied);
    for input in inputs.iter_mut().filter(|i| i.file.is_none()) {
        let of_regenerated = (input.block.strip_prefix("DB"))
            .and_then(|n| n.parse().ok())
            .and_then(|db| program.instance_fb(db))
            .is_some_and(|fb| built.regenerated.contains(&format!("FB{fb}")));
        let named_copy = named_copies.contains(&input.block);
        if !of_regenerated && !foreign_named.contains(&input.block) && !named_copy {
            continue;
        }
        if let Some((file, text, left)) = copied_dbs.remove(&input.block) {
            built.left_out(&input.block, edits.contains_key(&input.block), &left);
            built.files.insert(file.clone(), wrap::crlf(&text));
            input.file = Some(file);
            built.put_back.insert(input.block.clone());
            built.copied -= 1;
            built.sources += 1;
        }
    }
    let (order, cycles) = compile_order(&inputs);
    // a copy needs nothing before it: only a source listed before a block it
    // names may not compile
    let compiled = |block: &str| inputs.iter().any(|i| i.block == block && i.file.is_some());
    let cycles: Vec<Cycle> = cycles.into_iter().filter(|c| compiled(&c.block)).collect();
    let fb_of = |db: &str| {
        let fb = program.instance_fb(db.strip_prefix("DB")?.parse().ok()?)?;
        Some(format!("FB{fb}"))
    };
    let stubs: BTreeMap<String, Stub> = (cycles.iter())
        .filter_map(|c| match c.names.starts_with("DB") {
            true => fb_of(&c.names),
            false => Some(c.names.clone()),
        })
        .filter_map(|fb| {
            let lifted = lifted.get(&fb)?;
            let text = match (built.edited.contains_key(&fb), edits.get(&fb)) {
                (true, Some(edit)) => built.edited_stub(edit, lifted),
                _ => stub_source(lifted),
            };
            let stub = Stub {
                file: format!("{}_decl.scl", stems.get(&fb)?),
                needs: named_blocks(&text, &symbols),
                block: fb.clone(),
            };
            built.files.insert(stub.file.clone(), wrap::crlf(&text));
            Some((fb, stub))
        })
        .collect();
    let broken = break_cycles(&order, cycles, &stubs, fb_of);
    for block in interfaces.changed() {
        built.changed_interface(block, &instances, &inputs);
    }
    let put_back = &built.put_back;
    let copied = |i: &Input| i.file.is_none() || put_back.contains(&i.block);
    let moved_dbs = moved_dbs(program, moves);
    // with a DB that moves, every copy is decoded: one naming none may
    // read it as its caller leaves it open or passes it
    let codes = match moved_dbs.is_empty() {
        true => BTreeMap::new(),
        false => program.db_reaches(inputs.iter().filter(|i| copied(i)).map(|i| &i.block)),
    };
    let moved: BTreeSet<u16> = moved_dbs.values().map(|m| m.number).collect();
    let files = &built.files;
    let computes_db = |i: &Input| {
        (i.file.as_ref().and_then(|f| files.get(f)))
            .is_some_and(|text| text.to_ascii_uppercase().contains("WORD_TO_BLOCK_DB"))
    };
    let readings = inflow::readings(&inflow::Program {
        inputs: &inputs,
        copied: &copied,
        codes: &codes,
        moved: &moved,
        instances: &instances,
        computes_db: &computes_db,
    });
    built.stale = interfaces.stale(&inputs, copied, &instances, &moved_dbs, &readings);
    // a stub no cycle took is not written
    for stub in stubs.values() {
        if !broken
            .order
            .iter()
            .any(|i| i.file.as_ref() == Some(&stub.file))
        {
            built.files.remove(&stub.file);
        }
    }
    let regenerated = &built.regenerated;
    let order = grouped(broken.order, |input| {
        match regenerated.contains(&input.block) {
            true => Some("awl".to_owned()),
            false => (input.file.as_deref())
                .and_then(|file| file.rsplit_once('.'))
                .map(|(_, ext)| ext.to_ascii_lowercase()),
        }
    });
    built.files.insert(
        ORDER.to_owned(),
        order_text(
            &order,
            &built.regenerated,
            &built.put_back,
            &built.library,
            |_| true,
        ),
    );
    built.files.insert(SDF.to_owned(), program.sdf());
    built.stubs = broken.broken;
    built.cycles = broken.left;
    built.order = order;
    built
}

/// The source of UDT `entry` as the build writes it, from its STL text.
fn udt_text(program: &ProgramView, entry: &BlockEntry, text: String) -> String {
    u16::try_from(entry.number).map_or(text.clone(), |n| program.retype_udt(n, &text))
}

/// The generated sources of the blocks whose edited declarations the build
/// derives from: every lifted FB and FC, every UDT (of the folder, written
/// from a DB's layout, synthesized from the calls); none when no edit is of
/// such a block, as nothing then differs from the generated declarations.
fn declared_sources(
    program: &ProgramView,
    edits: &Edits,
    lifted: &BTreeMap<String, sclbench_lift::Block>,
    texts: &[(&BlockEntry, Result<String, String>)],
    layouts: &UdtLayouts,
    synthesized: &BTreeMap<u16, String>,
) -> Vec<(String, String)> {
    if !edits_declarations(edits) {
        return Vec::new();
    }
    let code = (lifted.iter())
        .filter(|(b, _)| b.starts_with("FB") || b.starts_with("FC"))
        .map(|(b, block)| (b.clone(), scl_source(block, None)));
    let own = (texts.iter())
        .filter(|(entry, _)| entry.kind == BlockType::Udt)
        .filter_map(|(entry, text)| {
            let text = text.as_ref().ok()?.clone();
            Some((entry.name.clone(), udt_text(program, entry, text)))
        });
    let written = (layouts.sources.iter())
        .map(|(udt, text)| (format!("UDT{udt}"), program.retype_udt(*udt, text)));
    let calls = (synthesized.iter()).map(|(udt, text)| (format!("UDT{udt}"), text.clone()));
    code.chain(own).chain(written).chain(calls).collect()
}

/// Whether an edit is of a block whose declarations the build derives
/// from: an FB, an FC, a UDT.
fn edits_declarations(edits: &Edits) -> bool {
    let derives = |b: &String| ["FB", "FC", "UDT"].iter().any(|k| b.starts_with(k));
    edits.keys().any(derives)
}

/// The declarations of the FBs the build copies, as decoded, each in a
/// source of its own: what a copy holding a multi-instance or a UDT was
/// compiled against, and its instance DBs laid out with (a copy's text is
/// its STL listing, no source). None when [`declared_sources`] gives none.
fn copied_declarations(
    program: &ProgramView,
    edits: &Edits,
    lifted: &BTreeMap<String, sclbench_lift::Block>,
    texts: &[(&BlockEntry, Result<String, String>)],
) -> Vec<(String, String)> {
    if !edits_declarations(edits) {
        return Vec::new();
    }
    (texts.iter())
        .filter(|(entry, _)| entry.kind == BlockType::Fb && !lifted.contains_key(&entry.name))
        .filter_map(|(entry, _)| {
            let declarations = program.declarations_with_values(&entry.name).ok()?;
            let text = format!(
                "FUNCTION_BLOCK {}\n{}\nBEGIN\nEND_FUNCTION_BLOCK\n",
                entry.name, declarations.text
            );
            Some((entry.name.clone(), text))
        })
        .collect()
}

/// The text of DB `name` with a STRUCT of its own in place of the `UDT n`
/// line when its layout is not the one the UDT of that number is written with.
fn with_own_struct(text: String, name: &str, layouts: &UdtLayouts) -> String {
    let Some((udt, lines)) = layouts.fallback.get(name) else {
        return text;
    };
    let line = format!(" UDT {udt}");
    let own = lines.join("\n");
    let mut out = Vec::new();
    for l in text.lines() {
        match l == line {
            true => out.push(own.as_str()),
            false => out.push(l),
        }
    }
    out.join("\n")
}

/// The order's word for a copied block compiled first from the source STEP 7
/// generates for it (`tools/step7/import_build.ps1`).
pub(super) const REGENERATE: &str = "generate";
/// The order's word for a system block taken from the Standard Library.
pub(super) const LIBRARY: &str = "library";
/// The order's word for a block taken over as the project holds it.
pub(super) const COPY: &str = "copy";
/// The folder of the declarations of those blocks, as decoded.
pub(super) const DECLARATIONS: &str = "decl";
/// The order's third word for a block whose original goes back in once the
/// sources are compiled.
pub(super) const PUT_BACK: &str = "original";

/// The global DBs another package made (F-DBs) that a source names: copied,
/// they keep their members from SCL, which reaches only a DB with its
/// declaration. An instance DB has its members from its FB's (import of a
/// rebuilt upload: 35 copied instance F-DBs the SCL names compiled).
/// The blocks the sources name.
fn named_by_sources(inputs: &[Input]) -> BTreeSet<String> {
    (inputs.iter())
        .filter(|i| i.file.is_some())
        .flat_map(|i| i.needs.iter().cloned())
        .collect()
}

/// The DBs copied for a value no source gives that a source names.
fn named_value_copies(inputs: &[Input], value_copied: &BTreeSet<String>) -> BTreeSet<String> {
    let named = named_by_sources(inputs);
    value_copied.intersection(&named).cloned().collect()
}

fn named_foreign_dbs(inputs: &[Input], program: &ProgramView) -> BTreeSet<String> {
    let named = named_by_sources(inputs);
    (program.entries())
        .filter(|e| e.kind == BlockType::Db && !e.db_from_source())
        .filter(|e| {
            (u16::try_from(e.number).ok()).is_some_and(|db| program.instance_fb(db).is_none())
        })
        .filter(|e| named.contains(&e.name))
        .map(|e| e.name.clone())
        .collect()
}

/// The copied FCs and FBs a source names that lack their declaration text, as
/// an upload's do: the SCL compiler calls an FC, or declares an FB as a
/// multi-instance, only with the declaration (upgprobe5; import of a rebuilt
/// upload: the lifted SCL calling such blocks wrote no block). A source naming
/// an instance DB of such an FB needs the FB declared too, and an FB declared
/// needs its own multi-instances declared (import of a rebuilt upload: "Non-
/// existent function block or missing instance declaration" at a member of the
/// DB, and at a multi-instance of an FB whose generated source declares a
/// copied FB). The import compiles each from the source STEP 7 generates for
/// it, which declares it, and puts the original block back once the sources
/// are compiled, as some compile to other code (an upload gate round: 12 of 27).
fn regenerated(inputs: &[Input], program: &ProgramView) -> BTreeSet<String> {
    let copied: BTreeMap<&str, &Input> = (inputs.iter())
        .filter(|i| i.file.is_none())
        .map(|i| (i.block.as_str(), i))
        .collect();
    let fb_of = |block: &String| match block.strip_prefix("DB") {
        Some(db) => db
            .parse()
            .ok()
            .and_then(|db| program.instance_fb(db))
            .map(|fb| format!("FB{fb}")),
        None => Some(block.clone()),
    };
    let mut todo: Vec<String> = (inputs.iter())
        .filter(|i| i.file.is_some())
        .flat_map(|i| &i.needs)
        .filter_map(fb_of)
        .collect();
    let mut found = BTreeSet::new();
    while let Some(block) = todo.pop() {
        let Some(input) = copied.get(block.as_str()) else {
            continue;
        };
        let code = block.starts_with("FC") || block.starts_with("FB");
        if !code || program.declared(&block) || !found.insert(block.clone()) {
            continue;
        }
        if block.starts_with("FB") {
            todo.extend(input.needs.iter().filter(|n| n.starts_with("FB")).cloned());
        }
    }
    found
}

/// The SFCs and SFBs a source names that are no block of the program, or
/// one without its declaration: the SCL compiler calls a system block only
/// when the program holds it with its interface ("Function not defined",
/// import of a rebuilt upload). An upload need not hold every one its code
/// calls, and those it holds are one subblock each (testproj/mega uploaded
/// from PLCSIM: 93 of 93, "Function not defined" for SFC58 it holds).
fn from_library(inputs: &[Input], declared: impl Fn(&str) -> bool) -> BTreeSet<String> {
    let held: BTreeSet<&String> = inputs.iter().map(|i| &i.block).collect();
    (inputs.iter())
        .filter(|i| i.file.is_some())
        .flat_map(|i| &i.needs)
        .filter(|need| need.starts_with("SFC") || need.starts_with("SFB"))
        .filter(|need| !held.contains(need) || !declared(need))
        .cloned()
        .collect()
}

/// A lifted block's source with its declarations alone, the body empty:
/// what the blocks of a cycle compile against before the block itself.
pub(super) fn stub_source(block: &sclbench_lift::Block) -> String {
    let mut stub = block.clone();
    stub.body.clear();
    stub.labels.clear();
    scl_source(&stub, None)
}

/// The lifted SCL of a block as it compiles: the option line, then the text
/// `project lift` writes without its own pragma.
pub(super) fn scl_source(block: &sclbench_lift::Block, header: Option<Header>) -> String {
    let text = block.to_string();
    let body = match text.starts_with('{') {
        true => text.split_once('\n').map_or("", |(_, rest)| rest),
        false => &text,
    };
    let attributes = header.map(|h| h.scl_lines()).unwrap_or_default();
    let body = match (attributes.is_empty(), body.split_once('\n')) {
        (false, Some((heading, rest))) => format!("{heading}\n{}\n{rest}", attributes.join("\n")),
        _ => body.to_owned(),
    };
    format!("{}\n{body}", option_line(block.options))
}

/// Every option the code depends on, not only those the code shows: a
/// source without them compiles with the settings of the project it is
/// imported into. The values the lifter leaves unsaid are those of the
/// round tools' header (`tools/recompile_gate.py` HEADER), the ones
/// `Options::default` stands for.
fn option_line(options: Options) -> String {
    let flag = |on: bool| if on { 'y' } else { 'n' };
    format!(
        "{{Scl_OptimizeObjectCode:='{}'; Scl_SetOKFlag:='{}'; Scl_MonitorArrayLimits:='{}'; \
         Scl_CreateDebugInfo:='{}'}}",
        flag(!options.unoptimized),
        flag(options.ok_flag),
        flag(options.array_limits),
        flag(options.debug_info)
    )
}

/// One input a line: `BLOCK<TAB>FILE`, or `BLOCK<TAB>copy` for a block
/// taken over as the project holds it; first `BLOCK<TAB>library` for each
/// system block taken from the Standard Library. A block `compiles` refuses
/// is a copy too (a patch: the project holds it already).
fn order_text(
    order: &[Input],
    regenerated: &BTreeSet<String>,
    put_back: &BTreeSet<String>,
    library: &BTreeSet<String>,
    compiles: impl Fn(&Input) -> bool,
) -> String {
    let first = (library.iter()).map(|block| format!("{block}\t{LIBRARY}\r\n"));
    first
        .chain(order.iter().map(|input| {
            let how = match regenerated.contains(&input.block) {
                true => REGENERATE,
                false => input.file.as_deref().unwrap_or(COPY),
            };
            match (compiles(input), put_back.contains(&input.block)) {
                (false, _) => format!("{}\t{COPY}\r\n", input.block),
                (true, true) => format!("{}\t{how}\t{PUT_BACK}\r\n", input.block),
                (true, false) => format!("{}\t{how}\r\n", input.block),
            }
        }))
        .collect()
}

/// The files the last build wrote, by path; refused when `dir` holds
/// files but no build's record.
pub(super) fn previous_build(dir: &Path) -> Result<BTreeMap<String, String>, Failure> {
    let record = dir.join(RECORD);
    if !record.exists() {
        let empty = fs::read_dir(dir).map_or(true, |mut entries| entries.next().is_none());
        return match empty {
            true => Ok(BTreeMap::new()),
            false => Err(Failure::input(format!(
                "{}: the folder holds files but no {RECORD}: not a build, nothing written",
                dir.display()
            ))),
        };
    }
    let text = fs::read_to_string(&record).map_err(|e| io(&record, e))?;
    Ok(read_record(&text))
}

/// `files` written into `dir`, and the files of the previous build the
/// new one does not have removed.
pub(super) fn write_files(
    dir: &Path,
    previous: &BTreeMap<String, String>,
    files: &BTreeMap<String, Vec<u8>>,
) -> Result<(), Failure> {
    for (file, bytes) in files {
        let target = dir.join(file);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|e| io(&target, e))?;
        }
        fs::write(&target, bytes).map_err(|e| io(&target, e))?;
    }
    for gone in previous.keys().filter(|f| !files.contains_key(*f)) {
        let target = dir.join(gone);
        match fs::remove_file(&target) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(io(&target, e)),
            _ => {}
        }
    }
    // An import result describes the build it was made of: a folder whose
    // files changed loses it, or the next patch would compile again what
    // failed in an import of another build.
    for folder in changed_folders(previous, files) {
        let target = dir.join(folder).join(IMPORT_RESULT);
        match fs::remove_file(&target) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(io(&target, e)),
            _ => {}
        }
    }
    Ok(())
}

/// The first path component of every file written otherwise than
/// `previous` holds it, added or gone.
fn changed_folders<'a>(
    previous: &'a BTreeMap<String, String>,
    files: &'a BTreeMap<String, Vec<u8>>,
) -> std::collections::BTreeSet<&'a str> {
    let written = files
        .iter()
        .filter(|(file, bytes)| previous.get(*file) != Some(&hash_of(bytes)))
        .map(|(file, _)| file.as_str());
    let gone = previous
        .keys()
        .filter(|f| !files.contains_key(*f))
        .map(String::as_str);
    written
        .chain(gone)
        .filter_map(|file| file.split_once('/').map(|(folder, _)| folder))
        .collect()
}

pub(super) fn write_record(
    dir: &Path,
    project: &Path,
    proposed: bool,
    files: &BTreeMap<String, Vec<u8>>,
) -> Result<(), Failure> {
    let mut text = format!(
        "# Written by sclbench build: the files as built, a hash of each.\n\
         project = {:?}\nnames = {:?}\nproposed = {proposed}\n\n[files]\n",
        project.display().to_string(),
        names_mark(project)
    );
    for (file, bytes) in files {
        text += &format!("{file:?} = {:?}\n", hash_of(bytes));
    }
    let record = dir.join(RECORD);
    if let Some(parent) = record.parent() {
        fs::create_dir_all(parent).map_err(|e| io(&record, e))?;
    }
    fs::write(&record, text).map_err(|e| io(&record, e))
}

#[cfg(test)]
mod tests;
