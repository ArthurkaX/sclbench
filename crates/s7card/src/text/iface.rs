//! Render block headers, declarations, interfaces, and member lists.

use super::deflit::composite_default_literal;
use super::systype::builtin_rid;
use super::{
    BlockTextInput, RESERVED_KEYWORDS, TextError, direct_child, direct_children, direct_members,
    is_simple_ident, parse_xml, quote_if_needed,
};
use crate::block::BlockKind;
use roxmltree::{Document, Node};
use std::collections::{BTreeMap, BTreeSet};

pub(crate) fn section_label(kind: &str) -> Option<&'static str> {
    match kind {
        "InputSection" => Some("VAR_INPUT"),
        "OutputSection" => Some("VAR_OUTPUT"),
        "InOutSection" => Some("VAR_IN_OUT"),
        "StaticSection" => Some("VAR"),
        "TempSection" => Some("VAR_TEMP"),
        "ConstantSection" => Some("VAR CONSTANT"),
        "ReturnSection" => Some("VAR_RETURN"),
        _ => None,
    }
}

pub(crate) fn build_external_rid_map<'a, 'input>(
    bi_root: Node<'a, 'input>,
) -> BTreeMap<&'a str, String> {
    let mut map = BTreeMap::new();
    for node in bi_root.descendants() {
        if node.is_element()
            && node.tag_name().name() == "External"
            && let (Some(rid), Some(name)) = (node.attribute("RID"), node.attribute("Name"))
        {
            map.insert(rid, format!("\"{name}\""));
        }
    }
    map
}

#[derive(Default)]
pub(crate) struct LineComments {
    texts: BTreeMap<String, String>,
    duplicates: BTreeSet<String>,
    pub(crate) multilingual: usize,
}

impl LineComments {
    fn get(&self, key: &str) -> Option<&str> {
        self.texts.get(key).map(String::as_str)
    }

    fn is_duplicate(&self, key: &str) -> bool {
        self.duplicates.contains(key)
    }
}

pub(crate) fn collect_line_comments(
    block_label: &str,
    comments_xml: &[&[u8]],
) -> Result<LineComments, TextError> {
    let mut out = LineComments::default();
    for bytes in comments_xml {
        if bytes.is_empty() {
            continue;
        }
        let doc = parse_xml(block_label, "InterfaceLineComments", bytes)?;
        for node in doc.root_element().descendants() {
            if !node.is_element() || node.tag_name().name() != "Comment" {
                continue;
            }
            let path = node.attribute("Path").unwrap_or("");
            if path.is_empty() {
                continue;
            }
            let texts: Vec<&str> = direct_children(node, "DictEntry")
                .into_iter()
                .filter_map(|child| child.text().filter(|text| !text.is_empty()))
                .collect();
            if texts.len() > 1 {
                out.multilingual += 1;
            }
            if let Some(text) = texts.first() {
                if out.texts.contains_key(path) {
                    out.duplicates.insert(path.to_owned());
                } else {
                    out.texts.insert(path.to_owned(), (*text).to_owned());
                }
            }
        }
    }
    Ok(out)
}

pub(crate) enum FcReturn {
    Named(String),
    Unknown(String),
}

