//! Render STL network XML (`<Statements>`) using `<IdentContainer>`.

use super::{MAX_NUM_BLS, decode_xml_name, direct_child, direct_children, quote_if_needed};
use roxmltree::{Document, Node};
use std::collections::{BTreeMap, BTreeSet};

pub(crate) fn load_ident_map<'a, 'input>(
    ic_doc: Option<&'a Document<'input>>,
) -> BTreeMap<&'a str, Node<'a, 'input>> {
    let mut map = BTreeMap::new();
    let Some(doc) = ic_doc else {
        return map;
    };
    for node in doc.root_element().descendants() {
        if node.is_element()
            && node.tag_name().name() == "Ident"
            && let Some(rid) = node.attribute("RefId")
        {
            map.insert(rid, node);
        }
    }
    map
}

fn spaces(n: usize) -> String {
    " ".repeat(n)
}

fn bl_prefix(node: Node<'_, '_>, unknowns: &mut usize) -> (usize, String) {
    let Some(raw) = node.attribute("NumBLs") else {
        return (0, String::new());
    };
    match raw.parse::<usize>() {
        Ok(n) if n <= MAX_NUM_BLS => (n, spaces(n)),
        _ => {
            *unknowns += 1;
            (1, format!("??stl.NumBLs:{raw}??"))
        }
    }
}

fn simple_access_marker(el: Node<'_, '_>, name: &str, unknowns: &mut usize) -> Option<String> {
    if !name.is_empty() {
        return None;
    }
    let range = el.attribute("Range").unwrap_or("?");
    let ty = el.attribute("Type").unwrap_or("?");
    let off_raw = el.attribute("AbsOffset").unwrap_or("?");
    if range == "XData"
        && let Ok(offset) = off_raw.parse::<u64>()
        && let Some(text) = match ty {
            "Bool" => Some(format!("%DIX{}.{}", offset / 8, offset % 8)),
            "Byte" if offset % 8 == 0 => Some(format!("%DIB{}", offset / 8)),
            "Word" if offset % 8 == 0 => Some(format!("%DIW{}", offset / 8)),
            "DWord" if offset % 8 == 0 => Some(format!("%DID{}", offset / 8)),
            _ => None,
        }
    {
        return Some(text);
    }
    *unknowns += 1;
    Some(format!("??{range} {ty} offset {off_raw}??"))
}

fn resolve_ident(ident: Node<'_, '_>, unknowns: &mut usize) -> String {
    let name = decode_xml_name(ident.attribute("Name").unwrap_or(""));
    let scope = ident.attribute("Scope").unwrap_or("");
    let Some(acc) = direct_child(ident, "Access") else {
        *unknowns += 1;
        return format!("??ident_no_access:{scope}??");
    };
    let Some(el) = acc.children().find(|c| c.is_element()) else {
        *unknowns += 1;
        return format!("??ident_no_access:{scope}??");
    };
    let kind = el.tag_name().name();
    match (scope, kind) {
        ("Constant", "Constant") => {
            let value = el
                .attribute("ValueString")
                .or_else(|| el.attribute("Value"))
                .filter(|s| !s.is_empty());
            match value {
                Some(v) => v.to_owned(),
                None => {
                    *unknowns += 1;
                    "??stl.Constant:no_value??".to_owned()
                }
            }
        }
        ("Label", "Label") | ("Local", "Address") | ("Instruction", "Instruction") => {
            if name.is_empty() {
                *unknowns += 1;
                format!("??stl.Operand:{scope}/{kind}:no_name??")
            } else {
                name
            }
        }
        ("Local", "InterfaceAccess") | ("Local", "MultiInstanceAccess") => {
            if name.is_empty() {
                *unknowns += 1;
                format!("??stl.Operand:{scope}/{kind}:no_name??")
            } else if name.starts_with(['#', '%']) {
                name
            } else {
                format!("#{}", quote_dotted(&name))
            }
        }
        ("Global", "GlobalAccess") => {
            if name.is_empty() {
                *unknowns += 1;
                "??stl.Operand:Global/GlobalAccess:no_name??".to_owned()
            } else if name.starts_with('%') {
                name
            } else {
                quote_dotted(&name)
            }
        }
        ("Global", "SimpleAccess") => {
            if let Some(marker) = simple_access_marker(el, &name, unknowns) {
                marker
            } else if name.starts_with(['%', '"']) {
                name
            } else {
                format!("\"{name}\"")
            }
        }
        ("Global", "FCBlock") | ("Global", "FBBlock") | ("Global", "AufDBBlock") => {
            if name.is_empty() {
                *unknowns += 1;
                format!("??stl.Operand:{scope}/{kind}:no_name??")
            } else if name.starts_with('"') {
                name
            } else {
                format!("\"{name}\"")
            }
        }
        ("Global", "Constant") => {
            let value = el
                .attribute("ValueString")
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned)
                .or_else(|| {
                    let n = decode_xml_name(ident.attribute("Name").unwrap_or(""));
                    if n.is_empty() { None } else { Some(n) }
                });
            match value {
                Some(v) => v,
                None => {
                    *unknowns += 1;
                    "??stl.Constant:no_value??".to_owned()
                }
            }
        }
        _ => {
            *unknowns += 1;
            format!("??stl.opd:{scope}/{kind}??")
        }
    }
}

