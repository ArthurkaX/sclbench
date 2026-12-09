//! The declaration sections of a STEP 7 text, read line by line: the one
//! reading of `VAR_INPUT ... END_VAR`, `STRUCT ... END_STRUCT` and
//! `CONST ... END_CONST` behind awl's `parse_declarations` (sources a person
//! or STEP 7 writes) and mc7's `parse_interface_text` (the text STEP 7
//! stores beside a block). Fields stay raw bytes as written: a source may
//! be in any code page, and each reader takes what it needs from them.
//!
//! Members nest by the keywords, not by indentation: a member typed
//! `STRUCT` or `ARRAY [..] OF STRUCT` opens a member list that `END_STRUCT`
//! closes. A type goes on in the next line only by [`type_continues`].
//! What surrounds the sections (a block's header, `BEGIN`, a DB's values)
//! is the caller's: a line outside every section is returned as
//! [`Line::Outside`].

use crate::lexer::{Comments, Kind, block_comment, lexemes};
use crate::lexical::find_code;
use std::borrow::Cow;

/// A declaration as written: the name (quotes kept), the attribute block
/// after it, the type, the initial value and the comment, each trimmed.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Decl {
    pub name: Vec<u8>,
    pub ty: Vec<u8>,
    pub initial: Option<Vec<u8>>,
    pub comment: Option<Vec<u8>>,
    pub attributes: Vec<Vec<u8>>,
    pub children: Vec<Decl>,
}

/// A section: its keyword as written (`VAR_INPUT`, `CONST`, or `STRUCT`
/// for the bare STRUCT of a global DB or a UDT) and its declarations.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct DeclSection {
    pub name: Vec<u8>,
    pub declarations: Vec<Decl>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProblemKind {
    /// A line in a section that is no declaration.
    Unrecognized,
    /// A declaration without a name or a type, or with a type left incomplete.
    Malformed,
}

/// Where in a text: the caller's line number, and the column, the one-based
/// byte of the line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Position {
    pub line: usize,
    pub column: usize,
}

/// What keeps a line from being read, and where: the start of a line that is
/// no declaration, the colon of one lacking a name or a type, the type of one
/// left incomplete.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    pub kind: ProblemKind,
    pub at: Position,
    pub message: &'static str,
}

/// What became of a line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Line {
    /// A section keyword, a declaration, a comment, or a problem reported.
    Taken,
    /// Outside every section, and no keyword opening one.
    Outside,
}

/// A structure open at this point of the text.
enum Open {
    /// The members of the declaration at this index of the enclosing list
    /// follow: one typed `STRUCT` or `ARRAY [..] OF STRUCT`, or one typed by
    /// a UDT whose body follows it.
    Member(usize),
    /// A `STRUCT` that names nothing: the whole of a global DB or a UDT.
    Bare,
}

/// The `(* *)` comments of a text read line by line, blanked: a comment
/// may stand between any two parts of a line and go on over lines. They nest
/// as [`block_comment`] reads them.
#[derive(Debug, Default)]
pub struct BlockComments {
    /// The levels of comment open at the end of the last line.
    depth: usize,
}

impl BlockComments {
    /// `raw` with its `(* *)` comments, and the rest of one still open from
    /// the lines before, as blanks: the columns of what follows are kept.
    /// A `(*` after `//` is of the line's comment.
    pub fn blank<'a>(&mut self, raw: &'a [u8]) -> Cow<'a, [u8]> {
        let mut out = Cow::Borrowed(raw);
        let mut at = 0;
        if self.depth > 0 {
            (at, self.depth) = block_comment(raw, self.depth);
            out.to_mut()[..at].fill(b' ');
        }
        for lexeme in lexemes(&raw[at..], Comments::All) {
            let (start, end) = (at + lexeme.start, at + lexeme.end);
            match lexeme.kind {
                Kind::LineComment => break,
                Kind::BlockComment => {
                    // 0 unless it runs to the end of the line
                    self.depth = block_comment(&raw[start..end], 0).1;
                    out.to_mut()[start..end].fill(b' ');
                }
                _ => {}
            }
        }
        out
    }
}

/// The sections read so far.
#[derive(Default)]
pub struct Declarations {
    sections: Vec<DeclSection>,
    problems: Vec<Problem>,
    section: Option<usize>,
    stack: Vec<Open>,
    /// Where the type of the last declaration starts while it goes on in
    /// the next line (`type_continues`).
    continued: Option<Position>,
    comments: BlockComments,
    /// Where the `:=` of the last declaration stands while its initial
    /// value goes on in the next line (`value_continues`).
    value_continued: Option<Position>,
}

