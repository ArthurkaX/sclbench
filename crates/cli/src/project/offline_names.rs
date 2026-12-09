//! The names the offline project gives the variables of an upload: the
//! decoding side of `sclbench names-from`, which stores what this finds as
//! proposals of the name layer. An upload holds the positional names of its
//! interface record (`STAT3`, `IN0`) and no declaration text; the offline
//! block of the same kind and number holds the authors' names in its own
//! text, and the record's layout is what tells whether the one names the
//! other ([`same_interface`](super::equivalence::same_interface), as
//! `--names-from` reads it). The names come from the same readers that
//! list a block's variables, so a name here is a name `vars` shows. Only
//! decoding happens in this module: no store, no checks, no report
//! (docs/DESIGN.md, "Offline against upload").

use super::{
    declarations::{RowKind, declaration_rows},
    equivalence::same_interface,
    interfaces::{declaration_texts, udt_declaration_texts, udt_texts_in},
    names::{NONE, SYMBOLS},
    subblocks::{code_subblock, declaration_text},
    variables::{Variable, block_variables, db_variables},
};
use crate::exit::Failure;
use crate::symbols::{SymbolTable, symbol_key};
use sclbench_s7p::{Block, BlockType, Project};
use std::collections::BTreeMap;
use std::path::Path;

/// The blocks `--names-from SPEC` names, and what else its folder holds
/// that names them: the UDT texts its declaration texts refer to, and its
/// symbol table.
pub struct Donors {
    pub blocks: Vec<Block>,
    pub udts: BTreeMap<u16, String>,
    pub table: SymbolTable,
    /// For the note: `folder 00000001`, `PATH folder 00000001`.
    pub label: String,
}

/// [`Donors`] of `spec`.
pub fn donors(project: &Project, spec: &str) -> Result<Donors, Failure> {
    let own = project
        .folders
        .iter()
        .find(|entry| !entry.deleted && entry.id.eq_ignore_ascii_case(spec));
    if let Some(entry) = own {
        let blocks = super::project_blocks(project, Some(&entry.id))?;
        return Ok(Donors {
            udts: super::interfaces::udt_declaration_texts(&blocks),
            blocks,
            table: SymbolTable::for_project(project),
            label: format!("folder {}", entry.id),
        });
    }
    let (path, folder) = match spec.rsplit_once(':') {
        Some((path, folder))
            if !Path::new(spec).exists() && !path.is_empty() && !folder.is_empty() =>
        {
            (path, Some(folder))
        }
        _ => (spec, None),
    };
    if !Path::new(path).exists() {
        return Err(Failure::input(format!(
            "--names-from {spec}: neither a block folder of this project nor a project path"
        )));
    }
    let donor = super::open(Path::new(path))?;
    let id = super::program_id(&donor, folder)
        .map_err(|e| Failure::input(format!("--names-from {spec}: {}", e.message())))?;
    let blocks = super::project_blocks(&donor, Some(&id))?;
    Ok(Donors {
        udts: super::interfaces::udt_declaration_texts(&blocks),
        blocks,
        table: SymbolTable::for_project(&donor),
        label: format!("{path} folder {id}"),
    })
}

/// One name the offline project gives a variable of an upload block, with
/// the comment of its declaration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    /// `FC7`, `FB10`, `DB4`, `SYMBOLS`.
    pub block: String,
    /// The positional name the layer keys the variable by (`STAT3`,
    /// `STAT2.STAT17`, `M 10.3`).
    pub var: String,
    /// The name the offline declaration gives it: a top-level variable's
    /// name, a member's last one (`xOff`, as the layer names a member).
    pub name: String,
    /// The offline declaration's comment, empty for none.
    pub comment: String,
    /// The code of the two blocks is equal too, not only the interface.
    pub same_code: bool,
}