struct FormalParam<'a> {
    name: Option<&'a str>,
    section: &'a str,
}

/// Formal parameters in `FPNum` order: the return value counts after all the others.
fn formal_params<'a>(ident: Node<'a, '_>) -> Vec<FormalParam<'a>> {
    let (returned, mut names): (Vec<_>, Vec<_>) = ident
        .descendants()
        .filter(|node| node.is_element() && node.tag_name().name() == "Parameter")
        .partition(|node| node.attribute("Section") == Some("Return"));
    names.extend(returned);
    names
        .into_iter()
        .map(|node| FormalParam {
            name: node.attribute("Name").filter(|name| !name.is_empty()),
            section: node.attribute("Section").unwrap_or(""),
        })
        .collect()
}

pub(crate) fn render_stl_network(
    root: Node<'_, '_>,
    ic_map: &BTreeMap<&str, Node<'_, '_>>,
    unknowns: &mut usize,
) -> String {
    let Some(stmts) = direct_child(root, "Statements") else {
        // A `<Network ...></Network>` without any child is an empty network: TIA exports it so.
        if !root.children().any(|child| {
            child.is_element() || child.text().is_some_and(|text| !text.trim().is_empty())
        }) {
            return String::new();
        }
        *unknowns += 1;
        return "??stl:no_Statements??".to_owned();
    };
    let mut lines: Vec<String> = Vec::new();
    for stmt in stmts.children().filter(|c| c.is_element()) {
        if stmt.tag_name().name() != "Statement" {
            *unknowns += 1;
            lines.push(format!("??stl_top:{}??", stmt.tag_name().name()));
            continue;
        }
        let mut parts: Vec<String> = Vec::new();
        let mut prev_tag: Option<&str> = None;
        let mut has_code = false;
        for ch in stmt.children().filter(|c| c.is_element()) {
            let ct = ch.tag_name().name();
            if ct != "LC" {
                has_code = true;
            }
            match ct {
                "Label" => {
                    if let Some(oa) = direct_child(ch, "OpdAccess") {
                        let (_, bl) = bl_prefix(oa, unknowns);
                        let rid = oa.attribute("RefId").unwrap_or("");
                        if let Some(dn) = oa.attribute("DispName").filter(|s| !s.is_empty()) {
                            parts.push(format!("{bl}{}:", decode_xml_name(dn)));
                        } else if let Some(ident) = ic_map.get(rid) {
                            parts.push(format!("{bl}{}:", resolve_ident(*ident, unknowns)));
                        } else {
                            *unknowns += 1;
                            parts.push(format!("{bl}??stl.Label.RefId:{rid}??:"));
                        }
                    } else if let Some(lbl) = direct_child(ch, "Token") {
                        let (_, bl) = bl_prefix(lbl, unknowns);
                        let dn = lbl.attribute("DispName").filter(|s| !s.is_empty());
                        if let Some(dn) = dn {
                            parts.push(format!("{bl}{dn}:"));
                        } else {
                            *unknowns += 1;
                            parts.push(format!("{bl}??stl.Label.Token:no_DispName??:"));
                        }
                    } else {
                        *unknowns += 1;
                        parts.push("??stl.Label:empty??".to_owned());
                    }
                }
                "Token" => {
                    let (nbl, bl) = bl_prefix(ch, unknowns);
                    let kw = ch.attribute("Kw");
                    if let Some(dn) = ch.attribute("DispName") {
                        let sep = if nbl == 0
                            && kw.is_none()
                            && parts.last().is_some_and(|p| !p.ends_with([' ', '[', '(']))
                        {
                            " ".to_owned()
                        } else {
                            bl
                        };
                        parts.push(format!("{sep}{dn}"));
                    } else if let Some(k @ ("," | "[" | "]" | ":")) = kw {
                        match k {
                            "[" => parts.push(format!("{bl}[ ")),
                            "," => parts.push(format!("{bl}, ")),
                            _ => parts.push(format!("{bl}{k}")),
                        }
                    } else {
                        *unknowns += 1;
                        parts.push(format!("{bl}??stl.Token:{}??", kw.unwrap_or("None")));
                    }
                }
                "UserToken" => {
                    let (_, bl) = bl_prefix(ch, unknowns);
                    if let Some(dn) = ch.attribute("DispName").filter(|s| !s.is_empty()) {
                        parts.push(format!("{bl}{}", decode_xml_name(dn)));
                    } else {
                        *unknowns += 1;
                        parts.push(format!("{bl}??stl.UserToken:no_DispName??"));
                    }
                }
                "OpdAccess" => {
                    let (nbl, bl) = bl_prefix(ch, unknowns);
                    let sep = if nbl == 0
                        && prev_tag == Some("Token")
                        && parts.last().is_some_and(|p| {
                            !p.trim_end().is_empty()
                                && !p.ends_with([' ', '[', '(', ','])
                                && !p.ends_with("P#")
                        }) {
                        " ".to_owned()
                    } else {
                        bl
                    };
                    let rid = ch.attribute("RefId").unwrap_or("");
                    if let Some(dn) = ch.attribute("DispName").filter(|s| !s.is_empty()) {
                        parts.push(format!("{sep}{}", decode_xml_name(dn)));
                    } else if let Some(ident) = ic_map.get(rid) {
                        parts.push(format!("{sep}{}", resolve_ident(*ident, unknowns)));
                    } else {
                        *unknowns += 1;
                        parts.push(format!("{sep}??stl.RefId:{rid}??"));
                    }
                }
                "CallInfo" => {
                    let rid = ch.attribute("RefId").unwrap_or("");
                    let mut param_defs: Vec<FormalParam<'_>> = Vec::new();
                    if let Some(ident) = ic_map.get(rid)
                        && ident.attribute("Scope") == Some("BlockInterfaceInfo")
                    {
                        param_defs = formal_params(*ident);
                    }
                    if let Some(dn) = ch.attribute("DispName").filter(|s| !s.is_empty()) {
                        if prev_tag != Some("OpdAccess") {
                            parts.push(decode_xml_name(dn));
                        }
                    } else if ic_map.get(rid).is_none() {
                        *unknowns += 1;
                        parts.push(format!("??stl.CallInfo.RefId:{rid}??"));
                    }
                    let pes = direct_children(ch, "ParaExpression");
                    if !pes.is_empty() {
                        let mut rendered_pes: Vec<(String, String)> = Vec::new();
                        let mut seen_fp = BTreeSet::new();
                        for pe in pes {
                            let fp_raw = pe.attribute("FPNum");
                            let fp_num = fp_raw.and_then(|s| s.parse::<usize>().ok()).unwrap_or(0);
                            let duplicate_fp = fp_num == 0 || !seen_fp.insert(fp_num);
                            let known = if duplicate_fp {
                                None
                            } else {
                                fp_num.checked_sub(1).and_then(|i| param_defs.get(i))
                            };
                            let mut val_parts = Vec::new();
                            let mut cmt_part = String::new();
                            let pdn = pe.attribute("DispName").filter(|s| !s.is_empty());
                            let has_opd_child = pe.children().any(|sub| {
                                sub.is_element() && sub.tag_name().name() == "OpdAccess"
                            });
                            // Without an operand the parameter is left unassigned and DispName
                            // repeats its own name: TIA's text leaves the line out.
                            let shown = pdn.filter(|_| has_opd_child).map(decode_xml_name);
                            let mut mismatch = None;
                            if duplicate_fp {
                                mismatch = Some(format!(
                                    "??stl.Parameter:FPNum:{:?}??",
                                    fp_raw.unwrap_or("")
                                ));
                            } else if let Some(param) = known {
                                if let Some(shown_name) = &shown {
                                    if let Some(param_name) = param.name {
                                        if param_name != shown_name {
                                            mismatch = Some(format!(
                                                "??stl.Parameter:{fp_num}:{param_name}!={shown_name}??"
                                            ));
                                        }
                                    } else {
                                        mismatch = Some(format!(
                                            "??stl.Parameter:{fp_num}:{}:no_Name({shown_name})??",
                                            param.section
                                        ));
                                    }
                                } else if param.name.is_none() && has_opd_child {
                                    mismatch = Some(format!(
                                        "??stl.Parameter:{fp_num}:{}:no_Name??",
                                        param.section
                                    ));
                                }
                            } else if let Some(shown_name) = &shown
                                && !param_defs.is_empty()
                            {
                                mismatch = Some(format!(
                                    "??stl.Parameter:{fp_num}:unknown_formal({shown_name})??"
                                ));
                            }
                            let pname = if let Some(marker) = mismatch {
                                *unknowns += 1;
                                Some(marker)
                            } else {
                                shown
                                    .or_else(|| {
                                        known.and_then(|param| param.name.map(ToOwned::to_owned))
                                    })
                                    .map(|name| quote_if_needed(&name))
                            };
                            for sub in pe.children().filter(|c| c.is_element()) {
                                match sub.tag_name().name() {
                                    "OpdAccess" => {
                                        let srid = sub.attribute("RefId").unwrap_or("");
                                        if let Some(sdn) =
                                            sub.attribute("DispName").filter(|s| !s.is_empty())
                                        {
                                            val_parts.push(decode_xml_name(sdn));
                                        } else if let Some(ident) = ic_map.get(srid) {
                                            val_parts.push(resolve_ident(*ident, unknowns));
                                        } else {
                                            *unknowns += 1;
                                            val_parts.push(format!("??stl.RefId:{srid}??"));
                                        }
                                    }
                                    "LC" => {
                                        cmt_part = format!(
                                            "//{}",
                                            sub.attribute("DispName").unwrap_or("")
                                        );
                                    }
                                    other => {
                                        *unknowns += 1;
                                        val_parts.push(format!("??stl.ParaExpression:{other}??"));
                                    }
                                }
                            }
                            let actual = val_parts.concat();
                            if !actual.is_empty() || !cmt_part.is_empty() {
                                let assign = if actual.is_empty() {
                                    String::new()
                                } else {
                                    let pname = pname.unwrap_or_else(|| {
                                        *unknowns += 1;
                                        format!("??stl.Parameter:{fp_num}??")
                                    });
                                    format!("{pname} := {actual}")
                                };
                                rendered_pes.push((assign, cmt_part));
                            }
                        }
                        if !rendered_pes.is_empty() {
                            lines.push(parts.concat());
                            let total = rendered_pes.len();
                            for (idx_p, (assign, cmt_p)) in rendered_pes.into_iter().enumerate() {
                                let sep = if idx_p + 1 < total { " ," } else { "" };
                                let lead = if idx_p == 0 { "( " } else { "  " };
                                if !assign.is_empty() && !cmt_p.is_empty() {
                                    lines.push(format!("{lead}{assign}{sep} {cmt_p}"));
                                } else if !assign.is_empty() {
                                    lines.push(format!("{lead}{assign}{sep}"));
                                } else {
                                    lines.push(format!("{lead}{cmt_p}"));
                                }
                            }
                            lines.push(");".to_owned());
                            parts.clear();
                        }
                    }
                }
                "LC" => {
                    let (_, bl) = bl_prefix(ch, unknowns);
                    let has_code = parts.iter().any(|p| !p.trim().is_empty());
                    let joined = parts.concat();
                    let prefix = if has_code && !joined.trim_end().ends_with(';') {
                        ";"
                    } else {
                        ""
                    };
                    parts.push(format!(
                        "{prefix}{bl}//{}",
                        ch.attribute("DispName").unwrap_or("")
                    ));
                }
                "TemplateParameter" => {
                    parts.push(format!("<{}>", ch.attribute("Value").unwrap_or("")));
                }
                other => {
                    *unknowns += 1;
                    parts.push(format!("??stl:{other}??"));
                }
            }
            prev_tag = Some(ct);
        }
        if !parts.is_empty() {
            let joined = parts.concat();
            let code = joined.split("//").next().unwrap_or(&joined).trim_end();
            if has_code && !code.is_empty() && !code.ends_with(';') && !code.ends_with(':') {
                lines.push(format!("{joined};"));
            } else {
                lines.push(joined);
            }
        }
    }
    lines.join("\n")
}

