use crate::editor::{EditorRecord, WrittenCall};

/// Network code lengths stored in a subblock's ADDINFO memo.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NetworkTable {
    pub code_lengths: Vec<usize>,
    /// Byte offsets of the symbolic jump instructions. The code subblock's
    /// ADDINFO lists them in the order STEP 7 stored them, in words.
    pub jump_offsets: Vec<usize>,
    /// Label names for those jumps, one per entry of `jump_offsets`, from the
    /// companion info subblock's ADDINFO.
    pub labels: Vec<String>,
    /// The CALL statements of each network as the STL editor recorded
    /// them in the declaration-text subblock (`editor.rs`).
    pub written_calls: Vec<Vec<WrittenCall>>,
    /// Per network, the 1-based statement numbers of the `OPN DB n` that
    /// were written as statements of their own, from the info subblock's
    /// body (`statement_records`). `None` when the block has no such body
    /// or it does not describe the code's networks.
    pub separate_opens: Option<Vec<Vec<usize>>>,
}

/// The head of a network's record in the info subblock body, the same in
/// every STL block of the oracle runs (survey of all `ombstx` runs: 5900
/// records); a network title or an SCL block has another one, which this
/// reading does not take.
const STATEMENT_RECORD_HEAD: [u8; 8] = [0x06, 0x07, 0x00, 0x08, 0x00, 0x06, 0x00, 0x00];

/// One entry of a network's record in the info subblock body: a u16 LE
/// payload length, a u16 LE distance in statements from the previous entry
/// of the network (the first: from the network start), a u16 kind, then
/// the payload (oracle cat_opnlbl FC 1211-1215: `00 00 NN 00 C0 28`; a
/// statement comment carries its text as payload, round13compositecall FC 21).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct StatementEntry {
    distance: u16,
    kind: EntryKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EntryKind {
    /// `C0 28`: an `OPN DB n` written as its own statement, which STEP 7
    /// prints apart from the access after it (oracle cat_opnlbl*).
    SeparateOpen,
    /// Any other kind; it only advances the statement count.
    Other(u16),
}

impl EntryKind {
    fn from_bytes(bytes: [u8; 2]) -> Self {
        match bytes {
            [0xc0, 0x28] => Self::SeparateOpen,
            _ => Self::Other(u16::from_le_bytes(bytes)),
        }
    }
}

impl NetworkTable {
    /// ADDINFO starts with a little-endian network count, followed by one
    /// little-endian code length per network, then the jump table.
    pub fn parse(addinfo: &[u8]) -> Option<Self> {
        let count = usize::from(u16::from_le_bytes(addinfo.get(..2)?.try_into().ok()?));
        let table_end = 2usize.checked_add(count.checked_mul(2)?)?;
        let entries = addinfo.get(2..table_end)?;
        let (length_words, _) = entries.as_chunks::<2>();
        let code_lengths = length_words
            .iter()
            .map(|bytes| usize::from(u16::from_le_bytes(*bytes)))
            .collect();
        let jump_offsets = addinfo
            .get(table_end..)
            .and_then(little_endian_words)
            .unwrap_or_default()
            .into_iter()
            .map(|word| usize::from(word).saturating_mul(2))
            .collect();
        Some(Self {
            code_lengths,
            jump_offsets,
            labels: Vec::new(),
            written_calls: Vec::new(),
            separate_opens: None,
        })
    }

    /// ADDINFO of the companion info subblock (FC 19, FB 18, OB 17) repeats
    /// the network table and adds a count followed by one name record per
    /// symbolic jump, in the same order as the code subblock's jump table.
    pub fn label_names(addinfo: &[u8]) -> Vec<String> {
        let Some(count) = addinfo
            .get(..2)
            .map(|bytes| usize::from(u16::from_le_bytes([bytes[0], bytes[1]])))
        else {
            return Vec::new();
        };
        count
            .checked_mul(2)
            .and_then(|header| 2usize.checked_add(header))
            .and_then(|start| addinfo.get(start..))
            .and_then(little_endian_names)
            .unwrap_or_default()
    }

    /// Attach the jump label names read from the companion info subblock.
    pub fn with_labels(mut self, labels: Vec<String>) -> Self {
        self.labels = labels;
        self
    }

    /// Attach the separate `OPN DB n` statements read from the info
    /// subblock's body and ADDINFO; they count only when they describe as
    /// many networks as the code has.
    pub fn with_statement_records(mut self, body: &[u8], addinfo: &[u8]) -> Self {
        self.separate_opens = statement_records(body, addinfo)
            .filter(|networks| networks.len() == self.code_lengths.len())
            .map(|networks| {
                networks
                    .iter()
                    .map(|entries| separate_opens(entries))
                    .collect()
            });
        self
    }

    /// Attach the editor's CALL records; they count only when they describe
    /// as many networks as the code has.
    pub fn with_written_calls(mut self, record: Option<EditorRecord>) -> Self {
        self.written_calls = record
            .map(|record| record.networks)
            .filter(|networks| networks.len() == self.code_lengths.len())
            .unwrap_or_default();
        self
    }

