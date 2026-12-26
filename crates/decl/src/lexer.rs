//! The one lexer of STEP 7 text sources, over bytes (a source may be in any
//! code page): blanks, comments, `{…}` pragmas, `'…'` strings, `"…"` quoted
//! symbols, words, numbers and single characters.
//!
//! A prefixed constant (`16#FF`, `L#5`, `T#1S`, `P#M10.0`) is not one lexeme
//! but its words, `#`s and characters: no reader takes it whole, and the name
//! comparison of a view sees `#STAT5` and the address after `P#` by them.

/// What a lexeme is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A run of ASCII white space, newlines included.
    Space,
    /// `//` up to the newline, which is not of it.
    LineComment,
    /// `(* … *)` with the comments nested in it, or to the end when it does
    /// not close.
    BlockComment,
    /// `{ … }`, a block's or a variable's attributes.
    Pragma,
    /// `'…'`.
    String,
    /// `"…"`, a symbol.
    Symbol,
    /// Letters, digits and `_`, the first not a digit.
    Word,
    /// Letters, digits and `_`, the first a digit.
    Number,
    /// Any other character, whole when it is UTF-8.
    Punct,
}

/// A lexeme: its kind and where it ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Lexeme {
    pub kind: Kind,
    pub start: usize,
    pub end: usize,
}

/// Which comments a reader sees; what it does not see is plain characters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Comments {
    None,
    /// `//` only.
    Line,
    /// `//`, `(* *)` and the `{ }` pragmas: a whole source file.
    All,
}

/// The lexeme at `start`, which must be inside `text`. A quoted literal
/// that does not close runs to the end.
pub fn lexeme_at(text: &[u8], start: usize, comments: Comments) -> Lexeme {
    let rest = &text[start..];
    let all = comments == Comments::All;
    let (kind, len) = match rest[0] {
        c if c.is_ascii_whitespace() => (Kind::Space, run(rest, |b| b.is_ascii_whitespace())),
        b'/' if comments != Comments::None && rest.starts_with(b"//") => {
            (Kind::LineComment, run(rest, |b| b != b'\n'))
        }
        b'(' if all && rest.starts_with(b"(*") => (Kind::BlockComment, block_comment(rest, 0).0),
        b'{' if all => (Kind::Pragma, closed_by(rest, b'}')),
        b'\'' => (Kind::String, string(rest)),
        b'"' => (Kind::Symbol, closed_by(rest, b'"')),
        c if is_word(c) => {
            let kind = match c.is_ascii_digit() {
                true => Kind::Number,
                false => Kind::Word,
            };
            (kind, run(rest, is_word))
        }
        c => {
            let tail = match c {
                0xC0.. => run(&rest[1..], |b| (0x80..0xC0).contains(&b)),
                _ => 0,
            };
            (Kind::Punct, 1 + tail)
        }
    };
    Lexeme {
        kind,
        start,
        end: start + len,
    }
}

/// The lexemes of `text`, one after the other with nothing left out.
pub fn lexemes(text: &[u8], comments: Comments) -> impl Iterator<Item = Lexeme> + '_ {
    let mut at = 0;
    std::iter::from_fn(move || {
        let lexeme = (at < text.len()).then(|| lexeme_at(text, at, comments))?;
        at = lexeme.end;
        Some(lexeme)
    })
}