pub(crate) fn extract_fc_return(
    input: &BlockTextInput<'_>,
    bi_doc: Option<&Document<'_>>,
) -> Option<FcReturn> {
    if input.kind != BlockKind::Fc {
        return None;
    }
    let Some(doc) = bi_doc else {
        return Some(FcReturn::Unknown("??FC:no_interface??".to_owned()));
    };
    let root = doc.root_element();
    for node in root.descendants() {
        if node.is_element()
            && node.tag_name().name() == "Part"
            && node.attribute("Kind") == Some("ReturnSection")
        {
            let Some(member) = direct_members(node).first().copied() else {
                return Some(FcReturn::Unknown("??FC:empty_ReturnSection??".to_owned()));
            };
            if let Some(t) = member.attribute("Type").filter(|t| !t.is_empty()) {
                return Some(FcReturn::Named(t.trim_matches('"').to_owned()));
            }
            if let Some(t) = member.attribute("RID").and_then(builtin_rid) {
                return Some(FcReturn::Named(t.to_owned()));
            }
            let rid = member.attribute("RID").unwrap_or("");
            return Some(FcReturn::Unknown(format!("??FC:Return_RID:{rid}??")));
        }
    }
    if let Some(main) = direct_child(root, "Part")
        && let Some(payload) = direct_child(main, "Payload")
    {
        for member in payload.descendants() {
            if member.is_element()
                && member.tag_name().name() == "Member"
                && member.attribute("Name") == Some("Return")
            {
                let Some(ret) = direct_child(member, "Member") else {
                    return Some(FcReturn::Unknown("??FC:empty_Return??".to_owned()));
                };
                if let Some(t) = ret.attribute("Type").filter(|t| !t.is_empty()) {
                    return Some(FcReturn::Named(t.trim_matches('"').to_owned()));
                }
                if let Some(t) = ret.attribute("RID").and_then(builtin_rid) {
                    return Some(FcReturn::Named(t.to_owned()));
                }
                let rid = ret.attribute("RID").unwrap_or("");
                return Some(FcReturn::Unknown(format!("??FC:Return_RID:{rid}??")));
            }
        }
    }
    Some(FcReturn::Unknown("??FC:no_ReturnSection??".to_owned()))
}

/// The library instruction a system instance DB belongs to, as TIA Portal's own sources name it.
struct SystemInstance<'a> {
    instruction: &'a str,
    /// `1.3` of `_BIVE:GET_SFB_PART/1.3.0/<guid>`.
    version: Option<String>,
}

/// `IDBofSFB` (GET, PUT, ...): the type is the library's instruction, which only the interface document names.
fn system_instance<'a>(
    ident_doc: &'a Document<'_>,
    bi_doc: Option<&'a Document<'_>>,
) -> Option<SystemInstance<'a>> {
    let dbt = direct_child(ident_doc.root_element(), "DatablockType")?;
    if dbt.attribute("type") != Some("IDBofSFB") {
        return None;
    }
    let parts = |kind: &'static str| {
        bi_doc?.descendants().find(move |n| {
            n.is_element() && n.tag_name().name() == "Part" && n.attribute("Kind") == Some(kind)
        })
    };
    let instruction = parts("BlockSource")?
        .attribute("Block")
        .filter(|name| is_simple_ident(name))?;
    let version = parts("Values")
        .and_then(|part| part.attribute("Source"))
        .and_then(|source| source.split('/').nth(1))
        .and_then(|version| {
            let mut numbers = version.split('.');
            let (major, minor) = (numbers.next()?, numbers.next()?);
            let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
            (digits(major) && digits(minor)).then(|| format!("{major}.{minor}"))
        });
    Some(SystemInstance {
        instruction,
        version,
    })
}

/// A header value the way TIA Portal writes it: `8SELPCU` and `COUNTER` are refused without quotes.
fn header_value(value: &str) -> String {
    let word = value.to_ascii_uppercase();
    if is_simple_ident(value)
        && !RESERVED_KEYWORDS.contains(&word.as_str())
        && !matches!(word.as_str(), "COUNTER" | "TIMER")
    {
        value.to_owned()
    } else {
        format!("'{}'", value.replace('\'', ""))
    }
}

