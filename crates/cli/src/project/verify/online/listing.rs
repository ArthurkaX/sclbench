//! The TSV `s7daemon-cli online-list` writes: the blocks of a CPU and of its
//! offline project as STEP 7's COM interface shows them, and STEP 7's own
//! compare of each block on both sides.

/// One listing: the `# key<TAB>value` lines before the header, and a row per
/// block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Listing {
    pub meta: Vec<(String, String)>,
    pub rows: Vec<Row>,
}

impl Listing {
    pub fn meta(&self, key: &str) -> Option<&str> {
        self.meta
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Row {
    pub block: String,
    pub cpu: Option<Props>,
    pub offline: Option<Props>,
    pub step7: Step7,
}

/// A block's properties on one side: the code's "Last modified" as
/// `YYYY-MM-DD HH:MM:SS` and the work memory it needs (MC7 + 36 bytes).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct Props {
    pub modified: Option<String>,
    pub size: Option<u32>,
    pub language: String,
}

/// `CompareOnlineOfflineEx`'s return code, as PLCSIM gave it on 12-10 for
/// blocks changed on purpose (online-probe-1210): an STL FC compiled with
/// other code and a DB with another initial value or member gave 1; both
/// compiled again from the same source gave 2; a DB whose actual value the
/// simulator was given gave 3, and 0 again once the value was put back; a
/// block not in the CPU, and every SFC or SFB, gave -1.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Step7 {
    /// The column is empty: the compare was left out, or the block is on one side.
    NotRun,
    Equal,
    Differs,
    TimeOnly,
    ValuesOnly,
    NotCompared,
    Other(i32),
    Error(String),
}

impl Step7 {
    fn parse(cell: &str) -> Self {
        let cell = cell.trim();
        if cell.is_empty() {
            return Self::NotRun;
        }
        match cell.parse::<i32>() {
            Ok(0) => Self::Equal,
            Ok(1) => Self::Differs,
            Ok(2) => Self::TimeOnly,
            Ok(3) => Self::ValuesOnly,
            Ok(-1) => Self::NotCompared,
            Ok(code) => Self::Other(code),
            Err(_) => Self::Error(cell.strip_prefix("err:").unwrap_or(cell).trim().to_owned()),
        }
    }

    pub fn label(&self) -> String {
        match self {
            Self::NotRun => "not run".into(),
            Self::Equal => "equal".into(),
            Self::Differs => "differs".into(),
            Self::TimeOnly => "time stamps only".into(),
            Self::ValuesOnly => "DB actual values only".into(),
            Self::NotCompared => "not compared".into(),
            Self::Other(code) => format!("code {code}"),
            Self::Error(message) => format!("error: {message}"),
        }
    }
}

const MAGIC: &str = "# sclbench online-blocks 1";

/// The columns a listing needs; the others may be missing.
struct Columns {
    block: usize,
    cpu: usize,
    cpu_modified: usize,
    cpu_size: usize,
    cpu_language: Option<usize>,
    offline: Option<usize>,
    offline_modified: Option<usize>,
    offline_size: Option<usize>,
    offline_language: Option<usize>,
    step7: Option<usize>,
}

impl Columns {
    fn read(header: &str) -> Result<Self, String> {
        let names: Vec<&str> = header.split('\t').map(str::trim).collect();
        let find = |name: &str| names.iter().position(|n| *n == name);
        let need = |name: &str| find(name).ok_or_else(|| format!("no column {name} in the header"));
        Ok(Self {
            block: need("block")?,
            cpu: need("cpu")?,
            cpu_modified: need("cpu_modified")?,
            cpu_size: need("cpu_size")?,
            cpu_language: find("cpu_language"),
            offline: find("offline"),
            offline_modified: find("offline_modified"),
            offline_size: find("offline_size"),
            offline_language: find("offline_language"),
            step7: find("step7"),
        })
    }
}

/// Parses a listing; the error names the line.
pub(crate) fn parse(text: &str) -> Result<Listing, String> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut lines = text
        .lines()
        .enumerate()
        .filter(|(_, l)| !l.trim().is_empty());
    match lines.next() {
        Some((_, first)) if first.trim_end() == MAGIC => {}
        _ => {
            return Err(format!("not a listing: the first line is not `{MAGIC}`"));
        }
    }
    let mut meta = Vec::new();
    let mut columns = None;
    let mut rows = Vec::new();
    for (index, line) in lines {
        let at = |e: String| format!("line {}: {e}", index + 1);
        if let Some(comment) = line.strip_prefix('#') {
            let (key, value) = comment
                .trim_start()
                .split_once('\t')
                .unwrap_or((comment.trim(), ""));
            meta.push((key.trim().to_owned(), value.trim().to_owned()));
            continue;
        }
        match &columns {
            None => columns = Some(Columns::read(line).map_err(at)?),
            Some(columns) => rows.push(row(columns, line).map_err(at)?),
        }
    }
    if columns.is_none() {
        return Err("the listing has no header line".into());
    }
    Ok(Listing { meta, rows })
}

