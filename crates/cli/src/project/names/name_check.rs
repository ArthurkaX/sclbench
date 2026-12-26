//! Whether a name can stand for a variable: what S7-SCL takes as an
//! identifier, and no clash inside the block.

use super::super::{names::Names, variables::Variable};
use sclbench_db::{NameRow, NameStatus};

/// The longest name STEP 7 keeps for a block's variable.
const MAX_LEN: usize = 24;

/// S7-SCL's keywords and the type names, which a variable cannot take.
const RESERVED: &[&str] = &[
    "AND",
    "ANY",
    "ARRAY",
    "AT",
    "BEGIN",
    "BLOCK_DB",
    "BLOCK_FB",
    "BLOCK_FC",
    "BLOCK_SDB",
    "BOOL",
    "BY",
    "BYTE",
    "CASE",
    "CHAR",
    "CONST",
    "CONTINUE",
    "COUNTER",
    "DATA_BLOCK",
    "DATE",
    "DATE_AND_TIME",
    "DINT",
    "DIV",
    "DO",
    "DT",
    "DWORD",
    "ELSE",
    "ELSIF",
    "EN",
    "ENO",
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
    "FALSE",
    "FOR",
    "FUNCTION",
    "FUNCTION_BLOCK",
    "GOTO",
    "IF",
    "INT",
    "LABEL",
    "MOD",
    "NIL",
    "NOT",
    "OF",
    "OK",
    "OR",
    "ORGANIZATION_BLOCK",
    "POINTER",
    "REAL",
    "REPEAT",
    "RETURN",
    "RET_VAL",
    // a syntax error as a variable's name (scl_lint: oracle run mega4, 10_04)
    "S5T",
    "S5TIME",
    "STRING",
    "STRUCT",
    "THEN",
    "TIME",
    "TIMER",
    "TIME_OF_DAY",
    "TO",
    "TOD",
    "TRUE",
    "TYPE",
    "UNTIL",
    "VAR",
    "VAR_IN_OUT",
    "VAR_INPUT",
    "VAR_OUTPUT",
    "VAR_TEMP",
    "VOID",
    "WHILE",
    "WORD",
    "XOR",
];

/// S7-SCL's standard functions a variable cannot take either: STEP 7
/// refuses such a declaration with "Identifier already exists" (oracle run
/// nm810, one FB per name with an INT input of that name). CEIL, FLOOR, LEN,
/// LEFT, RIGHT, MID, INSERT, DELETE, REPLACE, FIND, ADD, SUB, MUL, NEG, MOVE,
/// EQ..LE compiled there and are not listed.
const STANDARD_FUNCTIONS: &[&str] = &[
    "ABS", "ACOS", "ASIN", "ATAN", "CONCAT", "COS", "EXP", "EXPD", "LIMIT", "LN", "LOG", "MAX",
    "MIN", "MUX", "ROL", "ROR", "ROUND", "SEL", "SHL", "SHR", "SIN", "SQR", "SQRT", "TAN", "TRUNC",
];

/// The block kinds, which S7-SCL refuses as a name in every declaration
/// section, a DB's and a UDT's members too, in any case: "Not a proper usage
/// of the predefined name 'Db' in declaration section" (holdout C, FC114's
/// BLOCK_DB input; clean room Q42; oracle runs lq42a, lq42b: one declaration
/// per block). The areas' letters alone compiled there (I, Q, M, E, A, T, C,
/// Z, IB, EB, AW, PEW, PAW, DBX, DBW, DIX, DID, Id, Ab, Ex, Ib, VAT, BR,
/// STW), so only the block kinds are refused bare; with digits every area
/// is (`looks_like_address`).
const BLOCK_KINDS: &[&str] = &["DB", "DI", "FB", "FC", "OB", "SDB", "SFB", "SFC", "UDT"];

/// A block header's attribute words, which STEP 7 refuses as a name in a
/// declaration section, any case: "Not a proper usage of the predefined name
/// 'Title' in declaration section" in an FC's SCL, and an AWL DB with such a
/// member writes no block (holdout D: the naming agent's `Title` failed FB206
/// and DB205-DB208, DB212; oracle run lq43, one declaration per block, FC in
/// SCL and DB in AWL). NON_RETAIN compiled in the FC and failed only the DB;
/// a name goes into both, so it is refused as a whole. CODE, DATA, BLOCK,
/// HEADER and COMMENT compiled in both; KNOW_HOW_PROTECT was not measured.
const BLOCK_ATTRIBUTES: &[&str] = &[
    "AUTHOR",
    "FAMILY",
    "NAME",
    "NETWORK",
    "NON_RETAIN",
    "READ_ONLY",
    "TITLE",
    "UNLINKED",
    "VERSION",
];

