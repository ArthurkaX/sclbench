//! The STRINGSTORE section: a table of `strings * languages` u32 offsets
//! into one UTF-16 string pool, followed by the language record
//! `[u16 count][u16 lcid]...` padded to four bytes and the text pool.
//!
//! The table ends eight bytes before field 0x14's successor: field 0x14
//! points at the last eight bytes of the offset table, and `0x14 + 8` is
//! where the language record starts. That holds in all 13 panels checked
//! (two-language and single-language alike); field 0x1c points four bytes
//! earlier in a single-language file, which is why reading the language
//! list at `0x1c + 2` (as the old script did) lands on the high half of the
//! last offset and the count, giving bogus LCIDs 0x0000/0x0001.

use crate::Error;

pub struct StringStore<'a> {
    data: &'a [u8],
    languages: Vec<u16>,
    string_count: u32,
    text_base: usize,
}

impl<'a> StringStore<'a> {
    pub fn parse(data: &'a [u8]) -> Result<Self, Error> {
        if data.len() < 0x24 {
            return Err(Error::BadStringStore {
                reason: "header shorter than 36 bytes",
            });
        }
        let field14 = read_u32(data, 0x14).ok_or(Error::BadStringStore {
            reason: "field 0x14 is missing",
        })? as usize;
        let table_end = field14.checked_add(8).ok_or(Error::BadStringStore {
            reason: "language table offset overflows",
        })?;
        let string_count = read_u32(data, 0x20).ok_or(Error::BadStringStore {
            reason: "string count is missing",
        })?;
        if table_end < 0x24 || table_end > data.len() {
            return Err(Error::BadStringStore {
                reason: "language table outside the section",
            });
        }
        let table_bytes = table_end - 0x24;
        let languages_count = if string_count == 0 {
            0usize
        } else {
            let entry = (string_count as usize)
                .checked_mul(4)
                .ok_or(Error::BadStringStore {
                    reason: "offset table size overflows",
                })?;
            if table_bytes % entry != 0 {
                return Err(Error::BadStringStore {
                    reason: "offset table size is not a whole number of languages",
                });
            }
            table_bytes / entry
        };
        let Some(header) = data.get(table_end..table_end + 2) else {
            return Err(Error::BadStringStore {
                reason: "language record past the section",
            });
        };
        let declared = u16::from_le_bytes([header[0], header[1]]) as usize;
        if declared != languages_count {
            return Err(Error::BadStringStore {
                reason: "language count disagrees with the offset table",
            });
        }
        if languages_count > 64 {
            return Err(Error::BadStringStore {
                reason: "implausible language count",
            });
        }
        let lcids_at = table_end + 2;
        let lcids_end = lcids_at
            .checked_add(languages_count * 2)
            .ok_or(Error::BadStringStore {
                reason: "language list overflows",
            })?;
        let Some(lcid_bytes) = data.get(lcids_at..lcids_end) else {
            return Err(Error::BadStringStore {
                reason: "language list past the section",
            });
        };
        let mut languages = Vec::with_capacity(languages_count);
        let (pairs, _) = lcid_bytes.as_chunks::<2>();
        for pair in pairs {
            languages.push(u16::from_le_bytes(*pair));
        }
        let header_len = align4(2 + 2 * languages_count);
        let text_base = table_end
            .checked_add(header_len)
            .filter(|&base| base <= data.len())
            .ok_or(Error::BadStringStore {
                reason: "text pool starts past the section",
            })?;
        Ok(Self {
            data,
            languages,
            string_count,
            text_base,
        })
    }

    pub fn languages(&self) -> &[u16] {
        &self.languages
    }

    pub fn len(&self) -> u32 {
        self.string_count
    }

    pub fn is_empty(&self) -> bool {
        self.string_count == 0
    }

