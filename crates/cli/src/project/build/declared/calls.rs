//! Call parameters of the sources a build writes against the formals of the
//! blocks it compiles: an edited source names a parameter the called block,
//! as this build compiles it (`--stl-sources` or not), does not have.

use super::super::{Built, Given};
use crate::project::view::ProgramView;
use sclbench_awl::{Kind, UnitKind, lexemes, parse_declarations, split_source};
use std::collections::BTreeMap;

/// A source naming a parameter the called block does not have.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::project::build) struct CallRefusal {
    pub block: String,
    pub why: String,
}

/// The edited sources of the build against the formals of their callees:
/// a copied block's names are those of its record at this build's names
/// (`prepare_for_build`), an STL source's those its AWL declares with
/// `--stl-sources`, a lifted source's those its text declares.
pub(in crate::project::build) fn validate_edited(given: &Given<'_>, built: &mut Built) {
    let blocks: Vec<String> = (given.edits.values())
        .map(|edit| edit.block.clone())
        .filter(|block| built.source_of(block).is_some())
        .collect();
    if blocks.is_empty() {
        return;
    }
    let mut cache: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for block in blocks {
        let Some((_, text)) = built.source_of(&block) else {
            continue;
        };
        let refused = {
            let mut resolve =
                |raw: &str| resolve_callee(raw, given.program, given.symbols, built, &mut cache);
            scan_source(&text, &block, &mut resolve)
        };
        if let Some(why) = refused {
            built.add_call_refusal(block, why);
        }
    }
}

/// The block a call names and its formal parameters, in declaration order;
/// `None` when it is no FC or FB the build knows (a system block, a call
/// the name layer does not resolve).
fn resolve_callee(
    raw: &str,
    program: &ProgramView,
    symbols: &BTreeMap<String, String>,
    built: &Built,
    cache: &mut BTreeMap<String, Vec<String>>,
) -> Option<(String, Vec<String>)> {
    let key = raw.to_ascii_uppercase();
    let block = symbols
        .get(&key)
        .cloned()
        .or_else(|| is_block_name(&key).then_some(key.clone()))?;
    let block = match block.strip_prefix("DB").and_then(|n| n.parse::<u16>().ok()) {
        Some(db) => format!("FB{}", program.instance_fb(db)?),
        None => block,
    };
    if !block.starts_with("FC") && !block.starts_with("FB") {
        return None;
    }
    if !cache.contains_key(&block) {
        let names = match built.source_of(&block) {
            Some((_, text)) => formals_of_text(&text)
                .or_else(|| program.variables(&block).map(|v| formal_names(&v)))?,
            None => program.variables(&block).map(|v| formal_names(&v))?,
        };
        cache.insert(block.clone(), names);
    }
    Some((block.clone(), cache.get(&block)?.clone()))
}

fn is_block_name(key: &str) -> bool {
    ["FC", "FB", "DB"].iter().any(|kind| {
        key.strip_prefix(kind)
            .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
    })
}

/// The top-level formals of variables the project lists (`VAR_INPUT`,
/// `VAR_OUTPUT`, `VAR_IN_OUT`), as the name layer shows them.
fn formal_names(variables: &[crate::project::variables::Variable]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for v in variables {
        if !matches!(v.section, "VAR_INPUT" | "VAR_OUTPUT" | "VAR_IN_OUT") {
            continue;
        }
        if v.var.contains('.') || out.iter().any(|n| n.eq_ignore_ascii_case(&v.name)) {
            continue;
        }
        out.push(v.name.clone());
    }
    out
}

/// The formals an SCL or STL source declares, in order.
pub(super) fn formals_of_text(text: &str) -> Option<Vec<String>> {
    let split = split_source(text.as_bytes());
    let unit = split.units.first()?;
    if !matches!(unit.kind, UnitKind::Function | UnitKind::FunctionBlock) {
        return None;
    }
    let parsed = parse_declarations(unit, &[]);
    let mut out: Vec<String> = Vec::new();
    for section in &parsed.tree.sections {
        let name = String::from_utf8_lossy(&section.name).to_ascii_uppercase();
        if !matches!(name.trim(), "VAR_INPUT" | "VAR_OUTPUT" | "VAR_IN_OUT") {
            continue;
        }
        for decl in &section.declarations {
            let name = String::from_utf8_lossy(&decl.name);
            let name = name.trim().trim_matches('"');
            if name.is_empty() || out.iter().any(|n| n.eq_ignore_ascii_case(name)) {
                continue;
            }
            out.push(name.to_owned());
        }
    }
    Some(out)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tk {
    Word,
    Symbol,
    Punct,
    Other,
}

struct Tok<'a> {
    kind: Tk,
    text: &'a str,
    line: usize,
}

