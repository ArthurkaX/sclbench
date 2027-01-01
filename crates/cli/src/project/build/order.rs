//! The compile order of a build: every block after the blocks its input
//! names (callee before caller, UDT before what uses it, FB before its
//! instance DBs), found in the texts the build writes.

use regex::Regex;
use sclbench_awl::{Comments, Kind, lexeme_at, lexemes};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::LazyLock,
};

/// One input of a build: a block and the blocks its text names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Input {
    /// `FB10`, `UDT5`.
    pub block: String,
    /// The file it compiles from; none for a block copied as it is.
    pub file: Option<String>,
    pub needs: BTreeSet<String>,
}

/// Two blocks naming each other: no order compiles both from source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Cycle {
    /// Listed first, before the block it names.
    pub block: String,
    pub names: String,
}

/// A block a text names by number: `FB10`, `FB 10` (STL), `DI 15`.
static NUMBERED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(FB|FC|DB|DI|UDT|SFB|SFC)\s*(\d+)\b").expect("a valid pattern")
});

/// The blocks `text` names, SCL or STL: by number, or by a quoted symbol
/// `symbols` knows (upper case → block). Comments and string literals name
/// nothing.
pub(crate) fn named_blocks(text: &str, symbols: &BTreeMap<String, String>) -> BTreeSet<String> {
    let (code, quoted) = code_of(text);
    let mut out: BTreeSet<String> = NUMBERED
        .captures_iter(&code)
        .map(|c| {
            let kind = match &c[1] {
                "DI" => "DB",
                kind => kind,
            };
            format!("{kind}{}", &c[2])
        })
        .collect();
    out.extend(
        quoted
            .iter()
            .filter_map(|name| symbols.get(&name.to_uppercase()).cloned()),
    );
    out
}

/// A CALL with a parameter list written in an STL source.
static CALL_WITH_PARAMETERS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?im)^[ \t]*(?:[A-Za-z_][A-Za-z0-9_]*:[ \t]*)?CALL[ \t]+([^;\r\n]*?)\(")
        .expect("a valid pattern")
});

/// What an STL source needs declared: the blocks its declaration part
/// names, and the callees of its CALLs that write parameters. A parameterless
/// STL call needs no declaration and an address into an instance DB needs
/// none either, so neither makes the copied FB generate.
pub(super) fn stl_declaration_needs(
    text: &str,
    symbols: &BTreeMap<String, String>,
) -> BTreeSet<String> {
    let begin = text
        .split_inclusive('\n')
        .scan(0, |offset, line| {
            let at = *offset;
            *offset += line.len();
            Some((at, line))
        })
        .find_map(|(at, line)| {
            let first = line.split_whitespace().next()?;
            first.eq_ignore_ascii_case("BEGIN").then_some(at)
        })
        .unwrap_or(text.len());
    let mut out = named_blocks(&text[..begin], symbols);
    for call in CALL_WITH_PARAMETERS.captures_iter(&text[begin..]) {
        out.extend(named_blocks(&call[1], symbols));
    }
    out
}

