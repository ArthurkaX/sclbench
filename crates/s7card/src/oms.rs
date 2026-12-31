//! The tagged object format of OMSSTORE files.
//!
//! A file is a sequence of objects (`0xA6`, four-byte id, flags byte, then
//! `0xA3` attributes), paired sub-objects (`0xA1` ... `0xA2`), seven-byte
//! link records (`0xA4`), and a 34-byte footer (`0xAF 0x20` and 32 bytes).
//! Every value type used by the strict framing is parsed by its length;
//! an unknown framing is a typed error rather than a search for the next
//! object header.

use crate::zlib::is_compressed;
use std::fmt;

const OBJECT: u8 = 0xA6;
const ATTRIBUTE: u8 = 0xA3;
const LINK: u8 = 0xA4;
const SUB_OBJECT_START: u8 = 0xA1;
const SUB_OBJECT_END: u8 = 0xA2;
const FOOTER: u8 = 0xAF;
const FOOTER_LENGTH: usize = 34;
const MAX_NESTING: usize = 32;

/// Why an OMSSTORE file could not be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OmsError {
    Truncated {
        offset: usize,
        what: &'static str,
    },
    UnexpectedByte {
        offset: usize,
        expected: &'static str,
        found: u8,
    },
    BadFooter {
        offset: usize,
    },
    VarIntTooLong {
        offset: usize,
    },
    InvalidUtf8 {
        offset: usize,
    },
    UnsupportedAttribute {
        offset: usize,
        id: u16,
        flags: u8,
        type_code: u8,
    },
    TooDeep {
        offset: usize,
    },
    MissingAttribute {
        object: [u8; 4],
        id: u16,
    },
    UnexpectedAttributeValue {
        object: [u8; 4],
        id: u16,
        expected: &'static str,
    },
    DuplicateObjectId {
        id: [u8; 4],
    },
    OrphanMetadata {
        id: [u8; 4],
    },
    OrphanBody {
        id: [u8; 4],
    },
}

impl fmt::Display for OmsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Truncated { offset, what } => {
                write!(f, "truncated {what} at offset {offset:#x}")
            }
            Self::UnexpectedByte {
                offset,
                expected,
                found,
            } => write!(
                f,
                "expected {expected} at offset {offset:#x}, found {found:#04x}"
            ),
            Self::BadFooter { offset } => write!(f, "bad OMSSTORE footer at offset {offset:#x}"),
            Self::VarIntTooLong { offset } => {
                write!(f, "variable-length integer too long at offset {offset:#x}")
            }
            Self::InvalidUtf8 { offset } => write!(f, "invalid UTF-8 text at offset {offset:#x}"),
            Self::UnsupportedAttribute {
                offset,
                id,
                flags,
                type_code,
            } => write!(
                f,
                "unsupported attribute {id:#06x} flags {flags:#04x} type {type_code:#04x} at offset {offset:#x}"
            ),
            Self::TooDeep { offset } => {
                write!(f, "nested value too deep at offset {offset:#x}")
            }
            Self::MissingAttribute { object, id } => {
                write!(f, "object {} has no attribute {id:#06x}", hex_id(object))
            }
            Self::UnexpectedAttributeValue {
                object,
                id,
                expected,
            } => write!(
                f,
                "attribute {id:#06x} of object {} is not {expected}",
                hex_id(object)
            ),
            Self::DuplicateObjectId { id } => write!(f, "duplicate object id {}", hex_id(id)),
            Self::OrphanMetadata { id } => {
                write!(f, "metadata object {} has no body", hex_id(id))
            }
            Self::OrphanBody { id } => write!(f, "body object {} has no metadata", hex_id(id)),
        }
    }
}

impl std::error::Error for OmsError {}

fn hex_id(id: &[u8; 4]) -> String {
    format!("{:02X}{:02X}{:02X}{:02X}", id[0], id[1], id[2], id[3])
}

/// An attribute value as framed by the bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AttributeValue {
    Bool(bool),
    U16(u16),
    U32(u32),
    U64(u64),
    VarInt(u64),
    /// A fixed-size value or fixed-element array of a type kept as raw bytes
    /// (02, 06, 08, 0a, and arrays of the fixed-width types).
    Fixed {
        type_code: u8,
        bytes: Vec<u8>,
    },
    Blob {
        subtype: u8,
        bytes: Vec<u8>,
    },
    Text(String),
    BlobArray(Vec<BlobEntry>),
    TextArray(Vec<(u64, String)>),
    KeyedArray(Vec<(u64, AttributeValue)>),
    Struct(StructValue),
}

