//! The `use` lines of one block with the control flow they share said
//! once: consecutive lines inside the same statements get a `within` line
//! with the heads they share, and each line only the heads below them
//! after `in …`. Every use line still starts `use\tBLOCK\t`; `--json`
//! keeps the whole chain of each.

use super::super::view::UseLine;

/// A use line as printed: `header` is the `within` line starting a group
/// before it; `shared` heads of its chain are the group's.
#[derive(Debug, PartialEq, Eq)]
pub(in crate::project) struct Grouped<'a> {
    pub header: Option<&'a [String]>,
    pub line: &'a UseLine,
    pub shared: usize,
}

/// `lines` in groups: of the ways to cut them into runs, each printed
/// whole or as a group under the heads all its lines share, the one
/// printing the fewest characters. A group of one line costs more than the
/// line alone, so there is none.
pub(in crate::project) fn grouped<'a>(lines: &[&'a UseLine]) -> Vec<Grouped<'a>> {
    let n = lines.len();
    // best[i]: the cost of printing lines[i..], and how its first run ends
    // and how many heads it shares
    let mut best = vec![Run::default(); n + 1];
    for i in (0..n).rev() {
        best[i] = Run {
            cost: alone(lines[i]) + best[i + 1].cost,
            end: i + 1,
            shared: 0,
        };
        let mut shared = lines[i].within.len();
        let mut rests = 0;
        for j in i + 1..n {
            let with_j = common(lines[i], lines[j]);
            if with_j < shared {
                shared = with_j;
                rests = (i..j).map(|l| in_group(lines[l], shared)).sum();
            }
            if shared == 0 {
                break;
            }
            rests += in_group(lines[j], shared);
            let cost = header(&lines[i].within[..shared]) + rests + best[j + 1].cost;
            if cost < best[i].cost {
                best[i] = Run {
                    cost,
                    end: j + 1,
                    shared,
                };
            }
        }
    }
    let mut out = Vec::new();
    let mut i = 0;
    while i < n {
        let Run { end, shared, .. } = best[i];
        for (l, &line) in lines.iter().enumerate().take(end).skip(i) {
            out.push(Grouped {
                header: (l == i && shared > 0).then(|| &line.within[..shared]),
                line,
                shared,
            });
        }
        i = end;
    }
    out
}

/// The cheapest way to print the lines from one on: what it costs, and
/// the end and shared heads of its first run.
#[derive(Debug, Clone, Copy, Default)]
struct Run {
    cost: usize,
    end: usize,
    shared: usize,
}

/// How many heads two lines share.
fn common(a: &UseLine, b: &UseLine) -> usize {
    a.within
        .iter()
        .zip(&b.within)
        .take_while(|(x, y)| x == y)
        .count()
}

/// The characters of `heads` joined by ` | `.
fn joined(heads: &[String]) -> usize {
    heads.iter().map(String::len).sum::<usize>() + 3 * heads.len().saturating_sub(1)
}

/// The chain column of a line alone: `\tin ` and its heads.
fn alone(line: &UseLine) -> usize {
    match line.within.is_empty() {
        true => 0,
        false => 4 + joined(&line.within),
    }
}

/// The chain column of a line in a group sharing `shared` heads: `\tin …`
/// and the heads below them.
fn in_group(line: &UseLine, shared: usize) -> usize {
    match &line.within[shared..] {
        [] => 7,
        rest => 10 + joined(rest),
    }
}

/// A `within` line: its kind, block and newline (about 16 characters)
/// and the heads.
fn header(heads: &[String]) -> usize {
    16 + joined(heads)
}

/// The lines printed for the use `lines` of `block`, each use line after
/// `lead` (`use\tFB10\t`, a caller's with its instance column).
pub(in crate::project) fn printed(block: &str, lead: &str, lines: &[&UseLine]) -> Vec<String> {
    let mut out = Vec::new();
    for g in grouped(lines) {
        if let Some(chain) = g.header {
            out.push(format!("within\t{block}\t{}", chain.join(" | ")));
        }
        out.push(format!("{lead}{}", placed(g.line, g.shared)));
    }
    out
}

