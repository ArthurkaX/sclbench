//! dBase tables (`.DBF`) and their memo files (`.DBT`) as STEP 7 keeps a
//! project's block lists in them.

use serde::Serialize;
use std::{collections::BTreeMap, fmt};

/// Why a `.DBF` file is not a table: its header or field list is broken.
/// Each carries the sizes or the offset that do not fit, as read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DbfError {
    /// Fewer than the 33 bytes of a header and its terminator.
    ShortHeader { length: usize },
    /// The header and record sizes or the record count do not fit the file.
    InvalidDimensions {
        header: usize,
        record: usize,
        records: usize,
        length: usize,
    },
    /// The field descriptor at `offset` runs past the end of the file.
    TruncatedFieldDescriptor { offset: usize, length: usize },
    /// The fields together (and the deletion flag) are wider than a record.
    FieldWidthsExceedRecord { width: usize, record: usize },
}
impl fmt::Display for DbfError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::ShortHeader { length } => write!(f, "short DBF header ({length} bytes)"),
            Self::InvalidDimensions {
                header,
                record,
                records,
                length,
            } => write!(
                f,
                "invalid DBF dimensions (header {header}, {records} records of {record} bytes, file {length} bytes)"
            ),
            Self::TruncatedFieldDescriptor { offset, length } => write!(
                f,
                "truncated field descriptor at byte {offset} (file {length} bytes)"
            ),
            Self::FieldWidthsExceedRecord { width, record } => write!(
                f,
                "field widths exceed record width ({width} > {record} bytes)"
            ),
        }
    }
}
impl std::error::Error for DbfError {}

/// The type letter of a field descriptor: how a record's bytes in the
/// field are read. STEP 7's tables use C, N, M (and F in older ones).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldType {
    /// `C`: text.
    Character,
    /// `N`: a decimal number as text.
    Number,
    /// `F`: a floating point number as text.
    Float,
    /// `M`: the block number of a memo in the `.DBT`, as text.
    Memo,
    /// Any other letter: its bytes are kept as they are.
    Other(u8),
}

impl FieldType {
    pub fn from_code(code: u8) -> Self {
        match code {
            b'C' => Self::Character,
            b'N' => Self::Number,
            b'F' => Self::Float,
            b'M' => Self::Memo,
            other => Self::Other(other),
        }
    }
    pub fn code(self) -> u8 {
        match self {
            Self::Character => b'C',
            Self::Number => b'N',
            Self::Float => b'F',
            Self::Memo => b'M',
            Self::Other(code) => code,
        }
    }
}

