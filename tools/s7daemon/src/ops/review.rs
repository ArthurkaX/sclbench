//! The conflict window's model: what a run asks it ([`Request`]) and what it shows of each
//! conflict besides the choice: what changed on each side since the last sync, when, and a short
//! side-by-side preview of the two texts (STEP 7 left, disk right, as the diff program gets them).
//! No window here: the tray program draws it (`s7daemon-app`), the Win32 message boxes are the
//! fallback.

use super::{Conflict, ConflictKind, Resolution};
use crate::sync::File;
use similar::{DiffOp, DiffTag, TextDiff};
use std::ops::Range;
use std::path::PathBuf;
use std::sync::mpsc::Sender;

/// The conflicts of one run, sent to the window; the run waits on `answer` (not the tray loop).
pub struct Request {
    /// `import` (1 Disk → STEP 7) or `export` (2 STEP 7 → Disk).
    pub action: String,
    /// The STEP 7 project's name.
    pub project: String,
    pub conflicts: Vec<Conflict>,
    /// The Manager's main window: the window's owner, as an integer.
    pub manager: Option<isize>,
    /// The diff program's command line (`s7daemon.ini` `diff`), empty when none is set.
    pub diff: String,
    /// Where the two texts go for the diff program.
    pub scratch: PathBuf,
    /// One answer per conflict; a skip for each on Cancel.
    pub answer: Sender<Vec<Resolution>>,
}

impl Request {
    /// The window's title: the run and the project.
    pub fn title(&self) -> String {
        let run = if self.action == "import" {
            "Disk → STEP 7"
        } else {
            "STEP 7 → Disk"
        };
        format!(
            "s7daemon: {run} · {} changed on both sides · {}",
            self.conflicts.len(),
            self.project
        )
    }
}

/// What changed on one side since the last sync.
pub fn change(base: Option<&File>, side: Option<&File>) -> String {
    match (base, side) {
        (_, None) => "deleted".into(),
        (None, Some(_)) => "new".into(),
        (Some(b), Some(s)) => {
            let (added, removed) = counts(&b.text, &s.text);
            format!("+{added} −{removed}")
        }
    }
}

/// Lines added and removed from `old` to `new`.
fn counts(old: &str, new: &str) -> (usize, usize) {
    let diff = TextDiff::from_lines(old, new);
    let (mut added, mut removed) = (0, 0);
    for op in diff.ops() {
        match *op {
            DiffOp::Insert { new_len, .. } => added += new_len,
            DiffOp::Delete { old_len, .. } => removed += old_len,
            DiffOp::Replace {
                old_len, new_len, ..
            } => {
                added += new_len;
                removed += old_len;
            }
            DiffOp::Equal { .. } => {}
        }
    }
    (added, removed)
}

/// The row's second line: what changed on each side (`disk +3 −1 · STEP 7 deleted`).
pub fn summary(c: &Conflict) -> String {
    format!(
        "disk {} · STEP 7 {}",
        change(c.base.as_ref(), c.disk.as_ref()),
        change(c.base.as_ref(), c.step7.as_ref())
    )
}

/// What the details say about the object (`block without a source`, …).
pub fn about(c: &Conflict) -> &'static str {
    match c.kind() {
        ConflictKind::Source => "source",
        ConflictKind::Block => "block without a source",
        ConflictKind::Symbols => "symbol table",
    }
}

/// The two texts as a unified diff (STEP 7 `a`, disk `b`): the diff program's stand-in.
pub fn unified(c: &Conflict) -> String {
    let text = |f: Option<&File>| f.map_or(String::new(), |f| f.text.clone());
    let (step7, disk) = (text(c.step7.as_ref()), text(c.disk.as_ref()));
    let diff = TextDiff::from_lines(&step7, &disk);
    format!(
        "# s7daemon: {} changed on both sides since the last sync\n# a: STEP 7, b: disk\n\n{}",
        c.key,
        diff.unified_diff()
            .context_radius(3)
            .header(&format!("a/{}", c.path()), &format!("b/{}", c.path()))
    )
}

