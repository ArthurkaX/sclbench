//! What `context` prints when asked for less than everything: the
//! sections (`--only`), the variables (`--var`) and how many values.
//! A variable is named in a line of code when an access path there (the
//! identifiers joined by dots, indices left out) starts with its path: the
//! positional one (`STAT2.STAT5`) or the one shown (`line.rows`).

use super::super::core::variable::Variable;
use sclbench_awl::{Comments, lexeme_at};

/// A kind of line `context` prints; `--only` lists the ones wanted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum Section {
    /// The `header` and `refusal` lines.
    Header,
    /// The `var` lines.
    Vars,
    /// The `caller` lines.
    Callers,
    /// The `passed` lines: what each caller passes to a formal with
    /// members.
    Passed,
    /// The `use`, `within` and `stl` lines: of a DB, of the instances and
    /// of the callers.
    Uses,
    /// The `instance` lines.
    Instances,
    /// The `value` lines.
    Values,
    /// The `proposed` lines.
    Proposed,
    /// The code after the `code` line.
    Code,
    /// The `hmi` lines: WinCC flexible panel evidence at the addresses the
    /// block uses (or at the symbol's address).
    Hmi,
}

/// How many `value` lines a DB gets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shown {
    All,
    First(usize),
}

impl std::str::FromStr for Shown {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        match text.trim() {
            all if all.eq_ignore_ascii_case("all") => Ok(Shown::All),
            n => n
                .parse()
                .map(Shown::First)
                .map_err(|_| format!("{n}: a number or `all`")),
        }
    }
}

impl Shown {
    pub fn limit(self) -> usize {
        match self {
            Shown::All => usize::MAX,
            Shown::First(n) => n,
        }
    }
}

/// One inclusive 1-based range (`3`, `3-7`, `5-`, `-5`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Span {
    start: usize,
    end: Option<usize>,
}

/// A comma-separated list of 1-based ranges for `--networks` and `--lines`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ranges {
    spec: String,
    spans: Vec<Span>,
}

impl std::str::FromStr for Ranges {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        let spec = text.trim();
        if spec.is_empty() {
            return Err("empty range".to_owned());
        }
        let mut spans = Vec::new();
        for part in spec.split(',') {
            spans.push(parse_span(part.trim())?);
        }
        Ok(Ranges {
            spec: spec.to_owned(),
            spans,
        })
    }
}

fn parse_span(part: &str) -> Result<Span, String> {
    let parse_pos = |s: &str| -> Result<usize, String> {
        let n: usize = s.parse().map_err(|_| format!("{s}: expected a number"))?;
        if n == 0 {
            return Err("range numbers start at 1".to_owned());
        }
        Ok(n)
    };
    match part.split_once('-') {
        None => {
            let n = parse_pos(part)?;
            Ok(Span {
                start: n,
                end: Some(n),
            })
        }
        Some(("", "")) => Err("-: expected a range such as 3-7, 5- or -5".to_owned()),
        Some(("", end)) => Ok(Span {
            start: 1,
            end: Some(parse_pos(end)?),
        }),
        Some((start, "")) => Ok(Span {
            start: parse_pos(start)?,
            end: None,
        }),
        Some((start, end)) => {
            let (start, end) = (parse_pos(start)?, parse_pos(end)?);
            if start > end {
                return Err(format!("{part}: start {start} is past end {end}"));
            }
            Ok(Span {
                start,
                end: Some(end),
            })
        }
    }
}

impl Ranges {
    /// Whether 1-based item `n` lies in any of the ranges.
    pub fn contains(&self, n: usize) -> bool {
        n > 0
            && self
                .spans
                .iter()
                .any(|s| n >= s.start && s.end.is_none_or(|e| n <= e))
    }

    pub fn spec(&self) -> &str {
        &self.spec
    }
}

/// The STL `NETWORK` sections of `code`, in order (1-based). Declarations
/// before the first `NETWORK` are not a network; lifted SCL and DB sources
/// have none.
pub fn stl_networks(code: &str) -> Vec<&str> {
    let mut starts = Vec::new();
    let mut offset = 0;
    for line in code.split_inclusive('\n') {
        if line.trim_end_matches(['\r', '\n']) == "NETWORK" {
            starts.push(offset);
        }
        offset += line.len();
    }
    starts
        .iter()
        .enumerate()
        .map(|(i, &from)| {
            let to = starts.get(i + 1).copied().unwrap_or(code.len());
            code[from..to].trim_end_matches('\n')
        })
        .collect()
}

