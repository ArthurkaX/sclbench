use crate::{Diagnostic, DiagnosticKind, DiagnosticUnit, Unit, UnitKind};
use sclbench_decl::{BlockComments, Declarations, Line, ProblemKind, code, find_code};
pub use sclbench_decl::{Decl, DeclSection, is_end_keyword};
use std::{collections::HashMap, fmt};

/// A unit's declarations and what surrounds them: a FUNCTION's return type,
/// the UDT or FB a DB is of (`reference`), a DB's values after `BEGIN`
/// (`actuals`) and where the body starts.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct DeclarationTree {
    pub sections: Vec<DeclSection>,
    pub reference: Option<Vec<u8>>,
    pub return_type: Option<Vec<u8>>,
    pub actuals: Vec<(Vec<u8>, Vec<u8>)>,
    pub body: Option<(usize, usize)>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeclParse {
    pub tree: DeclarationTree,
    pub diagnostics: Vec<Diagnostic>,
}

/// Parse block declarations, preserving raw fields and reporting malformed
/// declaration rows. The sections are `sclbench_decl`'s reading; the header,
/// the reference and what follows `BEGIN` are read here.
pub fn parse_declarations(unit: &Unit, source: &[u8]) -> DeclParse {
    let (start, end, bytes) = if source.is_empty() {
        (unit.byte_start, unit.byte_end, unit.source.as_slice())
    } else {
        let start = unit.byte_start.min(source.len());
        let end = unit.byte_end.min(source.len());
        (start, end, &source[start..end])
    };
    let mut tree = DeclarationTree {
        sections: Vec::new(),
        reference: None,
        return_type: None,
        actuals: Vec::new(),
        body: None,
    };
    let mut lines = Declarations::new();
    let mut comments = BlockComments::default();
    let mut actuals = Vec::new();
    let mut in_actual = false;
    let mut offset = 0usize;
    for (index, raw) in bytes.split_inclusive(|b| *b == b'\n').enumerate() {
        // the blanks keep the line's length, and so the body's offset
        let raw = &comments.blank(raw);
        let line = code(raw);
        let line_no = unit.line_start + index;
        offset += raw.len();
        let upper = String::from_utf8_lossy(line).to_ascii_uppercase();
        if unit.kind == UnitKind::Function
            && index == 0
            && let Some(pos) = find_code(line, b":")
        {
            tree.return_type = Some(line[pos + 1..].trim_ascii().to_vec());
        }
        match upper.as_str() {
            "BEGIN" => {
                in_actual = unit.kind == UnitKind::DataBlock;
                tree.body = Some((start + offset, end));
                lines.end();
            }
            _ if upper.starts_with("END_DATA_BLOCK") => in_actual = false,
            _ if in_actual => actual(line, line_no, unit, &mut tree.actuals, &mut actuals),
            _ => {
                if lines.line(line_no, raw) == Line::Outside && is_reference(&upper, line) {
                    tree.reference = Some(line.to_vec());
                }
            }
        }
    }
    let (sections, problems) = lines.finish();
    tree.sections = sections;
    let diagnostics = (problems.into_iter())
        .map(|problem| Diagnostic {
            kind: match problem.kind {
                ProblemKind::Unrecognized => DiagnosticKind::UnsupportedDeclaration,
                ProblemKind::Malformed => DiagnosticKind::MalformedDeclaration,
            },
            line: problem.at.line,
            column: Some(problem.at.column),
            unit: Some(DiagnosticUnit::of(unit)),
            message: problem.message.into(),
        })
        .chain(actuals)
        .collect();
    DeclParse { tree, diagnostics }
}

/// `path := value;` after a DB's `BEGIN` (`unit`'s), its comment cut off.
fn actual(
    line: &[u8],
    line_no: usize,
    unit: &Unit,
    actuals: &mut Vec<(Vec<u8>, Vec<u8>)>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let problem = if let Some(pos) = find_code(line, b":=") {
        let path = line[..pos].trim_ascii();
        let value = line[pos + 2..].trim_ascii();
        let value = value.strip_suffix(b";").unwrap_or(value).trim_ascii();
        if !path.is_empty() {
            actuals.push((path.to_vec(), value.to_vec()));
            return;
        }
        "missing actual value path"
    } else if !line.is_empty() && !line.starts_with(b"//") && !line.starts_with(b"(*") {
        "expected path := value; in DB actual section"
    } else {
        return;
    };
    diagnostics.push(Diagnostic {
        kind: DiagnosticKind::MalformedActual,
        line: line_no,
        column: None,
        unit: Some(DiagnosticUnit::of(unit)),
        message: problem.into(),
    });
}

