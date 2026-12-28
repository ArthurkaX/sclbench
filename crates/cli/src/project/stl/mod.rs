//! `sclbench project stl`: one block decoded to STL, with its declaration
//! sections and project symbols, or its code bytes with `--raw`.

pub mod call_sites;
pub mod callers;
pub mod generate;
pub(in crate::project) mod source;
pub(in crate::project) mod stl_calls;
pub(in crate::project) mod stl_instance_inputs;
pub(in crate::project) mod stl_members;
pub(in crate::project) mod stl_staging;
pub mod sysif;
use self::stl_members::{Accesses, Touched, db_accesses};
use super::core::subblocks::{
    block_info, code_subblock, declaration_text_subblock, editor_record, holds_code, network_table,
};
use super::{
    core::naming::{InstanceNames, Names},
    db::{
        db_layout::{Access, DbLayout, Overrun, Overruns},
        db_source,
        known_blocks::known_blocks_with_instances,
        udt_source,
    },
    interfaces::{block_interface, declaration_texts, iec_named, udt_texts_for_project_many},
};
use crate::{exit::Failure, symbols::SymbolTable, text::hex_bytes};
use sclbench_mc7::{DecodedCode, Interface, ListingPart, NetworkTable};
use sclbench_s7p::{Block, BlockType, Subblock};
use std::borrow::Cow;
use std::{
    cell::{OnceCell, RefCell},
    collections::BTreeMap,
    path::Path,
    rc::Rc,
};

/// What `project stl` adds to each instruction line.
pub struct Annotations {
    /// The byte offset in the code subblock, before the line.
    pub offsets: bool,
    /// The address registers before the instruction, as a comment after it
    /// (`sclbench_mc7::RegisterFacts`).
    pub registers: bool,
    /// A DB's REAL values as literals that compile back to the same bits
    /// ([`sclbench_mc7::DbValue::exact`]), not as STEP 7 prints them: for
    /// sources a build compiles, never for text compared with STEP 7's.
    pub exact_reals: bool,
    /// Render labels in the neutral order-of-definition form (`M001`, ...)
    /// instead of their stored source names.
    pub ignore_label_names: bool,
    /// The actuals of a CALL as the STL editor's record keeps them (`P#DB100.DBX 10.0 BYTE 2`).
    /// Off, they are read from the code alone, as in a block that has no such record.
    pub written_calls: bool,
}

/// Where `project stl` puts its text: one block to stdout, or every block of
/// the selection into a directory.
pub enum Target<'a> {
    Block(&'a str),
    Out(&'a Path),
}

pub fn run(
    project: &Path,
    folder: Option<&str>,
    target: Target<'_>,
    names_from: &[String],
    raw: bool,
    annotations: &Annotations,
) -> Result<(), Failure> {
    let p = super::open(project)?;
    let symbols = SymbolTable::for_project(&p);
    let (blocks, applied) = super::named_blocks_in_used(&p, folder, names_from)?;
    let only = match &target {
        Target::Block(block) => Some(*block),
        Target::Out(_) => None,
    };
    if let Some(applied) = &applied {
        applied.print_pairs(|name| only.is_none_or(|block| name.eq_ignore_ascii_case(block)));
    }
    let udts = udt_texts_for_project_many(&p, folder, names_from)?;
    let names = super::program_names(project, &p, folder)?;
    // The selection reads every declaration of the folder (seconds on a
    // large project): a caller needing many blocks takes them all at once.
    let selection = Selection::new(&blocks, &udts, &symbols, &names);
    let block = match target {
        Target::Block(block) => block,
        Target::Out(dir) => return render_all(&blocks, &selection, dir, annotations),
    };
    let b = super::find_block(&blocks, block).ok_or_else(|| Failure::input("block not found"))?;
    let text = if raw {
        let s = code_subblock(b).ok_or_else(|| Failure::input("block has no subblock"))?;
        hex_bytes(&s.code)
    } else {
        render(b, &selection, annotations)?
    };
    outln!("{text}")
}

/// The text of one block for the online difference view: a code block's declarations and STL
/// as `project stl` prints them, or a DB's attributes, structure/types and initial values —
/// never its `BEGIN` actual values. `initial_values` is `None` for a code block, `Some(true)`
/// when a DB side has stored declarations (its initial values), else `Some(false)`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct DiffText {
    pub kind: &'static str,
    pub text: String,
    pub initial_values: Option<bool>,
    /// `--names-from` gave this block its declaration text (`Some(true)`), or
    /// its interface did not match the donor (`Some(false)`); absent without it and for a block
    /// that has its own declaration text and needs no names.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub names_from: Option<bool>,
    /// The code has generated labels (`Mnnn`), not stored source label names.
    pub generated_labels: bool,
}

