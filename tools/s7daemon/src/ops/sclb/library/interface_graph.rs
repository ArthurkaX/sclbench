//! Which blocks a compiled source needs the interface of: direct block names and symbols in the
//! source text, then the blocks named by project block interfaces (`VAR`/`STAT` multi-instances,
//! UDTs and a DB's base block), read from the project files with `sclbench-mc7`'s SSBPART decoder.
//! No COM: a block whose interface cannot be read is reported, so the caller can fall back to
//! swapping every undeclared system block.

use crate::blocks::parse_any_block;
use crate::desktop::selection::ProgramRef;
use sclbench_awl::{Comments, Kind, Lexeme, lexemes};
use sclbench_mc7::{BlockKind, DbOrigin, Interface, db_origin};
use sclbench_s7p::{Block, BlockType, Dbf, Project, S7Program, SubblockKind, symbol_rows};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// What a block's interface names, or `None` when the interface is absent or unreadable.
pub(crate) type ProjectRefs = BTreeMap<String, Option<BTreeSet<String>>>;

const PREFIXES: [&str; 8] = ["OB", "FB", "FC", "DB", "UDT", "SFB", "SFC", "VAT"];

/// Block names written directly (`FB108`, `FB 108`, `SFB4`) or as symbols, resolved through
/// `symbols` (lower-case symbol -> block). Comments, pragmas and string literals name nothing.
pub(crate) fn references(text: &str, symbols: &BTreeMap<String, String>) -> BTreeSet<String> {
    let toks: Vec<Lexeme> = lexemes(text.as_bytes(), Comments::All).collect();
    let mut refs = BTreeSet::new();
    for (i, token) in toks.iter().enumerate() {
        let raw = &text[token.start..token.end];
        match token.kind {
            Kind::Word => {
                if let Some(block) = parse_any_block(raw) {
                    refs.insert(block);
                }
                if let Some(block) = symbols.get(&raw.to_ascii_lowercase()) {
                    refs.insert(block.clone());
                }
                if PREFIXES.iter().any(|p| raw.eq_ignore_ascii_case(p)) {
                    let mut j = i + 1;
                    while j < toks.len() && toks[j].kind == Kind::Space {
                        j += 1;
                    }
                    if j < toks.len() && j > i + 1 && toks[j].kind == Kind::Number {
                        let number = &text[toks[j].start..toks[j].end];
                        if number.bytes().all(|b| b.is_ascii_digit())
                            && let Some(block) =
                                parse_any_block(&format!("{}{number}", raw.to_ascii_uppercase()))
                        {
                            refs.insert(block);
                        }
                    }
                }
            }
            Kind::Symbol => {
                let inner = raw
                    .strip_prefix('"')
                    .and_then(|r| r.strip_suffix('"'))
                    .unwrap_or(raw);
                if let Some(block) = symbols.get(&inner.to_ascii_lowercase()) {
                    refs.insert(block.clone());
                }
                if let Some(block) = parse_any_block(inner) {
                    refs.insert(block);
                }
            }
            _ => {}
        }
    }
    refs
}

/// The project block interfaces of `program` in the project folder `dir`, merged with the
/// symbol map the caller has (the project's own `SYMLIST.DBF` wins where both name one).
pub(crate) fn project_refs(
    dir: &Path,
    program: &ProgramRef,
    symbols: &BTreeMap<String, String>,
) -> Result<ProjectRefs, String> {
    let files = crate::s7p_read::load_shared_files(dir)?;
    let project = Project::from_files(files).map_err(|e| e.to_string())?;
    let programs = project.programs();
    let single = programs.len() == 1;
    let prog = crate::s7p_read::find_program(&programs, program).ok_or_else(|| {
        format!(
            "s7p finds no S7 program {} under {}",
            program.name, program.parent
        )
    })?;
    let mut syms = project_symbols(&project, prog, single)?;
    for (name, block) in symbols {
        syms.entry(name.clone()).or_insert_with(|| block.clone());
    }
    let Some(folder) = prog.blocks.as_deref() else {
        return Ok(BTreeMap::new());
    };
    let mut out = BTreeMap::new();
    for b in project.blocks(Some(folder)).map_err(|e| e.to_string())? {
        let Some(name) = crate::s7p_read::any_block_name(&b) else {
            continue;
        };
        out.insert(name, block_refs(&b, &syms));
    }
    Ok(out)
}