pub(crate) fn render_header(
    input: &BlockTextInput<'_>,
    ident_doc: Option<&Document<'_>>,
    bi_doc: Option<&Document<'_>>,
    unknowns: &mut usize,
) -> Vec<String> {
    let kw = match input.kind {
        BlockKind::Db => "DATA_BLOCK",
        BlockKind::Udt => "TYPE",
        BlockKind::Fb => "FUNCTION_BLOCK",
        BlockKind::Fc => "FUNCTION",
        BlockKind::Ob => "ORGANIZATION_BLOCK",
    };
    let head = match extract_fc_return(input, bi_doc) {
        Some(FcReturn::Named(ret)) => format!("{kw} \"{}\" : {ret}", input.name),
        Some(FcReturn::Unknown(marker)) => {
            *unknowns += 1;
            format!("{kw} \"{}\" : {marker}", input.name)
        }
        None => format!("{kw} \"{}\"", input.name),
    };
    let mut lines = vec![head];
    if let Some(title) = input.title {
        lines.push(format!("TITLE = {title}"));
    }
    if let Some(doc) = ident_doc {
        let root = doc.root_element();
        let system = system_instance(doc, bi_doc);
        let library = system
            .as_ref()
            .and_then(|s| {
                let version = s.version.as_ref()?;
                let name = s.instruction;
                Some(format!(
                    "InstructionName := '{name}'; LibVersion := '{version}'; "
                ))
            })
            .unwrap_or_default();
        if let Some(osa) = direct_child(root, "OnlySymbolicAccess") {
            let text = osa.text().map(str::trim).unwrap_or("");
            let val = match text.to_ascii_lowercase().as_str() {
                "true" => Some("TRUE"),
                "false" => Some("FALSE"),
                _ => None,
            };
            if let Some(val) = val {
                lines.push(format!("{{ {library}S7_Optimized_Access := '{val}' }}"));
            } else {
                *unknowns += 1;
                let shown = if text.is_empty() { "empty" } else { text };
                lines.push(format!("{{ S7_Optimized_Access := '??flag:{shown}??' }}"));
            }
        }
        if let Some(hd) = direct_child(root, "HeaderData") {
            for key in ["Author", "Family", "Name", "Version"] {
                if let Some(v) = hd.attribute(key).filter(|s| !s.is_empty()) {
                    let v = if key == "Version" {
                        v.to_owned()
                    } else {
                        header_value(v)
                    };
                    lines.push(format!("{} : {v}", key.to_ascii_uppercase()));
                }
            }
        }
        if input.non_retain {
            lines.push("NON_RETAIN".to_owned());
        }
        if let Some(dbt) = direct_child(root, "DatablockType")
            && matches!(dbt.attribute("type"), Some("IDBofFB" | "DBOfType"))
            && let Some(ofname) = dbt.attribute("ofname").filter(|s| !s.is_empty())
        {
            lines.push(format!("\"{ofname}\""));
        }
        if let Some(system) = system {
            lines.push(system.instruction.to_owned());
        }
    }
    lines
}

const MAX_MEMBER_DEPTH: usize = 64;

#[allow(clippy::too_many_arguments)]
pub(crate) fn render_member_list(
    members: &[Node<'_, '_>],
    subparts: &[Node<'_, '_>],
    ext_map: &BTreeMap<&str, String>,
    comments: &LineComments,
    prefix_path: &str,
    indent: &str,
    lines: &mut Vec<String>,
    unknowns: &mut usize,
    db_vals: Option<&BTreeMap<String, String>>,
    id_prefix: &str,
    emitted_v_keys: &mut BTreeSet<String>,
    lookup: &BTreeMap<&str, BlockTextInput<'_>>,
) {
    let mut active = Vec::new();
    render_member_list_inner(
        members,
        subparts,
        ext_map,
        comments,
        prefix_path,
        indent,
        lines,
        unknowns,
        db_vals,
        id_prefix,
        emitted_v_keys,
        lookup,
        0,
        &mut active,
    );
}