fn quote_segment(seg: &str) -> String {
    match seg.split_once('[') {
        Some((base, rest)) if !seg.starts_with('"') => format!("{}[{rest}", quote_if_needed(base)),
        _ => quote_if_needed(seg),
    }
}

/// Quotes every member of an operand path. A dot inside quotes or inside an
/// array subscript (`"A.B".C[#Idx.N]`) does not separate members; names
/// already quoted and subscripts stay as they are.
fn quote_dotted(name: &str) -> String {
    let (mut quoted, mut depth, mut start) = (false, 0usize, 0usize);
    let mut parts = Vec::new();
    for (at, ch) in name.char_indices() {
        match ch {
            '"' => quoted = !quoted,
            '[' if !quoted => depth += 1,
            ']' if !quoted => depth = depth.saturating_sub(1),
            '.' if !quoted && depth == 0 => {
                parts.push(quote_segment(&name[start..at]));
                start = at + 1;
            }
            _ => {}
        }
    }
    parts.push(quote_segment(&name[start..]));
    parts.join(".")
}

#[cfg(test)]
mod tests {
    use super::quote_dotted;

    #[test]
    fn members_are_quoted_one_by_one() {
        for (name, text) in [
            ("Plain.Speed", "Plain.Speed"),
            ("Axis.Fb.Done", "Axis.\"Fb\".Done"),
            ("\"My DB\".To._1", "\"My DB\".\"To\"._1"),
            ("\"A.B\".Fb1", "\"A.B\".\"Fb1\""),
            ("A.\"x y.z\".Fb", "A.\"x y.z\".\"Fb\""),
            ("Fb1[3].Ok", "\"Fb1\"[3].Ok"),
            ("A[#Idx.N].Fb", "A[#Idx.N].\"Fb\""),
            ("\"x y\"[1,2].Ok", "\"x y\"[1,2].Ok"),
        ] {
            assert_eq!(quote_dotted(name), text);
        }
    }
}
