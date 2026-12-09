//! Canonical spelling for comparing STEP 7 statements.

use sclbench_decl::{Comments, Kind, lexemes};

#[derive(Debug, PartialEq, Eq)]
enum Piece<'a> {
    Literal(&'a str),
    Symbol(&'a str),
    Code(&'a str),
}

/// One statement in the spelling the verifier compares: code is upper-cased
/// with collapsed whitespace, quoted symbols are upper-cased without changing
/// their spacing, and character literals are preserved byte for byte. A code
/// comment ends the statement; DB/DI word-address alignment spaces are removed.
pub fn canonical_line(line: &str) -> String {
    let mut result = String::new();
    for piece in split_pieces(line) {
        match piece {
            Piece::Literal(text) => result.push_str(text),
            Piece::Symbol(text) => result.push_str(&text.to_ascii_uppercase()),
            Piece::Code(text) => {
                let code = text.split_whitespace().collect::<Vec<_>>().join(" ");
                let code = align_addresses(&code);
                if text.starts_with(char::is_whitespace) {
                    result.push(' ');
                }
                result.push_str(&code.to_ascii_uppercase());
                if text.ends_with(char::is_whitespace) {
                    result.push(' ');
                }
            }
        }
    }
    let mut result = result.trim().to_string();
    if result.ends_with(';') {
        result.pop();
    }
    result.trim().to_string()
}

fn align_addresses(code: &str) -> String {
    let mut result = String::with_capacity(code.len());
    let mut rest = code;
    while !rest.is_empty() {
        match ["DBW ", "DBD ", "DBX ", "DIW "]
            .iter()
            .find(|prefix| rest.starts_with(**prefix))
        {
            Some(prefix) if rest[prefix.len()..].starts_with(|ch: char| ch.is_ascii_digit()) => {
                result.push_str(&prefix[..prefix.len() - 1]);
                rest = &rest[prefix.len()..];
            }
            _ => {
                let ch = rest.chars().next().unwrap_or_default();
                result.push(ch);
                rest = &rest[ch.len_utf8()..];
            }
        }
    }
    result
}

/// The literals and symbols of a statement and the code between them, up to
/// its comment.
fn split_pieces(line: &str) -> Vec<Piece<'_>> {
    let mut pieces = Vec::new();
    // where the code not yet pushed starts, and where it ends
    let (mut code, mut end) = (0, line.len());
    // a `//` comment ends a statement; `(* *)` and braces are code here
    for lexeme in lexemes(line.as_bytes(), Comments::Line) {
        let piece = match lexeme.kind {
            Kind::String => Piece::Literal as fn(_) -> _,
            Kind::Symbol => Piece::Symbol,
            Kind::LineComment => {
                end = lexeme.start;
                break;
            }
            _ => continue,
        };
        if code < lexeme.start {
            pieces.push(Piece::Code(&line[code..lexeme.start]));
        }
        pieces.push(piece(&line[lexeme.start..lexeme.end]));
        code = lexeme.end;
    }
    if code < end {
        pieces.push(Piece::Code(&line[code..end]));
    }
    pieces
}

#[cfg(test)]
mod tests {
    use super::canonical_line;

    #[test]
    fn canonical_spelling_table() {
        let cases = [
            ("L   #a ;", "L #A"),
            ("L;;", "L;"),
            ("L DBW 20", "L DBW20"),
            ("T DIW 4", "T DIW4"),
            ("A DBX 2.0", "A DBX2.0"),
            ("L 'abc'", "L 'abc'"),
            ("L 'ABC'", "L 'ABC'"),
            ("s := 'a  b';", "S := 'a  b'"),
            ("s := 'DBW 20'", "S := 'DBW 20'"),
            ("L 'it$'s' // x", "L 'it$'s'"),
            ("s := 'a//b'; // c", "S := 'a//b'"),
            ("L \"My  Sym\".x", "L \"MY  SYM\".X"),
            ("L \"a//b\"", "L \"A//B\""),
            ("L 1 // comment", "L 1"),
            ("// only", ""),
            ("L 'open", "L 'open"),
            ("L $$ 'x'", "L $$ 'x'"),
        ];
        for (input, expected) in cases {
            assert_eq!(canonical_line(input), expected, "input: {input:?}");
        }
        assert_ne!(canonical_line("L 'abc'"), canonical_line("L 'ABC'"));
    }
}
