//! German (SIMATIC) STL mnemonics translated to English (IEC) ones, over
//! the bytes of one source block. The table is the German/English list of
//! the STL manual, operations and operand areas apart: a letter run in an
//! operation position is an operation, one in an operand position is an
//! area, so `A 1.0` can become `Q 1.0` while `UW` becomes `AW`. Everything
//! outside the code between BEGIN and END is copied byte for byte.

use sclbench_decl::{Comments, Kind, lexeme_at, lexemes};
use std::collections::{BTreeMap, BTreeSet};

/// One translation of a block's source bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Translation {
    /// The translated bytes, with everything outside changed tokens original.
    pub bytes: Vec<u8>,
    /// Statements that had at least one changed operation or operand.
    pub statements_changed: usize,
    /// Counts per changed pair, German -> English.
    pub pairs: BTreeMap<(String, String), usize>,
    /// The byte ranges replaced, in input order; applying them to the
    /// input bytes gives `bytes` again.
    pub replacements: Vec<Replacement>,
}

/// One replaced range of the input bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Replacement {
    /// First replaced byte in the input.
    pub start: usize,
    /// Byte after the last replaced byte.
    pub end: usize,
    /// The English token written in place of that range.
    pub text: String,
}

/// A refusal, with the line in the input bytes (1-based).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TranslationError {
    pub line: usize,
    pub message: String,
}

/// Operations from the German/English table of the STL manual. Rows whose
/// German and English spellings agree are kept too, so the table itself says
/// what is known; the first token of a row is its operation mnemonic.
const OPERATIONS: &[(&str, &str)] = &[
    ("+", "+"),
    ("=", "="),
    (")", ")"),
    ("+AR1", "+AR1"),
    ("+AR2", "+AR2"),
    ("+D", "+D"),
    ("-D", "-D"),
    ("*D", "*D"),
    ("/D", "/D"),
    ("?D", "?D"),
    ("+I", "+I"),
    ("-I", "-I"),
    ("*I", "*I"),
    ("/I", "/I"),
    ("?I", "?I"),
    ("+R", "+R"),
    ("-R", "-R"),
    ("*R", "*R"),
    ("/R", "/R"),
    ("?R", "?R"),
    ("==D", "==D"),
    ("<>D", "<>D"),
    (">D", ">D"),
    ("<D", "<D"),
    (">=D", ">=D"),
    ("<=D", "<=D"),
    ("==I", "==I"),
    ("<>I", "<>I"),
    (">I", ">I"),
    ("<I", "<I"),
    (">=I", ">=I"),
    ("<=I", "<=I"),
    ("==R", "==R"),
    ("<>R", "<>R"),
    (">R", ">R"),
    ("<R", "<R"),
    (">=R", ">=R"),
    ("<=R", "<=R"),
    ("ABS", "ABS"),
    ("ACOS", "ACOS"),
    ("ASIN", "ASIN"),
    ("ATAN", "ATAN"),
    ("AUF", "OPN"),
    ("BE", "BE"),
    ("BEA", "BEU"),
    ("BEB", "BEC"),
    ("BLD", "BLD"),
    ("BTD", "BTD"),
    ("BTI", "BTI"),
    ("CALL", "CALL"),
    ("CC", "CC"),
    ("CLR", "CLR"),
    ("COS", "COS"),
    ("DEC", "DEC"),
    ("DTB", "DTB"),
    ("DTR", "DTR"),
    ("ENT", "ENT"),
    ("EXP", "EXP"),
    ("FN", "FN"),
    ("FP", "FP"),
    ("FR", "FR"),
    ("INC", "INC"),
    ("INVD", "INVD"),
    ("INVI", "INVI"),
    ("ITB", "ITB"),
    ("ITD", "ITD"),
    ("L", "L"),
    ("L DBLG", "L DBLG"),
    ("L DBNO", "L DBNO"),
    ("L DILG", "L DILG"),
    ("L DINO", "L DINO"),
    ("L STW", "L STW"),
    ("LAR1", "LAR1"),
    ("LAR1 <D>", "LAR1 <D>"),
    ("LAR1 AR2", "LAR1 AR2"),
    ("LAR2", "LAR2"),
    ("LAR2 <D>", "LAR2 <D>"),
    ("LC", "LC"),
    ("LEAVE", "LEAVE"),
    ("LN", "LN"),
    ("LOOP", "LOOP"),
    ("MCR(", "MCR("),
    (")MCR", ")MCR"),
    ("MCRA", "MCRA"),
    ("MCRD", "MCRD"),
    ("MOD", "MOD"),
    ("NEGD", "NEGD"),
    ("NEGI", "NEGI"),
    ("NEGR", "NEGR"),
    ("NOP 0", "NOP 0"),
    ("NOP 1", "NOP 1"),
    ("NOT", "NOT"),
    ("O", "O"),
    ("O(", "O("),
    ("OD", "OD"),
    ("ON", "ON"),
    ("ON(", "ON("),
    ("OW", "OW"),
    ("POP", "POP"),
    ("PUSH", "PUSH"),
    ("R", "R"),
    ("RLD", "RLD"),
    ("RLDA", "RLDA"),
    ("RND", "RND"),
    ("RND+", "RND+"),
    ("RND-", "RND-"),
    ("RRD", "RRD"),
    ("RRDA", "RRDA"),
    ("S", "S"),
    ("SA", "SF"),
    ("SAVE", "SAVE"),
    ("SE", "SD"),
    ("SET", "SET"),
    ("SI", "SP"),
    ("SIN", "SIN"),
    ("SLD", "SLD"),
    ("SLW", "SLW"),
    ("SPA", "JU"),
    ("SPB", "JC"),
    ("SPBB", "JCB"),
    ("SPBI", "JBI"),
    ("SPBIN", "JNBI"),
    ("SPBN", "JCN"),
    ("SPBNB", "JNB"),
    ("SPL", "JL"),
    ("SPM", "JM"),
    ("SPMZ", "JMZ"),
    ("SPN", "JN"),
    ("SPO", "JO"),
    ("SPP", "JP"),
    ("SPPZ", "JPZ"),
    ("SPS", "JOS"),
    ("SPU", "JUO"),
    ("SPZ", "JZ"),
    ("SQR", "SQR"),
    ("SQRT", "SQRT"),
    ("SRD", "SRD"),
    ("SRW", "SRW"),
    ("SS", "SS"),
    ("SSD", "SSD"),
    ("SSI", "SSI"),
    ("SV", "SE"),
    ("T", "T"),
    ("T STW", "T STW"),
    ("TAD", "CAD"),
    ("TAK", "TAK"),
    ("TAN", "TAN"),
    ("TAR", "CAR"),
    ("TAR1", "TAR1"),
    ("TAR2", "TAR2"),
    ("TAW", "CAW"),
    ("TDB", "CDB"),
    ("TRUNC", "TRUNC"),
    ("U", "A"),
    ("U(", "A("),
    ("UC", "UC"),
    ("UD", "AD"),
    ("UN", "AN"),
    ("UN(", "AN("),
    ("UW", "AW"),
    ("X", "X"),
    ("X(", "X("),
    ("XN", "XN"),
    ("XN(", "XN("),
    ("XOD", "XOD"),
    ("XOW", "XOW"),
    ("ZR", "CD"),
    ("ZV", "CU"),
];