/// What `context` is to print.
#[derive(Debug, Clone)]
pub struct Filter {
    /// The sections wanted; all when empty.
    pub only: Vec<Section>,
    /// The variables asked for, as given: positional or shown names.
    pub vars: Vec<String>,
    pub values: Shown,
    /// STL network ranges (`--networks`), 1-based.
    pub networks: Option<Ranges>,
    /// Code line ranges (`--lines`), 1-based.
    pub lines: Option<Ranges>,
}

impl Default for Filter {
    fn default() -> Self {
        Filter {
            only: Vec::new(),
            vars: Vec::new(),
            // enough to see what was set, few enough for a DB of large
            // arrays not to bury the rest
            values: Shown::First(40),
            networks: None,
            lines: None,
        }
    }
}

impl Filter {
    pub fn shows(&self, section: Section) -> bool {
        self.only.is_empty() || self.only.contains(&section)
    }
}

/// The variables `--var` selects, as paths of components.
#[derive(Debug, Default)]
pub struct Selected {
    /// The positional paths of the variables selected, members included.
    vars: std::collections::BTreeSet<String>,
    paths: Vec<Vec<String>>,
}

/// Whether variable `v` is `asked` or one of its members: `STAT2`
/// selects `STAT2` and `STAT2.STAT5`, not `STAT21`; by the positional
/// path or the one shown, indices left out.
pub fn is_under(v: &Variable, asked: &str) -> bool {
    let asked = plain_path(asked);
    [&v.var, &v.name].iter().any(|path| {
        path.eq_ignore_ascii_case(&asked)
            || path.len() > asked.len()
                && path.as_bytes()[asked.len()] == b'.'
                && path[..asked.len()].eq_ignore_ascii_case(&asked)
    })
}

/// `STAT2.STAT5[3]` as `STAT2.STAT5`.
fn plain_path(text: &str) -> String {
    access_paths(text.trim())
        .into_iter()
        .next()
        .map(|path| path.join("."))
        .unwrap_or_default()
}

impl Selected {
    /// Whether variable `var` is one of those selected.
    pub fn contains(&self, var: &str) -> bool {
        self.vars.contains(var)
    }

    /// The variables of `variables` each of `asked` names, with their
    /// members; `Err` names one that names none.
    pub fn of(variables: &[Variable], asked: &[String], block: &str) -> Result<Selected, String> {
        let mut selected = Selected::default();
        for name in asked {
            let found: Vec<&Variable> = variables.iter().filter(|v| is_under(v, name)).collect();
            if found.is_empty() {
                return Err(format!(
                    "{block} has no variable {name} (see `sclbench vars`)"
                ));
            }
            for v in found {
                selected.vars.insert(v.var.clone());
                for path in [&v.var, &v.name] {
                    selected
                        .paths
                        .push(path.split('.').map(str::to_owned).collect());
                }
            }
        }
        Ok(selected)
    }

    /// Whether `path` is a selected variable or lies in one.
    fn covers(&self, path: &[&str]) -> bool {
        self.paths.iter().any(|selected| {
            selected.len() <= path.len()
                && selected
                    .iter()
                    .zip(path)
                    .all(|(a, b)| a.eq_ignore_ascii_case(b))
        })
    }

    /// Whether a value's path (`STAT2[1, 2].STAT5`) lies in a selected
    /// variable.
    pub fn covers_value(&self, path: &str) -> bool {
        access_paths(path)
            .first()
            .is_some_and(|path| self.covers(path))
    }

    /// Whether a formal parameter (`IN3`, or its name shown) is selected.
    pub fn covers_formal(&self, formal: &str) -> bool {
        self.covers(&[formal])
    }

    /// Whether code `line` names a selected variable: with `roots`, as a
    /// member of one of them (`DB15.STAT2`, `"Recipe".speed`, `STAT0.IN3`
    /// of a multi-instance); without, as a variable of the block itself.
    pub fn named_in(&self, line: &str, roots: Option<&[String]>) -> bool {
        access_paths(line).iter().any(|path| match roots {
            None => self.covers(path),
            Some(roots) => {
                path.first()
                    .is_some_and(|first| roots.iter().any(|r| r.eq_ignore_ascii_case(first)))
                    && self.covers(&path[1..])
            }
        })
    }
}