/// The sides of S7-SCL's conversion functions `A_TO_B`: nm810 refused all
/// nine it declared (CHAR_TO_INT, INT_TO_DINT, WORD_TO_BLOCK_DB,
/// BLOCK_DB_TO_WORD, BCD_TO_INT, INT_TO_BCD, DINT_TO_REAL, REAL_TO_DINT,
/// S5TIME_TO_TIME), so the family is refused, not those nine.
const CONVERTED: &[&str] = &[
    "BCD",
    "BLOCK_DB",
    "BOOL",
    "BYTE",
    "CHAR",
    "DATE",
    "DATE_AND_TIME",
    "DINT",
    "DT",
    "DWORD",
    "INT",
    "REAL",
    "S5TIME",
    "STRING",
    "TIME",
    "TIME_OF_DAY",
    "TOD",
    "WORD",
];

fn is_conversion(name: &str) -> bool {
    let upper = name.to_ascii_uppercase();
    upper
        .match_indices("_TO_")
        .any(|(at, _)| CONVERTED.contains(&&upper[..at]) && CONVERTED.contains(&&upper[at + 4..]))
}

/// The names the program's symbols wait for as proposals: (symbol's key,
/// name). `refusal` sees only the accepted names, and two operands proposed
/// one name would meet when the first is accepted.
pub fn symbol_proposals(rows: &[NameRow], program: &str) -> Vec<(String, String)> {
    rows.iter()
        .filter(|row| {
            row.status == NameStatus::Proposed
                && row.var.program == program
                && row.var.block == super::super::names::SYMBOLS
        })
        .map(|row| (row.var.var.clone(), row.name.clone()))
        .collect()
}

/// Why symbol `var` cannot take `name` for the proposal of another operand
/// that waits with it: STEP 7's symbol table refuses two symbols of one
/// name, so the second is refused at the proposal, naming the first.
pub fn proposed_elsewhere(
    name: &str,
    var: &Variable,
    proposals: &[(String, String)],
) -> Option<String> {
    if !var.is_symbol() {
        return None;
    }
    proposals
        .iter()
        .find(|(other, proposed)| *other != var.var && proposed.eq_ignore_ascii_case(name))
        .map(|(other, _)| {
            format!(
                "'{name}' is proposed already for {other}; two operands cannot share a symbol name"
            )
        })
}

/// `name` made valid for `var` by the program's existing rules for names,
/// without looking at the block's other names: a name the rules take is
/// kept (case and spelling stay), otherwise the first candidate they take
/// (`En` -> `Enable`, `Motor-Speed` -> `Motor_Speed`, a long name cut to
/// 24 characters). `None` when no candidate can stand for `var`: `RET_VAL`
/// keeps its name, and a member named by a callee's formal is named there.
pub fn valid_name(name: &str, var: &Variable) -> Option<String> {
    let accepted = |candidate: &str| {
        if var.var == "RET_VAL" || var.named_by.is_some() {
            return false;
        }
        let text = match operand_symbol(var) {
            true => symbol_text_refusal(candidate),
            false => identifier_refusal(candidate),
        };
        text.is_none() && !looks_like_address(candidate)
    };
    if accepted(name) {
        return Some(name.to_owned());
    }
    candidates(name, var)
        .into_iter()
        .find(|other| accepted(other))
}

/// Why `name` cannot stand for `var` among `variables`, or `None`. A
/// refusal of the name itself (a keyword, an address, a name taken) ends
/// with one the checks take (`'En' is a keyword or type of S7-SCL; try
/// 'Enable'`): the agent learns the rule and its way out at once.
pub fn refusal(name: &str, var: &Variable, variables: &[Variable]) -> Option<String> {
    let (why, other) = reason(name, var, variables)?;
    finish_refusal(name, var, variables, why, other)
}

/// [`refusal`] with `index` finding the names taken: a batch of thousands
/// of distinct names checks each in the time of its own name, not a walk
/// over every variable of a large symbol table.
pub fn refusal_indexed(
    name: &str,
    var: &Variable,
    variables: &[Variable],
    index: &VariableIndex,
) -> Option<String> {
    let (why, other) = reason_indexed(name, var, variables, index)?;
    finish_refusal(name, var, variables, why, other)
}

fn finish_refusal(
    name: &str,
    var: &Variable,
    variables: &[Variable],
    why: String,
    other: bool,
) -> Option<String> {
    let better = match other {
        true => replacement(name, var, variables),
        false => None,
    };
    match better {
        Some(better) => Some(format!("{why}; try '{better}'")),
        None => Some(why),
    }
}

/// Why `name` cannot stand for `var`, and whether another name would:
/// not for RET_VAL, a member a formal names, or the name it has.
fn reason(name: &str, var: &Variable, variables: &[Variable]) -> Option<(String, bool)> {
    if let Some(basic) = basic_reason(name, var) {
        return Some(basic);
    }
    let parent = var.parent();
    let found = variables.iter().find(|other| {
        other.var != var.var
            && other.parent() == parent
            && (other.shown_leaf().eq_ignore_ascii_case(name)
                || other.var_leaf().eq_ignore_ascii_case(name))
    });
    reason_with(name, var, found)
}

fn reason_indexed(
    name: &str,
    var: &Variable,
    variables: &[Variable],
    index: &VariableIndex,
) -> Option<(String, bool)> {
    if let Some(basic) = basic_reason(name, var) {
        return Some(basic);
    }
    let found = index.find_collision(name, var, variables);
    reason_with(name, var, found)
}