/// Renders `block` for the online difference view; `without_initial_values` drops a DB's
/// `:=` initial values (for a side whose counterpart has none). `names_from` uses the same
/// donor naming as `project stl --names-from`; `ignore_label_names` renders labels in the
/// neutral order-of-definition form. A DB's text ends with a note that its `BEGIN` actual
/// values are left out and where `project stl` prints them: equal DB texts do not mean
/// equal actual values.
///
/// Two texts are compared line by line, so equal code must read alike on both sides: the
/// donor's symbols name the addresses and blocks of a side that has none (an upload), and the
/// CALLs' actuals are read from the code on every side.
pub fn diff_text(
    project: &Path,
    folder: Option<&str>,
    block: &str,
    without_initial_values: bool,
    names_from: Option<&str>,
    ignore_label_names: bool,
) -> Result<DiffText, Failure> {
    let p = super::open(project)?;
    let mut symbols = SymbolTable::for_project(&p);
    let mut blocks = super::blocks_in(&p, folder)?;
    let had_stored_text =
        super::find_block(&blocks, block).is_some_and(|b| declaration_text_subblock(b).is_some());
    let target_had_no_text = !had_stored_text;
    let names_list: Vec<String> = names_from.into_iter().map(str::to_owned).collect();
    if let Some(applied) = super::apply_names_from_used(&p, &mut blocks, &names_list)? {
        applied.print_pairs(|name| name.eq_ignore_ascii_case(block));
        let editor = super::find_block(&applied.blocks, block)
            .and_then(editor_record)
            .map(|record| record.symbols)
            .unwrap_or_default();
        symbols = applied.table.with_editor_symbols(&editor).into_owned();
    }
    let names_from_matched = names_from.filter(|_| target_had_no_text).map(|_| {
        super::find_block(&blocks, block).is_some_and(|b| declaration_text_subblock(b).is_some())
    });
    let udts = udt_texts_for_project_many(&p, folder, &names_list)?;
    let names = super::program_names(project, &p, folder)?;
    let selection = Selection::new(&blocks, &udts, &symbols, &names);
    let b = super::find_block(&blocks, block).ok_or_else(|| Failure::input("block not found"))?;
    if b.kind == BlockType::Db {
        let s = code_subblock(b).ok_or_else(|| Failure::input("block has no subblock"))?;
        let (text, initial_values) =
            selection.db_diff_text(b, s, without_initial_values, had_stored_text);
        let name = format!("{}{}", b.kind, b.number);
        let text = format!(
            "{text}\n// BEGIN actual values are not shown here: equal DB texts can still differ in \
             values; `sclbench project stl` on {name} prints them"
        );
        return Ok(DiffText {
            kind: "db",
            text,
            initial_values: Some(initial_values),
            names_from: names_from_matched,
            generated_labels: false,
        });
    }
    let rendered = render_info(
        b,
        &selection,
        &Annotations {
            offsets: false,
            registers: false,
            exact_reals: false,
            ignore_label_names,
            written_calls: false,
        },
    )?;
    Ok(DiffText {
        kind: "stl",
        text: rendered.text,
        initial_values: None,
        names_from: names_from_matched,
        generated_labels: rendered.generated_labels,
    })
}

/// Prints [`diff_text`]: JSON with `--json`, else the text as it stands.
pub fn run_diff_text(
    project: &Path,
    folder: Option<&str>,
    block: &str,
    without_initial_values: bool,
    names_from: Option<&str>,
    ignore_label_names: bool,
    json: bool,
) -> Result<(), Failure> {
    let answer = diff_text(
        project,
        folder,
        block,
        without_initial_values,
        names_from,
        ignore_label_names,
    )?;
    if json {
        let line = serde_json::to_string(&answer)
            .map_err(|e| Failure::input(format!("diff-text JSON: {e}")))?;
        outln!("{line}")
    } else {
        outln!("{}", answer.text)
    }
}