fn is_word(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

/// The length of the start of `rest` whose bytes `takes`.
fn run(rest: &[u8], takes: impl Fn(u8) -> bool) -> usize {
    rest.iter().position(|b| !takes(*b)).unwrap_or(rest.len())
}

/// The length of what `rest` opens with its first byte and `close` ends.
fn closed_by(rest: &[u8], close: u8) -> usize {
    let end = rest.iter().skip(1).position(|b| *b == close);
    end.map_or(rest.len(), |e| e + 2)
}

/// Reads `rest` as `(* *)` comment, `depth` levels of it open before: how
/// far the comment goes, and the levels still open there (0: it closed).
/// With `depth` 0, `rest` must start with the `(*` that opens it.
///
/// S7-SCL with "Permit nested comments", its default (oracle lq45a): `(*`
/// opens a level and `*)` closes one; `//` hides the rest of its line, a
/// `*)` there included; a quote means nothing. The `*` of the `(*` opening
/// the comment may begin the `*)` closing it, that of one inside may not:
/// `(*)` is a whole comment, and inside one it opens a level (oracle lq46a:
/// `(*) x := 1; *)` "Too many closing comment brackets", `(* a (*) b *)
/// x := 1;` "end of the source file ... before the comment end").
pub(crate) fn block_comment(rest: &[u8], mut depth: usize) -> (usize, usize) {
    let mut at = 0;
    while at < rest.len() {
        at += match &rest[at..] {
            [b'(', b'*', ..] => {
                depth += 1;
                if depth == 1 { 1 } else { 2 }
            }
            [b'*', b')', ..] => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return (at + 2, 0);
                }
                2
            }
            hidden @ [b'/', b'/', ..] => run(hidden, |b| b != b'\n'),
            _ => 1,
        };
    }
    (rest.len(), depth)
}

/// The length of the `'…'` string `rest` opens, in SCL and STL alike: `$`
/// escapes the next character (`$'`, `$$`, `$L`, the first digit of `$hh`),
/// and what stands between `$>` and `$<` is a break of the string over
/// lines, its comments with quotes of their own. `''` is two strings.
fn string(rest: &[u8]) -> usize {
    let mut at = 1;
    while at < rest.len() {
        at += match &rest[at..] {
            [b'\'', ..] => return at + 1,
            [b'$', b'>', broken @ ..] => {
                let resume = broken.windows(2).position(|w| w == b"$<");
                2 + resume.map_or(0, |e| e + 2)
            }
            [b'$', ..] => 2,
            _ => 1,
        };
    }
    rest.len()
}

#[cfg(test)]
mod tests {
    use super::{Comments, Kind, lexemes};

    fn read(text: &str, comments: Comments) -> Vec<(Kind, &str)> {
        lexemes(text.as_bytes(), comments)
            .filter(|l| l.kind != Kind::Space)
            .map(|l| (l.kind, &text[l.start..l.end]))
            .collect()
    }

    #[test]
    fn each_construct_of_a_source_is_one_lexeme() {
        use Kind::{BlockComment, LineComment, Number, Pragma, Punct, String, Symbol, Word};
        let cases: &[(&str, &[(Kind, &str)])] = &[
            (
                "a // b\nc",
                &[(Word, "a"), (LineComment, "// b"), (Word, "c")],
            ),
            ("// b\r\n", &[(LineComment, "// b\r")]),
            ("(* a\n*)x", &[(BlockComment, "(* a\n*)"), (Word, "x")]),
            ("(*)x", &[(BlockComment, "(*)"), (Word, "x")]),
            ("(* open", &[(BlockComment, "(* open")]),
            ("{ a := 'b' }", &[(Pragma, "{ a := 'b' }")]),
            ("'a//b' \"c d\"", &[(String, "'a//b'"), (Symbol, "\"c d\"")]),
            ("'a''b'", &[(String, "'a'"), (String, "'b'")]),
            ("'open", &[(String, "'open")]),
            ("\"open", &[(Symbol, "\"open")]),
            ("_a1 1a", &[(Word, "_a1"), (Number, "1a")]),
            (
                "W#16#1F",
                &[
                    (Word, "W"),
                    (Punct, "#"),
                    (Number, "16"),
                    (Punct, "#"),
                    (Number, "1F"),
                ],
            ),
            (
                "P#M10.0",
                &[
                    (Word, "P"),
                    (Punct, "#"),
                    (Word, "M10"),
                    (Punct, "."),
                    (Number, "0"),
                ],
            ),
            (
                ":=é;",
                &[(Punct, ":"), (Punct, "="), (Punct, "é"), (Punct, ";")],
            ),
        ];
        for (text, want) in cases {
            assert_eq!(read(text, Comments::All), *want, "{text:?}");
        }
    }