/// The character ranges that differ inside a nearly identical pair of lines, in shown text
/// (tabs expanded as four spaces). Empty when the pair is too different to mark chars.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PairSpans {
    /// Byte ranges into the shown left line.
    pub left: Vec<Range<usize>>,
    /// Byte ranges into the shown right line.
    pub right: Vec<Range<usize>>,
}

/// One line of the preview: STEP 7's (left) and the disk's (right), numbered from 1.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Line {
    Pair {
        left: Option<(usize, String)>,
        right: Option<(usize, String)>,
        differs: bool,
        /// The lines differ only in comments (their code is equal): shown weaker, not counted
        /// as a difference and skipped by N/P.
        comment_only: bool,
        /// Differing characters of a mostly alike paired line; `None` for whole-line only.
        spans: Option<PairSpans>,
    },
    /// Lines alike on both sides left out between two changes.
    Gap(usize),
}

/// The shown text of one diff line: tabs become four spaces, in both panes alike.
pub fn display_text(text: &str) -> String {
    text.replace('\t', "    ")
}

/// The character ranges that differ between two paired lines, or `None` when the lines are
/// too different (less than about half their characters in common) or one is empty.
///
/// The ranges are byte offsets into [`display_text`] of each line. The common characters are
/// the longest common subsequence, and only the characters outside it are marked.
pub fn char_spans(left: &str, right: &str) -> Option<PairSpans> {
    let (left, right) = (display_text(left), display_text(right));
    let a: Vec<char> = left.chars().collect();
    let b: Vec<char> = right.chars().collect();
    if a.is_empty() || b.is_empty() {
        return None;
    }
    let mut table = vec![vec![0u32; b.len() + 1]; a.len() + 1];
    for i in (0..a.len()).rev() {
        for j in (0..b.len()).rev() {
            table[i][j] = if a[i] == b[j] {
                table[i + 1][j + 1] + 1
            } else {
                table[i + 1][j].max(table[i][j + 1])
            };
        }
    }
    let common = table[0][0] as usize;
    // Dice similarity >= 50%: 2 * common / (left + right) >= 0.5.
    if common == 0 || common * 4 < a.len() + b.len() {
        return None;
    }
    let (mut in_a, mut in_b) = (vec![false; a.len()], vec![false; b.len()]);
    let (mut i, mut j) = (0usize, 0usize);
    while i < a.len() && j < b.len() {
        if a[i] == b[j] {
            in_a[i] = true;
            in_b[j] = true;
            i += 1;
            j += 1;
        } else if table[i + 1][j] >= table[i][j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
    let left_spans = unmatched_spans(&a, &in_a);
    let right_spans = unmatched_spans(&b, &in_b);
    (!left_spans.is_empty() || !right_spans.is_empty()).then_some(PairSpans {
        left: left_spans,
        right: right_spans,
    })
}

fn unmatched_spans(chars: &[char], matched: &[bool]) -> Vec<Range<usize>> {
    let mut offsets = Vec::with_capacity(chars.len() + 1);
    let mut byte = 0usize;
    for ch in chars {
        offsets.push(byte);
        byte += ch.len_utf8();
    }
    offsets.push(byte);
    let mut spans = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if matched[i] {
            i += 1;
            continue;
        }
        let start = i;
        while i < chars.len() && !matched[i] {
            i += 1;
        }
        spans.push(offsets[start]..offsets[i]);
    }
    spans
}

/// The text as the preview shows it: a symbol table's rows with each field's padding cut (an SDF
/// row is 130 characters wide, its comment, often what changed, past the preview's edge), every
/// other text as it is. Applied to both sides alike, so the lines that differ stay the same.
pub fn shown(c: &Conflict, text: &str) -> String {
    if c.kind() != ConflictKind::Symbols {
        return text.to_string();
    }
    text.lines()
        .map(
            |l| match l.strip_prefix('"').and_then(|l| l.strip_suffix('"')) {
                Some(row) => row
                    .split("\",\"")
                    .map(str::trim_end)
                    .collect::<Vec<_>>()
                    .join("  "),
                None => l.to_string(),
            },
        )
        .collect::<Vec<_>>()
        .join("\n")
}

/// STEP 7's text against the disk's side by side: each change with `context` lines alike around
/// it, the lines between changes counted, at most `max` lines.
pub fn preview(step7: &str, disk: &str, context: usize, max: usize) -> Vec<Line> {
    let diff = TextDiff::from_lines(step7, disk);
    let (old, new): (Vec<&str>, Vec<&str>) = (lines(step7), lines(disk));
    let mut out = Vec::new();
    let mut shown_to = 0;
    for group in diff.grouped_ops(context) {
        let Some(first) = group.first() else { continue };
        let start = first.old_range().start;
        if start > shown_to {
            out.push(Line::Gap(start - shown_to));
        }
        for op in &group {
            pair_op(op, &old, &new, &mut out);
            shown_to = op.old_range().end;
        }
        if out.len() >= max {
            out.truncate(max);
            return out;
        }
    }
    if shown_to < old.len() && !out.is_empty() {
        out.push(Line::Gap(old.len() - shown_to));
    }
    out
}

fn lines(text: &str) -> Vec<&str> {
    text.lines().collect()
}
/// Both texts' lines paired by a line diff, every line (alike ones included) in one row
/// order, for a side-by-side view with synchronized scrolling.
pub fn full(left: &str, right: &str) -> Vec<Line> {
    let diff = TextDiff::from_lines(left, right);
    let (old, new): (Vec<&str>, Vec<&str>) = (lines(left), lines(right));
    let mut out = Vec::new();
    for op in diff.ops() {
        pair_op(op, &old, &new, &mut out);
    }
    out
}

/// The two texts of a block paired by their code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodeDiff {
    pub lines: Vec<Line>,
    /// Comments, titles or blank lines differ (left out of `lines` when they are ignored).
    pub comments_differ: bool,
}

