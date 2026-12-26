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
    /// Per network, the title, comment and statement comments stored by the
    /// info subblock. `None` when the block has no such body or it does not
    /// describe the code's networks; a record that does not read is empty.
    pub network_texts: Option<Vec<NetworkText>>,
}

/// What the info subblock stores for one network in its record body.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NetworkText {
    pub title: String,
    /// The comment after the title, with a newline between its lines.
    pub comment: String,
    /// The stored entries in record order, each at the 1-based rendered
    /// statement line it belongs to (0: before the network's first line).
    pub entries: Vec<NetworkEntry>,
}

/// One stored entry of a network's record body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NetworkEntry {
    pub statement: usize,
    pub kind: NetworkEntryKind,
}

/// What one stored record entry prints or attaches.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NetworkEntryKind {
    /// `0x80`: the text after `//` on the statement's own line. An empty
    /// text still prints `//`.
    Inline(String),
    /// `0x00`: a `//<text>` line after the statement's line.
    Comment(String),
    /// `0x20`: a blank line after the statement's line.
    Blank,
    /// `0xC0`: a separate `OPN DB n` statement, with an optional inline
    /// comment (empty prints no comment).
    SeparateOpen(String),
}

/// The block title and block comment stored in the info subblock's SSBPART.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BlockInfo {
    pub title: String,
    pub comment: String,
}

/// Decode stored cp1252 text (evidence: synthetic STEP 7 compiles store
/// ticks and umlauts as their cp1252 bytes in the title and comment records).
fn stored_text(bytes: &[u8]) -> String {
    let (text, _, _) = encoding_rs::WINDOWS_1252.decode(bytes);
    text.into_owned()
}

/// Read the block title and block comment from an info subblock's SSBPART:
/// byte 0 is 3, a u16 LE offset of the comment, then the title NUL and the
/// comment NUL. `None` when the bytes do not have that shape.
pub fn block_info(ssbpart: &[u8]) -> Option<BlockInfo> {
    if ssbpart.len() < 5 || ssbpart[0] != 3 {
        return None;
    }
    let comment_at = usize::from(u16::from_le_bytes([ssbpart[1], ssbpart[2]]));
    if comment_at < 4 || comment_at >= ssbpart.len() {
        return None;
    }
    if ssbpart[comment_at - 1] != 0 || *ssbpart.last()? != 0 {
        return None;
    }
    let title = ssbpart.get(3..comment_at - 1)?;
    let comment = ssbpart.get(comment_at..ssbpart.len() - 1)?;
    if title.contains(&0) || comment.contains(&0) {
        return None;
    }
    Some(BlockInfo {
        title: stored_text(title),
        comment: stored_text(comment),
    })
}