/// The access paths of a line of SCL or STL, indices and `#` left out:
/// `#a.b[i + 1].c := "Recipe".speed;` holds `i`, `a.b.c` and
/// `"Recipe".speed` (an index's paths before the path it indexes). A formal parameter of a call (`(IN3 := `) is no
/// access, nor a word of a string or a literal (`16#FF`, `T#5S`'s `5S`).
pub fn access_paths(line: &str) -> Vec<Vec<&str>> {
    let bytes = line.as_bytes();
    let mut paths = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        let c = bytes[at];
        if c == b'\'' {
            at = lexeme_at(bytes, at, Comments::None).end;
        } else if c.is_ascii_digit()
            || c == b'#' && bytes.get(at + 1).is_some_and(u8::is_ascii_digit)
        {
            // a number or a typed literal: `16#FF`, `1.5`, `#16#1`
            at = skip_while(bytes, at, |c| {
                c.is_ascii_alphanumeric() || b"_#.".contains(&c)
            });
        } else if let Some((path, end)) = path_at(line, at, &mut paths) {
            if !is_formal(line, at, end) {
                paths.push(path);
            }
            at = end;
        } else {
            at += 1;
        }
    }
    paths
}

/// The access path starting at byte `at`, and where it ends; the paths
/// in its indices go to `inner`.
fn path_at<'a>(
    line: &'a str,
    at: usize,
    inner: &mut Vec<Vec<&'a str>>,
) -> Option<(Vec<&'a str>, usize)> {
    let bytes = line.as_bytes();
    let (first, mut end) = component(line, at)?;
    let mut path = vec![first];
    end = skip_indices(line, end, inner);
    while bytes.get(end) == Some(&b'.') {
        let Some((next, after)) = component(line, end + 1) else {
            break;
        };
        path.push(next);
        end = skip_indices(line, after, inner);
    }
    Some((path, end))
}

/// One name of a path at `at`: an identifier (`#` left out) or a quoted
/// symbol, quotes kept.
fn component(line: &str, at: usize) -> Option<(&str, usize)> {
    let bytes = line.as_bytes();
    let start = match bytes.get(at)? {
        b'#' => at + 1,
        _ => at,
    };
    match bytes.get(start)? {
        b'"' => {
            let end = line[start + 1..].find('"')? + start + 2;
            Some((&line[start..end], end))
        }
        c if c.is_ascii_alphabetic() || *c == b'_' => {
            let end = skip_while(bytes, start, |c| c.is_ascii_alphanumeric() || c == b'_');
            Some((&line[start..end], end))
        }
        _ => None,
    }
}

fn skip_while(bytes: &[u8], from: usize, keep: impl Fn(u8) -> bool) -> usize {
    bytes[from..]
        .iter()
        .position(|&c| !keep(c))
        .map_or(bytes.len(), |n| from + n)
}

/// Past the `[..]` groups at `at`, nested ones included; the paths in
/// them go to `inner`.
fn skip_indices<'a>(line: &'a str, mut at: usize, inner: &mut Vec<Vec<&'a str>>) -> usize {
    let bytes = line.as_bytes();
    while bytes.get(at) == Some(&b'[') {
        let open = at;
        let mut depth = 0;
        while let Some(&c) = bytes.get(at) {
            // no bracket of a string or a quoted symbol counts
            if c == b'\'' || c == b'"' {
                at = lexeme_at(bytes, at, Comments::None).end;
                continue;
            }
            at += 1;
            match c {
                b'[' => depth += 1,
                b']' => depth -= 1,
                _ => {}
            }
            if depth == 0 {
                break;
            }
        }
        let close = match depth {
            0 => at - 1,
            _ => at,
        };
        inner.extend(access_paths(&line[open + 1..close]));
    }
    at
}