/// `text` without its comments (`//` to the end of the line, `(* *)`),
/// string literals and quoted names, each a space; and the quoted names.
fn code_of(text: &str) -> (String, Vec<String>) {
    let mut code = String::with_capacity(text.len());
    let mut quoted = Vec::new();
    let mut chars = text.char_indices().peekable();
    while let Some((start, c)) = chars.next() {
        match c {
            '/' if chars.peek().is_some_and(|&(_, c)| c == '/') => {
                chars.by_ref().find(|&(_, c)| c == '\n');
                code.push('\n');
            }
            '(' if chars.peek().is_some_and(|&(_, c)| c == '*') => {
                // nested comments and all, as the lexer reads them
                let end = lexeme_at(text.as_bytes(), start, Comments::All).end;
                while chars.next_if(|&(i, _)| i < end).is_some() {}
                code.push(' ');
            }
            // `$` escapes the next character (`$'`), as in the lexer; but
            // no string goes past its line here unless `$> $<` takes it on,
            // as an apostrophe of a free text (`TITLE =`) opens none
            '\'' => {
                while let Some((_, c)) = chars.next() {
                    match c {
                        '\'' | '\n' => break,
                        '$' => {
                            let Some((at, '>')) = chars.next_if(|&(_, c)| c != '\n') else {
                                continue;
                            };
                            if let Some(len) = resumed(&text[at + 1..]) {
                                while chars.next_if(|&(i, _)| i <= at + len).is_some() {}
                            }
                        }
                        _ => {}
                    }
                }
                code.push(' ');
            }
            '"' => {
                let name: String = chars
                    .by_ref()
                    .map(|(_, c)| c)
                    .take_while(|&c| c != '"' && c != '\n')
                    .collect();
                quoted.push(name);
                code.push(' ');
            }
            c => code.push(c),
        }
    }
    (code, quoted)
}

/// How many bytes after a string's `$>` its `$<` ends, when only blanks and
/// comments stand between.
fn resumed(rest: &str) -> Option<usize> {
    let at = lexemes(rest.as_bytes(), Comments::All)
        .find(|l| !matches!(l.kind, Kind::Space | Kind::LineComment | Kind::BlockComment))?
        .start;
    rest[at..].starts_with("$<").then_some(at + 2)
}

/// `inputs` in compile order, and the cycles it had to break. Each block
/// comes after what it names, as far as a cycle allows; of the blocks free
/// to go, UDTs first, then FCs, FBs, DBs, OBs, each by number.
pub(crate) fn compile_order(inputs: &[Input]) -> (Vec<&Input>, Vec<Cycle>) {
    let mut sorted = inputs.iter().collect::<Vec<_>>();
    sorted.sort_by_key(|input| rank(&input.block));
    let by_block: BTreeMap<&str, &Input> = sorted
        .iter()
        .map(|input| (input.block.as_str(), *input))
        .collect();
    let mut walk = Walk {
        by_block,
        state: BTreeMap::new(),
        order: Vec::new(),
        cycles: Vec::new(),
    };
    for input in &sorted {
        walk.visit(input);
    }
    (walk.order, walk.cycles)
}

/// The inputs `block` names, and those they name in turn; `block` itself only
/// when a way leads back to it.
pub(crate) fn reached(inputs: &[Input], block: &str) -> BTreeSet<String> {
    let by_block: BTreeMap<&str, &Input> = (inputs.iter())
        .map(|input| (input.block.as_str(), input))
        .collect();
    let mut found = BTreeSet::new();
    let mut todo = vec![block];
    while let Some(at) = todo.pop() {
        for need in by_block.get(at).into_iter().flat_map(|i| &i.needs) {
            if by_block.contains_key(need.as_str()) && found.insert(need.clone()) {
                todo.push(need);
            }
        }
    }
    found
}

/// A depth-first walk placing each block after what it names.
struct Walk<'a> {
    by_block: BTreeMap<&'a str, &'a Input>,
    /// `false` while the block's needs are placed, `true` once it is.
    state: BTreeMap<&'a str, bool>,
    order: Vec<&'a Input>,
    cycles: Vec<Cycle>,
}

impl<'a> Walk<'a> {
    fn visit(&mut self, input: &'a Input) {
        if self.state.contains_key(input.block.as_str()) {
            return;
        }
        self.state.insert(&input.block, false);
        let mut needs = input
            .needs
            .iter()
            .filter(|need| **need != input.block)
            .filter_map(|need| self.by_block.get(need.as_str()).copied())
            .collect::<Vec<_>>();
        needs.sort_by_key(|need| rank(&need.block));
        for need in needs {
            match self.state.get(need.block.as_str()) {
                // still being placed: it names this block, and comes after it
                Some(false) => self.cycles.push(Cycle {
                    block: input.block.clone(),
                    names: need.block.clone(),
                }),
                Some(true) => {}
                None => self.visit(need),
            }
        }
        self.state.insert(&input.block, true);
        self.order.push(input);
    }
}

