//! `sclbench project stl`: one block decoded to STL, with its declaration
//! sections and project symbols, or its code bytes with `--raw`.

use super::{
    db_layout::{Access, DbLayout, Overrun, Overruns},
    db_source,
    interfaces::{block_interface, declaration_texts, iec_named, udt_texts_for_project},
    known_blocks::known_blocks,
    names::{InstanceNames, Names},
    stl_members::{Accesses, Touched, db_accesses},
    subblocks::{code_subblock, editor_record, holds_code, network_table},
    udt_source,
};
use crate::{exit::Failure, symbols::SymbolTable, text::hex_bytes};
use sclbench_mc7::{DecodedCode, Interface, NetworkTable};
use sclbench_s7p::{Block, BlockType, Subblock};
use std::borrow::Cow;
use std::{cell::RefCell, collections::BTreeMap, path::Path, rc::Rc};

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
    names_from: Option<&str>,
    raw: bool,
    annotations: &Annotations,
) -> Result<(), Failure> {
    let p = super::open(project)?;
    let symbols = SymbolTable::for_project(&p);
    let blocks = super::named_blocks_in(&p, folder, names_from)?;
    let udts = udt_texts_for_project(&p, folder, names_from)?;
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
pub(super) struct Selection<'a> {
    pub udts: &'a BTreeMap<u16, String>,
    texts: BTreeMap<String, String>,
    known: sclbench_mc7::Blocks,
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

impl<'a> Selection<'a> {
    pub fn new(
        blocks: &'a [Block],
        udts: &'a BTreeMap<u16, String>,
        symbols: &'a SymbolTable,
        names: &'a Names,
    ) -> Self {
        let texts = declaration_texts(blocks, udts);
        let known = known_blocks(blocks, udts, &texts, names);
        Selection {
            udts,
            texts,
            known,
            symbols: symbols.with_layer(names.globals()),
            names,
            instances: InstanceNames::of(names, blocks, udts),
            blocks,
            layouts: RefCell::default(),
            overruns: Overruns::default(),
        }
    }

    /// Block `b`'s interface under the layer's names, the members of its
    /// multi-instances named as their FBs of the selection name them.
    pub(super) fn interface(&self, b: &Block, code: &Subblock) -> Interface {
        let mut interface = block_interface(b, code, self.udts, self.names);
        sclbench_mc7::name_instances(&mut interface, &self.known);
        interface
    }

    /// `code` decoded against `interface` and the blocks of the selection.
    pub(super) fn decode(
        &self,
        code: &[u8],
        interface: &Interface,
        network_table: Option<&NetworkTable>,
    ) -> DecodedCode {
        sclbench_mc7::decode_code(code, interface, &self.known, network_table)
    }

    /// DB `b`'s source.
    fn db_source(&self, b: &Block, code: &Subblock, exact_reals: bool) -> String {
        db_source::render(b, code, &self.texts, &self.instances, exact_reals)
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
    pub(super) fn member_comment(&self, touched: &Touched) -> Option<String> {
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
pub(super) trait FormalSections {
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

impl super::stl_staging::Formals for Selection<'_> {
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

/// Block `b` as `project stl` prints it: a UDT's or DB's source, or a code
/// block's declaration sections and STL listing.
pub(super) fn render(
    b: &Block,
    selection: &Selection<'_>,
    annotations: &Annotations,
) -> Result<String, Failure> {
    if let Some(source) = data_source(b, selection, annotations.exact_reals)? {
        return Ok(source);
    }
    let text = code_text(b, selection, annotations)?;
    Ok(if text.declarations.is_empty() {
        text.code
    } else {
        format!("{}\n\n{}", text.declarations, text.code)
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
pub(super) fn render_parts(
    b: &Block,
    selection: &Selection<'_>,
    annotations: &Annotations,
) -> Result<BlockText, Failure> {
    match data_source(b, selection, annotations.exact_reals)? {
        Some(source) => Ok(BlockText::split(&source)),
        None => code_text(b, selection, annotations),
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
pub(super) fn declarations_with_values(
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
pub(super) fn db_reaches(b: &Block, selection: &Selection<'_>) -> Option<super::stl_members::Code> {
    let s = code_subblock(b).filter(|_| holds_code(b))?;
    let interface = selection.interface(b, s);
    let network_table = network_table(b, s);
    let decoded = selection.decode(&s.code, &interface, network_table.as_ref());
    let block_dbs = (interface.declarations().iter())
        .filter(|d| d.section.is_formal() && d.ty == sclbench_mc7::DataType::BlockDb)
        .map(|d| d.name.clone())
        .collect();
    let entry = super::stl_members::Entry {
        instance: b.kind == BlockType::Fb,
        block_dbs: &block_dbs,
    };
    Some(super::stl_members::db_reaches(
        &decoded.instructions,
        &entry,
    ))
}

/// A code block's declaration sections and STL listing.
fn code_text(
    b: &Block,
    selection: &Selection<'_>,
    annotations: &Annotations,
) -> Result<BlockText, Failure> {
    let s = code_subblock(b).ok_or_else(|| Failure::input("block has no subblock"))?;
    let interface = selection.interface(b, s);
    let declarations = interface.var_sections();
    let network_table = network_table(b, s);
    let editor_symbols = editor_record(b)
        .map(|record| record.symbols)
        .unwrap_or_default();
    let symbols = selection.symbols_with(&editor_symbols);
    let sclbench_mc7::DecodedCode {
        instructions: decoded,
        registers,
        ..
    } = selection.decode(
        // A VAT's table or a system block's stub is no listing.
        if holds_code(b) { &s.code } else { &[] },
        &interface,
        network_table.as_ref(),
    );
    let starts = network_table
        .as_ref()
        .map(sclbench_mc7::NetworkTable::starts)
        .unwrap_or_default();
    let mut accesses = db_accesses(&decoded, &starts).into_iter();
    let mut staged =
        super::stl_staging::staged_actuals(&decoded, &starts, &interface, selection).into_iter();
    let mut reached = decoded
        .iter()
        .map(|i| {
            let (operand, before) = i.operand().zip(registers.before(i.offset))?;
            interface.reached(operand, before).map(|r| r.to_string())
        })
        .collect::<Vec<_>>()
        .into_iter();
    let lines = sclbench_mc7::listing(decoded, network_table.as_ref(), Some(&symbols.global()));
    let listing = lines
        .iter()
        .map(|line| {
            let Some(offset) = line.offset else {
                return line.text.clone();
            };
            let registers = annotations
                .registers
                .then(|| registers.before(offset).map(register_comment))
                .flatten();
            let comments = LineComments {
                accesses: accesses.next().unwrap_or_default(),
                staged: staged.next().unwrap_or_default(),
                reached: reached.next().flatten(),
                registers,
            };
            let text = comments.apply(&line.text, selection);
            match annotations.offsets {
                true => format!("{offset:#06x}  {}", text.trim_start()),
                false => text,
            }
        })
        .collect::<Vec<_>>();
    Ok(BlockText {
        declarations,
        code: listing.join("\n"),
    })
}

/// The comments after one instruction's lines.
struct LineComments {
    accesses: Accesses,
    /// What the staging says of the actuals of a `UC` with a parameter list.
    staged: Vec<(usize, String)>,
    /// The member an access through AR1 or AR2 reaches, where the
    /// registers say where (`sclbench_mc7::Interface::reached`).
    reached: Option<String>,
    registers: Option<String>,
}

impl LineComments {
    /// `text` (one line, or a CALL's: the call, then one line per
    /// argument) with the members it touches and the registers in comments:
    /// the operand's and the registers on the last line, an actual's on its
    /// argument's line.
    fn apply(self, text: &str, selection: &Selection<'_>) -> String {
        let mut lines = text
            .split('\n')
            .map(|line| (line.to_owned(), Vec::new()))
            .collect::<Vec<_>>();
        for (index, touched) in &self.accesses.args {
            if let (Some(line), Some(comment)) =
                (lines.get_mut(index + 1), selection.member_comment(touched))
            {
                line.1.push(comment);
            }
        }
        for (index, note) in self.staged {
            if let Some(line) = lines.get_mut(index + 1) {
                line.1.push(note);
            }
        }
        if let Some(last) = lines.last_mut() {
            let operand = self.accesses.operand.as_ref();
            last.1
                .extend(operand.and_then(|t| selection.member_comment(t)));
            last.1.extend(self.reached);
            last.1.extend(self.registers);
        }
        lines
            .into_iter()
            .map(|(line, comments)| match comments.is_empty() {
                true => line,
                false => format!("{line}  // {}", comments.join("; ")),
            })
            .collect::<Vec<_>>()
            .join("\n")
    }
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
