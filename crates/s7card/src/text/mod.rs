//! Render S7-1500 / PLCSIM Advanced blocks from decompressed OMSSTORE XML
//! documents into TIA-like source text without touching the disk.

mod deflit;
mod idpath;
mod iface;
mod ob;
mod scl;
mod stl;
mod systype;

use crate::block::BlockKind;
use idpath::{
    build_section_id_trees, collect_direct_block_val_map, collect_direct_block_vals,
    resolve_id_path, resolve_sys_path,
};
use iface::{
    LineComments, build_external_rid_map, collect_line_comments, render_header, render_member_list,
    render_retain_runs, section_label,
};
use roxmltree::{Document, Node};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use systype::system_fields;

/// Borrowed XML inputs for one block (used both for rendering and for
/// resolving ID paths across referenced UDT/FB interfaces).
#[derive(Debug, Clone)]
pub struct BlockTextInput<'a> {
    pub kind: BlockKind,
    pub number: u32,
    pub name: &'a str,
    pub title: Option<&'a str>,
    /// Block comment from the card (plain text lines, without `//`).
    pub comment: Option<&'a str>,
    /// The DB is kept over a power cycle only in its `VAR RETAIN` members ([`crate::MetadataBlock::non_retain`]).
    pub non_retain: bool,
    pub ident_es: Option<&'a [u8]>,
    pub block_interface: Option<&'a [u8]>,
    pub line_comments: Vec<&'a [u8]>,
    pub ident_container: Option<&'a [u8]>,
    pub networks: Vec<(u64, &'a [u8])>,
    pub nw_titles: Vec<(u64, &'a [u8])>,
    pub nw_comments: Vec<(u64, &'a [u8])>,
}

/// Result of rendering one block to source text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderedBlock {
    pub text: String,
    /// Every network is SCL, whatever language the block names: the text is an SCL source.
    pub scl: bool,
    pub unknowns: usize,
    pub unrendered_networks: BTreeMap<String, usize>,
    pub protected: bool,
    pub multilingual_comments: usize,
}

/// Why a block's XML could not be parsed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextError {
    pub block: String,
    pub document: &'static str,
    pub message: String,
}

impl fmt::Display for TextError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}: {}", self.block, self.document, self.message)
    }
}

impl std::error::Error for TextError {}

pub(crate) const MAX_NUM_BLS: usize = 1024;

const RESERVED_KEYWORDS: &[&str] = &[
    "NAME",
    "TIME",
    "DATE",
    "TOD",
    "DT",
    "S5TIME",
    "DTL",
    "BOOL",
    "BYTE",
    "WORD",
    "DWORD",
    "LWORD",
    "SINT",
    "INT",
    "DINT",
    "LINT",
    "USINT",
    "UINT",
    "UDINT",
    "ULINT",
    "REAL",
    "LREAL",
    "CHAR",
    "WCHAR",
    "STRING",
    "WSTRING",
    "ARRAY",
    "STRUCT",
    "END_STRUCT",
    "VAR",
    "END_VAR",
    "TYPE",
    "END_TYPE",
    "IF",
    "THEN",
    "ELSE",
    "ELSIF",
    "END_IF",
    "CASE",
    "OF",
    "END_CASE",
    "FOR",
    "TO",
    "BY",
    "DO",
    "END_FOR",
    "WHILE",
    "END_WHILE",
    "REPEAT",
    "UNTIL",
    "END_REPEAT",
    "RETURN",
    "TRUE",
    "FALSE",
    "AND",
    "OR",
    "XOR",
    "NOT",
    "MOD",
    "AT",
];

fn is_simple_ident(name: &str) -> bool {
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !(first.is_ascii_alphabetic() || first == '_') {
        return false;
    }
    // IEC 61131-3 / TIA Portal forbids consecutive underscores in unquoted identifiers.
    if name.contains("__") {
        return false;
    }
    chars.all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
}

/// Quotes a name the way TIA source text does when it is not a plain identifier.
pub fn quote_if_needed(name: &str) -> String {
    if name.is_empty() || name.starts_with(['"', '#', '%']) {
        return name.to_owned();
    }
    let upper = name.to_ascii_uppercase();
    if !is_simple_ident(name) || RESERVED_KEYWORDS.contains(&upper.as_str()) {
        format!("\"{name}\"")
    } else {
        name.to_owned()
    }
}

pub(crate) use crate::xml::decode_xml_name;

pub(crate) fn parse_xml<'a>(
    block_label: &str,
    document: &'static str,
    bytes: &'a [u8],
) -> Result<Document<'a>, TextError> {
    let text = std::str::from_utf8(bytes).map_err(|error| TextError {
        block: block_label.to_owned(),
        document,
        message: error.to_string(),
    })?;
    Document::parse(text).map_err(|error| TextError {
        block: block_label.to_owned(),
        document,
        message: error.to_string(),
    })
}

pub(crate) fn direct_child<'a, 'input>(
    node: Node<'a, 'input>,
    tag: &str,
) -> Option<Node<'a, 'input>> {
    node.children()
        .find(|child| child.is_element() && child.tag_name().name() == tag)
}

pub(crate) fn direct_children<'a, 'input>(
    node: Node<'a, 'input>,
    tag: &str,
) -> Vec<Node<'a, 'input>> {
    node.children()
        .filter(|child| child.is_element() && child.tag_name().name() == tag)
        .collect()
}

pub(crate) fn direct_members<'a, 'input>(part: Node<'a, 'input>) -> Vec<Node<'a, 'input>> {
    let Some(payload) = direct_child(part, "Payload") else {
        return Vec::new();
    };
    if let Some(root) = direct_child(payload, "Root") {
        return direct_children(root, "Member");
    }
    if let Some(wrapper) = direct_child(payload, "Member") {
        return direct_children(wrapper, "Member");
    }
    Vec::new()
}

#[derive(Default)]
struct DictTexts {
    map: BTreeMap<u64, String>,
    duplicates: BTreeSet<u64>,
    multilingual: usize,
}

impl DictTexts {
    fn get(&self, idx: u64) -> Option<(&str, bool)> {
        self.map
            .get(&idx)
            .map(|text| (text.as_str(), self.duplicates.contains(&idx)))
    }
}

fn collect_dict_map(
    block_label: &str,
    doc_name: &'static str,
    entries: &[(u64, &[u8])],
) -> Result<DictTexts, TextError> {
    let mut out = DictTexts::default();
    for (idx, bytes) in entries {
        if bytes.is_empty() {
            continue;
        }
        let doc = parse_xml(block_label, doc_name, bytes)?;
        let texts: Vec<&str> = doc
            .root_element()
            .descendants()
            .filter(|node| node.is_element() && node.tag_name().name() == "DictEntry")
            .filter_map(|node| node.text().filter(|text| !text.is_empty()))
            .collect();
        if texts.len() > 1 {
            out.multilingual += 1;
        }
        if let Some(text) = texts.first() {
            if out.map.contains_key(idx) {
                out.duplicates.insert(*idx);
            } else {
                out.map.insert(*idx, (*text).to_owned());
            }
        }
    }
    Ok(out)
}

struct ParsedNetwork<'a> {
    idx: u64,
    pos: Option<i64>,
    raw_pos: Option<String>,
    doc: Option<Document<'a>>,
}

fn has_protection_marker(ident_doc: Option<&Document<'_>>) -> bool {
    let Some(doc) = ident_doc else {
        return false;
    };
    let root = doc.root_element();
    direct_child(root, "KHP_BLOCK_MODEL_VERSION").is_some()
        || direct_child(root, "ProtectionVersionId").is_some()
}

fn emit_extra_values(
    bi_doc: &Document<'_>,
    main_part: Node<'_, '_>,
    emitted_v_keys: &BTreeSet<String>,
    lookup: &BTreeMap<&str, BlockTextInput<'_>>,
    lines: &mut Vec<String>,
    unknowns: &mut usize,
    with_begin: bool,
) {
    let missing: Vec<_> = collect_direct_block_vals(main_part)
        .into_iter()
        .filter(|(k, _)| !emitted_v_keys.contains(k))
        .collect();
    if missing.is_empty() {
        return;
    }
    if with_begin {
        lines.push("BEGIN".to_owned());
    }
    let trees = build_section_id_trees(bi_doc);
    for (k, v) in missing {
        let mut resolved = None;
        for tree in &trees {
            resolved = resolve_id_path(&k, &tree.nodes, &tree.subparts, &tree.ext_map, lookup, 0);
            if resolved.is_some() {
                break;
            }
        }
        if let Some(rname) = resolved {
            lines.push(format!("  ??VALUE {rname} := {v}??;"));
        } else {
            *unknowns += 1;
            lines.push(format!("  ??ID:{k}?? := {v};"));
        }
    }
}

/// Render one DB or UDT block (kept for callers of the first slice).
pub fn render_db_or_udt(
    input: &BlockTextInput<'_>,
    lookup: &BTreeMap<&str, BlockTextInput<'_>>,
) -> Result<RenderedBlock, TextError> {
    render_block(input, lookup)
}