/// Operand areas and status bits from the same manual list. The left side
/// is German, the right side English; `E` -> `I`, `A` -> `Q`, `Z` -> `C`,
/// `BIE` -> `BR`.
const AREAS: &[(&str, &str)] = &[
    ("E", "I"),
    ("EB", "IB"),
    ("EW", "IW"),
    ("ED", "ID"),
    ("A", "Q"),
    ("AB", "QB"),
    ("AW", "QW"),
    ("AD", "QD"),
    ("PE", "PI"),
    ("PEB", "PIB"),
    ("PEW", "PIW"),
    ("PED", "PID"),
    ("PA", "PQ"),
    ("PAB", "PQB"),
    ("PAW", "PQW"),
    ("PAD", "PQD"),
    ("BIE", "BR"),
    ("VKE", "RLO"),
    ("A1", "CC1"),
    ("A0", "CC0"),
    ("Z", "C"),
    ("/ER", "/FC"),
];

/// Areas, status word bits and status conditions spelled alike in both languages.
const COMMON_AREAS: &[&str] = &[
    "M", "MB", "MW", "MD", "DBX", "DBB", "DBW", "DBD", "DIX", "DIB", "DIW", "DID", "L", "LB", "LW",
    "LD", "T", "DB", "DI", "OV", "OS", "UO", "OR", "STA",
];

/// Other operands the language spells in both: special registers, block
/// kinds, constants and the tail of an ANY pointer constant.
const COMMON_OPERANDS: &[&str] = &[
    "B", "W", "D", "AR1", "AR2", "STW", "DBLG", "DBNO", "DILG", "DINO", "TRUE", "FALSE", "NULL",
    "FC", "FB", "SFC", "SFB", "OB", "UDT", "VAT", "BYTE", "WORD", "DWORD", "VOID", "BOOL", "CHAR",
    "SINT", "INT", "DINT", "REAL", "USINT", "UINT", "UDINT", "STRING", "S5TIME", "TIME", "DATE",
    "TOD", "DT", "ANY", "POINTER",
];

/// Words before `#` that open a typed constant (base-10/base-16 numbers are
/// numbers before `#`), alike in both languages: the manuals write a counter
/// constant `C#`, never `Z#`, though the counter area is `Z` in German.
const CONSTANT_PREFIXES: &[&str] = &[
    "B", "W", "DW", "L", "T", "C", "S5T", "D", "TOD", "DATE", "TIME", "DT",
];

/// The jump operations, whose operand is a label and never translated.
const JUMPS: &[&str] = &[
    "SPA", "SPB", "SPBB", "SPBI", "SPBIN", "SPBN", "SPBNB", "SPL", "SPM", "SPMZ", "SPN", "SPO",
    "SPP", "SPPZ", "SPS", "SPU", "SPZ", "JU", "JC", "JCB", "JBI", "JNBI", "JCN", "JNB", "JL", "JM",
    "JMZ", "JN", "JO", "JP", "JPZ", "JOS", "JUO", "JZ", "LOOP",
];

/// Pointer area codes that mean the same in both languages (`P#P`, `P#M`,
/// `P#DBX`, ...). `P#E` and `P#A` go through [`AREAS`].
const COMMON_POINTER_AREAS: &[&str] = &["P"];

#[derive(Debug, Clone, Copy)]
struct Tok {
    kind: Kind,
    start: usize,
    end: usize,
}

#[derive(Debug, Clone)]
struct Event {
    stmt: usize,
    start: usize,
    end: usize,
    from: String,
    to: String,
}

