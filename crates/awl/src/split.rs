use crate::{Attribute, Diagnostic, DiagnosticKind, DiagnosticUnit, Unit, UnitKind};
use sclbench_decl::find_code;
use sclbench_decl::{Comments, Kind, lexemes};
use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
/// Blocks, untouched gaps, and diagnostics from a source file.
pub struct SplitSource {
    pub units: Vec<Unit>,
    pub gaps: Vec<(usize, usize)>,
    pub diagnostics: Vec<Diagnostic>,
}

fn header(line: &[u8]) -> Option<(UnitKind, Vec<u8>)> {
    let line = line.trim_ascii();
    // FUNCTION_BLOCK before FUNCTION: the shorter keyword is a prefix of the longer.
    for kind in [
        UnitKind::OrganizationBlock,
        UnitKind::FunctionBlock,
        UnitKind::DataBlock,
        UnitKind::Function,
        UnitKind::Type,
    ] {
        let keyword = kind.as_str();

        if line.len() > keyword.len()
            && line[..keyword.len()].eq_ignore_ascii_case(keyword.as_bytes())
            && line[keyword.len()].is_ascii_whitespace()
        {
            let mut rest = line[keyword.len()..].trim_ascii_start();
            if let Some(comment) = find_code(rest, b"//") {
                rest = rest[..comment].trim_ascii_end();
            }
            let id = if rest.first() == Some(&b'"') {
                let end = rest[1..].iter().position(|b| *b == b'"')? + 2;
                rest[..end].to_vec()
            } else {
                let end = rest
                    .iter()
                    .position(|b| *b == b':' || *b == b';')
                    .unwrap_or(rest.len());
                rest[..end].trim_ascii_end().to_vec()
            };
            if !id.is_empty() {
                return Some((kind, id));
            }
        }
    }
    None
}

fn header_end(line: &[u8], kind: UnitKind) -> bool {
    let t = line.trim_ascii();
    let reference = t
        .strip_prefix(b"\"")
        .and_then(|value| value.strip_suffix(b"\""))
        .unwrap_or(t);
    [
        "VAR_INPUT",
        "VAR_OUTPUT",
        "VAR_IN_OUT",
        "VAR_TEMP",
        "VAR",
        "STRUCT",
        "BEGIN",
        "CONST",
        "LABEL",
    ]
    .iter()
    .any(|token| {
        t.len() >= token.len()
            && t[..token.len()].eq_ignore_ascii_case(token.as_bytes())
            && (t.len() == token.len()
                || t[token.len()].is_ascii_whitespace()
                || t[token.len()] == b';')
    }) || (kind == UnitKind::DataBlock
        && (reference.starts_with(b"UDT ") || reference.starts_with(b"FB ")))
}

fn push_attribute(attrs: &mut Vec<Attribute>, key: &[u8], value: &[u8]) {
    let key = key.trim_ascii();
    let value = value
        .trim_ascii()
        .strip_suffix(b";")
        .unwrap_or(value.trim_ascii())
        .trim_ascii();
    if !key.is_empty() {
        let value = match value.strip_prefix(b"'").and_then(|v| v.strip_suffix(b"'")) {
            // an SCL string: `$$` is a dollar and `$'` a quote; `AUTHOR : 'A$'B'` reads A'B
            Some(quoted) => unescape_scl(quoted),
            None => value
                .strip_prefix(b"\"")
                .and_then(|v| v.strip_suffix(b"\""))
                .unwrap_or(value)
                .to_vec(),
        };
        attrs.push(Attribute {
            key: key.to_vec(),
            value,
        });
    }
}

/// The bytes of an SCL string literal between its quotes: `$$` for `$` and `$'` for `'`.
fn unescape_scl(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len());
    let mut it = bytes.iter().copied();
    while let Some(b) = it.next() {
        match b {
            b'$' => match it.next() {
                Some(b'$') => out.push(b'$'),
                Some(b'\'') => out.push(b'\''),
                Some(other) => {
                    out.push(b'$');
                    out.push(other);
                }
                None => out.push(b'$'),
            },
            _ => out.push(b),
        }
    }
    out
}

/// A header line: `{ key := value; ... }`, or `KEY = text` / `KEY : text`
/// whose text after the first `=`, `:` or `:=` is free (a title holds colons
/// and braces).
fn parse_attributes(line: &[u8], attrs: &mut Vec<Attribute>) {
    let mut rest = line;
    if rest.trim_ascii_start().starts_with(b"{")
        && let Some(open) = rest.iter().position(|b| *b == b'{')
        && let Some(close) = rest[open + 1..].iter().position(|b| *b == b'}')
    {
        rest = &rest[open + 1..open + 1 + close];
        let mut start = 0;
        // the `;` outside the literals
        let ends = lexemes(rest, Comments::None)
            .filter(|l| l.kind == Kind::Punct && rest[l.start] == b';');
        for i in ends.map(|l| l.start) {
            if let Some(pos) = rest[start..i].windows(2).position(|w| w == b":=") {
                push_attribute(attrs, &rest[start..start + pos], &rest[start + pos + 2..i]);
            }
            start = i + 1;
        }
        if let Some(pos) = rest[start..].windows(2).position(|w| w == b":=") {
            push_attribute(attrs, &rest[start..start + pos], &rest[start + pos + 2..]);
        }
        return;
    }
    let t = line.trim_ascii();
    if let Some(pos) = t.iter().position(|b| matches!(b, b':' | b'=')) {
        let width = if t[pos..].starts_with(b":=") { 2 } else { 1 };
        push_attribute(attrs, &t[..pos], &t[pos + width..]);
    }
}