/// The block references in the program's `SYMLIST.DBF`; an absent table is an empty map, a table
/// that does not read is an error (its symbol names would be lost).
fn project_symbols(
    project: &Project,
    prog: &S7Program,
    single_program: bool,
) -> Result<BTreeMap<String, String>, String> {
    let Some(path) = project.program_symbol_list(prog.id, single_program) else {
        return Ok(BTreeMap::new());
    };
    let bytes = project
        .read(&path)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    let dbf = Dbf::parse(&bytes).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut out = BTreeMap::new();
    for row in symbol_rows(&dbf) {
        let address: String = crate::s7p_read::decode_field(&row.address)
            .split_whitespace()
            .collect();
        let Some(block) = parse_any_block(&address) else {
            continue;
        };
        let name = crate::s7p_read::decode_field(&row.name);
        if !name.is_empty() {
            out.insert(name.to_ascii_lowercase(), block);
        }
    }
    Ok(out)
}

/// The blocks the interface of `b` names; `None` when its interface is absent or malformed.
fn block_refs(b: &Block, symbols: &BTreeMap<String, String>) -> Option<BTreeSet<String>> {
    let mut refs = BTreeSet::new();
    match b.kind {
        BlockType::Udt => {
            let text = text_of(b, SubblockKind::UdtText)?;
            if text.trim().is_empty() {
                return None;
            }
            refs.extend(references(&text, symbols));
        }
        BlockType::Db => {
            let sub = subblock(b, SubblockKind::DbData)?;
            if !db_interface_ok(&sub.interface) {
                return None;
            }
            match db_origin(&sub.interface)? {
                DbOrigin::Global => {
                    let interface = Interface::try_from_ssbpart(&sub.interface)?;
                    add_instances(&interface, &mut refs)?;
                }
                DbOrigin::Fb(number) => {
                    refs.insert(format!("FB{number}"));
                }
                DbOrigin::Sfb(number) => {
                    refs.insert(format!("SFB{number}"));
                }
                DbOrigin::Udt(number) => {
                    refs.insert(format!("UDT{number}"));
                }
            }
            if let Some(text) = text_of(b, SubblockKind::DbText) {
                refs.extend(references(&text, symbols));
            }
        }
        _ => {
            let kind = SubblockKind::code_of(b.kind)?;
            let sub = subblock(b, kind)?;
            let interface = Interface::try_from_ssbpart(&sub.interface)?;
            add_instances(&interface, &mut refs)?;
            if let Some(kind) = SubblockKind::text_of(b.kind)
                && let Some(text) = text_of(b, kind)
            {
                refs.extend(references(&text, symbols));
            }
        }
    }
    Some(refs)
}

fn db_interface_ok(bytes: &[u8]) -> bool {
    if bytes.len() < 7 || db_origin(bytes).is_none() {
        return false;
    }
    let list_len = usize::from(u16::from_le_bytes([bytes[3], bytes[4]]));
    7usize
        .checked_add(list_len)
        .is_some_and(|end| end <= bytes.len())
}

fn subblock(b: &Block, kind: SubblockKind) -> Option<&sclbench_s7p::Subblock> {
    b.subblocks.iter().find(|s| s.kind == kind)
}

fn text_of(b: &Block, kind: SubblockKind) -> Option<String> {
    let sub = subblock(b, kind)?;
    Some(crate::blocks::decode(&sub.code))
}

fn add_instances(interface: &Interface, refs: &mut BTreeSet<String>) -> Option<()> {
    for block in interface.instance_blocks() {
        let name = match block.kind {
            BlockKind::Fb => format!("FB{}", block.number),
            BlockKind::Sfb => format!("SFB{}", block.number),
            _ => return None,
        };
        refs.insert(name);
    }
    Some(())
}