    /// Byte offsets where each network begins in the MC5CODE stream.
    pub fn starts(&self) -> Vec<usize> {
        let mut offset = 0usize;
        self.code_lengths
            .iter()
            .map(|length| {
                let start = offset;
                offset = offset.saturating_add(*length);
                start
            })
            .collect()
    }
}

/// The info subblock body, one record per network: the ADDINFO starts with
/// the network count and each record's length (oracle cat_opnlbl2 FC 1212:
/// `03 00 20 00 08 00 14 00` over a 60-byte body). `None` when the lengths
/// do not cover the body exactly or a record does not parse.
fn statement_records(body: &[u8], addinfo: &[u8]) -> Option<Vec<Vec<StatementEntry>>> {
    let count = usize::from(u16::from_le_bytes(addinfo.get(..2)?.try_into().ok()?));
    let table_end = 2usize.checked_add(count.checked_mul(2)?)?;
    let (lengths, _) = addinfo.get(2..table_end)?.as_chunks::<2>();
    let mut rest = body;
    let mut networks = Vec::with_capacity(count);
    for length in lengths {
        let (record, tail) = rest.split_at_checked(usize::from(u16::from_le_bytes(*length)))?;
        networks.push(statement_entries(record)?);
        rest = tail;
    }
    rest.is_empty().then_some(networks)
}

/// A network's record: the fixed head, then entries up to its exact end.
fn statement_entries(record: &[u8]) -> Option<Vec<StatementEntry>> {
    let mut rest = record.strip_prefix(&STATEMENT_RECORD_HEAD)?;
    let mut entries = Vec::new();
    while let [l0, l1, d0, d1, k0, k1, tail @ ..] = rest {
        let payload = usize::from(u16::from_le_bytes([*l0, *l1]));
        entries.push(StatementEntry {
            distance: u16::from_le_bytes([*d0, *d1]),
            kind: EntryKind::from_bytes([*k0, *k1]),
        });
        rest = tail.get(payload..)?;
    }
    rest.is_empty().then_some(entries)
}

/// The 1-based statement numbers of a network's separate `OPN DB n`: the
/// distances accumulate over every entry, whatever its kind.
fn separate_opens(entries: &[StatementEntry]) -> Vec<usize> {
    let mut statement = 0usize;
    entries
        .iter()
        .filter_map(|entry| {
            statement = statement.saturating_add(usize::from(entry.distance));
            (entry.kind == EntryKind::SeparateOpen).then_some(statement)
        })
        .collect()
}

/// Reads a little-endian count followed by that many little-endian words.
pub(crate) fn little_endian_words(bytes: &[u8]) -> Option<Vec<u16>> {
    let count = usize::from(u16::from_le_bytes(bytes.get(..2)?.try_into().ok()?));
    let end = 2usize.checked_add(count.checked_mul(2)?)?;
    let (words, _) = bytes.get(2..end)?.as_chunks::<2>();
    Some(words.iter().map(|pair| u16::from_le_bytes(*pair)).collect())
}

/// Label name records: a STEP 7 label has at most four characters, and each
/// record is five bytes, the name NUL-terminated and the rest of the record
/// left over from earlier use (oracle cat_jmp1: `F0 00 07 A8`, `F10 00 A8`,
/// 2 + 5 bytes per label up to the end of ADDINFO in all five FCs).
const LABEL_RECORD: usize = 5;