/// The code of a line: without the `//` comment (outside literals), blanks
/// and the NULs a stored text may end with.
pub fn code(raw: &[u8]) -> &[u8] {
    let line = raw.trim_ascii();
    without_nuls(find_code(line, b"//").map_or(line, |at| &line[..at]))
}

/// `text` trimmed, without the NULs a stored line ends with.
fn without_nuls(text: &[u8]) -> &[u8] {
    let end = text.iter().rposition(|b| *b != 0).map_or(0, |at| at + 1);
    text[..end].trim_ascii()
}

impl Declarations {
    pub fn new() -> Self {
        Self::default()
    }

    /// Reads one line, `raw` as it stands in the text (its comment is the
    /// declaration's), `line_no` the number problems are reported with.
    pub fn line(&mut self, line_no: usize, raw: &[u8]) -> Line {
        let raw = &self.comments.blank(raw);
        let line = code(raw);
        let upper = String::from_utf8_lossy(line).to_ascii_uppercase();
        let start = Position {
            line: line_no,
            column: raw.len() - raw.trim_ascii_start().len() + 1,
        };
        match upper.as_str() {
            _ if self.value_continued.is_some() && self.continue_value(line, raw, &upper) => {}
            _ if self.continued.is_some() && self.continue_type(line, raw, start) => {}
            _ if is_section_keyword(&upper) => self.start_section(line),
            "STRUCT" | "STRUCT;" => self.open_struct(),
            _ if is_end_struct(line) => self.close_struct(),
            "END_VAR" | "END_CONST" => self.section = None,
            _ if self.section.is_none() => return Line::Outside,
            _ if is_trivia(line, &upper) => {}
            _ if self.in_const() && find_code(line, b":=").is_some() => self.constant(line, raw),
            _ if declaration_colon(line).is_some() => self.declaration(line, raw, start),
            _ => self.problem(
                ProblemKind::Unrecognized,
                start,
                "unrecognized declaration syntax",
            ),
        }
        Line::Taken
    }

    /// The declarations end here (`BEGIN`): what follows is no section's.
    pub fn end(&mut self) {
        self.unfinished();
        self.section = None;
    }

    /// The sections, a declaration of several names (`a, b : INT;`) made
    /// one of each, and the problems.
    pub fn finish(mut self) -> (Vec<DeclSection>, Vec<Problem>) {
        self.unfinished();
        let sections = (self.sections.into_iter())
            .map(|section| DeclSection {
                declarations: one_name_each(section.declarations),
                ..section
            })
            .collect();
        (sections, self.problems)
    }

    fn start_section(&mut self, line: &[u8]) {
        self.sections.push(DeclSection {
            name: line.to_vec(),
            declarations: Vec::new(),
        });
        self.section = Some(self.sections.len() - 1);
        self.stack.clear();
    }

    /// A `STRUCT` line: the whole of a global DB or a UDT outside a
    /// section, else the body of the UDT typing the member before it, as an
    /// upload writes it (`x : UDT 9;` or `y : ARRAY [1..2] OF UDT 9;`, then
    /// `STRUCT`), else a STRUCT naming nothing. A member whose body was read
    /// already takes no second one.
    fn open_struct(&mut self) {
        if self.section.is_none() {
            self.start_section(b"STRUCT");
            self.stack.push(Open::Bare);
            return;
        }
        let body_of = self.level().and_then(|level| {
            let index = level.len().checked_sub(1)?;
            let last = &level[index];
            (names_a_udt(&last.ty) && last.children.is_empty()).then_some(index)
        });
        self.stack.push(body_of.map_or(Open::Bare, Open::Member));
    }

    /// `END_STRUCT`; the one closing a bare STRUCT ends its section.
    fn close_struct(&mut self) {
        self.stack.pop();
        if self.stack.is_empty()
            && let Some(section) = self.section
            && self.sections[section].name == b"STRUCT"
        {
            self.section = None;
        }
    }

    /// The list the next declaration goes into.
    fn level(&mut self) -> Option<&mut Vec<Decl>> {
        let mut declarations = &mut self.sections[self.section?].declarations;
        for open in &self.stack {
            if let Open::Member(index) = open {
                declarations = &mut declarations[*index].children;
            }
        }
        Some(declarations)
    }

