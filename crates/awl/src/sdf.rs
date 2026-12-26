use crate::{Diagnostic, DiagnosticKind};

/// The widths of an SDF row's fields (name, address, type, comment): the
/// widths of the `SYMLIST.DBF` fields they come from.
pub const SDF_WIDTHS: [usize; 4] = [24, 12, 10, 80];

/// One SDF row of the four fields (name, address, type, comment), each in
/// quotes and padded with blanks to [`SDF_WIDTHS`] by its own length, with
/// CRLF: the format STEP 7 exports and imports a symbol table in. A field
/// longer than its width is written whole, and quotes inside a field are
/// written as they are (VM evidence in dsym: STEP 7 does not escape quotes).
pub fn sdf_line(fields: [&str; 4]) -> String {
    let mut out = String::new();
    for (i, (value, width)) in fields.iter().zip(SDF_WIDTHS).enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push('"');
        let clean = value.replace(['\r', '\n'], " ");
        out.push_str(&clean);
        out.extend(std::iter::repeat_n(
            ' ',
            width.saturating_sub(clean.chars().count()),
        ));
        out.push('"');
    }
    out.push_str("\r\n");
    out
}

/// A row's four fields as STEP 7 reads them: the text between the first
/// and the last quote, split at the first three `","`; a quote inside a
/// field is part of it. `None` for a row without four fields.
pub fn step7_sdf_fields(row: &[u8]) -> Option<[&[u8]; 4]> {
    let inner = row.strip_prefix(b"\"")?.strip_suffix(b"\"")?;
    let mut fields = [&inner[..0]; 4];
    let mut rest = inner;
    for field in fields.iter_mut().take(3) {
        let at = rest.windows(3).position(|w| w == b"\",\"")?;
        *field = &rest[..at];
        rest = &rest[at + 3..];
    }
    fields[3] = rest;
    Some(fields)
}

#[derive(Debug, Clone, PartialEq, Eq)]
/// One parsed SDF row; fields retain their original bytes and padding.
pub struct SdfEntry {
    pub name: Vec<u8>,
    pub address: Vec<u8>,
    pub data_type: Vec<u8>,
    pub comment: Vec<u8>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
/// Parsed SDF entries and malformed-row diagnostics.
pub struct SdfParse {
    pub entries: Vec<SdfEntry>,
    pub diagnostics: Vec<Diagnostic>,
}
/// Parse quoted SDF rows as STEP 7 reads them, retaining field bytes and
/// reporting malformed rows.
pub fn parse_sdf(data: &[u8]) -> SdfParse {
    let (mut entries, mut diagnostics) = (Vec::new(), Vec::new());
    for (idx, line) in data.split(|b| *b == b'\n').enumerate() {
        let row = line.strip_suffix(b"\r").unwrap_or(line);
        if row.is_empty() {
            continue;
        }
        if let Some([name, address, data_type, comment]) = step7_sdf_fields(row) {
            entries.push(SdfEntry {
                name: name.to_vec(),
                address: address.to_vec(),
                data_type: data_type.to_vec(),
                comment: comment.to_vec(),
            });
        } else {
            diagnostics.push(Diagnostic {
                kind: DiagnosticKind::MalformedSdfRow,
                line: idx + 1,
                column: None,
                unit: None,
                message: "expected exactly four quoted comma-separated fields".into(),
            });
        }
    }
    SdfParse {
        entries,
        diagnostics,
    }
}

#[cfg(test)]
mod tests {
    use super::{parse_sdf, sdf_line, step7_sdf_fields};