/// Reads a little-endian count followed by that many label name records.
pub(crate) fn little_endian_names(bytes: &[u8]) -> Option<Vec<String>> {
    let count = usize::from(u16::from_le_bytes(bytes.get(..2)?.try_into().ok()?));
    let end = 2usize.checked_add(count.checked_mul(LABEL_RECORD)?)?;
    let (records, _) = bytes.get(2..end)?.as_chunks::<LABEL_RECORD>();
    records
        .iter()
        .map(|record| {
            let name = record.get(..record.iter().position(|byte| *byte == 0)?)?;
            Some(String::from_utf8_lossy(name).into_owned())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::NetworkTable;

    /// `(info body, info ADDINFO, code networks, separate OPN statements)`.
    type StatementCase<'a> = (&'a [u8], &'a [u8], usize, Option<&'a [&'a [usize]]>);

    #[test]
    fn info_body_lists_the_separate_opens_of_each_network() {
        const HEAD: [u8; 8] = [0x06, 0x07, 0x00, 0x08, 0x00, 0x06, 0x00, 0x00];
        let fc1211 = [&HEAD[..], &[0, 0, 9, 0, 0xc0, 0x28], &HEAD].concat();
        let fc1212 = [
            &HEAD[..],
            &[0, 0, 3, 0, 0xc0, 0x28, 0, 0, 4, 0, 0xc0, 0x28],
            &[0, 0, 7, 0, 0xc0, 0x28, 0, 0, 4, 0, 0xc0, 0x28],
            &HEAD,
            &HEAD,
            &[0, 0, 1, 0, 0xc0, 0x28, 0, 0, 6, 0, 0xc0, 0x28],
        ]
        .concat();
        let fc1213 = [&HEAD[..], &[0, 0, 1, 0, 0xc0, 0x28]].concat();
        let fc1214 = [&fc1213[..], &HEAD].concat();
        let fc1215 = [&HEAD[..], &fc1213].concat();
        // Synthetic: an entry of another kind with a two-byte payload (the
        // layout of a statement comment, round13compositecall FC 21) still
        // counts its distance.
        let payload = [&HEAD[..], &[2, 0, 2, 0, 0x80, 0x28, b'a', b'b']].concat();
        let payload = [&payload[..], &[0, 0, 1, 0, 0xc0, 0x28]].concat();
        let cases: &[StatementCase] = &[
            // oracle cat_opnlbl FC 1211, with its label names after the table.
            (
                &fc1211,
                &[2, 0, 0x0e, 0, 8, 0, 3, 0, b'M', b'1', 0, 7, 0x40],
                2,
                Some(&[&[9], &[]]),
            ),
            // oracle cat_opnlbl2 FC 1212.
            (
                &fc1212,
                &[3, 0, 0x20, 0, 8, 0, 0x14, 0],
                3,
                Some(&[&[3, 7, 14, 18], &[], &[1, 7]]),
            ),
            // oracle cat_opnlbl3 FC 1213, 1214, 1215.
            (&fc1213, &[1, 0, 0x0e, 0, 0, 0], 1, Some(&[&[1]])),
            (&fc1214, &[2, 0, 0x0e, 0, 8, 0, 0, 0], 2, Some(&[&[1], &[]])),
            (&fc1215, &[2, 0, 8, 0, 0x0e, 0, 0, 0], 2, Some(&[&[], &[1]])),
            (&payload, &[1, 0, 0x16, 0], 1, Some(&[&[3]])),
            // The code has another network count: no info.
            (&fc1213, &[1, 0, 0x0e, 0], 2, None),
            // The lengths leave body bytes over, or run past its end.
            (&fc1214, &[1, 0, 0x0e, 0], 1, None),
            (&fc1213, &[1, 0, 0x14, 0], 1, None),
            // Another head, or an entry cut short.
            (&[0x06, 0x12, 0, 1, 1, 6, 0, 0], &[1, 0, 8, 0], 1, None),
            (&fc1213[..12], &[1, 0, 0x0c, 0], 1, None),
            (&payload[..15], &[1, 0, 0x0f, 0], 1, None),
        ];
        for (body, addinfo, networks, expected) in cases {
            let table = NetworkTable {
                code_lengths: vec![2; *networks],
                ..NetworkTable::default()
            }
            .with_statement_records(body, addinfo);
            let expected = expected.map(|networks| {
                networks
                    .iter()
                    .map(|statements| statements.to_vec())
                    .collect::<Vec<_>>()
            });
            assert_eq!(table.separate_opens, expected, "{body:02x?}");
        }
    }

    #[test]
    fn label_names_are_five_byte_records_with_junk_after_the_nul() {
        // One network, then three records; the bytes after each NUL are
        // leftovers (synthetic, in the layout of oracle cat_jmp1).
        let addinfo = [
            0x01, 0x00, 0x08, 0x00, 0x03, 0x00, b'A', b'1', 0x00, 0x07, 0xa8, b'A', b'1', b'0',
            0x00, 0xa8, b'L', b'O', b'O', b'P', 0x00,
        ];
        assert_eq!(NetworkTable::label_names(&addinfo), ["A1", "A10", "LOOP"]);
        // A record without its NUL or a list shorter than its count: no names.
        let unterminated = [0x00, 0x00, 0x01, 0x00, b'L', b'O', b'N', b'G', b'X'];
        assert!(NetworkTable::label_names(&unterminated).is_empty());
        assert!(NetworkTable::label_names(&addinfo[..addinfo.len() - 1]).is_empty());
    }

    #[test]
    fn parses_jump_offsets_and_label_names_from_the_info_subblock() {
        // One network of 8 bytes, then two jumps at words 1 and 4.
        let table =
            NetworkTable::parse(&[0x01, 0x00, 0x08, 0x00, 0x02, 0x00, 0x01, 0x00, 0x04, 0x00])
                .unwrap();
        assert_eq!(table.code_lengths, [8]);
        assert_eq!(table.jump_offsets, [2, 8]);
        assert!(table.labels.is_empty());

        // The info subblock repeats the network table and lists the names.
        let cases: &[(&[u8], &[&str])] = &[
            (
                &[
                    0x01, 0x00, 0x08, 0x00, 0x02, 0x00, b'S', b'K', b'1', 0x00, 0x00, b'_', b'x',
                    0x00, 0x00, 0x00,
                ],
                &["SK1", "_x"],
            ),
            (&[0x01, 0x00, 0x08, 0x00, 0x00, 0x00], &[]),
        ];
        for (addinfo, expected) in cases {
            assert_eq!(NetworkTable::label_names(addinfo), *expected);
        }
    }
}