/// One line of code and the lines without code (comments, titles, blank ones) before it.
struct CodeLine {
    lead: std::ops::Range<usize>,
    at: usize,
    code: String,
}

/// The code lines of `lines`, and the lines without code after the last of them.
fn code_lines(lines: &[&str]) -> (Vec<CodeLine>, std::ops::Range<usize>) {
    let mut out = Vec::new();
    let mut from = 0;
    for (at, line) in lines.iter().enumerate() {
        let code = split_comment(line).0.trim().to_string();
        let title = code
            .strip_prefix("TITLE")
            .is_some_and(|rest| rest.trim_start().starts_with('='));
        if code.is_empty() || title {
            continue;
        }
        out.push(CodeLine {
            lead: from..at,
            at,
            code,
        });
        from = at + 1;
    }
    (out, from..lines.len())
}

/// Both texts of a block side by side, aligned by their code: a comment, title or blank line
/// only one side has (a CPU or an upload keeps none) never shifts the code against its
/// counterpart and is no difference. With `ignore_comments` such lines are left out, and a
/// line whose code is equal is alike whatever its comment.
pub fn by_code(left: &str, right: &str, ignore_comments: bool) -> CodeDiff {
    let (old, new) = (lines(left), lines(right));
    let ((l, l_tail), (r, r_tail)) = (code_lines(&old), code_lines(&new));
    let keys = |side: &[CodeLine]| side.iter().map(|c| c.code.clone()).collect::<Vec<_>>();
    let (l_keys, r_keys) = (keys(&l), keys(&r));
    let mut out = CodeDiff {
        lines: Vec::new(),
        comments_differ: false,
    };
    for op in similar::capture_diff_slices(similar::Algorithm::Myers, &l_keys, &r_keys) {
        let (o, n) = (op.old_range(), op.new_range());
        for i in 0..o.len().max(n.len()) {
            let a = o.clone().nth(i).map(|ix| &l[ix]);
            let b = n.clone().nth(i).map(|ix| &r[ix]);
            let lead = |c: Option<&CodeLine>| c.map_or(0..0, |c| c.lead.clone());
            out.push_lead(&old, lead(a), &new, lead(b), ignore_comments);
            out.push_code(&old, a, &new, b, ignore_comments);
        }
    }
    out.push_lead(&old, l_tail, &new, r_tail, ignore_comments);
    out
}