    /// `start` is where `line` starts in `raw`.
    fn declaration(&mut self, line: &[u8], raw: &[u8], start: Position) {
        let at = |offset: usize| Position {
            column: start.column + offset,
            ..start
        };
        let Some(pos) = declaration_colon(line) else {
            return;
        };
        let lhs = line[..pos].trim_ascii();
        let rhs = line[pos + 1..].trim_ascii();
        let (name, attributes) = match find_code(lhs, b"{") {
            Some(attr) => (lhs[..attr].trim_ascii(), vec![lhs[attr..].to_vec()]),
            None => (lhs, Vec::new()),
        };
        if names(name).iter().any(|name| name.is_empty()) || rhs.is_empty() {
            self.problem(
                ProblemKind::Malformed,
                at(pos),
                "declaration requires a name and type",
            );
            return;
        }
        let (ty, initial) = type_and_initial(rhs);
        let Some(level) = self.level() else {
            return;
        };
        let index = level.len();
        level.push(Decl {
            name: name.to_vec(),
            ty: ty.to_vec(),
            initial,
            comment: comment(raw),
            attributes,
            children: Vec::new(),
        });
        if opens_struct(ty) {
            self.stack.push(Open::Member(index));
        }
        let blanks = line[pos + 1..].len() - line[pos + 1..].trim_ascii_start().len();
        self.continued = type_continues(ty).then_some(at(pos + 1 + blanks));
        self.value_continued = value_continues(rhs).map(|assign| at(pos + 1 + blanks + assign));
    }

    /// The next line of an initial value left after a comma or after `:=`:
    /// more of the value, up to its `;`. A keyword ending a section or a
    /// STRUCT leaves the value incomplete, reported, and is read as usual.
    fn continue_value(&mut self, line: &[u8], raw: &[u8], upper: &str) -> bool {
        let ends = is_end_keyword(upper) || upper == "END_CONST" || is_section_keyword(upper);
        if ends {
            self.unfinished_value();
            return false;
        }
        if is_trivia(line, upper) {
            return true;
        }
        let Some(last) = self.level().and_then(|level| level.last_mut()) else {
            self.value_continued = None;
            return false;
        };
        let value = line.strip_suffix(b";").unwrap_or(line).trim_ascii();
        let initial = last.initial.get_or_insert_with(Vec::new);
        if !initial.is_empty() && !value.is_empty() {
            initial.push(b' ');
        }
        initial.extend_from_slice(value);
        if last.comment.is_none() {
            last.comment = comment(raw);
        }
        if !value_left_open(line) {
            self.value_continued = None;
        }
        true
    }

    /// A type still open where the declarations end is reported where it
    /// starts, an initial value at its `:=`.
    fn unfinished(&mut self) {
        if let Some(at) = self.continued.take() {
            self.problem(ProblemKind::Malformed, at, "declaration type is incomplete");
        }
        self.unfinished_value();
    }

    fn unfinished_value(&mut self) {
        if let Some(at) = self.value_continued.take() {
            self.problem(
                ProblemKind::Malformed,
                at,
                "declaration initial value is incomplete",
            );
        }
    }

    /// The next line of a declaration whose type continues: the rest of the
    /// type, the initial value and the comment, which STEP 7 writes on the
    /// line where the type ends. True when the line was taken; a line that
    /// cannot go on a type (a keyword ending a section or a STRUCT, a new
    /// declaration) leaves the type incomplete, reported, and is read as usual.
    fn continue_type(&mut self, line: &[u8], raw: &[u8], start: Position) -> bool {
        let upper = &String::from_utf8_lossy(line).to_ascii_uppercase();
        if is_trivia(line, upper) && !is_end_keyword(upper) {
            return true;
        }
        let colon = declaration_colon(line);
        let starts_declaration =
            colon.is_some_and(|at| find_code(line, b":=").is_none_or(|init| at < init));
        let goes_on = !starts_declaration
            && !is_end_keyword(upper)
            && upper != "END_CONST"
            && !is_section_keyword(upper);
        // `continued` is set right after a push, and only trivia came since
        let last = match self.level().filter(|_| goes_on) {
            Some(level) => level.len().checked_sub(1),
            None => {
                if let Some(at) = self.continued.take() {
                    self.problem(ProblemKind::Malformed, at, "declaration type is incomplete");
                }
                return false;
            }
        };
        let Some(index) = last else {
            self.continued = None;
            return false;
        };
        let Some(last) = self.level().map(|level| &mut level[index]) else {
            return false;
        };
        let (rest, initial) = type_and_initial(line);
        if !rest.is_empty() {
            last.ty.push(b' ');
            last.ty.extend_from_slice(rest);
        }
        if initial.is_some() {
            last.initial = initial;
        }
        if last.comment.is_none() {
            last.comment = comment(raw);
        }
        let (continues, opens) = (type_continues(&last.ty), opens_struct(&last.ty));
        if !continues {
            self.continued = None;
        }
        self.value_continued = value_continues(line).map(|assign| Position {
            column: start.column + assign,
            ..start
        });
        if opens {
            self.stack.push(Open::Member(index));
        }
        true
    }

