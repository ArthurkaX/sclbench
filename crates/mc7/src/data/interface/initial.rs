//! Initial values of an FB's declarations (`cnt : INT := 5;`). A
//! declaration that has one carries section bit 0x08 (IN `09`, OUT `0a`,
//! VAR `0c`), and the values follow the record's list in declaration
//! order, little-endian, unaligned; header bytes 5-6 give their length
//! (oracle lift16). A value the compiler would store as all zeros
//! (`:= 0`, `:= FALSE`, `:= 0.0`) leaves the declaration unmarked.
//!
//! An ARRAY's value is its runs as the source wrote them: a u16 count,
//! `00` and the count again as a byte, then each run as a u16 repeat and
//! one element (lift16b FB 1764 `1, 2` is `02 00 00 02 01 00 01 00 01 00
//! 02 00`; FB 1768 `3(0)` is `01 00 00 01 03 00 00 00`, marked although
//! zero). What the second count means beyond that is not known, so a
//! record where it differs is not decoded.
//!
//! A STRUCT is not marked; its members are, and their values follow in
//! record order, depth first (oracle lift33 FB 2261 `s : STRUCT a : INT :=
//! 5; b : BOOL := TRUE;` is `11 04 02 05 0c 01 0c` and `05 00 01`, FB 2263
//! a nested STRUCT, FB 2266 a scalar between two STRUCTs). An ARRAY OF
//! STRUCT stores its element type's values once, not per element (FB 2270
//! `ARRAY[1..2] OF STRUCT a : INT := 3;` is `03 00`).

use std::collections::BTreeMap;

use super::{DataType, SsbEntry};

/// A scalar value as the record stores it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Datum {
    Bool(bool),
    Int(i16),
    DInt(i32),
    Real(f32),
    /// A BYTE, WORD or DWORD: one byte, then little-endian like the
    /// numbers (oracle lift29 FB 2180: `16#1234`, `16#7F`, `W#16#00FF`,
    /// `16#DEADBEEF` are `34 12 7f ff 00 ef be ad de`).
    Byte(u8),
    Word(u16),
    DWord(u32),
    /// TIME in milliseconds, TIME_OF_DAY in milliseconds since midnight,
    /// DATE in days since 1990-01-01, CHAR as its byte: little-endian like
    /// the numbers (oracle lift83 FB 2841 `T#5S` is `88 13 00 00`, FB 2843
    /// `TOD#1:0:0` is `80 ee 36 00`, FB 2844 `D#2001-01-01` is `b2 0f`, FB
    /// 2845 `'x'` is `78`). SCL has no S5TIME literal (lift84 FC 2853-2857).
    Time(i32),
    TimeOfDay(u32),
    Date(u16),
    Char(u8),
    /// DATE_AND_TIME as its eight BCD bytes in memory order, year first
    /// (oracle lift157 FB 3630: `DT#2020-01-02-03:04:05` is `20 01 02 03
    /// 04 05 00 05`).
    DateAndTime([u8; 8]),
    /// S5TIME as its word: base in bits 13..12, three BCD digits (mega
    /// upload FB200 `T#2S` is `00 02`, `T#1M_30S` is `00 19`: base
    /// 100 ms, 900).
    S5Time(u16),
}

/// `repeat` elements of `value`; SCL's `repeat(value)`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Run {
    pub repeat: u16,
    pub value: Datum,
}

#[derive(Debug, Clone, PartialEq)]
pub enum InitialValue {
    Scalar(Datum),
    /// The runs of an ARRAY (a multi-dimensional one too: FB200 `sA2 : ARRAY[1..2, 1..3] OF INT := 3(1), 3(2)` is two runs, row-major), its first elements in order;
    /// the elements after them start at zero.
    Array(Vec<Run>),
    /// A STRUCT's members that have a value, by member index.
    Struct(BTreeMap<usize, InitialValue>),
    /// The values of an ARRAY OF STRUCT's element type, which every
    /// element starts with.
    Element(Box<InitialValue>),
    /// A STRING's characters, as bytes.
    Text(Vec<u8>),
}