/// The names the blocks of `donors` give the variables of `blocks`, each
/// block matched by kind and number to a donor whose interface is the same.
/// `donor_udts` are the donor folder's UDT texts, which its declaration
/// texts name; `table` is the donor's symbol table.
pub fn candidates(
    blocks: &[Block],
    donors: &[Block],
    donor_udts: &BTreeMap<u16, String>,
    table: &SymbolTable,
) -> Vec<Candidate> {
    let udts = udt_texts_in(udt_declaration_texts(blocks), Some(donor_udts.clone()));
    let texts = declaration_texts(donors, &udts);
    let mut found = Vec::new();
    for block in blocks
        .iter()
        .filter(|b| super::scope_variables::has_declarations(b))
    {
        let Some(code) = code_subblock(block) else {
            continue;
        };
        let Some(donor) = donors
            .iter()
            .find(|donor| donor.kind == block.kind && donor.number == block.number)
        else {
            continue;
        };
        let Some(donor_code) = code_subblock(donor) else {
            continue;
        };
        let is_db = block.kind == BlockType::Db;
        if !same_interface(is_db, block.number, code, donor_code) {
            continue;
        }
        let same_code = !code.code.is_empty() && code.code == donor_code.code;
        let path = format!("{}{}", block.kind, block.number);
        let comments = declaration_text(donor)
            .map(|text| comments(&text))
            .unwrap_or_default();
        // the donor's variables as `vars` lists them: the positional name
        // the layer keys, the name the offline text gives
        let variables = match is_db {
            true => db_variables(donor, &texts, &NONE),
            false => block_variables(donor, &udts, &NONE, &[]),
        };
        let Some(variables) = variables else {
            continue;
        };
        found.extend(variables.iter().filter_map(|v| {
            let candidate = candidate(&path, v, &comments, same_code)?;
            Some(candidate)
        }));
    }
    found.extend(symbols(table));
    found
}

/// The candidate of variable `v` of the offline block, `None` when the
/// offline name is the positional one or the layer cannot give it.
fn candidate(
    block: &str,
    v: &Variable,
    comments: &BTreeMap<String, String>,
    same_code: bool,
) -> Option<Candidate> {
    // a member keeps its STRUCT's name; the layer renames its last segment
    let member = v.var.contains('.');
    let name = match member {
        true => v
            .declared
            .rsplit('.')
            .next()
            .unwrap_or(&v.declared)
            .to_owned(),
        false => v.declared.clone(),
    };
    if name == v.var_leaf() || v.section == "RETURN" {
        return None;
    }
    Some(Candidate {
        block: block.to_owned(),
        var: v.var.clone(),
        comment: comments.get(&v.declared).cloned().unwrap_or_default(),
        name,
        same_code,
    })
}

/// The comment of each declaration of a declaration text, by its declared
/// path (`speed`, `speed.rpm`), as the text's own lines carry it. A member
/// a `UDT n` brings in has a line only where the text writes the UDT's
/// body after the declaration.
fn comments(text: &str) -> BTreeMap<String, String> {
    let mut open: Vec<String> = Vec::new();
    let mut found = BTreeMap::new();
    for row in declaration_rows(text) {
        match row.kind {
            RowKind::Section => open.clear(),
            RowKind::Structure => open.push(row.name),
            RowKind::Leaf => {
                let path = open
                    .iter()
                    .cloned()
                    .chain([row.name])
                    .collect::<Vec<_>>()
                    .join(".");
                if let Some(comment) = super::names::one_line(&row.comment) {
                    found.insert(path, comment);
                }
            }
        }
    }
    found
}