fn basic_reason(name: &str, var: &Variable) -> Option<(String, bool)> {
    let text = match operand_symbol(var) {
        true => symbol_text_refusal(name),
        false => identifier_refusal(name),
    };
    if let Some(text) = text {
        return Some((text, true));
    }
    if looks_like_address(name) {
        return Some((
            format!("'{name}' reads as an absolute address or a block (M10, T1, DB5)"),
            true,
        ));
    }
    if var.var == "RET_VAL" {
        return Some((
            "RET_VAL is the function's result and keeps its name".into(),
            false,
        ));
    }
    if let Some(formal) = &var.named_by {
        return Some((
            format!(
                "{} is a member of a STRUCT passed whole to {formal}, and S7-SCL calls it as that member is called: name {formal} instead",
                var.var
            ),
            false,
        ));
    }
    None
}

fn reason_with(name: &str, var: &Variable, found: Option<&Variable>) -> Option<(String, bool)> {
    if let Some(found) = found {
        let parent = var.parent();
        let place = match (var.is_symbol(), parent.is_empty()) {
            (true, _) => "symbol table",
            (false, true) => "block",
            (false, false) => "STRUCT",
        };
        return Some((
            format!(
                "'{name}' is taken in the {place} by {} ({})",
                found.var, found.name
            ),
            true,
        ));
    }
    if var.shown_leaf() == name {
        return Some((format!("{} is named '{name}' already", var.var), false));
    }
    None
}

/// Where each variable's names are in a list, for checking a proposed
/// name without walking the list. A variable's entry follows its name when
/// an accepted name changes it; old entries stay and are checked against
/// the variable's current name, so a lookup never returns a stale clash.
#[derive(Default)]
pub struct VariableIndex {
    by_position: std::collections::HashMap<String, usize>,
    by_shown: std::collections::HashMap<(String, String), Vec<usize>>,
    by_var_leaf: std::collections::HashMap<(String, String), Vec<usize>>,
}

impl VariableIndex {
    pub fn new(variables: &[Variable]) -> Self {
        let mut index = Self::default();
        for (at, var) in variables.iter().enumerate() {
            index.by_position.entry(var.var.clone()).or_insert(at);
            index.add_name(at, var);
        }
        index
    }

    /// Adds variable `var`'s current name at `at`; called again when an
    /// accepted name changes it.
    pub fn add_name(&mut self, at: usize, var: &Variable) {
        self.by_position.entry(var.var.clone()).or_insert(at);
        let parent = var.parent().to_owned();
        self.by_shown
            .entry((parent.clone(), var.shown_leaf().to_ascii_lowercase()))
            .or_default()
            .push(at);
        self.by_var_leaf
            .entry((parent, var.var_leaf().to_ascii_lowercase()))
            .or_default()
            .push(at);
    }

    pub fn position(&self, var: &str) -> Option<usize> {
        self.by_position.get(var).copied()
    }

    fn find_collision<'a>(
        &self,
        name: &str,
        var: &Variable,
        variables: &'a [Variable],
    ) -> Option<&'a Variable> {
        let parent = var.parent();
        let lower = name.to_ascii_lowercase();
        let key = (parent.to_owned(), lower);
        let mut best: Option<usize> = None;
        for at in self
            .by_shown
            .get(&key)
            .into_iter()
            .flatten()
            .chain(self.by_var_leaf.get(&key).into_iter().flatten())
        {
            let Some(other) = variables.get(*at) else {
                continue;
            };
            if other.var != var.var
                && other.parent() == parent
                && (other.shown_leaf().eq_ignore_ascii_case(name)
                    || other.var_leaf().eq_ignore_ascii_case(name))
                && best.is_none_or(|seen| *at < seen)
            {
                best = Some(*at);
            }
        }
        best.and_then(|at| variables.get(at))
    }
}

/// A name the checks take for `var` in place of the refused `name`: a
/// better word for a predefined one (`En` → `Enable`), the name cleaned
/// (no `_` at the end or twice, `INT_TO_REAL` → `IntToReal`, `M10` →
/// `M_10`, cut to 24 characters), then with `Value` or `No` after it, or
/// a number for a name taken.
fn replacement(name: &str, var: &Variable, variables: &[Variable]) -> Option<String> {
    candidates(name, var)
        .into_iter()
        .filter(|other| other != name && !other.is_empty())
        .find(|other| reason(other, var, variables).is_none())
}

/// The better word for a predefined name, where `Value` after it reads
/// badly (`EnValue`) or a block kind's number is meant (`DbNo`).
const BETTER: &[(&str, &str)] = &[
    ("EN", "Enable"),
    ("ENO", "EnableOut"),
    ("DT", "DateTime"),
    ("TOD", "TimeOfDay"),
    ("OK", "IsOk"),
    ("MIN", "Minimum"),
    ("MAX", "Maximum"),
    ("SQR", "Square"),
    ("SQRT", "SquareRoot"),
    ("TITLE", "TitleText"),
    ("NAME", "NameText"),
    ("AUTHOR", "AuthorName"),
    ("FAMILY", "FamilyName"),
    ("VERSION", "VersionNo"),
    ("NETWORK", "NetworkNo"),
];