/// The same order with the sources of one kind kept together where the
/// order allows it: the import compiles consecutive sources of one kind as
/// one source, and STEP 7 takes about as long for one as for a batch of ten
/// (import of testproj/mega: 10 s a source, FC and DB sources alternating).
/// A block still comes after every input before it in `order` that it names,
/// and after an earlier input of its own name (an FB's declarations first).
/// `kind` is a source's kind; none for a block that compiles from no source,
/// which keeps its place among the sources around it.
pub(super) fn grouped(order: Vec<Input>, kind: impl Fn(&Input) -> Option<String>) -> Vec<Input> {
    let n = order.len();
    let mut after: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut waits = vec![0usize; n];
    let mut last: BTreeMap<&str, usize> = BTreeMap::new();
    for (i, input) in order.iter().enumerate() {
        let firsts: BTreeSet<usize> = (input.needs.iter().map(String::as_str))
            .chain([input.block.as_str()])
            .filter_map(|block| last.get(block).copied())
            .collect();
        waits[i] = firsts.len();
        for first in firsts {
            after[first].push(i);
        }
        last.insert(&input.block, i);
    }
    let kinds: Vec<Option<String>> = order.iter().map(&kind).collect();
    let mut ready: BTreeSet<usize> = (0..n).filter(|&i| waits[i] == 0).collect();
    let mut current: Option<String> = None;
    let mut placed = Vec::with_capacity(n);
    while !ready.is_empty() {
        // the next source of the kind compiling now, or a block of no source
        // before it; the first ready one when no source of that kind is
        let same = ready
            .iter()
            .copied()
            .any(|i| kinds[i].is_some() && kinds[i] == current);
        let pick = match same {
            true => (ready.iter().copied()).find(|&i| kinds[i].is_none() || kinds[i] == current),
            false => ready.first().copied(),
        }
        .expect("ready is not empty");
        ready.remove(&pick);
        if kinds[pick].is_some() {
            current.clone_from(&kinds[pick]);
        }
        placed.push(pick);
        for &next in &after[pick] {
            waits[next] -= 1;
            if waits[next] == 0 {
                ready.insert(next);
            }
        }
    }
    // every edge goes forward in `order`, so every input is placed
    let mut slots: Vec<Option<Input>> = order.into_iter().map(Some).collect();
    placed.iter().filter_map(|&i| slots[i].take()).collect()
}

/// An FB compiled first from its declarations alone, its body empty: the
/// blocks of a cycle then compile against its interface, and it compiles
/// again from its whole source in its place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Stub {
    pub block: String,
    pub file: String,
    /// What its declarations name (UDTs, multi-instance FBs).
    pub needs: BTreeSet<String>,
}