/// Render one block of any kind (DB, UDT, FB, FC, OB) to TIA-like source text (`\n`).
pub fn render_block(
    input: &BlockTextInput<'_>,
    lookup: &BTreeMap<&str, BlockTextInput<'_>>,
) -> Result<RenderedBlock, TextError> {
    let label = format!("{} {} {}", input.kind, input.number, input.name);
    let mut unknowns = 0usize;
    let mut doc_markers = Vec::new();
    let ident_doc = match input.ident_es {
        Some(bytes) if !bytes.is_empty() => Some(parse_xml(&label, "IdentES", bytes)?),
        Some(_) => {
            unknowns += 1;
            doc_markers.push("??IdentES:empty??".to_owned());
            None
        }
        None => {
            unknowns += 1;
            doc_markers.push("??IdentES:missing??".to_owned());
            None
        }
    };
    let bi_doc = match input.block_interface {
        Some(bytes) if !bytes.is_empty() => Some(parse_xml(&label, "BlockInterface", bytes)?),
        Some(_) => {
            unknowns += 1;
            doc_markers.push("??BlockInterface:empty??".to_owned());
            None
        }
        None => {
            unknowns += 1;
            doc_markers.push("??BlockInterface:missing??".to_owned());
            None
        }
    };
    let ic_doc = match input.ident_container {
        Some(bytes) if !bytes.is_empty() => Some(parse_xml(&label, "IdentContainer", bytes)?),
        _ => None,
    };
    let comments = collect_line_comments(&label, &input.line_comments)?;
    let mut lines = render_header(input, ident_doc.as_ref(), bi_doc.as_ref(), &mut unknowns);
    lines.extend(doc_markers);
    if let Some(comment) = input.comment {
        for line in comment.lines() {
            lines.push(format!("//{line}"));
        }
        if comment.ends_with('\n') {
            lines.push("//".to_owned());
        }
    }
    let mut unrendered_networks: BTreeMap<String, usize> = BTreeMap::new();
    let mut protected = false;
    let mut emitted_v_keys = BTreeSet::new();

    if let Some(ref doc) = bi_doc {
        let root = doc.root_element();
        let ext_map = build_external_rid_map(root);
        let Some(main_part) = direct_child(root, "Part") else {
            unknowns += 1;
            lines.push("??BI:no_main_Part??".to_owned());
            return Ok(RenderedBlock {
                text: lines.join("\n"),
                scl: false,
                unknowns,
                unrendered_networks,
                protected,
                multilingual_comments: comments.multilingual,
            });
        };
        let subparts = direct_child(main_part, "SubParts")
            .map(|s| s.children().filter(|c| c.is_element()).collect::<Vec<_>>())
            .unwrap_or_default();

        match input.kind {
            BlockKind::Udt => {
                let db_vals = collect_direct_block_val_map(main_part);
                if let Some(payload) = direct_child(main_part, "Payload") {
                    if let Some(root_el) = direct_child(payload, "Root") {
                        let members = direct_children(root_el, "Member");
                        lines.push("STRUCT".to_owned());
                        render_member_list(
                            &members,
                            &subparts,
                            &ext_map,
                            &comments,
                            "",
                            "  ",
                            &mut lines,
                            &mut unknowns,
                            Some(&db_vals),
                            "",
                            &mut emitted_v_keys,
                            lookup,
                        );
                        lines.push("END_STRUCT;".to_owned());
                    } else {
                        unknowns += 1;
                        lines.push("??BI:no_Root??".to_owned());
                    }
                } else {
                    unknowns += 1;
                    lines.push("??BI:no_Payload??".to_owned());
                }
                emit_extra_values(
                    doc,
                    main_part,
                    &emitted_v_keys,
                    lookup,
                    &mut lines,
                    &mut unknowns,
                    true,
                );
                lines.push("END_TYPE".to_owned());
                return Ok(RenderedBlock {
                    text: lines.join("\n"),
                    scl: false,
                    unknowns,
                    unrendered_networks,
                    protected,
                    multilingual_comments: comments.multilingual,
                });
            }
            BlockKind::Db => {
                render_db_body(
                    doc,
                    main_part,
                    &subparts,
                    &ext_map,
                    &comments,
                    ident_doc.as_ref(),
                    lookup,
                    &mut lines,
                    &mut unknowns,
                    &mut emitted_v_keys,
                );
                lines.push("END_DATA_BLOCK".to_owned());
                return Ok(RenderedBlock {
                    text: lines.join("\n"),
                    scl: false,
                    unknowns,
                    unrendered_networks,
                    protected,
                    multilingual_comments: comments.multilingual,
                });
            }
            BlockKind::Fb | BlockKind::Fc | BlockKind::Ob => {
                let db_vals = if input.kind == BlockKind::Fb {
                    Some(collect_direct_block_val_map(main_part))
                } else {
                    None
                };
                for sp in &subparts {
                    let raw_members = direct_members(*sp);
                    let Some(kind) = sp.attribute("Kind") else {
                        if !raw_members.is_empty() || direct_child(*sp, "Payload").is_some() {
                            unknowns += 1;
                            lines
                                .push(format!("??SECTION:no_Kind:{}_members??", raw_members.len()));
                        }
                        continue;
                    };
                    if kind == "ReturnSection" {
                        continue;
                    }
                    let Some(sec_lbl) = section_label(kind) else {
                        if !matches!(
                            kind,
                            "Structure"
                                | "DataTypeSource"
                                | "BlockSource"
                                | "Values"
                                | "OriginalValues"
                                | "DBSource"
                        ) && (!raw_members.is_empty() || direct_child(*sp, "Payload").is_some())
                        {
                            unknowns += 1;
                            lines.push(format!("??SECTION:{kind}:{}_members??", raw_members.len()));
                        }
                        continue;
                    };
                    let members = raw_members;
                    if members.is_empty() {
                        continue;
                    }
                    // TIA keeps no VAR_INPUT for an OB; leave out a section holding
                    // only the system inputs seen on cards, keep any user input.
                    if input.kind == BlockKind::Ob
                        && kind == "InputSection"
                        && ob::is_system_input_section(&members)
                    {
                        continue;
                    }
                    let sp_subs = direct_child(*sp, "SubParts")
                        .map(|s| s.children().filter(|c| c.is_element()).collect::<Vec<_>>())
                        .filter(|v| !v.is_empty())
                        .unwrap_or_else(|| subparts.clone());
                    if kind == "StaticSection" {
                        render_retain_runs(
                            &members,
                            &sp_subs,
                            &ext_map,
                            &comments,
                            &mut lines,
                            &mut unknowns,
                            db_vals.as_ref(),
                            &mut emitted_v_keys,
                            lookup,
                        );
                    } else {
                        lines.push(sec_lbl.to_owned());
                        render_member_list(
                            &members,
                            &sp_subs,
                            &ext_map,
                            &comments,
                            "",
                            "  ",
                            &mut lines,
                            &mut unknowns,
                            db_vals.as_ref(),
                            "",
                            &mut emitted_v_keys,
                            lookup,
                        );
                        lines.push("END_VAR".to_owned());
                    }
                }
                let root_members = direct_child(main_part, "Payload")
                    .and_then(|payload| direct_child(payload, "Root"))
                    .map(|root| direct_children(root, "Member"))
                    .unwrap_or_default();
                if let Some(constant) = root_members
                    .iter()
                    .find(|member| member.attribute("Name") == Some("Constant"))
                {
                    let constants = direct_children(*constant, "Member");
                    if !constants.is_empty() {
                        lines.push("VAR CONSTANT".to_owned());
                        render_member_list(
                            &constants,
                            &subparts,
                            &ext_map,
                            &comments,
                            "",
                            "  ",
                            &mut lines,
                            &mut unknowns,
                            db_vals.as_ref(),
                            "",
                            &mut emitted_v_keys,
                            lookup,
                        );
                        lines.push("END_VAR".to_owned());
                    }
                }
                lines.push("BEGIN".to_owned());
                if input.kind == BlockKind::Fb {
                    emit_extra_values(
                        doc,
                        main_part,
                        &emitted_v_keys,
                        lookup,
                        &mut lines,
                        &mut unknowns,
                        false,
                    );
                }
            }
        }
    } else if input.kind == BlockKind::Db {
        lines.push("BEGIN".to_owned());
        lines.push("END_DATA_BLOCK".to_owned());
        return Ok(RenderedBlock {
            text: lines.join("\n"),
            scl: false,
            unknowns,
            unrendered_networks,
            protected,
            multilingual_comments: comments.multilingual,
        });
    } else if input.kind == BlockKind::Udt {
        lines.push("END_TYPE".to_owned());
        return Ok(RenderedBlock {
            text: lines.join("\n"),
            scl: false,
            unknowns,
            unrendered_networks,
            protected,
            multilingual_comments: comments.multilingual,
        });
    } else {
        lines.push("BEGIN".to_owned());
    }

    // Code block networks (FB, FC, OB)
    let nw_titles = collect_dict_map(&label, "NetworkTitles", &input.nw_titles)?;
    let nw_comments = collect_dict_map(&label, "NetworkComments", &input.nw_comments)?;
    let multilingual_comments =
        comments.multilingual + nw_titles.multilingual + nw_comments.multilingual;
    let ic_map = stl::load_ident_map(ic_doc.as_ref());

    let mut parsed_nws: Vec<ParsedNetwork<'_>> = Vec::new();
    for (idx, bytes) in &input.networks {
        if bytes.is_empty() {
            parsed_nws.push(ParsedNetwork {
                idx: *idx,
                pos: None,
                raw_pos: None,
                doc: None,
            });
            continue;
        }
        let doc = parse_xml(&label, "Network", bytes)?;
        let raw_pos = doc
            .root_element()
            .attribute("NetPos")
            .map(ToOwned::to_owned);
        let pos = raw_pos.as_deref().and_then(|s| s.parse::<i64>().ok());
        parsed_nws.push(ParsedNetwork {
            idx: *idx,
            pos,
            raw_pos,
            doc: Some(doc),
        });
    }
    parsed_nws.sort_by_key(|nw| nw.idx);
    let mut pos_counts: BTreeMap<i64, usize> = BTreeMap::new();
    for nw in &parsed_nws {
        if let Some(pos) = nw.pos {
            *pos_counts.entry(pos).or_default() += 1;
        }
    }
    let positions_ok = parsed_nws.iter().all(|nw| nw.pos.is_some())
        && pos_counts.values().all(|count| *count == 1);
    if positions_ok {
        parsed_nws.sort_by_key(|nw| nw.pos);
    }

    if parsed_nws.is_empty() && has_protection_marker(ident_doc.as_ref()) {
        protected = true;
        lines.push("// ?? know-how protected block: no networks readable".to_owned());
    } else if parsed_nws.is_empty() {
        unknowns += 1;
        lines.push("// ?? networks: missing??".to_owned());
    }

    let scl = !parsed_nws.is_empty()
        && parsed_nws.iter().all(|nw| {
            nw.pos.is_some()
                && nw
                    .doc
                    .as_ref()
                    .is_some_and(|doc| doc.root_element().attribute("Lang") == Some("SCL"))
        });
    // An SCL source has no NETWORK: a LAD or FBD block of SCL networks keeps them as regions.
    let regions = scl && parsed_nws.len() > 1;
    for nw in parsed_nws {
        let shown_pos = nw
            .pos
            .map(|pos| pos.to_string())
            .or_else(|| nw.raw_pos.clone())
            .unwrap_or_else(|| format!("key {}", nw.idx));
        if regions {
            let title = nw_titles.get(nw.idx).map(|(title, _)| title.trim());
            lines.push(match title.filter(|title| !title.is_empty()) {
                Some(title) => format!("REGION {title}"),
                None => format!("REGION Network {shown_pos}"),
            });
        } else if !scl {
            lines.push("NETWORK".to_owned());
        }
        if nw.pos.is_none() {
            unknowns += 1;
            match &nw.raw_pos {
                Some(raw) => lines.push(format!(
                    "// ?? network key {}: invalid NetPos {raw:?}??",
                    nw.idx
                )),
                None => lines.push(format!("// ?? network key {}: no NetPos??", nw.idx)),
            }
        } else if nw
            .pos
            .is_some_and(|pos| pos_counts.get(&pos).copied().unwrap_or(0) > 1)
        {
            unknowns += 1;
            lines.push(format!(
                "// ?? network key {}: duplicate NetPos {}??",
                nw.idx,
                nw.pos.unwrap_or_default()
            ));
        }
        let Some(nw_doc) = nw.doc else {
            unknowns += 1;
            lines.push(format!("// ?? network key {}: empty document??", nw.idx));
            continue;
        };
        let root = nw_doc.root_element();
        if let Some((title, duplicate)) = nw_titles.get(nw.idx) {
            if duplicate {
                unknowns += 1;
                lines.push(format!(
                    "TITLE = {title} ??duplicate network title key {}??",
                    nw.idx
                ));
            } else if !scl {
                lines.push(format!("TITLE = {title}"));
            } else if !regions && !title.trim().is_empty() {
                lines.push(format!("// {}", title.trim()));
            }
        }
        if let Some((cmt, duplicate)) = nw_comments.get(nw.idx) {
            let marker = if duplicate {
                unknowns += 1;
                format!(" ??duplicate network comment key {}??", nw.idx)
            } else {
                String::new()
            };
            let mut first = true;
            for cln in cmt.lines() {
                let trimmed = cln.trim();
                if !trimmed.is_empty() {
                    let suffix = if first { marker.as_str() } else { "" };
                    first = false;
                    lines.push(format!("// {trimmed}{suffix}"));
                }
            }
            if first && !marker.is_empty() {
                lines.push(format!("//{marker}"));
            }
        }
        let Some(lang) = root.attribute("Lang").filter(|lang| !lang.is_empty()) else {
            unknowns += 1;
            *unrendered_networks.entry("no_Lang".to_owned()).or_default() += 1;
            lines.push(format!("// ?? network {shown_pos}: no Lang??"));
            continue;
        };
        match lang {
            "SCL" => lines.push(scl::render_scl_network(root, &mut unknowns)),
            "STL" => lines.push(stl::render_stl_network(root, &ic_map, &mut unknowns)),
            other => {
                unknowns += 1;
                *unrendered_networks.entry(other.to_owned()).or_default() += 1;
                lines.push(format!("// ?? network {shown_pos}: {other} not rendered"));
            }
        }
        if regions {
            lines.push("END_REGION".to_owned());
        }
    }

    let end_kw = match input.kind {
        BlockKind::Fb => "END_FUNCTION_BLOCK",
        BlockKind::Fc => "END_FUNCTION",
        BlockKind::Ob => "END_ORGANIZATION_BLOCK",
        BlockKind::Db => "END_DATA_BLOCK",
        BlockKind::Udt => "END_TYPE",
    };
    lines.push(end_kw.to_owned());

    Ok(RenderedBlock {
        text: lines.join("\n"),
        scl,
        unknowns,
        unrendered_networks,
        protected,
        multilingual_comments,
    })
}