#[allow(clippy::too_many_arguments)]
fn render_member_list_inner(
    members: &[Node<'_, '_>],
    subparts: &[Node<'_, '_>],
    ext_map: &BTreeMap<&str, String>,
    comments: &LineComments,
    prefix_path: &str,
    indent: &str,
    lines: &mut Vec<String>,
    unknowns: &mut usize,
    db_vals: Option<&BTreeMap<String, String>>,
    id_prefix: &str,
    emitted_v_keys: &mut BTreeSet<String>,
    lookup: &BTreeMap<&str, BlockTextInput<'_>>,
    depth: usize,
    active: &mut Vec<usize>,
) {
    for member in members {
        let mid = member.attribute("ID").unwrap_or("");
        let rid = member.attribute("RID").unwrap_or("");
        let name = match member.attribute("Name").filter(|s| !s.trim().is_empty()) {
            Some(name) => name,
            None => {
                *unknowns += 1;
                lines.push(format!("{indent}??Member:no_Name ID={mid} RID={rid}??;"));
                continue;
            }
        };
        let t_attr = member.attribute("Type");
        let spi = member.attribute("SubPartIndex");
        let acc = member.attribute("Accessibility");
        let at_id = member.attribute("AtMemberID");
        let id_path = if !id_prefix.is_empty() && !mid.is_empty() {
            format!("{id_prefix}:{mid}")
        } else if !mid.is_empty() {
            mid.to_owned()
        } else {
            id_prefix.to_owned()
        };
        let path = if prefix_path.is_empty() {
            name.to_owned()
        } else {
            format!("{prefix_path}.{name}")
        };

        let mut inline_struct_part = None;
        let mut inline_struct_idx = None;
        let typ_str = if let Some(t) = t_attr.filter(|s| !s.is_empty()) {
            t.to_owned()
        } else if let Some(builtin) = builtin_rid(rid) {
            builtin.to_owned()
        } else if let Some(ext) = ext_map.get(rid) {
            ext.clone()
        } else if let Some(spi_s) = spi
            && let Ok(idx) = spi_s.parse::<usize>()
            && let Some(sp) = subparts.get(idx)
            && sp.attribute("Kind") == Some("Structure")
        {
            inline_struct_part = Some(*sp);
            inline_struct_idx = Some(idx);
            "Struct".to_owned()
        } else {
            *unknowns += 1;
            if rid.is_empty() {
                format!("??Member:{}:no_Type??", quote_if_needed(name))
            } else {
                format!("??RID:{rid}??")
            }
        };

        let mut val_str = None;
        if let Some(vals) = db_vals {
            if let Some(v) = vals.get(&id_path) {
                val_str = Some(v.as_str());
                emitted_v_keys.insert(id_path.clone());
            } else if id_prefix.is_empty()
                && !mid.is_empty()
                && let Some(v) = vals.get(mid)
            {
                val_str = Some(v.as_str());
                emitted_v_keys.insert(mid.to_owned());
            }
        }

        let mut mods = Vec::new();
        // `Remanence` is told by the `VAR RETAIN` sections: TIA refuses it as an attribute of a member.
        if let Some(a) = acc.filter(|s| !s.is_empty()) {
            mods.push(format!("{{Access={a}}}"));
        }
        if let Some(at) = at_id.filter(|s| !s.is_empty()) {
            mods.push(format!("AT %{at}"));
        }
        let mod_s = if mods.is_empty() {
            String::new()
        } else {
            format!(" {}", mods.join(" "))
        };

        let mut cmt = "";
        let mut duplicate_comment = false;
        for key in [id_path.as_str(), path.as_str(), name] {
            if let Some(text) = comments.get(key) {
                cmt = text;
                duplicate_comment = comments.is_duplicate(key);
                break;
            }
        }
        let cmt_s = if cmt.is_empty() {
            String::new()
        } else if duplicate_comment {
            *unknowns += 1;
            format!(" // {cmt} ??duplicate comment path??")
        } else {
            format!(" // {cmt}")
        };

        if let Some(sp) = inline_struct_part {
            lines.push(format!(
                "{indent}{}{mod_s} : Struct{cmt_s}",
                quote_if_needed(name)
            ));
            if depth >= MAX_MEMBER_DEPTH {
                *unknowns += 1;
                lines.push(format!("{indent}  ??Struct:depth_limit??"));
            } else if let Some(idx) = inline_struct_idx
                && active.contains(&idx)
            {
                *unknowns += 1;
                lines.push(format!("{indent}  ??Struct:recursive_SubPartIndex:{idx}??"));
            } else if let Some(payload) = direct_child(sp, "Payload") {
                if let Some(inner) = direct_child(payload, "Member") {
                    let sub_members = direct_children(inner, "Member");
                    let next_indent = format!("{indent}  ");
                    if let Some(idx) = inline_struct_idx {
                        active.push(idx);
                    }
                    render_member_list_inner(
                        &sub_members,
                        subparts,
                        ext_map,
                        comments,
                        &path,
                        &next_indent,
                        lines,
                        unknowns,
                        db_vals,
                        &id_path,
                        emitted_v_keys,
                        lookup,
                        depth + 1,
                        active,
                    );
                    if inline_struct_idx.is_some() {
                        active.pop();
                    }
                } else {
                    *unknowns += 1;
                    lines.push(format!("{indent}  ??Struct:no_Member??"));
                }
            } else {
                *unknowns += 1;
                lines.push(format!("{indent}  ??Struct:no_Payload??"));
            }
            lines.push(format!("{indent}END_STRUCT;"));
        } else {
            let mut init_val = val_str.map(str::to_owned);
            if let Some(vals) = db_vals
                && let Some(literal) =
                    composite_default_literal(*member, subparts, ext_map, lookup, &id_path, vals)
            {
                for key in literal.used_keys {
                    emitted_v_keys.insert(key);
                }
                *unknowns += literal.unknowns;
                init_val = Some(literal.text);
            }
            let init_s = match init_val {
                Some(v) => format!(" := {v}"),
                None => String::new(),
            };
            lines.push(format!(
                "{indent}{}{mod_s} : {typ_str}{init_s};{cmt_s}",
                quote_if_needed(name)
            ));
        }
    }
}