/// `order` with each cycle the FB of a `stubs` breaks: the cycle's block
/// comes after the stub of the FB it names (`fb_of`: an instance DB's FB),
/// and after that instance DB compiled against the stub; the DB compiles
/// again after its FB. A stub breaking several cycles comes before the
/// block of each. A stub needing what is not placed yet breaks no cycle.
pub(super) fn break_cycles(
    order: &[&Input],
    cycles: Vec<Cycle>,
    stubs: &BTreeMap<String, Stub>,
    fb_of: impl Fn(&str) -> Option<String>,
) -> Broken {
    let mut out: Vec<Input> = order.iter().map(|input| (*input).clone()).collect();
    let mut left = Vec::new();
    let mut broken = Vec::new();
    let mut stubbed = BTreeSet::new();
    for cycle in cycles {
        let named = |block: &str| block == cycle.names;
        let fb = match cycle.names.starts_with("DB") {
            true => fb_of(&cycle.names),
            false => Some(cycle.names.clone()),
        };
        let stub = fb.as_deref().and_then(|fb| stubs.get(fb));
        let at = out
            .iter()
            .position(|i| i.block == cycle.block && i.file.is_some());
        let (Some(stub), Some(at)) = (stub, at) else {
            left.push(cycle);
            continue;
        };
        let placed: BTreeSet<&str> = out[..at].iter().map(|i| i.block.as_str()).collect();
        let ready = stub.needs.iter().all(|need| {
            *need == stub.block
                || placed.contains(need.as_str())
                || !out.iter().any(|i| i.block == *need)
        });
        if !ready {
            left.push(cycle);
            continue;
        }
        let mut ahead = Vec::new();
        let stub_line = |i: &Input| i.block == stub.block && i.file.as_ref() == Some(&stub.file);
        if stubbed.insert(stub.block.clone()) {
            ahead.push(Input {
                block: stub.block.clone(),
                file: Some(stub.file.clone()),
                needs: stub.needs.clone(),
            });
        } else if let Some(later) = out.iter().position(stub_line).filter(|s| *s > at) {
            // placed for another cycle after this one's block: moved before
            // it (holdout D: DB122 of FB120 compiled before FB120's stub)
            ahead.push(out.remove(later));
        }
        match cycle.names.starts_with("DB") {
            // the DB before its reader, against the stub; again after its FB
            true if !out[..at].iter().any(|i| named(&i.block)) => {
                ahead.extend(out.iter().find(|i| named(&i.block)).cloned());
            }
            true => {}
            // the DB is the cycle's block: again after its FB
            false => {
                let fb_at = out.iter().rposition(|i| named(&i.block));
                if let Some(fb_at) = fb_at.filter(|fb_at| *fb_at > at) {
                    let again = out[at].clone();
                    out.insert(fb_at + 1, again);
                }
            }
        }
        out.splice(at..at, ahead);
        broken.push((cycle, stub.file.clone()));
    }
    Broken {
        order: out,
        broken,
        left,
    }
}

/// The order with its cycles broken by stubs.
pub(super) struct Broken {
    pub order: Vec<Input>,
    /// Each cycle broken, with the stub's file.
    pub broken: Vec<(Cycle, String)>,
    /// The cycles no stub breaks.
    pub left: Vec<Cycle>,
}

