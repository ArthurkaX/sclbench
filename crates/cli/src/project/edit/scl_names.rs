//! The renames an edit of a lifted SCL file makes: the file as the view
//! has it against the one rendered, token by token. Only names may
//! differ, and each one the same way everywhere it stands; any other
//! change is a change of the code, which the name layer does not take.

use crate::symbols::symbol_key;
use sclbench_awl::{Kind, lexeme_at};
use std::collections::{BTreeMap, BTreeSet};

/// A name the edit changes everywhere it stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NameChange {
    pub owner: Owner,
    pub old: String,
    pub new: String,
}

/// What an edit of a lifted SCL file renames, and the name changes it
/// cannot take, each with the reason.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Renames {
    pub changes: Vec<NameChange>,
    /// The comments the edit gives declarations of the file.
    pub comments: Vec<CommentChange>,
    pub skipped: Vec<String>,
}

/// A comment written after a declaration (`speed : INT; // rpm`): the
/// comment of that variable in the layer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommentChange {
    pub owner: Owner,
    /// The name or member path, as `rename` takes it.
    pub var: String,
    /// The name the declaration has in the rendered file.
    pub name: String,
    pub comment: String,
}

/// Who declares a name where it stands.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Owner {
    /// The block the file shows.
    Block,
    /// The program: a quoted name or an address (`M10.3`, `FB34`).
    Symbol,
    /// The FB or FC as the file spells it (`FB61`, or the symbol `Valve`):
    /// a member of an instance or a formal parameter of a call.
    Of(String),
    /// A member of a DB, a STRUCT or a path deeper than one member.
    Unknown,
}

/// The renames of `theirs` against `ours`; refused with the reason when
/// the code differs otherwise.
fn collect_spellings(
    ours: &Tokens<'_>,
    theirs: &Tokens<'_>,
    declared: &BTreeMap<String, String>,
    members: &BTreeMap<usize, Vec<&str>>,
) -> Result<BTreeMap<(Owner, String), Spellings>, String> {
    let mut spellings: BTreeMap<(Owner, String), Spellings> = BTreeMap::new();
    for (at, ((line, a), (_, b))) in ours.iter().zip(theirs).enumerate() {
        let (Some(old), Some(new)) = (a.name(), b.name()) else {
            if a != b {
                return Err(format!("line {}: the code changed, not only names", line.0));
            }
            continue;
        };
        if old != new && (reserved(old) || reserved(new)) {
            return Err(format!(
                "line {}: {old} became {new}: the code changed",
                line.0
            ));
        }
        let (owner, var) = match members.get(&at) {
            Some(path) => member_owner(false, path, declared),
            None => owner(ours, at, declared),
        };
        let entry = spellings
            .entry((owner, var.to_ascii_lowercase()))
            .or_insert_with(|| Spellings {
                var,
                old: old.to_owned(),
                news: BTreeSet::new(),
            });
        entry.news.insert(new.to_owned());
    }
    Ok(spellings)
}

pub fn renames(ours: &str, theirs: &str) -> Result<Renames, String> {
    let (ours, our_notes) = code_and_comments(tokens(ours));
    let (theirs, their_notes) = code_and_comments(tokens(theirs));
    if ours.len() != theirs.len() {
        return Err("the code changed, not only names".into());
    }
    let declared = declared(&ours);
    let members = struct_members(&ours);
    let spellings = collect_spellings(&ours, &theirs, &declared, &members)?;
    let mut renames = Renames::default();
    let notes = Notes {
        ours: &our_notes,
        theirs: &their_notes,
    };
    for at in declarations(&ours) {
        let changed = notes.changed(ours[at].0, theirs[at].0);
        let Some(comment) = changed else { continue };
        let (owner, var) = match members.get(&at) {
            Some(path) => member_owner(false, path, &declared),
            None => owner(&ours, at, &declared),
        };
        let name = ours[at].1.name().unwrap_or_default().to_owned();
        match comment {
            Some(comment) if owner != Owner::Unknown => {
                renames.comments.push(CommentChange {
                    owner,
                    var,
                    name,
                    comment,
                });
            }
            Some(_) => renames
                .skipped
                .push(format!("{var}: a comment of a variable not known here")),
            None => renames
                .skipped
                .push(format!("{var}: a comment removed is not taken")),
        }
    }
    let lines = |tokens: &Tokens<'_>| {
        declarations(tokens)
            .into_iter()
            .map(|at| tokens[at].0)
            .collect()
    };
    renames
        .skipped
        .extend(notes.outside(&lines(&ours), &lines(&theirs)));
    for (
        (owner, _),
        Spellings {
            var: old,
            old: leaf,
            news,
        },
    ) in spellings
    {
        let new = news.iter().next().cloned().unwrap_or_default();
        match (news.len(), owner) {
            (1, _) if new == leaf => {}
            (1, Owner::Unknown) => renames
                .skipped
                .push(format!("{old}: whose variable it is is not known here")),
            (1, owner) => renames.changes.push(NameChange { owner, old, new }),
            _ => renames
                .skipped
                .push(format!("{old}: renamed in some places only")),
        }
    }
    Ok(renames)
}