/// Whether the path from `start` to `end` is a formal parameter of a
/// call: after `(` or `,` and before `:=` or `=>`.
fn is_formal(line: &str, start: usize, end: usize) -> bool {
    let before = line[..start].trim_end().ends_with(['(', ',']);
    let after = line[end..].trim_start();
    before && (after.starts_with(":=") || after.starts_with("=>"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn var(var: &str, name: &str) -> Variable {
        Variable {
            var: var.into(),
            section: "VAR",
            declared: var.into(),
            name: name.into(),
            ty: "INT".into(),
            named_by: None,
        }
    }

    #[test]
    fn a_line_holds_access_paths() {
        // (line, paths)
        let cases: [(&str, &[&str]); 12] = [
            (
                "#a.b[i + 1].c := \"Recipe\".speed;",
                &["i", "a.b.c", "\"Recipe\".speed"],
            ),
            (
                "x := DB15.STAT2[#i, 2].STAT5 + 16#FF;",
                &["x", "i", "DB15.STAT2.STAT5"],
            ),
            ("STAT0(IN3 := DB31.STAT9[3]);", &["STAT0", "DB31.STAT9"]),
            ("t := T#5S; s := 'a.b c';", &["t", "T", "s"]),
            ("      L     #STAT4.STAT6", &["L", "STAT4.STAT6"]),
            (
                "      L DB15.DBW 6  // DB15.speed",
                &["L", "DB15.DBW", "DB15.speed"],
            ),
            ("IF a[b[1]].c THEN", &["IF", "b", "a.c", "THEN"]),
            ("x := a[F(']', i)].c;", &["x", "F", "i", "a.c"]),
            ("a[F('[')].c := d;", &["F", "a.c", "d"]),
            ("a[\"x]\" + i].c", &["\"x]\"", "i", "a.c"]),
            ("s := 'it$'s a.b'; x := y;", &["s", "x", "y"]),
            ("s := '$$'; x := 'a$' b.c';", &["s", "x"]),
        ];
        for (line, want) in cases {
            let got: Vec<String> = access_paths(line).iter().map(|p| p.join(".")).collect();
            assert_eq!(got, want, "{line}");
        }
    }

    #[test]
    fn a_var_selects_itself_and_its_members() {
        let vars = [
            var("STAT2", "STAT2"),
            var("STAT2.STAT3", "STAT2.speed"),
            var("STAT21", "STAT21"),
            var("STAT3", "line"),
            var("STAT3.STAT4", "line.count"),
        ];
        // (asked, selected)
        let cases: [(&str, &[&str]); 4] = [
            ("STAT2", &["STAT2", "STAT2.STAT3"]),
            ("stat2.speed", &["STAT2.STAT3"]),
            ("line", &["STAT3", "STAT3.STAT4"]),
            ("STAT3.STAT4[2]", &["STAT3.STAT4"]),
        ];
        for (asked, want) in cases {
            let selected = Selected::of(&vars, &[asked.to_owned()], "DB15").expect(asked);
            let got: Vec<&str> = selected.vars.iter().map(String::as_str).collect();
            assert_eq!(got, want, "{asked}");
        }
        assert!(Selected::of(&vars, &["STAT9".to_owned()], "DB15").is_err());
    }

    #[test]
    fn a_line_names_a_selected_variable() {
        let vars = [var("STAT3", "line"), var("STAT3.STAT4", "line.count")];
        let selected =
            Selected::of(&vars, &["STAT3.STAT4".to_owned()], "DB15").expect("STAT3.STAT4");
        let roots = ["DB15".to_owned(), "\"Plant\"".to_owned()];
        // (line, roots given, named)
        let cases = [
            ("x := DB15.line.count[2];", true, true),
            ("x := \"Plant\".STAT3.STAT4;", true, true),
            ("x := DB16.line.count;", true, false),
            ("x := DB15.line;", true, false),
            ("line.count := 0;", false, true),
            ("FC5(count := 1, line := x);", false, false),
            ("x := DB15.line.count;", false, false),
        ];
        for (line, rooted, named) in cases {
            let roots = rooted.then_some(&roots[..]);
            assert_eq!(selected.named_in(line, roots), named, "{line}");
        }
        assert!(selected.covers_value("STAT3.STAT4[1, 2]"));
        assert!(!selected.covers_value("STAT3"));
    }

    #[test]
    fn values_are_all_or_a_number() {
        assert_eq!("all".parse(), Ok(Shown::All));
        assert_eq!(" 12".parse(), Ok(Shown::First(12)));
        assert!("some".parse::<Shown>().is_err());
    }

    #[test]
    fn ranges_parse_single_closed_open_and_lists() {
        let r: Ranges = "1,3-5,8-".parse().unwrap();
        let kept: Vec<usize> = (1..=10).filter(|&n| r.contains(n)).collect();
        assert_eq!(kept, [1, 3, 4, 5, 8, 9, 10]);

        let prefix: Ranges = "-3".parse().unwrap();
        let kept: Vec<usize> = (1..=5).filter(|&n| prefix.contains(n)).collect();
        assert_eq!(kept, [1, 2, 3]);

        for bad in ["", "0", "0-3", "5-3", "-", "1,,2", "a-b"] {
            assert!(bad.parse::<Ranges>().is_err(), "{bad} should be refused");
        }
    }

    #[test]
    fn stl_networks_splits_after_declarations() {
        let stl =
            "VAR_TEMP\n  x : BOOL;\nEND_VAR\n\nNETWORK\nTITLE =\n  SET\nNETWORK\nTITLE =\n  CLR\n";
        assert_eq!(
            stl_networks(stl),
            ["NETWORK\nTITLE =\n  SET", "NETWORK\nTITLE =\n  CLR"]
        );
        assert!(stl_networks("FUNCTION FC1\nBEGIN\n  x := 1;\nEND_FUNCTION").is_empty());
    }
}