type Candidate = (usize, usize, usize, bool, Vec<u8>);

/// The lines of a source; one that starts inside a `(* *)` comment or a
/// pragma starts no block and ends none.
fn lex_candidates(data: &[u8]) -> Vec<Candidate> {
    let inside = lexemes(data, Comments::All)
        .filter(|l| matches!(l.kind, Kind::BlockComment | Kind::Pragma))
        .collect::<Vec<_>>();
    let mut inside = inside.iter().peekable();
    let mut line_start = 0;
    let mut candidates = Vec::new();
    for (index, line) in data.split_inclusive(|b| *b == b'\n').enumerate() {
        // the newline before this line, and whether a comment holds it
        let held = line_start > 0 && {
            let newline = line_start - 1;
            while inside.next_if(|l| l.end <= newline).is_some() {}
            inside.peek().is_some_and(|l| l.start <= newline)
        };
        let text = match line.strip_suffix(b"\n") {
            Some(text) => text.strip_suffix(b"\r").unwrap_or(text),
            None => line,
        };
        let end = line_start + line.len();
        candidates.push((line_start, end, index + 1, !held, text.to_vec()));
        line_start = end;
    }
    candidates
}

fn collect_units(data: &[u8], candidates: Vec<Candidate>) -> (Vec<Unit>, Vec<Diagnostic>) {
    let mut units = Vec::new();
    let mut diagnostics = Vec::new();
    let line_no = data.iter().filter(|byte| **byte == b'\n').count() + 1;
    let (mut current, mut attrs, mut in_header) = (None, Vec::<Attribute>::new(), false);
    for (start, end, n, can_start, line) in candidates {
        if !in_header && current.is_none() && can_start {
            if let Some((kind, id)) = header(&line) {
                current = Some((start, n, kind, id));
                attrs.clear();
                in_header = true;
            }
        } else if let Some((s, n0, k, id)) = current.as_ref() {
            if in_header && can_start && header_end(&line, *k) {
                in_header = false;
            } else if in_header && can_start {
                parse_attributes(&line, &mut attrs);
            }
            let endtoken = match k {
                UnitKind::Type => "END_TYPE",
                UnitKind::DataBlock => "END_DATA_BLOCK",
                UnitKind::FunctionBlock => "END_FUNCTION_BLOCK",
                UnitKind::Function => "END_FUNCTION",
                UnitKind::OrganizationBlock => "END_ORGANIZATION_BLOCK",
            };
            let t = line.trim_ascii();
            let matches = t.len() >= endtoken.len()
                && t[..endtoken.len()].eq_ignore_ascii_case(endtoken.as_bytes())
                && (t.len() == endtoken.len()
                    || t[endtoken.len()].is_ascii_whitespace()
                    || t[endtoken.len()] == b';'
                    || t[endtoken.len()..].starts_with(b"//")
                    || t[endtoken.len()..].starts_with(b"(*"));
            if can_start && matches {
                units.push(Unit {
                    kind: *k,
                    identifier: id.clone(),
                    attributes: attrs.clone(),
                    line_start: *n0,
                    line_end: n + usize::from(end == data.len() && data.last() != Some(&b'\n')),
                    byte_start: *s,
                    byte_end: end,
                    source: data[*s..end].to_vec(),
                });
                current = None;
                in_header = false;
            }
        }
    }
    if let Some((s, n, k, id)) = current {
        let unit = Unit {
            kind: k,
            identifier: id,
            attributes: attrs,
            line_start: n,
            line_end: line_no,
            byte_start: s,
            byte_end: data.len(),
            source: data[s..].to_vec(),
        };
        diagnostics.push(Diagnostic {
            kind: DiagnosticKind::TruncatedBlock,
            line: line_no,
            column: None,
            unit: Some(DiagnosticUnit::of(&unit)),
            message: "block has no matching END_ terminator".into(),
        });
        units.push(unit);
    }
    (units, diagnostics)
}

/// Split source bytes losslessly while retaining raw header attributes.
pub fn split_source(data: &[u8]) -> SplitSource {
    let candidates = lex_candidates(data);
    let (units, diagnostics) = collect_units(data, candidates);
    let gaps = collect_gaps(data.len(), &units);
    SplitSource {
        units,
        gaps,
        diagnostics,
    }
}

fn collect_gaps(data_len: usize, units: &[Unit]) -> Vec<(usize, usize)> {
    let mut gaps = Vec::new();
    let mut pos = 0;
    for unit in units {
        gaps.push((pos, unit.byte_start));
        pos = unit.byte_end;
    }
    gaps.push((pos, data_len));
    gaps
}

#[cfg(test)]
mod tests {
    use super::{UnitKind, split_source};

