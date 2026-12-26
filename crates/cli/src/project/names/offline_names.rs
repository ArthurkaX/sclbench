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

use super::super::{
    core::declarations::{RowKind, declaration_rows},
    core::subblocks::{code_subblock, declaration_text},
    db::db_source::db_variables as db_layout_variables,
    interfaces::{declaration_texts, udt_declaration_texts, udt_texts_in},
    names::{NONE, SYMBOLS},
    variables::{Variable, block_variables, db_variables},
};
use super::matching::{MatchKind, Selection};
use crate::exit::Failure;
use crate::symbols::{SymbolTable, is_io_key, symbol_key};
use sclbench_mc7::DbMember;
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
    /// The resolved project path and block folder this donor is.
    pub identity: DonorId,
}

/// What makes two donor specs the same donor: the resolved path of its
/// project and the block folder, never the spelling of the argument.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct DonorId {
    pub path: std::path::PathBuf,
    pub folder: String,
}

/// The resolved path of a donor or target project: symlinks followed and
/// relative paths resolved; a project's `.s7p` file names its folder.
fn resolved_path(path: &Path) -> Result<std::path::PathBuf, Failure> {
    let canonical = crate::project::platform::canonicalize(path)
        .map_err(|e| Failure::input(format!("{}: {e}", path.display())))?;
    if canonical.is_file() && !crate::project::is_store(path) {
        Ok(canonical
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or(canonical))
    } else {
        Ok(canonical)
    }
}

/// [`Donors`] of `spec`, with `project`'s own root as the path of one of
/// its folders.
pub fn donors(project: &Project, spec: &str) -> Result<Donors, Failure> {
    donors_at(project, spec, &project.root)
}