enum OpClass {
    Common,
    German { to: &'static str, ambiguous: bool },
    English,
    Unknown,
}

fn operation_class(op: &str) -> OpClass {
    let mut de_to: Option<&'static str> = None;
    let mut en_seen = false;
    for &(de, en) in OPERATIONS {
        let de_tok = de.split_whitespace().next().unwrap_or(de);
        let en_tok = en.split_whitespace().next().unwrap_or(en);
        if de_tok == op {
            de_to = Some(en_tok);
        }
        if en_tok == op {
            en_seen = true;
        }
    }
    match (de_to, en_seen) {
        (Some(to), false) if to != op => OpClass::German {
            to,
            ambiguous: false,
        },
        (Some(to), true) if to != op => OpClass::German {
            to,
            ambiguous: true,
        },
        (Some(_), _) => OpClass::Common,
        (None, true) => OpClass::English,
        (None, false) => OpClass::Unknown,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AreaClass {
    Common,
    German(&'static str),
    English,
    Unknown,
}

fn area_class(area: &str) -> AreaClass {
    let mut de_to = None;
    let mut en = false;
    for &(g, e) in AREAS {
        if g == area {
            de_to = Some(e);
        }
        if e == area {
            en = true;
        }
    }
    if let Some(to) = de_to {
        return AreaClass::German(to);
    }
    if en {
        return AreaClass::English;
    }
    if COMMON_AREAS.contains(&area) {
        return AreaClass::Common;
    }
    AreaClass::Unknown
}

fn pointer_area_class(area: &str) -> AreaClass {
    if COMMON_POINTER_AREAS.contains(&area) {
        return AreaClass::Common;
    }
    area_class(area)
}

/// The longest area name that starts `text`, and its byte length. `A0` and
/// `A1` are status bits only as the whole operand; with an address after
/// them the area is `A` and the digits are its address.
fn area_prefix(
    text: &str,
    pointer: bool,
    next_is_dot: bool,
) -> Option<(AreaClass, &'static str, usize)> {
    let mut best: Option<(AreaClass, &'static str, usize)> = None;
    let mut consider = |name: &'static str| {
        if !pointer && (name == "A0" || name == "A1") && (text.len() != name.len() || next_is_dot) {
            return;
        }
        if text.starts_with(name) && best.is_none_or(|(_, _, len)| name.len() > len) {
            let class = if pointer {
                pointer_area_class(name)
            } else {
                area_class(name)
            };
            best = Some((class, name, name.len()));
        }
    };
    for &(g, e) in AREAS {
        consider(g);
        consider(e);
    }
    for &name in COMMON_AREAS {
        consider(name);
    }
    if pointer {
        for &name in COMMON_POINTER_AREAS {
            consider(name);
        }
    }
    best
}

impl TranslationError {
    fn new(line: usize, message: impl Into<String>) -> Self {
        Self {
            line,
            message: message.into(),
        }
    }
}

/// Translate the STL block in `input` from German mnemonics to English.
pub fn translate_german_stl(input: &[u8]) -> Result<Translation, Vec<TranslationError>> {
    let line_starts = line_starts(input);
    let line_of =
        |pos: usize| -> usize { line_starts.partition_point(|&start| start <= pos).max(1) };
    let (code_start, code_end) = match code_bounds(input, &line_of) {
        Ok(bounds) => bounds,
        Err(error) => return Err(vec![error]),
    };
    let code = &input[code_start..code_end];
    let protected = protected_lines(code);
    let tokens = tokenize(code, &protected);
    let mut parser = Parser {
        code,
        code_offset: code_start,
        tokens,
        i: 0,
        line_of: &line_of,
        errors: Vec::new(),
        events: Vec::new(),
        german: false,
        english: false,
        first_german_line: None,
        first_english: None,
        stmt: 0,
        next_stmt: 0,
        ambiguous: Vec::new(),
    };
    parser.parse();
    if !parser.errors.is_empty() {
        return Err(parser.errors);
    }
    if parser.german && parser.english {
        let (line, what) = parser
            .first_english
            .unwrap_or((1, "unknown token".to_owned()));
        let german_at = parser.first_german_line.unwrap_or(1);
        return Err(vec![TranslationError::new(
            line,
            format!("block mixes German and English ({what}; German at line {german_at})"),
        )]);
    }
    if parser.english {
        let (line, what) = parser
            .first_english
            .unwrap_or((1, "unknown token".to_owned()));
        return Err(vec![TranslationError::new(
            line,
            format!("block is already in English ({what})"),
        )]);
    }
    if !parser.german {
        if !parser.ambiguous.is_empty() {
            return Err(parser
                .ambiguous
                .into_iter()
                .map(|(line, op)| {
                    TranslationError::new(
                        line,
                        format!(
                            "ambiguous operation '{op}' (meaning differs in German and English, \
                             and no other German word decides it)"
                        ),
                    )
                })
                .collect());
        }
        return Ok(Translation {
            bytes: input.to_vec(),
            statements_changed: 0,
            pairs: BTreeMap::new(),
            replacements: Vec::new(),
        });
    }
    let mut events = parser.events;
    events.sort_by_key(|event| (event.start, event.end));
    let mut statements: BTreeSet<usize> = BTreeSet::new();
    let mut pairs: BTreeMap<(String, String), usize> = BTreeMap::new();
    let mut replacements = Vec::new();
    let mut out = Vec::with_capacity(input.len());
    let mut last = 0;
    for event in &events {
        let start = code_start + event.start;
        let end = code_start + event.end;
        if start >= end || end > code_end || start < last {
            let line = line_of(start.min(code_end));
            return Err(vec![TranslationError::new(
                line,
                "translator produced overlapping or out-of-range replacements",
            )]);
        }
        out.extend_from_slice(&input[last..start]);
        out.extend_from_slice(event.to.as_bytes());
        replacements.push(Replacement {
            start,
            end,
            text: event.to.clone(),
        });
        last = end;
        statements.insert(event.stmt);
        *pairs
            .entry((event.from.clone(), event.to.clone()))
            .or_default() += 1;
    }
    out.extend_from_slice(&input[last..]);
    Ok(Translation {
        bytes: out,
        statements_changed: statements.len(),
        pairs,
        replacements,
    })
}

fn line_starts(bytes: &[u8]) -> Vec<usize> {
    let mut starts = vec![0];
    for (i, &b) in bytes.iter().enumerate() {
        if b == b'\n' {
            starts.push(i + 1);
        }
    }
    starts
}

fn first_word(line: &[u8]) -> Option<&[u8]> {
    for lex in lexemes(line, Comments::All) {
        match lex.kind {
            Kind::Space | Kind::LineComment | Kind::BlockComment | Kind::Pragma => {}
            Kind::Word => return Some(&line[lex.start..lex.end]),
            _ => return None,
        }
    }
    None
}

fn code_bounds(
    input: &[u8],
    line_of: &impl Fn(usize) -> usize,
) -> Result<(usize, usize), TranslationError> {
    let mut begin: Option<(usize, usize)> = None;
    let mut pos = 0;
    while pos < input.len() {
        let end = input[pos..]
            .iter()
            .position(|&b| b == b'\n')
            .map_or(input.len(), |at| pos + at + 1);
        let line = &input[pos..end];
        if let Some(word) = first_word(line) {
            if begin.is_none() {
                if word.eq_ignore_ascii_case(b"BEGIN") {
                    begin = Some((end, line_of(pos)));
                }
            } else if (word.eq_ignore_ascii_case(b"END_FUNCTION_BLOCK")
                || word.eq_ignore_ascii_case(b"END_FUNCTION")
                || word.eq_ignore_ascii_case(b"END_ORGANIZATION_BLOCK"))
                && let Some((code_start, _)) = begin
            {
                return Ok((code_start, pos));
            }
        }
        pos = end;
    }
    match begin {
        None => Err(TranslationError::new(1, "no BEGIN line")),
        Some((_, line)) => Err(TranslationError::new(
            line,
            "no END_FUNCTION_BLOCK, END_FUNCTION or END_ORGANIZATION_BLOCK line",
        )),
    }
}

fn protected_lines(code: &[u8]) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut pos = 0;
    while pos < code.len() {
        let end = code[pos..]
            .iter()
            .position(|&b| b == b'\n')
            .map_or(code.len(), |at| pos + at + 1);
        if let Some(word) = first_word(&code[pos..end])
            && (word.eq_ignore_ascii_case(b"NETWORK") || word.eq_ignore_ascii_case(b"TITLE"))
        {
            out.push((pos, end));
        }
        pos = end;
    }
    out
}

fn tokenize(code: &[u8], protected: &[(usize, usize)]) -> Vec<Tok> {
    let mut out = Vec::new();
    let mut pos = 0;
    while pos < code.len() {
        if let Some((_, end)) = protected
            .iter()
            .find(|(start, end)| pos >= *start && pos < *end)
        {
            pos = *end;
            continue;
        }
        let lex = lexeme_at(code, pos, Comments::All);
        if !protected
            .iter()
            .any(|(start, end)| lex.start >= *start && lex.start < *end)
        {
            out.push(Tok {
                kind: lex.kind,
                start: lex.start,
                end: lex.end,
            });
        }
        pos = lex.end;
    }
    out
}

struct Parser<'a, F: Fn(usize) -> usize> {
    code: &'a [u8],
    code_offset: usize,
    tokens: Vec<Tok>,
    i: usize,
    line_of: &'a F,
    errors: Vec<TranslationError>,
    events: Vec<Event>,
    german: bool,
    english: bool,
    first_german_line: Option<usize>,
    first_english: Option<(usize, String)>,
    stmt: usize,
    next_stmt: usize,
    ambiguous: Vec<(usize, String)>,
}

impl<F: Fn(usize) -> usize> Parser<'_, F> {
    fn line_at(&self, code_pos: usize) -> usize {
        (self.line_of)(self.code_offset + code_pos)
    }

    fn skip_insignificant(&mut self) {
        while let Some(tok) = self.tokens.get(self.i) {
            match tok.kind {
                Kind::Space | Kind::LineComment | Kind::BlockComment | Kind::Pragma => self.i += 1,
                _ => break,
            }
        }
    }

    fn tok(&self) -> Option<Tok> {
        self.tokens.get(self.i).copied()
    }

    fn raw(&self, tok: Tok) -> &[u8] {
        &self.code[tok.start..tok.end]
    }

    fn is_punct(&self, tok: Tok, text: &[u8]) -> bool {
        tok.kind == Kind::Punct && self.raw(tok) == text
    }

    fn advance_to_byte(&mut self, pos: usize) {
        while let Some(tok) = self.tokens.get(self.i) {
            if tok.start < pos {
                self.i += 1;
            } else {
                break;
            }
        }
    }

    fn parse(&mut self) {
        while self.i < self.tokens.len() {
            self.skip_insignificant();
            let Some(tok) = self.tok() else { break };
            if self.is_punct(tok, b";") {
                self.i += 1;
                continue;
            }
            self.stmt = self.next_stmt;
            self.next_stmt += 1;
            loop {
                self.skip_insignificant();
                if self.skip_label() {
                    continue;
                }
                break;
            }
            self.skip_insignificant();
            let Some(tok) = self.tok() else { break };
            if self.is_punct(tok, b";") {
                self.i += 1;
                continue;
            }
            let op_start = tok.start;
            let mut op_end = op_start;
            while op_end < self.code.len() {
                let rest = &self.code[op_end..];
                if rest[0].is_ascii_whitespace()
                    || rest[0] == b';'
                    || rest[0] == b','
                    || rest[0] == b':'
                    || rest.starts_with(b"//")
                    || rest.starts_with(b"(*")
                {
                    break;
                }
                op_end += 1;
            }
            let op_bytes = &self.code[op_start..op_end];
            let op = std::str::from_utf8(op_bytes).unwrap_or("");
            self.advance_to_byte(op_end);
            let line = self.line_at(op_start);
            match operation_class(op) {
                OpClass::Unknown => {
                    self.errors.push(TranslationError::new(
                        line,
                        format!("unknown operation '{}'", String::from_utf8_lossy(op_bytes)),
                    ));
                    self.skip_to_semicolon();
                }
                OpClass::English => {
                    self.english = true;
                    if self.first_english.is_none() {
                        self.first_english = Some((
                            line,
                            format!("operation '{}'", String::from_utf8_lossy(op_bytes)),
                        ));
                    }
                    if op == "CALL" {
                        self.parse_call();
                    } else if JUMPS.contains(&op) {
                        self.skip_to_semicolon();
                    } else {
                        self.scan_operands(Stop::Semicolon);
                    }
                }
                OpClass::Common => {
                    if op == "CALL" {
                        self.parse_call();
                    } else if JUMPS.contains(&op) {
                        self.skip_to_semicolon();
                    } else {
                        self.scan_operands(Stop::Semicolon);
                    }
                }
                OpClass::German { to, ambiguous } => {
                    if ambiguous {
                        self.ambiguous.push((line, op.to_owned()));
                    } else {
                        self.german = true;
                        self.first_german_line.get_or_insert(line);
                    }
                    self.events.push(Event {
                        stmt: self.stmt,
                        start: op_start,
                        end: op_end,
                        from: op.to_owned(),
                        to: to.to_owned(),
                    });
                    if op == "CALL" {
                        self.parse_call();
                    } else if JUMPS.contains(&op) {
                        self.skip_to_semicolon();
                    } else {
                        self.scan_operands(Stop::Semicolon);
                    }
                }
            }
        }
    }

    fn skip_label(&mut self) -> bool {
        let Some(tok) = self.tok() else {
            return false;
        };
        if tok.kind != Kind::Word {
            return false;
        }
        let Some(next) = self.tokens.get(self.i + 1).copied() else {
            return false;
        };
        if next.kind == Kind::Punct
            && next.start == tok.end
            && self.raw(next) == b":"
            && self.code.get(next.end) != Some(&b'=')
        {
            self.i += 2;
            true
        } else {
            false
        }
    }

    fn skip_to_semicolon(&mut self) {
        while let Some(tok) = self.tok() {
            self.i += 1;
            if self.is_punct(tok, b";") {
                return;
            }
        }
    }

    fn parse_call(&mut self) {
        loop {
            self.skip_insignificant();
            let Some(tok) = self.tok() else { return };
            if self.is_punct(tok, b";") {
                self.i += 1;
                return;
            }
            if self.is_punct(tok, b"(") {
                self.i += 1;
                break;
            }
            self.i += 1;
        }
        loop {
            self.skip_insignificant();
            let Some(tok) = self.tok() else {
                let line = self.line_at(self.code.len());
                self.errors
                    .push(TranslationError::new(line, "unterminated CALL actual list"));
                return;
            };
            if self.is_punct(tok, b")") {
                self.i += 1;
                self.skip_insignificant();
                if let Some(end) = self.tok()
                    && self.is_punct(end, b";")
                {
                    self.i += 1;
                }
                return;
            }
            if self.is_punct(tok, b";") {
                self.i += 1;
                return;
            }
            if self.is_punct(tok, b",") {
                self.i += 1;
                continue;
            }
            // formal name up to `:=`
            let mut found = false;
            while let Some(t) = self.tok() {
                if self.is_punct(t, b":")
                    && self.tokens.get(self.i + 1).is_some_and(|n| {
                        n.kind == Kind::Punct && n.start == t.end && self.raw(*n) == b"="
                    })
                {
                    self.advance_to_byte(t.end + 1);
                    found = true;
                    break;
                }
                if self.is_punct(t, b",") || self.is_punct(t, b")") || self.is_punct(t, b";") {
                    break;
                }
                self.i += 1;
                self.skip_insignificant();
            }
            if !found {
                self.skip_insignificant();
                continue;
            }
            self.scan_operands(Stop::CallActual);
        }
    }

    fn scan_operands(&mut self, stop: Stop) {
        let mut parens = 0usize;
        let mut brackets = 0usize;
        loop {
            self.skip_insignificant();
            let Some(tok) = self.tok() else {
                if matches!(stop, Stop::CallActual) {
                    let line = self.line_at(self.code.len());
                    self.errors
                        .push(TranslationError::new(line, "unterminated CALL actual list"));
                }
                return;
            };
            match tok.kind {
                Kind::Space | Kind::LineComment | Kind::BlockComment | Kind::Pragma => {
                    self.i += 1;
                }
                Kind::String => {
                    self.i += 1;
                }
                Kind::Symbol => {
                    self.i += 1;
                    self.skip_chain_tail();
                }
                Kind::Punct => {
                    let bytes = self.raw(tok);
                    if bytes == b";" {
                        self.i += 1;
                        if matches!(stop, Stop::Semicolon) {
                            return;
                        }
                        if matches!(stop, Stop::CallActual) {
                            return;
                        }
                    } else if bytes == b"#" {
                        self.i += 1;
                        self.skip_chain();
                    } else if bytes == b"/"
                        && self.code[tok.start..].starts_with(b"/ER")
                        && !self
                            .code
                            .get(tok.start + 3)
                            .is_some_and(|b| b.is_ascii_alphanumeric() || *b == b'_')
                    {
                        let line = self.line_at(tok.start);
                        self.german = true;
                        self.first_german_line.get_or_insert(line);
                        self.events.push(Event {
                            stmt: self.stmt,
                            start: tok.start,
                            end: tok.start + 3,
                            from: "/ER".to_owned(),
                            to: "/FC".to_owned(),
                        });
                        self.advance_to_byte(tok.start + 3);
                    } else if bytes == b"/"
                        && self.code[tok.start..].starts_with(b"/FC")
                        && !self
                            .code
                            .get(tok.start + 3)
                            .is_some_and(|b| b.is_ascii_alphanumeric() || *b == b'_')
                    {
                        let line = self.line_at(tok.start);
                        self.english = true;
                        if self.first_english.is_none() {
                            self.first_english = Some((line, "operand '/FC'".to_owned()));
                        }
                        self.advance_to_byte(tok.start + 3);
                    } else if matches!(stop, Stop::CallActual) {
                        if bytes == b"," && parens == 0 && brackets == 0 {
                            return;
                        }
                        if bytes == b")" && parens == 0 && brackets == 0 {
                            return;
                        }
                        if bytes == b"(" {
                            parens += 1;
                        } else if bytes == b")" && parens > 0 {
                            parens -= 1;
                        } else if bytes == b"[" {
                            brackets += 1;
                        } else if bytes == b"]" && brackets > 0 {
                            brackets -= 1;
                        }
                        self.i += 1;
                    } else {
                        if bytes == b"[" {
                            brackets += 1;
                        } else if bytes == b"]" && brackets > 0 {
                            brackets -= 1;
                        }
                        self.i += 1;
                    }
                }
                Kind::Number => {
                    if self.is_constant_start() {
                        let end = self.constant_end(tok.start);
                        self.advance_to_byte(end);
                    } else {
                        self.i += 1;
                    }
                }
                Kind::Word => {
                    if self.raw(tok) == b"P" && self.is_hash_after(tok) {
                        self.parse_pointer();
                        continue;
                    }
                    if self.is_constant_start() {
                        let end = self.constant_end(tok.start);
                        self.advance_to_byte(end);
                        continue;
                    }
                    let word = self.raw(tok).to_vec();
                    let text = std::str::from_utf8(&word).unwrap_or("");
                    // A word before `#` that opens no known constant is not an area.
                    if !self.is_hash_after(tok) && self.is_area_operand(text, tok) {
                        continue;
                    }
                    if COMMON_OPERANDS.contains(&text) {
                        self.i += 1;
                        continue;
                    }
                    let line = self.line_at(tok.start);
                    self.errors.push(TranslationError::new(
                        line,
                        format!("unknown operand '{}'", text),
                    ));
                    self.i += 1;
                }
            }
        }
    }

    fn is_hash_after(&self, tok: Tok) -> bool {
        self.tokens.get(self.i + 1).is_some_and(|next| {
            next.kind == Kind::Punct && next.start == tok.end && self.raw(*next) == b"#"
        })
    }

    fn is_constant_start(&self) -> bool {
        let Some(tok) = self.tok() else {
            return false;
        };
        if !self.is_hash_after(tok) {
            return false;
        }
        if tok.kind == Kind::Number {
            return true;
        }
        let text = std::str::from_utf8(self.raw(tok)).unwrap_or("");
        CONSTANT_PREFIXES.contains(&text)
    }

    fn constant_end(&self, start: usize) -> usize {
        let mut p = start;
        let mut parens = 0usize;
        let mut brackets = 0usize;
        while p < self.code.len() {
            let rest = &self.code[p..];
            if parens == 0 && brackets == 0 && (rest.starts_with(b"//") || rest.starts_with(b"(*"))
            {
                break;
            }
            match rest[0] {
                b'(' => parens += 1,
                b')' => {
                    if parens == 0 {
                        break;
                    }
                    parens -= 1;
                }
                b'[' => brackets += 1,
                b']' => {
                    if brackets == 0 {
                        break;
                    }
                    brackets -= 1;
                }
                b',' | b';' if parens == 0 && brackets == 0 => break,
                _ => {}
            }
            p += 1;
        }
        p
    }

    fn parse_pointer(&mut self) {
        let tok = self.tok().unwrap();
        let line = self.line_at(tok.start);
        let start = tok.start;
        let mut p = start + 2;
        if self.code.get(p) == Some(&b'#') {
            p += 1;
            self.advance_to_byte(p);
            self.skip_chain();
            return;
        }
        while self.code.get(p).is_some_and(|b| *b == b' ' || *b == b'\t') {
            p += 1;
        }
        let letters_start = p;
        while self.code.get(p).is_some_and(|b| b.is_ascii_alphabetic()) {
            p += 1;
        }
        if p == letters_start {
            self.advance_to_byte(letters_start);
            return;
        }
        let letters = std::str::from_utf8(&self.code[letters_start..p]).unwrap_or("");
        if let Some((class, name, len)) = area_prefix(letters, true, false) {
            let end = letters_start + len;
            self.record_area(class, letters_start, end, name, line);
            self.advance_to_byte(end);
        } else {
            self.errors.push(TranslationError::new(
                line,
                format!("unknown operand 'P#{}'", letters),
            ));
            self.advance_to_byte(p);
        }
    }

    fn is_area_operand(&mut self, text: &str, tok: Tok) -> bool {
        let next_is_dot = self.code.get(tok.end) == Some(&b'.');
        if let Some((class, name, _)) =
            area_prefix(text, false, next_is_dot).filter(|(_, _, len)| *len == text.len())
        {
            let line = self.line_at(tok.start);
            self.record_area(class, tok.start, tok.end, name, line);
            self.i += 1;
            return true;
        }
        // A direct operand may be written without a blank after its area
        // (`E1.0`, `MW10`); only the area letters change.
        if let Some((class, name, len)) = area_prefix(text, false, next_is_dot)
            && len < text.len()
            && text.as_bytes()[len..].iter().all(|b| b.is_ascii_digit())
        {
            let line = self.line_at(tok.start);
            self.record_area(class, tok.start, tok.start + len, name, line);
            self.i += 1;
            return true;
        }
        false
    }

    fn record_area(&mut self, class: AreaClass, start: usize, end: usize, from: &str, line: usize) {
        match class {
            AreaClass::Common => {}
            AreaClass::German(to) => {
                self.german = true;
                self.first_german_line.get_or_insert(line);
                self.events.push(Event {
                    stmt: self.stmt,
                    start,
                    end,
                    from: from.to_owned(),
                    to: to.to_owned(),
                });
            }
            AreaClass::English => {
                self.english = true;
                if self.first_english.is_none() {
                    self.first_english = Some((line, format!("operand '{from}'")));
                }
            }
            AreaClass::Unknown => {}
        }
    }

    fn skip_chain(&mut self) {
        self.skip_insignificant();
        if let Some(tok) = self.tok()
            && matches!(tok.kind, Kind::Word | Kind::Number)
        {
            self.i += 1;
        } else {
            return;
        }
        self.skip_chain_tail();
    }

    fn skip_chain_tail(&mut self) {
        loop {
            self.skip_insignificant();
            let Some(tok) = self.tok() else { return };
            if self.is_punct(tok, b".") {
                let dot = self.i;
                self.i += 1;
                self.skip_insignificant();
                if let Some(next) = self.tok()
                    && next.kind == Kind::Word
                {
                    self.i += 1;
                    continue;
                }
                self.i = dot;
                return;
            }
            if self.is_punct(tok, b"[") {
                self.skip_brackets();
                continue;
            }
            return;
        }
    }

    fn skip_brackets(&mut self) {
        let mut depth = 0usize;
        while let Some(tok) = self.tok() {
            self.i += 1;
            if self.is_punct(tok, b"[") {
                depth += 1;
            } else if self.is_punct(tok, b"]") {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return;
                }
            }
        }
    }
}