    /// A row as STEP 7 exported it (VM, a test project whose comment had
    /// quotes): quotes as they are, the value padded to the width.
    #[test]
    fn a_row_is_written_as_step7_exports_it() {
        let fields = ["s7", "M       0.5", "BOOL", "has, comma and \"quote\""];
        let step7 = format!(
            "\"s7{}\",\"M       0.5 \",\"BOOL      \",\"has, comma and \"quote\"{}\"\r\n",
            " ".repeat(22),
            " ".repeat(58)
        );
        assert_eq!(sdf_line(fields), step7);
        let row = step7.trim_end().as_bytes();
        let read = step7_sdf_fields(row).unwrap();
        assert_eq!(
            read.map(|f| String::from_utf8_lossy(f).trim_end().to_string()),
            fields
        );
        let parsed = parse_sdf(step7.as_bytes());
        let comment = String::from_utf8(parsed.entries[0].comment.clone()).unwrap();
        assert_eq!(comment.trim_end(), fields[3]);
    }

    #[test]
    fn quotes_round_trip_at_start_middle_end_and_doubled() {
        let cases = [
            ["\"start", "M       0.0", "BOOL", "\"start"],
            ["mid\"dle", "M       0.1", "BOOL", "mid\"dle"],
            ["end\"", "M       0.2", "BOOL", "end\""],
            ["a\"\"b", "M       0.3", "BOOL", "c\"\"d"],
        ];
        for fields in cases {
            let line = sdf_line(fields);
            let parsed = parse_sdf(line.as_bytes());
            assert!(parsed.diagnostics.is_empty(), "{fields:?}");
            let entry = &parsed.entries[0];
            let got = [
                String::from_utf8(entry.name.clone()).unwrap(),
                String::from_utf8(entry.address.clone()).unwrap(),
                String::from_utf8(entry.data_type.clone()).unwrap(),
                String::from_utf8(entry.comment.clone()).unwrap(),
            ];
            assert_eq!(got.each_ref().map(|s| s.trim_end()), fields);
        }
    }

    #[test]
    fn step7_reads_fields_by_their_separators() {
        type Fields<'a> = Option<[&'a [u8]; 4]>;
        // (row, its fields or None)
        let cases: [(&[u8], Fields); 5] = [
            (
                b"\"a\",\"M 0.0\",\"BOOL\",\"\"",
                Some([b"a", b"M 0.0", b"BOOL", b""]),
            ),
            (
                b"\"a\",\"M 0.0\",\"BOOL\",\"x\",\"y\"",
                Some([b"a", b"M 0.0", b"BOOL", b"x\",\"y"]),
            ),
            (b"\"a\",\"M 0.0\",\"BOOL\"", None),
            (b"a,M 0.0,BOOL,", None),
            (b"\"", None),
        ];
        for (row, want) in cases {
            assert_eq!(
                step7_sdf_fields(row),
                want,
                "{}",
                String::from_utf8_lossy(row)
            );
        }
    }

    #[test]
    fn sdf_rows_and_malformed_lines() {
        let sdf_cases: &[(&[u8], usize, usize)] = &[
            (b"\"name\",\"I 0.0\",\"BOOL\",\"comment\"\n", 1, 0),
            (
                b"\"name with spaces\",\"I 0.0\",\"BOOL\",\"comment\"\n",
                1,
                0,
            ),
            (b"bad row\n", 0, 1),
        ];
        for (input, entries, diagnostics) in sdf_cases {
            let parsed = parse_sdf(input);
            assert_eq!(parsed.entries.len(), *entries);
            assert_eq!(parsed.diagnostics.len(), *diagnostics);
        }
    }

    #[test]
    fn a_malformed_row_reports_its_line() {
        let cases: &[(&[u8], usize)] = &[
            (b"bad row\n", 1),
            (b"\"ok\",\"I 0.0\",\"BOOL\",\"c\"\n\"a\";\"b\"\n", 2),
            (b"\"a\",\"b\n", 1),
        ];
        for (input, line) in cases {
            let parsed = parse_sdf(input);
            let d = &parsed.diagnostics[0];
            assert_eq!((d.line, d.column), (*line, None), "{input:?}");
            assert_eq!((d.stage().as_str(), d.unit.is_none()), ("symbols", true));
        }
    }
}
