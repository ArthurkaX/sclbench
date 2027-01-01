//! StructuredText networks inside a card block.

use super::LadXmlError;
use super::xml::{
    NodeOut, SW_NS, add, attr, check, child_elements, fail, fields, index, shape, text,
};
use roxmltree::Node;

const TOKENS: [(&str, &str); 17] = [
    ("OpAs", ":="),
    ("Dot", "."),
    ("FiSt", ";"),
    ("OpG", ">"),
    ("OpL", "<"),
    ("OpE", "="),
    ("BracO", "("),
    ("BracC", ")"),
    ("OpMi", "-"),
    ("OpDi", "/"),
    ("OpMu", "*"),
    ("KwTHEN", "THEN"),
    ("KwELSE", "ELSE"),
    ("KwENDIF", "END_IF"),
    ("OpNOT", "NOT"),
    ("OpAND", "AND"),
    ("OpOR", "OR"),
];

fn token_for(tag: &str) -> Option<&'static str> {
    TOKENS
        .iter()
        .find(|(name, _)| *name == tag)
        .map(|(_, text)| *text)
}

type SclPart = (String, Option<String>);

fn scl_symbol(parent: &mut NodeOut, path: &[String]) -> Result<(), LadXmlError> {
    let parts: Vec<SclPart> = path.iter().map(|name| (name.clone(), None)).collect();
    scl_symbol_parts(parent, &parts)
}

fn scl_symbol_parts(parent: &mut NodeOut, path: &[SclPart]) -> Result<(), LadXmlError> {
    let first = &path[0].0;
    let local = first.starts_with('#');
    check(
        local || first.starts_with('"'),
        format!("unsupported SCL root {first}"),
    )?;
    let scope = if local {
        "LocalVariable"
    } else {
        "GlobalVariable"
    };
    let symbol = add(add(parent, "Access", &[("Scope", scope)]), "Symbol", &[]);
    for (index, (item, array_index)) in path.iter().enumerate() {
        if index > 0 {
            add(symbol, "Token", &[("Text", ".")]);
        }
        let stripped = item.strip_prefix('#').unwrap_or(item);
        let name = stripped
            .strip_prefix('"')
            .and_then(|rest| rest.strip_suffix('"'))
            .unwrap_or(stripped);
        check(
            !name.is_empty() && !name.contains('"'),
            "unsupported quoted name",
        )?;
        if let Some(value) = array_index {
            // V18 refuses `AccessModifier` in StructuredText: there the brackets
            // are tokens inside the component, unlike in FlgNet.
            let component = add(symbol, "Component", &[("Name", name)]);
            add(component, "Token", &[("Text", "[")]);
            let nested = add(component, "Access", &[("Scope", "LiteralConstant")]);
            text(add(nested, "Constant", &[]), "ConstantValue", value, &[]);
            add(component, "Token", &[("Text", "]")]);
        } else {
            let component = add(symbol, "Component", &[("Name", name)]);
            if index == 0 && !local {
                text(
                    component,
                    "BooleanAttribute",
                    "true",
                    &[("Name", "HasQuotes")],
                );
            }
        }
    }
    Ok(())
}

fn scl_path(node: Node<'_, '_>) -> Result<Vec<SclPart>, LadXmlError> {
    let kind = node.attribute("SI");
    let (mut result, sym) = if kind == Some("ExprPrimD") {
        shape(node, &["SymVa"])?;
        (Vec::new(), child_elements(node).next().expect("SymVa"))
    } else if kind == Some("ExprInd") {
        shape(node, &["Expression", "BoxO", "Expression", "BoxC", "SymVa"])?;
        let mut children = child_elements(node);
        let left = children.next().expect("Expression");
        let open = children.next().expect("BoxO");
        let index = children.next().expect("Expression");
        let close = children.next().expect("BoxC");
        let elem = children.next().expect("SymVa");
        shape(open, &[])?;
        shape(close, &[])?;
        let mut path = scl_path(left)?;
        check(
            index.attribute("SI") == Some("ExprPrimC"),
            "unsupported array index",
        )?;
        shape(index, &["Const"])?;
        let constant = child_elements(index).next().expect("Const");
        shape(constant, &[])?;
        let ckind = constant.attribute("SI");
        check(
            matches!(ckind, Some("ConstDInt" | "ConstLInt"))
                && constant.attribute("TE") == constant.attribute("ODN"),
            "unsupported array index",
        )?;
        let value = attr(constant, "TE")?.to_owned();
        let last = path
            .last_mut()
            .ok_or_else(|| LadXmlError::block("missing array path"))?;
        check(last.1.is_none(), "unsupported SCL symbol")?;
        last.1 = Some(value);
        check(
            elem.attribute("SI") == Some("VarElem") && elem.attribute("ODN") == Some(""),
            "unsupported SCL symbol",
        )?;
        check(
            child_elements(elem).next().is_none(),
            "unsupported SCL symbol",
        )?;
        return Ok(path);
    } else {
        check(kind == Some("ExprDot"), "unsupported SCL path")?;
        shape(node, &["Expression", "Dot", "SymVa"])?;
        let mut children = child_elements(node);
        let first = children.next().expect("Expression");
        let dot = children.next().expect("Dot");
        let sym = children.next().expect("SymVa");
        shape(dot, &[])?;
        (scl_path(first)?, sym)
    };
    shape(sym, &[])?;
    check(
        matches!(
            sym.attribute("SI"),
            Some("Var" | "VarDB" | "VarStruct" | "VarArray")
        ),
        "unsupported SCL symbol",
    )?;
    result.push((attr(sym, "ODN")?.to_owned(), None));
    Ok(result)
}