#[derive(Debug, Clone, Copy)]
enum Stop {
    Semicolon,
    CallActual,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block(code: &str) -> Vec<u8> {
        format!("FUNCTION FC 1 : VOID\nBEGIN\n{code}\nEND_FUNCTION\n").into_bytes()
    }

    fn text(bytes: &[u8]) -> String {
        String::from_utf8_lossy(bytes).into_owned()
    }

    fn translate(code: &str) -> Result<Translation, Vec<TranslationError>> {
        translate_german_stl(&block(code))
    }

    #[test]
    fn every_operation_pair_translates_row_by_row() {
        for &(de, en) in OPERATIONS {
            // A German context makes the one ambiguous spelling (`SE`) take
            // its German meaning; every other row stands alone.
            let code = format!("U E 1.0;\n{de};");
            let want = format!("A I 1.0;\n{en};");
            let got = translate(&code).unwrap_or_else(|errors| {
                panic!("{de} -> {en}: {errors:?}");
            });
            assert_eq!(text(&got.bytes), text(&block(&want)), "{de} -> {en}");
        }
    }

    #[test]
    fn every_area_pair_translates_row_by_row() {
        for &(de, en) in AREAS {
            let code = format!("L {de} 1;");
            let want = format!("L {en} 1;");
            let got = translate(&code).unwrap_or_else(|errors| {
                panic!("{de} -> {en}: {errors:?}");
            });
            assert_eq!(text(&got.bytes), text(&block(&want)), "{de} -> {en}");
        }
    }