fn is_reference(upper: &str, line: &[u8]) -> bool {
    upper.starts_with("UDT ")
        || upper.starts_with("FB ")
        || upper.starts_with("SFB ")
        || (line.starts_with(b"\"") && line.ends_with(b"\""))
}

/// A layout and what keeps it from being the unit's whole stored layout.
/// With any issue the tree is partial and proves nothing about equality.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layout {
    pub tree: DeclarationTree,
    pub issues: Vec<LayoutIssue>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LayoutIssue {
    /// The unit's declarations did not parse cleanly.
    Declarations(Vec<Diagnostic>),
    /// A UDT the layout needs is not among the definitions given.
    MissingUdt(String),
    /// A UDT contains itself: the chain of UDTs from the outer one back to it.
    UdtCycle(Vec<String>),
}

impl fmt::Display for LayoutIssue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Declarations(diagnostics) => {
                let first = diagnostics.first().map_or(String::new(), |d| {
                    format!(": line {} {}", d.line, d.message)
                });
                write!(f, "{} declaration diagnostics{first}", diagnostics.len())
            }
            Self::MissingUdt(name) => write!(f, "{name} missing"),
            Self::UdtCycle(chain) => write!(f, "UDT cycle {}", chain.join(" -> ")),
        }
    }
}

/// Normalize a tree for structural comparison; names, comments and values are omitted.
pub fn layout(unit: &Unit, udts: &HashMap<Vec<u8>, DeclarationTree>) -> Layout {
    let parsed = parse_declarations(unit, &[]);
    let mut expand = Expand {
        udts,
        active: Vec::new(),
        issues: Vec::new(),
    };
    if !parsed.diagnostics.is_empty() {
        expand
            .issues
            .push(LayoutIssue::Declarations(parsed.diagnostics));
    }
    let mut t = DeclarationTree {
        sections: Vec::new(),
        reference: None,
        return_type: parsed.tree.return_type,
        actuals: Vec::new(),
        body: None,
    };
    // Constants are compiled into the code that names them: no storage.
    for section in
        (parsed.tree.sections.into_iter()).filter(|s| !s.name.eq_ignore_ascii_case(b"CONST"))
    {
        t.sections.push(DeclSection {
            name: section.name,
            declarations: expand.decls(section.declarations),
        });
    }
    if let Some(reference) = parsed.tree.reference {
        let key = reference
            .strip_suffix(b";")
            .unwrap_or(&reference)
            .trim_ascii();
        if let Some(udt) = udts.get(key) {
            t = udt.clone();
            expand.active.push(key.to_vec());
            for section in &mut t.sections {
                section.declarations = expand.decls(std::mem::take(&mut section.declarations));
            }
        } else if t.sections.iter().all(|s| s.declarations.is_empty()) {
            if key.len() > 4 && key[..4].eq_ignore_ascii_case(b"UDT ") {
                expand.missing(key);
            }
            t.reference = Some(key.to_vec());
        }
    }
    // Absolute DB exports wrap the complete interface in a bare STRUCT block.
    // It is syntax for the DB, not a member of its stored layout.
    if unit.kind == UnitKind::DataBlock
        && t.sections.len() == 1
        && t.sections[0].name.eq_ignore_ascii_case(b"STRUCT")
        && t.sections[0].declarations.len() == 1
        && t.sections[0].declarations[0]
            .ty
            .eq_ignore_ascii_case(b"STRUCT")
    {
        t.sections[0].declarations = std::mem::take(&mut t.sections[0].declarations[0].children);
    }
    Layout {
        tree: t,
        issues: expand.issues,
    }
}

/// UDT expansion: the UDTs being expanded, outer first, so that a UDT met
/// again inside itself is a cycle, not endless recursion.
struct Expand<'a> {
    udts: &'a HashMap<Vec<u8>, DeclarationTree>,
    active: Vec<Vec<u8>>,
    issues: Vec<LayoutIssue>,
}