/// Scan an SCL source's calls: each named actual (`param :=`) of a call
/// whose callee `resolve` knows must be a formal of that callee. Positional
/// actuals name no parameter; `resolve` returns the callee's block and
/// formals, or `None` for a callee to leave alone.
pub(super) fn scan_source(
    text: &str,
    caller: &str,
    resolve: &mut impl FnMut(&str) -> Option<(String, Vec<String>)>,
) -> Option<String> {
    let tokens = tokens(text);
    let mut i = 0;
    while i < tokens.len() {
        let tok = &tokens[i];
        if !matches!(tok.kind, Tk::Word | Tk::Symbol) {
            i += 1;
            continue;
        }
        if tokens
            .get(i + 1)
            .is_none_or(|t| !(t.kind == Tk::Punct && t.text == "("))
        {
            i += 1;
            continue;
        }
        let raw = match tok.kind {
            Tk::Symbol => tok.text.trim_matches('"'),
            _ => tok.text,
        };
        let Some((target, formals)) = resolve(raw) else {
            i += 1;
            continue;
        };
        // The actual list, with nested parentheses balanced: only the
        // named actuals at its top level name a formal.
        let mut depth = 1usize;
        let mut j = i + 2;
        while j < tokens.len() && depth > 0 {
            let here = &tokens[j];
            if here.kind == Tk::Punct {
                match here.text {
                    "(" => depth += 1,
                    ")" => {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    }
                    _ => {}
                }
            }
            if depth == 1
                && here.kind == Tk::Word
                && tokens
                    .get(j + 1)
                    .is_some_and(|t| t.kind == Tk::Punct && t.text == ":")
                && tokens
                    .get(j + 2)
                    .is_some_and(|t| t.kind == Tk::Punct && t.text == "=")
            {
                let param = here.text;
                // SCL gives every FC and FB call an implicit `EN` and `ENO`
                // actual; they are never declared in its interface.
                if !is_implicit(param) && !formals.iter().any(|f| f.eq_ignore_ascii_case(param)) {
                    let label = match raw.eq_ignore_ascii_case(&target) {
                        true => String::new(),
                        false => format!(" (\"{raw}\")"),
                    };
                    let has = match formals.is_empty() {
                        true => "has no parameters".to_owned(),
                        false => format!("has: {}", formals.join(", ")),
                    };
                    return Some(format!(
                        "line {}: {caller} calls {target}{label} with parameter {param}, which \
                     {target} does not have; {target} {has}",
                        here.line
                    ));
                }
            }
            j += 1;
        }
        i += 1;
    }
    None
}

/// Names every call accepts without the callee declaring them.
fn is_implicit(name: &str) -> bool {
    name.eq_ignore_ascii_case("EN") || name.eq_ignore_ascii_case("ENO")
}