/// `line`, then a column with the heads of the statements around it from
/// the outside in, when it is not at the top level: the first `shared` of
/// them said by the `within` line above as `…`.
pub(in crate::project) fn placed(line: &UseLine, shared: usize) -> String {
    let rest = line.within.get(shared..).unwrap_or_default();
    match (shared, rest.is_empty()) {
        (0, true) => line.line.clone(),
        (0, false) => format!("{}\tin {}", line.line, rest.join(" | ")),
        (_, true) => format!("{}\tin …", line.line),
        (_, false) => format!("{}\tin … | {}", line.line, rest.join(" | ")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(text: &str, within: &[&str]) -> UseLine {
        UseLine {
            line: text.into(),
            within: within.iter().map(|head| (*head).into()).collect(),
        }
    }

    /// A use inside a statement gets a column of the heads around it; one at
    /// the top level none.
    #[test]
    fn a_use_line_shows_the_control_flow_around_it() {
        // (use, printed)
        let cases = [
            (line("DB15.a := 1;", &[]), "DB15.a := 1;"),
            (
                line(
                    "#x := DB15.b[#i];",
                    &["CASE #mode OF 5:", "FOR #i := 1 TO 20 DO"],
                ),
                "#x := DB15.b[#i];\tin CASE #mode OF 5: | FOR #i := 1 TO 20 DO",
            ),
        ];
        for (u, printed) in cases {
            assert_eq!(placed(&u, 0), printed);
        }
    }

    /// Lines in the same statements share one `within` line; a line at the
    /// top level or elsewhere ends the group.
    #[test]
    fn lines_in_the_same_statements_share_a_within_line() {
        let lines = [
            line("DB15.a := 1;", &[]),
            line("DB15.b := 1;", &["FOR i := 1 TO 8 DO", "IF x THEN"]),
            line("DB15.c := 1;", &["FOR i := 1 TO 8 DO", "IF x THEN"]),
            line(
                "DB15.d := 1;",
                &["FOR i := 1 TO 8 DO", "IF x THEN", "CASE m OF 2:"],
            ),
            line("DB15.e := 1;", &["FOR i := 1 TO 8 DO"]),
            line("DB15.f := 1;", &["IF y THEN"]),
        ];
        let refs: Vec<&UseLine> = lines.iter().collect();
        let want = [
            "use\tFB10\tDB15.a := 1;",
            "within\tFB10\tFOR i := 1 TO 8 DO | IF x THEN",
            "use\tFB10\tDB15.b := 1;\tin …",
            "use\tFB10\tDB15.c := 1;\tin …",
            "use\tFB10\tDB15.d := 1;\tin … | CASE m OF 2:",
            "use\tFB10\tDB15.e := 1;\tin FOR i := 1 TO 8 DO",
            "use\tFB10\tDB15.f := 1;\tin IF y THEN",
        ];
        assert_eq!(printed("FB10", "use\tFB10\t", &refs), want);
    }

    /// A line sharing one head with the two after it, which share three,
    /// prints shorter alone, the group starting after it.
    #[test]
    fn the_groups_print_the_fewest_characters() {
        let lines = [
            line("a := 1;", &["FOR i := 1 TO 8 DO", "IF x THEN"]),
            line("b := 1;", &["FOR i := 1 TO 8 DO", "IF y THEN", "IF z THEN"]),
            line("c := 1;", &["FOR i := 1 TO 8 DO", "IF y THEN", "IF z THEN"]),
        ];
        let refs: Vec<&UseLine> = lines.iter().collect();
        let groups = grouped(&refs);
        let shared: Vec<(bool, usize)> = groups
            .iter()
            .map(|g| (g.header.is_some(), g.shared))
            .collect();
        assert_eq!(shared, [(false, 0), (true, 3), (false, 3)]);
    }
}