/// As the descriptor stores it: the letter's byte.
impl Serialize for FieldType {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_u8(self.code())
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Field {
    pub name: String,
    pub kind: FieldType,
    pub length: u8,
    pub decimals: u8,
    pub offset: usize,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub enum Value {
    Bytes(Vec<u8>),
    Number(Vec<u8>),
    MemoPointer { value: Option<u32>, raw: Vec<u8> },
}

#[derive(Debug, Clone, Serialize)]
pub struct Record {
    pub index: usize,
    pub deleted: bool,
    pub fields: BTreeMap<String, Value>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Dbf {
    pub fields: Vec<Field>,
    pub records: Vec<Record>,
}

#[derive(Debug, Clone)]
pub struct Dbt {
    bytes: Vec<u8>,
    block_size: usize,
}

impl Dbf {
    pub fn parse(b: &[u8]) -> Result<Self, DbfError> {
        if b.len() < 33 {
            return Err(DbfError::ShortHeader { length: b.len() });
        }
        let n = u32::from_le_bytes(b[4..8].try_into().unwrap()) as usize;
        let h = u16::from_le_bytes(b[8..10].try_into().unwrap()) as usize;
        let r = u16::from_le_bytes(b[10..12].try_into().unwrap()) as usize;
        if h < 33 || r == 0 || b.len() < h.saturating_add(n.saturating_mul(r)) {
            return Err(DbfError::InvalidDimensions {
                header: h,
                record: r,
                records: n,
                length: b.len(),
            });
        }
        let mut fields = Vec::new();
        let mut p = 32;
        let mut off = 1;
        while p < h && b[p] != 0x0d {
            if p + 32 > b.len() {
                return Err(DbfError::TruncatedFieldDescriptor {
                    offset: p,
                    length: b.len(),
                });
            }
            let end = b[p..p + 11].iter().position(|x| *x == 0).unwrap_or(11);
            let name = String::from_utf8_lossy(&b[p..p + end]).trim().to_string();
            let len = b[p + 16];
            fields.push(Field {
                name,
                kind: FieldType::from_code(b[p + 11]),
                length: len,
                decimals: b[p + 17],
                offset: off,
            });
            off += len as usize;
            p += 32;
        }
        if off > r {
            return Err(DbfError::FieldWidthsExceedRecord {
                width: off,
                record: r,
            });
        }
        let mut records = Vec::new();
        for i in 0..n {
            let row = &b[h + i * r..h + (i + 1) * r];
            let mut map = BTreeMap::new();
            for f in &fields {
                let x = &row[f.offset..f.offset + f.length as usize];
                let v = match f.kind {
                    FieldType::Memo => Value::MemoPointer {
                        value: std::str::from_utf8(x)
                            .ok()
                            .and_then(|s| s.trim().parse().ok()),
                        raw: x.to_vec(),
                    },
                    FieldType::Number | FieldType::Float => Value::Number(x.to_vec()),
                    FieldType::Character | FieldType::Other(_) => Value::Bytes(x.to_vec()),
                };
                map.insert(f.name.clone(), v);
            }
            records.push(Record {
                index: i,
                deleted: row[0] == b'*',
                fields: map,
            });
        }
        Ok(Self { fields, records })
    }
}

impl Dbt {
    /// Never fails: an empty folder may keep a truncated DBT, whose memos
    /// simply do not resolve.
    pub fn parse(bytes: Vec<u8>) -> Self {
        let header = bytes
            .get(20..22)
            .map_or(0, |b| u16::from_le_bytes([b[0], b[1]]) as usize);
        let block_size = if (32..=65536).contains(&header) {
            header
        } else {
            512
        };
        Self { bytes, block_size }
    }
    /// Payload of the memo starting at block `id`. dBase IV memos carry an
    /// `ff ff 08 00` marker and a little-endian length that includes the
    /// eight header bytes; dBase III memos end at `1a 1a`.
    pub fn read(&self, id: u32) -> Option<Vec<u8>> {
        if id == 0 {
            return Some(Vec::new());
        }
        let start = (id as usize).checked_mul(self.block_size)?;
        let tail = self.bytes.get(start..)?;
        if tail.starts_with(&[0xff, 0xff, 0x08, 0x00]) && tail.len() >= 8 {
            let length = u32::from_le_bytes([tail[4], tail[5], tail[6], tail[7]]) as usize;
            return tail.get(8..length.max(8)).map(<[u8]>::to_vec);
        }
        let end = tail
            .windows(2)
            .position(|w| w == [0x1a, 0x1a])
            .unwrap_or(tail.len());
        Some(tail[..end].to_vec())
    }
    pub fn block_size(&self) -> usize {
        self.block_size
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn dbf() -> Vec<u8> {
        let mut b = vec![0; 32];
        b[0] = 3;
        b[4..8].copy_from_slice(&2u32.to_le_bytes());
        b[8..10].copy_from_slice(&129u16.to_le_bytes());
        b[10..12].copy_from_slice(&17u16.to_le_bytes());
        for (name, kind, len) in [
            (b"NAME" as &[u8], b'C', 3),
            (b"VALUE", b'N', 3),
            (b"MEMO", b'M', 10),
        ] {
            let mut f = [0u8; 32];
            f[..name.len()].copy_from_slice(name);
            f[11] = kind;
            f[16] = len;
            b.extend(f);
        }
        b.push(0x0d);
        b.extend_from_slice(b" abc 42         1");
        b.extend_from_slice(b"*xyz  7         1");
        b.push(0x1a);
        b
    }
    #[test]
    fn reads_synthetic_dbf_and_memo() {
        let d = Dbf::parse(&dbf()).unwrap();
        assert_eq!(d.records.len(), 2);
        assert_eq!(d.records[0].fields["NAME"], Value::Bytes(b"abc".to_vec()));
        assert_eq!(d.records[0].fields["VALUE"], Value::Number(b" 42".to_vec()));
        assert_eq!(
            d.records[0].fields["MEMO"],
            Value::MemoPointer {
                value: Some(1),
                raw: b"         1".to_vec()
            }
        );
        assert!(d.records[1].deleted);
        let types: Vec<_> = d.fields.iter().map(|f| f.kind).collect();
        assert_eq!(
            types,
            [FieldType::Character, FieldType::Number, FieldType::Memo]
        );
        let mut b = vec![0; 1024];
        b[20..22].copy_from_slice(&512u16.to_le_bytes());
        b[512..517].copy_from_slice(b"hey\x1a\x1a");
        let m = Dbt::parse(b);
        assert_eq!(m.block_size(), 512);
        assert_eq!(m.read(1).unwrap(), b"hey");
        let mut b = vec![0; 1536];
        b[20..22].copy_from_slice(&512u16.to_le_bytes());
        b[1024..1036].copy_from_slice(b"\xff\xff\x08\x00\x0b\x00\x00\x00abc\x1a");
        assert_eq!(Dbt::parse(b).read(2).unwrap(), b"abc");
    }

    #[test]
    fn field_types_round_trip_and_serialize_as_the_letter() {
        for code in 0..=u8::MAX {
            let kind = FieldType::from_code(code);
            assert_eq!(kind.code(), code);
            assert_eq!(serde_json::to_string(&kind).unwrap(), code.to_string());
        }
        assert_eq!(FieldType::from_code(b'D'), FieldType::Other(b'D'));
    }

    #[test]
    fn broken_tables_are_refused_with_the_sizes_that_do_not_fit() {
        let mut short_rows = dbf();
        short_rows[4..8].copy_from_slice(&9u32.to_le_bytes());
        let mut narrow = dbf();
        narrow[10..12].copy_from_slice(&8u16.to_le_bytes());
        narrow[4..8].copy_from_slice(&0u32.to_le_bytes());
        let mut cut = dbf();
        cut[8..10].copy_from_slice(&200u16.to_le_bytes());
        cut[4..8].copy_from_slice(&0u32.to_le_bytes());
        cut.truncate(40);
        cut.resize(200, 0x20);
        for (bytes, error, text) in [
            (
                vec![0; 32],
                DbfError::ShortHeader { length: 32 },
                "short DBF header (32 bytes)",
            ),
            (
                short_rows,
                DbfError::InvalidDimensions {
                    header: 129,
                    record: 17,
                    records: 9,
                    length: 164,
                },
                "invalid DBF dimensions (header 129, 9 records of 17 bytes, file 164 bytes)",
            ),
            (
                narrow,
                DbfError::FieldWidthsExceedRecord {
                    width: 17,
                    record: 8,
                },
                "field widths exceed record width (17 > 8 bytes)",
            ),
            (
                cut,
                DbfError::TruncatedFieldDescriptor {
                    offset: 192,
                    length: 200,
                },
                "truncated field descriptor at byte 192 (file 200 bytes)",
            ),
        ] {
            assert_eq!(Dbf::parse(&bytes).unwrap_err(), error);
            assert_eq!(error.to_string(), text);
        }
    }
}
