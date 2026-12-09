//! A minimal highlighter for SCL and STL: keywords, types, comments,
//! strings, literals, and in STL the instruction, labels and `#locals`.
//! No grammar: one pass over the bytes, the text is read only and small.
//! Shared between the desktop GUI and the HTML report.

use sclbench_awl::{Comments, lexeme_at};
use std::ops::Range;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lang {
    Scl,
    Stl,
}

impl Lang {
    /// The language name used by editors and CSS highlighters.
    pub fn name(self) -> &'static str {
        match self {
            Lang::Scl => "scl",
            Lang::Stl => "stl",
        }
    }

    pub fn of_name(name: &str) -> Option<Self> {
        match name {
            "scl" => Some(Lang::Scl),
            "stl" => Some(Lang::Stl),
            _ => None,
        }
    }
}

/// A highlighted byte range and the highlight category name for it.
pub type Highlights = Vec<(Range<usize>, &'static str)>;

const KEYWORDS: &[&str] = &[
    "AND",
    "ARRAY",
    "AT",
    "BEGIN",
    "BY",
    "CASE",
    "CONST",
    "CONTINUE",
    "DATA_BLOCK",
    "DIV",
    "DO",
    "ELSE",
    "ELSIF",
    "END_CASE",
    "END_CONST",
    "END_DATA_BLOCK",
    "END_FOR",
    "END_FUNCTION",
    "END_FUNCTION_BLOCK",
    "END_IF",
    "END_LABEL",
    "END_ORGANIZATION_BLOCK",
    "END_REPEAT",
    "END_STRUCT",
    "END_TYPE",
    "END_VAR",
    "END_WHILE",
    "EXIT",
    "FOR",
    "FUNCTION",
    "FUNCTION_BLOCK",
    "GOTO",
    "IF",
    "LABEL",
    "MOD",
    "NOT",
    "OF",
    "OR",
    "ORGANIZATION_BLOCK",
    "REPEAT",
    "RETURN",
    "STRUCT",
    "THEN",
    "TITLE",
    "TO",
    "TYPE",
    "UNTIL",
    "VAR",
    "VAR_INPUT",
    "VAR_IN_OUT",
    "VAR_OUTPUT",
    "VAR_TEMP",
    "VERSION",
    "WHILE",
    "XOR",
    "AUTHOR",
    "FAMILY",
    "NAME",
    "KNOW_HOW_PROTECT",
    "NETWORK",
];

const TYPES: &[&str] = &[
    "ANY",
    "BLOCK_DB",
    "BLOCK_FB",
    "BLOCK_FC",
    "BLOCK_SDB",
    "BOOL",
    "BYTE",
    "CHAR",
    "COUNTER",
    "DATE",
    "DATE_AND_TIME",
    "DINT",
    "DT",
    "DWORD",
    "INT",
    "POINTER",
    "REAL",
    "S5TIME",
    "STRING",
    "TIME",
    "TIME_OF_DAY",
    "TIMER",
    "TOD",
    "VOID",
    "WORD",
];

/// The highlights of `text`, in order and not overlapping.
pub fn highlights(lang: Lang, text: &str) -> Highlights {
    let mut scanner = Scanner {
        bytes: text.as_bytes(),
        at: 0,
        out: Vec::new(),
    };
    match lang {
        Lang::Scl => scanner.scl(),
        Lang::Stl => scanner.stl(),
    }
    scanner.out
}

struct Scanner<'a> {
    bytes: &'a [u8],
    at: usize,
    out: Highlights,
}

