//! Lines as STEP 7 imports them: a source with a line of 255 characters
//! or more compiles to no block, without an error (the oracle's `blocks=0`
//! runs; `tools/scl_lint.py`), so a longer line is broken.

/// The longest line written, as the round tools write theirs
/// (`tools/mkpack.py`), well below the limit.
const WIDTH: usize = 200;

/// `text` with CRLF line ends and no line longer than [`WIDTH`] where a
/// break is possible.
pub(super) fn crlf(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + text.len() / 32);
    let mut open = Open::default();
    for line in text.lines() {
        // a title is free text: what it seems to open stays on its line
        let carried = (open.depth == 0 && is_title(line)).then_some(open);
        for piece in wrapped(line, &mut open) {
            out.push_str(&piece);
            out.push_str("\r\n");
        }
        open = carried.unwrap_or(open);
    }
    out
}

/// What a line leaves open for the next one.
#[derive(Debug, Clone, Copy, Default)]
struct Open {
    /// The levels of `(* *)` comment.
    depth: usize,
    /// A string interrupted by `$>`: blanks and comments up to the `$<`
    /// that goes on with it (SCL V5.3, "Interrupting a String"). Anything
    /// else there means the `$>` interrupted none.
    broken: bool,
}

/// Where in a line its reader stands.
#[derive(Debug, Default)]
struct Scan {
    quote: Option<char>,
    /// After a `//`, in a `(* *)` comment or not.
    comment: bool,
    /// The next character is the second of a pair already read.
    escaped: bool,
}

impl Scan {
    /// Takes `c`, followed by `next`. In a string `$` escapes the next
    /// character, as in `sclbench_decl`'s lexer: `$'` does not close it.
    /// `(* *)` comments are read as that lexer reads them: they nest, no
    /// quote opens in one, and `//` hides the rest of the line.
    fn read(&mut self, c: char, next: Option<char>, open: &mut Open) {
        if self.escaped {
            self.escaped = false;
        } else if self.comment {
        } else if open.depth > 0 {
            match (c, next) {
                ('*', Some(')')) => {
                    open.depth -= 1;
                    self.escaped = true;
                }
                // its `*` is not read again: inside a comment `(*)` opens a
                // level (oracle lq46a)
                ('(', Some('*')) => {
                    open.depth += 1;
                    self.escaped = true;
                }
                ('/', Some('/')) => self.comment = true,
                _ => {}
            }
        } else {
            self.read_code(c, next, open);
        }
    }

    /// [`Scan::read`] outside comments.
    fn read_code(&mut self, c: char, next: Option<char>, open: &mut Open) {
        match self.quote {
            Some('\'') if c == '$' => {
                self.escaped = true;
                if next == Some('>') {
                    (self.quote, open.broken) = (None, true);
                }
            }
            Some(q) if c == q => self.quote = None,
            Some(_) => {}
            None if c == '/' && next == Some('/') => self.comment = true,
            None if c == '(' && next == Some('*') => open.depth = 1,
            None if open.broken && c == '$' && next == Some('<') => {
                (self.quote, self.escaped, open.broken) = (Some('\''), true, false);
            }
            None => {
                open.broken &= c.is_whitespace();
                if c == '\'' || c == '"' {
                    self.quote = Some(c);
                }
            }
        }
    }
}

/// `line` broken at spaces outside quotes into pieces of at most
/// [`WIDTH`] characters, each further piece indented four more than the
/// line. A break inside a `//` comment starts the next piece with `//`
/// again, as the comment would otherwise end at the break. `open` says what the line starts in, and then what it ends in.
fn wrapped(line: &str, open: &mut Open) -> Vec<String> {
    let chars: Vec<char> = line.chars().collect();
    let indent = " ".repeat(chars.iter().take_while(|&&c| c == ' ').count() + 4);
    let mut pieces = Vec::new();
    let mut lead = String::new();
    let mut start = 0;
    let mut text_seen = false;
    // the last space a piece may end before, and whether it is in the comment
    let mut last: Option<(usize, bool)> = None;
    let mut scan = Scan::default();
    for (i, &c) in chars.iter().enumerate() {
        scan.read(c, chars.get(i + 1).copied(), open);
        if c == ' ' && scan.quote.is_none() && text_seen {
            last = Some((i, scan.comment));
        }
        text_seen |= c != ' ';
        if lead.chars().count() + i - start >= WIDTH
            && let Some((at, in_comment)) = last
        {
            pieces.push(format!(
                "{lead}{}",
                chars[start..at].iter().collect::<String>()
            ));
            start = at + 1;
            last = None;
            lead = match in_comment {
                true => format!("{indent}// "),
                false => indent.clone(),
            };
        }
    }
    pieces.push(format!(
        "{lead}{}",
        chars[start..].iter().collect::<String>()
    ));
    pieces
}