impl Datum {
    /// The value as the big-endian bytes of a DB, which `db_literal`
    /// prints.
    fn db_raw(self) -> (DataType, Vec<u8>) {
        match self {
            Datum::Bool(v) => (DataType::Bool, vec![u8::from(v)]),
            Datum::Int(v) => (DataType::Int, v.to_be_bytes().to_vec()),
            Datum::DInt(v) => (DataType::DInt, v.to_be_bytes().to_vec()),
            Datum::Real(v) => (DataType::Real, v.to_bits().to_be_bytes().to_vec()),
            Datum::Byte(v) => (DataType::Byte, vec![v]),
            Datum::Word(v) => (DataType::Word, v.to_be_bytes().to_vec()),
            Datum::DWord(v) => (DataType::DWord, v.to_be_bytes().to_vec()),
            Datum::Time(v) => (DataType::Time, v.to_be_bytes().to_vec()),
            Datum::TimeOfDay(v) => (DataType::TimeOfDay, v.to_be_bytes().to_vec()),
            Datum::Date(v) => (DataType::Date, v.to_be_bytes().to_vec()),
            Datum::Char(v) => (DataType::Char, vec![v]),
            Datum::DateAndTime(v) => (DataType::DateAndTime, v.to_vec()),
            Datum::S5Time(v) => (DataType::S5Time, v.to_be_bytes().to_vec()),
        }
    }

    /// The literal of a source STEP 7 writes (`1.500000e+00`, `T#5S`,
    /// `L#7` for a DINT, `TRUE`), as a DB's value is printed.
    pub fn awl_literal(self) -> Option<String> {
        if let Datum::Bool(v) = self {
            return Some(if v { "TRUE" } else { "FALSE" }.to_owned());
        }
        let (ty, raw) = self.db_raw();
        crate::literal::db_literal(ty, &raw)
    }
}

impl InitialValue {
    /// The text after `:=` in an AWL source: a scalar, a STRING in quotes,
    /// an ARRAY's runs `4(7), 3` (a repeat of one is the bare value). A
    /// STRUCT's value is its members', so it has none.
    pub fn awl_text(&self) -> Option<String> {
        match self {
            InitialValue::Scalar(datum) => datum.awl_literal(),
            InitialValue::Text(bytes) => {
                let body: String = bytes
                    .iter()
                    .map(|b| crate::literal::step7_char(*b))
                    .collect();
                Some(format!("'{body}'"))
            }
            InitialValue::Array(runs) => runs
                .iter()
                .map(|run| {
                    let value = run.value.awl_literal()?;
                    Some(match run.repeat {
                        1 => value,
                        count => format!("{count}({value})"),
                    })
                })
                .collect::<Option<Vec<_>>>()
                .map(|parts| parts.join(", ")),
            InitialValue::Struct(_) | InitialValue::Element(_) => None,
        }
    }
}

/// Values that do not decode: what follows them cannot be placed either.
#[derive(Debug)]
pub(crate) struct Unread;

/// Reads the values after the list for the record's top-level entries.
pub(crate) struct ValueReader<'a> {
    bytes: &'a [u8],
    cursor: usize,
}

impl<'a> ValueReader<'a> {
    /// The values of a record whose list ends at `end`; `None` when the
    /// record is shorter than its header says.
    pub(crate) fn new(record: &'a [u8], end: usize, len: u16) -> Option<Self> {
        let bytes = record.get(end..end.checked_add(usize::from(len))?)?;
        Some(Self { bytes, cursor: 0 })
    }

    /// Whether every value was read.
    pub(crate) fn done(&self) -> bool {
        self.cursor == self.bytes.len()
    }

    /// The value of `entry` and of its members, `None` when none has one.
    /// A marked STRUCT or ARRAY OF STRUCT has not been seen, so it is
    /// not read.
    pub(crate) fn of_entry(&mut self, entry: &SsbEntry) -> Result<Option<InitialValue>, Unread> {
        let marked = entry.section.code() & 0x08 != 0;
        // A multi-instance's members are its block's ([`MultiInstance`](super::MultiInstance)).
        if entry.instance_block.is_some() {
            return if marked { Err(Unread) } else { Ok(None) };
        }
        let structs = entry
            .element
            .as_deref()
            .filter(|element| entry.ty == DataType::Array && element.ty == DataType::Struct);
        match (entry.ty, structs) {
            (DataType::Struct, _) | (_, Some(_)) if marked => Err(Unread),
            (DataType::Struct, _) => {
                let mut members = BTreeMap::new();
                for (index, member) in entry.members.iter().enumerate() {
                    if let Some(value) = self.of_entry(member)? {
                        members.insert(index, value);
                    }
                }
                Ok((!members.is_empty()).then_some(InitialValue::Struct(members)))
            }
            (_, Some(element)) => Ok(self
                .of_entry(element)?
                .map(|value| InitialValue::Element(Box::new(value)))),
            _ if marked => self.value(entry).map(Some).ok_or(Unread),
            _ => Ok(None),
        }
    }