    fn in_const(&self) -> bool {
        self.section
            .is_some_and(|s| self.sections[s].name.eq_ignore_ascii_case(b"CONST"))
    }

    /// `k := 5;` in `CONST ... END_CONST`: a constant has a value and no type.
    fn constant(&mut self, line: &[u8], raw: &[u8]) {
        let Some(section) = self.section else {
            return;
        };
        let (name, initial) = type_and_initial(line);
        self.sections[section].declarations.push(Decl {
            name: name.to_vec(),
            ty: Vec::new(),
            initial,
            comment: comment(raw),
            attributes: Vec::new(),
            children: Vec::new(),
        });
    }

    fn problem(&mut self, kind: ProblemKind, at: Position, message: &'static str) {
        self.problems.push(Problem { kind, at, message });
    }
}

/// The names a declaration's name part lists, split at the commas outside
/// quoted names: one for most.
fn names(name: &[u8]) -> Vec<&[u8]> {
    let commas = lexemes(name, Comments::None)
        .filter(|l| l.kind == Kind::Punct && name[l.start] == b',')
        .map(|l| l.start);
    let mut start = 0;
    let mut names = Vec::new();
    for comma in commas.chain([name.len()]) {
        names.push(name[start..comma].trim_ascii());
        start = comma + 1;
    }
    names
}

/// `list` with each declaration of several names made one of each, its
/// type, value, comment and members the same.
fn one_name_each(list: Vec<Decl>) -> Vec<Decl> {
    let mut out = Vec::with_capacity(list.len());
    for mut decl in list {
        decl.children = one_name_each(std::mem::take(&mut decl.children));
        let names = (names(&decl.name).into_iter())
            .map(<[u8]>::to_vec)
            .collect::<Vec<_>>();
        match names.len() {
            1 => out.push(decl),
            _ => out.extend(names.into_iter().map(|name| Decl {
                name,
                ..decl.clone()
            })),
        }
    }
    out
}

/// The comment of a line, after its `//` outside literals.
fn comment(raw: &[u8]) -> Option<Vec<u8>> {
    find_code(raw, b"//").map(|pos| without_nuls(raw[pos + 2..].trim_ascii()).to_vec())
}

/// The colon between a declaration's name and its type: not of `:=`, of an
/// attribute block, or inside a quoted name or a string.
fn declaration_colon(line: &[u8]) -> Option<usize> {
    let mut brace = false;
    let punct = lexemes(line, Comments::None).filter(|l| l.kind == Kind::Punct);
    punct.map(|l| l.start).find(|&i| {
        match line[i] {
            b'{' => brace = true,
            b'}' => brace = false,
            _ => {}
        }
        line[i] == b':'
            && !brace
            && line.get(i + 1) != Some(&b'=')
            && (i == 0 || line[i - 1] != b'=')
    })
}

fn is_trivia(line: &[u8], upper: &str) -> bool {
    line.is_empty() || line.starts_with(b"//") || line.starts_with(b"(*") || is_end_keyword(upper)
}

/// A line that closes a unit, a section or a STRUCT (`END_STRUCT ;`,
/// `END_DATA_BLOCK`). The whole first word must be the keyword: a member
/// may be named `End_of_cycle` too.
pub fn is_end_keyword(line: &str) -> bool {
    let word = line
        .split(|c: char| c.is_ascii_whitespace() || c == ';')
        .next()
        .unwrap_or_default();
    [
        "END_STRUCT",
        "END_VAR",
        "END_DATA_BLOCK",
        "END_FUNCTION",
        "END_FUNCTION_BLOCK",
        "END_ORGANIZATION_BLOCK",
        "END_TYPE",
    ]
    .iter()
    .any(|keyword| word.eq_ignore_ascii_case(keyword))
}

fn is_section_keyword(upper: &str) -> bool {
    matches!(
        upper,
        "VAR_INPUT" | "VAR_OUTPUT" | "VAR_IN_OUT" | "VAR_TEMP" | "VAR" | "CONST"
    )
}

fn is_end_struct(line: &[u8]) -> bool {
    line.strip_suffix(b";")
        .unwrap_or(line)
        .trim_ascii()
        .eq_ignore_ascii_case(b"END_STRUCT")
}

