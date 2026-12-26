//! The import's log (`import.log` in the build's program folder), read while the import runs:
//! each line is `HH:mm:ss TEXT`, and the line forms below are the ones the import writes. A line
//! is taken only once it ends (a reader may still catch one in the middle). The run's progress
//! follows from them: the symbols, then one count per source of the order file compiled or
//! failed, then the generated blocks' originals put back.

/// What one line of the log says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Line {
    /// `symbols imported (N new)`.
    Symbols(u64),
    /// `FB5 ok (fb5.scl)`: a source of the build compiled.
    Compiled(String),
    /// `FB5 FAILED (fb5.scl): …`, `FB5 NOT ADDED (fb5.scl): …`, `FB5 MISSING SOURCE fb5.scl`: a
    /// source of the build that wrote no block (its original is put back where there is one).
    Failed { block: String, why: String },
    /// `  FB5 error: E: L 12 C 3: …`: the SCL compiler's message for a failed source.
    CompileError { block: String, message: String },
    /// `batch batch003 of 12: ok, not written 0`.
    Batch { name: String, sources: u64 },
    /// `FB7 generated: …`: a block held without its declarations, compiled from its generated
    /// source before the sources naming it.
    Generated(String),
    /// `FB7 original put back`, `FB7 restored`: an original block in place again.
    PutBack(String),
    /// `compiled 312, failed 2, kept 14`: the script's last count.
    Summary {
        compiled: u64,
        failed: u64,
        kept: u64,
    },
    /// `ERROR …`: the script stopped (`Fail`); nothing after it.
    Error(String),
    /// `WARNING …`: said, the script goes on.
    Warning(String),
    /// Any other line (the project, the program, a copied block).
    Other(String),
}

/// The text after the `HH:mm:ss ` the script puts in front of each line.
fn text(line: &str) -> &str {
    let line = line
        .trim_end_matches(['\r', '\n'])
        .trim_start_matches('\u{feff}');
    let b = line.as_bytes();
    let stamped = b.len() >= 9
        && b[2] == b':'
        && b[5] == b':'
        && b[8] == b' '
        && [0, 1, 3, 4, 6, 7].iter().all(|&i| b[i].is_ascii_digit());
    match stamped {
        true => &line[9..],
        false => line,
    }
}

/// A block's name as the order file writes it: letters, then digits (`FB5`, `UDT12`, `SFC20`).
fn is_block(word: &str) -> bool {
    let digits = word.trim_start_matches(|c: char| c.is_ascii_uppercase());
    digits.len() < word.len() && !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit())
}

fn number(s: &str) -> Option<u64> {
    s.trim().parse().ok()
}

/// `compiled N, failed M, kept K[, dropped D]`.
fn summary(t: &str) -> Option<Line> {
    let mut parts = t.split(", ");
    let compiled = number(parts.next()?.strip_prefix("compiled ")?)?;
    let failed = number(parts.next()?.strip_prefix("failed ")?)?;
    let kept = number(parts.next()?.strip_prefix("kept ")?)?;
    Some(Line::Summary {
        compiled,
        failed,
        kept,
    })
}

/// `batch NAME of N: …`.
fn batch(t: &str) -> Option<Line> {
    let rest = t.strip_prefix("batch ")?;
    let (name, rest) = rest.split_once(" of ")?;
    let (n, _) = rest.split_once(':')?;
    Some(Line::Batch {
        name: name.to_string(),
        sources: number(n)?,
    })
}

/// A line about one block: `FB5 …`.
fn about_block(t: &str) -> Option<Line> {
    let (block, rest) = t.split_once(' ')?;
    if !is_block(block) {
        return None;
    }
    let block = block.to_string();
    let failed = |why: &str| Line::Failed {
        block: block.clone(),
        why: why.trim().to_string(),
    };
    Some(match rest {
        _ if rest.starts_with("ok (") => Line::Compiled(block),
        _ if rest.starts_with("FAILED") => failed(rest),
        _ if rest.starts_with("NOT ADDED") => failed(rest),
        _ if rest.starts_with("MISSING SOURCE") => failed(rest),
        _ if rest.starts_with("generated:") => Line::Generated(block),
        _ if rest.starts_with("original put back") || rest.starts_with("restored") => {
            Line::PutBack(block)
        }
        _ => Line::Other(t.to_string()),
    })
}

