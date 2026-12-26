//! Tab-separated tables as `tools/name_metric.py` reads and writes them
//! (Python's `csv` with a tab delimiter): a header line, then one record a
//! line; a field holding a quote, a tab or a line end is quoted, `""` being
//! a quote in it.

use std::collections::HashMap;

/// The records of `text` as maps from the header's column names; an empty
/// text has none.
pub fn records(text: &str) -> Vec<HashMap<String, String>> {
    let mut lines = text.lines().filter(|line| !line.trim().is_empty());
    let Some(header) = lines.next() else {
        return Vec::new();
    };
    let header = fields(header);
    lines
        .map(|line| header.iter().cloned().zip(fields(line)).collect())
        .collect()
}

/// The column names of `text`, in their order; the blank lines before the
/// header are skipped as [`records`] skips them.
pub fn header(text: &str) -> Vec<String> {
    text.lines()
        .find(|line| !line.trim().is_empty())
        .map(fields)
        .unwrap_or_default()
}

/// The fields of one line, quotes taken off.
fn fields(line: &str) -> Vec<String> {
    let line = line.strip_suffix('\r').unwrap_or(line);
    let mut out = Vec::new();
    let mut field = String::new();
    // in a quoted field, and whether the field has begun
    let (mut quoted, mut begun) = (false, false);
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match (quoted, c) {
            (true, '"') if chars.peek() == Some(&'"') => {
                chars.next();
                field.push('"');
            }
            (true, '"') => quoted = false,
            (true, _) => field.push(c),
            (false, '"') if !begun => (quoted, begun) = (true, true),
            (false, '\t') => {
                out.push(std::mem::take(&mut field));
                begun = false;
            }
            (false, _) => {
                field.push(c);
                begun = true;
            }
        }
    }
    out.push(field);
    out
}

/// One field as the writer puts it: quoted when it holds a quote, a tab or
/// a line end.
pub fn quote(field: &str) -> String {
    match field.contains(['"', '\t', '\n', '\r']) {
        true => format!("\"{}\"", field.replace('"', "\"\"")),
        false => field.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fields_split_at_tabs_and_lose_their_quotes() {
        let cases: [(&str, &[&str]); 6] = [
            ("a\tb\tc", &["a", "b", "c"]),
            ("a\t\tc", &["a", "", "c"]),
            ("a\tb\t", &["a", "b", ""]),
            ("\"x\ty\"\tz", &["x\ty", "z"]),
            ("\"say \"\"hi\"\"\"\t1\r", &["say \"hi\"", "1"]),
            ("", &[""]),
        ];
        for (line, want) in cases {
            assert_eq!(fields(line), want, "{line:?}");
        }
    }

    #[test]
    fn records_are_keyed_by_the_header() {
        let text = "kind\titem\tmajority\nvar\tFB1.IN0\tsame\n\nblock\tDB 2\n";
        let rows = records(text);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0]["item"], "FB1.IN0");
        assert_eq!(rows[1].get("majority"), None);
        assert_eq!(header(text), ["kind", "item", "majority"]);
    }

    #[test]
    fn quote_round_trips() {
        for field in ["plain", "with\ttab", "with \"quote\""] {
            assert_eq!(fields(&quote(field)), [field]);
        }
    }
}