fn emit(parent: &mut NodeOut, node: Node<'_, '_>) -> Result<(), LadXmlError> {
    let tag = node.tag_name().name();
    let kind = node.attribute("SI");
    if let Some(token) = token_for(tag) {
        shape(node, &[])?;
        add(parent, "Token", &[("Text", token)]);
    } else if matches!(tag, "NL" | "BL") {
        shape(node, &[])?;
        let key = if tag == "NL" { "NewLine" } else { "Blank" };
        let count = node.attribute("NumBLs").unwrap_or("1");
        let num: u64 = count
            .parse()
            .map_err(|_| LadXmlError::block(format!("unsupported blank count {count}")))?;
        parent.merge_count(key, num)?;
    } else if tag == "LC" {
        shape(node, &[])?;
        let te = attr(node, "TE")?;
        let line = add(
            parent,
            "LineComment",
            &[("Inserted", "false"), ("NoClosingBracket", "false")],
        );
        text(line, "Text", te, &[]);
    } else if tag == "Const" {
        shape(node, &[])?;
        check(
            matches!(
                kind,
                Some(
                    "ConstInt"
                        | "ConstDInt"
                        | "ConstWord"
                        | "ConstLReal"
                        | "ConstLInt"
                        | "ConstBool"
                )
            ) && node.attribute("TE") == node.attribute("ODN"),
            format!("unsupported constant {}", kind.unwrap_or("")),
        )?;
        let value = attr(node, "TE")?;
        text(
            add(
                add(parent, "Access", &[("Scope", "LiteralConstant")]),
                "Constant",
                &[],
            ),
            "ConstantValue",
            value,
            &[],
        );
    } else if tag == "Expression" && matches!(kind, Some("ExprDot" | "ExprInd")) {
        scl_symbol_parts(parent, &scl_path(node)?)?;
    } else if matches!(tag, "InstCa" | "FctCa") {
        let sub = child_elements(node).next();
        check(
            sub.is_some_and(|n| n.tag_name().name() == "Sub"),
            "missing subroutine",
        )?;
        let sub = sub.expect("Sub");
        shape(sub, &[])?;
        let name = attr(sub, "ODN")?;
        let mut call_name = None;
        if tag == "InstCa" {
            check(
                name.starts_with('#') && sub.attribute("SI") == Some("FB"),
                "nonlocal FB",
            )?;
            scl_symbol(parent, &[name.to_owned()])?;
        } else {
            check(
                matches!(
                    name,
                    "DINT_TO_LREAL" | "DWORD_TO_DINT" | "ABS" | "WORD_TO_INT"
                ) && sub.attribute("SI") == Some("Instruction"),
                format!("unknown function {name}"),
            )?;
            call_name = Some(name);
        }
        let instruction = match call_name {
            Some(name) => add(
                add(parent, "Access", &[("Scope", "Call")]),
                "Instruction",
                &[("Name", name)],
            ),
            None => add(
                add(parent, "Access", &[("Scope", "Call")]),
                "Instruction",
                &[],
            ),
        };
        for child in child_elements(node).skip(1) {
            emit(instruction, child)?;
        }
    } else if tag == "Param" {
        let first = child_elements(node).next();
        check(
            kind == Some("ParaIn") && first.is_some_and(|n| n.tag_name().name() == "SymPa"),
            "unknown parameter",
        )?;
        let param_node = first.expect("SymPa");
        shape(param_node, &[])?;
        let name = attr(param_node, "ODN")?;
        check(name.is_empty() || name == "CLK", "unsupported parameter")?;
        let param = if name.is_empty() {
            add(parent, "NamelessParameter", &[])
        } else {
            add(parent, "Parameter", &[("Name", name)])
        };
        for child in child_elements(node).skip(1) {
            emit(param, child)?;
        }
    } else {
        if tag == "Statement" {
            check(
                matches!(kind, Some("STAss" | "STSub" | "IF" | "IFE")),
                format!("unknown statement {}", kind.unwrap_or("")),
            )?;
            if matches!(kind, Some("IF" | "IFE")) {
                add(parent, "Token", &[("Text", "IF")]);
            }
        } else if tag == "Expression" {
            check(
                matches!(
                    kind,
                    Some(
                        "ExprPrimD"
                            | "ExprPrimC"
                            | "ExprPrimE"
                            | "ExprAnd"
                            | "ExprSub"
                            | "ExprTermM"
                            | "ExprTermD"
                            | "ExprEquG"
                            | "ExprEquL"
                            | "ExprCompE"
                            | "ExprUnaryN"
                            | "ExprOr"
                            | "ExprInd"
                    )
                ),
                format!("unknown expression {}", kind.unwrap_or("")),
            )?;
        } else {
            check(
                matches!(tag, "RootStatements" | "Statements" | "Fold"),
                format!("unknown SCL node {tag}"),
            )?;
        }
        for child in child_elements(node) {
            emit(parent, child)?;
        }
    }
    Ok(())
}