/// A `0x17` nested structure: `00 00 <class:2>` and tagged fields ended by `00`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StructValue {
    pub class_id: u16,
    pub fields: Vec<StructField>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StructField {
    pub tag: u64,
    pub flags: u8,
    pub type_code: u8,
    pub value: AttributeValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlobEntry {
    pub key: u64,
    pub subtype: u8,
    pub bytes: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attribute {
    pub id: u16,
    pub flags: u8,
    pub value: AttributeValue,
}

/// A paired sub-object (`0xA1 <tag:2> <id:4> <flags:1> 00 <attrs> [00] 0xA2`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubObject {
    pub tag: u16,
    pub id: [u8; 4],
    pub flags: u8,
    pub attributes: Vec<Attribute>,
    pub links: Vec<[u8; 7]>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OmsObject {
    pub id: [u8; 4],
    pub flags: u8,
    pub attributes: Vec<Attribute>,
    pub links: Vec<[u8; 7]>,
    pub sub_objects: Vec<SubObject>,
}

impl OmsObject {
    pub fn attribute(&self, id: u16) -> Option<&Attribute> {
        self.attributes.iter().find(|attribute| attribute.id == id)
    }

    pub fn text(&self, id: u16) -> Option<&str> {
        match self.attribute(id).map(|attribute| &attribute.value) {
            Some(AttributeValue::Text(text)) => Some(text),
            _ => None,
        }
    }

    pub fn u16(&self, id: u16) -> Option<u16> {
        match self.attribute(id).map(|attribute| &attribute.value) {
            Some(AttributeValue::U16(value)) => Some(*value),
            _ => None,
        }
    }

    /// All compressed documents carried by this object, with their attribute id.
    pub fn documents(&self) -> Vec<Document<'_>> {
        let mut documents = Vec::new();
        for attribute in &self.attributes {
            let known_document = is_document_attribute(attribute.id);
            match &attribute.value {
                // One zero byte stands for "no document": a tag table without tags is stored
                // so (`A3 93 70 00 14 00 01 00`) beside its comment document.
                AttributeValue::Blob { bytes, .. } if bytes.as_slice() == [0] => {}
                AttributeValue::Blob { bytes, .. } if known_document || is_compressed(bytes) => {
                    documents.push(Document {
                        attribute_id: attribute.id,
                        key: None,
                        payload: bytes,
                    });
                }
                AttributeValue::BlobArray(entries) => {
                    for entry in entries {
                        let document_key = entry.key < (1u64 << 32);
                        if (known_document && document_key) || is_compressed(&entry.bytes) {
                            documents.push(Document {
                                attribute_id: attribute.id,
                                key: Some(entry.key),
                                payload: &entry.bytes,
                            });
                        }
                    }
                }
                _ if known_document => {
                    documents.push(Document {
                        attribute_id: attribute.id,
                        key: None,
                        payload: &[],
                    });
                }
                _ => {}
            }
        }
        documents
    }
}

fn is_document_attribute(id: u16) -> bool {
    matches!(
        id,
        0x9311 | 0x9365 | 0x9370 | 0x9372 | 0x9417 | 0x9418 | 0x9419
    )
}

/// One compressed document inside an object.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Document<'a> {
    pub attribute_id: u16,
    /// Array key (`None` for a single blob).
    pub key: Option<u64>,
    /// The complete wrapper bytes (`98 00 00 02` followed by the zlib stream).
    pub payload: &'a [u8],
}