pub fn parse(line: &str) -> Line {
    let t = text(line);
    if let Some(error) = t.strip_prefix("ERROR ") {
        return Line::Error(error.to_string());
    }
    if let Some(warning) = t.strip_prefix("WARNING ") {
        return Line::Warning(warning.to_string());
    }
    if let Some(n) = t
        .strip_prefix("symbols imported (")
        .and_then(|r| r.strip_suffix(" new)"))
        .and_then(number)
    {
        return Line::Symbols(n);
    }
    // the compiler's messages under a failed source: two spaces in front
    if let Some((block, message)) = t
        .strip_prefix("  ")
        .and_then(|r| r.split_once(" error: "))
        .filter(|(b, _)| is_block(b))
    {
        return Line::CompileError {
            block: block.to_string(),
            message: message.to_string(),
        };
    }
    summary(t)
        .or_else(|| batch(t))
        .or_else(|| about_block(t))
        .unwrap_or_else(|| Line::Other(t.to_string()))
}

/// Where the write is, as the log tells it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Progress {
    /// `prepare` (the project opened, blocks copied, sources generated), `symbols`, `compile`,
    /// `put-back`.
    pub phase: &'static str,
    /// Sources of the order file done (compiled or failed), of `total`.
    pub done: u64,
    pub total: u64,
    /// The block the last line was about.
    pub item: Option<String>,
    pub failed: Vec<String>,
    /// The compiler's first message per failed block.
    pub errors: Vec<(String, String)>,
    pub symbols: Option<u64>,
    pub summary: Option<(u64, u64, u64)>,
    pub error: Option<String>,
    pub warnings: Vec<String>,
}

impl Progress {
    /// Before the first line: `total` sources to compile.
    pub fn new(total: u64) -> Progress {
        Progress {
            phase: "prepare",
            total,
            ..Progress::default()
        }
    }

    /// One more line of the log; whether the progress moved.
    pub fn take(&mut self, line: &str) -> bool {
        let before = (self.phase, self.done, self.item.clone());
        match parse(line) {
            Line::Symbols(n) => {
                self.phase = "symbols";
                self.symbols = Some(n);
            }
            Line::Compiled(block) => {
                self.phase = "compile";
                self.done += 1;
                self.item = Some(block);
            }
            Line::Failed { block, .. } => {
                self.phase = "compile";
                self.done += 1;
                if !self.failed.contains(&block) {
                    self.failed.push(block.clone());
                }
                self.item = Some(block);
            }
            Line::CompileError { block, message } => {
                if !self.errors.iter().any(|(b, _)| *b == block) {
                    self.errors.push((block, message));
                }
            }
            Line::Batch { .. } => self.phase = "compile",
            Line::Generated(block) => {
                // before the first batch: the sources of blocks without one are being made
                if self.phase == "symbols" {
                    self.phase = "prepare";
                }
                self.item = Some(block);
            }
            Line::PutBack(block) => {
                // a `restore` line of a patch comes before the compiles: only after them is it
                // the put-back of the generated blocks' originals
                if self.done > 0 || self.phase == "compile" {
                    self.phase = "put-back";
                }
                self.item = Some(block);
            }
            Line::Summary {
                compiled,
                failed,
                kept,
            } => self.summary = Some((compiled, failed, kept)),
            Line::Error(why) => self.error = Some(why),
            Line::Warning(w) => self.warnings.push(w),
            Line::Other(_) => {}
        }
        // a count never passes the total: a block compiled twice (an FB's declarations first)
        self.total = self.total.max(self.done);
        before != (self.phase, self.done, self.item.clone())
    }
}