impl Expand<'_> {
    fn decls(&mut self, decls: Vec<Decl>) -> Vec<Decl> {
        decls.into_iter().map(|d| self.decl(d)).collect()
    }

    fn missing(&mut self, key: &[u8]) {
        let name = String::from_utf8_lossy(key).into_owned();
        if !self.issues.contains(&LayoutIssue::MissingUdt(name.clone())) {
            self.issues.push(LayoutIssue::MissingUdt(name));
        }
    }

    fn decl(&mut self, mut d: Decl) -> Decl {
        d.name.clear();
        d.initial = None;
        d.comment = None;
        d.ty = d.ty.trim_ascii().to_ascii_uppercase();
        if let Some(start) = d.ty.windows(4).position(|w| w == b"UDT ") {
            let tail = &d.ty[start..];
            let end = tail
                .iter()
                .position(|b| !b.is_ascii_alphanumeric() && !b.is_ascii_whitespace())
                .unwrap_or(tail.len());
            let key = tail[..end].trim_ascii().to_vec();
            let mut canonical = d.ty[..start].to_vec();
            canonical.extend_from_slice(b"STRUCT");
            canonical.extend_from_slice(&d.ty[start + end..]);
            // An upload carries an inline STRUCT body after a UDT reference even
            // when its TYPE source is absent: the body is already the children and
            // the reference is only its type spelling.
            if !d.children.is_empty() {
                d.ty = canonical;
            } else if self.active.contains(&key) {
                let mut chain = self.active.clone();
                chain.push(key);
                self.issues.push(LayoutIssue::UdtCycle(
                    chain
                        .iter()
                        .map(|k| String::from_utf8_lossy(k).into_owned())
                        .collect(),
                ));
                return d;
            } else if let Some(definition) = self.udts.get(&key) {
                d.ty = canonical;
                let members = definition
                    .sections
                    .iter()
                    .flat_map(|s| s.declarations.clone())
                    .collect();
                self.active.push(key);
                d.children = self.decls(members);
                self.active.pop();
                // Already laid out: the pass below must not see them again.
                d.ty = normalize_aliases(&d.ty);
                return instance(d);
            } else {
                self.missing(&key);
            }
        }
        d.ty = normalize_aliases(&d.ty);
        let children = std::mem::take(&mut d.children);
        d.children = self.decls(children);
        instance(d)
    }
}

fn instance(mut d: Decl) -> Decl {
    if d.ty.starts_with(b"FB ") || d.ty.starts_with(b"SFB ") {
        d.ty = [b"INSTANCE(".as_slice(), &d.ty, b")"].concat();
    }
    d
}

fn normalize_aliases(ty: &[u8]) -> Vec<u8> {
    match ty.to_ascii_uppercase().as_slice() {
        b"TOD" => b"TIME_OF_DAY".to_vec(),
        b"DT" => b"DATE_AND_TIME".to_vec(),
        _ => ty.to_vec(),
    }
}

#[cfg(test)]
mod tests {
    use crate::{parse_declarations, split_source};

    /// `//` and `:=` inside a string or a quoted name are not a comment or
    /// an initial value.
    #[test]
    fn literals_keep_their_markers() {
        let src = b"DATA_BLOCK DB 1\nSTRUCT\n url : STRING[40] := 'https://x/y'; // c\n \"a//b\" : STRING[4] := 'p:=q';\nEND_STRUCT ;\nBEGIN\nEND_DATA_BLOCK\n";
        let split = split_source(src);
        let parsed = parse_declarations(&split.units[0], src);
        assert!(parsed.diagnostics.is_empty());
        let decls = &parsed.tree.sections[0].declarations;
        assert_eq!(decls[0].initial.as_deref(), Some(&b"'https://x/y'"[..]));
        assert_eq!(decls[0].comment.as_deref(), Some(&b"c"[..]));
        assert_eq!(decls[1].name, b"\"a//b\"");
        assert_eq!(decls[1].initial.as_deref(), Some(&b"'p:=q'"[..]));
        assert_eq!(decls[1].comment, None);
    }

    /// The declarations of a block, one line each: section, then
    /// `name : type := initial // comment`, members indented under theirs.
    fn render(body: &str) -> (String, Vec<String>) {
        fn decls(out: &mut String, list: &[crate::Decl], depth: usize) {
            for d in list {
                let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
                out.push_str(&format!(
                    "{}{} : {}",
                    " ".repeat(depth),
                    text(&d.name),
                    text(&d.ty)
                ));
                if let Some(initial) = &d.initial {
                    out.push_str(&format!(" := {}", text(initial)));
                }
                if let Some(comment) = &d.comment {
                    out.push_str(&format!(" // {}", text(comment)));
                }
                out.push('\n');
                decls(out, &d.children, depth + 1);
            }
        }
        let src = format!("FUNCTION_BLOCK FB 1\n{body}BEGIN\nEND_FUNCTION_BLOCK\n");
        let split = split_source(src.as_bytes());
        let parsed = parse_declarations(&split.units[0], src.as_bytes());
        let mut out = String::new();
        for section in &parsed.tree.sections {
            out.push_str(&format!("{}\n", String::from_utf8_lossy(&section.name)));
            decls(&mut out, &section.declarations, 1);
        }
        let diagnostics = (parsed.diagnostics.iter())
            .map(|d| format!("{}: {}", d.line, d.message))
            .collect();
        (out, diagnostics)
    }