    /// The value of a marked entry; `None` for a type whose value is not
    /// decoded or bytes that do not fit it.
    fn value(&mut self, entry: &SsbEntry) -> Option<InitialValue> {
        if entry.ty == DataType::String {
            return self.text(entry.capacity?);
        }
        if entry.ty != DataType::Array {
            return self.datum(entry.ty).map(InitialValue::Scalar);
        }
        let element = entry.element_type?;
        let runs = self.u16()?;
        let [0, check] = self.take::<2>()? else {
            return None;
        };
        if u16::from(check) != runs {
            return None;
        }
        let runs = (0..runs)
            .map(|_| {
                let repeat = self.u16()?;
                let value = self.datum(element)?;
                Some(Run { repeat, value })
            })
            .collect::<Option<Vec<_>>>()?;
        let elements = runs.iter().map(|run| u32::from(run.repeat)).sum::<u32>();
        (runs.iter().all(|run| run.repeat > 0) && elements <= entry.array_len?)
            .then_some(InitialValue::Array(runs))
    }

    fn datum(&mut self, ty: DataType) -> Option<Datum> {
        Some(match ty {
            DataType::Bool => match self.take::<1>()? {
                [0] => Datum::Bool(false),
                [1] => Datum::Bool(true),
                _ => return None,
            },
            DataType::Int => Datum::Int(i16::from_le_bytes(self.take()?)),
            DataType::DInt => Datum::DInt(i32::from_le_bytes(self.take()?)),
            DataType::Real => Datum::Real(f32::from_le_bytes(self.take()?)),
            DataType::Byte => Datum::Byte(u8::from_le_bytes(self.take()?)),
            DataType::Word => Datum::Word(u16::from_le_bytes(self.take()?)),
            DataType::DWord => Datum::DWord(u32::from_le_bytes(self.take()?)),
            DataType::Time => Datum::Time(i32::from_le_bytes(self.take()?)),
            DataType::TimeOfDay => Datum::TimeOfDay(u32::from_le_bytes(self.take()?)),
            DataType::Date => Datum::Date(u16::from_le_bytes(self.take()?)),
            DataType::Char => Datum::Char(u8::from_le_bytes(self.take()?)),
            DataType::DateAndTime => Datum::DateAndTime(self.take()?),
            DataType::S5Time => Datum::S5Time(u16::from_le_bytes(self.take()?)),
            _ => return None,
        })
    }

    /// A STRING's value: its capacity, its length and that many
    /// characters, with nothing after them (oracle lift193 FB 3762: `a :
    /// STRING[4] := 'ab'` is `04 02 61 62`, the INT after it follows at
    /// once). An empty STRING has no value: `c : STRING[3] := ''` is not
    /// marked.
    fn text(&mut self, capacity: u8) -> Option<InitialValue> {
        let [max, len] = self.take::<2>()?;
        if max != capacity || len > max {
            return None;
        }
        let end = self.cursor.checked_add(usize::from(len))?;
        let text = self.bytes.get(self.cursor..end)?.to_vec();
        self.cursor = end;
        Some(InitialValue::Text(text))
    }

    fn u16(&mut self) -> Option<u16> {
        self.take().map(u16::from_le_bytes)
    }

