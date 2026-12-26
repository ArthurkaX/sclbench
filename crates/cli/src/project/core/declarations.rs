//! A block's declaration text as the rows of the SIMATIC declaration
//! table: the sections (`VAR_INPUT`, ..., a DB's or UDT's `STRUCT`) and
//! under them the declarations, a `STRUCT` member one level deeper than the
//! declaration that opens it. Each row has its name, type, initial value
//! and comment.
//!
//! Read from the text the window shows (the lifted SCL's declarations or
//! the STL's), so the table and the text never disagree.

use sclbench_awl::{Comments, Kind, lexemes};
use sclbench_decl::{names_a_udt, type_continues};
use sclbench_mc7::split_comment;

/// One row of the table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeclRow {
    /// 0 for a section, 1 for its declarations, deeper for members.
    pub depth: usize,
    pub kind: RowKind,
    pub name: String,
    pub ty: String,
    pub initial: String,
    pub comment: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowKind {
    Section,
    /// A declaration whose members follow, one level deeper.
    Structure,
    Leaf,
}

impl DeclRow {
    /// Whether rows under it can be folded away.
    pub fn opens(&self) -> bool {
        self.kind != RowKind::Leaf
    }
}

const SECTIONS: [&str; 6] = [
    "VAR_INPUT",
    "VAR_OUTPUT",
    "VAR_IN_OUT",
    "VAR",
    "VAR_TEMP",
    "VAR CONSTANT",
];

/// The rows of `text`; what is not a declaration (the block heading, a
/// DB's assignments after `BEGIN`, the code) is left out.
pub fn declaration_rows(text: &str) -> Vec<DeclRow> {
    let mut rows = Vec::new();
    // Inside a section: the depth the next declaration gets.
    let mut depth: Option<usize> = None;
    for raw in text.lines() {
        let (code, comment) = split_comment(raw);
        let code = code.trim();
        let comment = comment.strip_prefix("//").unwrap_or("").trim();
        let line = code.trim_end_matches(';').trim();
        let upper = line.to_ascii_uppercase();
        if upper == "BEGIN" {
            break;
        }
        if let Some(d) = depth
            && let Some(opens) = goes_on(&mut rows, code, line, comment, &upper)
        {
            depth = Some(if opens { d + 1 } else { d });
            continue;
        }
        match (depth, upper.as_str()) {
            (_, section) if SECTIONS.contains(&section) => {
                rows.push(section_row(section));
                depth = Some(1);
            }
            // a DB's or UDT's declarations are one bare STRUCT
            (None, "STRUCT") => {
                rows.push(section_row("STRUCT"));
                depth = Some(1);
            }
            (_, "END_VAR") => depth = None,
            (Some(d), end) if end.starts_with("END_STRUCT") => {
                depth = (d > 1).then(|| d - 1);
            }
            (Some(d), _) => {
                if let Some(row) = declaration(d, code, line, comment) {
                    if row.kind == RowKind::Structure {
                        depth = Some(d + 1);
                    }
                    rows.push(row);
                }
            }
            (None, _) => {}
        }
    }
    rows
}

/// The line after a declaration of the current level, when it goes on
/// with it as a stored text writes it: the rest of an ARRAY's type (with
/// the initial value), or the body of a UDT after its member. `Some(true)`
/// when the members follow one level deeper.
fn goes_on(
    rows: &mut [DeclRow],
    code: &str,
    line: &str,
    comment: &str,
    upper: &str,
) -> Option<bool> {
    let last = rows.last_mut().filter(|row| row.kind == RowKind::Leaf)?;
    if type_continues(last.ty.as_bytes()) {
        let ends = upper.starts_with("END_") || SECTIONS.contains(&upper);
        // a colon after the `:=` is of the value (TOD#1:0:0.0)
        let bare = without_attributes(line);
        let assign = punct(&bare, |at| bare[at..].starts_with(":="));
        let declares = type_colon(&bare).is_some_and(|colon| assign.is_none_or(|at| colon < at));
        if ends || declares {
            return None;
        }
        let rest = declaration(
            last.depth,
            code,
            &format!("_ : {} {line}", last.ty),
            comment,
        )?;
        last.ty = rest.ty;
        last.initial = rest.initial;
        if last.comment.is_empty() {
            last.comment = rest.comment;
        }
        last.kind = rest.kind;
        return Some(last.kind == RowKind::Structure);
    }
    if upper == "STRUCT" && names_a_udt(last.ty.as_bytes()) {
        last.kind = RowKind::Structure;
        return Some(true);
    }
    None
}