/// `STRUCT` or `ARRAY [..] OF STRUCT`: members follow.
fn opens_struct(ty: &[u8]) -> bool {
    let mut words = ty
        .split(u8::is_ascii_whitespace)
        .filter(|w| !w.is_empty())
        .rev();
    match (words.next(), words.next()) {
        (Some(last), None) => last.eq_ignore_ascii_case(b"STRUCT"),
        (Some(last), Some(of)) => {
            last.eq_ignore_ascii_case(b"STRUCT")
                && of.eq_ignore_ascii_case(b"OF")
                && array_rest(ty).is_some()
        }
        _ => false,
    }
}

/// Whether a declaration's type goes on in the next line: STEP 7 breaks a
/// long `ARRAY` after the bounds or after `OF` and writes the element type,
/// the initial value and the comment on the next line. The bounds close at
/// the first `]`; a later one is the element type's (`OF STRING [25 ]`).
pub fn type_continues(ty: &[u8]) -> bool {
    let Some(rest) = array_rest(ty) else {
        return false;
    };
    let Some(close) = rest.iter().position(|b| *b == b']') else {
        return true;
    };
    let after = rest[close + 1..].trim_ascii();
    after.is_empty() || after.eq_ignore_ascii_case(b"OF")
}

/// What follows the keyword of an `ARRAY` type; `None` for another type.
fn array_rest(ty: &[u8]) -> Option<&[u8]> {
    let (keyword, rest) = ty.split_at_checked(5)?;
    let word_ends = matches!(rest.first(), None | Some(b'[' | b' ' | b'\t'));
    (keyword.eq_ignore_ascii_case(b"ARRAY") && word_ends).then_some(rest)
}

/// Whether a type is a UDT, by number or by symbol, or an array of one.
/// Whether `ty` (an ARRAY's element type) names a UDT or a type by its
/// symbol: a stored text may write that type's body after the declaration.
pub fn names_a_udt(ty: &[u8]) -> bool {
    let element = array_rest(ty)
        .and_then(|rest| {
            let close = rest.iter().position(|b| *b == b']')?;
            let after = rest[close + 1..].trim_ascii_start();
            after
                .get(2..)
                .filter(|_| after[..2].eq_ignore_ascii_case(b"OF"))
        })
        .unwrap_or(ty)
        .trim_ascii();
    element.starts_with(b"\"") || (element.len() > 4 && element[..4].eq_ignore_ascii_case(b"UDT "))
}

/// The type and the initial value after `:=`, without the closing `;`.
/// Where the `:=` of `rhs` (a declaration's type part, or a line going on
/// with it) stands when its initial value goes on in the next line: the
/// value ends with a comma, or nothing follows the `:=`.
fn value_continues(rhs: &[u8]) -> Option<usize> {
    let assign = find_code(rhs, b":=")?;
    value_left_open(&rhs[assign + 2..]).then_some(assign)
}

/// True when `value`, the code of a line, leaves its initial value open:
/// empty, or ending with a comma.
fn value_left_open(value: &[u8]) -> bool {
    let value = value.trim_ascii();
    value.is_empty() || value.ends_with(b",")
}