impl Document<'_> {
    /// A short label for errors and file names.
    pub fn label(&self) -> String {
        match self.key {
            Some(key) => format!("attribute {:#06x} key {key}", self.attribute_id),
            None => format!("attribute {:#06x}", self.attribute_id),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OmsFile {
    pub objects: Vec<OmsObject>,
    /// Top-level paired sub-objects, if a file has them outside an object.
    pub sub_objects: Vec<SubObject>,
}

impl OmsFile {
    /// Parse the whole file strictly by its framing.
    pub fn parse(bytes: &[u8]) -> Result<Self, OmsError> {
        parse_file(bytes)
    }

    /// Parse a metadata file strictly. Kept as a named entry for callers that
    /// read `0/` files; it uses the same framing as [`Self::parse`].
    pub fn parse_metadata(bytes: &[u8]) -> Result<Self, OmsError> {
        parse_file(bytes)
    }

    pub fn object(&self, id: &[u8; 4]) -> Option<&OmsObject> {
        self.objects.iter().find(|object| &object.id == id)
    }
}

fn parse_file(bytes: &[u8]) -> Result<OmsFile, OmsError> {
    let mut objects = Vec::new();
    let mut sub_objects = Vec::new();
    let mut pos = 0usize;
    while pos < bytes.len() {
        match bytes[pos] {
            FOOTER => {
                if bytes.len() - pos != FOOTER_LENGTH || bytes.get(pos + 1) != Some(&0x20) {
                    return Err(OmsError::BadFooter { offset: pos });
                }
                pos = bytes.len();
                break;
            }
            OBJECT => {
                let (object, next) = parse_object(bytes, pos)?;
                objects.push(object);
                pos = next;
            }
            SUB_OBJECT_START => {
                let (sub_object, next) = parse_sub_object(bytes, pos)?;
                sub_objects.push(sub_object);
                pos = next;
            }
            found => {
                return Err(OmsError::UnexpectedByte {
                    offset: pos,
                    expected: "an object (0xA6), paired sub-object (0xA1) or footer (0xAF)",
                    found,
                });
            }
        }
    }
    if pos != bytes.len() {
        return Err(OmsError::BadFooter { offset: pos });
    }
    Ok(OmsFile {
        objects,
        sub_objects,
    })
}

fn parse_object(bytes: &[u8], start: usize) -> Result<(OmsObject, usize), OmsError> {
    let header_end = start + 6;
    if header_end > bytes.len() {
        return Err(OmsError::Truncated {
            offset: start,
            what: "object header",
        });
    }
    let id = [
        bytes[start + 1],
        bytes[start + 2],
        bytes[start + 3],
        bytes[start + 4],
    ];
    let flags = bytes[start + 5];
    let mut parsed = parse_attributes(bytes, header_end)?;
    if parsed.next < bytes.len() && bytes[parsed.next] == 0 {
        parsed.next += 1;
    }
    let mut sub_objects = Vec::new();
    while parsed.next < bytes.len() && bytes[parsed.next] == SUB_OBJECT_START {
        let (sub_object, next) = parse_sub_object(bytes, parsed.next)?;
        sub_objects.push(sub_object);
        parsed.next = next;
    }
    Ok((
        OmsObject {
            id,
            flags,
            attributes: parsed.attributes,
            links: parsed.links,
            sub_objects,
        },
        parsed.next,
    ))
}

fn parse_sub_object(bytes: &[u8], start: usize) -> Result<(SubObject, usize), OmsError> {
    if start + 9 > bytes.len() {
        return Err(OmsError::Truncated {
            offset: start,
            what: "paired sub-object header",
        });
    }
    if bytes[start] != SUB_OBJECT_START {
        return Err(OmsError::UnexpectedByte {
            offset: start,
            expected: "a paired sub-object (0xA1)",
            found: bytes[start],
        });
    }
    let tag = u16::from_be_bytes([bytes[start + 1], bytes[start + 2]]);
    let id = [
        bytes[start + 3],
        bytes[start + 4],
        bytes[start + 5],
        bytes[start + 6],
    ];
    let flags = bytes[start + 7];
    let mut parsed = parse_attributes(bytes, start + 9)?;
    if parsed.next < bytes.len() && bytes[parsed.next] == 0 {
        parsed.next += 1;
    }
    if parsed.next >= bytes.len() {
        return Err(OmsError::Truncated {
            offset: parsed.next,
            what: "paired sub-object end (0xA2)",
        });
    }
    if bytes[parsed.next] != SUB_OBJECT_END {
        return Err(OmsError::UnexpectedByte {
            offset: parsed.next,
            expected: "a paired sub-object end (0xA2)",
            found: bytes[parsed.next],
        });
    }
    Ok((
        SubObject {
            tag,
            id,
            flags,
            attributes: parsed.attributes,
            links: parsed.links,
        },
        parsed.next + 1,
    ))
}

struct ParsedAttributes {
    attributes: Vec<Attribute>,
    links: Vec<[u8; 7]>,
    next: usize,
}

fn parse_attributes(bytes: &[u8], mut pos: usize) -> Result<ParsedAttributes, OmsError> {
    let mut attributes = Vec::new();
    let mut links = Vec::new();
    while pos < bytes.len() {
        match bytes[pos] {
            ATTRIBUTE => {
                let attr_start = pos;
                if pos + 5 > bytes.len() {
                    return Err(OmsError::Truncated {
                        offset: pos,
                        what: "attribute header",
                    });
                }
                let id = u16::from_be_bytes([bytes[pos + 1], bytes[pos + 2]]);
                let flags = bytes[pos + 3];
                let type_code = bytes[pos + 4];
                pos += 5;
                let value = parse_value(bytes, &mut pos, id, flags, type_code, attr_start, 0)?;
                attributes.push(Attribute { id, flags, value });
            }
            LINK => {
                if pos + 7 > bytes.len() {
                    return Err(OmsError::Truncated {
                        offset: pos,
                        what: "link record",
                    });
                }
                let mut link = [0u8; 7];
                link.copy_from_slice(&bytes[pos..pos + 7]);
                links.push(link);
                pos += 7;
            }
            _ => break,
        }
    }
    Ok(ParsedAttributes {
        attributes,
        links,
        next: pos,
    })
}

fn parse_value(
    bytes: &[u8],
    pos: &mut usize,
    attr_id: u16,
    flags: u8,
    type_code: u8,
    attr_start: usize,
    depth: usize,
) -> Result<AttributeValue, OmsError> {
    if depth > MAX_NESTING {
        return Err(OmsError::TooDeep { offset: attr_start });
    }
    match (flags, type_code) {
        (0, 0x01) => {
            let value = *bytes.get(*pos).ok_or(OmsError::Truncated {
                offset: *pos,
                what: "boolean value",
            })?;
            *pos += 1;
            Ok(AttributeValue::Bool(value != 0))
        }
        (0, 0x02 | 0x08 | 0x0A) => Ok(AttributeValue::Fixed {
            type_code,
            bytes: take(bytes, pos, 1, "1-byte value")?.to_vec(),
        }),
        (0, 0x03 | 0x0B) => {
            let pair = take(bytes, pos, 2, "16-bit value")?;
            Ok(AttributeValue::U16(u16::from_be_bytes([pair[0], pair[1]])))
        }
        (0, 0x04) => {
            let value = read_vlq(bytes, pos, 5)?;
            Ok(AttributeValue::VarInt(value))
        }
        (0, 0x05) => {
            let value = read_vlq(bytes, pos, 9)?;
            Ok(AttributeValue::VarInt(value))
        }
        (0, 0x0C | 0x12) => {
            let quad = take(bytes, pos, 4, "4-byte value")?;
            Ok(AttributeValue::U32(u32::from_be_bytes([
                quad[0], quad[1], quad[2], quad[3],
            ])))
        }
        (0, 0x10) => {
            let oct = take(bytes, pos, 8, "8-byte value")?;
            Ok(AttributeValue::U64(u64::from_be_bytes([
                oct[0], oct[1], oct[2], oct[3], oct[4], oct[5], oct[6], oct[7],
            ])))
        }
        (0, 0x11) => {
            let value = read_vlq(bytes, pos, 5)?;
            Ok(AttributeValue::VarInt(value))
        }
        (0, 0x14) => {
            let (subtype, data) = parse_blob(bytes, pos)?;
            Ok(AttributeValue::Blob {
                subtype,
                bytes: data,
            })
        }
        (0, 0x15) => Ok(AttributeValue::Text(parse_text(bytes, pos, attr_start)?)),
        (0, 0x17) => parse_struct(bytes, pos, attr_id, depth),
        (0x10, 0x01 | 0x02 | 0x06 | 0x08 | 0x0A) => parse_fixed_array(bytes, pos, type_code, 1),
        (0x10, 0x03 | 0x0B) => parse_fixed_array(bytes, pos, type_code, 2),
        (0x10, 0x0C | 0x12) => parse_fixed_array(bytes, pos, type_code, 4),
        (0x10, 0x10) => parse_fixed_array(bytes, pos, type_code, 8),
        (0x40, 0x14) => {
            let mut entries = Vec::new();
            loop {
                let first = *bytes.get(*pos).ok_or(OmsError::Truncated {
                    offset: *pos,
                    what: "blob array terminator",
                })?;
                if first == 0 {
                    *pos += 1;
                    break;
                }
                let key = read_vlq(bytes, pos, 5)?;
                let (subtype, data) = parse_blob(bytes, pos)?;
                entries.push(BlobEntry {
                    key,
                    subtype,
                    bytes: data,
                });
            }
            Ok(AttributeValue::BlobArray(entries))
        }
        (0x40, 0x15) => {
            let mut entries = Vec::new();
            loop {
                let first = *bytes.get(*pos).ok_or(OmsError::Truncated {
                    offset: *pos,
                    what: "text array terminator",
                })?;
                if first == 0 {
                    *pos += 1;
                    break;
                }
                let key = read_vlq(bytes, pos, 5)?;
                let text = parse_text(bytes, pos, attr_start)?;
                entries.push((key, text));
            }
            Ok(AttributeValue::TextArray(entries))
        }
        (0x40, _) => {
            let mut entries = Vec::new();
            loop {
                let first = *bytes.get(*pos).ok_or(OmsError::Truncated {
                    offset: *pos,
                    what: "keyed array terminator",
                })?;
                if first == 0 {
                    *pos += 1;
                    break;
                }
                let key = read_vlq(bytes, pos, 5)?;
                let value_start = *pos;
                let value = parse_value(bytes, pos, attr_id, 0, type_code, value_start, depth)?;
                entries.push((key, value));
            }
            Ok(AttributeValue::KeyedArray(entries))
        }
        _ => Err(OmsError::UnsupportedAttribute {
            offset: attr_start,
            id: attr_id,
            flags,
            type_code,
        }),
    }
}

fn parse_fixed_array(
    bytes: &[u8],
    pos: &mut usize,
    type_code: u8,
    element_bytes: usize,
) -> Result<AttributeValue, OmsError> {
    let count = read_vlq(bytes, pos, 5)?;
    let count = usize::try_from(count).map_err(|_| OmsError::Truncated {
        offset: *pos,
        what: "fixed array count",
    })?;
    let len = count
        .checked_mul(element_bytes)
        .ok_or(OmsError::Truncated {
            offset: *pos,
            what: "fixed array length",
        })?;
    let data = take(bytes, pos, len, "fixed array")?.to_vec();
    Ok(AttributeValue::Fixed {
        type_code,
        bytes: data,
    })
}

fn parse_struct(
    bytes: &[u8],
    pos: &mut usize,
    attr_id: u16,
    depth: usize,
) -> Result<AttributeValue, OmsError> {
    let prefix_start = *pos;
    let prefix = take(bytes, pos, 2, "0x17 struct prefix")?;
    if prefix != [0, 0] {
        let found = if prefix[0] != 0 { prefix[0] } else { prefix[1] };
        return Err(OmsError::UnexpectedByte {
            offset: prefix_start,
            expected: "0x17 struct prefix 00 00",
            found,
        });
    }
    let class = take(bytes, pos, 2, "0x17 struct class")?;
    let class_id = u16::from_be_bytes([class[0], class[1]]);
    let mut fields = Vec::new();
    loop {
        let field_start = *pos;
        let first = *bytes.get(*pos).ok_or(OmsError::Truncated {
            offset: field_start,
            what: "0x17 struct terminator",
        })?;
        if first == 0 {
            *pos += 1;
            break;
        }
        let tag = read_vlq(bytes, pos, 4)?;
        let flags = *bytes.get(*pos).ok_or(OmsError::Truncated {
            offset: *pos,
            what: "0x17 field flags",
        })?;
        *pos += 1;
        let type_code = *bytes.get(*pos).ok_or(OmsError::Truncated {
            offset: *pos,
            what: "0x17 field type",
        })?;
        *pos += 1;
        let value = parse_value(
            bytes,
            pos,
            attr_id,
            flags,
            type_code,
            field_start,
            depth + 1,
        )?;
        fields.push(StructField {
            tag,
            flags,
            type_code,
            value,
        });
    }
    Ok(AttributeValue::Struct(StructValue { class_id, fields }))
}

fn parse_blob(bytes: &[u8], pos: &mut usize) -> Result<(u8, Vec<u8>), OmsError> {
    let subtype = *bytes.get(*pos).ok_or(OmsError::Truncated {
        offset: *pos,
        what: "blob subtype",
    })?;
    *pos += 1;
    let len = read_len(bytes, pos)?;
    let data = take(bytes, pos, len, "blob payload")?.to_vec();
    Ok((subtype, data))
}

fn parse_text(bytes: &[u8], pos: &mut usize, attr_start: usize) -> Result<String, OmsError> {
    let len = read_len(bytes, pos)?;
    let data = take(bytes, pos, len, "text")?;
    std::str::from_utf8(data)
        .map(str::to_owned)
        .map_err(|_| OmsError::InvalidUtf8 { offset: attr_start })
}

fn take<'a>(
    bytes: &'a [u8],
    pos: &mut usize,
    len: usize,
    what: &'static str,
) -> Result<&'a [u8], OmsError> {
    let end = pos
        .checked_add(len)
        .ok_or(OmsError::Truncated { offset: *pos, what })?;
    if end > bytes.len() {
        return Err(OmsError::Truncated { offset: *pos, what });
    }
    let slice = &bytes[*pos..end];
    *pos = end;
    Ok(slice)
}