type Tokens<'a> = [(Line, Token<'a>)];

/// A variable as the file shows it, and every name the view gives it.
struct Spellings {
    /// The name or member path, as `rename` takes it.
    var: String,
    /// The name where it stands, the last of the path.
    old: String,
    news: BTreeSet<String>,
}

/// The variables of the file declared by a single type (`valve1 :
/// "Valve";`, `timer : FB61;`, in STL `timer : FB 61;`), by name in
/// lower case.
fn declared(tokens: &Tokens<'_>) -> BTreeMap<String, String> {
    let mut found = BTreeMap::new();
    for (at, (_, t)) in tokens.iter().enumerate() {
        let (Token::Ident(name), Some(rest)) = (t, tokens.get(at + 1..)) else {
            continue;
        };
        let ty = match rest {
            [(_, Token::Other(":")), (_, ty), (_, Token::Other(";")), ..] => {
                ty.name().map(str::to_owned)
            }
            [
                (_, Token::Other(":")),
                (_, Token::Ident(kind)),
                (_, Token::Other(n)),
                (_, Token::Other(";")),
                ..,
            ] => block_address(kind, n),
            _ => None,
        };
        if let Some(ty) = ty {
            found.insert(name.to_ascii_lowercase(), ty);
        }
    }
    found
}

/// `FB` `121` as one block name, `FB61`, when it is one.
fn block_address(kind: &str, number: &str) -> Option<String> {
    let block = format!("{kind}{number}");
    let is_block = ["FB", "FC", "SFB", "SFC", "DB"]
        .iter()
        .any(|k| kind.eq_ignore_ascii_case(k));
    (is_block && number.bytes().all(|b| b.is_ascii_digit()) && symbol_key(&block).is_some())
        .then_some(block)
}

/// Who declares the name token `at` of `tokens` stands for, and the
/// variable as it declares it: the name, or the path to a member
/// (`recipe.STAT6.STAT7`, under the names the file shows).
fn owner(tokens: &Tokens<'_>, at: usize, declared: &BTreeMap<String, String>) -> (Owner, String) {
    let token = |i: usize| tokens.get(i).map(|(_, t)| t);
    let name = token(at).and_then(Token::name).unwrap_or_default();
    if matches!(token(at), Some(Token::Quoted(_))) || symbol_key(name).is_some() {
        return (Owner::Symbol, name.to_owned());
    }
    match use_path(tokens, at) {
        Some((global, path)) if path.len() > 1 => return member_owner(global, &path, declared),
        Some(_) => {}
        None => return (Owner::Unknown, name.to_owned()),
    }
    let formal =
        token(at + 1) == Some(&Token::Other(":")) && token(at + 2) == Some(&Token::Other("="));
    let owner = match formal.then(|| callee(tokens, at, declared)).flatten() {
        Some(callee) => Owner::Of(callee),
        None if formal && open_paren(tokens, at).is_some() => Owner::Unknown,
        None => Owner::Block,
    };
    (owner, name.to_owned())
}

/// The owner of a member at `path`: the block for a member of its own
/// STRUCT, the FB of an instance it declares, the DB a `global` root or
/// an address (`DB10`) names, with the path below the root.
fn member_owner(
    global: bool,
    path: &[&str],
    declared: &BTreeMap<String, String>,
) -> (Owner, String) {
    let root = path[0].to_ascii_lowercase();
    match declared.get(&root) {
        _ if global || symbol_key(path[0]).is_some() => {
            (Owner::Of(path[0].to_owned()), path[1..].join("."))
        }
        Some(ty) => (Owner::Of(ty.clone()), path[1..].join(".")),
        None => (Owner::Block, path.join(".")),
    }
}