impl Scanner<'_> {
    fn peek(&self, offset: usize) -> u8 {
        self.bytes.get(self.at + offset).copied().unwrap_or(0)
    }

    fn rest_starts(&self, prefix: &str) -> bool {
        self.bytes[self.at..].starts_with(prefix.as_bytes())
    }

    fn mark(&mut self, start: usize, name: &'static str) {
        if start < self.at {
            self.out.push((start..self.at, name));
        }
    }

    /// Up to and including `end`, or to the end of the text.
    fn until(&mut self, end: &str) {
        match find(&self.bytes[self.at..], end.as_bytes()) {
            Some(ix) => self.at += ix + end.len(),
            None => self.at = self.bytes.len(),
        }
    }

    fn skip_to_line_end(&mut self) {
        while self.at < self.bytes.len() && self.bytes[self.at] != b'\n' {
            self.at += 1;
        }
    }

    fn word(&mut self) -> &str {
        let start = self.at;
        while is_word(self.peek(0)) {
            self.at += 1;
        }
        // ASCII only, so a char boundary on both ends
        std::str::from_utf8(&self.bytes[start..self.at]).unwrap_or("")
    }

    /// The tail of a literal: `16#FF`, `1.5E+3`, `5S_100MS`, `-1`.
    fn literal_tail(&mut self) {
        if self.peek(0) == b'-' {
            self.at += 1;
        }
        loop {
            let c = self.peek(0);
            let exponent =
                matches!(c, b'+' | b'-') && matches!(self.bytes[self.at - 1], b'E' | b'e');
            if is_word(c) || matches!(c, b'#' | b'.' | b':') || exponent {
                self.at += 1;
            } else {
                break;
            }
        }
    }

    fn scl(&mut self) {
        while self.at < self.bytes.len() {
            self.scl_token();
        }
    }

    /// One token of SCL, or one byte that is none.
    fn scl_token(&mut self) {
        let start = self.at;
        let c = self.peek(0);
        if self.rest_starts("//") {
            self.skip_to_line_end();
            self.mark(start, "comment");
        } else if self.rest_starts("(*") {
            self.at = lexeme_at(self.bytes, start, Comments::All).end;
            self.mark(start, "comment");
        } else if c == b'{' {
            self.until("}");
            self.mark(start, "attribute");
        } else if c == b'\'' || c == b'"' {
            self.quoted(c);
        } else if c.is_ascii_digit() {
            self.literal_tail();
            self.mark(start, "number");
        } else if is_word(c) {
            let word = self.word().to_ascii_uppercase();
            if self.peek(0) == b'#' {
                // SCL writes `#` only inside literals: W#16#FF, T#5S, DINT#3
                self.at += 1;
                self.literal_tail();
                self.mark(start, "number");
            } else {
                let name = word_name(&word, self.next_is_paren());
                if let Some(name) = name {
                    self.mark(start, name);
                }
            }
        } else {
            self.at += 1;
        }
    }

    /// `'text'` is a string (`$` escapes the next character), `"symbol"` a
    /// name from the symbol table.
    fn quoted(&mut self, quote: u8) {
        let start = self.at;
        self.at += 1;
        while self.at < self.bytes.len() && self.bytes[self.at] != b'\n' {
            let c = self.bytes[self.at];
            self.at += 1;
            if c == quote {
                break;
            }
            if c == b'$' && quote == b'\'' && self.peek(0) != b'\n' {
                self.at = (self.at + 1).min(self.bytes.len());
            }
        }
        let name = if quote == b'"' {
            "string.special"
        } else {
            "string"
        };
        self.mark(start, name);
    }

    fn next_is_paren(&self) -> bool {
        self.bytes[self.at..]
            .iter()
            .find(|c| !matches!(c, b' ' | b'\t'))
            .is_some_and(|c| *c == b'(')
    }

    fn stl(&mut self) {
        while self.at < self.bytes.len() {
            self.stl_line();
            if self.at < self.bytes.len() {
                self.at += 1; // the newline
            }
        }
    }

    /// `[label:] instruction operands [// comment]`, or `NETWORK`, `TITLE =`.
    fn stl_line(&mut self) {
        self.skip_blanks();
        let start = self.at;
        if is_word(self.peek(0)) {
            let word = self.word().to_ascii_uppercase();
            if word == "NETWORK" || word == "TITLE" {
                self.mark(start, "keyword");
                self.skip_to_line_end();
                return;
            }
            if self.peek(0) == b':' && self.peek(1) != b'=' {
                self.at += 1;
                self.mark(start, "label");
                self.skip_blanks();
            } else {
                self.at = start;
            }
        }
        let start = self.at;
        while self.at < self.bytes.len() && !matches!(self.bytes[self.at], b' ' | b'\t' | b'\n') {
            if self.rest_starts("//") {
                break;
            }
            self.at += 1;
        }
        self.mark(start, "keyword");
        while self.at < self.bytes.len() && self.bytes[self.at] != b'\n' {
            self.stl_operand_token();
        }
    }

    fn stl_operand_token(&mut self) {
        let start = self.at;
        let c = self.peek(0);
        if self.rest_starts("//") {
            self.skip_to_line_end();
            self.mark(start, "comment");
        } else if c == b'#' && is_word(self.peek(1)) {
            self.at += 1;
            self.word();
            self.mark(start, "variable");
        } else if c == b'\'' || c == b'"' {
            self.quoted(c);
        } else if c.is_ascii_digit() || (c == b'-' && self.peek(1).is_ascii_digit()) {
            self.at += 1;
            self.literal_tail();
            self.mark(start, "number");
        } else if is_word(c) {
            self.word();
            if self.peek(0) == b'#' {
                self.at += 1;
                self.literal_tail();
                self.mark(start, "number");
            }
        } else {
            self.at += 1;
        }
    }

    fn skip_blanks(&mut self) {
        while matches!(self.peek(0), b' ' | b'\t' | b'\r') {
            self.at += 1;
        }
    }
}