/// The names [`replacement`] tries for `name`, best first.
fn candidates(name: &str, var: &Variable) -> Vec<String> {
    if operand_symbol(var) {
        let text: String = name
            .trim()
            .chars()
            .map(|c| if c == '"' { '\'' } else { c })
            .filter(|c| (' '..='~').contains(c))
            .collect();
        return vec![cut(text.trim())];
    }
    let upper = name.to_ascii_uppercase();
    let mut found = Vec::new();
    if let Some((_, better)) = BETTER.iter().find(|(word, _)| *word == upper) {
        found.push((*better).to_owned());
    }
    let cleaned = cleaned(name);
    let joined = joined(&cleaned);
    if BLOCK_KINDS.contains(&upper.as_str()) {
        found.push(format!("{joined}No"));
    }
    if looks_like_address(name) {
        let digits = name.find(|c: char| c.is_ascii_digit()).unwrap_or(0);
        found.push(format!("{}_{}", &name[..digits], &name[digits..]));
    }
    found.push(cut(&cleaned));
    found.push(cut(&joined));
    let base: String = cut(&cleaned).chars().take(MAX_LEN - 1).collect();
    let numbered = (2..10).map(|n| format!("{base}{n}"));
    let valued = cut(&format!("{joined}Value"));
    // a name refused only as taken wants a number (`Speed2`), a
    // predefined word a longer one (`WordValue`)
    match identifier_refusal(name).is_none() && !looks_like_address(name) {
        true => {
            found.extend(numbered);
            found.push(valued);
        }
        false => {
            found.push(valued);
            found.extend(numbered);
        }
    }
    found
}

/// `name` as an identifier: a character it cannot hold is a `_`, two `_`
/// are one, none ends it, a digit first gets an `N` before it.
fn cleaned(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        let c = match c.is_ascii_alphanumeric() {
            true => c,
            false => '_',
        };
        if !(c == '_' && out.ends_with('_')) {
            out.push(c);
        }
    }
    let out = out.trim_end_matches('_');
    match out.starts_with(|c: char| c.is_ascii_digit()) {
        true => format!("N{out}"),
        false => out.to_owned(),
    }
}

/// `INT_TO_REAL` as `IntToReal`, `Time` as it is: each part between `_`
/// with its first letter upper, a part written all in capitals in lower
/// case after it.
fn joined(name: &str) -> String {
    name.split('_')
        .filter(|part| !part.is_empty())
        .map(|part| {
            let rest = match part.chars().any(|c| c.is_ascii_lowercase()) {
                true => part[1..].to_owned(),
                false => part[1..].to_ascii_lowercase(),
            };
            format!("{}{rest}", part[..1].to_ascii_uppercase())
        })
        .collect()
}

/// `name` cut to the longest a name may be, no `_` left at the end.
fn cut(name: &str) -> String {
    let end = name
        .char_indices()
        .nth(MAX_LEN)
        .map_or(name.len(), |(at, _)| at);
    name[..end].trim_end_matches('_').to_owned()
}

/// A symbol of an operand (I, Q, M, PI, PQ, T, C): the sources name it
/// in quotes, so it takes the symbol table's text, as an IO list's tags
/// are written (`DA.N0101-S1_RQ`, `X5:32 ESTOP`). A block's symbol keeps
/// the identifier: it names the build's files too.
fn operand_symbol(var: &Variable) -> bool {
    let width = crate::symbols::symbol_type(&var.var);
    var.is_symbol() && SYMBOL_TYPES.iter().any(|(w, _)| *w == width)
}

/// Why `name` cannot be an S7-SCL identifier.
pub(crate) fn identifier_refusal(name: &str) -> Option<String> {
    let identifier = name
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    if !identifier {
        return Some(format!(
            "'{name}' is not an identifier: a letter or _ first, then letters, digits and _"
        ));
    }
    if name.contains("__") {
        return Some(format!("'{name}': two _ in a row are not allowed"));
    }
    // holdout D: the agent's `Time_` (TIME is a keyword) gave "Identifier
    // missing or invalid" at its column in FC242's VAR_INPUT and FC247's
    // `.Time_`, and DB204, DB212 holding it wrote no block
    if name.ends_with('_') {
        return Some(format!("'{name}': a _ cannot end a name"));
    }
    if name.len() > MAX_LEN {
        return Some(format!("'{name}' is longer than {MAX_LEN} characters"));
    }
    if RESERVED.iter().any(|word| word.eq_ignore_ascii_case(name)) {
        return Some(format!("'{name}' is a keyword or type of S7-SCL"));
    }
    if BLOCK_KINDS
        .iter()
        .any(|kind| kind.eq_ignore_ascii_case(name))
    {
        return Some(format!(
            "'{name}' is a block kind, a predefined name of S7-SCL"
        ));
    }
    if BLOCK_ATTRIBUTES
        .iter()
        .any(|word| word.eq_ignore_ascii_case(name))
    {
        return Some(format!(
            "'{name}' is a block attribute, a predefined name of STEP 7"
        ));
    }
    if STANDARD_FUNCTIONS
        .iter()
        .any(|word| word.eq_ignore_ascii_case(name))
        || is_conversion(name)
    {
        return Some(format!("'{name}' is a standard function of S7-SCL"));
    }
    None
}