pub(crate) fn collect_local_constant_values(
    ic_doc: Option<&Document<'_>>,
) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    let Some(doc) = ic_doc else {
        return map;
    };
    for node in doc.root_element().descendants() {
        if !node.is_element()
            || node.tag_name().name() != "Ident"
            || node.attribute("Scope") != Some("Local")
        {
            continue;
        }
        let Some(raw_name) = node.attribute("Name") else {
            continue;
        };
        let Some(access) = direct_child(node, "Access") else {
            continue;
        };
        let Some(constant) = direct_child(access, "Constant") else {
            continue;
        };
        let Some(value) = constant.attribute("ValueString").filter(|v| !v.is_empty()) else {
            continue;
        };
        map.entry(super::decode_xml_name(raw_name))
            .or_insert_with(|| value.to_owned());
    }
    map
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn render_constant_section(
    sec_lbl: &str,
    members: &[Node<'_, '_>],
    sp_subs: &[Node<'_, '_>],
    ext_map: &BTreeMap<&str, String>,
    comments: &LineComments,
    main_part: Node<'_, '_>,
    db_vals: Option<&BTreeMap<String, String>>,
    local_consts: &BTreeMap<String, String>,
    lines: &mut Vec<String>,
    unknowns: &mut usize,
    emitted_v_keys: &mut BTreeSet<String>,
    lookup: &BTreeMap<&str, BlockTextInput<'_>>,
) {
    let mut const_vals = db_vals
        .cloned()
        .unwrap_or_else(|| super::collect_direct_block_val_map(main_part));
    for member in members {
        let id = member.attribute("ID").unwrap_or("");
        let name = member.attribute("Name").unwrap_or("");
        if id.is_empty() || const_vals.contains_key(id) {
            continue;
        }
        if let Some(val) = local_consts.get(name) {
            const_vals.insert(id.to_owned(), val.clone());
        } else {
            const_vals.insert(
                id.to_owned(),
                format!("??constant:{}:no_value??", quote_if_needed(name)),
            );
            *unknowns += 1;
        }
    }
    lines.push(sec_lbl.to_owned());
    render_member_list(
        members,
        sp_subs,
        ext_map,
        comments,
        "",
        "  ",
        lines,
        unknowns,
        Some(&const_vals),
        "",
        emitted_v_keys,
        lookup,
    );
    lines.push("END_VAR".to_owned());
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn render_retain_runs(
    members: &[Node<'_, '_>],
    subparts: &[Node<'_, '_>],
    ext_map: &BTreeMap<&str, String>,
    comments: &LineComments,
    lines: &mut Vec<String>,
    unknowns: &mut usize,
    db_vals: Option<&BTreeMap<String, String>>,
    emitted_v_keys: &mut BTreeSet<String>,
    lookup: &BTreeMap<&str, BlockTextInput<'_>>,
) {
    let mut run = Vec::new();
    let mut run_ret: Option<bool> = None;
    for member in members {
        let is_ret = member.attribute("Remanence") == Some("Retain");
        if let Some(prev) = run_ret
            && prev != is_ret
        {
            lines.push(if prev {
                "VAR RETAIN".to_owned()
            } else {
                "VAR".to_owned()
            });
            render_member_list(
                &run,
                subparts,
                ext_map,
                comments,
                "",
                "  ",
                lines,
                unknowns,
                db_vals,
                "",
                emitted_v_keys,
                lookup,
            );
            lines.push("END_VAR".to_owned());
            run.clear();
        }
        run_ret = Some(is_ret);
        run.push(*member);
    }
    if !run.is_empty() {
        lines.push(if run_ret == Some(true) {
            "VAR RETAIN".to_owned()
        } else {
            "VAR".to_owned()
        });
        render_member_list(
            &run,
            subparts,
            ext_map,
            comments,
            "",
            "  ",
            lines,
            unknowns,
            db_vals,
            "",
            emitted_v_keys,
            lookup,
        );
        lines.push("END_VAR".to_owned());
    }
}

#[cfg(test)]
mod tests {
    use super::super::render_block;
    use super::BlockTextInput;
    use crate::block::BlockKind;
    use std::collections::BTreeMap;

    #[test]
    fn renders_fc_constant_section_subpart_from_ident_container() {
        let bi = br#"<BlockInterface><Part Kind="BlockSource">
          <Payload><Root /></Payload>
          <SubParts>
            <Part Kind="ReturnSection"><Payload><Member>
              <Member ID="51" Name="Ret_Val" RID="0x02000000" />
            </Member></Payload></Part>
            <Part Kind="ConstantSection"><Payload><Member>
              <Member ID="63" Name="2-zero_offset" RID="0x02000004" />
              <Member ID="64" Name="Unused_Const" RID="0x02000005" />
            </Member></Payload></Part>
          </SubParts>
        </Part></BlockInterface>"#;
        let ic = br#"<IdentContainer>
          <Ident Name="_x0032_-zero_offset" Scope="Local" RefId="61">
            <Access><Constant Type="Word" ValueString="16#0010" /></Access>
          </Ident>
        </IdentContainer>"#;
        let fc = BlockTextInput {
            kind: BlockKind::Fc,
            number: 32,
            name: "Scale",
            title: None,
            comment: None,
            non_retain: false,
            ident_es: Some(br#"<IdentES><OnlySymbolicAccess>True</OnlySymbolicAccess></IdentES>"#),
            block_interface: Some(bi),
            line_comments: Vec::new(),
            ident_container: Some(ic),
            networks: vec![(
                1,
                br#"<Network Lang="STL" NetPos="1"><Statements /></Network>"#,
            )],
            nw_titles: Vec::new(),
            nw_comments: Vec::new(),
        };
        let out = render_block(&fc, &BTreeMap::new()).unwrap();
        assert_eq!(out.unknowns, 1);
        assert!(
            out.text.contains(
                "VAR CONSTANT\n  \"2-zero_offset\" : Word := 16#0010;\n  Unused_Const : Int := ??constant:Unused_Const:no_value??;\nEND_VAR"
            ),
            "{}",
            out.text
        );
    }
}