fn dtl_field_lines(prefix: &str, value: &str) -> Vec<String> {
    let Some(rest) = value.strip_prefix("DTL#") else {
        return Vec::new();
    };
    let mut parts = rest.splitn(4, '-');
    let (Some(y), Some(mo), Some(d), Some(tail)) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return Vec::new();
    };
    let (Ok(year), Ok(month), Ok(day)) = (y.parse::<i64>(), mo.parse::<i64>(), d.parse::<i64>())
    else {
        return Vec::new();
    };
    let (time, frac) = tail.split_once('.').unwrap_or((tail, "0"));
    let mut hms = time.split(':');
    let (Some(h), Some(mi), Some(s)) = (hms.next(), hms.next(), hms.next()) else {
        return Vec::new();
    };
    if frac.is_empty() || frac.len() > 9 || !frac.chars().all(|c| c.is_ascii_digit()) {
        return Vec::new();
    }
    let padded = format!("{frac:0<9}");
    let (Ok(hour), Ok(minute), Ok(second), Ok(nanos)) = (
        h.parse::<i64>(),
        mi.parse::<i64>(),
        s.parse::<i64>(),
        padded.parse::<i64>(),
    ) else {
        return Vec::new();
    };
    if year == 1970
        && month == 1
        && day == 1
        && hour == 0
        && minute == 0
        && second == 0
        && nanos == 0
    {
        return Vec::new();
    }
    let weekday = weekday_sunday1(year, month, day);
    vec![
        format!("  {prefix}.YEAR := {year};"),
        format!("  {prefix}.MONTH := {month};"),
        format!("  {prefix}.DAY := {day};"),
        format!("  {prefix}.WEEKDAY := {weekday};"),
        format!("  {prefix}.HOUR := {hour};"),
        format!("  {prefix}.MINUTE := {minute};"),
        format!("  {prefix}.SECOND := {second};"),
        format!("  {prefix}.NANOSECOND := {nanos};"),
    ]
}

fn weekday_sunday1(year: i64, month: i64, day: i64) -> i64 {
    let (y, m) = if month < 3 {
        (year - 1, month + 12)
    } else {
        (year, month)
    };
    let k = y.rem_euclid(100);
    let j = y.div_euclid(100);
    let h = (day + (13 * (m + 1)) / 5 + k + k / 4 + j / 4 + 5 * j).rem_euclid(7);
    (h + 6).rem_euclid(7) + 1
}