/// Why `name` cannot be a symbol's text in the symbol table: 24
/// characters at most, printable ASCII (the SDF the build writes is one
/// code page, and other characters are not proven yet) without the
/// quote that delimits it, no space at either end.
fn symbol_text_refusal(name: &str) -> Option<String> {
    if name.is_empty() || name.trim() != name {
        return Some(format!(
            "'{name}': a symbol starts and ends with a character other than a space"
        ));
    }
    if let Some(c) = name
        .chars()
        .find(|&c| !(' '..='~').contains(&c) || c == '"')
    {
        return Some(format!(
            "'{name}': a symbol holds printable ASCII characters other than \", not {c:?}"
        ));
    }
    if name.len() > MAX_LEN {
        return Some(format!("'{name}' is longer than {MAX_LEN} characters"));
    }
    None
}

/// The names the checks refuse, by class, as a part of the export's
/// `INDEX.md`: written from the lists [`refusal`] reads, so the agent sees
/// before a dry run what it would refuse.
pub fn refused_names_md() -> String {
    let list = |words: &[&str]| words.join(", ");
    format!(
        "\n## Names the checks refuse\n\n\
         `rename` and `propose` refuse these as the name of a variable, a DB member or a block's \
         symbol, in any case; each refusal ends with a name they take (`'En' is a keyword or type \
         of S7-SCL; try 'Enable'`).\n\n\
         - Keywords and types of S7-SCL: {}.\n\
         - Standard functions: {}.\n\
         - Conversions `A_TO_B` between any two of {} (`INT_TO_REAL`, `Word_To_Int`).\n\
         - Block kinds: {}.\n\
         - Block attributes: {}.\n\
         - Addresses: the letters of an area or a block kind followed by digits only (`M10`, `t1`, \
         `DB5`, `PIW256`; `Motor1` is a name): {}.\n\
         - Form: a letter or `_` first, then letters, digits and `_`; at most {MAX_LEN} characters; \
         no `_` at the end, no two `_` in a row.\n\
         - Taken: a name is one of its kind in the block, among a STRUCT's members, among the \
         program's symbols (any case).\n\
         - A symbol of an operand (I, Q, M, PI, PQ, T, C) is quoted in the sources: any printable \
         ASCII text of at most {MAX_LEN} characters without `\"`, no space at either end.\n",
        list(RESERVED),
        list(STANDARD_FUNCTIONS),
        list(CONVERTED),
        list(BLOCK_KINDS),
        list(BLOCK_ATTRIBUTES),
        list(ADDRESS_PREFIXES),
    )
}

/// Whether `name` with `comment` only gives `var` a new comment: the name
/// it has already, a comment other than `current`. That is taken as a
/// name.
pub fn comment_only(name: &str, comment: &str, var: &Variable, current: &str) -> bool {
    let comment = super::super::names::one_line(comment);
    var.shown_leaf() == name && comment.is_some_and(|c| c != current)
}

/// The data types the symbol table lets an address of each width take, by
/// the type of its width ([`symbol_type`](crate::symbols::symbol_type)).
/// `TIME_OF_DAY` for a double word is left out: no oracle run of ours has
/// one yet.
const SYMBOL_TYPES: &[(&str, &[&str])] = &[
    ("BOOL", &["BOOL"]),
    ("BYTE", &["BYTE", "CHAR"]),
    ("WORD", &["WORD", "INT", "S5TIME", "DATE"]),
    ("DWORD", &["DWORD", "DINT", "REAL", "TIME"]),
    ("TIMER", &["TIMER"]),
    ("COUNTER", &["COUNTER"]),
];

/// Data type `ty` as symbol `var` takes it (upper case), or why it
/// cannot: only a symbol has one given with its name, an operand symbol
/// takes one its address's width holds, and a block symbol takes only
/// its own kind (`FB`, `FC`, `DB`).
pub fn symbol_data_type(ty: &str, var: &Variable) -> Result<String, String> {
    if !var.is_symbol() {
        return Err(format!(
            "{} is a block's variable: its type is declared, only a symbol takes --type",
            var.var
        ));
    }
    let width = crate::symbols::symbol_type(&var.var);
    let ty = ty.trim().to_ascii_uppercase();
    let Some((_, types)) = SYMBOL_TYPES.iter().find(|(w, _)| *w == width) else {
        if !width.is_empty() && ty == width {
            return Ok(ty);
        }
        return Err(format!("{} is a block: its type is its kind", var.var));
    };
    match types.contains(&ty.as_str()) {
        true => Ok(ty),
        false => Err(format!("{} holds {}, not {ty}", var.var, types.join(", "))),
    }
}

/// The longest comment of a symbol: the comment field of the symbol
/// table, 80 characters in SYMLIST and in a STEP 7 SDF export.
const SYMBOL_COMMENT: usize = 80;

