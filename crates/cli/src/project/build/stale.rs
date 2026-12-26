//! The phase of a build that says what an edit changing declarations
//! reaches: the instance DBs and sources compiled against the edited
//! declarations, and the copied blocks compiled against the old ones
//! (`build` refuses those without `--allow-stale-callers`).

use super::declared::{MovedDb, Moves};
use super::order::Input;
use super::{Built, Given, Tables, inflow};
use crate::project::{
    core::{
        layout::{Field, layout_shape, layout_text, same_layout},
        subblocks::{code_subblock, declaration_text},
    },
    view::{BlockEntry, ProgramView},
};
use sclbench_mc7::{DeclaredType, Interface, Section, parse_interface_text};
use sclbench_s7p::BlockType;
use std::collections::{BTreeMap, BTreeSet};

impl Built {
    /// The notes of each edit changing declarations, and the copied blocks it
    /// leaves stale. Takes the tables: the last phase that reads them.
    pub(super) fn stale_callers(&mut self, given: &Given<'_>, tables: Tables) {
        let Tables {
            inputs,
            moves,
            instances,
            ..
        } = tables;
        let program = given.program;
        for block in given.interfaces.changed() {
            self.changed_interface(block, &instances, &inputs);
        }
        let put_back = &self.put_back;
        let copied = |i: &Input| i.file.is_none() || put_back.contains(&i.block);
        let moved_dbs = moved_dbs(program, moves);
        // with a DB that moves, every copy's code is read: one naming none may
        // read it as its caller leaves it open or passes it
        let codes = match moved_dbs.is_empty() {
            true => BTreeMap::new(),
            false => {
                let names: Vec<&String> = (inputs.iter())
                    .filter(|i| copied(i))
                    .map(|i| &i.block)
                    .collect();
                (given.facts.reaches)(&names)
            }
        };
        let moved: BTreeSet<u16> = moved_dbs.values().map(|m| m.number).collect();
        let files = &self.files;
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
        self.stale = (given.interfaces).stale(&inputs, copied, &instances, &moved_dbs, &readings);
    }
}

/// Where in the old layout of each DB of `moves` the edit starts to move
/// its variables: at the variable named, as the program lays the DB out;
/// from its start when the layout or the variable is not found (nothing is
/// certain then).
fn moved_dbs(program: &ProgramView, moves: BTreeMap<String, Moves>) -> BTreeMap<String, MovedDb> {
    let mut moved = BTreeMap::new();
    for (db, from) in moves {
        let Some(number) = db.strip_prefix("DB").and_then(|n| n.parse().ok()) else {
            continue;
        };
        let layout = program.db_layout(number).ok();
        let start = match from {
            Moves::From { index, count } => (layout.as_ref())
                .and_then(|layout| layout.top_level(index, count))
                .map(|placed| {
                    let bit = usize::from(placed.bit.unwrap_or(0));
                    (placed.byte * 8 + bit, placed.shown.clone())
                }),
            Moves::Whole => None,
        };
        let (from, first) = start.unwrap_or_else(|| (0, "its first variable".to_owned()));
        moved.insert(
            db,
            MovedDb {
                number,
                from,
                first,
            },
        );
    }
    moved
}

// --- a code block compiled against an older layout of a UDT than the program's ---

/// Why a block is stale against a UDT: its number and the first layout difference.
pub(super) struct StaleUdt {
    pub number: u16,
    pub diff: String,
}

impl StaleUdt {
    pub(super) fn reason(&self) -> String {
        format!("compiled before UDT{} changed: {}", self.number, self.diff)
    }
}

/// The stale UDT layout of `entry`, when it would be written from source and its own
/// decoded interface record disagrees with the program's UDT layout.
pub(super) fn stale_udt(
    program: &ProgramView,
    symbols: &BTreeMap<String, String>,
    entry: &BlockEntry,
) -> Option<StaleUdt> {
    stale_changes(program, symbols, entry).into_iter().next()
}

