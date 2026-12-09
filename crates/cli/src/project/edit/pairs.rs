//! The pairs a source must close (`IF` … `END_IF`, `VAR_INPUT` … `END_VAR`,
//! brackets): a check of an edited source before it is kept, as the
//! declaration reader takes its lines one by one and would let a misspelt
//! `END_VAR` pass as part of a declaration. STEP 7 compiles the source in the
//! import and is the real check; this one catches a typo before the VM.

use sclbench_awl::{Comments, Kind, lexemes};

/// A keyword that opens a pair, and the keyword closing it.
const PAIRS: [(&str, &str); 17] = [
    ("VAR", "END_VAR"),
    ("VAR_INPUT", "END_VAR"),
    ("VAR_OUTPUT", "END_VAR"),
    ("VAR_IN_OUT", "END_VAR"),
    ("VAR_TEMP", "END_VAR"),
    ("CONST", "END_CONST"),
    ("LABEL", "END_LABEL"),
    ("STRUCT", "END_STRUCT"),
    ("IF", "END_IF"),
    ("CASE", "END_CASE"),
    ("FOR", "END_FOR"),
    ("WHILE", "END_WHILE"),
    ("REPEAT", "END_REPEAT"),
    ("FUNCTION", "END_FUNCTION"),
    ("FUNCTION_BLOCK", "END_FUNCTION_BLOCK"),
    ("ORGANIZATION_BLOCK", "END_ORGANIZATION_BLOCK"),
    ("DATA_BLOCK", "END_DATA_BLOCK"),
];

/// The pairs of a DB or UDT source (AWL): its member names are no SCL
/// identifiers and may spell an SCL keyword (`Type`, `Case`).
const DATA_PAIRS: [&str; 3] = ["STRUCT", "DATA_BLOCK", "TYPE"];

/// The words opening a block, which stand in nothing.
const UNITS: [&str; 5] = [
    "FUNCTION",
    "FUNCTION_BLOCK",
    "ORGANIZATION_BLOCK",
    "DATA_BLOCK",
    "TYPE",
];

/// A declaration section, which stands in the block itself.
fn is_section(word: &str) -> bool {
    word.starts_with("VAR") && PAIRS.iter().any(|(o, _)| *o == word)
        || word == "CONST"
        || word == "LABEL"
}

/// One word or bracket of the source, with its line.
#[derive(Debug, PartialEq)]
struct Token<'a> {
    text: &'a str,
    line: usize,
    /// The character after it, blanks skipped (a declaration's `:`).
    next: Option<char>,
    /// The character before it (a member's `.`, a local's `#`).
    before: Option<char>,
}

/// Words and brackets outside comments (`//`, `(* *)`), pragmas and
/// attributes (`{ }`), strings and symbols, as the one lexer of STEP 7
/// sources reads them (`$` escaping in a string, a break `$>` .. `$<` over
/// lines with comments of its own).
fn tokens(text: &str) -> Vec<Token<'_>> {
    let mut out = Vec::new();
    let mut line = 1;
    for lexeme in lexemes(text.as_bytes(), Comments::All) {
        // a lexeme ends on a character's boundary: an ASCII delimiter, or a
        // whole UTF-8 character
        let (start, end) = (lexeme.start, lexeme.end);
        let kept = match lexeme.kind {
            Kind::Word => true,
            Kind::Punct => matches!(&text[start..end], "(" | ")" | "[" | "]"),
            _ => false,
        };
        if kept {
            out.push(Token {
                text: &text[start..end],
                line,
                next: text[end..].chars().find(|c| !c.is_whitespace()),
                before: text[..start].chars().next_back(),
            });
        }
        line += text[start..end].matches('\n').count();
    }
    out
}