/// Why `comment` cannot be `var`'s: a symbol's comment longer than the
/// table holds.
pub fn comment_refusal(comment: &str, var: &Variable) -> Option<String> {
    let comment = super::super::names::one_line(comment)?;
    let length = comment.chars().count();
    (var.is_symbol() && length > SYMBOL_COMMENT).then(|| {
        format!(
            "a symbol's comment holds {SYMBOL_COMMENT} characters, this one has {length}: \
             give the name again with a shorter comment"
        )
    })
}

/// The operand areas and block kinds a name followed by a number would be
/// read as, English and German mnemonics: such a name is an address to
/// the compiler (an SCL source naming a variable `c1` or `t1` compiled to
/// no block in our oracle runs).
const ADDRESS_PREFIXES: &[&str] = &[
    "A", "AB", "AD", "AW", "C", "DB", "DBB", "DBD", "DBW", "DBX", "DI", "DIB", "DID", "DIW", "DIX",
    "E", "EB", "ED", "EW", "FB", "FC", "I", "IB", "ID", "IW", "L", "LB", "LD", "LW", "M", "MB",
    "MD", "MW", "OB", "PAB", "PAD", "PAW", "PEB", "PED", "PEW", "PIB", "PID", "PIW", "PQB", "PQD",
    "PQW", "Q", "QB", "QD", "QW", "SFB", "SFC", "T", "UDT", "VAT", "Z",
];

/// `M10`, `t1`, `DB5`: letters of an area or block kind, then digits.
fn looks_like_address(name: &str) -> bool {
    let digits = name
        .find(|c: char| c.is_ascii_digit())
        .unwrap_or(name.len());
    let (letters, number) = name.split_at(digits);
    !number.is_empty()
        && number.chars().all(|c| c.is_ascii_digit())
        && ADDRESS_PREFIXES
            .iter()
            .any(|prefix| prefix.eq_ignore_ascii_case(letters))
}

/// Why proposal `row` cannot be taken in the block `list` describes now,
/// under the accepted `names`.
pub fn stale(row: &NameRow, list: &[Variable], names: &Names) -> Option<String> {
    let current = names.comment(&row.var.block, &row.var.var);
    match list.iter().find(|v| v.var == row.var.var) {
        Some(var) => refusal(&row.name, var, list)
            .filter(|_| !comment_only(&row.name, &row.comment, var, current)),
        None => Some(format!("{} has no variable {}", row.var.block, row.var.var)),
    }
}

/// [`stale`] with the list's index, so a batch over a large block checks
/// each proposal in the time of its own name.
pub fn stale_indexed(
    row: &NameRow,
    list: &[Variable],
    names: &Names,
    index: &VariableIndex,
) -> Option<String> {
    let Some(at) = index.position(&row.var.var) else {
        return Some(format!("{} has no variable {}", row.var.block, row.var.var));
    };
    let Some(var) = list.get(at) else {
        return Some(format!("{} has no variable {}", row.var.block, row.var.var));
    };
    let current = names.comment(&row.var.block, &row.var.var);
    if comment_only(&row.name, &row.comment, var, current) {
        return None;
    }
    refusal_indexed(&row.name, var, list, index)
}

#[cfg(test)]
mod tests {
    use super::{comment_refusal, refusal, symbol_data_type};
    use crate::project::variables::Variable;

    fn variable(var: &str, name: &str) -> Variable {
        Variable {
            var: var.into(),
            section: "VAR",
            declared: var.into(),
            name: name.into(),
            ty: "INT".into(),
            named_by: None,
        }
    }

    fn symbol(var: &str, name: &str) -> Variable {
        Variable {
            section: crate::project::names::SYMBOL,
            ..variable(var, name)
        }
    }

    #[test]
    fn a_symbol_name_proposed_for_another_operand_is_refused() {
        let waiting = [("I 0.0".to_owned(), "RecFieldEStop".to_owned())];
        let why =
            super::proposed_elsewhere("recfieldestop", &symbol("M 102.1", "M 102.1"), &waiting);
        assert!(why.is_some_and(|w| w.contains("I 0.0")));
        // the operand's own proposal again, another name, a block variable
        assert!(
            super::proposed_elsewhere("RecFieldEStop", &symbol("I 0.0", "I 0.0"), &waiting)
                .is_none()
        );
        assert!(
            super::proposed_elsewhere("Other", &symbol("M 102.1", "M 102.1"), &waiting).is_none()
        );
        assert!(
            super::proposed_elsewhere("RecFieldEStop", &variable("STAT1", "STAT1"), &waiting)
                .is_none()
        );
    }