impl CodeDiff {
    /// The lines without code before a line of code. Those alike on both sides always show.
    fn push_lead(
        &mut self,
        old: &[&str],
        l: std::ops::Range<usize>,
        new: &[&str],
        r: std::ops::Range<usize>,
        ignore_comments: bool,
    ) {
        let (left, right) = (&old[l.clone()], &new[r.clone()]);
        let differ = left != right;
        self.comments_differ |= differ;
        if differ && ignore_comments {
            return;
        }
        let ops = similar::capture_diff_slices(similar::Algorithm::Myers, left, right);
        let from = self.lines.len();
        for op in &ops {
            pair_op(op, left, right, &mut self.lines);
        }
        for line in &mut self.lines[from..] {
            if let Line::Pair {
                left,
                right,
                differs,
                comment_only,
                ..
            } = line
            {
                left.iter_mut().for_each(|(n, _)| *n += l.start);
                right.iter_mut().for_each(|(n, _)| *n += r.start);
                *comment_only = *differs;
            }
        }
    }

    fn push_code(
        &mut self,
        old: &[&str],
        a: Option<&CodeLine>,
        new: &[&str],
        b: Option<&CodeLine>,
        ignore_comments: bool,
    ) {
        let text =
            |side: &[&str], c: Option<&CodeLine>| c.map(|c| (c.at + 1, side[c.at].to_string()));
        let (left, right) = (text(old, a), text(new, b));
        let same_code = a.map(|c| &c.code) == b.map(|c| &c.code);
        let comment = |side: &Option<(usize, String)>| {
            (side.as_ref()).map_or(String::new(), |(_, t)| split_comment(t).1)
        };
        let comments_differ = same_code && comment(&left).trim_end() != comment(&right).trim_end();
        self.comments_differ |= comments_differ;
        let comment_only = comments_differ && !ignore_comments;
        let differs = !same_code || comment_only;
        let spans = match (&left, &right) {
            (Some((_, l)), Some((_, r))) if differs => {
                // a line comment follows the code, so the code's own ranges hold in the line
                let code = |t: &str| {
                    let code = split_comment(t).0;
                    let whole = !ignore_comments || !t.starts_with(&code);
                    if whole {
                        t.to_string()
                    } else {
                        code.trim_end().to_string()
                    }
                };
                char_spans(&code(l), &code(r))
            }
            _ => None,
        };
        self.lines.push(Line::Pair {
            left,
            right,
            differs,
            comment_only,
            spans,
        });
    }
}

