//! Step 2: an IO list read into the project file by `sclbench io import`,
//! and what the guide shows of its report.

use std::path::Path;

/// Why a file cannot be taken as it is, before any command runs.
pub fn refusal(file: &Path) -> Option<&'static str> {
    let ext = file
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "xlsx" | "xlsm" | "xls" | "ods" => Some(
            "Excel files are not read: open it in Excel, Save As CSV (or Text, tab \
             delimited), then choose that file",
        ),
        _ if !file.is_file() => Some("no such file"),
        _ => None,
    }
}

/// `sclbench io import STORE FILE [--folder ID]`; the folder is named when
/// the project has several programs, as the command asks for it then.
pub fn args(store: &Path, file: &Path, folder: Option<&str>) -> Vec<String> {
    let mut args = vec![
        "io".to_owned(),
        "import".to_owned(),
        store.display().to_string(),
        file.display().to_string(),
    ];
    if let Some(folder) = folder {
        args.extend(["--folder".to_owned(), folder.to_owned()]);
    }
    args
}

/// What the import reported, for the card.
#[derive(Default, PartialEq, Eq, Debug)]
pub struct Outcome {
    /// Its last line: rows, format and every count.
    pub summary: Option<String>,
    /// Per kind of row, in the order of [`KINDS`], those with any rows.
    pub counts: Vec<(&'static str, usize)>,
    /// Rows the user may want to look at (conflicts, skipped ...), the
    /// first [`SHOWN`] of them, fields apart by two spaces.
    pub problems: Vec<String>,
    pub more_problems: usize,
}

/// The kinds of rows the import reports, in plain words.
pub const KINDS: [(&str, &str); 7] = [
    ("proposed", "proposed as names"),
    ("already", "named so already"),
    ("name-needed", "need a name by hand: the tag cannot be one"),
    ("conflict", "conflicts: the address has another name"),
    ("duplicate", "a second row for one address, left out"),
    ("skipped", "skipped: no address read"),
    ("truncated", "comments cut to 80 characters"),
];

const SHOWN: usize = 12;

pub fn outcome(output: &str) -> Outcome {
    let mut out = Outcome::default();
    let mut counts = [0usize; KINDS.len()];
    for line in output.lines() {
        if line.contains(" IO rows (") {
            out.summary = Some(crate::settings::plain_text(line));
            continue;
        }
        let Some((kind, rest)) = line.split_once('\t') else {
            continue;
        };
        let Some(at) = KINDS.iter().position(|(k, _)| *k == kind) else {
            continue;
        };
        counts[at] += 1;
        if !matches!(kind, "proposed" | "already") {
            if out.problems.len() < SHOWN {
                out.problems
                    .push(format!("{kind}  row {}", rest.replace('\t', "  ")));
            } else {
                out.more_problems += 1;
            }
        }
    }
    out.counts = KINDS
        .iter()
        .zip(counts)
        .filter(|(_, n)| *n > 0)
        .map(|((_, words), n)| (*words, n))
        .collect();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn excel_is_refused_with_the_way_out() {
        let cases = [
            ("list.xlsx", true),
            ("LIST.XLS", true),
            ("plan.ods", true),
            ("/nonexistent/list.csv", true),
        ];
        for (file, refused) in cases {
            assert_eq!(refusal(Path::new(file)).is_some(), refused, "{file}");
        }
        assert!(
            refusal(Path::new("a.xlsx"))
                .unwrap()
                .contains("Save As CSV")
        );
        let here = std::env::current_exe().unwrap();
        assert_eq!(refusal(&here), None);
    }

    #[test]
    fn the_folder_is_named_only_when_given() {
        let a = args(Path::new("/p.sclb"), Path::new("/io.csv"), None);
        assert_eq!(a, ["io", "import", "/p.sclb", "/io.csv"]);
        let a = args(Path::new("/p.sclb"), Path::new("/io.csv"), Some("00000002"));
        assert_eq!(&a[4..], ["--folder", "00000002"]);
    }

    #[test]
    fn the_report_is_counted_and_problems_listed() {
        let output = "proposed\t2\tI 16.0\tPumpOn\t// pump on\t#1\n\
                      proposed\t3\tI 16.1\tPumpOff\t#2\n\
                      conflict\t4\tI 16.2\tValve\tnamed Valve_1 already\n\
                      skipped\t9\tXX 1\tSpare\n\
                      name-needed\t10\tQ 4.0\t1-bad tag\n\
                      list.csv: 5 IO rows (csv UTF-8, address=1,name=2), proposed 2, already 0, \
                      name needed 1, conflicts 1, duplicates 0, skipped 1, truncated 0, blocks left out 0\n";
        let out = outcome(output);
        assert!(
            out.summary
                .as_deref()
                .unwrap()
                .starts_with("list.csv: 5 IO rows")
        );
        assert_eq!(
            out.counts,
            [
                ("proposed as names", 2),
                ("need a name by hand: the tag cannot be one", 1),
                ("conflicts: the address has another name", 1),
                ("skipped: no address read", 1),
            ]
        );
        assert_eq!(
            out.problems,
            [
                "conflict  row 4  I 16.2  Valve  named Valve_1 already",
                "skipped  row 9  XX 1  Spare",
                "name-needed  row 10  Q 4.0  1-bad tag",
            ]
        );
        let many: String = (0..20).map(|i| format!("skipped\t{i}\tX\n")).collect();
        let out = outcome(&many);
        assert_eq!((out.problems.len(), out.more_problems), (SHOWN, 20 - SHOWN));
        assert_eq!(
            outcome("io.csv: no header row with an address column"),
            Outcome::default()
        );
        let cells = "list.csv: 131 IO rows (csv UTF-8, address=1,name=2,comment=4, found from \
                     the cells (no header row; --sheet-cols address=1,name=2,comment=4 gives \
                     them)), proposed 123, already 0, name needed 8, left blank 0, conflicts 0, \
                     duplicates 0, skipped 0, truncated 0, blocks left out 0";
        let out = outcome(cells);
        let summary = out.summary.unwrap();
        assert!(!summary.contains("--"), "{summary}");
        assert!(
            summary.contains("columns read from the cells: address=1,name=2,comment=4"),
            "{summary}"
        );
        let failed = crate::settings::plain_text(
            "no column reads as addresses: try --sheet-cols address=1,name=2\n",
        );
        assert!(!failed.contains("--sheet-cols"), "{failed}");
        assert!(failed.contains("address=1,name=2"), "{failed}");
    }
}