    #[test]
    fn a_symbol_takes_a_type_its_width_holds() {
        // (variable, type asked, taken or the start of the refusal)
        let cases = [
            (symbol("MW 12", "MW 12"), "int", Ok("INT")),
            (symbol("MW 12", "MW 12"), "WORD", Ok("WORD")),
            (symbol("MW 12", "MW 12"), "S5TIME", Ok("S5TIME")),
            (symbol("MD 20", "MD 20"), "real", Ok("REAL")),
            (symbol("MD 20", "MD 20"), "INT", Err("MD 20 holds DWORD")),
            (symbol("MB 3", "MB 3"), "CHAR", Ok("CHAR")),
            (symbol("M 1.0", "M 1.0"), "BYTE", Err("M 1.0 holds BOOL")),
            (symbol("T 4", "T 4"), "TIMER", Ok("TIMER")),
            (symbol("FB 10", "FB 10"), "FB", Ok("FB")),
            (symbol("FB 10", "FB 10"), "fb", Ok("FB")),
            (symbol("FB 10", "FB 10"), "FC", Err("FB 10 is a block")),
            (symbol("FB 10", "FB 10"), "", Err("FB 10 is a block")),
            (symbol("FC 7", "FC 7"), " fc ", Ok("FC")),
            (symbol("FC 7", "FC 7"), "INT", Err("FC 7 is a block")),
            (symbol("DB 5", "DB 5"), "db", Ok("DB")),
            (symbol("DB 5", "DB 5"), "WORD", Err("DB 5 is a block")),
            (variable("STAT1", "STAT1"), "INT", Err("STAT1 is a block's")),
        ];
        for (var, ty, want) in cases {
            let got = symbol_data_type(ty, &var);
            match (&got, want) {
                (Ok(got), Ok(want)) => assert_eq!(got, want, "{} {ty}", var.var),
                (Err(why), Err(start)) => assert!(why.starts_with(start), "{why}"),
                _ => panic!("{} {ty}: {got:?}", var.var),
            }
        }
    }

    #[test]
    fn names_a_variable_can_take() {
        let block = [
            variable("IN0", "start"),
            variable("STAT1", "STAT1"),
            variable("RET_VAL", "RET_VAL"),
            variable("STAT1.STAT2", "STAT1.STAT2"),
            variable("STAT1.STAT3", "STAT1.ready"),
            symbol("M 10.3", "M 10.3"),
            symbol("Q 4.0", "pump_on"),
        ];
        // (variable index, name, refused)
        let cases = [
            (1, "speed", false),
            (1, "_x1", false),
            (1, "MotorSpeedSetpointValue1", false),
            (1, "MotorSpeedSetpointValue12", true),
            (1, "1x", true),
            (1, "a b", true),
            (1, "a__b", true),
            (
                1,
                "\u{441}\u{43a}\u{43e}\u{440}\u{43e}\u{441}\u{442}\u{44c}",
                true,
            ),
            (1, "Int", true),
            (1, "end_if", true),
            (1, "Min", true),
            (1, "sqrt", true),
            (1, "Concat", true),
            (1, "Int_To_Dint", true),
            (1, "TIME_TO_DINT", true),
            (1, "MinSec", false),
            (1, "Len", false),
            (1, "Floor", false),
            (1, "Feed_To_Tank", false),
            (1, "START", true),
            (1, "in0", true),
            (1, "STAT1", true),
            (0, "start", true),
            (0, "Start", false),
            (2, "result", true),
            // a member among its siblings, not the block's variables
            (3, "start", false),
            (3, "ready", true),
            (3, "STAT3", true),
            (3, "STAT1", false),
            (4, "ready", true),
            (4, "busy", false),
            // an address to the compiler
            (1, "M10", true),
            (1, "t1", true),
            (1, "db5", true),
            (1, "Motor1", false),
            (1, "M10x", false),
            // a block kind bare (lq42a, lq42b); an area's letters compile
            (1, "Db", true),
            (1, "db", true),
            (1, "DI", true),
            (1, "Fb", true),
            (1, "SFC", true),
            (1, "Sdb", true),
            (1, "UDT", true),
            (1, "OB", true),
            (1, "Ab", false),
            (1, "Id", false),
            (1, "Ex", false),
            (1, "PEW", false),
            (1, "DBW", false),
            (1, "T", false),
            (1, "Dbase", false),
            // a block header's attribute (lq43); the other header words compile
            (1, "Title", true),
            (1, "NAME", true),
            (1, "version", true),
            (1, "Author", true),
            (1, "Family", true),
            (1, "Network", true),
            (1, "Unlinked", true),
            (1, "Read_only", true),
            (1, "Non_Retain", true),
            (1, "Code", false),
            (1, "Data", false),
            (1, "Block", false),
            (1, "Header", false),
            (1, "Comment", false),
            (1, "TitleText", false),
            (1, "s5t", true),
            // a _ at the end (holdout D `Time_`); first or inside it compiles
            (1, "Time_", true),
            (1, "_", true),
            (1, "_Time", false),
            (1, "Time_1", false),
            // a symbol among the program's symbols, its key no path
            (5, "pump_on", true),
            (5, "fill_valve", false),
            (5, "M_10_3", false),
            (6, "pump_on", true),
            (6, "Pump_On", false),
            // an operand's symbol is quoted: the symbol table's text
            (6, "AB.C0203XY-XY-K1_ZZ", false),
            (6, "X5:32 ESTOP", false),
            (6, "a__b", false),
            (6, "END_IF", false),
            (6, " pump", true),
            (6, "pump\"on", true),
            (6, "\u{43d}\u{430}\u{441}\u{43e}\u{441}", true),
            (6, "X5:32_ESTOP_CONTACTOR_ON", false),
            (6, "X5:32_ESTOP_CONTACTOR_ON1", true),
            (6, "M10", true),
            (6, "M 10.3", true),
        ];
        for (index, name, refused) in cases {
            let got = refusal(name, &block[index], &block);
            assert_eq!(got.is_some(), refused, "{name}: {got:?}");
        }
    }