/// Renders the SFCs and SFBs of one folder for the Standard Library table
/// (`sclbench sysif build`), exactly as `project stl --folder F --out DIR`
/// renders them; a block that fails to decode is skipped as it writes no
/// file there.
pub(crate) fn render_library_blocks(
    project_path: &Path,
    project: &sclbench_s7p::Project,
    folder: &str,
) -> Result<Vec<(BlockType, u32, String)>, Failure> {
    let symbols = SymbolTable::for_project(project);
    let (blocks, _) = super::named_blocks_in_used(project, Some(folder), &[])?;
    let udts = udt_texts_for_project_many(project, Some(folder), &[])?;
    let names = super::program_names(project_path, project, Some(folder))?;
    let selection = Selection::new(&blocks, &udts, &symbols, &names);
    let annotations = Annotations {
        offsets: false,
        registers: false,
        exact_reals: false,
        ignore_label_names: false,
        written_calls: true,
    };
    let mut out = Vec::new();
    for b in &blocks {
        if !matches!(b.kind, BlockType::Sfc | BlockType::Sfb) {
            continue;
        }
        if let Ok(text) = render(b, &selection, &annotations) {
            out.push((b.kind, b.number, text));
        }
    }
    Ok(out)
}

/// Every block into `dir/NAME.awl` (FC12.awl, DB5.awl), a status line
/// per block. `dir` must be empty or new: a file left by an earlier run
/// would read as a block this run decoded.
fn render_all(
    blocks: &[Block],
    selection: &Selection<'_>,
    dir: &Path,
    annotations: &Annotations,
) -> Result<(), Failure> {
    let failure = |error: std::io::Error| Failure::input(format!("{}: {error}", dir.display()));
    std::fs::create_dir_all(dir).map_err(failure)?;
    if std::fs::read_dir(dir).map_err(failure)?.next().is_some() {
        return Err(Failure::input(format!(
            "{}: not empty; decode into an empty or new directory",
            dir.display()
        )));
    }
    let (mut written, mut failed) = (0, 0);
    for b in blocks {
        let name = format!("{}{}", b.kind, b.number);
        match render(b, selection, annotations) {
            Ok(text) => {
                let path = dir.join(format!("{name}.awl"));
                std::fs::write(&path, format!("{text}\n"))
                    .map_err(|error| Failure::input(format!("{}: {error}", path.display())))?;
                written += 1;
                outln!("{name}\tdecoded")?;
            }
            Err(error) => {
                failed += 1;
                outln!("{name}\tfailed\t{}", error.message())?;
            }
        }
    }
    outln!("total\t{written} decoded\t{failed} failed")
}

/// What decoding one block needs of the rest of its selection.
pub(in crate::project) struct Selection<'a> {
    pub udts: &'a BTreeMap<u16, String>,
    texts: BTreeMap<String, String>,
    known: sclbench_mc7::Blocks,
    /// Made at the first source asked for.
    source_known: OnceCell<sclbench_mc7::Blocks>,
    /// The project's table with the layer's symbol names in it.
    symbols: Cow<'a, SymbolTable>,
    pub names: &'a Names,
    instances: InstanceNames,
    blocks: &'a [Block],
    /// The DBs laid out so far, for the STL comments on their members.
    layouts: RefCell<BTreeMap<u16, Option<Rc<DbLayout>>>>,
    /// The accesses past a DB's end the comments have met.
    overruns: Overruns,
}

/// What every worker's [`Selection`] shares: the block facts read once.
pub(in crate::project) struct SelectionTemplate<'a> {
    udts: &'a BTreeMap<u16, String>,
    texts: BTreeMap<String, String>,
    known: sclbench_mc7::Blocks,
    symbols: Cow<'a, SymbolTable>,
    names: &'a Names,
    instances: InstanceNames,
    blocks: &'a [Block],
}