fn type_and_initial(rhs: &[u8]) -> (&[u8], Option<Vec<u8>>) {
    if let Some(pos) = find_code(rhs, b":=") {
        let value = rhs[pos + 2..].trim_ascii();
        (
            rhs[..pos].trim_ascii(),
            Some(
                value
                    .strip_suffix(b";")
                    .unwrap_or(value)
                    .trim_ascii()
                    .to_vec(),
            ),
        )
    } else {
        (rhs.strip_suffix(b";").unwrap_or(rhs).trim_ascii(), None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The sections of `text`, one line each: the section, then
    /// `name {attributes} : type := initial // comment`, members indented
    /// under theirs; the problems; the lines read as outside every section.
    fn render(text: &str) -> (String, Vec<String>, Vec<usize>) {
        fn decls(out: &mut String, list: &[Decl], depth: usize) {
            let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
            for d in list {
                out.push_str(&" ".repeat(depth));
                out.push_str(&text(&d.name));
                for attribute in &d.attributes {
                    out.push_str(&format!(" {}", text(attribute)));
                }
                out.push_str(&format!(" : {}", text(&d.ty)));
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
        let mut lines = Declarations::new();
        let mut outside = Vec::new();
        for (index, raw) in text.as_bytes().split_inclusive(|b| *b == b'\n').enumerate() {
            if lines.line(index + 1, raw) == Line::Outside {
                outside.push(index + 1);
            }
        }
        let (sections, problems) = lines.finish();
        let mut out = String::new();
        for section in &sections {
            out.push_str(&format!("{}\n", String::from_utf8_lossy(&section.name)));
            decls(&mut out, &section.declarations, 1);
        }
        let problems = (problems.iter())
            .map(|p| format!("{}:{}: {}", p.at.line, p.at.column, p.message))
            .collect();
        (out, problems, outside)
    }

    /// The declarations ending (`BEGIN`) with a type or an initial value
    /// still open report it: what follows is no declaration's.
    #[test]
    fn what_is_open_at_the_end_is_reported() {
        let mut lines = Declarations::new();
        lines.line(1, b"VAR_TEMP");
        lines.line(2, b"  a : ARRAY [1..2 ] OF");
        lines.line(3, b"  b : INT := 1,");
        lines.end();
        assert_eq!(lines.line(4, b"  x := 1;"), Line::Outside);
        let (_, problems) = lines.finish();
        let problems: Vec<_> = (problems.iter())
            .map(|p| format!("{}:{}: {}", p.at.line, p.at.column, p.message))
            .collect();
        assert_eq!(
            problems,
            [
                "2:7: declaration type is incomplete",
                "3:11: declaration initial value is incomplete"
            ]
        );
    }

    /// The forms both readers met (r6decl's comparison): what each line
    /// becomes, whoever reads it.
    #[test]
    fn sections_read_by_keywords() {
        type Case<'a> = (&'a str, &'a str, &'a [&'a str], &'a [usize]);
        let cases: &[Case<'_>] = &[
            // a break after the bounds, and after OF with the initial value
            (
                "VAR\n  a : ARRAY  [1 .. 20 ]\n  OF INT ;\n  b : INT ;\nEND_VAR\n",
                "VAR\n a : ARRAY  [1 .. 20 ] OF INT\n b : INT\n",
                &[],
                &[],
            ),
            (
                "VAR\n  a : ARRAY  [1 .. 2 ] OF //bits\n  BOOL  := TRUE;\n  b : INT ;\nEND_VAR\n",
                "VAR\n a : ARRAY  [1 .. 2 ] OF BOOL := TRUE // bits\n b : INT\n",
                &[],
                &[],
            ),
            // nesting by the keywords, with no indentation or a missing END_STRUCT
            (
                "VAR\ns : STRUCT\nx : INT;\nEND_STRUCT;\nz : INT;\nEND_VAR\n",
                "VAR\n s : STRUCT\n  x : INT\n z : INT\n",
                &[],
                &[],
            ),
            (
                "VAR\n  s : STRUCT\n   x : INT ;\n  z : INT ;\nEND_VAR\n",
                "VAR\n s : STRUCT\n  x : INT\n  z : INT\n",
                &[],
                &[],
            ),
            (
                "VAR\n  a : ARRAY [1..2] OF  STRUCT\n   x : INT ;\n  END_STRUCT ;\n  b : INT ;\nEND_VAR\n",
                "VAR\n a : ARRAY [1..2] OF  STRUCT\n  x : INT\n b : INT\n",
                &[],
                &[],
            ),
            // the body of a UDT after the member typed by it; a bare STRUCT
            // after another type names nothing
            (
                "VAR\n  u : UDT 5\n  STRUCT\n   x : INT ;\n   y : BOOL ;\n  END_STRUCT ;\n  z : INT ;\nEND_VAR\n",
                "VAR\n u : UDT 5\n  x : INT\n  y : BOOL\n z : INT\n",
                &[],
                &[],
            ),
            (
                "VAR\n  s : STRUCT\n  a : INT ;\n  STRUCT\n   b : INT ;\n  END_STRUCT ;\n  c : INT ;\n  END_STRUCT ;\nEND_VAR\n",
                "VAR\n s : STRUCT\n  a : INT\n  b : INT\n  c : INT\n",
                &[],
                &[],
            ),
            // the body of a UDT typing the first member of a STRUCT, and of
            // one typing the first member of a UDT's body (the index of a
            // member is of its own list, not of the one around it)
            (
                "VAR\n  s : STRUCT\n   u : UDT 5\n   STRUCT\n    x : INT ;\n   END_STRUCT ;\n   z : INT ;\n  END_STRUCT ;\nEND_VAR\n",
                "VAR\n s : STRUCT\n  u : UDT 5\n   x : INT\n  z : INT\n",
                &[],
                &[],
            ),
            (
                "STRUCT\n  u : UDT 5\n  STRUCT\n   v : \"Inner\"\n   STRUCT\n    x : INT ;\n   END_STRUCT ;\n   y : INT ;\n  END_STRUCT ;\n  z : INT ;\nEND_STRUCT ;\n",
                "STRUCT\n u : UDT 5\n  v : \"Inner\"\n   x : INT\n  y : INT\n z : INT\n",
                &[],
                &[],
            ),
            // quotes, attributes and initial values stay as written
            (
                "VAR_INPUT\n  \"Motor\" : INT  := 5;\n  ID {S7_co := 'pbk'}: WORD ;\nEND_VAR\n",
                "VAR_INPUT\n \"Motor\" : INT := 5\n ID {S7_co := 'pbk'} : WORD\n",
                &[],
                &[],
            ),
            // a quoted name holding a colon or a brace, an attribute's value
            // holding a brace and a colon
            (
                "VAR\n  \"a:b\" : INT ;\n  \"c{d\" : INT ;\n  e {S7_x := '}:'} : INT ;\nEND_VAR\n",
                "VAR\n \"a:b\" : INT\n \"c{d\" : INT\n e {S7_x := '}:'} : INT\n",
                &[],
                &[],
            ),
            // a blank before the closing `;` is not of the value
            (
                "CONST\n  k := 5 ;\nEND_CONST\nVAR\n  a : INT := 5 ;\n  b : ARRAY [1..2 ] OF\n  BOOL := TRUE ;\nEND_VAR\n",
                "CONST\n k :  := 5\nVAR\n a : INT := 5\n b : ARRAY [1..2 ] OF BOOL := TRUE\n",
                &[],
                &[],
            ),
            // one declaration of several names (S7-SCL), a list of members
            // too; an empty name in the list is reported
            (
                "VAR\n  a, b : INT ; // two\n  s,t : STRUCT\n   x : INT ;\n  END_STRUCT ;\n  c , \"d,e\" : BOOL ;\n  f, : INT ;\nEND_VAR\n",
                "VAR\n a : INT // two\n b : INT // two\n s : STRUCT\n  x : INT\n t : STRUCT\n  x : INT\n c : BOOL\n \"d,e\" : BOOL\n",
                &["7:6: declaration requires a name and type"],
                &[],
            ),
            // an initial value going on after a comma, or after `:=`; one
            // left so is reported where it starts
            (
                "VAR\n  a : ARRAY [1..3 ] OF INT := 1,\n   2, (* two *)\n   3; // three\n  b : INT ;\n  c : ARRAY [1..2 ] OF TIME_OF_DAY :=\n  TOD#1:0:0.0, TOD#2:0:0.0;\n  d : ARRAY [1..2 ] OF INT := 1,\nEND_VAR\n",
                "VAR\n a : ARRAY [1..3 ] OF INT := 1, 2, 3 // three\n b : INT\n c : ARRAY [1..2 ] OF TIME_OF_DAY := TOD#1:0:0.0, TOD#2:0:0.0\n d : ARRAY [1..2 ] OF INT := 1,\n",
                &["8:28: declaration initial value is incomplete"],
                &[],
            ),
            // a type still open where the text ends
            (
                "VAR\n  a : ARRAY [1..2 ] OF\n",
                "VAR\n a : ARRAY [1..2 ] OF\n",
                &["2:7: declaration type is incomplete"],
                &[],
            ),
            // constants have a value and no type
            (
                "CONST\n  k := 5;\nEND_CONST\nVAR\n  a : INT ;\nEND_VAR\n",
                "CONST\n k :  := 5\nVAR\n a : INT\n",
                &[],
                &[],
            ),
            // a global DB's bare STRUCT ends at its END_STRUCT: the values
            // after it are the caller's
            (
                "DATA_BLOCK DB 1\nSTRUCT\n  a : INT ;\n  s : STRUCT\n   b : BOOL ;\n  END_STRUCT ;\nEND_STRUCT ;\nBEGIN\n  t := 'a:b';\n",
                "STRUCT\n a : INT\n s : STRUCT\n  b : BOOL\n",
                &[],
                &[1, 8, 9],
            ),
            // a type merely holding OF takes no next line
            (
                "VAR\n  p : \"Profile\" ;\n  garbage\nEND_VAR\n",
                "VAR\n p : \"Profile\"\n",
                &["3:3: unrecognized declaration syntax"],
                &[],
            ),
            // a comment line declares nothing, a NUL after the text is none of it
            (
                "VAR\r\n  (* a : b *)\r\n  c : INT ;\0\r\nEND_VAR\0\r\n  d : INT ;\r\n",
                "VAR\n c : INT\n",
                &[],
                &[5],
            ),
            // a (* *) comment between the parts of a declaration, before
            // one, after one, and over lines
            (
                "VAR\n  a : INT ; (* c; d *)\n  (* e *) b : INT ;\n  f (* g: *) : (* h *) BOOL := (* i *) TRUE;\n  (* j\n  c : INT ;\n  k *) d : INT ;\n  (* l *) m INT ;\nEND_VAR\n",
                "VAR\n a : INT\n b : INT\n f : BOOL := TRUE\n d : INT\n",
                &["8:11: unrecognized declaration syntax"],
                &[],
            ),
            // nested comments (oracle run lq45a): `//` inside one hides its
            // `*)`, so nothing is declared until a later line closes it
            (
                "VAR\n  (* a (* b *) c : INT; // *)\n  d : INT;\nEND_VAR\n",
                "VAR\n",
                &[],
                &[],
            ),
            (
                "VAR\n  (* a (* b *) c : INT; // *)\n  d : INT;\n  *) e : INT;\nEND_VAR\n",
                "VAR\n e : INT\n",
                &[],
                &[],
            ),
            (
                "VAR\n  (* a\n  (* b : INT; *)\n  c : INT;\n  *) d : INT;\nEND_VAR\n",
                "VAR\n d : INT\n",
                &[],
                &[],
            ),
            // nor is a NUL after a comment of it
            (
                "VAR\r\n  c : INT ; // count\0\0\r\n  d : ARRAY [1..2 ] OF // bits\0\r\n  BOOL ;\0\r\nEND_VAR\r\n",
                "VAR\n c : INT // count\n d : ARRAY [1..2 ] OF BOOL // bits\n",
                &[],
                &[],
            ),
            // a declaration without a name, a type left incomplete
            (
                "VAR\n  : INT ;\n  a : ARRAY [1..2 ] OF\nEND_VAR\n",
                "VAR\n a : ARRAY [1..2 ] OF\n",
                &[
                    "2:3: declaration requires a name and type",
                    "3:7: declaration type is incomplete",
                ],
                &[],
            ),
            // columns are bytes, a tab one; a type missing is at the colon
            (
                "VAR\n\t x INT; // a : b\n\ty\t:\n  é:  ARRAY\nEND_VAR\n",
                "VAR\n é : ARRAY\n",
                &[
                    "2:3: unrecognized declaration syntax",
                    "3:4: declaration requires a name and type",
                    "4:8: declaration type is incomplete",
                ],
                &[],
            ),
        ];
        for (text, tree, problems, outside) in cases {
            let (got, got_problems, got_outside) = render(text);
            assert_eq!(got, *tree, "{text}");
            assert_eq!(got_problems, *problems, "{text}");
            assert_eq!(got_outside, *outside, "{text}");
        }
    }

    /// What is left of each line once its comments are blanked (oracle run
    /// lq45a), the runs of blanks as one.
    #[test]
    fn comments_blanked_line_by_line_keep_their_depth() {
        let cases: &[(&str, &str)] = &[
            ("a (* outer (* inner *) still comment *) b", "a b"),
            ("(* 'a *) b' *)", "b' *)"),
            ("(* // *)\nx\n*) y", "||y"),
            ("// (*\nx\n// *)", "// (*|x|// *)"),
            ("s := '(* *)';", "s := '(* *)';"),
            ("a *) b", "a *) b"),
            ("(* a (* b *) x := 2; // *)\ny", "|"),
            ("a (* b\n(* c\nd *) e\nf *) g", "a|||g"),
            ("(* (*\n*)\n// *)\n*) x", "|||x"),
            ("(*) x", "x"),
            // lq46a: inside a comment `(*)` opens a level
            ("(* (*) a\nb *) c *) d", "|d"),
        ];
        for (text, want) in cases {
            let mut comments = BlockComments::default();
            let got: Vec<String> = (text.split_inclusive('\n'))
                .map(|raw| {
                    let blanked = comments.blank(raw.as_bytes());
                    assert_eq!(blanked.len(), raw.len(), "{text:?}");
                    let line = String::from_utf8_lossy(&blanked);
                    line.split_whitespace().collect::<Vec<_>>().join(" ")
                })
                .collect();
            assert_eq!(got.join("|"), *want, "{text:?}");
        }
    }

    #[test]
    fn only_a_whole_first_word_closes() {
        for (line, closes) in [
            ("END_STRUCT ;", true),
            ("END_STRUCT;", true),
            ("end_var", true),
            ("END_DATA_BLOCK", true),
            ("END_FUNCTION_BLOCK", true),
            ("End_of_cycle := FALSE;", false),
            ("END_X : BOOL ;", false),
            ("ENDING : INT ;", false),
        ] {
            assert_eq!(is_end_keyword(line), closes, "{line}");
        }
    }
}