    fn take<const N: usize>(&mut self) -> Option<[u8; N]> {
        let bytes = self.bytes.get(self.cursor..self.cursor.checked_add(N)?)?;
        self.cursor += N;
        bytes.try_into().ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The values of the mega upload's FC216 `inU : UDT60` (`cnt : INT :=
    /// 3`, `val : REAL := 1.5`, `tag : STRING[8] := 'abc'`, `lo : BYTE :=
    /// B#16#1`, `arr : ARRAY[1..4] OF INT := 4(7)`), one row each.
    #[test]
    fn values_print_as_an_awl_source_writes_them() {
        let rows = [
            (InitialValue::Scalar(Datum::Int(3)), "3"),
            (InitialValue::Scalar(Datum::Real(1.5)), "1.500000e+00"),
            (InitialValue::Scalar(Datum::Bool(true)), "TRUE"),
            (InitialValue::Scalar(Datum::Byte(1)), "B#16#1"),
            (InitialValue::Scalar(Datum::DInt(-7)), "L#-7"),
            (InitialValue::Text(b"a'b".to_vec()), "'a$'b'"),
            (
                InitialValue::Array(vec![
                    Run {
                        repeat: 4,
                        value: Datum::Int(7),
                    },
                    Run {
                        repeat: 1,
                        value: Datum::Int(2),
                    },
                ]),
                "4(7), 2",
            ),
        ];
        for (value, text) in rows {
            assert_eq!(value.awl_text().as_deref(), Some(text), "{value:?}");
        }
        assert_eq!(InitialValue::Struct(BTreeMap::new()).awl_text(), None);
    }

    /// The mega upload's FB200 record (SSBPART, 370 bytes): S5TIME words
    /// (`T#2S` is `00 02`, `T#1M_30S` is `00 19`) between a TIME and a
    /// DATE, a two-dimensional ARRAY's runs (`3(1), 3(2)`) and every other
    /// kind next to them; the values decode to the last byte.
    #[test]
    fn s5time_and_multidimensional_array_values_decode() {
        let record = crate::test_support::hex(
            "01 00 00 bd 00 ad 00 05 09 01 09 19 01 1d 01 1c 01 16 01 14 01 08 0a 13 \
             0a 0a 05 03 05 0c 05 0c 05 0c 01 0c 08 0c 08 0c 04 0c 02 0c 06 0c 04 0c \
             04 0c 04 0c 03 0c 13 0c 0a 0b 0c 0c 0c 0c 0c 09 0c 0a 0c 0e 0c 0e 0c 10 \
             0c 01 01 00 03 00 05 04 10 0c 01 01 00 0a 00 05 04 10 0c 01 01 00 06 00 \
             05 04 10 0c 02 01 00 02 00 01 00 03 00 05 04 11 04 02 05 0c 11 04 01 01 \
             0c 10 04 01 01 00 02 00 11 04 01 05 0c 11 04 06 05 0c 01 04 08 0c 13 0c \
             08 11 04 02 02 0c 04 04 10 0c 01 01 00 04 00 05 04 10 04 01 01 00 02 00 \
             11 04 06 05 0c 01 04 08 0c 13 0c 08 11 04 02 02 0c 04 04 10 0c 01 01 00 \
             04 00 05 04 03 00 01 00 80 bb 44 0a 03 6f 75 74 fb ff f4 01 20 4e 01 00 \
             80 bb 44 6f 12 03 bb ef be 7f ef be ad de 34 12 0a 00 0f 00 78 0a 03 61 \
             62 63 c5 07 97 05 00 02 00 19 08 2b d2 e0 ae 02 20 02 29 12 30 15 25 07 \
             89 12 31 23 59 59 99 97 03 00 00 03 01 00 01 00 01 00 02 00 01 00 03 00 \
             01 00 00 01 0a 00 00 00 03 00 00 03 02 00 01 00 01 00 03 00 03 00 00 00 \
             02 00 00 02 03 00 01 00 03 00 02 00 01 00 01 05 00 03 00 00 00 c0 3f 08 \
             03 61 62 63 01 01 00 00 01 04 00 07 00 03 00 00 00 c0 3f 08 03 61 62 63 \
             01 01 00 00 01 04 00 07 00 00",
        );
        let interface = super::super::Interface::from_ssbpart(&record);
        let values = interface.initial_values().expect("every value is read");
        let at = |name: &str| {
            let index = interface
                .declarations
                .iter()
                .position(|d| d.name == name)
                .expect("declared");
            values.get(&index).cloned()
        };
        let s5 = |word| Some(InitialValue::Scalar(Datum::S5Time(word)));
        assert_eq!(at("STAT25"), s5(0x0200));
        assert_eq!(at("STAT26"), s5(0x1900));
        let runs = [(3, 1), (3, 2)].map(|(repeat, value)| Run {
            repeat,
            value: Datum::Int(value),
        });
        assert_eq!(at("STAT34"), Some(InitialValue::Array(runs.to_vec())));
        assert_eq!(
            Datum::S5Time(0x1900).awl_literal().as_deref(),
            Some("S5T#1M30S")
        );
    }
}