/// [`Donors`] of `spec`; `own_path` is the project path `project` was
/// opened from, for the identity of one of its own folders.
pub fn donors_at(project: &Project, spec: &str, own_path: &Path) -> Result<Donors, Failure> {
    if let Some(entry) = project.live_folder(spec) {
        let blocks = super::super::project_blocks(project, Some(&entry.id))?;
        let path = match own_path.exists() {
            true => resolved_path(own_path)?,
            false => own_path.to_path_buf(),
        };
        return Ok(Donors {
            udts: super::super::interfaces::udt_declaration_texts(&blocks),
            blocks,
            table: SymbolTable::for_project(project),
            label: format!("folder {}", entry.id),
            identity: DonorId {
                path,
                folder: entry.id.to_ascii_lowercase(),
            },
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
    let (donor, id) = super::super::open_donor(Path::new(path), folder)
        .map_err(|e| Failure::input(format!("--names-from {spec}: {}", e.message())))?;
    let blocks = super::super::project_blocks(&donor, Some(&id))?;
    Ok(Donors {
        udts: super::super::interfaces::udt_declaration_texts(&blocks),
        blocks,
        table: SymbolTable::for_project(&donor),
        label: format!("{path} folder {id}"),
        identity: DonorId {
            path: resolved_path(Path::new(path))?,
            folder: id.to_ascii_lowercase(),
        },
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
    /// The name matched by offsets and types rather than by an equal interface.
    pub layout: bool,
    /// The name is a row of the donor's symbol table, not a variable of a
    /// block whose interface matched.
    pub symbol_table: bool,
    /// The donor block when a moved pair names this upload block under
    /// another number (`FB57`), none for a same-number pair or a symbol row.
    pub donor: Option<String>,
}

impl Candidate {
    /// Whether this is a donor symbol table row naming the external wiring
    /// (I/Q/PI/PQ): another plant's wiring is no evidence for this one's.
    pub fn is_io_symbol(&self) -> bool {
        self.symbol_table && self.block == SYMBOLS && is_io_key(&self.var)
    }
}

/// One donor pair that named a block in a `names-from` run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsedPair {
    /// The upload block (`FB54`).
    pub block: String,
    /// The donor block (`FB57`), same number for exact and interface-only.
    pub donor: String,
    /// `exact`, `moved` or `interface_only`.
    pub kind: &'static str,
    /// `code and interface equal` or `interface equal, code differs`.
    pub detail: &'static str,
}

impl UsedPair {
    /// The line for the report: `FB54 ← FB57 (LABEL), code and interface equal`.
    pub fn line(&self, label: &str) -> String {
        format!("{} ← {} ({label}), {}", self.block, self.donor, self.detail)
    }
}

/// What one donor folder gives the upload blocks: the candidates, the
/// used moved pairs, and the match class of every block that got names.
pub(crate) struct Found {
    pub candidates: Vec<Candidate>,
    pub pairs: Vec<UsedPair>,
    pub classes: BTreeMap<String, MatchKind>,
}

/// The names the blocks of `donors` give the variables of `blocks`, and
/// the donor pairs that named them. Each upload block takes the donor the
/// one [`Selection`] chooses (exact, moved or same-number interface), and
/// only after that choice is the donor's declaration text checked: a
/// winner without usable text is skipped, never replaced by a loser.
/// `donor_udts` are the donor folder's UDT texts, which its declaration
/// texts name; `table` is the donor's symbol table.
pub(crate) fn found(
    blocks: &[Block],
    donors: &[Block],
    donor_udts: &BTreeMap<u16, String>,
    table: &SymbolTable,
) -> Found {
    let selection = Selection::new(blocks, donors);
    let udts = udt_texts_in(udt_declaration_texts(blocks), Some(donor_udts.clone()));
    let texts = declaration_texts(donors, &udts);
    let mut found = Vec::new();
    let mut pairs = Vec::new();
    let mut classes = BTreeMap::new();
    for block in blocks
        .iter()
        .filter(|b| super::super::scope_variables::has_declarations(b))
    {
        let Some(choice) = selection.choice(block.kind, block.number) else {
            continue;
        };
        let Some(donor) = donors.get(choice.donor) else {
            continue;
        };
        // availability of the winner's text is checked after the choice
        let Some(donor_text) = declaration_text(donor).filter(|text| !text.trim().is_empty())
        else {
            continue;
        };
        let Some(code) = code_subblock(block) else {
            continue;
        };
        let Some(donor_code) = code_subblock(donor) else {
            continue;
        };
        let is_db = block.kind == BlockType::Db;
        let same_code = !code.code.is_empty() && code.code == donor_code.code;
        let path = format!("{}{}", block.kind, block.number);
        let donor_name = format!("{}{}", donor.kind, donor.number);
        let moved = choice.kind == MatchKind::Moved;
        let comments = comments(&donor_text);
        // the donor's variables as `vars` lists them: the positional name
        // the layer keys, the name the offline text gives
        let variables = match is_db {
            true => db_variables(donor, &texts, &NONE),
            false => block_variables(donor, &udts, &NONE, &[]),
        };
        let Some(variables) = variables else {
            continue;
        };
        let before = found.len();
        found.extend(variables.iter().filter_map(|v| {
            let candidate = candidate(
                &path,
                v,
                &comments,
                same_code,
                moved.then_some(donor_name.as_str()),
            )?;
            Some(candidate)
        }));
        if found.len() > before {
            classes.insert(path.clone(), choice.kind);
            if choice.kind == MatchKind::Moved {
                pairs.push(UsedPair {
                    block: path,
                    donor: donor_name,
                    kind: choice.kind.key(),
                    detail: choice.kind.detail(),
                });
            }
        }
    }
    let moved_blocks = selection.moved_block_names(donors);
    found.extend(symbols(table, &moved_blocks));
    pairs.sort_by(|a, b| a.block.cmp(&b.block));
    Found {
        candidates: found,
        pairs,
        classes,
    }
}

/// [`found`] without the pair lines.
pub fn candidates(
    blocks: &[Block],
    donors: &[Block],
    donor_udts: &BTreeMap<u16, String>,
    table: &SymbolTable,
) -> Vec<Candidate> {
    found(blocks, donors, donor_udts, table).candidates
}

/// The candidate of variable `v` of the offline block, `None` when the
/// offline name is the positional one or the layer cannot give it.
fn candidate(
    block: &str,
    v: &Variable,
    comments: &BTreeMap<String, String>,
    same_code: bool,
    donor: Option<&str>,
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
        layout: false,
        symbol_table: false,
        donor: donor.map(str::to_owned),
    })
}

/// The names a donor gives a block by its layout: every member of a DB of
/// `blocks` at the same offset, bit, size and type as a donor member takes
/// the donor's last declared name and its comment, even where the two
/// records differ in encoding or the donor names its structure through UDTs.
/// Members whose place matches no donor member (a new layout, or a changed
/// type) are left to the naming agent. Only a DB is matched: a code block's
/// formals come from its interface, which `candidates` matches.
pub fn layout_candidates(
    blocks: &[Block],
    donors: &[Block],
    donor_udts: &BTreeMap<u16, String>,
    _table: &SymbolTable,
) -> Vec<Candidate> {
    let udts = udt_texts_in(udt_declaration_texts(blocks), Some(donor_udts.clone()));
    let texts = declaration_texts(donors, &udts);
    let mut found = Vec::new();
    for block in blocks.iter().filter(|b| b.kind == BlockType::Db) {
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
        let current = db_layout_variables(block, code, &texts);
        let old = db_layout_variables(donor, donor_code, &texts);
        if current.is_empty() || old.is_empty() {
            continue;
        }
        let comments = donor_comments(donor, donor_udts);
        let block_name = format!("DB{}", block.number);
        for (cur, old) in current.iter().filter_map(|cur| {
            old.iter()
                .find(|old| same_place(&cur.member, &old.member))
                .map(|old| (cur, old))
        }) {
            let leaf = old.declared.rsplit('.').next().unwrap_or(&old.declared);
            let cur_leaf = cur.declared.rsplit('.').next().unwrap_or(&cur.declared);
            if leaf.eq_ignore_ascii_case(cur_leaf) || leaf.eq_ignore_ascii_case(&old.positional) {
                continue;
            }
            found.push(Candidate {
                block: block_name.clone(),
                var: cur.positional.clone(),
                name: leaf.to_owned(),
                comment: comments.get(&old.declared).cloned().unwrap_or_default(),
                same_code: false,
                layout: true,
                symbol_table: false,
                donor: None,
            });
        }
    }
    found
}

/// Two members hold the same place in a DB: the same byte, bit, whole-byte
/// size, type and shape (array bounds and STRUCT alike).
fn same_place(a: &DbMember, b: &DbMember) -> bool {
    a.byte == b.byte && a.bit == b.bit && a.size == b.size && a.ty == b.ty && a.shape == b.shape
}

/// Every comment the donor's declaration text carries for a member path,
/// including the comments of the UDTs its members name (`Header.Status.Empty`).
fn donor_comments(donor: &Block, udts: &BTreeMap<u16, String>) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let Some(text) = declaration_text(donor) else {
        return out;
    };
    out.extend(comments(&text));
    let udt_comments: BTreeMap<u16, BTreeMap<String, String>> = udts
        .iter()
        .map(|(number, text)| (*number, comments(text)))
        .collect();
    let mut open: Vec<String> = Vec::new();
    for row in declaration_rows(&text) {
        let path = match row.kind {
            RowKind::Section => {
                open.clear();
                continue;
            }
            RowKind::Structure => {
                open.truncate(row.depth.saturating_sub(1));
                let path = join_path(&open, &row.name);
                open.push(row.name);
                path
            }
            RowKind::Leaf => {
                open.truncate(row.depth.saturating_sub(1));
                join_path(&open, &row.name)
            }
        };
        let Some(number) = udt_number(&row.ty) else {
            continue;
        };
        if let Some(found) = udt_comments.get(&number) {
            for (member, comment) in found {
                out.entry(format!("{path}.{member}"))
                    .or_insert_with(|| comment.clone());
            }
        }
    }
    out
}

fn join_path(open: &[String], name: &str) -> String {
    if open.is_empty() {
        name.to_owned()
    } else {
        format!("{}.{name}", open.join("."))
    }
}

/// The `n` of a type `UDT n`, `ARRAY [..] OF UDT n` or a qualified UDT name.
fn udt_number(ty: &str) -> Option<u16> {
    let words: Vec<&str> = ty.split_whitespace().collect();
    words.windows(2).find_map(|pair| {
        if pair[0].eq_ignore_ascii_case("UDT") {
            pair[1]
                .trim_matches(|c: char| !c.is_ascii_digit())
                .parse::<u16>()
                .ok()
        } else {
            None
        }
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
            RowKind::Structure => {
                open.truncate(row.depth.saturating_sub(1));
                open.push(row.name);
            }
            RowKind::Leaf => {
                open.truncate(row.depth.saturating_sub(1));
                let path = open
                    .iter()
                    .cloned()
                    .chain([row.name])
                    .collect::<Vec<_>>()
                    .join(".");
                if let Some(comment) = super::super::names::one_line(&row.comment) {
                    found.insert(path, comment);
                }
            }
        }
    }
    found
}

/// The symbols of the donor's table that name an address or a block, as
/// the layer keys them under [`SYMBOLS`]; a row that only spells the
/// address again names nothing. A block symbol of either end of a moved
/// pair designates a role in the project and is left out before output
/// (the upload's own symbol layer keeps whatever role it has).
fn symbols(
    table: &SymbolTable,
    moved_blocks: &std::collections::BTreeSet<String>,
) -> Vec<Candidate> {
    table
        .each_row()
        .filter_map(|row| {
            let key = symbol_key(&row.address)?;
            if moved_blocks.contains(&key.replace(' ', "")) {
                return None;
            }
            let name = super::super::names::one_line(&row.name)?;
            (name != key).then(|| Candidate {
                block: SYMBOLS.to_owned(),
                var: key,
                name,
                comment: super::super::names::one_line(&row.comment).unwrap_or_default(),
                same_code: false,
                layout: false,
                symbol_table: true,
                donor: None,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{UsedPair, candidates, found, layout_candidates};
    use crate::symbols::SymbolTable;
    use sclbench_s7p::{Block, BlockType, Language, Subblock, SubblockKind};
    use std::collections::BTreeMap;

    fn subblock(kind: u32, interface: &[u8], code: &[u8], extra: &[u8]) -> Subblock {
        Subblock {
            attributes: 0,
            password: 0,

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

    /// An FB interface record with the block's own number in bytes 1..2.
    fn fb_iface(number: u16) -> Vec<u8> {
        let mut bytes = vec![1];
        bytes.extend_from_slice(&number.to_le_bytes());
        bytes.extend_from_slice(&[2, 0, 0, 0, 5, 1]);
        bytes
    }

    fn fb(number: u32, code: &[u8], text: Option<&str>) -> Block {
        let mut subs = vec![subblock(14, &fb_iface(number as u16), code, &[])];
        if let Some(text) = text {
            subs.push(subblock(4, &[], text.as_bytes(), &[]));
        }
        block(BlockType::Fb, number, subs)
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
                    layout: false,
                    symbol_table: false,
                    donor: None,
                },
                super::Candidate {
                    block: "DB4".into(),
                    var: "STAT1".into(),
                    name: "count".into(),
                    comment: String::new(),
                    same_code: true,
                    layout: false,
                    symbol_table: false,
                    donor: None,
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
                same_code: false,
                layout: false,
                symbol_table: true,
                donor: None,
            }]
        );
    }

    #[test]
    fn a_donor_symbol_table_row_knows_whether_it_names_io() {
        let mut candidate = super::Candidate {
            block: "SYMBOLS".into(),
            var: "I 0.0".into(),
            name: "InputBit".into(),
            comment: String::new(),
            same_code: false,
            layout: false,
            symbol_table: true,
            donor: None,
        };
        for (key, io) in [
            ("I 0.0", true),
            ("QW 4", true),
            ("PIW 256", true),
            ("PQD 8", true),
            ("M 10.3", false),
            ("T 5", false),
            ("FB 12", false),
        ] {
            candidate.var = key.into();
            assert_eq!(candidate.is_io_symbol(), io, "{key}");
        }
        candidate.var = "I 0.0".into();
        candidate.symbol_table = false;
        assert!(
            !candidate.is_io_symbol(),
            "a block variable is no table row"
        );
    }

    /// The donor's layout matches the upload by offsets and types, even
    /// where its declaration text names the members through a UDT; the
    /// comments of the UDT's members come with the names.
    #[test]
    fn a_layout_match_takes_the_names_and_udt_comments() {
        let upload = vec![block(
            BlockType::Db,
            4,
            vec![subblock(10, LAYOUT, &[0, 0, 0, 0, 0, 0], &[])],
        )];
        // UDT 1: Header { Status { Empty : BOOL }, Count : INT }
        let nested: &[u8] = &[
            5, 0, 0, 13, 0, 0, 0, 0x11, 4, 1, 0x11, 4, 2, 0x11, 4, 1, 1, 4, 5, 4,
        ];
        let donor_text = "STRUCT\r\n Header : UDT 1;\r\nEND_STRUCT;";
        let udt_text = "STRUCT\r\n Status : STRUCT\r\n  Empty : BOOL; // the flag\r\n END_STRUCT;\r\n Count : INT; // the count\r\nEND_STRUCT;";
        let donor = vec![block(
            BlockType::Db,
            4,
            vec![
                subblock(10, nested, &[0, 0, 0, 0, 0, 0], &[]),
                subblock(6, &[], donor_text.as_bytes(), &[]),
            ],
        )];
        let udts = BTreeMap::from([(1, udt_text.to_owned())]);
        let found = layout_candidates(&upload, &donor, &udts, &SymbolTable::default());
        assert_eq!(
            found,
            vec![
                super::Candidate {
                    block: "DB4".into(),
                    var: "STAT0".into(),
                    name: "Empty".into(),
                    comment: "the flag".into(),
                    same_code: false,
                    layout: true,
                    symbol_table: false,
                    donor: None,
                },
                super::Candidate {
                    block: "DB4".into(),
                    var: "STAT1".into(),
                    name: "Count".into(),
                    comment: "the count".into(),
                    same_code: false,
                    layout: true,
                    symbol_table: false,
                    donor: None,
                },
            ]
        );
    }

    /// A donor with fewer or differently typed members matches only the
    /// members at the same place and type; a changed type proposes nothing.
    #[test]
    fn a_changed_layout_matches_only_the_same_place_and_type() {
        let upload = vec![block(
            BlockType::Db,
            4,
            vec![subblock(10, LAYOUT, &[0, 0, 0, 0, 0, 0], &[])],
        )];
        let one_bool: &[u8] = &[5, 0, 0, 5, 0, 0, 0, 0x11, 4, 1, 1, 4];
        let one_int: &[u8] = &[5, 0, 0, 5, 0, 0, 0, 0x11, 4, 1, 5, 4];
        let donor_bool = vec![block(
            BlockType::Db,
            4,
            vec![
                subblock(10, one_bool, &[0; 4], &[]),
                subblock(
                    6,
                    &[],
                    b"STRUCT\r\n flag : BOOL; // the flag\r\nEND_STRUCT;",
                    &[],
                ),
            ],
        )];
        let found = layout_candidates(
            &upload,
            &donor_bool,
            &BTreeMap::new(),
            &SymbolTable::default(),
        );
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(
            (found[0].var.as_str(), found[0].name.as_str()),
            ("STAT0", "flag")
        );
        let donor_int = vec![block(
            BlockType::Db,
            4,
            vec![
                subblock(10, one_int, &[0; 4], &[]),
                subblock(6, &[], b"STRUCT\r\n count : INT;\r\nEND_STRUCT;", &[]),
            ],
        )];
        assert!(
            layout_candidates(
                &upload,
                &donor_int,
                &BTreeMap::new(),
                &SymbolTable::default()
            )
            .is_empty()
        );
    }

    /// A donor name equal to the upload's positional name is no proposal.
    #[test]
    fn a_layout_match_skips_the_positional_name() {
        let upload = vec![block(
            BlockType::Db,
            4,
            vec![subblock(10, LAYOUT, &[0, 0, 0, 0, 0, 0], &[])],
        )];
        let donor = vec![block(
            BlockType::Db,
            4,
            vec![
                subblock(10, LAYOUT, &[0, 0, 0, 0, 0, 0], &[]),
                subblock(
                    6,
                    &[],
                    b"STRUCT\r\n STAT0 : BOOL;\r\n STAT1 : INT;\r\nEND_STRUCT;",
                    &[],
                ),
            ],
        )];
        assert!(
            layout_candidates(&upload, &donor, &BTreeMap::new(), &SymbolTable::default())
                .is_empty()
        );
    }

    /// A moved pair names the upload block from the donor under another
    /// number: candidate, donor in the why and the pair line.
    #[test]
    fn a_moved_pair_names_the_upload_from_the_other_number() {
        let upload = vec![fb(54, &[1, 2, 3], None), fb(57, &[4, 5, 6], None)];
        let offline = vec![
            fb(
                54,
                &[4, 5, 6],
                Some("VAR_INPUT\r\n  Belt : INT; // runs the belt\r\nEND_VAR"),
            ),
            fb(
                57,
                &[1, 2, 3],
                Some("VAR_INPUT\r\n  Conveyor : INT; // moves boxes\r\nEND_VAR"),
            ),
        ];
        let result = found(&upload, &offline, &BTreeMap::new(), &SymbolTable::default());
        let (found, pairs) = (result.candidates, result.pairs);
        assert_eq!(
            pairs,
            vec![
                UsedPair {
                    block: "FB54".into(),
                    donor: "FB57".into(),
                    kind: "moved",
                    detail: "code and interface equal",
                },
                UsedPair {
                    block: "FB57".into(),
                    donor: "FB54".into(),
                    kind: "moved",
                    detail: "code and interface equal",
                },
            ]
        );
        let fb54: Vec<_> = found.iter().filter(|c| c.block == "FB54").collect();
        assert_eq!(fb54.len(), 1, "{found:?}");
        assert_eq!(
            (fb54[0].var.as_str(), fb54[0].name.as_str()),
            ("IN0", "Conveyor")
        );
        assert_eq!(fb54[0].donor.as_deref(), Some("FB57"));
        assert!(fb54[0].same_code);
        let fb57: Vec<_> = found.iter().filter(|c| c.block == "FB57").collect();
        assert_eq!(fb57.len(), 1, "{found:?}");
        assert_eq!(
            (fb57[0].var.as_str(), fb57[0].name.as_str()),
            ("IN0", "Belt")
        );
        assert_eq!(fb57[0].donor.as_deref(), Some("FB54"));
    }

    /// A same-number pair is no moved pair: no pair line and no donor name.
    #[test]
    fn an_exact_pair_is_no_pair_line() {
        let upload = vec![fb(54, &[1, 2, 3], None)];
        let offline = vec![fb(
            54,
            &[1, 2, 3],
            Some("VAR_INPUT\r\n  Conveyor : INT;\r\nEND_VAR"),
        )];
        let result = found(&upload, &offline, &BTreeMap::new(), &SymbolTable::default());
        let (found, pairs) = (result.candidates, result.pairs);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].donor.is_none());
        assert!(pairs.is_empty(), "{pairs:?}");
    }

    /// A moved winner without a declaration text is skipped; its same-number
    /// loser with text is never substituted.
    #[test]
    fn a_moved_winner_without_text_is_skipped_without_fallback() {
        let upload = vec![fb(54, &[1, 2, 3], None)];
        let offline = vec![
            fb(
                54,
                &[7, 7, 7],
                Some("VAR_INPUT\r\n  Fallback : INT;\r\nEND_VAR"),
            ),
            fb(57, &[1, 2, 3], None),
        ];
        let result = found(&upload, &offline, &BTreeMap::new(), &SymbolTable::default());
        let (found, pairs) = (result.candidates, result.pairs);
        assert!(found.is_empty(), "{found:?}");
        assert!(pairs.is_empty(), "{pairs:?}");
    }

    /// Block symbols of both ends of a moved pair are left out before
    /// output; all other symbol rows stay.
    #[test]
    fn symbols_of_both_ends_of_a_moved_pair_are_left_out() {
        let upload = vec![fb(54, &[1, 2, 3], None)];
        let offline = vec![fb(
            57,
            &[1, 2, 3],
            Some("VAR_INPUT\r\n  Conveyor : INT;\r\nEND_VAR"),
        )];
        let row = |name: &str, address: &str| crate::symbols::TableRow {
            name: name.into(),
            address: address.into(),
            data_type: "FB".into(),
            comment: String::new(),
        };
        let table = SymbolTable::of_rows([
            row("Role54", "FB       54"),
            row("Role57", "FB       57"),
            row("Role58", "FB       58"),
        ]);
        let result = found(&upload, &offline, &BTreeMap::new(), &table);
        let found = result.candidates;
        let symbols: Vec<_> = found
            .iter()
            .filter(|c| c.block == "SYMBOLS")
            .map(|c| c.var.as_str())
            .collect();
        assert_eq!(symbols, ["FB 58"]);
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