/// The names from the root of the access to token `at`, indexes left
/// out: `recipe.STAT6[i].STAT7` → `recipe`, `STAT6`, `STAT7`; whether
/// the root is a symbol. None when the access cannot be followed.
fn use_path<'a>(tokens: &Tokens<'a>, at: usize) -> Option<(bool, Vec<&'a str>)> {
    let token = |i: usize| tokens.get(i).map(|(_, t)| t);
    let mut path = vec![token(at)?.name()?];
    let mut i = at;
    while i >= 2 && token(i - 1) == Some(&Token::Other(".")) {
        i -= 2;
        // over an index: back to its `[`
        if token(i) == Some(&Token::Other("]")) {
            let mut depth = 0usize;
            loop {
                match token(i)? {
                    Token::Other("]") => depth += 1,
                    Token::Other("[") => depth -= 1,
                    _ => {}
                }
                if depth == 0 {
                    break;
                }
                i = i.checked_sub(1)?;
            }
            i = i.checked_sub(1)?;
        }
        path.push(token(i)?.name()?);
    }
    path.reverse();
    Some((matches!(token(i), Some(Token::Quoted(_))), path))
}

/// The members declared in a STRUCT of the file, by token, with their
/// paths: `recipe : STRUCT  STAT2 : BOOL;` gives `STAT2` the path
/// `recipe.STAT2`.
fn struct_members<'a>(tokens: &Tokens<'a>) -> BTreeMap<usize, Vec<&'a str>> {
    let token = |i: usize| tokens.get(i).map(|(_, t)| t);
    let (mut members, mut open) = (BTreeMap::new(), Vec::new());
    for (at, (_, t)) in tokens.iter().enumerate() {
        let Token::Ident(name) = t else {
            continue;
        };
        if name.eq_ignore_ascii_case("END_STRUCT") {
            open.pop();
            continue;
        }
        let declares =
            token(at + 1) == Some(&Token::Other(":")) && token(at + 2) != Some(&Token::Other("="));
        if !declares {
            continue;
        }
        if !open.is_empty() {
            members.insert(at, open.iter().copied().chain([*name]).collect());
        }
        if opens_struct(tokens.get(at + 2..).unwrap_or_default()) {
            open.push(*name);
        }
    }
    members
}

/// Whether the type a declaration gives, from the token after its `:`, is
/// a STRUCT or an ARRAY OF STRUCT with its members after it: a DB's header
/// (`VERSION : 0.1`) stands before its STRUCT and opens none, nor does the
/// STL summary `units : ARRAY [1..80] OF STRUCT;`.
fn opens_struct(ty: &Tokens<'_>) -> bool {
    let is =
        |t: &Token<'_>, word: &str| matches!(t, Token::Ident(w) if w.eq_ignore_ascii_case(word));
    let at = match ty.first() {
        Some((_, t)) if is(t, "STRUCT") => 0,
        Some((_, t)) if is(t, "ARRAY") => {
            let of = ty
                .iter()
                .take_while(|(_, t)| *t != Token::Other(";"))
                .position(|(_, t)| is(t, "OF"));
            match of {
                Some(of) => of + 1,
                None => return false,
            }
        }
        _ => return false,
    };
    let struct_then = |i: usize| ty.get(i).map(|(_, t)| t);
    struct_then(at).is_some_and(|t| is(t, "STRUCT"))
        && struct_then(at + 1) != Some(&Token::Other(";"))
}

/// The `(` of the call token `at` stands in, if any.
fn open_paren(tokens: &Tokens<'_>, at: usize) -> Option<usize> {
    let mut depth = 0usize;
    for i in (0..at).rev() {
        match tokens[i].1 {
            Token::Other(")") => depth += 1,
            Token::Other("(") if depth == 0 => return Some(i),
            Token::Other("(") => depth -= 1,
            Token::Other(";") => return None,
            _ => {}
        }
    }
    None
}

/// The FB or FC a formal parameter at `at` belongs to: `FC5(`, an
/// instance `valve1(`, `"Feeder"."FeederData"(` or `FB34.DB34(`.
fn callee(tokens: &Tokens<'_>, at: usize, declared: &BTreeMap<String, String>) -> Option<String> {
    let paren = open_paren(tokens, at)?;
    let token = |i: usize| tokens.get(i).map(|(_, t)| t);
    let called = paren.checked_sub(1)?;
    // a global instance DB after its FB: the FB is called
    let block = match called >= 2 && token(called - 1) == Some(&Token::Other(".")) {
        true => called - 2,
        false => called,
    };
    let scl = match token(block)? {
        Token::Ident(name) if symbol_key(name).is_some() => Some((*name).to_owned()),
        Token::Ident(name) => declared.get(&name.to_ascii_lowercase()).cloned(),
        Token::Quoted(name) => Some((*name).to_owned()),
        Token::Other(_) => None,
    };
    scl.or_else(|| stl_callee(tokens, paren, declared))
}