    /// A text, the comments seen in it, and its lexemes.
    type Case<'a> = (&'a str, Comments, &'a [(Kind, &'a str)]);

    #[test]
    fn the_comments_a_reader_does_not_see_are_characters() {
        use Kind::{LineComment, Punct, Word};
        let cases: &[Case] = &[
            ("//", Comments::None, &[(Punct, "/"), (Punct, "/")]),
            ("{x", Comments::Line, &[(Punct, "{"), (Word, "x")]),
            (
                "(*//",
                Comments::Line,
                &[(Punct, "("), (Punct, "*"), (LineComment, "//")],
            ),
        ];
        for &(text, comments, want) in cases {
            assert_eq!(read(text, comments), want, "{text:?} {comments:?}");
        }
    }

    #[test]
    fn a_dollar_escapes_in_a_string_only() {
        use Kind::{String, Symbol, Word};
        let cases: &[(&str, &[(Kind, &str)])] = &[
            ("'it$'s'x", &[(String, "'it$'s'"), (Word, "x")]),
            ("'$$'x", &[(String, "'$$'"), (Word, "x")]),
            ("'$L$0D$''", &[(String, "'$L$0D$''")]),
            ("'a$", &[(String, "'a$")]),
            (
                "'a$> (* ' *)\n$<b'x",
                &[(String, "'a$> (* ' *)\n$<b'"), (Word, "x")],
            ),
            ("'a$>'x", &[(String, "'a$>'"), (Word, "x")]),
            ("\"a$\"x", &[(Symbol, "\"a$\""), (Word, "x")]),
        ];
        for (text, want) in cases {
            assert_eq!(read(text, Comments::All), *want, "{text:?}");
        }
    }

    /// The rows of oracle run lq45a, and the same rule over lines.
    #[test]
    fn block_comments_nest_as_s7_scl_reads_them() {
        use Kind::{BlockComment, LineComment, Punct, String, Word};
        let cases: &[(&str, &[(Kind, &str)])] = &[
            (
                "(* outer (* inner *) still comment *)x",
                &[
                    (BlockComment, "(* outer (* inner *) still comment *)"),
                    (Word, "x"),
                ],
            ),
            (
                "(* 'a *) b' *)",
                &[(BlockComment, "(* 'a *)"), (Word, "b"), (String, "' *)")],
            ),
            ("(* // *)\nx", &[(BlockComment, "(* // *)\nx")]),
            (
                "// (*\nx // *)",
                &[(LineComment, "// (*"), (Word, "x"), (LineComment, "// *)")],
            ),
            ("'(* *)';", &[(String, "'(* *)'"), (Punct, ";")]),
            ("*)", &[(Punct, "*"), (Punct, ")")]),
            (
                "(* a (* b *) x := 2; // *)\ny",
                &[(BlockComment, "(* a (* b *) x := 2; // *)\ny")],
            ),
            (
                "(* a\n(* b\n*) c\n// *)\n*)d",
                &[(BlockComment, "(* a\n(* b\n*) c\n// *)\n*)"), (Word, "d")],
            ),
            // `//` hides a `(*` too
            (
                "(* // (*\n*)x",
                &[(BlockComment, "(* // (*\n*)"), (Word, "x")],
            ),
            ("(**)x", &[(BlockComment, "(**)"), (Word, "x")]),
            // lq46a: `(*)` is a whole comment, inside one it opens a level
            (
                "(*) x; *)",
                &[
                    (BlockComment, "(*)"),
                    (Word, "x"),
                    (Punct, ";"),
                    (Punct, "*"),
                    (Punct, ")"),
                ],
            ),
            ("(* a (*) b *) x;", &[(BlockComment, "(* a (*) b *) x;")]),
            (
                "(* a (**) b *)x",
                &[(BlockComment, "(* a (**) b *)"), (Word, "x")],
            ),
        ];
        for (text, want) in cases {
            assert_eq!(read(text, Comments::All), *want, "{text:?}");
        }
    }

    #[test]
    fn the_lexemes_cover_every_byte() {
        let text = b"a (* \xcf\xf0 *) '\xe8' \xc0\x80;\n{";
        let mut at = 0;
        for lexeme in lexemes(text, Comments::All) {
            assert!(lexeme.start == at && lexeme.end > at, "{lexeme:?}");
            at = lexeme.end;
        }
        assert_eq!(at, text.len());
    }
}
