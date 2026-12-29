//! Row decoding from catalog-proven column places.
//!
//! A row is decoded only through a [`ColumnLayout`] built from the rowset
//! and hobt column catalogs; there is no fallback to column-id order. Every
//! offset and length is checked against the record's fixed end and page
//! data area before a value is produced.

use super::error::Error;
use super::page::{u16_at, u32_at, u64_at};

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Null,
    Bool(bool),
    Integer(i64),
    Float(f64),
    Text(String),
    Guid([u8; 16]),
    Bytes(Vec<u8>),
    LobPointer(Vec<u8>),
}

impl Value {
    pub fn as_i64(&self) -> Option<i64> {
        match self {
            Self::Integer(value) => Some(*value),
            _ => None,
        }
    }

    pub fn as_text(&self) -> Option<&str> {
        match self {
            Self::Text(value) => Some(value),
            _ => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Self::Bool(value) => Some(*value),
            _ => None,
        }
    }

    pub fn as_guid(&self) -> Option<[u8; 16]> {
        match self {
            Self::Guid(value) => Some(*value),
            _ => None,
        }
    }

    pub fn as_bytes(&self) -> Option<&[u8]> {
        match self {
            Self::Bytes(value) | Self::LobPointer(value) => Some(value),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    values: Vec<Value>,
}

impl Row {
    pub fn values(&self) -> &[Value] {
        &self.values
    }

    pub fn get(&self, index: usize) -> Option<&Value> {
        self.values.get(index)
    }

    pub fn len(&self) -> usize {
        self.values.len()
    }

    pub fn is_empty(&self) -> bool {
        self.values.is_empty()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Place {
    Fixed { offset: usize },
    Bit { offset: usize, bit: u8 },
    Variable { slot: usize },
}

#[derive(Debug, Clone)]
pub struct ColumnLayout {
    pub name: String,
    pub xtype: u8,
    pub length: usize,
    pub place: Place,
    pub null_bit: usize,
}

struct VariableColumn<'a> {
    bytes: &'a [u8],
    lob: bool,
}

fn read_u16(
    record: &[u8],
    offset: usize,
    page: u32,
    slot: usize,
    reason: &'static str,
) -> Result<u16, Error> {
    u16_at(record, offset).ok_or(Error::Record { page, slot, reason })
}

fn decode_utf16(raw: &[u8], page: u32, slot: usize) -> Result<String, Error> {
    if !raw.len().is_multiple_of(2) {
        return Err(Error::InvalidText {
            page,
            slot,
            reason: "UTF-16 text has an odd byte length",
        });
    }
    let (pairs, _) = raw.as_chunks::<2>();
    let units = pairs.iter().map(|pair| u16::from_le_bytes(*pair));
    let mut text = String::new();
    for unit in char::decode_utf16(units) {
        let ch = unit.map_err(|_| Error::InvalidText {
            page,
            slot,
            reason: "UTF-16 text has an unpaired surrogate",
        })?;
        text.push(ch);
    }
    while text.ends_with('\0') {
        text.pop();
    }
    Ok(text)
}

fn decode_bytes(xtype: u8, raw: &[u8], page: u32, slot: usize) -> Result<Value, Error> {
    match xtype {
        48 => raw
            .first()
            .map(|v| Value::Integer(i64::from(*v)))
            .ok_or(Error::Record {
                page,
                slot,
                reason: "tinyint column has no byte",
            }),
        52 => raw
            .get(..2)
            .and_then(|b| b.try_into().ok())
            .map(|b| Value::Integer(i64::from(i16::from_le_bytes(b))))
            .ok_or(Error::Record {
                page,
                slot,
                reason: "smallint column is short",
            }),
        56 => u32_at(raw, 0)
            .map(|v| Value::Integer(i64::from(v as i32)))
            .ok_or(Error::Record {
                page,
                slot,
                reason: "int column is short",
            }),
        127 => u64_at(raw, 0)
            .map(|v| Value::Integer(v as i64))
            .ok_or(Error::Record {
                page,
                slot,
                reason: "bigint column is short",
            }),
        36 => {
            let bytes: [u8; 16] =
                raw.get(..16)
                    .and_then(|b| b.try_into().ok())
                    .ok_or(Error::Record {
                        page,
                        slot,
                        reason: "guid column is short",
                    })?;
            Ok(Value::Guid(bytes))
        }
        62 => raw
            .get(..8)
            .and_then(|b| b.try_into().ok())
            .map(|b| Value::Float(f64::from_le_bytes(b)))
            .ok_or(Error::Record {
                page,
                slot,
                reason: "float column is short",
            }),
        231 | 239 => Ok(Value::Text(decode_utf16(raw, page, slot)?)),
        175 | 167 => {
            let text: String = raw.iter().map(|&b| char::from(b)).collect();
            Ok(Value::Text(text))
        }
        173 | 165 | 34 | 99 | 61 | 42 => Ok(Value::Bytes(raw.to_vec())),
        _ => Ok(Value::Bytes(raw.to_vec())),
    }
}

fn variable_columns<'a>(
    record: &'a [u8],
    status: u8,
    var_start: usize,
    page: u32,
    slot: usize,
) -> Result<Vec<VariableColumn<'a>>, Error> {
    if status & 0x20 == 0 {
        return Ok(Vec::new());
    }
    let count = usize::from(read_u16(
        record,
        var_start,
        page,
        slot,
        "variable column count is outside the record",
    )?);
    let ends_start = var_start + 2;
    let ends_bytes = count.checked_mul(2).ok_or(Error::Record {
        page,
        slot,
        reason: "variable column count overflows",
    })?;
    let data_start = ends_start.checked_add(ends_bytes).ok_or(Error::Record {
        page,
        slot,
        reason: "variable column count overflows",
    })?;
    if data_start > record.len() {
        return Err(Error::Record {
            page,
            slot,
            reason: "variable column end offsets are outside the record",
        });
    }
    let mut columns = Vec::with_capacity(count);
    let mut previous = data_start;
    for index in 0..count {
        let raw_end = u16_at(record, ends_start + index * 2).ok_or(Error::Record {
            page,
            slot,
            reason: "variable column end offset is outside the record",
        })?;
        let end = usize::from(raw_end & 0x7fff);
        if end < previous || end > record.len() {
            return Err(Error::Record {
                page,
                slot,
                reason: "variable column end offset is out of order or outside the record",
            });
        }
        columns.push(VariableColumn {
            bytes: &record[previous..end],
            lob: raw_end & 0x8000 != 0,
        });
        previous = end;
    }
    Ok(columns)
}

fn decode_column(
    column: &ColumnLayout,
    record: &[u8],
    fixed_end: usize,
    null: bool,
    variables: &[VariableColumn<'_>],
    page: u32,
    slot: usize,
) -> Result<Value, Error> {
    match &column.place {
        Place::Bit { offset, bit } => {
            if offset.checked_add(1).is_none_or(|end| end > fixed_end) {
                return Err(Error::Record {
                    page,
                    slot,
                    reason: "bit column is outside the fixed part",
                });
            }
            if null {
                return Ok(Value::Null);
            }
            let byte = *record.get(*offset).ok_or(Error::Record {
                page,
                slot,
                reason: "bit column is outside the record",
            })?;
            Ok(Value::Bool(byte >> bit & 1 != 0))
        }
        Place::Fixed { offset } => {
            let end = offset.checked_add(column.length).ok_or(Error::Record {
                page,
                slot,
                reason: "fixed column offset overflows",
            })?;
            if end > fixed_end {
                return Err(Error::Record {
                    page,
                    slot,
                    reason: "fixed column is outside the fixed part",
                });
            }
            if null {
                return Ok(Value::Null);
            }
            let raw = record.get(*offset..end).ok_or(Error::Record {
                page,
                slot,
                reason: "fixed column is outside the record",
            })?;
            decode_bytes(column.xtype, raw, page, slot)
        }
        Place::Variable {
            slot: variable_slot,
        } => {
            let variable = variables.get(variable_slot - 1);
            if null {
                return Ok(Value::Null);
            }
            let (raw, lob) = variable.map_or((&[][..], false), |column| (column.bytes, column.lob));
            if lob {
                return Ok(Value::LobPointer(raw.to_vec()));
            }
            decode_bytes(column.xtype, raw, page, slot)
        }
    }
}

pub(crate) fn decode_record(
    page: u32,
    slot: usize,
    record: &[u8],
    columns: &[ColumnLayout],
) -> Result<Option<Row>, Error> {
    let status = *record.first().ok_or(Error::Record {
        page,
        slot,
        reason: "record is empty",
    })?;
    let kind = (status >> 1) & 7;
    if status & 1 != 0 || matches!(kind, 2 | 6) {
        return Ok(None);
    }
    if !matches!(kind, 0 | 1) || status & 0xc0 != 0 {
        return Err(Error::UnsupportedRecord { page, slot, status });
    }
    let fixed_end = usize::from(read_u16(
        record,
        2,
        page,
        slot,
        "fixed-part end is outside the record",
    )?);
    if fixed_end < 4 || fixed_end > record.len() {
        return Err(Error::Record {
            page,
            slot,
            reason: "fixed-part end is outside the record",
        });
    }
    let null_count = usize::from(read_u16(
        record,
        fixed_end,
        page,
        slot,
        "column count is outside the record",
    )?);
    let null_len = null_count.div_ceil(8);
    let null_start = fixed_end + 2;
    let null_end = null_start.checked_add(null_len).ok_or(Error::Record {
        page,
        slot,
        reason: "null bitmap length overflows",
    })?;
    if null_end > record.len() {
        return Err(Error::Record {
            page,
            slot,
            reason: "null bitmap is outside the record",
        });
    }
    let nulls = &record[null_start..null_end];
    for column in columns {
        if column.null_bit == 0 || column.null_bit > null_count {
            return Err(Error::Record {
                page,
                slot,
                reason: "column null bit is beyond the record column count",
            });
        }
    }
    let variables = variable_columns(record, status, null_end, page, slot)?;
    let mut values = Vec::with_capacity(columns.len());
    for column in columns {
        let bit = column.null_bit - 1;
        let null = nulls[bit / 8] >> (bit % 8) & 1 != 0;
        values.push(decode_column(
            column, record, fixed_end, null, &variables, page, slot,
        )?);
    }
    Ok(Some(Row { values }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_are_typed_and_read_from_fixed_and_variable_parts() {
        let columns = vec![
            ColumnLayout {
                name: "Id".into(),
                xtype: 56,
                length: 4,
                place: Place::Fixed { offset: 4 },
                null_bit: 1,
            },
            ColumnLayout {
                name: "Label".into(),
                xtype: 231,
                length: 0,
                place: Place::Variable { slot: 1 },
                null_bit: 2,
            },
            ColumnLayout {
                name: "Flag".into(),
                xtype: 104,
                length: 1,
                place: Place::Bit { offset: 8, bit: 3 },
                null_bit: 3,
            },
        ];
        let mut record = vec![0x30, 0, 9, 0];
        record.extend_from_slice(&7i32.to_le_bytes());
        record.push(0x08); // byte 8, flag bit 3
        record.extend_from_slice(&3u16.to_le_bytes()); // 3 columns
        record.push(0); // no null bits set
        record.extend_from_slice(&1u16.to_le_bytes()); // one variable column
        let text: Vec<u8> = "Pump".encode_utf16().flat_map(u16::to_le_bytes).collect();
        let end = (record.len() + 2 + text.len()) as u16;
        record.extend_from_slice(&end.to_le_bytes());
        record.extend_from_slice(&text);
        let row = decode_record(3, 0, &record, &columns).unwrap().unwrap();
        assert_eq!(row.get(0), Some(&Value::Integer(7)));
        assert_eq!(row.get(1).and_then(Value::as_text), Some("Pump"));
        assert_eq!(row.get(2), Some(&Value::Bool(true)));
    }

    #[test]
    fn a_null_bit_outside_the_record_column_count_is_an_error() {
        let columns = vec![ColumnLayout {
            name: "Label".into(),
            xtype: 231,
            length: 0,
            place: Place::Variable { slot: 1 },
            null_bit: 2,
        }];
        let record = [0x10, 0, 4, 0, 1, 0, 0];
        let err = decode_record(1, 0, &record, &columns).unwrap_err();
        assert!(matches!(err, Error::Record { .. }));
    }

    #[test]
    fn variable_offsets_must_stay_in_order_and_in_the_record() {
        let columns = vec![ColumnLayout {
            name: "Label".into(),
            xtype: 231,
            length: 0,
            place: Place::Variable { slot: 1 },
            null_bit: 1,
        }];
        let record = [0x30, 0, 4, 0, 1, 0, 1, 0, 10, 0, 8, 0];
        assert!(decode_record(1, 0, &record, &columns).is_err());
    }
}