fn is_title(line: &str) -> bool {
    line.trim_start()
        .strip_prefix("TITLE")
        .is_some_and(|rest| rest.trim_start().starts_with('='))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_line_breaks_outside_quotes() {
        let words = vec!["speed"; 60].join(" + ");
        let line = format!("  x := {words} + LEN(S := 'a b c d e f g h') ; // {words}");
        let pieces = wrapped(&line, &mut Open::default());
        assert!(pieces.len() > 2, "{pieces:?}");
        assert!(
            pieces.iter().all(|p| p.chars().count() <= WIDTH),
            "{pieces:?}"
        );
        assert!(pieces.iter().any(|p| p.contains("'a b c d e f g h'")));
        assert!(pieces[1..].iter().all(|p| p.starts_with("      ")));
        // what follows the comment's first break is a comment again
        let at = pieces
            .iter()
            .position(|p| p.contains("//"))
            .expect("comment");
        assert!(
            pieces[at + 1..]
                .iter()
                .all(|p| p.trim_start().starts_with("// "))
        );
        let words_of = |s: &str| {
            s.replace("//", " ")
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
        };
        assert_eq!(words_of(&pieces.join(" ")), words_of(&line));
    }

    #[test]
    fn a_literal_is_never_broken() {
        // spaces after `$'`, `$$` and inside a symbol are not break points
        let literals = [
            "'it$'s a b c d e f g h'",
            "'$$ $' a b c d e f g h'",
            "\"a $ b c d e f g h\"",
        ];
        // each padding puts the width's end elsewhere around the literal
        for (literal, pad) in literals
            .iter()
            .flat_map(|l| (170..215).map(move |p| (l, p)))
        {
            let line = format!("{} := {literal} + tail ;", "x".repeat(pad));
            let pieces = wrapped(&line, &mut Open::default());
            assert!(
                pieces.iter().any(|p| p.contains(literal)),
                "{pad} {pieces:?}"
            );
        }
    }

    #[test]
    fn a_block_comment_holds_no_quote_and_no_line_comment() {
        let words = vec!["speed"; 60].join(" + ");
        // (the text before the long sum, whether the sum is a comment)
        let cases = [
            ("x := (* it's *) ", false),
            ("x := (* say \"no *) ", false),
            ("(* the pump's\n   speed *) x := ", false),
            ("x := (* a (* it's *) b' *) ", false),
            ("(* a (*\n *) it's\n *) x := ", false),
            ("(*\n // *)\n *) x := ", false),
            // lq46a: inside a comment `(*)` opens a level, so its quote
            // opens no string
            ("(* a (*) b *) c' *) x := ", false),
            // `//` in a comment hides its `*)`: the rest of the line stays
            // hidden after a break
            ("x := (* see // *) ", true),
            ("(*\n // *) x := ", true),
            // a title is free text: its `(*` opens nothing
            ("TITLE = pump (*2\n// ", true),
        ];
        for (before, comment) in cases {
            let out = crlf(&format!("{before}{words} ;"));
            assert!(out.lines().all(|l| l.len() <= WIDTH), "{before:?} {out}");
            let last = out.lines().last().expect("a line");
            assert_eq!(
                last.trim_start().starts_with("//"),
                comment,
                "{before:?} {out}"
            );
        }
    }

    #[test]
    fn a_string_broken_over_lines_goes_on_where_it_resumes() {
        let literal = "'c d e f g h i j'";
        // (the lines before the literal, up to its padding)
        let cases = [
            "s := 'MOTOR- $>\n$< ctl' + ",
            "s := 'a $>\n  // it's\n  (* the pump's\n *) $< b' + ",
            "s := 'a$> $<b $>\n$<' + ",
        ];
        for (before, pad) in cases.iter().flat_map(|b| (150..196).map(move |p| (b, p))) {
            let out = crlf(&format!("{before}{} + {literal} + tail ;", "x".repeat(pad)));
            assert!(out.contains(literal), "{before:?} {pad} {out}");
            assert!(
                out.lines().all(|l| l.len() <= WIDTH),
                "{before:?} {pad} {out}"
            );
        }
        // the string before its `$>` is not broken, what is between is
        let broken = format!("'{} $>", "a ".repeat(105));
        assert_eq!(
            wrapped(&format!("s := {broken}"), &mut Open::default())[1].trim_start(),
            broken
        );
    }

    #[test]
    fn a_short_line_stays_and_ends_crlf() {
        assert_eq!(crlf("A\n  B := 1;\n"), "A\r\n  B := 1;\r\n");
        assert_eq!(wrapped("x", &mut Open::default()), ["x"]);
    }
}