    /// The string with the one-based id in a language, or empty when the id,
    /// the language or the offset is outside the store.
    pub fn read(&self, id: u32, language: usize) -> String {
        if id == 0 || id > self.string_count || language >= self.languages.len() {
            return String::new();
        }
        let index = (id - 1) as usize;
        let slot = language
            .checked_mul(self.string_count as usize)
            .and_then(|v| v.checked_add(index));
        let Some(slot) = slot else {
            return String::new();
        };
        let Some(raw) = u32_at(self.data, 0x24 + slot * 4) else {
            return String::new();
        };
        // Bit 0x8000_0000 marks an empty/absent language slot (the low 31 bits
        // still point to a fallback or unrelated string in the pool).
        if raw & 0x8000_0000 != 0 {
            return String::new();
        }
        let offset = raw as usize;
        let Some(start) = self.text_base.checked_add(offset) else {
            return String::new();
        };
        if start >= self.data.len() {
            return String::new();
        }
        read_utf16z(self.data, start)
    }

    pub fn read_all(&self, id: u32) -> Vec<String> {
        (0..self.languages.len())
            .map(|lang| self.read(id, lang))
            .collect()
    }

    /// Language 0, or language 1 when language 0 has no text (the script's
    /// caption fallback).
    pub fn read_first(&self, id: u32) -> String {
        let first = self.read(id, 0);
        if first.is_empty() && self.languages.len() > 1 {
            self.read(id, 1)
        } else {
            first
        }
    }
}

pub fn lcid_name(lcid: u16) -> Option<&'static str> {
    match lcid {
        0x0407 => Some("de-DE"),
        0x0409 => Some("en-US"),
        0x0415 => Some("pl-PL"),
        0x0419 => Some("ru-RU"),
        _ => None,
    }
}

/// The LCID of a language name recorded in a project database. Only names
/// that [`lcid_name`] knows are mapped; any other name stays unproven.
pub fn lcid_from_name(name: &str) -> Option<u16> {
    match name {
        "de-DE" => Some(0x0407),
        "en-US" => Some(0x0409),
        "pl-PL" => Some(0x0415),
        "ru-RU" => Some(0x0419),
        _ => None,
    }
}

/// Reads UTF-16LE code units from `offset` up to a zero unit or the end of
/// `data`; invalid surrogate pairs become the replacement character.
pub(crate) fn read_utf16z(data: &[u8], offset: usize) -> String {
    let mut units = Vec::new();
    let mut pos = offset;
    while pos + 1 < data.len() {
        let unit = u16::from_le_bytes([data[pos], data[pos + 1]]);
        if unit == 0 {
            break;
        }
        units.push(unit);
        pos += 2;
    }
    String::from_utf16_lossy(&units)
}

/// UTF-16LE bytes without an end marker, used for names and paths.
pub(crate) fn read_utf16le(bytes: &[u8]) -> String {
    let mut units = Vec::with_capacity(bytes.len() / 2);
    let (pairs, _) = bytes.as_chunks::<2>();
    for pair in pairs {
        units.push(u16::from_le_bytes(*pair));
    }
    String::from_utf16_lossy(&units)
}

fn align4(value: usize) -> usize {
    (value + 3) & !3
}

fn read_u32(data: &[u8], offset: usize) -> Option<u32> {
    u32_at(data, offset)
}

fn u32_at(data: &[u8], offset: usize) -> Option<u32> {
    let bytes = data.get(offset..offset.checked_add(4)?)?;
    Some(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testfile::string_store;

    #[test]
    fn high_bit_slot_in_string_store_is_empty() {
        let mut raw = string_store(&[0x0407, 0x0419], &[vec!["Hello"], vec!["World"]]);
        // Set bit 0x8000_0000 on language 1 (second slot of string id 1).
        let slot1 = 0x24 + 4;
        let val = u32::from_le_bytes([raw[slot1], raw[slot1 + 1], raw[slot1 + 2], raw[slot1 + 3]]);
        raw[slot1..slot1 + 4].copy_from_slice(&(val | 0x8000_0000).to_le_bytes());

        let store = StringStore::parse(&raw).unwrap();
        assert_eq!(store.read(1, 0), "Hello");
        assert_eq!(store.read(1, 1), "");
        assert_eq!(store.read_all(1), vec!["Hello".to_owned(), String::new()]);
        assert_eq!(store.read_first(1), "Hello");
    }
}