impl<'a> SelectionTemplate<'a> {
    /// A selection of the same blocks with its own layout caches.
    pub(in crate::project) fn selection(&self) -> Selection<'a> {
        Selection {
            udts: self.udts,
            texts: self.texts.clone(),
            known: self.known.clone(),
            source_known: OnceCell::new(),
            symbols: self.symbols.clone(),
            names: self.names,
            instances: self.instances.clone(),
            blocks: self.blocks,
            layouts: RefCell::default(),
            overruns: Overruns::default(),
        }
    }
}

/// Counts `Selection::new` calls on this thread in tests, so a build test
/// can require that it makes one selection for the whole program.
#[cfg(test)]
pub(in crate::project) mod selection_count {
    use std::cell::Cell;

    thread_local! {
        static MADE: Cell<usize> = const { Cell::new(0) };
    }

    pub(in crate::project) fn made() {
        MADE.with(|count| count.set(count.get() + 1));
    }

    pub(in crate::project) fn take() -> usize {
        MADE.with(|count| count.replace(0))
    }
}

impl<'a> Selection<'a> {
    pub fn new(
        blocks: &'a [Block],
        udts: &'a BTreeMap<u16, String>,
        symbols: &'a SymbolTable,
        names: &'a Names,
    ) -> Self {
        #[cfg(test)]
        selection_count::made();
        let texts = declaration_texts(blocks, udts);
        let instances = InstanceNames::of(names, blocks, udts);
        let known = known_blocks_with_instances(blocks, udts, &texts, names, &instances);
        let symbols_layer = symbols.with_layer(names.globals());
        Selection {
            udts,
            texts,
            known,
            source_known: OnceCell::new(),
            symbols: symbols_layer,
            names,
            instances,
            blocks,
            layouts: RefCell::default(),
            overruns: Overruns::default(),
        }
    }

    /// The immutable part of this selection, to make one for each worker
    /// without reading the blocks' facts again.
    pub(in crate::project) fn template(&self) -> SelectionTemplate<'_> {
        SelectionTemplate {
            udts: self.udts,
            texts: self.texts.clone(),
            known: self.known.clone(),
            symbols: self.symbols.clone(),
            names: self.names,
            instances: self.instances.clone(),
            blocks: self.blocks,
        }
    }

    /// Whether the layer has names for block `block`.
    pub(in crate::project) fn block_has_names(&self, block: &str) -> bool {
        self.names.has_names(block)
    }

    /// The UDT texts the selection decodes against.
    pub(in crate::project) fn udt_texts(&self) -> &BTreeMap<u16, String> {
        self.udts
    }

    /// Block `b`'s interface under the layer's names, the members of its
    /// multi-instances named as their FBs of the selection name them.
    pub(in crate::project) fn interface(&self, b: &Block, code: &Subblock) -> Interface {
        let mut interface = block_interface(b, code, self.udts, self.names);
        sclbench_mc7::name_instances(&mut interface, &self.known);
        interface
    }

    /// `code` decoded against `interface` and the blocks of the selection.
    pub(in crate::project) fn decode(
        &self,
        code: &[u8],
        interface: &Interface,
        network_table: Option<&NetworkTable>,
    ) -> DecodedCode {
        sclbench_mc7::decode_code(code, interface, &self.known, network_table)
    }

    /// The blocks a source to compile is decoded against
    /// ([`Blocks::for_sources`]).
    fn source_known(&self) -> &sclbench_mc7::Blocks {
        self.source_known.get_or_init(|| self.known.for_sources())
    }

    /// DB `b`'s source.
    fn db_source(&self, b: &Block, code: &Subblock, exact_reals: bool) -> String {
        db_source::render(b, code, &self.texts, &self.instances, exact_reals)
    }

    /// Every `BEGIN` value path of a final DB source that does not exist
    /// in its declaration, before a build writes it.
    pub(in crate::project) fn db_source_missing(
        &self,
        b: &Block,
        code: &Subblock,
        source: &str,
    ) -> Vec<String> {
        db_source::source_missing_paths(source, b, code, &self.texts, &self.instances)
    }

    /// DB `b`'s difference text (attributes, structure/types, initial values if available,
    /// never the `BEGIN` actual values).
    fn db_diff_text(
        &self,
        b: &Block,
        code: &Subblock,
        without_initial: bool,
        had_stored_text: bool,
    ) -> (String, bool) {
        db_source::diff_text(b, code, &self.instances, without_initial, had_stored_text)
    }

    /// The selection's symbols with those a block's editor record keeps.
    fn symbols_with<'s>(
        &'s self,
        editor: &'s [sclbench_mc7::EditorSymbol],
    ) -> Cow<'s, SymbolTable> {
        self.symbols.with_editor_symbols(editor)
    }

    /// DB `db` of the selection laid out under the layer's names; `None`
    /// for a DB the folder lacks or whose layout is not known.
    pub fn db_layout(&self, db: u16) -> Option<Rc<DbLayout>> {
        if let Some(known) = self.layouts.borrow().get(&db) {
            return known.clone();
        }
        let layout = self
            .blocks
            .iter()
            .find(|b| b.kind == BlockType::Db && b.number == u32::from(db))
            .and_then(|b| DbLayout::of(b, &self.texts, &self.instances, self.symbols.db_symbol(db)))
            .map(Rc::new);
        self.layouts.borrow_mut().insert(db, layout.clone());
        layout
    }

    /// The accesses past a DB's end commented since the last call.
    pub fn take_overruns(&self) -> Vec<Overrun> {
        self.overruns.take()
    }

    /// What the STL comment says of an access: the member there, or why it
    /// is no one member. Nothing for a DB without a known layout, or where
    /// the line shows the member already.
    pub(in crate::project) fn member_comment(&self, touched: &Touched) -> Option<String> {
        let layout = self.db_layout(touched.address.db)?;
        let access = Access {
            width: touched.address.width,
            byte: usize::from(touched.address.byte),
            bit: touched.address.bit,
        };
        self.overruns.see(&layout, access);
        if touched.shown_when_symbolic && layout.symbol.is_some() {
            return None;
        }
        Some(layout.comment_at(access))
    }
}