/// The block an STL `CALL` before `paren` calls: `CALL FC 222 (`, `CALL
/// FB 10 , DB 10 (`, `CALL "Valve" , "ValveDB" (`, `CALL #STAT5 (` for
/// an instance the block declares.
fn stl_callee(
    tokens: &Tokens<'_>,
    paren: usize,
    declared: &BTreeMap<String, String>,
) -> Option<String> {
    let call = (0..paren)
        .rev()
        .take(6)
        .find(|&i| matches!(tokens[i].1, Token::Ident(w) if w.eq_ignore_ascii_case("CALL")))?;
    match &tokens[call + 1..paren] {
        [(_, Token::Quoted(name)), ..] => Some((*name).to_owned()),
        [(_, Token::Other("#")), (_, Token::Ident(name)), ..] => {
            declared.get(&name.to_ascii_lowercase()).cloned()
        }
        [(_, Token::Ident(kind)), (_, Token::Other(n)), ..] => block_address(kind, n),
        _ => None,
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Token<'a> {
    Ident(&'a str),
    /// `"Valve"`, a symbol: the name between the quotes.
    Quoted(&'a str),
    /// Everything else: numbers, operators, strings, comments, pragmas.
    Other(&'a str),
}

impl<'a> Token<'a> {
    fn name(&self) -> Option<&'a str> {
        match self {
            Token::Ident(name) | Token::Quoted(name) => Some(name),
            Token::Other(_) => None,
        }
    }
}

/// A token's line, counted from 1.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Line(usize);

/// The `//` comments of a file, by line, the text after the `//` trimmed.
type Comments = BTreeMap<Line, String>;

/// The tokens of the code, and its `//` comments apart: a comment written
/// or changed is no change of the code.
fn code_and_comments(tokens: Vec<(Line, Token<'_>)>) -> (Vec<(Line, Token<'_>)>, Comments) {
    let mut comments = Comments::new();
    let mut code = Vec::with_capacity(tokens.len());
    for (line, token) in tokens {
        match token {
            Token::Other(text) if text.starts_with("//") => {
                comments.insert(line, text[2..].trim().to_owned());
            }
            token => code.push((line, token)),
        }
    }
    (code, comments)
}

/// The comments of the rendered file and of the edited one.
struct Notes<'a> {
    ours: &'a Comments,
    theirs: &'a Comments,
}

impl Notes<'_> {
    /// The comment of a declaration on line `ours` rendered, `theirs`
    /// edited, when the edit changes it: `None` when removed.
    fn changed(&self, ours: Line, theirs: Line) -> Option<Option<String>> {
        let blank = |c: &&String| !c.is_empty();
        let (old, new) = (
            self.ours.get(&ours).filter(blank),
            self.theirs.get(&theirs).filter(blank),
        );
        (old != new).then(|| new.cloned())
    }

    /// The comments the edit writes or changes outside the declarations
    /// (on lines `ours` of the rendered file, `theirs` of the edited one):
    /// the layer keeps none.
    fn outside(&self, ours: &BTreeSet<Line>, theirs: &BTreeSet<Line>) -> Vec<String> {
        let declared = ours;
        let mut ours = self
            .ours
            .iter()
            .filter(|(line, _)| !declared.contains(line))
            .map(|(_, c)| c.as_str())
            .collect::<Vec<_>>();
        let mut skipped = Vec::new();
        for (line, comment) in self
            .theirs
            .iter()
            .filter(|(line, _)| !theirs.contains(line))
        {
            match ours.iter().position(|c| c == comment) {
                Some(at) => {
                    ours.swap_remove(at);
                }
                None if comment.is_empty() => {}
                None => skipped.push(format!(
                    "line {}: a comment outside the declarations is not taken",
                    line.0
                )),
            }
        }
        skipped
    }
}

/// The tokens that name a declaration: `name :` (not `:=`) in a `VAR`
/// section, or in a DB's STRUCT before its `BEGIN`.
fn declarations(tokens: &Tokens<'_>) -> Vec<usize> {
    let token = |i: usize| tokens.get(i).map(|(_, t)| t);
    let (mut found, mut inside) = (Vec::new(), false);
    for (at, (_, t)) in tokens.iter().enumerate() {
        let Token::Ident(word) = t else { continue };
        let upper = word.to_ascii_uppercase();
        match upper.as_str() {
            "VAR" | "VAR_INPUT" | "VAR_OUTPUT" | "VAR_IN_OUT" | "VAR_TEMP" => inside = true,
            "END_VAR" | "BEGIN" => inside = false,
            "STRUCT" if !inside => inside = true,
            _ if inside
                && token(at + 1) == Some(&Token::Other(":"))
                && token(at + 2) != Some(&Token::Other("=")) =>
            {
                found.push(at)
            }
            _ => {}
        }
    }
    found
}

/// The tokens of a file: the lexemes of a source but the blanks, an
/// absolute bit address (`M10.3`, `I12.2`) as one word, the name a symbol
/// stands for.
fn tokens(text: &str) -> Vec<(Line, Token<'_>)> {
    let bytes = text.as_bytes();
    let (mut out, mut at, mut line) = (Vec::new(), 0, 1);
    while at < bytes.len() {
        let lexeme = lexeme_at(bytes, at, sclbench_awl::Comments::All);
        let end = match lexeme.kind {
            Kind::Word | Kind::Number => bit_address_end(text, at, lexeme.end),
            _ => lexeme.end,
        };
        let piece = &text[at..end];
        let token = match lexeme.kind {
            Kind::Space => None,
            // without the closing quote's byte, whether it is there or not
            Kind::Symbol if piece.len() >= 2 => {
                let mut name = piece[1..].chars();
                name.next_back();
                Some(Token::Quoted(name.as_str()))
            }
            Kind::Word => Some(Token::Ident(piece)),
            _ => Some(Token::Other(piece)),
        };
        out.extend(token.map(|token| (Line(line), token)));
        line += piece.matches('\n').count();
        at = end;
    }
    out
}

/// The end of the word `at..end`, with the bit number after it when the two
/// are an absolute address.
fn bit_address_end(text: &str, at: usize, end: usize) -> usize {
    let bit = text[end..].strip_prefix('.').map_or(0, |after| {
        after
            .find(|ch: char| !ch.is_ascii_digit())
            .unwrap_or(after.len())
    });
    match bit {
        1.. if symbol_key(&text[at..end + 1 + bit]).is_some() => end + 1 + bit,
        _ => end,
    }
}

/// The words of SCL a name cannot be: changing one changes the code.
fn reserved(word: &str) -> bool {
    const WORDS: &[&str] = &[
        "AND",
        "OR",
        "XOR",
        "NOT",
        "MOD",
        "DIV",
        "TRUE",
        "FALSE",
        "IF",
        "THEN",
        "ELSE",
        "ELSIF",
        "CASE",
        "OF",
        "FOR",
        "TO",
        "BY",
        "DO",
        "WHILE",
        "REPEAT",
        "UNTIL",
        "RETURN",
        "EXIT",
        "CONTINUE",
        "GOTO",
        "BEGIN",
        "VAR",
        "VAR_INPUT",
        "VAR_OUTPUT",
        "VAR_IN_OUT",
        "VAR_TEMP",
        "CONST",
        "LABEL",
        "FUNCTION",
        "FUNCTION_BLOCK",
        "DATA_BLOCK",
        "TYPE",
        "STRUCT",
        "ARRAY",
        "AT",
        "BOOL",
        "BYTE",
        "WORD",
        "DWORD",
        "INT",
        "DINT",
        "REAL",
        "CHAR",
        "STRING",
        "TIME",
        "S5TIME",
        "DATE",
        "TIME_OF_DAY",
        "TOD",
        "DATE_AND_TIME",
        "DT",
        "ANY",
        "POINTER",
        "BLOCK_DB",
        "BLOCK_FB",
        "BLOCK_FC",
        "BLOCK_SDB",
        "TIMER",
        "COUNTER",
        "VOID",
    ];
    let upper = word.to_ascii_uppercase();
    upper.starts_with("END_") || WORDS.contains(&upper.as_str())
}

#[cfg(test)]
mod tests {
    use super::{CommentChange, NameChange, Owner, renames};

    const OURS: &str = "FUNCTION_BLOCK FB7\nVAR\n  run : BOOL; // on\n  valve1 : \"Valve\";\n\
                        recipe : STRUCT\n    a : ARRAY[1..2] OF STRUCT\n      b : INT;\n    END_STRUCT;\n  END_STRUCT;\n\
                        END_VAR\nrecipe.a[run + 1].b := 1;\n\
                        run := M10.3 AND NOT run;\nFB34.DB34(IN0 := run);\n\
                        valve1(open := run);\nrun := valve1.OUT7 AND FC5(x := 1);\n\
                        END_FUNCTION_BLOCK\n";

    fn change(owner: Owner, old: &str, new: &str) -> NameChange {
        NameChange {
            owner,
            old: old.into(),
            new: new.into(),
        }
    }

    #[test]
    fn a_name_changed_everywhere_is_a_rename() {
        let of = |block: &str| Owner::Of(block.into());
        // (theirs, renames)
        let cases = [
            (
                OURS.replace("run", "running"),
                vec![change(Owner::Block, "run", "running")],
            ),
            (
                OURS.replace("M10.3", "\"pump_on\""),
                vec![change(Owner::Symbol, "M10.3", "pump_on")],
            ),
            (
                OURS.replace("FB34.", "\"Feeder\"."),
                vec![change(Owner::Symbol, "FB34", "Feeder")],
            ),
            (
                OURS.replace("IN0", "start"),
                vec![change(of("FB34"), "IN0", "start")],
            ),
            (
                OURS.replace("OUT7", "closed"),
                vec![change(of("Valve"), "OUT7", "closed")],
            ),
            (
                OURS.replace("open :=", "opening :="),
                vec![change(of("Valve"), "open", "opening")],
            ),
            (
                OURS.replace("x :=", "count :="),
                vec![change(of("FC5"), "x", "count")],
            ),
            (
                OURS.replace("b :", "c :").replace(".b ", ".c "),
                vec![change(Owner::Block, "recipe.a.b", "c")],
            ),
            (
                OURS.replace("recipe", "rcp"),
                vec![change(Owner::Block, "recipe", "rcp")],
            ),
            (OURS.to_owned(), vec![]),
        ];
        for (theirs, want) in cases {
            let got = renames(OURS, &theirs).map(|r| r.changes);
            assert_eq!(got, Ok(want), "{theirs}");
        }
        let commented =
            renames(OURS, &OURS.replace("// on", "// keeps on")).expect("a comment is no code");
        assert_eq!(commented.comments.len(), 1, "{commented:?}");
    }

    #[test]
    fn a_name_next_to_a_string_with_an_escaped_quote_is_renamed() {
        for string in ["'it$'s'", "'$''", "'$$'", "'a$>' // it's\n$<b'"] {
            let ours = format!(
                "FUNCTION_BLOCK FB7\nVAR\n  run : BOOL; // on\n  text : STRING := {string}; // t\n\
                 END_VAR\ntext := {string}; run := NOT run; // 'x\nEND_FUNCTION_BLOCK\n"
            );
            let theirs = ours
                .replace("run", "running")
                .replace("// on", "// keeps on");
            let got = renames(&ours, &theirs).expect(string);
            assert_eq!(
                got.changes,
                [change(Owner::Block, "run", "running")],
                "{string}"
            );
            assert_eq!(got.comments.len(), 1, "{string}: {got:?}");
        }
    }

    #[test]
    fn a_db_source_names_its_members_by_path() {
        let ours = "DATA_BLOCK DB 5\nVERSION : 0.1\n\n  STRUCT\n   STAT0 : STRUCT\n    STAT1 : WORD ;\n    STAT2 : ARRAY [1 .. 2] OF STRUCT\n     STAT3 : INT ;\n    END_STRUCT ;\n   END_STRUCT ;\n  END_STRUCT ;\nBEGIN\n   STAT0.STAT1 := W#16#1;\n   STAT0.STAT2[1].STAT3 := 0;\nEND_DATA_BLOCK\n";
        let theirs = ours.replace("STAT1", "limit").replace("STAT3", "count");
        let got = renames(ours, &theirs).expect("only names differ");
        let change = |old: &str, new: &str| NameChange {
            owner: Owner::Block,
            old: old.into(),
            new: new.into(),
        };
        let want = [
            change("STAT0.STAT1", "limit"),
            change("STAT0.STAT2.STAT3", "count"),
        ];
        assert_eq!(got.changes, want);
        assert!(got.skipped.is_empty(), "{:?}", got.skipped);
    }

    #[test]
    fn the_stl_of_an_fb_names_its_variables_and_its_callees_formals() {
        // the STL interface summarises an ARRAY OF STRUCT in one line
        let ours = "FUNCTION_BLOCK FB 10\nVAR\n  units : ARRAY  [1 .. 80 ] OF STRUCT ;\n  STAT112 : BOOL ;\n  STAT5 : FB 7;\nEND_VAR\nBEGIN\nNETWORK\nTITLE =\n      CALL FC 222 (\n           IN0                      := #STAT112);\n      CALL #STAT5 (\n           IN1                      := TRUE);\nEND_FUNCTION_BLOCK\n";
        let theirs = ours
            .replace("STAT112", "done")
            .replace("IN0", "start")
            .replace("IN1", "enable");
        let got = renames(ours, &theirs).expect("only names differ");
        let change = |owner: Owner, old: &str, new: &str| NameChange {
            owner,
            old: old.into(),
            new: new.into(),
        };
        let want = [
            change(Owner::Block, "STAT112", "done"),
            change(Owner::Of("FB7".into()), "IN1", "enable"),
            change(Owner::Of("FC222".into()), "IN0", "start"),
        ];
        assert_eq!(got.changes, want);
        assert!(got.skipped.is_empty(), "{:?}", got.skipped);
    }

    #[test]
    fn a_comment_after_a_declaration_is_the_variables_comment() {
        let ours = "FUNCTION_BLOCK FB10\nVAR\n  speed : INT; // old\n  recipe : STRUCT\n    level : REAL;\n  END_STRUCT;\n  count : INT;\nEND_VAR\nBEGIN\n  count := speed; // body\nEND_FUNCTION_BLOCK\n";
        let theirs = ours
            .replace("// old", "// rpm at the shaft")
            .replace("level : REAL;", "level : REAL; // in %")
            .replace("count : INT;", "count : INT;\n  // a line of its own")
            .replace("// body", "// changed");
        let got = renames(ours, &theirs).expect("only comments differ");
        let comment = |var: &str, comment: &str| CommentChange {
            owner: Owner::Block,
            var: var.into(),
            name: var.rsplit('.').next().unwrap_or(var).into(),
            comment: comment.into(),
        };
        assert_eq!(
            got.comments,
            [
                comment("speed", "rpm at the shaft"),
                comment("recipe.level", "in %")
            ]
        );
        assert!(got.changes.is_empty(), "{:?}", got.changes);
        assert_eq!(got.skipped.len(), 2, "{:?}", got.skipped);
        let removed = renames(ours, &ours.replace(" // old", "")).expect("only comments differ");
        assert_eq!(removed.skipped, ["speed: a comment removed is not taken"]);
    }

    #[test]
    fn a_member_of_a_db_is_renamed_in_the_db() {
        // (root as the file spells it, the DB the change goes to)
        for (root, db) in [("DB10", "DB10"), ("\"PlantData\"", "PlantData")] {
            let ours = OURS.replace("FC5(x := 1)", &format!("{root}.cfg[2].total"));
            let theirs = ours.replace("total", "sum");
            let got = renames(&ours, &theirs).expect("only names differ");
            let want = NameChange {
                owner: Owner::Of(db.into()),
                old: "cfg.total".into(),
                new: "sum".into(),
            };
            assert_eq!(got.changes, [want], "{root}");
        }
    }

    #[test]
    fn a_name_changed_in_some_places_or_other_code_is_no_rename() {
        // (theirs, the start of the reason skipped)
        let cases = [
            (
                OURS.replacen("run :=", "running :=", 1),
                "run: renamed in some",
            ),
            (OURS.replace("DB34(", "DB34.x("), ""),
        ];
        for (theirs, want) in cases {
            let got = renames(OURS, &theirs);
            match want {
                "" => assert!(got.is_err(), "{theirs}"),
                _ => {
                    let got = got.expect("only names differ");
                    assert!(got.changes.is_empty(), "{theirs}");
                    assert!(got.skipped[0].starts_with(want), "{:?}", got.skipped);
                }
            }
        }
        let code = OURS.replace("AND NOT", "OR");
        assert!(renames(OURS, &code).is_err());
        let operator = OURS.replace("AND", "OR");
        assert!(renames(OURS, &operator).is_err());
    }
}