    /// A type goes on in the next line only after an ARRAY's bounds or its
    /// `OF` (mc7's `type_continues`, the breaks STEP 7 writes); the initial
    /// value and the comment there are the declaration's.
    #[test]
    fn continuation_lines_follow_the_array_rule() {
        let cases: &[(&str, &str, &[&str])] = &[
            // break after the bounds
            (
                "VAR\n a : ARRAY [1..20 ]\n OF INT ;\n b : BOOL;\nEND_VAR\n",
                "VAR\n a : ARRAY [1..20 ] OF INT\n b : BOOL\n",
                &[],
            ),
            // break after OF: initial value and comment of the next line kept
            (
                "VAR\n a : ARRAY [1..2 ] OF\n BOOL := TRUE; //init\nEND_VAR\n",
                "VAR\n a : ARRAY [1..2 ] OF BOOL := TRUE // init\n",
                &[],
            ),
            (
                "VAR\n a : ARRAY [1..2 ] OF //bits\n\n BOOL := FALSE; //init\nEND_VAR\n",
                "VAR\n a : ARRAY [1..2 ] OF BOOL := FALSE // bits\n",
                &[],
            ),
            // bounds over two lines, then the element type's own brackets
            (
                "VAR\n a : ARRAY [1..2,\n 3..4 ] OF STRING [25 ];\n b : INT;\nEND_VAR\n",
                "VAR\n a : ARRAY [1..2, 3..4 ] OF STRING [25 ]\n b : INT\n",
                &[],
            ),
            // a STRUCT element type on the next line
            (
                "VAR\n a : ARRAY [1..2 ] OF\n STRUCT\n x : INT;\n END_STRUCT;\n b : INT;\nEND_VAR\n",
                "VAR\n a : ARRAY [1..2 ] OF STRUCT\n  x : INT\n b : INT\n",
                &[],
            ),
            // a type merely holding OF does not take the next line
            (
                "VAR\n p : \"Profile\";\n garbage\nEND_VAR\n",
                "VAR\n p : \"Profile\"\n",
                &["4: unrecognized declaration syntax"],
            ),
            (
                "VAR\n q : ARRAY [1..2 ] OF INT;\n garbage\nEND_VAR\n",
                "VAR\n q : ARRAY [1..2 ] OF INT\n",
                &["4: unrecognized declaration syntax"],
            ),
            // a type left incomplete
            (
                "VAR\n a : ARRAY [1..2 ] OF\nEND_VAR\n",
                "VAR\n a : ARRAY [1..2 ] OF\n",
                &["3: declaration type is incomplete"],
            ),
            (
                "VAR\n a : ARRAY [1..2 ]\n b : INT;\nEND_VAR\n",
                "VAR\n a : ARRAY [1..2 ]\n b : INT\n",
                &["3: declaration type is incomplete"],
            ),
            // a name starting with ARRAY is no ARRAY
            (
                "VAR\n a : ARRAYS;\n b : INT;\nEND_VAR\n",
                "VAR\n a : ARRAYS\n b : INT\n",
                &[],
            ),
            // the body of a UDT after the member typed by it (an upload's text)
            (
                "VAR\n u : UDT 5;\n STRUCT\n x : INT;\n END_STRUCT;\n v : ARRAY [1..2 ] OF \"Ud\";\n STRUCT\n y : INT;\n END_STRUCT;\n z : INT;\nEND_VAR\n",
                "VAR\n u : UDT 5\n  x : INT\n v : ARRAY [1..2 ] OF \"Ud\"\n  y : INT\n z : INT\n",
                &[],
            ),
            // constants: a value, no type
            (
                "CONST\n k := 5; // five\n s := 'a:b';\nEND_CONST\nVAR\n b : INT;\nEND_VAR\n",
                "CONST\n k :  := 5 // five\n s :  := 'a:b'\nVAR\n b : INT\n",
                &[],
            ),
        ];
        for (body, tree, diagnostics) in cases {
            let (got, got_diagnostics) = render(body);
            assert_eq!(got, *tree, "{body}");
            assert_eq!(got_diagnostics, *diagnostics, "{body}");
        }
    }