/// The symbols of the donor's table that name an address or a block, as
/// the layer keys them under [`SYMBOLS`]; a row that only spells the
/// address again names nothing.
fn symbols(table: &SymbolTable) -> Vec<Candidate> {
    table
        .each_row()
        .filter_map(|row| {
            let key = symbol_key(&row.address)?;
            let name = super::names::one_line(&row.name)?;
            (name != key).then(|| Candidate {
                block: SYMBOLS.to_owned(),
                var: key,
                name,
                comment: super::names::one_line(&row.comment).unwrap_or_default(),
                same_code: true,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::candidates;
    use crate::symbols::SymbolTable;
    use sclbench_s7p::{Block, BlockType, Language, Subblock, SubblockKind};
    use std::collections::BTreeMap;

    fn subblock(kind: u32, interface: &[u8], code: &[u8], extra: &[u8]) -> Subblock {
        Subblock {
            kind: SubblockKind::from_code(kind),
            instance_access: None,
            language: Language::Other(0),
            code: code.to_vec(),
            interface: interface.to_vec(),
            extra: extra.to_vec(),
            lengths: [code.len(), interface.len(), extra.len()],
            local_data_length: 0,
            timestamp1: Vec::new(),
            timestamp2: Vec::new(),
            author: Vec::new(),
            family: Vec::new(),
            name: Vec::new(),
            version: Vec::new(),
        }
    }

    fn block(kind: BlockType, number: u32, subblocks: Vec<Subblock>) -> Block {
        Block {
            problems: Vec::new(),
            id: String::new(),
            kind,
            number,
            language: Language::Other(0),
            family: Vec::new(),
            name: Vec::new(),
            author: Vec::new(),
            version: Vec::new(),
            subblocks,
        }
    }

    /// A global DB's record: a BOOL (type 1) and an INT (5), both static
    /// (section 4), the header naming a global DB (kind 5).
    const LAYOUT: &[u8] = &[5, 0, 0, 7, 0, 0, 0, 0x11, 4, 2, 1, 4, 5, 4];
    const TEXT: &str = "STRUCT\r\n flag : BOOL; // the flag\r\n count : INT;\r\nEND_STRUCT;";

    #[test]
    fn an_upload_db_takes_the_offline_names_and_comments() {
        let upload = vec![block(
            BlockType::Db,
            4,
            vec![subblock(10, LAYOUT, &[0, 0, 0, 0, 0, 0], &[])],
        )];
        let offline = vec![block(
            BlockType::Db,
            4,
            vec![
                subblock(10, LAYOUT, &[0, 0, 0, 0, 0, 0], &[]),
                subblock(6, &[], TEXT.as_bytes(), &[]),
            ],
        )];
        let found = candidates(&upload, &offline, &BTreeMap::new(), &SymbolTable::default());
        assert_eq!(
            found,
            vec![
                super::Candidate {
                    block: "DB4".into(),
                    var: "STAT0".into(),
                    name: "flag".into(),
                    comment: "the flag".into(),
                    same_code: true,
                },
                super::Candidate {
                    block: "DB4".into(),
                    var: "STAT1".into(),
                    name: "count".into(),
                    comment: String::new(),
                    same_code: true,
                },
            ]
        );
    }

    #[test]
    fn a_changed_interface_names_nothing() {
        let upload = vec![block(
            BlockType::Db,
            4,
            vec![subblock(
                10,
                &[5, 0, 0, 3, 0, 0, 0, 0x11, 4, 1],
                &[0; 5],
                &[],
            )],
        )];
        let offline = vec![block(
            BlockType::Db,
            4,
            vec![
                subblock(10, LAYOUT, &[0; 6], &[]),
                subblock(6, &[], TEXT.as_bytes(), &[]),
            ],
        )];
        assert!(
            candidates(&upload, &offline, &BTreeMap::new(), &SymbolTable::default()).is_empty()
        );
    }

    /// The code differing does not stop the names: the interface is what a
    /// variable's positional name stands for.
    #[test]
    fn differing_code_still_names_the_variables() {
        let upload = vec![block(
            BlockType::Fb,
            2,
            vec![subblock(14, &[1, 2, 0, 2, 0, 0, 0, 5, 1], &[1, 2, 3], &[])],
        )];
        let offline = vec![block(
            BlockType::Fb,
            2,
            vec![
                subblock(14, &[1, 2, 0, 2, 0, 0, 0, 5, 1], &[9, 9, 9], &[]),
                subblock(4, &[], b"VAR_INPUT\r\n speed : INT; // rpm\r\nEND_VAR", &[]),
            ],
        )];
        let found = candidates(&upload, &offline, &BTreeMap::new(), &SymbolTable::default());
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].name, "speed");
        assert_eq!(found[0].comment, "rpm");
        assert!(!found[0].same_code);
    }

    /// A symbol the offline table names differently from the address.
    #[test]
    fn a_symbol_of_the_offline_table_is_a_candidate_too() {
        let table = SymbolTable::of_rows([table_row()]);
        let found = candidates(&[], &[], &BTreeMap::new(), &table);
        assert_eq!(
            found,
            vec![super::Candidate {
                block: "SYMBOLS".into(),
                var: "M 10.3".into(),
                name: "pump_on".into(),
                comment: "runs the pump".into(),
                same_code: true,
            }]
        );
    }

    fn table_row() -> crate::symbols::TableRow {
        crate::symbols::TableRow {
            name: "pump_on".into(),
            address: "M       10.3".into(),
            data_type: "BOOL".into(),
            comment: "runs the pump".into(),
        }
    }
}