    #[test]
    fn split_cases_pin_block_shapes_and_line_endings() {
        let cases: &[(&[u8], usize, usize, Option<&str>)] = &[
            (b"FUNCTION FC 1\nBEGIN\nEND_FUNCTION\n", 1, 0, None),
            (
                b"FUNCTION_BLOCK FB 2\r\nBEGIN\r\nEND_FUNCTION_BLOCK\r\n",
                1,
                0,
                None,
            ),
            (
                b"ORGANIZATION_BLOCK OB 1\nBEGIN\nEND_ORGANIZATION_BLOCK\n",
                1,
                0,
                None,
            ),
            (b"DATA_BLOCK DB 3\nBEGIN\nEND_DATA_BLOCK\n", 1, 0, None),
            (b"TYPE UDT 4\nSTRUCT\nEND_STRUCT\nEND_TYPE\n", 1, 0, None),
            (
                b"FUNCTION FC 1\nBEGIN\nEND_FUNCTION\nFUNCTION FC 2\nBEGIN\nEND_FUNCTION\n",
                2,
                0,
                None,
            ),
            (b"FUNCTION FC 5\nBEGIN\n", 1, 1, Some("truncated_block")),
        ];
        for (input, units, diagnostics, kind) in cases {
            let actual = split_source(input);
            assert_eq!(actual.units.len(), *units, "{input:?}");
            assert_eq!(actual.diagnostics.len(), *diagnostics, "{input:?}");
            assert_eq!(actual.diagnostics.first().map(|d| d.kind.as_str()), *kind);
        }
    }

    #[test]
    fn a_dollar_escapes_the_quote_after_it_in_a_string() {
        // (the first block's statements, the lines each block spans)
        let cases = [
            ("s := 'it$'s'; // x", [(1, 4), (5, 7)]),
            // read as ending at `$'`, the brace opened a pragma that held the rest
            ("s := 'a$'{'; // x", [(1, 4), (5, 7)]),
            // and here the comment was inside a string, its END_ a real one
            ("s := 'it$'s'; (* x\nEND_FUNCTION\n*)", [(1, 6), (7, 9)]),
            ("s := '50$$'; (* x\nEND_FUNCTION\n*)", [(1, 6), (7, 9)]),
            // a string broken over lines, a quote in the comment of the break
            (
                "s := 'a$> // it's\n$<b'; (* x\nEND_FUNCTION\n*)",
                [(1, 7), (8, 10)],
            ),
        ];
        for (statements, spans) in cases {
            let source = format!(
                "FUNCTION FC 1 : VOID\nBEGIN\n{statements}\nEND_FUNCTION\n\
                 FUNCTION FC 2 : VOID\nBEGIN\nEND_FUNCTION\n"
            );
            let split = split_source(source.as_bytes());
            let got = split
                .units
                .iter()
                .map(|u| (u.line_start, u.line_end))
                .collect::<Vec<_>>();
            assert_eq!(got, spans, "{statements}");
            assert!(split.diagnostics.is_empty(), "{statements}");
        }
    }

    #[test]
    fn header_lines_and_braces_become_attributes() {
        let attrs = split_source(b"DATA_BLOCK DB 1\nTITLE = Demo\nVERSION : 1\nAUTHOR : Synthetic\n{ S7_m_c := 'true' }\nBEGIN\nEND_DATA_BLOCK\n");
        // a title is free text after its = (AWL writes it unquoted): a
        // colon, a := or braces in it are of the title
        let title = split_source(b"FUNCTION FC 1 : VOID\nTITLE =Valve: open {hand} a:=b\nNAME : x=y\nBEGIN\nEND_FUNCTION\n");
        assert_eq!(
            title.units[0]
                .attributes
                .iter()
                .map(|a| (a.key.as_slice(), a.value.as_slice()))
                .collect::<Vec<_>>(),
            [
                (b"TITLE".as_slice(), b"Valve: open {hand} a:=b".as_slice()),
                (b"NAME", b"x=y")
            ]
        );
        assert_eq!(
            attrs.units[0]
                .attributes
                .iter()
                .map(|a| (a.key.as_slice(), a.value.as_slice()))
                .collect::<Vec<_>>(),
            [
                (b"TITLE".as_slice(), b"Demo".as_slice()),
                (b"VERSION", b"1"),
                (b"AUTHOR", b"Synthetic"),
                (b"S7_m_c", b"true")
            ]
        );
    }

    /// A block without its END_ line: the diagnostic at the source's last
    /// line names the block and the line it starts on.
    #[test]
    fn a_truncated_block_names_itself() {
        let split = split_source(b"// options\nFUNCTION FC 5 : VOID\nBEGIN\n");
        let [d] = split.diagnostics.as_slice() else {
            panic!("{:?}", split.diagnostics);
        };
        assert_eq!((d.line, d.column, d.stage().as_str()), (4, None, "split"));
        let unit = d.unit.as_ref().expect("the block");
        assert_eq!(
            (unit.kind, unit.identifier.as_slice(), unit.line_start),
            (UnitKind::Function, b"FC 5".as_slice(), 2)
        );
    }
}
