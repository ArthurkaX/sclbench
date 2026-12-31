//! Render SCL network XML (`<SCLSource><RootStatements>`) to source text.

use super::{MAX_NUM_BLS, direct_child};
use roxmltree::Node;

fn scl_fixed_token(tag: &str) -> Option<&'static str> {
    match tag {
        "KwTHEN" => Some("THEN"),
        "KwELSE" => Some("ELSE"),
        "KwELSIF" => Some("ELSIF"),
        "KwENDIF" => Some("END_IF"),
        "KwOF" => Some("OF"),
        "KwENDC" => Some("END_CASE"),
        "KwDO" => Some("DO"),
        "KwENDW" => Some("END_WHILE"),
        "KwTO" => Some("TO"),
        "KwBY" => Some("BY"),
        "KwENDFOR" => Some("END_FOR"),
        "KwEndRegion" => Some("END_REGION"),
        "OpAs" => Some(":="),
        "OpPl" => Some("+"),
        "OpMi" => Some("-"),
        "OpMu" => Some("*"),
        "OpDi" => Some("/"),
        "OpE" => Some("="),
        "OpU" => Some("<>"),
        "OpL" => Some("<"),
        "OpLE" => Some("<="),
        "OpG" => Some(">"),
        "OpGE" => Some(">="),
        "OpAND" => Some("AND"),
        "OpOR" => Some("OR"),
        "OpXOR" => Some("XOR"),
        "OpNOT" => Some("NOT"),
        "OpMOD" => Some("MOD"),
        "OpPa" => Some("=>"),
        "BracO" => Some("("),
        "BracC" => Some(")"),
        "BoxO" => Some("["),
        "BoxC" => Some("]"),
        "Dot" => Some("."),
        "Comma" => Some(","),
        "Colon" => Some(":"),
        "LDots" => Some(".."),
        "FiSt" => Some(";"),
        _ => None,
    }
}

fn is_container_tag(tag: &str) -> bool {
    matches!(
        tag,
        "RootStatements"
            | "Statements"
            | "Fold"
            | "Expression"
            | "Param"
            | "CaseRange"
            | "CaseElem"
            | "CaseSRange"
            | "FctCa"
            | "InstCa"
    )
}

const MAX_SCL_DEPTH: usize = 128;

fn render_scl_node(node: Node<'_, '_>, out: &mut String, unknowns: &mut usize, depth: usize) {
    if depth > MAX_SCL_DEPTH {
        *unknowns += 1;
        out.push_str("??scl:depth_limit??");
        return;
    }
    let tag = node.tag_name().name();
    match tag {
        "BL" => {
            let Some(raw) = node.attribute("NumBLs") else {
                out.push(' ');
                return;
            };
            match raw.parse::<usize>() {
                Ok(n) if n <= MAX_NUM_BLS => {
                    for _ in 0..n {
                        out.push(' ');
                    }
                }
                _ => {
                    *unknowns += 1;
                    out.push_str(&format!("??BL:{raw}??"));
                }
            }
        }
        "NL" => out.push('\n'),
        "LC" => {
            out.push_str("//");
            out.push_str(node.attribute("TE").unwrap_or(""));
        }
        "Statement" => {
            if let Some(te) = node.attribute("TE").filter(|s| !s.is_empty()) {
                out.push_str(te);
            }
            for child in node.children().filter(|c| c.is_element()) {
                render_scl_node(child, out, unknowns, depth + 1);
            }
        }
        "SymVa" | "SymDB" | "Sub" => {
            if let Some(odn) = node.attribute("ODN") {
                out.push_str(odn);
            } else {
                *unknowns += 1;
                let si = node.attribute("SI").unwrap_or("");
                out.push_str(&format!("??{tag}:{si}??"));
            }
        }
        "Const" => {
            if let Some(te) = node.attribute("TE") {
                out.push_str(te);
            } else {
                *unknowns += 1;
                let si = node.attribute("SI").unwrap_or("");
                out.push_str(&format!("??Const:{si}??"));
            }
        }
        "SymPa" => {
            if node.attribute("V") == Some("0") {
                return;
            }
            if let Some(formal) = node.attribute("FormalName") {
                out.push_str(formal);
            } else {
                *unknowns += 1;
                out.push_str("??SymPa:no_FormalName??");
            }
        }
        "BC" => {
            out.push_str("(*");
            for child in node.children().filter(|c| c.is_element()) {
                render_scl_node(child, out, unknowns, depth + 1);
            }
        }
        "BCL" => {
            if let Some(te) = node.attribute("TE") {
                out.push_str(te);
            } else {
                *unknowns += 1;
                out.push_str("??BCL:no_TE??");
            }
        }
        "BCE" => out.push_str("*)"),
        _ if scl_fixed_token(tag).is_some() => {
            if let Some(tok) = scl_fixed_token(tag) {
                out.push_str(tok);
            }
        }
        _ if is_container_tag(tag) => {
            for child in node.children().filter(|c| c.is_element()) {
                render_scl_node(child, out, unknowns, depth + 1);
            }
        }
        _ => {
            *unknowns += 1;
            out.push_str(&format!("??scl:{tag}??"));
            for child in node.children().filter(|c| c.is_element()) {
                render_scl_node(child, out, unknowns, depth + 1);
            }
        }
    }
}

pub(crate) fn render_scl_network(root: Node<'_, '_>, unknowns: &mut usize) -> String {
    let Some(scl) = direct_child(root, "SCLSource") else {
        *unknowns += 1;
        return "??Network:no_SCLSource??".to_owned();
    };
    let Some(rs) = direct_child(scl, "RootStatements") else {
        *unknowns += 1;
        return "??SCLSource:no_RootStatements??".to_owned();
    };
    let mut out = String::new();
    render_scl_node(rs, &mut out, unknowns, 0);
    out
}
