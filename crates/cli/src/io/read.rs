//! The IO list reader dispatch: a zip container (xlsx, xlsm, ods, xlsb) or
//! an OLE compound (xls, encrypted xlsx) is handled by the xlsx module, the
//! rest by the CSV/TSV/SDF/ASC reader. Recognised by content, not extension.

use super::table::{self, ParseError, Parsed};

pub(crate) fn read(file: &str, bytes: &[u8]) -> Result<Parsed, ParseError> {
    if bytes.starts_with(b"PK\x03\x04") || bytes.starts_with(b"PK\x05\x06") {
        return super::xlsx::parse(bytes);
    }
    if bytes.starts_with(b"\xD0\xCF\x11\xE0\xA1\xB1\x1A\xE1") {
        return Err(super::xlsx::refuse_ole(bytes));
    }
    table::parse(file, bytes)
}
