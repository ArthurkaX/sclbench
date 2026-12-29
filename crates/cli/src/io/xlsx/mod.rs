//! The IO template as `.xlsx`: one sheet with the strict header, bold and
//! frozen, the six fill columns formatted as text and the three reference
//! columns greyed, and a reader that turns the same workbook into the strict
//! table the CSV reader uses. All input goes through one header and row check.

mod read;
mod styles;
mod write;

use super::table::{ParseError, Parsed};
use std::io::{Cursor, Read};
use zip::ZipArchive;

pub use write::{TemplateRow, build};

/// The sheet name the template writes and the reader chooses when a workbook
/// has more than one sheet.
pub const SHEET: &str = "IO";

/// Limits on a workbook before or while it is unpacked.
const MAX_ENTRIES: usize = 4_096;
const MAX_UNPACKED: u64 = 64 * 1024 * 1024;
const MAX_ENTRY: usize = 32 * 1024 * 1024;
const MAX_SMALL: usize = 2 * 1024 * 1024;

type Archive<'a> = ZipArchive<Cursor<&'a [u8]>>;

/// A file-level refusal (`row 1: file: ...`), as the CSV reader reports a
/// missing header.
pub(super) fn file_error(reason: impl Into<String>) -> ParseError {
    ParseError::one(1, "file", reason)
}

fn damaged(error: impl std::fmt::Display) -> ParseError {
    file_error(format!(
        "the workbook is damaged or not a valid .xlsx: {error}"
    ))
}

/// Refuses an OLE compound file: an old `.xls`, or an encrypted `.xlsx`
/// (which is an OLE container holding the encrypted package).
pub fn refuse_ole(bytes: &[u8]) -> ParseError {
    let utf16 = |needle: &str| -> bool {
        let needle: Vec<u8> = needle
            .encode_utf16()
            .flat_map(|u| u.to_le_bytes())
            .collect();
        bytes.windows(needle.len()).any(|w| w == needle)
    };
    if utf16("EncryptedPackage") || utf16("EncryptionInfo") {
        return file_error(
            "an encrypted or password-protected workbook: remove the password or protection in \
             Excel and save it as .xlsx (or CSV) first",
        );
    }
    file_error(
        "an old Excel .xls workbook: open it in Excel or LibreOffice and save it as .xlsx \
         (or CSV) first",
    )
}

/// Opens a zip container and checks its entry count and declared unpacked size.
fn open(bytes: &[u8]) -> Result<(Archive<'_>, Vec<String>), ParseError> {
    let mut archive = ZipArchive::new(Cursor::new(bytes)).map_err(damaged)?;
    if archive.len() > MAX_ENTRIES {
        return Err(file_error(format!(
            "the workbook has more than {MAX_ENTRIES} parts; it is refused as too large"
        )));
    }
    let mut total = 0u64;
    for i in 0..archive.len() {
        let file = archive.by_index_raw(i).map_err(damaged)?;
        if file.encrypted() {
            return Err(file_error(
                "an encrypted or password-protected workbook: remove the password or protection \
                 in Excel and save it as .xlsx (or CSV) first",
            ));
        }
        total = total.saturating_add(file.size());
        if total > MAX_UNPACKED {
            return Err(file_error(format!(
                "the workbook unpacks to more than {} MB; it is refused as too large (zip bomb?)",
                MAX_UNPACKED / (1024 * 1024)
            )));
        }
    }
    let names: Vec<String> = archive.file_names().map(str::to_owned).collect();
    Ok((archive, names))
}

/// One zip entry as bytes, bounded by `max` unpacked bytes; `None` when absent.
pub(super) fn entry(
    archive: &mut Archive<'_>,
    name: &str,
    max: usize,
) -> Result<Option<Vec<u8>>, ParseError> {
    let file = match archive.by_name(name) {
        Ok(file) => file,
        Err(zip::result::ZipError::FileNotFound) => return Ok(None),
        Err(error) => return Err(damaged(error)),
    };
    if file.encrypted() {
        return Err(file_error(
            "an encrypted or password-protected workbook: remove the password or protection in \
             Excel and save it as .xlsx (or CSV) first",
        ));
    }
    let mut bytes = Vec::new();
    file.take((max as u64).saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(damaged)?;
    if bytes.len() > max {
        return Err(file_error(format!(
            "a part of the workbook unpacks to more than {} MB; it is refused as too large",
            max / (1024 * 1024)
        )));
    }
    Ok(Some(bytes))
}

/// Reads an XML entry as UTF-8 text (a UTF-8 BOM is skipped).
pub(super) fn entry_text(
    archive: &mut Archive<'_>,
    name: &str,
    max: usize,
) -> Result<Option<String>, ParseError> {
    let Some(bytes) = entry(archive, name, max)? else {
        return Ok(None);
    };
    if bytes.len() > MAX_ENTRY {
        return Err(file_error(format!(
            "a part of the workbook unpacks to more than {} MB; it is refused as too large",
            MAX_ENTRY / (1024 * 1024)
        )));
    }
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes);
    String::from_utf8(bytes.to_vec())
        .map(Some)
        .map_err(|_| damaged(format!("{name} is not UTF-8 XML")))
}

/// Reads an `.xlsx` workbook from its bytes.
pub fn parse(bytes: &[u8]) -> Result<Parsed, ParseError> {
    let (mut archive, names) = open(bytes)?;
    let has = |name: &str| names.iter().any(|n| n == name);
    if has("mimetype")
        && entry(&mut archive, "mimetype", MAX_SMALL)?
            .is_some_and(|b| b.starts_with(b"application/vnd.oasis.opendocument.spreadsheet"))
    {
        return Err(file_error(
            "an .ods (OpenDocument) spreadsheet: open it in LibreOffice or Excel and save it \
             as .xlsx (or CSV) first",
        ));
    }
    if has("content.xml") && !has("xl/workbook.xml") {
        return Err(file_error(
            "an .ods (OpenDocument) spreadsheet: open it in LibreOffice or Excel and save it \
             as .xlsx (or CSV) first",
        ));
    }
    if has("xl/workbook.bin") {
        return Err(file_error(
            "a binary Excel .xlsb workbook: open it in Excel and save it as .xlsx (or CSV) first",
        ));
    }
    if has("xl/vbaProject.bin") {
        return Err(file_error(
            "a macro-enabled Excel .xlsm workbook: open it in Excel and save it as .xlsx (or \
             CSV) first (macros are not kept)",
        ));
    }
    if let Some(types) = entry_text(&mut archive, "[Content_Types].xml", MAX_SMALL)?
        && (types.contains("macroEnabled") || types.contains("vbaProject"))
    {
        return Err(file_error(
            "a macro-enabled Excel .xlsm workbook: open it in Excel and save it as .xlsx \
             (or CSV) first (macros are not kept)",
        ));
    }
    if !has("[Content_Types].xml") || !has("xl/workbook.xml") {
        return Err(file_error(
            "not an .xlsx workbook: the container has no Excel workbook parts",
        ));
    }
    read::read_workbook(&mut archive)
}

#[cfg(test)]
mod tests;