/// The first pair `text` leaves open or closes wrongly, as a refusal.
/// `code`: an SCL source (every pair); else a DB or UDT source.
pub fn check(text: &str, code: bool) -> Result<(), String> {
    let closer = |word: &str| -> Option<&'static str> {
        match code {
            true => PAIRS.iter().find(|(o, _)| *o == word).map(|(_, c)| *c),
            false if word == "TYPE" => Some("END_TYPE"),
            false => (PAIRS.iter())
                .find(|(o, _)| *o == word && DATA_PAIRS.contains(o))
                .map(|(_, c)| *c),
        }
    };
    let closes = |word: &str| {
        PAIRS.iter().any(|(_, c)| *c == word)
            && (code || ["END_STRUCT", "END_DATA_BLOCK"].contains(&word))
            || (!code && word == "END_TYPE")
    };
    // (opener, the closer it waits for, line)
    let mut open: Vec<(String, &str, usize)> = Vec::new();
    for token in tokens(text) {
        // a declared name, a member, a local of STL: no keyword
        let word_token = !matches!(token.text, "(" | ")" | "[" | "]");
        if word_token && (token.next == Some(':') || matches!(token.before, Some('.' | '#'))) {
            continue;
        }
        let word = token.text.to_ascii_uppercase();
        let bracket = match word.as_str() {
            "(" => Some(")"),
            "[" => Some("]"),
            _ => None,
        };
        let section = is_section(&word) || word == "BEGIN";
        if section || UNITS.contains(&word.as_str()) {
            // a section stands in the block itself, a block in nothing
            let fits = match open.last() {
                Some((top, ..)) => section && UNITS.contains(&top.as_str()),
                None => !section,
            };
            if let (false, Some((top, end, at))) = (fits, open.last()) {
                return Err(format!(
                    "line {}: {word} where {top} of line {at} is still open (its {end})",
                    token.line
                ));
            }
        }
        if let Some(end) = bracket.or_else(|| closer(&word)) {
            open.push((word, end, token.line));
        } else if closes(&word) || word == ")" || word == "]" {
            match open.pop() {
                Some((_, end, _)) if end == word => {}
                Some((opener, end, at)) => {
                    return Err(format!(
                        "line {}: {word} where {opener} of line {at} is still open (its {end})",
                        token.line
                    ));
                }
                None => return Err(format!("line {}: {word} closes nothing", token.line)),
            }
        }
    }
    match open.pop() {
        None => Ok(()),
        Some((opener, end, at)) => Err(format!("line {at}: {opener} has no {end}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FB: &str = "{Scl_OptimizeObjectCode:='y'}\nFUNCTION_BLOCK \"Pump\"\nVAR_INPUT\n  Req : BOOL; // run IF\nEND_VAR\nVAR\n  Limit : REAL;\n  Tab : ARRAY[1..3] OF STRUCT a : INT; END_STRUCT;\nEND_VAR\nBEGIN\n  (* IF without END *)\n  IF Req THEN\n    Limit := \"Lim\".IF + 1.0e+01;\n  ELSIF NOT Req THEN\n    Tab[1].a := WORD_TO_INT(16#FF);\n  END_IF;\n  CASE Tab[2].a OF\n    1: Limit := 0.0;\n  END_CASE;\n  FOR i := 1 TO 3 DO\n    REPEAT\n      Limit := Limit;\n    UNTIL TRUE END_REPEAT;\n  END_FOR;\n  s := 'it$'s END_IF';\nEND_FUNCTION_BLOCK\n";
    const DB: &str = "DATA_BLOCK DB 5\nTITLE =\n  STRUCT\n   Type : INT ;\n   Case : ARRAY [1 .. 2] OF STRUCT\n     If : INT ;\n   END_STRUCT ;\n  END_STRUCT ;\nBEGIN\n   Type := 1;\n   Case[1].If := 2;\n   Case[2] := W#16#0;\nEND_DATA_BLOCK\n";
    const UDT: &str = "TYPE UDT 3\n  STRUCT\n   A : INT ;\n  END_STRUCT ;\nEND_TYPE\n";

    #[test]
    fn closed_sources_pass() {
        assert_eq!(check(FB, true), Ok(()));
        assert_eq!(check(DB, false), Ok(()));
        assert_eq!(check(UDT, false), Ok(()));
    }

    /// A string as the lexer reads it: `$'` inside, a break over lines
    /// whose comment holds a quote and a keyword.
    #[test]
    fn a_keyword_in_a_string_is_no_keyword() {
        let unit = |body: &str| {
            format!(
                "FUNCTION FC1 : VOID\nVAR_TEMP\n  s : STRING;\nEND_VAR\nBEGIN\n{body}\nEND_FUNCTION\n"
            )
        };
        // the body, the answer
        let cases = [
            ("  s := 'it$'s END_IF';", Ok(())),
            ("  s := 'IF $'(';", Ok(())),
            ("  s := 'a$>\n  // it's END_IF (\n  $<b';", Ok(())),
            ("  s := 'a$>\n  (* don't IF *)\n  $<b';", Ok(())),
            (
                "  s := 'a$>\n  // it's\n  $<b';\n  END_IF;",
                Err(
                    "line 9: END_IF where FUNCTION of line 1 is still open (its END_FUNCTION)"
                        .to_owned(),
                ),
            ),
        ];
        for (body, want) in cases {
            assert_eq!(check(&unit(body), true), want, "{body}");
        }
    }

    #[test]
    fn an_open_or_crossed_pair_is_refused() {
        // the source, whether SCL, the refusal
        let cases = [
            (
                FB.replacen("END_VAR", "END_VARX", 1),
                true,
                "line 6: VAR where VAR_INPUT of line 3 is still open (its END_VAR)",
            ),
            (
                FB.replacen("END_IF;", ";", 1),
                true,
                "line 26: END_FUNCTION_BLOCK where IF of line 12 is still open (its END_IF)",
            ),
            (
                FB.replacen("END_CASE;", "", 1),
                true,
                "line 26: END_FUNCTION_BLOCK where CASE of line 17 is still open (its END_CASE)",
            ),
            (
                FB.replacen("WORD_TO_INT(16#FF)", "WORD_TO_INT(16#FF", 1),
                true,
                "line 16: END_IF where ( of line 15 is still open (its ))",
            ),
            (
                FB.replacen("Tab[2]", "Tab[2", 1),
                true,
                "line 19: END_CASE where [ of line 17 is still open (its ])",
            ),
            (
                FB.replacen("END_FUNCTION_BLOCK", "", 1),
                true,
                "line 2: FUNCTION_BLOCK has no END_FUNCTION_BLOCK",
            ),
            (
                format!("{FB}END_IF;\n"),
                true,
                "line 27: END_IF closes nothing",
            ),
            (
                DB.replacen("   END_STRUCT ;\n", "", 1),
                false,
                "line 8: BEGIN where STRUCT of line 3 is still open (its END_STRUCT)",
            ),
            (
                UDT.replacen("END_STRUCT", "END_STRUC", 1),
                false,
                "line 5: END_TYPE where STRUCT of line 2 is still open (its END_STRUCT)",
            ),
        ];
        for (text, code, refusal) in &cases {
            let why = check(text, *code).unwrap_err();
            assert_eq!(&why, refusal);
        }
    }
}