    #[test]
    fn the_mnemonic_traps_have_their_manual_meaning() {
        let code = "\
U E 1.0;
= A 1.0;
L EW 10;
L AW 20;
UW;
SE T 1;
SV T 2;
SI T 3;
SA T 4;
ZV Z 1;
ZR Z 2;
TAR;
TDB;
ON BIE;
U /ER;
L PE 1.0;
L PA 1.0;
LAR1 P#E 4.0;
LAR1 P#A 4.0;
L E [AR1,P#0.0];
= A [AR1,P#0.0];";
        let want = "\
A I 1.0;
= Q 1.0;
L IW 10;
L QW 20;
AW;
SD T 1;
SE T 2;
SP T 3;
SF T 4;
CU C 1;
CD C 2;
CAR;
CDB;
ON BR;
A /FC;
L PI 1.0;
L PQ 1.0;
LAR1 P#I 4.0;
LAR1 P#Q 4.0;
L I [AR1,P#0.0];
= Q [AR1,P#0.0];";
        let got = translate(code).unwrap();
        assert_eq!(text(&got.bytes), text(&block(want)));
        // SV -> SE is translated once, never on to SD.
        assert_eq!(got.pairs.get(&("SV".into(), "SE".into())), Some(&1));
        assert_eq!(got.pairs.get(&("SE".into(), "SD".into())), Some(&1));
    }

    #[test]
    fn comments_strings_symbols_titles_and_labels_are_untouched() {
        let source = b"FUNCTION_BLOCK \"Pump\"\r\nBEGIN\r\nNETWORK\r\nTITLE =SPA U E 1.0\r\n// U E 1.0\r\n  AUF1: U E 1.0; // UN A 2.0\r\n  L 'SPA'; L \"SPA\";\r\n  SPA AUF1;\r\nEND_FUNCTION_BLOCK\r\n";
        let got = translate_german_stl(source).unwrap();
        let want = String::from_utf8_lossy(source)
            .replace("  AUF1: U E 1.0;", "  AUF1: A I 1.0;")
            .replace("  SPA AUF1;", "  JU AUF1;");
        assert_eq!(String::from_utf8_lossy(&got.bytes), want);
        assert_eq!(got.statements_changed, 2);
        assert!(!got.bytes.windows(4).any(|w| w == b"JUN "));
    }

    #[test]
    fn several_statements_on_one_line_are_counted_apart() {
        let got = translate("U E 1.0; = A 2.0; L MW 3; SPB x; x: BE;").unwrap();
        assert_eq!(
            text(&got.bytes),
            text(&block("A I 1.0; = Q 2.0; L MW 3; JC x; x: BE;"))
        );
        assert_eq!(got.statements_changed, 3);
        assert_eq!(got.pairs.get(&("U".into(), "A".into())), Some(&1));
        assert_eq!(got.pairs.get(&("SPB".into(), "JC".into())), Some(&1));
    }

    #[test]
    fn call_actuals_translate_absolute_operands_but_not_formals_or_locals() {
        let code = "\
CALL \"Block\" (
  RET_VAL := E 1.0,
  IN2 := A 2.0,
  IN3 := #local,
  IN4 := \"Symbol\",
  IN5 := TRUE);";
        let want = "\
CALL \"Block\" (
  RET_VAL := I 1.0,
  IN2 := Q 2.0,
  IN3 := #local,
  IN4 := \"Symbol\",
  IN5 := TRUE);";
        let got = translate(code).unwrap();
        assert_eq!(text(&got.bytes), text(&block(want)));
        assert_eq!(got.statements_changed, 1);
        assert_eq!(got.pairs.get(&("E".into(), "I".into())), Some(&1));
        assert_eq!(got.pairs.get(&("A".into(), "Q".into())), Some(&1));
    }

    #[test]
    fn text_with_no_language_specific_word_stays_as_it_is() {
        let source = block("L 1; T MW 10;");
        let got = translate_german_stl(&source).unwrap();
        assert_eq!(got.bytes, source);
        assert_eq!(got.statements_changed, 0);
        assert!(got.pairs.is_empty());
    }

    #[test]
    fn refusals_carry_the_line_and_write_nothing() {
        let cases: &[(&str, usize, &str)] = &[
            ("L Y 1.0;", 3, "unknown operand 'Y'"),
            ("FOO;", 3, "unknown operation 'FOO'"),
            ("L P#FOO 1.0;", 3, "unknown operand 'P#FOO'"),
            ("A I 1.0;", 3, "already in English"),
            ("U E 1.0;\nA I 2.0;", 4, "mixes German and English"),
            ("U E 1.0;\nSE T 1;\nA I 2.0;", 5, "mixes German and English"),
        ];
        for &(code, line, reason) in cases {
            let errors = translate(code).unwrap_err();
            assert!(
                errors
                    .iter()
                    .any(|error| error.line == line && error.message.contains(reason)),
                "{code}: {errors:?}"
            );
            assert!(
                errors.iter().all(|error| error.line > 0),
                "{code}: {errors:?}"
            );
        }
        let source = b"FUNCTION FC 1 : VOID\nEND_FUNCTION\n";
        let errors = translate_german_stl(source).unwrap_err();
        assert_eq!(errors[0].line, 1);
        assert!(errors[0].message.contains("no BEGIN"));
        let source = b"FUNCTION FC 1 : VOID\nBEGIN\nU E 1.0;\n";
        let errors = translate_german_stl(source).unwrap_err();
        assert!(errors[0].message.contains("no END_FUNCTION_BLOCK"));
    }

    #[test]
    fn direct_operands_without_a_space_keep_the_area_and_address() {
        let code = "\
U E0.0;
U E1.0;
U E10.0;
U E100.0;
= A0.0;
= A1.0;
= A10.0;
= A100.0;
U PE0.0;
U PE1.0;
U PE10.0;
U PE100.0;
= PA0.0;
= PA1.0;
= PA10.0;
= PA100.0;
L AB0;
L AB1;
L AB10;
L AB100;
L AW0;
L AW1;
L AW10;
L AW100;
L AD0;
L AD1;
L AD10;
L AD100;
U A1;
U A0;
LAR1 P#A1.0;
LAR1 P#E1.0;
CALL \"Block\" (x := A1.0, y := A0.3);";
        let want = "\
A I0.0;
A I1.0;
A I10.0;
A I100.0;
= Q0.0;
= Q1.0;
= Q10.0;
= Q100.0;
A PI0.0;
A PI1.0;
A PI10.0;
A PI100.0;
= PQ0.0;
= PQ1.0;
= PQ10.0;
= PQ100.0;
L QB0;
L QB1;
L QB10;
L QB100;
L QW0;
L QW1;
L QW10;
L QW100;
L QD0;
L QD1;
L QD10;
L QD100;
A CC1;
A CC0;
LAR1 P#Q1.0;
LAR1 P#I1.0;
CALL \"Block\" (x := Q1.0, y := Q0.3);";
        let got = translate(code).unwrap();
        assert_eq!(text(&got.bytes), text(&block(want)));
        assert_eq!(got.statements_changed, 33);
        assert_eq!(got.pairs.get(&("E".into(), "I".into())), Some(&5));
        assert_eq!(got.pairs.get(&("A".into(), "Q".into())), Some(&7));
        assert_eq!(got.pairs.get(&("PE".into(), "PI".into())), Some(&4));
        assert_eq!(got.pairs.get(&("PA".into(), "PQ".into())), Some(&4));
        assert_eq!(got.pairs.get(&("AB".into(), "QB".into())), Some(&4));
        assert_eq!(got.pairs.get(&("AW".into(), "QW".into())), Some(&4));
        assert_eq!(got.pairs.get(&("AD".into(), "QD".into())), Some(&4));
        assert_eq!(got.pairs.get(&("A1".into(), "CC1".into())), Some(&1));
        assert_eq!(got.pairs.get(&("A0".into(), "CC0".into())), Some(&1));
    }

    #[test]
    fn counters_translate_between_z_and_c_and_c_is_english() {
        let code = "\
ZV Z 5;
S Z 1;
L Z [LW 2];
CALL \"Block\" (x := Z 3);
L C#5;";
        let want = "\
CU C 5;
S C 1;
L C [LW 2];
CALL \"Block\" (x := C 3);
L C#5;";
        let got = translate(code).unwrap();
        assert_eq!(text(&got.bytes), text(&block(want)));
        assert_eq!(got.pairs.get(&("Z".into(), "C".into())), Some(&4));
        assert_eq!(got.statements_changed, 4);

        let errors = translate("U E 1.0;\nL Z#5;").unwrap_err();
        assert_eq!(errors[0].line, 4);
        assert!(errors[0].message.contains("unknown operand"), "{errors:?}");

        for code in ["L C 5;", "S C 1;"] {
            let errors = translate(code).unwrap_err();
            assert_eq!(errors[0].line, 3, "{code}: {errors:?}");
            assert!(
                errors[0].message.contains("already in English"),
                "{code}: {errors:?}"
            );
        }
        for code in ["U E 1.0;\nL C 5;", "U E 1.0;\nS C 1;"] {
            let errors = translate(code).unwrap_err();
            assert_eq!(errors[0].line, 4, "{code}: {errors:?}");
            assert!(
                errors[0].message.contains("mixes German and English"),
                "{code}: {errors:?}"
            );
        }
    }

    #[test]
    fn every_status_condition_is_accepted() {
        let code = "\
U ==0;
U <>0;
U >0;
U <0;
U >=0;
U <=0;
U OS;
U OV;
U UO;
U BIE;
UN UO;
O UO;
ON UO;
X UO;
XN UO;";
        let want = "\
A ==0;
A <>0;
A >0;
A <0;
A >=0;
A <=0;
A OS;
A OV;
A UO;
A BR;
AN UO;
O UO;
ON UO;
X UO;
XN UO;";
        let got = translate(code).unwrap();
        assert_eq!(text(&got.bytes), text(&block(want)));
        assert_eq!(got.pairs.get(&("U".into(), "A".into())), Some(&10));
        assert_eq!(got.pairs.get(&("BIE".into(), "BR".into())), Some(&1));
    }

    #[test]
    fn an_ambiguous_operation_alone_is_refused_with_its_line() {
        let errors = translate("SE T 5;").unwrap_err();
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert_eq!(errors[0].line, 3);
        assert!(errors[0].message.contains("ambiguous"), "{errors:?}");
        assert!(errors[0].message.contains("SE"), "{errors:?}");

        let errors = translate("L 1;\nSE T 5;").unwrap_err();
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert_eq!(errors[0].line, 4);

        let got = translate("SE T 5;\nU E 1.0;").unwrap();
        assert_eq!(text(&got.bytes), text(&block("SD T 5;\nA I 1.0;")));
    }

    #[test]
    fn only_se_is_ambiguous_in_the_operation_table() {
        let mut ops = std::collections::BTreeSet::new();
        for &(de, _) in OPERATIONS {
            ops.insert(de.split_whitespace().next().unwrap());
        }
        let ambiguous: Vec<&str> = ops
            .into_iter()
            .filter(|op| {
                matches!(
                    operation_class(op),
                    OpClass::German {
                        ambiguous: true,
                        ..
                    }
                )
            })
            .collect();
        assert_eq!(ambiguous, vec!["SE"]);
    }

    #[test]
    fn lower_case_mnemonics_are_refused_with_their_line() {
        let errors = translate("u e 1.0;").unwrap_err();
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert_eq!(errors[0].line, 3);
        assert!(
            errors[0].message.contains("unknown operation 'u'"),
            "{errors:?}"
        );
    }

    #[test]
    fn reported_replacements_undo_to_the_source_and_leave_every_other_byte() {
        let source = block(
            "U E 1.0; // U E 1.0 stays\n  SE 2; L 'SPA'; NOP 0;\nAUF1: U \"SPA\"; = A 2.0; SPB AUF1;",
        );
        let got = translate_german_stl(&source).unwrap();
        let mut last = 0;
        let mut rebuilt = Vec::new();
        for replacement in &got.replacements {
            assert!(replacement.start >= last && replacement.end > replacement.start);
            assert_ne!(
                &source[replacement.start..replacement.end],
                replacement.text.as_bytes()
            );
            rebuilt.extend_from_slice(&source[last..replacement.start]);
            rebuilt.extend_from_slice(replacement.text.as_bytes());
            last = replacement.end;
        }
        rebuilt.extend_from_slice(&source[last..]);
        assert_eq!(rebuilt, got.bytes);
        assert_eq!(got.replacements.len(), got.pairs.values().sum::<usize>());
    }

    #[test]
    fn a_refusal_lists_every_unknown_operand_with_its_line() {
        let errors = translate("L X 1.0;\nU Y 2.0;\nFOO;\nBAR;").unwrap_err();
        let lines: Vec<usize> = errors.iter().map(|e| e.line).collect();
        assert_eq!(lines, vec![3, 4, 5, 6], "{errors:?}");
        assert!(errors[0].message.contains("unknown operand 'X'"));
        assert!(errors[1].message.contains("unknown operand 'Y'"));
        assert!(errors[2].message.contains("unknown operation 'FOO'"));
        assert!(errors[3].message.contains("unknown operation 'BAR'"));
    }
}