    /// A declaration and a DB value that do not read: lines counted in the
    /// whole source, the block named, the stage the reader's.
    #[test]
    fn diagnostics_name_their_block_and_stage() {
        // (source, kind, line, column, stage, block)
        type Case<'a> = (&'a str, &'a str, usize, Option<usize>, &'a str, &'a str);
        let cases: &[Case<'_>] = &[
            (
                "{ S7_Options }\nFUNCTION_BLOCK FB 1\nVAR\n x INT;\nEND_VAR\nBEGIN\nEND_FUNCTION_BLOCK\n",
                "unsupported_declaration",
                4,
                Some(2),
                "declarations",
                "FB 1",
            ),
            (
                "// a\n// b\nDATA_BLOCK DB 2\nSTRUCT\n x : INT;\nEND_STRUCT;\nBEGIN\n x := 1;\n y 2;\n := 3;\nEND_DATA_BLOCK\n",
                "malformed_actual",
                9,
                None,
                "values",
                "DB 2",
            ),
        ];
        for (source, kind, line, column, stage, id) in cases {
            let split = split_source(source.as_bytes());
            let unit = &split.units[0];
            let parsed = parse_declarations(unit, source.as_bytes());
            let d = &parsed.diagnostics[0];
            assert_eq!(
                (d.kind.as_str(), d.line, d.column, d.stage().as_str()),
                (*kind, *line, *column, *stage),
                "{source}"
            );
            let named = d.unit.as_ref().expect("the block");
            assert_eq!(
                (named.identifier.as_slice(), named.line_start),
                (id.as_bytes(), unit.line_start)
            );
            // the unit's own bytes read alone give the same lines
            assert_eq!(
                parse_declarations(unit, &[]).diagnostics,
                parsed.diagnostics
            );
        }
    }

    /// A DB's values after `BEGIN`: a `(* *)` comment after a value, one
    /// over lines and one holding an assignment are no values, and a blank
    /// before the `;` is not of the value.
    #[test]
    fn values_after_begin_without_their_comments() {
        let source = b"DATA_BLOCK DB 3\nSTRUCT\n x : INT;\n y : INT;\nEND_STRUCT;\nBEGIN\n x := 1; (* one *)\n (* y := 5; *)\n y := 2 ; // two\n (* a\n y := 7;\n *)\nEND_DATA_BLOCK\n";
        let split = split_source(source);
        let parsed = parse_declarations(&split.units[0], source);
        let actuals = (parsed.tree.actuals.iter())
            .map(|(path, value)| (path.as_slice(), value.as_slice()))
            .collect::<Vec<_>>();
        assert_eq!(actuals, [(b"x".as_slice(), b"1".as_slice()), (b"y", b"2")]);
        assert_eq!(parsed.diagnostics, []);
    }

    #[test]
    fn declaration_cases_pin_scl_sections_and_metadata() {
        type DeclarationCase<'a> = (&'a [u8], &'a [&'a [u8]], usize, Option<&'a [u8]>);
        let cases: &[DeclarationCase<'_>] = &[
            (b"FUNCTION FC 1 : INT\nVAR_INPUT\n a : INT;\nEND_VAR\nBEGIN\nEND_FUNCTION\n", &[b"VAR_INPUT"], 1, Some(b"INT")),
            (b"FUNCTION FC 2\nVAR_OUTPUT\n b : BOOL;\nEND_VAR\nVAR_IN_OUT\n c : BYTE;\nEND_VAR\nVAR\n d : DINT;\nEND_VAR\nVAR_TEMP\n e : REAL;\nEND_VAR\nBEGIN\nEND_FUNCTION\n", &[b"VAR_OUTPUT", b"VAR_IN_OUT", b"VAR", b"VAR_TEMP"], 1, None),
            (b"FUNCTION FC 3\nVAR\n x : ARRAY [1..2] OF STRUCT\n y : STRUCT\n z : INT;\n END_STRUCT;\nEND_STRUCT;\nEND_VAR\nBEGIN\nEND_FUNCTION\n", &[b"VAR"], 1, None),
            // the return type follows the colon after a quoted name holding one
            (b"FUNCTION \"a:b\" : INT\nVAR_TEMP\n t : INT;\nEND_VAR\nBEGIN\nEND_FUNCTION\n", &[b"VAR_TEMP"], 1, Some(b"INT")),
        ];
        for (input, sections, declarations, ret) in cases {
            let split = split_source(input);
            let parsed = parse_declarations(&split.units[0], input);
            assert_eq!(
                parsed
                    .tree
                    .sections
                    .iter()
                    .map(|s| s.name.as_slice())
                    .collect::<Vec<_>>(),
                *sections
            );
            assert_eq!(parsed.tree.sections[0].declarations.len(), *declarations);
            assert_eq!(parsed.tree.return_type.as_deref(), *ret);
        }
    }
}