/// Where the sections of a callee's formals are asked for.
pub(in crate::project) trait FormalSections {
    fn formal_section(
        &self,
        kind: sclbench_mc7::BlockKind,
        number: u16,
        formal: &str,
    ) -> Option<sclbench_mc7::Section>;
}

impl FormalSections for sclbench_mc7::Blocks {
    fn formal_section(
        &self,
        kind: sclbench_mc7::BlockKind,
        number: u16,
        formal: &str,
    ) -> Option<sclbench_mc7::Section> {
        sclbench_mc7::Blocks::formal_section(self, kind, number, formal)
    }
}

impl FormalSections for Selection<'_> {
    fn formal_section(
        &self,
        kind: sclbench_mc7::BlockKind,
        number: u16,
        formal: &str,
    ) -> Option<sclbench_mc7::Section> {
        self.known.formal_section(kind, number, formal)
    }
}

impl self::stl_staging::Formals for Selection<'_> {
    /// The formals of the FC or SFC a `UC` calls, read from its record; an
    /// SFC the folder lacks (an upload holds none: synthetic holdout D,
    /// FC245 calling SFC 20) or holds as a stub without formals, from
    /// STEP 7's own table, as the lifter takes it (`program::system_block`).
    fn formals(
        &self,
        kind: sclbench_mc7::BlockKind,
        number: u16,
    ) -> Option<Vec<sclbench_mc7::CallFormal>> {
        let wanted = match kind {
            sclbench_mc7::BlockKind::Fc => BlockType::Fc,
            sclbench_mc7::BlockKind::Sfc => BlockType::Sfc,
            _ => return None,
        };
        let recorded = self
            .blocks
            .iter()
            .find(|b| b.kind == wanted && b.number == u32::from(number))
            .and_then(|b| {
                let s = code_subblock(b)?;
                Some(block_interface(b, s, self.udts, self.names).call_formals())
            });
        match (recorded, wanted) {
            (Some(formals), _) if !formals.is_empty() => Some(formals),
            (recorded, BlockType::Sfc) => sclbench_mc7::Interface::system_function(number)
                .or_else(|| sclbench_mc7::Interface::library_function(number))
                .map(|interface| interface.call_formals())
                .or(recorded),
            (recorded, _) => recorded,
        }
    }
}