fn section_row(name: &str) -> DeclRow {
    DeclRow {
        depth: 0,
        kind: RowKind::Section,
        name: name.to_owned(),
        ty: String::new(),
        initial: String::new(),
        comment: String::new(),
    }
}

/// `name [{attributes}] : type [:= initial]` at `depth`. `code` still has
/// its `;`: `x : STRUCT` opens members, `x : STRUCT;` (a structure shown
/// without them) does not.
fn declaration(depth: usize, code: &str, line: &str, comment: &str) -> Option<DeclRow> {
    let line = without_attributes(line);
    let colon = type_colon(&line)?;
    let name = line[..colon].trim();
    let rest = &line[colon + 1..];
    let (ty, initial) = match punct(rest, |at| rest[at..].starts_with(":=")) {
        Some(ix) => (&rest[..ix], rest[ix + 2..].trim()),
        None => (rest, ""),
    };
    let ty = squeeze(ty);
    if name.is_empty() || ty.is_empty() {
        return None;
    }
    let opens = ty.to_ascii_uppercase().ends_with("STRUCT") && !code.ends_with(';');
    Some(DeclRow {
        depth,
        kind: if opens {
            RowKind::Structure
        } else {
            RowKind::Leaf
        },
        name: name.to_owned(),
        ty,
        initial: initial.to_owned(),
        comment: comment.to_owned(),
    })
}

/// The `:` between name and type: the first one that does not start `:=`.
fn type_colon(line: &str) -> Option<usize> {
    punct(line, |at| {
        line[at..].starts_with(':') && !line[at..].starts_with(":=")
    })
}

/// The first character of code, outside strings and quoted symbols, whose
/// offset `takes`.
fn punct(line: &str, takes: impl Fn(usize) -> bool) -> Option<usize> {
    lexemes(line.as_bytes(), Comments::None)
        .filter(|l| l.kind == Kind::Punct)
        .map(|l| l.start)
        .find(|&at| takes(at))
}

/// The line without `{...}` attribute blocks. A brace inside a string or a
/// quoted symbol is its text.
fn without_attributes(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut depth = 0usize;
    for lexeme in lexemes(line.as_bytes(), Comments::None) {
        match &line[lexeme.start..lexeme.end] {
            "{" => depth += 1,
            "}" => depth = depth.saturating_sub(1),
            text if depth == 0 => out.push_str(text),
            _ => {}
        }
    }
    out
}