pub(super) fn stale_changes(
    program: &ProgramView,
    symbols: &BTreeMap<String, String>,
    entry: &BlockEntry,
) -> Vec<StaleUdt> {
    if !matches!(entry.kind, BlockType::Fb | BlockType::Fc | BlockType::Ob) {
        return Vec::new();
    }
    let Some(block) = program.block(&entry.name) else {
        return Vec::new();
    };
    let Some(code) = code_subblock(block) else {
        return Vec::new();
    };
    if code.interface.is_empty() {
        return Vec::new();
    }
    let Some(interface) = Interface::try_from_ssbpart(&code.interface) else {
        return Vec::new();
    };
    if interface.declarations().is_empty() {
        return Vec::new();
    }
    let Some(text) = declaration_text(block) else {
        return Vec::new();
    };
    let parsed = parse_interface_text(&text);
    let udts = program.all_udts();
    let roots = roots_by_section(&parsed);
    let mut cursor: BTreeMap<u8, usize> = BTreeMap::new();
    let mut found = Vec::new();
    for declaration in interface.declarations() {
        let section = match declaration.section {
            Section::Return => Section::Out,
            section => section,
        }
        .code();
        let at = cursor.entry(section).or_default();
        let Some(root) = roots.get(&section).and_then(|list| list.get(*at)) else {
            *at += 1;
            continue;
        };
        *at += 1;
        if !subtree_uses_udt(&parsed, *root, symbols) {
            continue;
        }
        let Some(shape) = declaration.shape.as_ref() else {
            continue;
        };
        let Ok(old) = layout_shape(shape) else {
            continue;
        };
        let Some(expected_text) = expected_declaration(&parsed, *root, symbols) else {
            continue;
        };
        let wrapped = format!("STRUCT\n{expected_text}END_STRUCT\n");
        let Ok(new) = layout_text(&wrapped, &udts) else {
            continue;
        };
        if same_layout(&old, &new) {
            continue;
        }
        let Some(number) = first_udt(&parsed, *root, symbols) else {
            continue;
        };
        let diff = first_difference(&old[0], &new[0]).unwrap_or_else(|| "layout differs".into());
        found.push(StaleUdt { number, diff });
    }
    found
}

fn roots_by_section(parsed: &sclbench_mc7::ParsedInterfaceText) -> BTreeMap<u8, Vec<usize>> {
    let mut found = BTreeMap::<u8, Vec<usize>>::new();
    for (section, index) in &parsed.roots {
        let code = match section.as_str() {
            "VAR_INPUT" => 1,
            "VAR_OUTPUT" => 2,
            "VAR_IN_OUT" => 3,
            "VAR" => 4,
            "VAR_TEMP" => 5,
            _ => continue,
        };
        found.entry(code).or_default().push(*index);
    }
    found
}

fn subtype_uses_udt(ty: &DeclaredType, symbols: &BTreeMap<String, String>) -> bool {
    match ty {
        DeclaredType::Udt(_) => true,
        DeclaredType::Symbol(s) => resolve_symbol(s, symbols).is_some(),
        DeclaredType::Array { element, .. } => element
            .as_deref()
            .is_some_and(|inner| subtype_uses_udt(inner, symbols)),
        _ => false,
    }
}

fn subtree_uses_udt(
    parsed: &sclbench_mc7::ParsedInterfaceText,
    index: usize,
    symbols: &BTreeMap<String, String>,
) -> bool {
    let node = &parsed.nodes[index];
    let ty = DeclaredType::parse(&node.ty);
    if subtype_uses_udt(&ty, symbols) {
        return true;
    }
    node.children
        .iter()
        .any(|child| subtree_uses_udt(parsed, *child, symbols))
}

fn resolve_symbol(symbol: &str, symbols: &BTreeMap<String, String>) -> Option<u16> {
    let block = symbols.get(&symbol.to_ascii_uppercase())?;
    block.strip_prefix("UDT")?.parse().ok()
}