/// A rendered text and whether its code had generated labels.
struct Rendered {
    text: String,
    generated_labels: bool,
}

/// Block `b` as `project stl` prints it: a UDT's or DB's source, or a code
/// block's declaration sections and STL listing.
pub(in crate::project) fn render(
    b: &Block,
    selection: &Selection<'_>,
    annotations: &Annotations,
) -> Result<String, Failure> {
    render_info(b, selection, annotations).map(|rendered| rendered.text)
}

fn render_info(
    b: &Block,
    selection: &Selection<'_>,
    annotations: &Annotations,
) -> Result<Rendered, Failure> {
    if let Some(source) = data_source(b, selection, annotations.exact_reals)? {
        return Ok(Rendered {
            text: source,
            generated_labels: false,
        });
    }
    let (text, generated_labels) = code_text(b, selection, annotations)?;
    let text = if text.declarations.is_empty() {
        text.code
    } else {
        format!("{}\n\n{}", text.declarations, text.code)
    };
    Ok(Rendered {
        text,
        generated_labels,
    })
}

/// A block's text in the two parts the STEP 7 editors show apart: the
/// declarations above, the code (or a DB's values) below.
pub struct BlockText {
    pub declarations: String,
    pub code: String,
}

impl BlockText {
    /// An SCL or DB source cut where its `BEGIN` line starts the code.
    pub fn split(source: &str) -> Self {
        let mut offset = 0;
        for line in source.split_inclusive('\n') {
            if line.trim().eq_ignore_ascii_case("BEGIN") {
                return BlockText {
                    declarations: source[..offset].trim_end().to_owned(),
                    code: source[offset..].to_owned(),
                };
            }
            offset += line.len();
        }
        BlockText {
            declarations: source.to_owned(),
            code: String::new(),
        }
    }
}

/// Block `b` as [`render`] shows it, in its two parts.
pub(in crate::project) fn render_parts(
    b: &Block,
    selection: &Selection<'_>,
    annotations: &Annotations,
) -> Result<BlockText, Failure> {
    match data_source(b, selection, annotations.exact_reals)? {
        Some(source) => Ok(BlockText::split(&source)),
        None => code_text(b, selection, annotations).map(|(text, _)| text),
    }
}

/// The source of a UDT or DB; `None` for a code block.
fn data_source(
    b: &Block,
    selection: &Selection<'_>,
    exact_reals: bool,
) -> Result<Option<String>, Failure> {
    if b.kind == sclbench_s7p::BlockType::Udt {
        return udt_source::render(b)
            .map(Some)
            .ok_or_else(|| Failure::input("the project keeps no source text for this UDT"));
    }
    if b.kind == sclbench_s7p::BlockType::Db {
        let s = code_subblock(b).ok_or_else(|| Failure::input("block has no subblock"))?;
        return Ok(Some(selection.db_source(b, s, exact_reals)));
    }
    Ok(None)
}

/// A code block's declarations as a build writes them for the import.
pub struct Declarations {
    /// The declaration sections, with the initial values the record holds
    /// unless some did not decode.
    pub text: String,
    /// Some initial value did not decode: the text carries none.
    pub unread: bool,
    /// An upload's IEC stub named from the library's text, as the lifter
    /// names it in its calls (`FC6(IN := ..)`): STEP 7's generated source
    /// declares it positionally (`IN0`), and the lifted calls do not compile
    /// against that (megaimp13: FC73, FC193, FC254, FC255, FC294, FC296).
    pub library_names: bool,
}

/// A code block's declaration sections with the initial values its record
/// holds, and whether some of them did not decode (then none is written).
pub(in crate::project) fn declarations_with_values(
    b: &Block,
    selection: &Selection<'_>,
) -> Result<Declarations, Failure> {
    let s = code_subblock(b).ok_or_else(|| Failure::input("block has no subblock"))?;
    let interface = selection.interface(b, s);
    let positional = interface.var_sections();
    let interface = iec_named(b, interface);
    let library_names = interface.var_sections() != positional;
    let unread = interface.initial_values().is_none();
    let text = if unread {
        interface.var_sections()
    } else {
        interface.var_sections_with_initial_values()
    };
    Ok(Declarations {
        text,
        unread,
        library_names,
    })
}