fn read_len(bytes: &[u8], pos: &mut usize) -> Result<usize, OmsError> {
    let value = read_vlq(bytes, pos, 5)?;
    usize::try_from(value).map_err(|_| OmsError::Truncated {
        offset: *pos,
        what: "length",
    })
}

fn read_vlq(bytes: &[u8], pos: &mut usize, max_bytes: usize) -> Result<u64, OmsError> {
    let start = *pos;
    let mut value = 0u64;
    for k in 0..max_bytes {
        let byte = *bytes.get(*pos).ok_or(OmsError::Truncated {
            offset: start,
            what: "variable-length integer",
        })?;
        *pos += 1;
        if k == max_bytes - 1 {
            return Ok((value << 8) | u64::from(byte));
        }
        value = (value << 7) | u64::from(byte & 0x7f);
        if byte & 0x80 == 0 {
            return Ok(value);
        }
    }
    Err(OmsError::VarIntTooLong { offset: start })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn attr(id: u16, flags: u8, type_code: u8, payload: &[u8]) -> Vec<u8> {
        let mut out = vec![ATTRIBUTE];
        out.extend_from_slice(&id.to_be_bytes());
        out.push(flags);
        out.push(type_code);
        out.extend_from_slice(payload);
        out
    }

    fn object(id: [u8; 4], flags: u8, attrs: &[u8]) -> Vec<u8> {
        let mut out = vec![OBJECT];
        out.extend_from_slice(&id);
        out.push(flags);
        out.extend_from_slice(attrs);
        out
    }

    fn footer() -> Vec<u8> {
        let mut out = vec![FOOTER, 0x20];
        out.extend_from_slice(&[0x5a; 32]);
        out
    }

    #[test]
    fn an_invented_file_parses_all_known_value_types() {
        let mut attrs = Vec::new();
        attrs.extend(attr(0x8169, 0, 0x15, &[3, b'F', b'C', b'1']));
        attrs.extend(attr(0x9359, 0, 0x03, &[0, 7]));
        attrs.extend(attr(0x935b, 0, 0x03, &[0, 4]));
        attrs.extend(attr(0x0001, 0, 0x04, &[0x81, 0x00]));
        attrs.extend(attr(
            0x0002,
            0,
            0x05,
            &[0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x01],
        ));
        attrs.extend(attr(0x0003, 0, 0x01, &[1]));
        attrs.extend(attr(0x0004, 0, 0x14, &[0, 2, 0xaa, 0xbb]));
        attrs.extend(attr(0x0005, 0x40, 0x15, &[1, 2, b'h', b'i', 0]));
        attrs.extend(attr(0x0006, 0, 0x0c, &[1, 2, 3, 4]));
        attrs.extend(attr(0x0007, 0, 0x10, &[1, 2, 3, 4, 5, 6, 7, 8]));
        let mut bytes = object([1, 2, 3, 4], 0x20, &attrs);
        bytes.extend(footer());
        let file = OmsFile::parse(&bytes).unwrap();
        assert_eq!(file.objects.len(), 1);
        let o = &file.objects[0];
        assert_eq!(o.text(0x8169), Some("FC1"));
        assert_eq!(o.u16(0x9359), Some(7));
        assert_eq!(
            o.attribute(0x0004).unwrap().value,
            AttributeValue::Blob {
                subtype: 0,
                bytes: vec![0xaa, 0xbb]
            }
        );
        assert_eq!(
            o.attribute(0x0005).unwrap().value,
            AttributeValue::TextArray(vec![(1, "hi".into())])
        );
        assert_eq!(
            o.attribute(0x0001).unwrap().value,
            AttributeValue::VarInt(128)
        );
        assert_eq!(
            o.attribute(0x0006).unwrap().value,
            AttributeValue::U32(0x01020304)
        );
        assert_eq!(
            o.attribute(0x0007).unwrap().value,
            AttributeValue::U64(0x0102030405060708)
        );
    }

    #[test]
    fn a_truncated_object_is_an_error() {
        let bytes = vec![OBJECT, 1, 2];
        assert!(matches!(
            OmsFile::parse(&bytes),
            Err(OmsError::Truncated { .. })
        ));
    }

    #[test]
    fn a_bad_footer_is_an_error() {
        let mut bytes = object([1, 2, 3, 4], 0x20, &[]);
        bytes.extend_from_slice(&[FOOTER, 0x20, 0]);
        assert_eq!(
            OmsFile::parse(&bytes),
            Err(OmsError::BadFooter { offset: 6 })
        );
    }

    #[test]
    fn an_unknown_attribute_is_a_typed_error_in_every_mode() {
        let mut bytes = object([1, 2, 3, 4], 0x20, &attr(0x935c, 0, 0x77, &[0; 4]));
        bytes.extend(footer());
        let error = OmsFile::parse_metadata(&bytes).unwrap_err();
        assert_eq!(
            error,
            OmsError::UnsupportedAttribute {
                offset: 6,
                id: 0x935c,
                flags: 0,
                type_code: 0x77,
            }
        );
        assert!(error.to_string().contains("935c"));
        assert!(error.to_string().contains("offset 0x6"));
    }

    #[test]
    fn a_0x17_struct_parses_fields_and_arrays_without_header_search() {
        let mut payload = vec![0, 0, 0x12, 0x34];
        payload.extend_from_slice(&[0x81, 0x00, 0, 0x03, 0x00, 0x2a]);
        payload.extend_from_slice(&[0x02, 0, 0x01, 1]);
        payload.extend_from_slice(&[0x03, 0x10, 0x03, 2, 0, 0x44, 0, 0x55]);
        payload.extend_from_slice(&[0x04, 0x40, 0x15, 1, 1, b'a', 0]);
        payload.push(0);
        let mut bytes = object([1, 2, 3, 4], 0x20, &attr(0x935c, 0, 0x17, &payload));
        bytes.extend(footer());
        let file = OmsFile::parse_metadata(&bytes).unwrap();
        let value = &file.objects[0].attribute(0x935c).unwrap().value;
        let AttributeValue::Struct(structure) = value else {
            panic!("not a struct");
        };
        assert_eq!(structure.class_id, 0x1234);
        assert_eq!(structure.fields.len(), 4);
        assert_eq!(structure.fields[0].tag, 0x80);
        assert_eq!(structure.fields[0].value, AttributeValue::U16(42));
        assert_eq!(structure.fields[1].value, AttributeValue::Bool(true));
        assert_eq!(
            structure.fields[2].value,
            AttributeValue::Fixed {
                type_code: 0x03,
                bytes: vec![0, 0x44, 0, 0x55]
            }
        );
        assert_eq!(
            structure.fields[3].value,
            AttributeValue::TextArray(vec![(1, "a".into())])
        );
    }

    #[test]
    fn a_0x17_struct_can_contain_keyed_structs_and_a_bad_type_names_the_offset() {
        let mut inner = vec![0, 0, 0, 1, 0x05, 0, 0x04, 0x07, 0];
        inner.push(0);
        let mut payload = vec![0, 0, 0, 2, 0x01, 0x40, 0x17];
        payload.push(3);
        payload.extend_from_slice(&inner);
        payload.push(0);
        let mut bytes = object([1, 2, 3, 4], 0x20, &attr(0x935c, 0, 0x17, &payload));
        bytes.extend(footer());
        let file = OmsFile::parse(&bytes).unwrap();
        let AttributeValue::Struct(structure) = &file.objects[0].attributes[0].value else {
            panic!("not a struct");
        };
        let AttributeValue::KeyedArray(entries) = &structure.fields[0].value else {
            panic!("not a keyed array");
        };
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].0, 3);
        assert!(matches!(entries[0].1, AttributeValue::Struct(_)));

        let mut bad = object(
            [1, 2, 3, 4],
            0x20,
            &attr(0x935c, 0, 0x17, &[0, 0, 0, 1, 0x05, 0x33, 0x77, 0]),
        );
        bad.extend(footer());
        assert_eq!(
            OmsFile::parse(&bad),
            Err(OmsError::UnsupportedAttribute {
                offset: 15,
                id: 0x935c,
                flags: 0x33,
                type_code: 0x77,
            })
        );
    }

    #[test]
    fn link_records_and_paired_sub_objects_parse_by_their_framing() {
        let mut attrs = attr(0x8169, 0, 0x15, &[3, b'F', b'B', b'2']);
        attrs.extend_from_slice(&[LINK, 1, 2, 3, 4, 0, 9]);
        let mut sub = vec![SUB_OBJECT_START, 0x1e, 0xae, 0, 0, 0, 5, 0x20, 0];
        sub.extend(attr(0x8169, 0, 0x15, &[3, b's', b'u', b'b']));
        sub.extend_from_slice(&[SUB_OBJECT_END]);
        let mut bytes = object([1, 2, 3, 4], 0x20, &attrs);
        bytes.extend_from_slice(&sub);
        bytes.extend(object([5, 6, 7, 8], 0x20, &[]));
        bytes.extend(footer());
        let file = OmsFile::parse_metadata(&bytes).unwrap();
        assert_eq!(file.objects.len(), 2);
        assert_eq!(file.objects[0].links, vec![[LINK, 1, 2, 3, 4, 0, 9]]);
        assert_eq!(file.objects[0].sub_objects.len(), 1);
        assert_eq!(file.objects[0].sub_objects[0].tag, 0x1eae);
        assert_eq!(file.objects[0].sub_objects[0].id, [0, 0, 0, 5]);
        assert_eq!(file.objects[0].sub_objects[0].flags, 0x20);
        assert_eq!(file.objects[0].sub_objects[0].attributes.len(), 1);
    }

    #[test]
    fn unexpected_byte_is_an_error() {
        assert!(matches!(
            OmsFile::parse(&[0x00, 0x01]),
            Err(OmsError::UnexpectedByte { .. })
        ));
    }

    #[test]
    fn a_truncated_variable_length_integer_is_an_error() {
        let bytes = object([1, 2, 3, 4], 0x20, &attr(1, 0, 0x04, &[0x80; 3]));
        assert!(matches!(
            OmsFile::parse(&bytes),
            Err(OmsError::Truncated { .. })
        ));
        let mut five = object(
            [1, 2, 3, 4],
            0x20,
            &attr(1, 0, 0x04, &[0x80, 0x80, 0x80, 0x80, 0x80]),
        );
        five.extend(footer());
        let file = OmsFile::parse(&five).unwrap();
        assert_eq!(
            file.objects[0].attribute(1).unwrap().value,
            AttributeValue::VarInt(0x80)
        );
    }

    #[test]
    fn invalid_utf8_in_text_is_an_error() {
        let mut bytes = object([1, 2, 3, 4], 0x20, &attr(0x8169, 0, 0x15, &[1, 0xff]));
        bytes.extend(footer());
        assert!(matches!(
            OmsFile::parse(&bytes),
            Err(OmsError::InvalidUtf8 { .. })
        ));
    }

    #[test]
    fn one_zero_byte_is_no_document_but_other_plain_bytes_are_a_broken_one() {
        let mut attrs = attr(0x9370, 0, 0x14, &[0, 1, 0]);
        attrs.extend(attr(0x9372, 0, 0x14, &[0, 2, 1, 2]));
        let mut bytes = object([0, 0, 0, 0x53], 0, &attrs);
        bytes.extend(footer());
        let file = OmsFile::parse(&bytes).unwrap();
        let ids: Vec<u16> = file.objects[0]
            .documents()
            .iter()
            .map(|document| document.attribute_id)
            .collect();
        assert_eq!(ids, [0x9372]);
    }

    #[test]
    fn documents_are_only_the_compressed_payloads() {
        let wrapped = [0x98, 0, 0, 2, 0x78, 0x7d, 0, 0, 0, 0];
        let mut attrs = Vec::new();
        attrs.extend(attr(
            0x9311,
            0,
            0x14,
            &[
                0, 10, wrapped[0], wrapped[1], wrapped[2], wrapped[3], wrapped[4], wrapped[5],
                wrapped[6], wrapped[7], wrapped[8], wrapped[9],
            ],
        ));
        attrs.extend(attr(
            0x9365,
            0x40,
            0x14,
            &[
                2, 0, 10, wrapped[0], wrapped[1], wrapped[2], wrapped[3], wrapped[4], wrapped[5],
                wrapped[6], wrapped[7], wrapped[8], wrapped[9], 0,
            ],
        ));
        let mut bytes = object([9, 9, 9, 9], 0, &attrs);
        bytes.extend(footer());
        let file = OmsFile::parse(&bytes).unwrap();
        let docs = file.objects[0].documents();
        assert_eq!(docs.len(), 2);
        assert_eq!(docs[0].attribute_id, 0x9311);
        assert_eq!(docs[0].key, None);
        assert_eq!(docs[1].attribute_id, 0x9365);
        assert_eq!(docs[1].key, Some(2));
    }
}
