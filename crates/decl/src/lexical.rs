//! Positions in a declaration line that are code, not the inside of a
//! literal: `'…'` strings (with `$` escapes, `$'` being a quote) and
//! `"…"` quoted identifiers. Comment and assignment markers are looked up
//! here so that `'https://x'` or `"a:b"` are not cut.

use crate::lexer::{Comments, Kind, lexemes};

/// The first offset where `pattern` starts in code, outside literals.
pub fn find_code(line: &[u8], pattern: &[u8]) -> Option<usize> {
    // no comments here: they are what the caller looks for
    lexemes(line, Comments::None).find_map(|lexeme| {
        // of a literal only the quote that opens it is still code
        let end = match lexeme.kind {
            Kind::String | Kind::Symbol => lexeme.start + 1,
            _ => lexeme.end,
        };
        (lexeme.start..end).find(|&at| line[at..].starts_with(pattern))
    })
}

#[cfg(test)]
mod tests {
    use super::find_code;

    #[test]
    fn markers_inside_literals_are_not_code() {
        for (line, pattern, at) in [
            ("url : STRING[40] := 'https://x'; // c", "//", Some(33)),
            ("url : STRING[40] := 'https://x';", "//", None),
            ("s : STRING := 'it$'s // no'; // yes", "//", Some(29)),
            ("s : STRING := '$$'; // yes", "//", Some(20)),
            ("\"a//b\" : INT; // c", "//", Some(14)),
            ("s : STRING := 'a:=b';", ":=", Some(11)),
            ("\"x:=\" : INT := 1;", ":=", Some(12)),
        ] {
            assert_eq!(find_code(line.as_bytes(), pattern.as_bytes()), at, "{line}");
        }
    }
}