/// `UDT5` before `FC7` before `FB10` before `DB15` before `OB1`, then the
/// rest; by number within a kind.
fn rank(block: &str) -> (u8, u32, String) {
    let digits = block.trim_start_matches(|c: char| !c.is_ascii_digit());
    let kind = &block[..block.len() - digits.len()];
    let order = match kind {
        "UDT" => 0,
        "FC" => 1,
        "FB" => 2,
        "DB" => 3,
        "OB" => 4,
        _ => 5,
    };
    (order, digits.parse().unwrap_or(u32::MAX), block.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(block: &str, needs: &[&str]) -> Input {
        Input {
            block: block.to_owned(),
            file: None,
            needs: needs.iter().map(|n| (*n).to_owned()).collect(),
        }
    }

    #[test]
    fn a_block_comes_after_what_it_names() {
        // (block, the blocks it names)
        let inputs = [
            input("OB1", &["FB10", "DB15", "FC7"]),
            input("DB15", &["FB10"]),
            input("DB16", &["UDT5"]),
            input("FB10", &["FC8", "DB16", "UDT5", "SFC20"]),
            input("FC8", &["FC7"]),
            input("FC7", &[]),
            input("UDT5", &["UDT6"]),
            input("UDT6", &[]),
        ];
        let (order, cycles) = compile_order(&inputs);
        let order: Vec<&str> = order.iter().map(|i| i.block.as_str()).collect();
        assert_eq!(
            order,
            ["UDT6", "UDT5", "FC7", "FC8", "DB16", "FB10", "DB15", "OB1"]
        );
        assert!(cycles.is_empty());
    }

    #[test]
    fn a_cycle_is_broken_and_told() {
        let inputs = [
            input("FB1", &["DB2"]),
            input("FB2", &["DB1"]),
            input("DB1", &["FB1"]),
            input("DB2", &["FB2"]),
        ];
        let (order, cycles) = compile_order(&inputs);
        let order: Vec<&str> = order.iter().map(|i| i.block.as_str()).collect();
        assert_eq!(order, ["DB1", "FB2", "DB2", "FB1"]);
        assert_eq!(
            cycles,
            [Cycle {
                block: "DB1".to_owned(),
                names: "FB1".to_owned()
            }]
        );
    }

    fn with_file(block: &str, needs: &[&str]) -> Input {
        Input {
            file: Some(format!("{}.src", block.to_lowercase())),
            ..input(block, needs)
        }
    }

    fn stub(block: &str, needs: &[&str]) -> (String, Stub) {
        let stub = Stub {
            block: block.to_owned(),
            file: format!("{}_decl.scl", block.to_lowercase()),
            needs: needs.iter().map(|n| (*n).to_owned()).collect(),
        };
        (block.to_owned(), stub)
    }

    fn files(order: &[Input]) -> Vec<String> {
        order
            .iter()
            .map(|i| i.file.clone().unwrap_or_default())
            .collect()
    }

    /// FB1 reads DB2, the instance of FB2, which reads DB1: FB1 compiles
    /// first from its declarations, DB1 against it, and both again later.
    #[test]
    fn a_cycle_through_instance_dbs_compiles_after_a_stub() {
        let inputs = [
            with_file("FB1", &["DB2"]),
            with_file("FB2", &["DB1"]),
            with_file("DB1", &["FB1"]),
            with_file("DB2", &["FB2"]),
        ];
        let (order, cycles) = compile_order(&inputs);
        let fb_of = |db: &str| Some(db.replace("DB", "FB"));
        let stubs = BTreeMap::from([stub("FB1", &["UDT9"]), stub("FB2", &[])]);
        let broken = break_cycles(&order, cycles.clone(), &stubs, fb_of);
        assert!(broken.left.is_empty());
        assert_eq!(
            broken.broken,
            [(cycles[0].clone(), "fb1_decl.scl".to_owned())]
        );
        assert_eq!(
            files(&broken.order),
            [
                "fb1_decl.scl",
                "db1.src",
                "fb2.src",
                "db2.src",
                "fb1.src",
                "db1.src"
            ]
        );
        // a stub naming a block placed after the cycle's breaks nothing
        let (order, _) = compile_order(&inputs);
        let late = BTreeMap::from([stub("FB1", &["FB2"])]);
        let broken = break_cycles(&order, cycles.clone(), &late, fb_of);
        assert_eq!(broken.left, cycles);
        assert_eq!(
            files(&broken.order),
            ["db1.src", "fb2.src", "db2.src", "fb1.src"]
        );
    }

    /// The cycle's block reads a DB placed after it: the stub and the DB
    /// come before it.
    #[test]
    fn a_reader_of_a_later_instance_db_follows_its_stub() {
        let order_in = [
            with_file("FB5", &["DB6"]),
            with_file("FB7", &["DB6"]),
            with_file("DB5", &["FB5"]),
            with_file("FB6", &["DB5"]),
            with_file("DB6", &["FB6"]),
        ];
        let order: Vec<&Input> = order_in.iter().collect();
        let cycles = vec![Cycle {
            block: "FB5".to_owned(),
            names: "DB6".to_owned(),
        }];
        // FB7 reads DB6 too, after FB5: DB6 is not compiled ahead twice
        let mut cycles = cycles;
        cycles.push(Cycle {
            block: "FB7".to_owned(),
            names: "DB6".to_owned(),
        });
        let stubs = BTreeMap::from([stub("FB6", &[])]);
        let broken = break_cycles(&order, cycles, &stubs, |db| Some(db.replace("DB", "FB")));
        assert!(broken.left.is_empty());
        assert_eq!(
            files(&broken.order),
            [
                "fb6_decl.scl",
                "db6.src",
                "fb5.src",
                "fb7.src",
                "db5.src",
                "fb6.src",
                "db6.src"
            ]
        );
    }

    /// FB113 reads DB121 and DB122, the instances of FB120, which reads
    /// FB113's DB123 (holdout D with an edit of FB120): two cycles, one
    /// stub of FB120, and each instance DB compiles after it, not before.
    #[test]
    fn a_stub_breaking_two_cycles_comes_before_both() {
        let inputs = [
            with_file("FC100", &["DB121", "DB122"]),
            with_file("FB113", &["DB121", "DB122"]),
            with_file("FB120", &["DB123"]),
            with_file("DB121", &["FB120"]),
            with_file("DB122", &["FB120"]),
            with_file("DB123", &["FB113"]),
        ];
        let (order, cycles) = compile_order(&inputs);
        let cycle = |block: &str, names: &str| Cycle {
            block: block.to_owned(),
            names: names.to_owned(),
        };
        assert_eq!(cycles, [cycle("FB113", "DB121"), cycle("DB122", "FB120")]);
        let stubs = BTreeMap::from([stub("FB120", &[])]);
        let fb_of = |db: &str| match db {
            "DB123" => Some("FB113".to_owned()),
            _ => Some("FB120".to_owned()),
        };
        let broken = break_cycles(&order, cycles, &stubs, fb_of);
        assert!(broken.left.is_empty());
        assert_eq!(
            files(&broken.order),
            [
                "fb120_decl.scl",
                "db122.src",
                "db121.src",
                "fb113.src",
                "db123.src",
                "fb120.src",
                "db122.src",
                "db121.src",
                "fc100.src"
            ]
        );
    }

    #[test]
    fn comments_and_strings_name_no_block() {
        let symbols = BTreeMap::from([("MOTOR".to_owned(), "FB10".to_owned())]);
        // (text, the blocks it names)
        let cases: [(&str, &[&str]); 15] = [
            ("  FC7(IN0 := DB15.speed); // FC9", &["DB15", "FC7"]),
            ("  x := 'FC9 DB3'; (* UDT4\n FB4 *) y := UDT5;", &["UDT5"]),
            ("(* a (* FC1 *) FC2 // *)\n FC3 *) y := UDT5;", &["UDT5"]),
            ("  \"Motor\".run := TRUE; \"Lamp\".on := FALSE;", &["FB10"]),
            ("      CALL FB 10 , DI 15", &["DB15", "FB10"]),
            ("      L DB15.DBW 6  // DB16.speed", &["DB15"]),
            ("  DB_speed := TFB1 + DB1_x;", &[]),
            ("  t : SFB4; c : FB 11;", &["FB11", "SFB4"]),
            // `$'` is a quote inside the string, `$$` a dollar
            ("  s := 'it$'s'; FC7(); \"Motor\"();", &["FB10", "FC7"]),
            ("  s := 'a$' FC9'; y := DB3;", &["DB3"]),
            ("  s := '$$'; FC7(); // 'FC9", &["FC7"]),
            // an apostrophe in a title ends with its line
            ("TITLE =pump's $\n      CALL FC 7", &["FC7"]),
            ("TITLE =pump's $>\n      CALL FC 7", &["FC7"]),
            // `$> $<` goes on with the string on a later line, blanks
            // and comments between (SCL V5.3, "Interrupting a String")
            ("  s := 'MOTOR- $>\n  $< ctl'; FC7();", &["FC7"]),
            (
                "  s := 'a$> (* it's FC9 *) // FC8'\n\n $< FC3$>\n$<'; x := DB3;",
                &["DB3"],
            ),
        ];
        for (text, named) in cases {
            let named: BTreeSet<String> = named.iter().map(|n| (*n).to_owned()).collect();
            assert_eq!(named_blocks(text, &symbols), named, "{text}");
        }
    }
}