/// The complete lines of the log's bytes past the first `seen`, and how far they reach. A file
/// shorter than `seen` was written anew: read from its start.
pub fn new_lines(bytes: &[u8], seen: usize) -> (Vec<String>, usize) {
    let seen = if bytes.len() < seen { 0 } else { seen };
    let rest = &bytes[seen..];
    let Some(end) = rest.iter().rposition(|&b| b == b'\n') else {
        return (Vec::new(), seen);
    };
    let lines = String::from_utf8_lossy(&rest[..end])
        .split('\n')
        .filter(|l| !l.trim().is_empty())
        .map(str::to_string)
        .collect();
    (lines, seen + end + 1)
}

/// The sources an order file compiles: its lines naming a file (not a verb).
pub fn sources_in(order: &str) -> u64 {
    const VERBS: [&str; 7] = [
        "copy",
        "generate",
        "library",
        "restore",
        "copy-other",
        "generate-other",
        "drop",
    ];
    order
        .lines()
        .filter_map(|l| {
            let mut w = l.split('\t');
            let (first, second) = (w.next()?.trim(), w.next()?.trim());
            (first != "names" && !second.is_empty() && !VERBS.contains(&second)).then_some(())
        })
        .count() as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every form `ops::import_build` writes through `say`, as it writes it.
    #[test]
    fn the_line_forms_of_the_script() {
        let failed = |b: &str, why: &str| Line::Failed {
            block: b.into(),
            why: why.into(),
        };
        let other = |t: &str| Line::Other(t.into());
        let table: Vec<(&str, Line)> = vec![
            (
                "14:02:01 project Plant_A (C:\\S7\\Plant_A_R)",
                other("project Plant_A (C:\\S7\\Plant_A_R)"),
            ),
            (
                "14:02:02 program S7 Program(1): 440 of 446 blocks of the build there",
                other("program S7 Program(1): 440 of 446 blocks of the build there"),
            ),
            ("14:02:09 symbols imported (418 new)", Line::Symbols(418)),
            (
                "14:02:10 SFC20 copied from the Standard Library (System Function Blocks)",
                other("SFC20 copied from the Standard Library (System Function Blocks)"),
            ),
            (
                "14:02:11 FB7 generated: its record holds initial values, which STEP 7's source lacks; the build's declarations used",
                Line::Generated("FB7".into()),
            ),
            ("14:02:40 FB7 generated: ok", Line::Generated("FB7".into())),
            (
                "14:02:41 batch batch001 of 12: ok, not written 0",
                Line::Batch {
                    name: "batch001".into(),
                    sources: 12,
                },
            ),
            ("14:02:41 FB12 ok (fb12_Motor.scl)", Line::Compiled("FB12".into())),
            ("14:02:41 UDT3 ok (udt3.awl)", Line::Compiled("UDT3".into())),
            (
                "14:03:00 FC40 FAILED (fc40.scl): no block written; open the source in SIMATIC Manager and compile it to see the errors; the original block copied back",
                failed(
                    "FC40",
                    "FAILED (fc40.scl): no block written; open the source in SIMATIC Manager and compile it to see the errors; the original block copied back",
                ),
            ),
            (
                "14:03:00   FC40 error: E: L 12 C 3: Invalid data type",
                Line::CompileError {
                    block: "FC40".into(),
                    message: "E: L 12 C 3: Invalid data type".into(),
                },
            ),
            (
                "14:03:01 FB13 NOT ADDED (a_very_long_source_name_of_fb13.scl): E_FAIL; the block stays as it was",
                failed(
                    "FB13",
                    "NOT ADDED (a_very_long_source_name_of_fb13.scl): E_FAIL; the block stays as it was",
                ),
            ),
            (
                "14:03:02 DB9 MISSING SOURCE db9.awl",
                failed("DB9", "MISSING SOURCE db9.awl"),
            ),
            ("14:05:00 FB7 original put back", Line::PutBack("FB7".into())),
            (
                "14:05:00 FB8 original put back (from the other project)",
                Line::PutBack("FB8".into()),
            ),
            (
                "14:01:59 FC2 restored; the original block copied back",
                Line::PutBack("FC2".into()),
            ),
            (
                "14:05:01 DB300 (an empty instance) removed",
                other("DB300 (an empty instance) removed"),
            ),
            (
                "14:05:02 compiled 312, failed 2, kept 14",
                Line::Summary {
                    compiled: 312,
                    failed: 2,
                    kept: 14,
                },
            ),
            (
                "14:05:02 compiled 3, failed 0, kept 1, dropped 2",
                Line::Summary {
                    compiled: 3,
                    failed: 0,
                    kept: 1,
                },
            ),
            ("14:05:02 failed: FC40 FB13", other("failed: FC40 FB13")),
            (
                "14:02:00 ERROR no order.txt in C:\\b\\PLC",
                Line::Error("no order.txt in C:\\b\\PLC".into()),
            ),
            (
                "14:02:00 WARNING C:\\Program Files (x86)\\Siemens\\Step7\\NotiFile.dat is not writable by dev: each change of the project waits 2.6 s for it",
                Line::Warning("C:\\Program Files (x86)\\Siemens\\Step7\\NotiFile.dat is not writable by dev: each change of the project waits 2.6 s for it".into()),
            ),
            // the UTF-8 mark of Set-Content and a CR of the file's line end
            ("\u{feff}14:02:01 FB1 ok (fb1.scl)\r", Line::Compiled("FB1".into())),
            // a line without the time: taken as it is
            ("symbols imported (0 new)", Line::Symbols(0)),
        ];
        for (line, want) in table {
            assert_eq!(parse(line), want, "{line:?}");
        }
    }

    #[test]
    fn the_progress_of_a_write() {
        let mut p = Progress::new(3);
        assert_eq!(p.phase, "prepare");
        assert!(p.take("10:00:00 symbols imported (4 new)"));
        assert_eq!((p.phase, p.symbols), ("symbols", Some(4)));
        // a generated block before the compiles moves no count: the sources are being made (the
        // guest showed `symbols 0/103` through that minute)
        p.take("10:00:01 FB7 generated: ok");
        assert_eq!((p.phase, p.done), ("prepare", 0));
        assert!(p.take("10:00:02 FC1 ok (fc1.scl)"));
        assert!(p.take("10:00:03 FC2 FAILED (fc2.scl): no block written"));
        p.take("10:00:03   FC2 error: E: L 1 C 1: Syntax error");
        p.take("10:00:03   FC2 error: E: L 2 C 1: another");
        assert!(p.take("10:00:04 FB3 ok (fb3.scl)"));
        assert_eq!((p.phase, p.done, p.total), ("compile", 3, 3));
        assert!(p.take("10:00:05 FB7 original put back"));
        assert_eq!((p.phase, p.item.as_deref()), ("put-back", Some("FB7")));
        p.take("10:00:06 compiled 2, failed 1, kept 1");
        assert_eq!(p.summary, Some((2, 1, 1)));
        assert_eq!(p.failed, ["FC2"]);
        assert_eq!(
            p.errors,
            [("FC2".to_string(), "E: L 1 C 1: Syntax error".to_string())]
        );
        // a block compiled twice stretches the total, never past it
        p.take("10:00:07 FB3 ok (fb3.scl)");
        assert_eq!((p.done, p.total), (4, 4));
    }

    #[test]
    fn only_whole_lines_are_read() {
        let (lines, seen) = new_lines(b"a\nb\nc", 0);
        assert_eq!((lines, seen), (vec!["a".to_string(), "b".into()], 4));
        let (lines, seen) = new_lines(b"a\nb\nc\n", seen);
        assert_eq!((lines, seen), (vec!["c".to_string()], 6));
        assert_eq!(new_lines(b"a\nb\nc\n", 6), (vec![], 6));
        // written anew, shorter: from the start
        assert_eq!(new_lines(b"x\n", 6), (vec!["x".to_string()], 2));
        assert_eq!(new_lines(b"a\r\n\r\nb\r\n", 0).0, ["a\r", "b\r"]);
    }

    #[test]
    fn the_sources_of_an_order_file() {
        let order = "SFC1\tlibrary\nFC1\tfc1.scl\nFB2\tfb2.scl\nFB7\tgenerate\nDB3\tdb3.awl\n\
                     FC9\tcopy\nFC10\tcopy\toriginal\nnames\tFC9\tx\nFC11\trestore\n";
        assert_eq!(sources_in(order), 3);
    }
}