/// Splits a line into its code and its comments (`//` line comments and `(* ... *)` block
/// comments), skipping string literals so a `//` inside `'...'` or `"..."` is code. In a
/// `'...'` string `$` escapes the next character (`$'`, `$$`); a backslash is an
/// ordinary one. Used for comment-only diff lines and for the take confirmation's "project comments are lost" warning.
pub fn split_comment(line: &str) -> (String, String) {
    let chars: Vec<char> = line.chars().collect();
    let mut code = String::new();
    let mut comment = String::new();
    let mut i = 0;
    let mut quote: Option<char> = None;
    while i < chars.len() {
        let c = chars[i];
        if let Some(q) = quote {
            code.push(c);
            if c == '$' && q == '\'' && i + 1 < chars.len() {
                code.push(chars[i + 1]);
                i += 2;
                continue;
            }
            if c == q {
                quote = None;
            }
            i += 1;
            continue;
        }
        if c == '\'' || c == '"' {
            quote = Some(c);
            code.push(c);
            i += 1;
            continue;
        }
        if c == '/' && i + 1 < chars.len() && chars[i + 1] == '/' {
            comment.extend(&chars[i..]);
            break;
        }
        if c == '(' && i + 1 < chars.len() && chars[i + 1] == '*' {
            if let Some(rel) = chars[i + 2..].windows(2).position(|w| w == ['*', ')']) {
                let end = i + 2 + rel + 2;
                comment.extend(&chars[i..end]);
                i = end;
                continue;
            }
            comment.extend(&chars[i..]);
            break;
        }
        code.push(c);
        i += 1;
    }
    (code, comment)
}

/// Whether the text contains a comment. A title/header comment line counts (it is a comment
/// line anywhere); a `//` inside a string literal does not.
pub fn has_comment(text: &str) -> bool {
    text.lines().any(|l| !split_comment(l).1.trim().is_empty())
}

/// Whether two paired diff lines differ only in their comments (their code is the same).
pub fn comment_only_line(left: Option<&str>, right: Option<&str>) -> bool {
    let (lc, lcom) = split_comment(left.unwrap_or(""));
    let (rc, rcom) = split_comment(right.unwrap_or(""));
    lc.trim_end() == rc.trim_end() && lcom != rcom
}