/// The words, symbols and punctuation of `text` outside comments, pragmas
/// and strings, with their lines (`"..."` kept as one symbol token).
fn tokens(text: &str) -> Vec<Tok<'_>> {
    let mut out = Vec::new();
    let mut line = 1usize;
    let bytes = text.as_bytes();
    for lexeme in lexemes(bytes, sclbench_awl::Comments::All) {
        let slice = &text[lexeme.start..lexeme.end];
        let at_line = line;
        line += slice.matches('\n').count();
        let kind = match lexeme.kind {
            Kind::Word => Tk::Word,
            Kind::Symbol => Tk::Symbol,
            Kind::Punct => Tk::Punct,
            Kind::String | Kind::Number => Tk::Other,
            Kind::Space | Kind::LineComment | Kind::BlockComment | Kind::Pragma => continue,
        };
        out.push(Tok {
            kind,
            text: slice,
            line: at_line,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn named_actuals_are_checked_against_the_callees_formals() {
        let symbols = BTreeMap::from([
            ("TO_PACKED".to_owned(), "FC20".to_owned()),
            ("FC10".to_owned(), "FC10".to_owned()),
        ]);
        let formals = BTreeMap::from([
            ("FC20".to_owned(), vec!["in".to_owned()]),
            (
                "FC10".to_owned(),
                vec!["Start".to_owned(), "Done".to_owned()],
            ),
        ]);
        let resolve = |raw: &str| {
            let block = symbols.get(&raw.to_ascii_uppercase())?.clone();
            Some((block.clone(), formals.get(&block)?.clone()))
        };
        let source = |call: &str| {
            format!(
                "FUNCTION_BLOCK FB1\nVAR_INPUT\n  x : DINT;\nEND_VAR\nBEGIN\n  y := {call};\nEND_FUNCTION_BLOCK\n"
            )
        };
        for good in [
            "\"TO_PACKED\"(in := x)",
            "\"TO_PACKED\"(EN := TRUE, in := x, ENO := y)",
            "FC10(Start := x, Done := y)",
            "FC10(en := TRUE, Start := x, eno := y)",
            "FC10(Start := FC10(Done := x))",
        ] {
            let text = source(good);
            let why = scan_source(&text, "FB1", &mut |raw| resolve(raw));
            assert_eq!(why, None, "{good}: {why:?}");
        }
        let bad = source("\"TO_PACKED\"(IN0 := x)");
        let why = scan_source(&bad, "FB1", &mut |raw| resolve(raw)).expect("refused");
        assert_eq!(
            why,
            "line 6: FB1 calls FC20 (\"TO_PACKED\") with parameter IN0, which FC20 does \
         not have; FC20 has: in"
        );
        let nested = source("FC10(Start := x, Done := FC10(IN9 := x))");
        let why = scan_source(&nested, "FB1", &mut |raw| resolve(raw)).expect("nested");
        assert!(
            why.contains("line 6: FB1 calls FC10 with parameter IN9"),
            "{why}"
        );
        let none = source("FC10(Start := x, Out := y)");
        let why = scan_source(&none, "FB1", &mut |raw| resolve(raw)).expect("unknown name");
        assert!(
            why.contains("parameter Out, which FC10 does not have; FC10 has: Start, Done"),
            "{why}"
        );
    }

    #[test]
    fn non_ascii_text_slices_cleanly_and_keeps_line_numbers() {
        let symbols = BTreeMap::from([("P\u{b0}MP".to_owned(), "FC20".to_owned())]);
        let formals = BTreeMap::from([("FC20".to_owned(), vec!["in".to_owned()])]);
        let resolve = |raw: &str| {
            let block = symbols.get(raw)?.clone();
            Some((block.clone(), formals.get(&block)?.clone()))
        };
        let text = "// caf\u{e9}\nFUNCTION_BLOCK FB1\n(* \u{e9}\n\u{b0} *)\nBEGIN\n  s := '\u{b0}'\n  ; (\u{e9})\n  ; \"P\u{b0}MP\"(IN0 := 1);\nEND_FUNCTION_BLOCK\n";
        let why = scan_source(text, "FB1", &mut |raw| resolve(raw)).expect("refused");
        assert_eq!(
            why,
            "line 8: FB1 calls FC20 (\"P\u{b0}MP\") with parameter IN0, which FC20 does \
         not have; FC20 has: in"
        );
    }

    #[test]
    fn formals_are_read_from_scl_and_stl_declarations() {
        let scl = "FUNCTION_BLOCK \"Pump\"\nVAR_INPUT\n  Req : BOOL;\n  Limit : INT;\nEND_VAR\nVAR_OUTPUT\n  Done : BOOL;\nEND_VAR\nVAR_TEMP\n  t : INT;\nEND_VAR\nBEGIN\nEND_FUNCTION_BLOCK\n";
        assert_eq!(
            formals_of_text(scl),
            Some(vec!["Req".into(), "Limit".into(), "Done".into()])
        );
        let stl = "FUNCTION FC 20 : DWORD\nVAR_INPUT\n   in : DINT;\nEND_VAR\nBEGIN\n      BE;\nEND_FUNCTION\n";
        assert_eq!(formals_of_text(stl), Some(vec!["in".into()]));
    }
}