    /// A refusal of the name itself ends with a name the checks take; one
    /// of RET_VAL or the name a variable has already names none.
    #[test]
    fn a_refused_name_comes_with_one_taken() {
        let block = [
            variable("STAT1", "STAT1"),
            variable("STAT2", "speed"),
            symbol("I 0.0", "I 0.0"),
            variable("RET_VAL", "RET_VAL"),
        ];
        // (variable index, name refused, the name offered)
        let cases = [
            (0, "En", "Enable"),
            (0, "ENO", "EnableOut"),
            (0, "Dt", "DateTime"),
            (0, "Tod", "TimeOfDay"),
            (0, "Word", "WordValue"),
            (0, "CONCAT", "ConcatValue"),
            (0, "Min", "Minimum"),
            (0, "Time_", "TimeValue"),
            (0, "Level_", "Level"),
            (0, "a__b", "a_b"),
            (0, "INT_TO_REAL", "IntToReal"),
            (0, "Read_only", "ReadOnly"),
            (0, "Db", "DbNo"),
            (0, "Title", "TitleText"),
            (0, "M10", "M_10"),
            (0, "speed", "speed2"),
            (0, "MotorSpeedSetpointValue12", "MotorSpeedSetpointValue1"),
            (0, "1x", "N1x"),
            (2, " pump", "pump"),
            (2, "pump\"on", "pump'on"),
        ];
        for (index, name, want) in cases {
            let why = refusal(name, &block[index], &block).expect(name);
            assert!(why.ends_with(&format!("; try '{want}'")), "{name}: {why}");
            assert!(refusal(want, &block[index], &block).is_none(), "{want}");
        }
        for (index, name) in [(3, "Result"), (1, "speed")] {
            let why = refusal(name, &block[index], &block).expect(name);
            assert!(!why.contains("try"), "{why}");
        }
    }

    /// INDEX.md's list is drawn from the checks' own lists: a word of
    /// every class stands in it.
    #[test]
    fn the_list_of_refused_names_holds_every_class() {
        let text = super::refused_names_md();
        for word in [
            "END_IF",
            "CONCAT",
            "BCD",
            "UDT",
            "TITLE",
            "PIW",
            "24 characters",
        ] {
            assert!(text.contains(word), "{word}: {text}");
        }
    }

    #[test]
    fn a_symbols_comment_fits_the_table() {
        let long = "x".repeat(81);
        assert!(comment_refusal(&long, &symbol("M 1.0", "m")).is_some());
        assert!(comment_refusal(&long[1..], &symbol("M 1.0", "m")).is_none());
        assert!(comment_refusal(&long, &variable("STAT1", "speed")).is_none());
    }

    #[test]
    fn a_member_a_callee_names_is_named_there() {
        let member = Variable {
            named_by: Some("OUT1.OUT4 of FC7".into()),
            ..variable("TEMP5.TEMP8", "TEMP5.OUT4")
        };
        let why = refusal("offset", &member, std::slice::from_ref(&member)).expect("refused");
        assert!(why.contains("name OUT1.OUT4 of FC7 instead"), "{why}");
    }

    /// A proposal made before a rule existed (FC109 OUT1 as `Min`, the
    /// standard function MIN) is stale today: `recheck` lists it and
    /// `build --proposed` leaves it out.
    #[test]
    fn a_proposal_of_a_refused_name_is_stale() {
        use sclbench_db::{NameSource, VarRef};
        let list = [variable("OUT1", "OUT1")];
        for name in ["Min", "MIN", "min", "Abs", "limit", "INT_TO_REAL", "END_IF"] {
            let row = sclbench_db::NameRow {
                id: 1,
                var: VarRef {
                    program: "00000001".into(),
                    block: "FC109".into(),
                    var: "OUT1".into(),
                },
                name: name.into(),
                comment: String::new(),
                why: String::new(),
                source: NameSource::Agent,
                status: sclbench_db::NameStatus::Proposed,
                at: String::new(),
                superseded_by: None,
                data_type: String::new(),
            };
            let why = super::stale(&row, &list, &crate::project::names::NONE);
            assert!(why.is_some(), "{name} must be stale");
        }
        let ok = sclbench_db::NameRow {
            name: "minimum".into(),
            ..sclbench_db::NameRow {
                id: 1,
                var: VarRef {
                    program: "00000001".into(),
                    block: "FC109".into(),
                    var: "OUT1".into(),
                },
                name: String::new(),
                comment: String::new(),
                why: String::new(),
                source: NameSource::Agent,
                status: sclbench_db::NameStatus::Proposed,
                at: String::new(),
                superseded_by: None,
                data_type: String::new(),
            }
        };
        assert!(super::stale(&ok, &list, &crate::project::names::NONE).is_none());
    }
}