/// Where the code of block `b` reaches a DB and the calls it makes; `None`
/// for a block holding no code (a DB, a UDT, a system block's stub).
pub(in crate::project) fn db_reaches(
    b: &Block,
    selection: &Selection<'_>,
) -> Option<self::stl_members::Code> {
    let s = code_subblock(b).filter(|_| holds_code(b))?;
    let interface = selection.interface(b, s);
    let network_table = network_table(b, s);
    let decoded = selection.decode(&s.code, &interface, network_table.as_ref());
    let block_dbs = (interface.declarations().iter())
        .filter(|d| d.section.is_formal() && d.ty == sclbench_mc7::DataType::BlockDb)
        .map(|d| d.name.clone())
        .collect();
    let entry = self::stl_members::Entry {
        instance: b.kind == BlockType::Fb,
        block_dbs: &block_dbs,
    };
    Some(self::stl_members::db_reaches(&decoded.instructions, &entry))
}

/// A code block's declaration sections and STL listing, and whether its
/// code had generated labels before any neutralization.
fn code_text(
    b: &Block,
    selection: &Selection<'_>,
    annotations: &Annotations,
) -> Result<(BlockText, bool), Failure> {
    let s = code_subblock(b).ok_or_else(|| Failure::input("block has no subblock"))?;
    let interface = selection.interface(b, s);
    let mut declarations = interface.var_sections();
    if let Some(info) = block_info(b) {
        let prefix = block_heading(&info);
        declarations = match declarations.is_empty() {
            true => prefix,
            false => format!("{prefix}\n{declarations}"),
        };
    }
    let network_table = network_table(b, s).map(|table| match annotations.written_calls {
        true => table,
        false => table.with_written_calls(None),
    });
    let editor_symbols = editor_record(b)
        .map(|record| record.symbols)
        .unwrap_or_default();
    let symbols = selection.symbols_with(&editor_symbols);
    let sclbench_mc7::DecodedCode {
        instructions: mut decoded,
        statement_spans,
        registers,
        ..
    } = selection.decode(
        // A VAT's table or a system block's stub is no listing.
        if holds_code(b) { &s.code } else { &[] },
        &interface,
        network_table.as_ref(),
    );
    let generated_labels = sclbench_mc7::has_generated_labels(&decoded);
    if annotations.ignore_label_names {
        sclbench_mc7::neutralize_labels(&mut decoded);
    }
    let starts = network_table
        .as_ref()
        .map(sclbench_mc7::NetworkTable::starts)
        .unwrap_or_default();
    let mut accesses = db_accesses(&decoded, &starts).into_iter();
    let mut staged =
        self::stl_staging::staged_actuals(&decoded, &starts, &interface, selection).into_iter();
    let mut reached = decoded
        .iter()
        .map(|i| {
            let (operand, before) = i.operand().zip(registers.before(i.offset))?;
            interface.reached(operand, before).map(|r| r.to_string())
        })
        .collect::<Vec<_>>()
        .into_iter();
    let lines = sclbench_mc7::listing_with_spans(
        decoded,
        &statement_spans,
        network_table.as_ref(),
        Some(&symbols.global()),
    );
    let mut current: Option<InstructionComments> = None;
    let mut listing = Vec::with_capacity(lines.len());
    for line in &lines {
        let Some(offset) = line.offset else {
            listing.push(line.text.clone());
            continue;
        };
        let part = line.part.unwrap_or(ListingPart { index: 0, count: 1 });
        if part.index == 0 {
            let registers = annotations
                .registers
                .then(|| registers.before(offset).map(register_comment))
                .flatten();
            current = Some(InstructionComments {
                accesses: accesses.next().unwrap_or_default(),
                staged: staged.next().unwrap_or_default(),
                reached: reached.next().flatten(),
                registers,
            });
        }
        let generated = current
            .as_ref()
            .map(|comments| comments.generated(part, selection))
            .unwrap_or_default();
        let stored = (!line.comments.is_empty()).then(|| line.comments.join("; "));
        let mut text = format_listing_line(&line.text, stored, generated);
        if annotations.offsets && part.index == 0 {
            text = format!("{offset:#06x}  {}", text.trim_start());
        }
        listing.push(text);
    }
    Ok((
        BlockText {
            declarations,
            code: listing.join("\n"),
        },
        generated_labels,
    ))
}