/// One operation's lines, a replaced range paired line by line.
fn pair_op(op: &DiffOp, old: &[&str], new: &[&str], out: &mut Vec<Line>) {
    let (o, n) = (op.old_range(), op.new_range());
    let differs = op.tag() != DiffTag::Equal;
    let rows = o.len().max(n.len());
    let at = |side: &[&str], range: &std::ops::Range<usize>, i: usize| {
        (i < range.len()).then(|| {
            let ix = range.start + i;
            (
                ix + 1,
                side.get(ix).copied().unwrap_or_default().to_string(),
            )
        })
    };
    for i in 0..rows {
        let (left, right) = (at(old, &o, i), at(new, &n, i));
        let spans = if differs {
            match (&left, &right) {
                (Some((_, l)), Some((_, r))) => char_spans(l, r),
                _ => None,
            }
        } else {
            None
        };
        let comment_only = differs
            && comment_only_line(
                left.as_ref().map(|(_, s)| s.as_str()),
                right.as_ref().map(|(_, s)| s.as_str()),
            );
        out.push(Line::Pair {
            left,
            right,
            differs,
            comment_only,
            spans,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(text: &str) -> File {
        File {
            path: "view/P/Blocks/fc1.awl".into(),
            text: text.into(),
        }
    }

    fn byte_spans(ranges: &[(usize, usize)]) -> Vec<Range<usize>> {
        ranges.iter().map(|&(start, end)| start..end).collect()
    }

    fn conflict(
        key: &str,
        base: Option<&str>,
        disk: Option<&str>,
        step7: Option<&str>,
    ) -> Conflict {
        Conflict {
            key: key.into(),
            disk: disk.map(file),
            step7: step7.map(file),
            base: base.map(file),
            disk_time: None,
            step7_time: None,
            base_time: None,
        }
    }

    #[test]
    fn comment_only_lines_and_string_literals() {
        assert!(comment_only_line(
            Some("      L 1; // old"),
            Some("      L 1; // new")
        ));
        assert!(comment_only_line(
            Some("// old header"),
            Some("// new header")
        ));
        assert!(comment_only_line(Some("(* old *)"), Some("(* new *)")));
        assert!(comment_only_line(Some("L 1; // old"), Some("L 1;")));
        assert!(!comment_only_line(Some("L 1; // old"), Some("L 2; // new")));
        // a // inside an STL/SCL string literal is not a comment
        assert!(!comment_only_line(
            Some("      L     'a // b';"),
            Some("      L     'a // c';"),
        ));
        assert!(!comment_only_line(
            Some("  s := 'x // old'; // c"),
            Some("  s := 'x // new'; // c"),
        ));
        assert!(comment_only_line(
            Some("  s := 'x // same'; // old"),
            Some("  s := 'x // same'; // new"),
        ));
        // `$$` is a dollar, so the quote after it ends the string; `$'` does not; `\` escapes nothing
        assert!(has_comment("  s := '$$'; // c"));
        assert!(!has_comment("  s := '$' // text';"));
        assert!(has_comment("  s := 'C:\\'; // c"));
        assert!(has_comment("// title comment\nFUNCTION FC 1 : VOID"));
        assert!(has_comment("  x := 1; // trailing"));
        assert!(!has_comment("  s := 'a // not a comment';"));
        assert!(!has_comment("  s := \"a // not a comment\";"));
    }

    /// (left number, right number, differs, comment only) of each row.
    fn rows(diff: &CodeDiff) -> Vec<(usize, usize, bool, bool)> {
        diff.lines
            .iter()
            .map(|l| match l {
                Line::Pair {
                    left,
                    right,
                    differs,
                    comment_only,
                    ..
                } => (
                    left.as_ref().map_or(0, |l| l.0),
                    right.as_ref().map_or(0, |r| r.0),
                    *differs,
                    *comment_only,
                ),
                Line::Gap(_) => panic!("a gap"),
            })
            .collect()
    }

    /// A project's block against an upload's, which has no comments, titles and blank lines:
    /// only the changed constant and the removed statement are differences.
    #[test]
    fn lost_comments_do_not_shift_the_code() {
        let project = "TITLE =Valve\n//Header\n\nNETWORK\nTITLE =Open\n//Why\n      L 60  // seconds\n\n      T #a  // keep\n      L DBNO\n      = #b\n//end\n";
        let upload = "NETWORK\nTITLE =\n      L 10\n      T #a\n      = #b\n";
        let facts = by_code(project, upload, true);
        assert!(facts.comments_differ);
        assert_eq!(
            rows(&facts),
            [
                (4, 1, false, false),
                (7, 3, true, false),
                (9, 4, false, false),
                (10, 0, true, false),
                (11, 5, false, false),
            ]
        );
        // the marks stay on the code: `60` against `10`, not the comment
        let Line::Pair { spans: Some(s), .. } = &facts.lines[1] else {
            panic!("no spans");
        };
        assert_eq!((s.left.len(), s.left[0].clone()), (1, 8..9));

        let all = by_code(project, upload, false);
        let code: Vec<_> = rows(&all).into_iter().filter(|r| r.2 && !r.3).collect();
        assert_eq!(code, [(7, 3, true, false), (10, 0, true, false)]);
        let left: Vec<_> = rows(&all).iter().map(|r| r.0).filter(|n| *n > 0).collect();
        assert_eq!(left, (1..=12).collect::<Vec<_>>());
    }

    #[test]
    fn equal_comments_show_and_a_quoted_slash_is_code() {
        let text = "// note\nL 1; // one\n";
        let same = by_code(text, text, true);
        assert!(!same.comments_differ);
        assert_eq!(rows(&same), [(1, 1, false, false), (2, 2, false, false)]);
        let quoted = by_code("L 'a // b';\n", "L 'a // c';\n", true);
        assert_eq!(rows(&quoted), [(1, 1, true, false)]);
        let alone = by_code("", "L 1;\n// c\n", true);
        assert_eq!(rows(&alone), [(0, 1, true, false)]);
    }

    #[test]
    fn changes_of_each_side() {
        let table = [
            (
                Some("a\nb\n"),
                Some("a\nc\nd\n"),
                Some("a\n"),
                "disk +2 −1 · STEP 7 +0 −1",
            ),
            (
                Some("a\n"),
                None,
                Some("b\n"),
                "disk deleted · STEP 7 +1 −1",
            ),
            (None, Some("a\n"), Some("b\n"), "disk new · STEP 7 new"),
        ];
        for (base, disk, step7, want) in table {
            assert_eq!(summary(&conflict("P/FC1", base, disk, step7)), want);
        }
        assert_eq!(about(&conflict("P/Sources/x", None, None, None)), "source");
        assert_eq!(
            about(&conflict("P/Symbols", None, None, None)),
            "symbol table"
        );
    }

    fn pair(l: Option<(usize, &str)>, r: Option<(usize, &str)>, differs: bool) -> Line {
        let spans = if differs {
            match (l, r) {
                (Some((_, lt)), Some((_, rt))) => char_spans(lt, rt),
                _ => None,
            }
        } else {
            None
        };
        Line::Pair {
            left: l.map(|(n, t)| (n, t.to_string())),
            right: r.map(|(n, t)| (n, t.to_string())),
            differs,
            comment_only: false,
            spans,
        }
    }

    #[test]
    fn symbol_rows_without_their_padding() {
        let row =
            "\"CntBoth                 \",\"C      13   \",\"COUNTER   \",\"dconf disk-side     \"";
        let mut c = conflict("S7_Program/Symbols", None, Some(row), Some(row));
        assert_eq!(
            shown(&c, row),
            "CntBoth  C      13  COUNTER  dconf disk-side"
        );
        c.key = "S7_Program/FC1".into();
        assert_eq!(shown(&c, row), row);
    }

    #[test]
    fn side_by_side() {
        let step7 = "1\n2\n3\n4\n5\n6\n7\n8\n9\n";
        let disk = "1\n2\n3\nfour\n5\n6\n7\n8\n9\nten\n";
        assert_eq!(
            preview(step7, disk, 1, 50),
            vec![
                Line::Gap(2),
                pair(Some((3, "3")), Some((3, "3")), false),
                pair(Some((4, "4")), Some((4, "four")), true),
                pair(Some((5, "5")), Some((5, "5")), false),
                Line::Gap(3),
                pair(Some((9, "9")), Some((9, "9")), false),
                pair(None, Some((10, "ten")), true),
            ]
        );
        // a replaced range of other lengths: paired from its top, the longer side alone after
        assert_eq!(
            preview("a\nb\nz\n", "a\nx\ny\nw\nz\n", 0, 50),
            vec![
                Line::Gap(1),
                pair(Some((2, "b")), Some((2, "x")), true),
                pair(None, Some((3, "y")), true),
                pair(None, Some((4, "w")), true),
                Line::Gap(1),
            ]
        );
        assert!(preview("same\n", "same\n", 3, 50).is_empty());
        let u = unified(&conflict("P/FC1", None, Some("a\nb\n"), Some("a\nc\n")));
        assert!(
            u.contains("--- a/view/P/Blocks/fc1.awl") && u.contains("-c\n+b\n"),
            "{u}"
        );
        assert_eq!(preview(step7, disk, 1, 2).len(), 2);
    }

    #[test]
    fn full_keeps_long_equal_runs_and_every_field() {
        let left: String = (1..=40).map(|i| format!("line {i}\n")).collect();
        let right = left.replace("line 21\n", "line twenty-one\n");
        let out = full(&left, &right);
        assert_eq!(out.len(), 40, "every line of both texts stays");
        assert!(
            out.iter().all(|l| matches!(l, Line::Pair { .. })),
            "no context gaps or folded equal runs"
        );
        let changed: Vec<usize> = out
            .iter()
            .enumerate()
            .filter_map(|(i, l)| matches!(l, Line::Pair { differs: true, .. }).then_some(i))
            .collect();
        assert_eq!(changed, vec![20]);
        // the 19 equal lines before and the 19 after are all there
        assert_eq!(
            out.first(),
            Some(&pair(Some((1, "line 1")), Some((1, "line 1")), false))
        );
        assert_eq!(
            out.last(),
            Some(&pair(Some((40, "line 40")), Some((40, "line 40")), false))
        );
    }

    #[test]
    fn full_pairs_every_line_including_equal_ones() {
        assert_eq!(
            full("a\nb\n", "a\nx\n"),
            vec![
                pair(Some((1, "a")), Some((1, "a")), false),
                pair(Some((2, "b")), Some((2, "x")), true),
            ]
        );
        assert_eq!(full("", "new\n"), vec![pair(None, Some((1, "new")), true)]);
        assert_eq!(full("old\n", ""), vec![pair(Some((1, "old")), None, true)]);
    }

    #[test]
    fn almost_alike_lines_mark_only_the_changed_characters() {
        let spans = char_spans("0-22%", "0-21%").expect("mostly alike");
        assert_eq!(spans.left, byte_spans(&[(3, 4)]));
        assert_eq!(spans.right, byte_spans(&[(3, 4)]));

        // Tabs expand to four spaces in both panes, so the ranges are display offsets.
        let spans = char_spans("a\tb", "a\tc").expect("one changed character");
        assert_eq!(spans.left, byte_spans(&[(5, 6)]));
        assert_eq!(spans.right, byte_spans(&[(5, 6)]));

        // UTF-8 offsets are byte offsets, and an added trailing char marks only the right side.
        let spans = char_spans("café", "café!").expect("one added character");
        assert!(spans.left.is_empty());
        assert_eq!(spans.right, byte_spans(&[(5, 6)]));

        // Several changed characters stay in one contiguous range on each side.
        let spans = char_spans("A M 10.1; // old", "A M 10.2; // new").expect("mostly alike");
        assert_eq!(spans.left, byte_spans(&[(7, 8), (13, 16)]));
        assert_eq!(spans.right, byte_spans(&[(7, 8), (13, 16)]));
    }

    #[test]
    fn dissimilar_or_one_sided_lines_have_no_char_spans() {
        assert_eq!(char_spans("abc", "xyz"), None);
        assert_eq!(char_spans("old", "a completely different line"), None);
        assert_eq!(char_spans("", "new"), None);
        assert_eq!(char_spans("same", "same"), None);
    }

    #[test]
    fn only_changed_paired_lines_carry_spans() {
        let lines = full(
            "same\nvalue 0-22%\nold\n",
            "same\nvalue 0-21%\ncompletely different\nadded\n",
        );
        let pair_at = |i: usize| match &lines[i] {
            Line::Pair { spans, differs, .. } => (*differs, spans.clone()),
            other => panic!("expected a pair, got {other:?}"),
        };
        assert_eq!(pair_at(0), (false, None));
        let (differs, spans) = pair_at(1);
        assert!(differs);
        assert_eq!(
            spans,
            Some(PairSpans {
                left: byte_spans(&[(9, 10)]),
                right: byte_spans(&[(9, 10)]),
            })
        );
        let (differs, spans) = pair_at(2);
        assert!(differs);
        assert_eq!(spans, None);
        let (differs, spans) = pair_at(3);
        assert!(differs);
        assert_eq!(spans, None);
    }

    #[test]
    fn titles() {
        let (tx, _rx) = std::sync::mpsc::channel();
        let r = Request {
            action: "import".into(),
            project: "plant".into(),
            conflicts: vec![conflict("P/FC1", None, None, None)],
            manager: None,
            diff: String::new(),
            scratch: PathBuf::new(),
            answer: tx,
        };
        assert_eq!(
            r.title(),
            "s7daemon: Disk → STEP 7 · 1 changed on both sides · plant"
        );
    }
}