/// One entry of a network's record in the info subblock body: a u16 LE
/// payload length, a u16 LE distance in rendered statement lines from the
/// previous entry of the network (the first: from the network start), a u16
/// kind, then the payload (oracle cat_opnlbl FC 1211-1215: `00 00 NN 00 C0
/// 28`; synthetic FC 13 and FC 15; real FC 180 `00 NN`, `80 NN`, `20 NN`).
/// The low byte of the kind is the entry kind; real projects vary the high
/// byte (`28`, `36`, `38`, `ff`, `00`) without changing what is printed.
#[derive(Debug, Clone, PartialEq, Eq)]
struct StatementEntry {
    distance: u16,
    kind: EntryKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum EntryKind {
    SeparateOpen { comment: String },
    Inline(String),
    Comment(String),
    Blank,
    Other(u16),
}

impl EntryKind {
    fn from_bytes(bytes: [u8; 2], payload: &[u8]) -> Self {
        match bytes[0] {
            0xc0 => Self::SeparateOpen {
                comment: stored_text(payload),
            },
            0x80 => Self::Inline(stored_text(payload)),
            0x00 => Self::Comment(stored_text(payload)),
            0x20 => Self::Blank,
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
            network_texts: None,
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
        let parsed = statement_records(body, addinfo)
            .filter(|networks| networks.len() == self.code_lengths.len());
        if let Some(networks) = &parsed {
            self.network_texts = Some(
                networks
                    .iter()
                    .map(|record| match record {
                        Some(record) => record.text(),
                        None => NetworkText::default(),
                    })
                    .collect(),
            );
            self.separate_opens = Some(
                networks
                    .iter()
                    .map(|record| {
                        record
                            .as_ref()
                            .map(|record| separate_opens(&record.entries))
                            .unwrap_or_default()
                    })
                    .collect(),
            );
        }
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

/// A parsed network record of the info subblock body.
struct NetworkRecord {
    title: String,
    comment: String,
    entries: Vec<StatementEntry>,
}

impl NetworkRecord {
    fn text(&self) -> NetworkText {
        let mut statement = 0usize;
        let mut entries = Vec::new();
        for entry in &self.entries {
            statement = statement.saturating_add(usize::from(entry.distance));
            let kind = match &entry.kind {
                EntryKind::SeparateOpen { comment } => {
                    NetworkEntryKind::SeparateOpen(comment.clone())
                }
                EntryKind::Inline(text) => NetworkEntryKind::Inline(text.clone()),
                EntryKind::Comment(text) => NetworkEntryKind::Comment(text.clone()),
                EntryKind::Blank => NetworkEntryKind::Blank,
                EntryKind::Other(_) => continue,
            };
            entries.push(NetworkEntry { statement, kind });
        }
        NetworkText {
            title: self.title.clone(),
            comment: self.comment.clone(),
            entries,
        }
    }
}

/// The info subblock body, one record per network: the ADDINFO starts with
/// the network count and each record's length (oracle cat_opnlbl2 FC 1212:
/// `03 00 20 00 08 00 14 00` over a 60-byte body). `None` when the lengths
/// do not cover the body exactly; a record that does not read is `None` in
/// its own place, so it never moves text to another network.
fn statement_records(body: &[u8], addinfo: &[u8]) -> Option<Vec<Option<NetworkRecord>>> {
    let count = usize::from(u16::from_le_bytes(addinfo.get(..2)?.try_into().ok()?));
    let table_end = 2usize.checked_add(count.checked_mul(2)?)?;
    let (lengths, _) = addinfo.get(2..table_end)?.as_chunks::<2>();
    let mut rest = body;
    let mut networks = Vec::with_capacity(count);
    for length in lengths {
        let (record, tail) = rest.split_at_checked(usize::from(u16::from_le_bytes(*length)))?;
        networks.push(network_record(record));
        rest = tail;
    }
    rest.is_empty().then_some(networks)
}

/// A network's record: a five-byte head (`06`, the u16 LE offset where the
/// comment starts in byte 1 and the u16 LE offset where statement entries
/// start in bytes 3-4), `06`, title NUL, comment NUL, then statement entries
/// up to the record's end.
fn network_record(record: &[u8]) -> Option<NetworkRecord> {
    if record.len() < 8 || record[0] != 6 || record[2] != 0 || record[5] != 6 {
        return None;
    }
    let comment_at = usize::from(record[1]);
    let entries_at = usize::from(u16::from_le_bytes([record[3], record[4]]));
    if comment_at < 7
        || comment_at >= entries_at
        || entries_at > record.len()
        || record[comment_at - 1] != 0
        || record[entries_at - 1] != 0
    {
        return None;
    }
    let title = record.get(6..comment_at - 1)?;
    let comment = record.get(comment_at..entries_at - 1)?;
    if title.contains(&0) || comment.contains(&0) {
        return None;
    }
    let entries = statement_entries(record.get(entries_at..)?)?;
    Some(NetworkRecord {
        title: stored_text(title),
        comment: stored_text(comment),
        entries,
    })
}

/// The entries of a record, each with its payload up to the exact end.
fn statement_entries(mut rest: &[u8]) -> Option<Vec<StatementEntry>> {
    let mut entries = Vec::new();
    while !rest.is_empty() {
        let [l0, l1, d0, d1, k0, k1, tail @ ..] = rest else {
            return None;
        };
        let payload_len = usize::from(u16::from_le_bytes([*l0, *l1]));
        let (payload, after) = tail.split_at_checked(payload_len)?;
        entries.push(StatementEntry {
            distance: u16::from_le_bytes([*d0, *d1]),
            kind: EntryKind::from_bytes([*k0, *k1], payload),
        });
        rest = after;
    }
    Some(entries)
}

/// The 1-based statement numbers of a network's separate `OPN DB n`: the
/// distances accumulate over every entry, whatever its kind.
fn separate_opens(entries: &[StatementEntry]) -> Vec<usize> {
    let mut statement = 0usize;
    entries
        .iter()
        .filter_map(|entry| {
            statement = statement.saturating_add(usize::from(entry.distance));
            matches!(entry.kind, EntryKind::SeparateOpen { .. }).then_some(statement)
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
    use super::{BlockInfo, NetworkTable, block_info};

    fn record(title: &[u8], comment: &[u8], entries: &[u8]) -> Vec<u8> {
        let comment_at = 7 + title.len();
        let entries_at = comment_at + comment.len() + 1;
        let mut record = vec![6, comment_at as u8, 0];
        record.extend_from_slice(&(entries_at as u16).to_le_bytes());
        record.push(6);
        record.extend_from_slice(title);
        record.push(0);
        record.extend_from_slice(comment);
        record.push(0);
        record.extend_from_slice(entries);
        record
    }

    fn entry(distance: u16, kind: [u8; 2], payload: &[u8]) -> Vec<u8> {
        let mut entry = Vec::new();
        entry.extend_from_slice(&(payload.len() as u16).to_le_bytes());
        entry.extend_from_slice(&distance.to_le_bytes());
        entry.extend_from_slice(&kind);
        entry.extend_from_slice(payload);
        entry
    }

    fn heading(title: &[u8], comment: &[u8]) -> Vec<u8> {
        let comment_at = 4 + title.len();
        let mut heading = vec![3];
        heading.extend_from_slice(&(comment_at as u16).to_le_bytes());
        heading.extend_from_slice(title);
        heading.push(0);
        heading.extend_from_slice(comment);
        heading.push(0);
        heading
    }

    #[test]
    fn info_body_gives_each_networks_title_comment_and_entries() {
        use super::{NetworkEntry, NetworkEntryKind};
        let mut entries = entry(1, [0x80, 0x28], b" first note");
        entries.extend(entry(0, [0x80, 0x36], b""));
        entries.extend(entry(0, [0x20, 0x36], b""));
        entries.extend(entry(0, [0x00, 0x36], b"standalone"));
        entries.extend(entry(1, [0xc0, 0xff], b" open note"));
        entries.extend(entry(0, [0xc0, 0x28], b""));
        let first = record(b"Net \xe4", b" Line one\nLine \xf6", &entries);
        let second = record(b"", b"", &[]);
        let body = [first.as_slice(), second.as_slice()].concat();
        let mut addinfo = vec![2, 0];
        for record in [&first, &second] {
            addinfo.extend_from_slice(&(record.len() as u16).to_le_bytes());
        }
        let table = NetworkTable {
            code_lengths: vec![8, 2],
            ..NetworkTable::default()
        }
        .with_statement_records(&body, &addinfo);
        assert_eq!(table.separate_opens, Some(vec![vec![2, 2], vec![]]));
        let texts = table.network_texts.as_ref().unwrap();
        assert_eq!(texts[0].title, "Net \u{e4}");
        assert_eq!(texts[0].comment, " Line one\nLine \u{f6}");
        assert_eq!(
            texts[0].entries,
            [
                NetworkEntry {
                    statement: 1,
                    kind: NetworkEntryKind::Inline(" first note".to_owned()),
                },
                NetworkEntry {
                    statement: 1,
                    kind: NetworkEntryKind::Inline(String::new()),
                },
                NetworkEntry {
                    statement: 1,
                    kind: NetworkEntryKind::Blank,
                },
                NetworkEntry {
                    statement: 1,
                    kind: NetworkEntryKind::Comment("standalone".to_owned()),
                },
                NetworkEntry {
                    statement: 2,
                    kind: NetworkEntryKind::SeparateOpen(" open note".to_owned()),
                },
                NetworkEntry {
                    statement: 2,
                    kind: NetworkEntryKind::SeparateOpen(String::new()),
                },
            ]
        );
        assert_eq!(texts[1], super::NetworkText::default());
    }

    #[test]
    fn an_unreadable_network_record_leaves_its_own_slot_empty() {
        let good = record(b"Good", b"note", &[]);
        let bad = vec![6, 0xff, 0, 5, 0, b'B', b'a', b'd'];
        let body = [good.as_slice(), bad.as_slice()].concat();
        let mut addinfo = vec![2, 0];
        for record in [&good, &bad] {
            addinfo.extend_from_slice(&(record.len() as u16).to_le_bytes());
        }
        let table = NetworkTable {
            code_lengths: vec![2, 2],
            ..NetworkTable::default()
        }
        .with_statement_records(&body, &addinfo);
        assert_eq!(table.separate_opens, Some(vec![vec![], vec![]]));
        let texts = table.network_texts.as_ref().unwrap();
        assert_eq!(texts[0].title, "Good");
        assert_eq!(texts[1], super::NetworkText::default());
    }

    #[test]
    fn block_heading_reads_title_and_comment_or_nothing() {
        let swb = heading(b"T\xedtle \xe4", b" Block \xf6\n\nThird\n");
        assert_eq!(
            block_info(&swb),
            Some(BlockInfo {
                title: "T\u{ed}tle \u{e4}".to_owned(),
                comment: " Block \u{f6}\n\nThird\n".to_owned(),
            })
        );
        assert_eq!(block_info(&[3, 4, 0, 0, 0]), Some(BlockInfo::default()));
        assert_eq!(block_info(&[3, 3, 0, 0, 0, 0]), None);
        assert_eq!(block_info(&[3, 0xff, 0, 0, 0]), None);
        assert_eq!(block_info(&[3, 0x0a, 0, b'T', 0, 0]), None);
    }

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
            // Another head, or an entry cut short: that record reads as
            // empty, its own network only.
            (
                &[0x06, 0x12, 0, 1, 1, 6, 0, 0],
                &[1, 0, 8, 0],
                1,
                Some(&[&[]]),
            ),
            (&fc1213[..12], &[1, 0, 0x0c, 0], 1, Some(&[&[]])),
            (&payload[..15], &[1, 0, 0x0f, 0], 1, Some(&[&[]])),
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