fn first_udt(
    parsed: &sclbench_mc7::ParsedInterfaceText,
    index: usize,
    symbols: &BTreeMap<String, String>,
) -> Option<u16> {
    let node = &parsed.nodes[index];
    let ty = DeclaredType::parse(&node.ty);
    fn find(ty: &DeclaredType, symbols: &BTreeMap<String, String>) -> Option<u16> {
        match ty {
            DeclaredType::Udt(n) => Some(*n),
            DeclaredType::Symbol(s) => resolve_symbol(s, symbols),
            DeclaredType::Array { element, .. } => {
                element.as_deref().and_then(|inner| find(inner, symbols))
            }
            _ => None,
        }
    }
    if let Some(n) = find(&ty, symbols) {
        return Some(n);
    }
    node.children
        .iter()
        .find_map(|child| first_udt(parsed, *child, symbols))
}

fn type_text(ty: &DeclaredType, symbols: &BTreeMap<String, String>) -> Option<String> {
    Some(match ty {
        DeclaredType::Struct => "STRUCT".into(),
        DeclaredType::Array { bounds, element } => {
            let dims = bounds
                .iter()
                .map(|(lo, hi)| format!("{lo}..{hi}"))
                .collect::<Vec<_>>()
                .join(", ");
            let elem = type_text(element.as_deref()?, symbols)?;
            format!("ARRAY [{dims}] OF {elem}")
        }
        DeclaredType::Udt(n) => format!("UDT {n}"),
        DeclaredType::Symbol(s) => format!("UDT {}", resolve_symbol(s, symbols)?),
        DeclaredType::String(None) => "STRING".into(),
        DeclaredType::String(Some(n)) => format!("STRING [{n}]"),
        DeclaredType::Keyword(k) => k.clone(),
        DeclaredType::Fb(_) | DeclaredType::Sfb(_) => return None,
    })
}

fn opens_struct(ty: &DeclaredType) -> bool {
    match ty {
        DeclaredType::Struct => true,
        DeclaredType::Array { element, .. } => element
            .as_deref()
            .is_some_and(|inner| matches!(inner, DeclaredType::Struct)),
        _ => false,
    }
}

fn expected_node(
    parsed: &sclbench_mc7::ParsedInterfaceText,
    index: usize,
    symbols: &BTreeMap<String, String>,
    out: &mut String,
) -> Option<()> {
    let node = &parsed.nodes[index];
    let ty = DeclaredType::parse(&node.ty);
    let ty_text = type_text(&ty, symbols)?;
    if opens_struct(&ty) {
        out.push_str(&format!("{} : {}\n", node.name, ty_text));
        for child in &node.children {
            expected_node(parsed, *child, symbols, out)?;
        }
        out.push_str("END_STRUCT;\n");
    } else {
        out.push_str(&format!("{} : {};\n", node.name, ty_text));
    }
    Some(())
}

fn expected_declaration(
    parsed: &sclbench_mc7::ParsedInterfaceText,
    index: usize,
    symbols: &BTreeMap<String, String>,
) -> Option<String> {
    let mut out = String::new();
    expected_node(parsed, index, symbols, &mut out)?;
    Some(out)
}

fn first_difference(old: &Field, new: &Field) -> Option<String> {
    if old.ty != new.ty || old.shape != new.shape {
        return Some(format!("{} {}, now {}", new.name, old.ty_text, new.ty_text));
    }
    if let Some(diff) = old
        .children
        .iter()
        .zip(&new.children)
        .find_map(|(o, n)| first_difference(o, n))
    {
        return Some(diff);
    }
    if old.children.len() != new.children.len() {
        if old.children.len() < new.children.len() {
            return Some(format!("{} added", new.children[old.children.len()].name));
        }
        return Some(format!(
            "member at {} removed",
            old.children[new.children.len()].address()
        ));
    }
    if old.byte != new.byte || old.bit != new.bit || old.size != new.size {
        if old.byte != new.byte || old.bit != new.bit {
            return Some(format!(
                "{} {} moved from {}, now {}",
                new.name,
                new.ty_text,
                old.address(),
                new.address()
            ));
        }
        return Some(format!(
            "{} {} size {}, now {}",
            new.name, new.ty_text, old.size, new.size
        ));
    }
    None
}