/// One `SCL` network: `Network` has one `SCLSource` child. Only the symbols,
/// nodes, attributes, tokens and instructions the card prototype proved are
/// written; anything else refuses the block.
pub(super) fn structured(source: &mut NodeOut, net: Node<'_, '_>) -> Result<(), LadXmlError> {
    shape(net, &["SCLSource"])?;
    let scl = child_elements(net).next().expect("SCLSource");
    shape(scl, &["Symbols", "RootStatements"])?;
    fields(scl, "Version")?;
    let symbols_node = child_elements(scl).next().expect("Symbols");
    let root = child_elements(scl).nth(1).expect("RootStatements");
    fields(symbols_node, "")?;
    check(
        scl.attribute("Version") == Some("3.0.0.1") && root.attribute("Version") == Some("3.0.0.1"),
        "unknown SCL version",
    )?;
    let symbols = index(child_elements(symbols_node), "SymID")?;
    for symbol in symbols.values() {
        shape(*symbol, &[])?;
        let tag = symbol.tag_name().name();
        if tag == "Instruction" {
            let allowed = match symbol.attribute("Name") {
                Some("CONVERT" | "ABS" | "R_TRIG") => true,
                Some("PID_Compact") => {
                    symbol.attribute("VGuid") == Some("43a8157a-8505-49e8-9cf2-087a8ffc030d")
                }
                _ => false,
            };
            check(allowed, "unsupported SCL instruction")?;
        }
        check(
            matches!(
                tag,
                "GlobalStructuredTag"
                    | "Instruction"
                    | "DBBlock"
                    | "GlobalUDTTag"
                    | "LibraryParameter"
                    | "LiteralConst"
                    | "Instance"
                    | "LocalStructuredTag"
            ),
            format!("unknown SCL symbol {tag}"),
        )?;
    }
    for node in root.descendants().filter(|n| n.is_element()) {
        let tag = node.tag_name().name();
        let allowed: &[&str] = match tag {
            "RootStatements" => &["Version"],
            "Statement" => &["SI", "UId", "TE"],
            "Expression" => &["Result", "SI", "UId"],
            "Param" => &["SI", "UId"],
            "BL" => &["NumBLs"],
            "LC" => &["TE"],
            "Statements" => &[],
            "SymVa" | "Sub" => &["UId", "SI", "SyId", "ODN", "Deco"],
            "SymPa" => &["UId", "V", "SyId", "ODN", "Deco", "FormalName"],
            "Const" => &["TE", "UId", "SI", "SyId", "ODN"],
            _ => &["UId"],
        };
        for attribute in node.attributes() {
            check(
                allowed.contains(&attribute.name()),
                format!("unknown SCL attributes on {tag}"),
            )?;
        }
        if let Some(syid) = node.attribute("SyId") {
            check(symbols.contains_key(syid), "missing SCL symbol")?;
        }
    }
    for node in root.descendants() {
        if node.is_text() && node.text().is_some_and(|t| !t.trim().is_empty()) {
            return fail("unparsed SCL text");
        }
    }
    let mut sibling = root.next_sibling();
    while let Some(node) = sibling {
        if node.is_text() && node.text().is_some_and(|t| !t.trim().is_empty()) {
            return fail("unparsed SCL text");
        }
        sibling = node.next_sibling();
    }
    let out = add(
        source,
        "StructuredText",
        &[("xmlns", &format!("{SW_NS}NetworkSource/StructuredText/v3"))],
    );
    emit(out, root)?;
    out.assign_uids(21);
    Ok(())
}