fn row(columns: &Columns, line: &str) -> Result<Row, String> {
    let cells: Vec<&str> = line.split('\t').collect();
    let cell = |i: usize| cells.get(i).map_or("", |c| c.trim());
    let optional = |i: Option<usize>| i.map_or("", cell);
    let block = cell(columns.block).to_ascii_uppercase();
    if block.is_empty() {
        return Err("a row without a block name".into());
    }
    let cpu = side(
        cell(columns.cpu),
        cell(columns.cpu_modified),
        cell(columns.cpu_size),
        optional(columns.cpu_language),
    )?;
    // a listing without the offline columns says nothing of the offline side
    let offline = match columns.offline {
        None => None,
        Some(i) => side(
            cell(i),
            optional(columns.offline_modified),
            optional(columns.offline_size),
            optional(columns.offline_language),
        )?,
    };
    Ok(Row {
        block,
        cpu,
        offline,
        step7: Step7::parse(optional(columns.step7)),
    })
}

fn side(
    present: &str,
    modified: &str,
    size: &str,
    language: &str,
) -> Result<Option<Props>, String> {
    match present {
        "no" => return Ok(None),
        "yes" => {}
        other => return Err(format!("`{other}` where yes or no belongs")),
    }
    if !modified.is_empty() && !is_stamp(modified) {
        return Err(format!("`{modified}` is not a time as yyyy-MM-dd HH:mm:ss"));
    }
    Ok(Some(Props {
        modified: (!modified.is_empty()).then(|| modified.to_owned()),
        // an SFC's size is not implemented in COM: the cell stays empty
        size: size.parse().ok(),
        language: language.to_owned(),
    }))
}

fn is_stamp(text: &str) -> bool {
    let b = text.as_bytes();
    b.len() == 19
        && b.iter().enumerate().all(|(i, c)| match i {
            4 | 7 => *c == b'-',
            10 => *c == b' ',
            13 | 16 => *c == b':',
            _ => c.is_ascii_digit(),
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEAD: &str = "# sclbench online-blocks 1\n# project\tC:\\P\\x\n# module_state\t256\n\
        block\tcpu\tcpu_modified\tcpu_size\tcpu_language\toffline\toffline_modified\toffline_size\toffline_language\tstep7\n";

    #[test]
    fn rows_of_each_kind() {
        let text = format!(
            "{HEAD}FC1\tyes\t2026-12-10 12:15:28\t44\tSTL\tyes\t2026-12-10 12:17:03\t44\tSTL\t2\n\
             fc3\tyes\t2026-12-10 12:15:28\t44\tSTL\tno\t\t\t\t\n\
             FC4\tno\t\t\t\tyes\t2026-12-10 12:17:03\t44\tSTL\t\n\
             SFC1\tyes\t1994-11-02 11:13:22\t\tSTL\tyes\t1994-11-02 11:13:22\t\tSTL\t-1\n"
        );
        let listing = parse(&text).unwrap();
        assert_eq!(listing.meta("module_state"), Some("256"));
        assert_eq!(listing.meta("project"), Some("C:\\P\\x"));
        let r = &listing.rows;
        assert_eq!(r.len(), 4);
        assert_eq!(r[0].step7, Step7::TimeOnly);
        assert_eq!(
            r[0].cpu.as_ref().unwrap().modified.as_deref(),
            Some("2026-12-10 12:15:28")
        );
        assert_eq!(r[1].block, "FC3");
        assert!(r[1].offline.is_none() && r[1].step7 == Step7::NotRun);
        assert!(r[2].cpu.is_none());
        assert_eq!(r[3].cpu.as_ref().unwrap().size, None);
        assert_eq!(r[3].step7, Step7::NotCompared);
    }

    #[test]
    fn step7_codes() {
        let cases = [
            ("", Step7::NotRun),
            ("0", Step7::Equal),
            ("1", Step7::Differs),
            ("2", Step7::TimeOnly),
            ("3", Step7::ValuesOnly),
            ("-1", Step7::NotCompared),
            ("7", Step7::Other(7)),
            (
                "err: Online: no connection",
                Step7::Error("Online: no connection".into()),
            ),
        ];
        for (cell, want) in cases {
            assert_eq!(Step7::parse(cell), want, "{cell:?}");
        }
    }

    #[test]
    fn refusals_name_the_line() {
        let cases = [
            ("block\tcpu\n", "not a listing"),
            (
                "# sclbench online-blocks 1\nblock\tcpu\tcpu_size\n",
                "no column cpu_modified",
            ),
            ("# sclbench online-blocks 1\n# x\ty\n", "no header"),
            (
                &format!("{HEAD}FC1\tmaybe\t\t\t\tno\t\t\t\t\n"),
                "line 5: `maybe`",
            ),
            (
                &format!("{HEAD}FC1\tyes\t12/10/2026 12:15:28\t44\tSTL\tno\t\t\t\t\n"),
                "line 5: `12/10/2026",
            ),
        ];
        for (text, want) in cases {
            let error = parse(text).unwrap_err();
            assert!(error.contains(want), "{error} lacks {want}");
        }
    }

    #[test]
    fn a_byte_order_mark_and_crlf_are_read() {
        let text = format!("\u{feff}{}", HEAD.replace('\n', "\r\n"))
            + "OB1\tyes\t2026-12-07 04:13:25\t1594\tSTL\tyes\t2026-12-07 04:13:25\t1594\tSTL\t0\r\n";
        let listing = parse(&text).unwrap();
        assert_eq!(listing.rows[0].step7, Step7::Equal);
        assert_eq!(listing.rows[0].cpu.as_ref().unwrap().size, Some(1594));
    }
}
