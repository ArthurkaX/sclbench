use crate::{Diagnostic, DiagnosticKind};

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
/// Parse quoted SDF rows, retaining field bytes and reporting malformed rows.
pub fn parse_sdf(data: &[u8]) -> SdfParse {
    let (mut entries, mut diagnostics) = (Vec::new(), Vec::new());
    for (idx, line) in data.split(|b| *b == b'\n').enumerate() {
        let row = line.strip_suffix(b"\r").unwrap_or(line);
        if row.is_empty() {
            continue;
        }
        let (mut i, mut fields, mut bad) = (0, Vec::new(), false);
        for col in 0..4 {
            if row.get(i) != Some(&b'"') {
                bad = true;
                break;
            }
            i += 1;
            let mut field = Vec::new();
            let mut closed = false;
            while i < row.len() {
                if row[i] == b'"' {
                    if row.get(i + 1) == Some(&b'"') {
                        field.push(b'"');
                        i += 2;
                        continue;
                    }
                    i += 1;
                    closed = true;
                    break;
                }
                field.push(row[i]);
                i += 1
            }
            if !closed {
                bad = true;
                break;
            }
            fields.push(field);
            if col < 3 {
                if row.get(i) != Some(&b',') {
                    bad = true;
                    break;
                }
                i += 1
            }
        }
        if i != row.len() {
            bad = true
        }
        if bad {
            diagnostics.push(Diagnostic {
                kind: DiagnosticKind::MalformedSdfRow,
                line: idx + 1,
                // the byte where the row stopped being one
                column: Some(i.min(row.len()) + 1),
                unit: None,
                message: "expected exactly four quoted comma-separated fields".into(),
            })
        } else {
            entries.push(SdfEntry {
                name: fields.remove(0),
                address: fields.remove(0),
                data_type: fields.remove(0),
                comment: fields.remove(0),
            })
        }
    }
    SdfParse {
        entries,
        diagnostics,
    }
}

#[cfg(test)]
mod tests {
    use super::parse_sdf;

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

    /// The column is the byte where the row stopped being four quoted fields.
    #[test]
    fn a_malformed_row_has_its_column() {
        let cases: &[(&[u8], usize, usize)] = &[
            (b"bad row\n", 1, 1),
            (b"\"ok\",\"I 0.0\",\"BOOL\",\"c\"\n\"a\";\"b\"\n", 2, 4),
            (b"\"a\",\"I 0.0\",\"BOOL\",\"c\" x\r\n", 1, 23),
            (b"\"a\",\"b\n", 1, 7),
        ];
        for (input, line, column) in cases {
            let parsed = parse_sdf(input);
            let d = &parsed.diagnostics[0];
            assert_eq!((d.line, d.column), (*line, Some(*column)), "{input:?}");
            assert_eq!((d.stage().as_str(), d.unit.is_none()), ("symbols", true));
        }
    }
}