/// The generated comments after one instruction's rendered lines.
struct InstructionComments {
    accesses: Accesses,
    /// What the staging says of the actuals of a `UC` with a parameter list.
    staged: Vec<(usize, String)>,
    /// The member an access through AR1 or AR2 reaches, where the
    /// registers say where (`sclbench_mc7::Interface::reached`).
    reached: Option<String>,
    registers: Option<String>,
}

impl InstructionComments {
    /// The generated comments of the rendered line `part`: an actual's on its
    /// argument's line, the operand's and the registers on the last line.
    fn generated(&self, part: ListingPart, selection: &Selection<'_>) -> Vec<String> {
        let mut comments = Vec::new();
        if part.index > 0 {
            let arg = part.index - 1;
            for (index, touched) in &self.accesses.args {
                if *index == arg
                    && let Some(comment) = selection.member_comment(touched)
                {
                    comments.push(comment);
                }
            }
            for (index, note) in &self.staged {
                if *index == arg {
                    comments.push(note.clone());
                }
            }
        }
        if part.index + 1 == part.count {
            if let Some(touched) = self.accesses.operand.as_ref()
                && let Some(comment) = selection.member_comment(touched)
            {
                comments.push(comment);
            }
            comments.extend(self.reached.clone());
            comments.extend(self.registers.clone());
        }
        comments
    }
}

/// One rendered instruction line with its stored and generated comments.
fn format_listing_line(line: &str, stored: Option<String>, generated: Vec<String>) -> String {
    match (stored, generated.is_empty()) {
        (Some(stored), true) => format!("{line}  //{stored}"),
        (Some(stored), false) => format!("{line}  //{stored}; {}", generated.join("; ")),
        (None, true) => line.to_owned(),
        (None, false) => format!("{line}  // {}", generated.join("; ")),
    }
}

/// The block title and comment lines as STEP 7 generated source writes them:
/// `TITLE =<title>`, then one `//<comment line>` per line of the block
/// comment (whose stored text ends each line with a newline).
fn block_heading(info: &sclbench_mc7::BlockInfo) -> String {
    let mut heading = format!("TITLE ={}", info.title);
    if !info.comment.is_empty() {
        let body = info.comment.strip_suffix('\n').unwrap_or(&info.comment);
        for line in body.split('\n') {
            heading.push_str("\n//");
            heading.push_str(line);
        }
    }
    heading
}

fn register_comment(state: sclbench_mc7::RegisterState) -> String {
    match state {
        sclbench_mc7::RegisterState::Unreachable => "unreachable".to_owned(),
        sclbench_mc7::RegisterState::Reachable(registers) => {
            format!("AR1={} AR2={}", registers.ar1, registers.ar2)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::BlockText;

    #[test]
    fn split_cuts_at_the_begin_line() {
        // (source, declarations, code)
        let cases = [
            (
                "FUNCTION FC1 : VOID\nVAR_INPUT\n  a : INT;\nEND_VAR\n\nBEGIN\n  a := 1;\nEND_FUNCTION\n",
                "FUNCTION FC1 : VOID\nVAR_INPUT\n  a : INT;\nEND_VAR",
                "BEGIN\n  a := 1;\nEND_FUNCTION\n",
            ),
            (
                "DATA_BLOCK DB1\nSTRUCT\n  x : INT;\nEND_STRUCT;\nbegin\r\n  x := 1;\r\n",
                "DATA_BLOCK DB1\nSTRUCT\n  x : INT;\nEND_STRUCT;",
                "begin\r\n  x := 1;\r\n",
            ),
            // BEGIN inside a name is not the keyword line
            (
                "VAR BEGINNER : INT; END_VAR\n",
                "VAR BEGINNER : INT; END_VAR\n",
                "",
            ),
        ];
        for (source, declarations, code) in cases {
            let text = BlockText::split(source);
            assert_eq!(
                (text.declarations.as_str(), text.code.as_str()),
                (declarations, code)
            );
        }
    }
}