#[allow(clippy::too_many_arguments)]
fn render_db_body(
    doc: &Document<'_>,
    main_part: Node<'_, '_>,
    subparts: &[Node<'_, '_>],
    ext_map: &BTreeMap<&str, String>,
    comments: &LineComments,
    ident_doc: Option<&Document<'_>>,
    lookup: &BTreeMap<&str, BlockTextInput<'_>>,
    lines: &mut Vec<String>,
    unknowns: &mut usize,
    emitted_v_keys: &mut BTreeSet<String>,
) {
    let mut db_type = "";
    let mut is_opt = false;
    let mut ofname = "";
    if let Some(idoc) = ident_doc {
        let iroot = idoc.root_element();
        if let Some(dbt) = direct_child(iroot, "DatablockType") {
            db_type = dbt.attribute("type").unwrap_or("");
            ofname = dbt.attribute("ofname").unwrap_or("");
        }
        if let Some(osa) = direct_child(iroot, "OnlySymbolicAccess") {
            is_opt = osa.text() == Some("True");
        }
    }
    if !matches!(db_type, "IDBofFB" | "DBOfType")
        && let Some(payload) = direct_child(main_part, "Payload")
        && let Some(root_el) = direct_child(payload, "Root")
    {
        let members = direct_children(root_el, "Member");
        if !is_opt {
            lines.push("STRUCT".to_owned());
            render_member_list(
                &members,
                subparts,
                ext_map,
                comments,
                "",
                "  ",
                lines,
                unknowns,
                None,
                "",
                emitted_v_keys,
                lookup,
            );
            lines.push("END_STRUCT;".to_owned());
        } else {
            render_retain_runs(
                &members,
                subparts,
                ext_map,
                comments,
                lines,
                unknowns,
                None,
                emitted_v_keys,
                lookup,
            );
        }
    }

    let own_trees = build_section_id_trees(doc);
    let target_doc = if matches!(db_type, "IDBofFB" | "DBOfType") && !ofname.is_empty() {
        lookup
            .get(ofname)
            .and_then(|t| t.block_interface)
            .and_then(|b| std::str::from_utf8(b).ok())
            .and_then(|s| Document::parse(s).ok())
    } else {
        None
    };
    let target_trees = target_doc
        .as_ref()
        .map(build_section_id_trees)
        .unwrap_or_default();

    lines.push("BEGIN".to_owned());
    for (k, v) in collect_direct_block_vals(main_part) {
        let mut resolved = None;
        for tree in &own_trees {
            resolved = resolve_id_path(&k, &tree.nodes, &tree.subparts, &tree.ext_map, lookup, 0);
            if resolved.is_some() {
                break;
            }
        }
        if resolved.is_none() {
            for tree in &target_trees {
                resolved =
                    resolve_id_path(&k, &tree.nodes, &tree.subparts, &tree.ext_map, lookup, 0);
                if resolved.is_some() {
                    break;
                }
            }
        }
        if resolved.is_none()
            && !ofname.is_empty()
            && let Some(fields) = system_fields(ofname)
        {
            resolved = resolve_sys_path(&k, fields);
        }
        if let Some(rname) = resolved {
            for line in dtl_field_lines(&rname, &v) {
                lines.push(line);
            }
            lines.push(format!("  {rname} := {v};"));
        } else {
            *unknowns += 1;
            lines.push(format!("  ??ID:{k}?? := {v};"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn empty_input(kind: BlockKind, number: u32, name: &str) -> BlockTextInput<'_> {
        BlockTextInput {
            kind,
            number,
            name,
            title: None,
            comment: None,
            non_retain: false,
            ident_es: None,
            block_interface: None,
            line_comments: vec![],
            ident_container: None,
            networks: vec![],
            nw_titles: vec![],
            nw_comments: vec![],
        }
    }

    const MIN_IDENT: &[u8] = b"<IdentES/>";
    const MIN_FC_BI: &[u8] = br#"<BlockInterface><Part Kind="BlockSource">
      <Payload><Root /></Payload>
      <SubParts><Part Kind="ReturnSection"><Payload><Member>
        <Member ID="51" Name="Ret_Val" Type="Void" />
      </Member></Payload></Part></SubParts>
    </Part></BlockInterface>"#;
    const MIN_CODE_BI: &[u8] = br#"<BlockInterface><Part Kind="BlockSource">
      <Payload><Root /></Payload>
    </Part></BlockInterface>"#;

    #[test]
    fn decodes_xml_names_and_quotes_reserved() {
        assert_eq!(decode_xml_name("Pump_x0020_1"), "Pump 1");
        assert_eq!(decode_xml_name("Tag_x0023_A"), "Tag#A");
        assert_eq!(quote_if_needed("Speed"), "Speed");
        assert_eq!(quote_if_needed("Name"), "\"Name\"");
        assert_eq!(quote_if_needed("Pump 1"), "\"Pump 1\"");
    }

    #[test]
    fn renders_synthetic_fc_with_stl_and_ident_container() {
        let ic = br#"<IdentContainer>
          <Ident RefId="1" Name="Flag" Scope="Global"><Access><SimpleAccess Range="Memory" /></Access></Ident>
          <Ident RefId="2" Name="OutVal" Scope="Local"><Access><InterfaceAccess /></Access></Ident>
        </IdentContainer>"#;
        let nw = br#"<Network Lang="STL" NetPos="0">
          <Statements>
            <Statement><Token Kw="1" DispName="A" /><OpdAccess NumBLs="1" RefId="1" /><LC NumBLs="1" DispName="check" /></Statement>
            <Statement><Token Kw="2" DispName="=" /><OpdAccess NumBLs="1" RefId="2" /></Statement>
          </Statements>
        </Network>"#;
        let mut fc = empty_input(BlockKind::Fc, 10, "CheckFlag");
        fc.ident_es = Some(MIN_IDENT);
        fc.block_interface = Some(MIN_FC_BI);
        fc.ident_container = Some(ic);
        fc.networks = vec![(0, nw)];
        let out = render_block(&fc, &BTreeMap::new()).unwrap();
        assert_eq!(out.unknowns, 0);
        assert!(out.text.contains("FUNCTION \"CheckFlag\""));
        assert!(out.text.contains("A \"Flag\"; //check"));
        assert!(out.text.contains("= #OutVal"));
        assert!(out.text.contains("END_FUNCTION"));
    }

    #[test]
    fn stl_call_names_the_return_value_and_leaves_out_unassigned_parameters() {
        let ic = br#"<IdentContainer>
          <Ident RefId="1" Name="Scale" Scope="Global"><Access><FCBlock /></Access></Ident>
          <Ident RefId="2" Scope="BlockInterfaceInfo"><Parameter Name="Raw" Section="Input" />
            <Parameter Name="Ret_Val" Section="Return" /><Parameter Name="Limit" Section="Input" /></Ident>
          <Ident RefId="3" Name="In" Scope="Local"><Access><InterfaceAccess /></Access></Ident>
          <Ident RefId="4" Name="Out" Scope="Local"><Access><InterfaceAccess /></Access></Ident>
        </IdentContainer>"#;
        let nw = br#"<Network Lang="STL" NetPos="0"><Statements>
          <Statement><Token DispName="CALL" /><OpdAccess NumBLs="1" RefId="1" /><CallInfo RefId="2">
            <ParaExpression FPNum="1"><OpdAccess RefId="3" /></ParaExpression>
            <ParaExpression FPNum="2" DispName="Limit" />
            <ParaExpression FPNum="3"><OpdAccess RefId="4" /></ParaExpression>
          </CallInfo></Statement></Statements></Network>"#;
        let mut fc = empty_input(BlockKind::Fc, 11, "Caller");
        fc.ident_es = Some(MIN_IDENT);
        fc.block_interface = Some(MIN_FC_BI);
        fc.ident_container = Some(ic);
        fc.networks = vec![(0, nw)];
        let out = render_block(&fc, &BTreeMap::new()).unwrap();
        assert_eq!(out.unknowns, 0);
        assert!(
            out.text
                .contains("CALL \"Scale\"\n( Raw := #In ,\n  Ret_Val := #Out\n);"),
            "{}",
            out.text
        );
    }

    #[test]
    fn renders_synthetic_fb_with_scl_for_region_mod_and_block_comment() {
        let nw = br##"<Network Lang="SCL" NetPos="0"><SCLSource><RootStatements>
          <Statement SI="STRegion" TE="REGION"><Fold>
            <BL NumBLs="1" /><Const SI="ConstRegion" TE="Loop" /><NL />
            <Statement SI="STFOR" TE="FOR"><Fold>
              <BL /><SymVa ODN="#i" /><OpAs /><Const TE="0" /><BL />
              <KwTO /><BL /><Const TE="9" /><BL /><KwBY /><BL /><Const TE="1" /><BL /><KwDO /><NL />
              <SymVa ODN="#r" /><OpAs /><SymVa ODN="#i" /><BL /><OpMOD /><BL /><Const TE="2" /><FiSt /><NL />
              <KwENDFOR /><FiSt />
            </Fold></Statement><NL />
            <KwEndRegion /><Const SI="ConstRegion" TE=";" />
          </Fold></Statement><NL />
          <BC><Fold><BCL TE="note" /><BCE /></Fold></BC>
        </RootStatements></SCLSource></Network>"##;
        let mut fb = empty_input(BlockKind::Fb, 20, "Calc");
        fb.ident_es = Some(MIN_IDENT);
        fb.block_interface = Some(MIN_CODE_BI);
        fb.networks = vec![(0, nw)];
        let out = render_block(&fb, &BTreeMap::new()).unwrap();
        assert_eq!(out.unknowns, 0);
        assert!(out.text.contains("REGION Loop"));
        assert!(out.text.contains("FOR #i:=0 TO 9 BY 1 DO"));
        assert!(out.text.contains("#r:=#i MOD 2;"));
        assert!(out.text.contains("END_FOR;"));
        assert!(out.text.contains("END_REGION;"));
        assert!(out.text.contains("(*note*)"));
    }

    #[test]
    fn marks_unrendered_lad_network_and_protected_block() {
        let nw = br#"<Network Lang="LAD_CLASSIC" NetPos="3" />"#;
        let mut fc = empty_input(BlockKind::Fc, 3, "Ladder");
        fc.networks = vec![(0, nw)];
        let out = render_block(&fc, &BTreeMap::new()).unwrap();
        assert_eq!(out.unrendered_networks.get("LAD_CLASSIC"), Some(&1));
        assert!(
            out.text
                .contains("// ?? network 3: LAD_CLASSIC not rendered")
        );

        let mut khp = empty_input(BlockKind::Fb, 4, "Secret");
        khp.ident_es = Some(
            br#"<IdentES><KHP_BLOCK_MODEL_VERSION>2.0.0.6</KHP_BLOCK_MODEL_VERSION></IdentES>"#,
        );
        let pout = render_block(&khp, &BTreeMap::new()).unwrap();
        assert!(pout.protected);
        assert!(pout.text.contains("know-how protected"));
    }

    #[test]
    fn renders_system_type_default_literal_and_resolves_fields() {
        let bi = br#"<BlockInterface><Part Kind="DataTypeSource">
          <Payload><Root>
            <Member ID="51" Name="Link" Type="TCON_IP_v4" SubPartIndex="0" />
          </Root></Payload>
          <SubParts>
            <Part Kind="Values"><Payload><Values>
              <V p="51:51" v="7" /><V p="51:52" v="3" /><V p="51:53" v="11" />
              <V p="51:54" v="1" />
              <V p="51:55:51[1]" v="10" /><V p="51:55:51[2]" v="20" />
              <V p="51:55:51[3]" v="30" /><V p="51:55:51[4]" v="40" />
              <V p="51:56" v="900" /><V p="51:57" v="901" />
            </Values></Payload></Part>
          </SubParts>
        </Part></BlockInterface>"#;
        let mut udt = empty_input(BlockKind::Udt, 10, "Settings");
        udt.ident_es = Some(MIN_IDENT);
        udt.block_interface = Some(bi);
        let out = render_block(&udt, &BTreeMap::new()).unwrap();
        assert_eq!(out.unknowns, 0);
        assert!(
            out.text
                .contains("Link : TCON_IP_v4 := (7, 3, 11, 1, ([10, 20, 30, 40]), 900, 901);"),
            "{}",
            out.text
        );
    }

    #[test]
    fn renders_nested_struct_default_as_empty_tuple() {
        let inner = br#"<BlockInterface><Part Kind="DataTypeSource">
          <Payload><Root>
            <Member ID="51" Name="Flags" SubPartIndex="1" />
            <Member ID="52" Name="Count" RID="0x02000005" />
          </Root></Payload>
          <SubParts>
            <Part />
            <Part Kind="Structure"><Payload><Member>
              <Member ID="51" Name="On" RID="0x02000001" />
              <Member ID="52" Name="Off" RID="0x02000001" />
            </Member></Payload></Part>
          </SubParts>
        </Part></BlockInterface>"#;
        let outer = br#"<BlockInterface><Part Kind="DataTypeSource">
          <Payload><Root>
            <Member ID="67" Name="Packed" Type="&#34;Inner&#34;" SubPartIndex="0" />
          </Root></Payload>
          <SubParts>
            <Part Kind="Values"><Payload><Values>
              <V p="67:51:51" v="FALSE" /><V p="67:51:52" v="FALSE" />
              <V p="67:52" v="0" />
            </Values></Payload></Part>
          </SubParts>
        </Part></BlockInterface>"#;
        let mut target = empty_input(BlockKind::Udt, 11, "Inner");
        target.block_interface = Some(inner);
        let mut lookup = BTreeMap::new();
        lookup.insert("Inner", target);
        let mut holder = empty_input(BlockKind::Udt, 12, "Holder");
        holder.ident_es = Some(MIN_IDENT);
        holder.block_interface = Some(outer);
        let out = render_block(&holder, &lookup).unwrap();
        assert_eq!(out.unknowns, 0);
        assert!(
            out.text.contains("Packed : \"Inner\" := ((), 0);"),
            "{}",
            out.text
        );
    }

    #[test]
    fn renders_dtl_field_lines_before_literal() {
        let bi = br#"<BlockInterface><Part Kind="DBSource">
          <Payload><Root>
            <Member ID="59" Name="Clock" Type="DTL" RID="0x02000043" />
            <Member ID="60" Name="Epoch" Type="DTL" RID="0x02000043" />
            <Member ID="61" Name="Half" Type="DTL" RID="0x02000043" />
          </Root></Payload>
          <SubParts>
            <Part Kind="Values"><Payload><Values>
              <V p="59" v="DTL#2024-02-29-10:20:30.123" />
              <V p="60" v="DTL#1970-01-01-00:00:00" />
              <V p="61" v="DTL#2024-01-01-00:00:00.5" />
            </Values></Payload></Part>
          </SubParts>
        </Part></BlockInterface>"#;
        let ident = br#"<IdentES><DatablockType type="SharedDB" oftype="Undef" ofnumber="0" />
          <OnlySymbolicAccess>True</OnlySymbolicAccess></IdentES>"#;
        let mut db = empty_input(BlockKind::Db, 13, "Times");
        db.ident_es = Some(ident);
        db.block_interface = Some(bi);
        let out = render_block(&db, &BTreeMap::new()).unwrap();
        assert_eq!(out.unknowns, 0);
        assert!(out.text.contains("  Clock.YEAR := 2024;\n"), "{}", out.text);
        assert!(out.text.contains("  Clock.MONTH := 2;\n"), "{}", out.text);
        assert!(out.text.contains("  Clock.WEEKDAY := 5;\n"), "{}", out.text);
        assert!(
            out.text.contains(
                "  Clock.NANOSECOND := 123000000;\n  Clock := DTL#2024-02-29-10:20:30.123;"
            ),
            "{}",
            out.text
        );
        assert!(!out.text.contains("Epoch.YEAR"), "{}", out.text);
        assert!(
            out.text.contains("  Epoch := DTL#1970-01-01-00:00:00;"),
            "{}",
            out.text
        );
        assert!(
            out.text
                .contains("  Half.NANOSECOND := 500000000;\n  Half := DTL#2024-01-01-00:00:00.5;"),
            "{}",
            out.text
        );
    }

    #[test]
    fn renders_fb_constant_section_and_system_ofname_fields() {
        let fb_bi = br#"<BlockInterface><Part Kind="BlockSource">
          <Payload><Root>
            <Member ID="8" Name="Constant" SubPartIndex="5">
              <Member ID="77" Name="Limit" RID="0x02000008" />
            </Member>
          </Root></Payload>
          <SubParts>
            <Part Kind="Values"><Payload><Values><V p="77" v="2.5" /></Values></Payload></Part>
          </SubParts>
        </Part></BlockInterface>"#;
        let mut fb = empty_input(BlockKind::Fb, 20, "Scaler");
        fb.ident_es = Some(MIN_IDENT);
        fb.block_interface = Some(fb_bi);
        fb.networks = vec![(
            1,
            br#"<Network Lang="STL" NetPos="1"><Statements /></Network>"#,
        )];
        let out = render_block(&fb, &BTreeMap::new()).unwrap();
        assert_eq!(out.unknowns, 0);
        assert!(
            out.text
                .contains("VAR CONSTANT\n  Limit : Real := 2.5;\nEND_VAR"),
            "{}",
            out.text
        );

        let db_bi = br#"<BlockInterface><Part Kind="Values"><Payload><Values>
          <V p="51" v="TRUE" /><V p="53" v="FALSE" />
        </Values></Payload></Part></BlockInterface>"#;
        let db_ident = br#"<IdentES><DatablockType type="IDBofSDT" oftype="SDT" ofnumber="31" ofname="GET" /></IdentES>"#;
        let mut db = empty_input(BlockKind::Db, 21, "Request");
        db.ident_es = Some(db_ident);
        db.block_interface = Some(db_bi);
        let out = render_block(&db, &BTreeMap::new()).unwrap();
        assert_eq!(out.unknowns, 0);
        assert!(out.text.contains("  REQ := TRUE;"), "{}", out.text);
        assert!(out.text.contains("  NDR := FALSE;"), "{}", out.text);
    }

    #[test]
    fn damaged_xml_returns_error_without_panic() {
        let mut bad = empty_input(BlockKind::Db, 2, "Broken");
        bad.ident_es = Some(b"<IdentES><unclosed");
        assert!(render_block(&bad, &BTreeMap::new()).is_err());
    }
    #[test]
    fn composite_literals_leave_gaps_and_unsupported_arrays_unresolved() {
        let bi = br#"<BlockInterface><Part Kind="DataTypeSource">
          <Payload><Root>
            <Member ID="51" Name="Rows" Type="Array[0..1] of &#34;Inner&#34;" />
            <Member ID="52" Name="Gap" Type="Array[0..2] of Int" />
            <Member ID="53" Name="Shifted" Type="Array[0..1] of Bool" />
            <Member ID="54" Name="Matrix" Type="Array[0..1, 0..1] of Int" />
          </Root></Payload>
          <SubParts><Part Kind="Values"><Payload><Values>
            <V p="51[0]:51" v="1" /><V p="51[0]:52" v="2" />
            <V p="52[0]" v="1" /><V p="52[2]" v="3" />
            <V p="53[1]" v="TRUE" /><V p="53[2]" v="FALSE" />
            <V p="54[0,0]" v="7" />
          </Values></Payload></Part></SubParts>
        </Part></BlockInterface>"#;
        let mut udt = empty_input(BlockKind::Udt, 30, "Rows");
        udt.ident_es = Some(MIN_IDENT);
        udt.block_interface = Some(bi);
        let out = render_block(&udt, &BTreeMap::new()).unwrap();
        assert!(
            !out.text.contains("Rows : Array[0..1] of \"Inner\" :="),
            "{}",
            out.text
        );
        assert!(
            !out.text.contains("Gap : Array[0..2] of Int :="),
            "{}",
            out.text
        );
        assert!(
            !out.text.contains("Shifted : Array[0..1] of Bool :="),
            "{}",
            out.text
        );
        assert!(
            !out.text.contains("Matrix : Array[0..1, 0..1] of Int :="),
            "{}",
            out.text
        );
        assert!(out.text.contains("51[0]:51"), "{}", out.text);
        assert!(out.text.contains("Gap[2]"), "{}", out.text);
        assert!(out.text.contains("Shifted[1]"), "{}", out.text);
        assert!(out.text.contains("Matrix[0,0]"), "{}", out.text);
    }

    #[test]
    fn composite_literals_require_ids_and_respect_depth_limit() {
        let inner = br#"<BlockInterface><Part Kind="DataTypeSource">
          <Payload><Root>
            <Member Name="NoId" Type="Int" />
          </Root></Payload>
        </Part></BlockInterface>"#;
        let outer = br#"<BlockInterface><Part Kind="DataTypeSource">
          <Payload><Root>
            <Member ID="67" Name="Packed" Type="&#34;Inner&#34;" />
          </Root></Payload>
          <SubParts><Part Kind="Values"><Payload><Values>
            <V p="67:51" v="1" />
          </Values></Payload></Part></SubParts>
        </Part></BlockInterface>"#;
        let mut target = empty_input(BlockKind::Udt, 31, "Inner");
        target.block_interface = Some(inner);
        let mut lookup = BTreeMap::new();
        lookup.insert("Inner", target);
        let mut holder = empty_input(BlockKind::Udt, 32, "Holder");
        holder.ident_es = Some(MIN_IDENT);
        holder.block_interface = Some(outer);
        let out = render_block(&holder, &lookup).unwrap();
        assert!(!out.text.contains("Packed : \"Inner\" :="), "{}", out.text);
        assert!(out.text.contains("67:51"), "{}", out.text);

        let mut deep_lookup = BTreeMap::new();
        let mut names = Vec::new();
        let mut docs = Vec::new();
        for index in 0..16 {
            names.push(format!("Depth{index}"));
            let next = if index == 15 {
                String::new()
            } else {
                format!(" Type=\\\"Depth{}\\\"", index + 1)
            };
            docs.push(
                format!(
                    "<BlockInterface><Part Kind=\"DataTypeSource\"><Payload><Root><Member ID=\"51\" Name=\"Next\"{next} /></Root></Payload></Part></BlockInterface>"
                )
                .into_bytes(),
            );
        }
        for (index, name) in names.iter().enumerate() {
            deep_lookup.insert(
                name.as_str(),
                BlockTextInput {
                    kind: BlockKind::Udt,
                    number: 100 + index as u32,
                    name: name.as_str(),
                    title: None,
                    comment: None,
                    non_retain: false,
                    ident_es: Some(MIN_IDENT),
                    block_interface: Some(&docs[index]),
                    line_comments: vec![],
                    ident_container: None,
                    networks: vec![],
                    nw_titles: vec![],
                    nw_comments: vec![],
                },
            );
        }
        let deep_outer = br#"<BlockInterface><Part Kind="DataTypeSource">
          <Payload><Root><Member ID="67" Name="Packed" Type="&#34;Depth0&#34;" /></Root></Payload>
          <SubParts><Part Kind="Values"><Payload><Values>
            <V p="67:51:51" v="1" />
          </Values></Payload></Part></SubParts>
        </Part></BlockInterface>"#;
        let mut deep_holder = empty_input(BlockKind::Udt, 33, "DeepHolder");
        deep_holder.ident_es = Some(MIN_IDENT);
        deep_holder.block_interface = Some(deep_outer);
        let deep_out = render_block(&deep_holder, &deep_lookup).unwrap();
        assert!(
            !deep_out.text.contains("Packed : \"Depth0\" :="),
            "{}",
            deep_out.text
        );
        assert!(deep_out.text.contains("67:51:51"), "{}", deep_out.text);
    }

    #[test]
    fn missing_scalars_are_zero_only_for_numbers_and_bits() {
        let inner = br#"<BlockInterface><Part Kind="DataTypeSource">
          <Payload><Root>
            <Member ID="51" Name="Count" Type="Int" />
            <Member ID="52" Name="Label" Type="String" />
            <Member ID="53" Name="Flag" Type="Bool" />
          </Root></Payload>
        </Part></BlockInterface>"#;
        let outer = br#"<BlockInterface><Part Kind="DataTypeSource">
          <Payload><Root>
            <Member ID="67" Name="Packed" Type="&#34;Inner&#34;" />
          </Root></Payload>
          <SubParts><Part Kind="Values"><Payload><Values>
            <V p="67:53" v="TRUE" />
          </Values></Payload></Part></SubParts>
        </Part></BlockInterface>"#;
        let mut target = empty_input(BlockKind::Udt, 34, "Inner");
        target.block_interface = Some(inner);
        let mut lookup = BTreeMap::new();
        lookup.insert("Inner", target);
        let mut holder = empty_input(BlockKind::Udt, 35, "Holder");
        holder.ident_es = Some(MIN_IDENT);
        holder.block_interface = Some(outer);
        let out = render_block(&holder, &lookup).unwrap();
        assert_eq!(out.unknowns, 1, "{}", out.text);
        assert!(
            out.text.contains("Packed : \"Inner\" := (0, ??, TRUE);"),
            "{}",
            out.text
        );
    }

    #[test]
    fn nested_type_defaults_other_than_zero_prevent_empty_tuple() {
        let inner = br#"<BlockInterface><Part Kind="DataTypeSource">
          <Payload><Root>
            <Member ID="51" Name="Flag" Type="Bool" />
            <Member ID="52" Name="Count" Type="USInt" />
          </Root></Payload>
          <SubParts><Part Kind="Values"><Payload><Values>
            <V p="51" v="FALSE" /><V p="52" v="7" />
          </Values></Payload></Part></SubParts>
        </Part></BlockInterface>"#;
        let outer = br#"<BlockInterface><Part Kind="DataTypeSource">
          <Payload><Root>
            <Member ID="67" Name="Packed" Type="&#34;Inner&#34;" />
          </Root></Payload>
          <SubParts><Part Kind="Values"><Payload><Values>
            <V p="67:51" v="FALSE" /><V p="67:52" v="0" />
          </Values></Payload></Part></SubParts>
        </Part></BlockInterface>"#;
        let mut target = empty_input(BlockKind::Udt, 36, "Inner");
        target.block_interface = Some(inner);
        let mut lookup = BTreeMap::new();
        lookup.insert("Inner", target);
        let mut holder = empty_input(BlockKind::Udt, 37, "Holder");
        holder.ident_es = Some(MIN_IDENT);
        holder.block_interface = Some(outer);
        let out = render_block(&holder, &lookup).unwrap();
        assert!(
            out.text.contains("Packed : \"Inner\" := (FALSE, 0);"),
            "{}",
            out.text
        );
        assert!(
            !out.text.contains("Packed : \"Inner\" := ();"),
            "{}",
            out.text
        );
    }

    #[test]
    fn missing_documents_sections_and_member_types_are_visible() {
        let mut udt = empty_input(BlockKind::Udt, 40, "Broken");
        let out = render_block(&udt, &BTreeMap::new()).unwrap();
        assert!(
            out.text.contains("??BlockInterface:missing??"),
            "{}",
            out.text
        );
        assert!(out.unknowns >= 2);

        let bi = br#"<BlockInterface><Part Kind="DataTypeSource">
          <Payload><Root>
            <Member ID="51" Name="Typeless" />
          </Root></Payload>
        </Part></BlockInterface>"#;
        udt.ident_es = Some(MIN_IDENT);
        udt.block_interface = Some(bi);
        let out = render_block(&udt, &BTreeMap::new()).unwrap();
        assert!(
            out.text.contains("??Member:Typeless:no_Type??"),
            "{}",
            out.text
        );
        assert_eq!(out.unknowns, 1);

        let fb_bi = br#"<BlockInterface><Part Kind="BlockSource">
          <Payload><Root /></Payload>
          <SubParts><Part Kind="FutureSection"><Payload><Root>
            <Member ID="52" Name="Hidden" Type="Int" />
          </Root></Payload></Part></SubParts>
        </Part></BlockInterface>"#;
        let mut fb = empty_input(BlockKind::Fb, 46, "Future");
        fb.ident_es = Some(MIN_IDENT);
        fb.block_interface = Some(fb_bi);
        fb.networks = vec![(
            1,
            br#"<Network Lang="STL" NetPos="1"><Statements /></Network>"#,
        )];
        let out = render_block(&fb, &BTreeMap::new()).unwrap();
        assert!(
            out.text.contains("??SECTION:FutureSection:1_members??"),
            "{}",
            out.text
        );
        assert_eq!(out.unknowns, 1);
    }

    #[test]
    fn fc_return_and_optimization_flag_gaps_are_visible() {
        let bi = br#"<BlockInterface><Part Kind="BlockSource">
          <Payload><Root /></Payload>
          <SubParts><Part Kind="ReturnSection"><Payload><Member>
            <Member ID="51" Name="Ret_Val" RID="0x99999999" />
          </Member></Payload></Part></SubParts>
        </Part></BlockInterface>"#;
        let mut fc = empty_input(BlockKind::Fc, 41, "Ret");
        fc.ident_es = Some(MIN_IDENT);
        fc.block_interface = Some(bi);
        fc.networks = vec![(
            1,
            br#"<Network Lang="STL" NetPos="1"><Statements /></Network>"#,
        )];
        let out = render_block(&fc, &BTreeMap::new()).unwrap();
        assert!(
            out.text.contains("??FC:Return_RID:0x99999999??"),
            "{}",
            out.text
        );
        assert_eq!(out.unknowns, 1);

        let ident = br#"<IdentES><OnlySymbolicAccess>Maybe</OnlySymbolicAccess></IdentES>"#;
        let db_bi = br#"<BlockInterface><Part Kind="DBSource">
          <Payload><Root><Member ID="51" Name="V" Type="Int" /></Root></Payload>
        </Part></BlockInterface>"#;
        let mut db = empty_input(BlockKind::Db, 42, "Flag");
        db.ident_es = Some(ident);
        db.block_interface = Some(db_bi);
        let out = render_block(&db, &BTreeMap::new()).unwrap();
        assert!(out.text.contains("'??flag:Maybe??'"), "{}", out.text);
        assert_eq!(out.unknowns, 1);
    }

    #[test]
    fn empty_stl_network_stays_empty_but_missing_statements_is_visible() {
        let empty = br#"<Network Lang="STL" NetPos="1"><Statements /></Network>"#;
        let doc = parse_xml("FC 1 T", "Network", empty).unwrap();
        let mut unknowns = 0usize;
        assert_eq!(
            stl::render_stl_network(doc.root_element(), &BTreeMap::new(), &mut unknowns),
            ""
        );
        assert_eq!(unknowns, 0);
        let childless = br#"<Network Lang="STL" NetPos="1"></Network>"#;
        let doc = parse_xml("FC 1 T", "Network", childless).unwrap();
        assert_eq!(
            stl::render_stl_network(doc.root_element(), &BTreeMap::new(), &mut unknowns),
            ""
        );
        assert_eq!(unknowns, 0);
        let missing = br#"<Network Lang="STL" NetPos="1"><Other /></Network>"#;
        let doc = parse_xml("FC 1 T", "Network", missing).unwrap();
        let text = stl::render_stl_network(doc.root_element(), &BTreeMap::new(), &mut unknowns);
        assert_eq!(text, "??stl:no_Statements??");
        assert_eq!(unknowns, 1);
    }

    #[test]
    fn stl_operand_names_and_xdata_offsets_are_explicit() {
        let ic = br#"<IdentContainer>
          <Ident RefId="1" Name="" Scope="Global"><Access><SimpleAccess Type="Word" Range="XData" AbsOffset="192" /></Access></Ident>
          <Ident RefId="2" Name="" Scope="Global"><Access><SimpleAccess Type="Bool" Range="XData" AbsOffset="192" /></Access></Ident>
          <Ident RefId="3" Name="" Scope="Global"><Access><SimpleAccess Type="Byte" Range="XData" AbsOffset="24" /></Access></Ident>
          <Ident RefId="4" Name="" Scope="Global"><Access><SimpleAccess Type="DWord" Range="XData" AbsOffset="32" /></Access></Ident>
          <Ident RefId="5" Name="" Scope="Global"><Access><SimpleAccess Type="String" Range="XData" AbsOffset="192" /></Access></Ident>
          <Ident RefId="6" Name="" Scope="Local"><Access><InterfaceAccess /></Access></Ident>
        </IdentContainer>"#;
        let nw = br#"<Network Lang="STL" NetPos="1"><Statements>
          <Statement><Token DispName="T" /><OpdAccess NumBLs="1" RefId="1" /></Statement>
          <Statement><Token DispName="T" /><OpdAccess NumBLs="1" RefId="2" /></Statement>
          <Statement><Token DispName="T" /><OpdAccess NumBLs="1" RefId="3" /></Statement>
          <Statement><Token DispName="T" /><OpdAccess NumBLs="1" RefId="4" /></Statement>
          <Statement><Token DispName="T" /><OpdAccess NumBLs="1" RefId="5" /></Statement>
          <Statement><Token DispName="T" /><OpdAccess NumBLs="1" RefId="6" /></Statement>
        </Statements></Network>"#;
        let mut fc = empty_input(BlockKind::Fc, 43, "Ops");
        fc.ident_es = Some(MIN_IDENT);
        fc.block_interface = Some(MIN_FC_BI);
        fc.ident_container = Some(ic);
        fc.networks = vec![(1, nw)];
        let out = render_block(&fc, &BTreeMap::new()).unwrap();
        assert!(out.text.contains("%DIW24"), "{}", out.text);
        assert!(out.text.contains("%DIX24.0"), "{}", out.text);
        assert!(out.text.contains("%DIB3"), "{}", out.text);
        assert!(out.text.contains("%DID4"), "{}", out.text);
        assert!(
            out.text.contains("??XData String offset 192??"),
            "{}",
            out.text
        );
        assert!(
            out.text
                .contains("??stl.Operand:Local/InterfaceAccess:no_name??"),
            "{}",
            out.text
        );
        assert_eq!(out.unknowns, 2);
    }

    #[test]
    fn stl_formal_parameter_gaps_and_mismatches_are_visible() {
        let ic = br#"<IdentContainer>
          <Ident RefId="1" Name="Scale" Scope="Global"><Access><FCBlock /></Access></Ident>
          <Ident RefId="2" Scope="BlockInterfaceInfo"><Parameter Name="Raw" Section="Input" />
            <Parameter Name="Ret_Val" Section="Return" /></Ident>
          <Ident RefId="3" Name="In" Scope="Local"><Access><InterfaceAccess /></Access></Ident>
          <Ident RefId="4" Name="Out" Scope="Local"><Access><InterfaceAccess /></Access></Ident>
        </IdentContainer>"#;
        let nw = br#"<Network Lang="STL" NetPos="1"><Statements>
          <Statement><Token DispName="CALL" /><OpdAccess NumBLs="1" RefId="1" /><CallInfo RefId="2">
            <ParaExpression FPNum="1"><OpdAccess RefId="3" /></ParaExpression>
            <ParaExpression FPNum="2" DispName="Other"><OpdAccess RefId="4" /></ParaExpression>
          </CallInfo></Statement></Statements></Network>"#;
        let mut fc = empty_input(BlockKind::Fc, 44, "Formals");
        fc.ident_es = Some(MIN_IDENT);
        fc.block_interface = Some(MIN_FC_BI);
        fc.ident_container = Some(ic);
        fc.networks = vec![(1, nw)];
        let out = render_block(&fc, &BTreeMap::new()).unwrap();
        assert!(
            out.text.contains("??stl.Parameter:2:Ret_Val!=Other??"),
            "{}",
            out.text
        );
        assert_eq!(out.unknowns, 1);

        let ic2 = br#"<IdentContainer>
          <Ident RefId="1" Name="Scale" Scope="Global"><Access><FCBlock /></Access></Ident>
          <Ident RefId="2" Scope="BlockInterfaceInfo"><Parameter Section="Input" /></Ident>
          <Ident RefId="3" Name="In" Scope="Local"><Access><InterfaceAccess /></Access></Ident>
        </IdentContainer>"#;
        let nw2 = br#"<Network Lang="STL" NetPos="1"><Statements>
          <Statement><Token DispName="CALL" /><OpdAccess NumBLs="1" RefId="1" /><CallInfo RefId="2">
            <ParaExpression FPNum="1"><OpdAccess RefId="3" /></ParaExpression>
          </CallInfo></Statement></Statements></Network>"#;
        let mut fc = empty_input(BlockKind::Fc, 45, "NoName");
        fc.ident_es = Some(MIN_IDENT);
        fc.block_interface = Some(MIN_FC_BI);
        fc.ident_container = Some(ic2);
        fc.networks = vec![(1, nw2)];
        let out = render_block(&fc, &BTreeMap::new()).unwrap();
        assert!(
            out.text.contains("??stl.Parameter:1:Input:no_Name??"),
            "{}",
            out.text
        );
        assert_eq!(out.unknowns, 1);
    }

    #[test]
    fn network_positions_keep_key_order_when_missing_or_duplicated() {
        let nw1 = br#"<Network Lang="STL" NetPos="2"><Statements /></Network>"#;
        let nw2 = br#"<Network Lang="STL" NetPos="1"><Statements /></Network>"#;
        let mut fc = empty_input(BlockKind::Fc, 50, "Order");
        fc.ident_es = Some(MIN_IDENT);
        fc.block_interface = Some(MIN_FC_BI);
        fc.networks = vec![(1, nw1), (2, nw2)];
        let out = render_block(&fc, &BTreeMap::new()).unwrap();
        let first = out.text.find("TITLE").unwrap_or(0);
        assert_eq!(first, 0);

        let dup1 = br#"<Network Lang="STL" NetPos="1"><Statements /></Network>"#;
        let dup2 = br#"<Network Lang="STL" NetPos="1"><Statements /></Network>"#;
        let mut fc = empty_input(BlockKind::Fc, 51, "Dup");
        fc.ident_es = Some(MIN_IDENT);
        fc.block_interface = Some(MIN_FC_BI);
        fc.networks = vec![(1, dup1), (2, dup2)];
        let out = render_block(&fc, &BTreeMap::new()).unwrap();
        assert!(
            out.text.contains("?? network key 1: duplicate NetPos 1??"),
            "{}",
            out.text
        );
        assert!(
            out.text.contains("?? network key 2: duplicate NetPos 1??"),
            "{}",
            out.text
        );
        assert_eq!(out.unknowns, 2);

        let bad = br#"<Network Lang="STL"><Statements /></Network>"#;
        let mut fc = empty_input(BlockKind::Fc, 52, "Bad");
        fc.ident_es = Some(MIN_IDENT);
        fc.block_interface = Some(MIN_FC_BI);
        fc.networks = vec![(1, nw1), (2, bad)];
        let out = render_block(&fc, &BTreeMap::new()).unwrap();
        assert!(
            out.text.contains("?? network key 2: no NetPos??"),
            "{}",
            out.text
        );
        assert_eq!(out.unknowns, 1);
    }

    #[test]
    fn recursive_members_deep_scl_and_large_numbls_are_bounded() {
        let bi = br#"<BlockInterface><Part Kind="DataTypeSource">
          <Payload><Root><Member ID="51" Name="Loop" SubPartIndex="0" /></Root></Payload>
          <SubParts><Part Kind="Structure"><Payload><Member>
            <Member ID="52" Name="Again" SubPartIndex="0" />
          </Member></Payload></Part></SubParts>
        </Part></BlockInterface>"#;
        let mut udt = empty_input(BlockKind::Udt, 60, "Cycle");
        udt.ident_es = Some(MIN_IDENT);
        udt.block_interface = Some(bi);
        let out = render_block(&udt, &BTreeMap::new()).unwrap();
        assert!(
            out.text.contains("??Struct:recursive_SubPartIndex:0??"),
            "{}",
            out.text
        );
        assert!(out.unknowns >= 1);

        let mut deep = String::from("<RootStatements>");
        for _ in 0..200 {
            deep.push_str("<Fold>");
        }
        deep.push_str("<Const TE=\"1\" />");
        for _ in 0..200 {
            deep.push_str("</Fold>");
        }
        deep.push_str("</RootStatements>");
        let nw =
            format!(r#"<Network Lang="SCL" NetPos="1"><SCLSource>{deep}</SCLSource></Network>"#);
        let mut fb = empty_input(BlockKind::Fb, 61, "Deep");
        fb.ident_es = Some(MIN_IDENT);
        fb.block_interface = Some(MIN_CODE_BI);
        fb.networks = vec![(1, nw.as_bytes())];
        let out = render_block(&fb, &BTreeMap::new()).unwrap();
        assert!(out.text.contains("??scl:depth_limit??"), "{}", out.text);

        let stl_nw = br#"<Network Lang="STL" NetPos="1"><Statements>
          <Statement><Token NumBLs="999999" DispName="A" /></Statement>
        </Statements></Network>"#;
        let scl_nw = br#"<Network Lang="SCL" NetPos="2"><SCLSource><RootStatements>
          <BL NumBLs="999999" /><Const TE="1" />
        </RootStatements></SCLSource></Network>"#;
        let mut fb = empty_input(BlockKind::Fb, 62, "Spaces");
        fb.ident_es = Some(MIN_IDENT);
        fb.block_interface = Some(MIN_CODE_BI);
        fb.networks = vec![(1, stl_nw), (2, scl_nw)];
        let out = render_block(&fb, &BTreeMap::new()).unwrap();
        assert!(out.text.contains("??stl.NumBLs:999999??"), "{}", out.text);
        assert!(out.text.contains("??BL:999999??"), "{}", out.text);
        assert!(out.text.len() < 10_000, "{}", out.text.len());
    }

    #[test]
    fn block_comment_lines_and_blank_trailing_line_are_rendered() {
        let nw = br#"<Network Lang="STL" NetPos="1"><Statements /></Network>"#;
        let mut fc = empty_input(BlockKind::Fc, 73, "Commented");
        fc.comment = Some("Line one\r\nLine two\r\n");
        fc.ident_es = Some(MIN_IDENT);
        fc.block_interface = Some(MIN_FC_BI);
        fc.networks = vec![(1, nw)];
        let out = render_block(&fc, &BTreeMap::new()).unwrap();
        assert!(
            out.text
                .contains("FUNCTION \"Commented\" : Void\n//Line one\n//Line two\n//\n"),
            "{}",
            out.text
        );
        assert_eq!(out.unknowns, 0, "{}", out.text);
    }

    #[test]
    fn an_ob_system_input_section_is_left_out() {
        let bi = br#"<BlockInterface><Part Kind="BlockSource">
          <Payload><Root /></Payload>
          <SubParts>
            <Part Kind="InputSection"><Payload><Root>
              <Member ID="1" Name="Initial_Call" Type="Bool" />
              <Member ID="2" Name="Remanence" Type="Bool" />
            </Root></Payload></Part>
            <Part Kind="TempSection"><Payload><Root>
              <Member ID="3" Name="Tmp" Type="Int" />
            </Root></Payload></Part>
          </SubParts>
        </Part></BlockInterface>"#;
        let nw = br#"<Network Lang="STL" NetPos="1"><Statements /></Network>"#;
        let mut ob = empty_input(BlockKind::Ob, 1, "Main");
        ob.ident_es = Some(MIN_IDENT);
        ob.block_interface = Some(bi);
        ob.networks = vec![(1, nw)];
        let out = render_block(&ob, &BTreeMap::new()).unwrap();
        assert!(!out.text.contains("VAR_INPUT"), "{}", out.text);
        assert!(
            out.text.contains("VAR_TEMP\n  Tmp : Int;\nEND_VAR"),
            "{}",
            out.text
        );
        assert_eq!(out.unknowns, 0, "{}", out.text);
    }

    #[test]
    fn multilingual_comments_are_counted_and_duplicate_paths_are_marked() {
        let bi = br#"<BlockInterface><Part Kind="DataTypeSource">
          <Payload><Root><Member ID="51" Name="V" Type="Int" /></Root></Payload>
        </Part></BlockInterface>"#;
        let comments = br#"<InterfaceLineComments>
          <Comment Path="51"><DictEntry>First</DictEntry><DictEntry>Second</DictEntry></Comment>
          <Comment Path="51"><DictEntry>Again</DictEntry></Comment>
        </InterfaceLineComments>"#;
        let mut udt = empty_input(BlockKind::Udt, 70, "Comments");
        udt.ident_es = Some(MIN_IDENT);
        udt.block_interface = Some(bi);
        udt.line_comments = vec![comments];
        let out = render_block(&udt, &BTreeMap::new()).unwrap();
        assert_eq!(out.multilingual_comments, 1);
        assert!(
            out.text.contains("// First ??duplicate comment path??"),
            "{}",
            out.text
        );
        assert_eq!(out.unknowns, 1);
    }

    #[test]
    fn duplicate_network_text_keys_are_marked() {
        let nw = br#"<Network Lang="STL" NetPos="1"><Statements /></Network>"#;
        let title_a = br#"<NetworkTitles><DictEntry>One</DictEntry><DictEntry>Uno</DictEntry></NetworkTitles>"#;
        let title_b = br#"<NetworkTitles><DictEntry>Two</DictEntry></NetworkTitles>"#;
        let mut fc = empty_input(BlockKind::Fc, 71, "Titles");
        fc.ident_es = Some(MIN_IDENT);
        fc.block_interface = Some(MIN_FC_BI);
        fc.networks = vec![(1, nw)];
        fc.nw_titles = vec![(1, title_a), (1, title_b)];
        let out = render_block(&fc, &BTreeMap::new()).unwrap();
        assert_eq!(out.multilingual_comments, 1);
        assert!(
            out.text
                .contains("TITLE = One ??duplicate network title key 1??"),
            "{}",
            out.text
        );
        assert!(
            !out.text.contains("?? network key 1: duplicate NetPos"),
            "{}",
            out.text
        );
        assert_eq!(out.unknowns, 1);
    }

    #[test]
    fn a_non_retain_db_says_so_between_its_version_and_its_type() {
        let ident = br#"<IdentES><HeaderData Version="0.1" />
          <DatablockType type="DBOfType" ofname="Invented" /></IdentES>"#;
        let mut db = empty_input(BlockKind::Db, 5, "Keep");
        db.ident_es = Some(ident);
        let kept = render_block(&db, &BTreeMap::new()).unwrap().text;
        assert!(!kept.contains("NON_RETAIN"), "{kept}");
        db.non_retain = true;
        let lost = render_block(&db, &BTreeMap::new()).unwrap().text;
        assert!(
            lost.contains("VERSION : 0.1\nNON_RETAIN\n\"Invented\"\n"),
            "{lost}"
        );
    }

    #[test]
    fn an_instance_of_a_library_instruction_names_it() {
        let ident = br#"<IdentES><OnlySymbolicAccess>True</OnlySymbolicAccess>
          <HeaderData Author="1ST" Family="COUNTER" Name="GET" Version="1.1" />
          <DatablockType type="IDBofSFB" ofnumber="14" ofname="GET_SFB_PART" /></IdentES>"#;
        let iface =
            br#"<BlockInterface><Part Kind="Values" Source="_BIVE:GET_SFB_PART/1.3.0/0-0"><SubParts>
          <Part Kind="BlockSource" Block="GET" /></SubParts></Part></BlockInterface>"#;
        let mut db = empty_input(BlockKind::Db, 6, "Read");
        db.ident_es = Some(ident);
        db.block_interface = Some(iface);
        let out = render_block(&db, &BTreeMap::new()).unwrap().text;
        assert!(
            out.starts_with(
                "DATA_BLOCK \"Read\"\n\
                 { InstructionName := 'GET'; LibVersion := '1.3'; S7_Optimized_Access := 'TRUE' }\n\
                 AUTHOR : '1ST'\nFAMILY : 'COUNTER'\nNAME : GET\nVERSION : 1.1\nGET\n"
            ),
            "{out}"
        );
    }

    #[test]
    fn a_ladder_block_of_scl_networks_is_an_scl_source() {
        let nw = |pos: u32, lang: &str| {
            format!("<Network Lang=\"{lang}\" NetPos=\"{pos}\"><SCLSource><RootStatements /></SCLSource></Network>")
                .into_bytes()
        };
        let (one, two, ladder) = (nw(1, "SCL"), nw(2, "SCL"), nw(2, "LAD"));
        let title =
            br#"<Comment RefID="21"><DictEntry Language="en-US">Fill</DictEntry></Comment>"#;
        let mut fb = empty_input(BlockKind::Fb, 31, "Mixed");
        fb.ident_es = Some(MIN_IDENT);
        fb.nw_titles = vec![(1, title)];
        fb.networks = vec![(1, &one), (2, &two)];
        let out = render_block(&fb, &BTreeMap::new()).unwrap();
        assert!(out.scl && !out.text.contains("NETWORK"), "{}", out.text);
        assert!(out.text.contains("REGION Fill\n"), "{}", out.text);
        assert!(out.text.contains("REGION Network 2\n"), "{}", out.text);
        assert_eq!(out.text.matches("END_REGION").count(), 2);
        fb.networks = vec![(1, &one)];
        let out = render_block(&fb, &BTreeMap::new()).unwrap();
        assert!(out.scl && !out.text.contains("REGION"), "{}", out.text);
        assert!(out.text.contains("BEGIN\n// Fill\n"), "{}", out.text);
        fb.networks = vec![(1, &one), (2, &ladder)];
        let out = render_block(&fb, &BTreeMap::new()).unwrap();
        assert!(
            !out.scl && out.text.contains("NETWORK\nTITLE = Fill\n"),
            "{}",
            out.text
        );
    }

    #[test]
    fn stl_statements_end_with_semicolon_and_double_underscore_is_quoted() {
        let bi = br#"<BlockInterface><Part Kind="BlockSource">
          <Payload><Root /></Payload>
          <SubParts>
            <Part Kind="TempSection"><Payload><Member>
              <Member ID="1" Name="__FillBits_1" Type="Bool" Remanence="Retain" />
            </Member></Payload></Part>
            <Part Kind="ReturnSection"><Payload><Member>
              <Member ID="51" Name="Ret_Val" Type="Void" />
            </Member></Payload></Part>
          </SubParts>
        </Part></BlockInterface>"#;
        let nw = br##"<Network Lang="STL" NetPos="1"><Statements>
          <Statement><Token DispName="SET" /></Statement>
          <Statement><Token DispName="SAVE" /><LC DispName="keep" /></Statement>
          <Statement><Token DispName="=" /><OpdAccess NumBLs="0" DispName="#Flag" /></Statement>
          <Statement><LC DispName="comment only" /></Statement>
          <Statement><Label><Token DispName="M010" /></Label><Token DispName="NOP 0" /></Statement>
        </Statements></Network>"##;
        let mut fc = empty_input(BlockKind::Fc, 72, "SemiTest");
        fc.ident_es = Some(MIN_IDENT);
        fc.block_interface = Some(bi);
        fc.networks = vec![(1, nw)];
        let out = render_block(&fc, &BTreeMap::new()).unwrap();
        assert!(
            out.text.contains("\"__FillBits_1\" : Bool;"),
            "{}",
            out.text
        );
        assert!(!out.text.contains("{Remanence="), "{}", out.text);
        assert!(out.text.contains("SET;\n"), "{}", out.text);
        assert!(out.text.contains("SAVE;//keep\n"), "{}", out.text);
        assert!(out.text.contains("= #Flag;\n"), "{}", out.text);
        assert!(out.text.contains("//comment only\n"), "{}", out.text);
        assert!(!out.text.contains("//comment only;"), "{}", out.text);
        assert!(out.text.contains("M010: NOP 0;"), "{}", out.text);
    }
}