/// Runs of white space as one space: STEP 7 writes `ARRAY  [1 .. 80 ] OF`.
fn squeeze(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `(depth, kind, name, type, initial, comment)` per row.
    type Row<'a> = (usize, RowKind, &'a str, &'a str, &'a str, &'a str);

    fn rows(text: &str) -> Vec<(usize, RowKind, String, String, String, String)> {
        declaration_rows(text)
            .into_iter()
            .map(|r| (r.depth, r.kind, r.name, r.ty, r.initial, r.comment))
            .collect()
    }

    fn owned(expected: &[Row]) -> Vec<(usize, RowKind, String, String, String, String)> {
        expected
            .iter()
            .map(|&(d, k, n, t, i, c)| (d, k, n.into(), t.into(), i.into(), c.into()))
            .collect()
    }

    #[test]
    fn rows_of_declaration_texts() {
        use RowKind::{Leaf, Section, Structure};
        let cases: &[(&str, &[Row])] = &[
            (
                "FUNCTION_BLOCK FB10\nVAR_INPUT\n  on : BOOL := TRUE; // start\n  \
                 s {S7_m_c := 'true'} : STRUCT\n    a : INT;\n    b : ARRAY [1..2] OF STRUCT\n      \
                 c : 'x//y';\n    END_STRUCT;\n  END_STRUCT;\n  n : INT;\nEND_VAR\nVAR_TEMP\n  \
                 t : STRUCT;\nEND_VAR\nBEGIN\n  x : INT;",
                &[
                    (0, Section, "VAR_INPUT", "", "", ""),
                    (1, Leaf, "on", "BOOL", "TRUE", "start"),
                    (1, Structure, "s", "STRUCT", "", ""),
                    (2, Leaf, "a", "INT", "", ""),
                    (2, Structure, "b", "ARRAY [1..2] OF STRUCT", "", ""),
                    (3, Leaf, "c", "'x//y'", "", ""),
                    (1, Leaf, "n", "INT", "", ""),
                    (0, Section, "VAR_TEMP", "", "", ""),
                    (1, Leaf, "t", "STRUCT", "", ""),
                ],
            ),
            (
                // `$'` is a quote inside the string, which goes on
                "VAR\n  s : STRING[9] := 'it$'s//'; // u\nEND_VAR",
                &[
                    (0, Section, "VAR", "", "", ""),
                    (1, Leaf, "s", "STRING[9]", "'it$'s//'", "u"),
                ],
            ),
            (
                // `:`, `:=` and braces inside a literal are its text
                "VAR\n  \"a:b\" : INT;\n  m : \"x:=y\" := 1;\n  \
                 s {S7_x := 'a}b'} : STRING[9] := '{c}$'}';\nEND_VAR",
                &[
                    (0, Section, "VAR", "", "", ""),
                    (1, Leaf, "\"a:b\"", "INT", "", ""),
                    (1, Leaf, "m", "\"x:=y\"", "1", ""),
                    (1, Leaf, "s", "STRING[9]", "'{c}$'}'", ""),
                ],
            ),
            (
                // a DB source as STEP 7 writes it: heading, tabs, wide types
                "DATA_BLOCK DB 5\nTITLE =\nVERSION : 0.1\n\n  STRUCT \t\n   S0 : STRUCT \t\n    \
                 S1 : ARRAY  [1 .. 80 ] OF WORD ;\t\n   END_STRUCT ;\t\n  END_STRUCT ;\nBEGIN\n   \
                 S0.S1[1] := W#16#1;",
                &[
                    (0, Section, "STRUCT", "", "", ""),
                    (1, Structure, "S0", "STRUCT", "", ""),
                    (2, Leaf, "S1", "ARRAY [1 .. 80 ] OF WORD", "", ""),
                ],
            ),
            (
                // a stored declaration text: an ARRAY's element type on the
                // next line, the body of a UDT after its member
                "VAR\n  a : ARRAY [1..2 ] OF // bits\n  STRUCT\n   x : INT ; // ex\n  END_STRUCT ;\n  \
                 b : ARRAY [1..2 ] OF\n  TIME_OF_DAY := TOD#1:0:0.0, TOD#2:0:0.0 ;\n  u : UDT 5 ;\n  STRUCT\n   y : BOOL ; // why\n  \
                 END_STRUCT ;\n  z : INT ; // zed\nEND_VAR\n",
                &[
                    (0, Section, "VAR", "", "", ""),
                    (1, Structure, "a", "ARRAY [1..2 ] OF STRUCT", "", "bits"),
                    (2, Leaf, "x", "INT", "", "ex"),
                    (
                        1,
                        Leaf,
                        "b",
                        "ARRAY [1..2 ] OF TIME_OF_DAY",
                        "TOD#1:0:0.0, TOD#2:0:0.0",
                        "",
                    ),
                    (1, Structure, "u", "UDT 5", "", ""),
                    (2, Leaf, "y", "BOOL", "", "why"),
                    (1, Leaf, "z", "INT", "", "zed"),
                ],
            ),
        ];
        for (text, expected) in cases {
            assert_eq!(rows(text), owned(expected), "{text}");
        }
    }
}