/// The highlight of an SCL word: keyword, type, boolean, a called function.
fn word_name(upper: &str, called: bool) -> Option<&'static str> {
    if KEYWORDS.contains(&upper) {
        Some("keyword")
    } else if TYPES.contains(&upper) {
        Some("type")
    } else if upper == "TRUE" || upper == "FALSE" {
        Some("boolean")
    } else if called {
        Some("function")
    } else {
        None
    }
}

fn is_word(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_'
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

#[cfg(test)]
mod tests {
    use super::{Lang, highlights};

    /// The highlighted pieces of `text` with their names.
    fn pieces(lang: Lang, text: &str) -> Vec<(&str, &'static str)> {
        highlights(lang, text)
            .into_iter()
            .map(|(range, name)| (&text[range], name))
            .collect()
    }

    #[test]
    fn scl() {
        let cases: &[(&str, &[(&str, &str)])] = &[
            (
                "IF a.b THEN x := FC10(IN := W#16#FF, N := 16#1F); END_IF;",
                &[
                    ("IF", "keyword"),
                    ("THEN", "keyword"),
                    ("FC10", "function"),
                    ("W#16#FF", "number"),
                    ("16#1F", "number"),
                    ("END_IF", "keyword"),
                ],
            ),
            (
                "{S:='y'} t : TIME := T#1S_5MS; // note\nr := 1.5E-3; (* a (* n *)\nb *) s := 'it$'s';",
                &[
                    ("{S:='y'}", "attribute"),
                    ("TIME", "type"),
                    ("T#1S_5MS", "number"),
                    ("// note", "comment"),
                    ("1.5E-3", "number"),
                    ("(* a (* n *)\nb *)", "comment"),
                    ("'it$'s'", "string"),
                ],
            ),
            (
                "b := TRUE AND \"Motor\".on;",
                &[
                    ("TRUE", "boolean"),
                    ("AND", "keyword"),
                    ("\"Motor\"", "string.special"),
                ],
            ),
        ];
        for (text, expected) in cases {
            assert_eq!(pieces(Lang::Scl, text), *expected, "{text}");
        }
    }

    #[test]
    fn stl() {
        let cases: &[(&str, &[(&str, &str)])] = &[
            (
                "NETWORK\nTITLE = start",
                &[("NETWORK", "keyword"), ("TITLE", "keyword")],
            ),
            (
                "      L     DW#16#10020028\n      T     LD    12",
                &[
                    ("L", "keyword"),
                    ("DW#16#10020028", "number"),
                    ("T", "keyword"),
                    ("12", "number"),
                ],
            ),
            (
                "M001: A     #STAT0 // go\n      = L 222.2\n      +D",
                &[
                    ("M001:", "label"),
                    ("A", "keyword"),
                    ("#STAT0", "variable"),
                    ("// go", "comment"),
                    ("=", "keyword"),
                    ("222.2", "number"),
                    ("+D", "keyword"),
                ],
            ),
            (
                "      L     L#-1\n      JCN   M001",
                &[("L", "keyword"), ("L#-1", "number"), ("JCN", "keyword")],
            ),
        ];
        for (text, expected) in cases {
            assert_eq!(pieces(Lang::Stl, text), *expected, "{text}");
        }
    }
}
