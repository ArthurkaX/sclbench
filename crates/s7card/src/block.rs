//! Block metadata, body objects and joining them by their four-byte id.

use crate::oms::{AttributeValue, Document, OmsError, OmsFile, OmsObject};
use crate::zlib::{self, Dictionaries, ZlibError};
use std::collections::BTreeMap;
use std::fmt;

/// Block kind selected by the class folder in OMSSTORE.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum BlockKind {
    Udt,
    Db,
    Fb,
    Fc,
    Ob,
}

impl BlockKind {
    pub fn from_class_folder(folder: &str) -> Option<Self> {
        match folder {
            "000009FA" => Some(Self::Udt),
            "00000A0E" => Some(Self::Db),
            "00000A12" => Some(Self::Fb),
            "00000A13" => Some(Self::Fc),
            "00000A32" => Some(Self::Ob),
            _ => None,
        }
    }

    pub fn class_folder(self) -> &'static str {
        match self {
            Self::Udt => "000009FA",
            Self::Db => "00000A0E",
            Self::Fb => "00000A12",
            Self::Fc => "00000A13",
            Self::Ob => "00000A32",
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Udt => "UDT",
            Self::Db => "DB",
            Self::Fb => "FB",
            Self::Fc => "FC",
            Self::Ob => "OB",
        }
    }

    pub const ALL: [Self; 5] = [Self::Udt, Self::Db, Self::Fb, Self::Fc, Self::Ob];
}

impl fmt::Display for BlockKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The block language stored in metadata attribute `0x935B`, else the kind's own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Language {
    Stl,
    Scl,
    LadClassic,
    Db,
    Udt,
    MotionDb,
    Unknown(u16),
}

impl Language {
    fn from_code(kind: BlockKind, code: Option<u16>) -> Self {
        match code {
            Some(1) => Self::Stl,
            Some(2) => Self::LadClassic,
            Some(4) => Self::Scl,
            Some(5) => Self::Db,
            Some(201) => Self::MotionDb,
            Some(other) => Self::Unknown(other),
            None => match kind {
                BlockKind::Db => Self::Db,
                BlockKind::Udt => Self::Udt,
                _ => Self::Unknown(0),
            },
        }
    }

    pub fn as_str(self) -> String {
        match self {
            Self::Stl => "STL".into(),
            Self::Scl => "SCL".into(),
            Self::LadClassic => "LAD_CLASSIC".into(),
            Self::Db => "DB".into(),
            Self::Udt => "UDT".into(),
            Self::MotionDb => "Motion_DB".into(),
            Self::Unknown(code) => format!("UNKNOWN({code})"),
        }
    }
}

impl fmt::Display for Language {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.as_str())
    }
}

/// One object from a metadata (`0/`) file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MetadataBlock {
    pub id: [u8; 4],
    pub kind: BlockKind,
    pub header_flags: u8,
    pub name: String,
    pub number: u32,
    pub language: Language,
    pub attributes: Vec<crate::oms::Attribute>,
    pub links: Vec<[u8; 7]>,
    pub sub_objects: Vec<crate::oms::SubObject>,
}

impl MetadataBlock {
    /// Whether TIA writes `NON_RETAIN` for this DB. Attribute `0x9C16` is false on exactly those DBs of
    /// two cards that TIA's own export of the same projects marks so (68 DBs compared).
    pub fn non_retain(&self) -> bool {
        self.kind == BlockKind::Db
            && self.attributes.iter().any(|attribute| {
                attribute.id == 0x9C16 && attribute.value == AttributeValue::Bool(false)
            })
    }
}

/// Parse the metadata files of one class folder and take block name, number,
/// language and flags from each object. Files are concatenated logically; the
/// bodies are joined later by id, never by file or object order.
pub fn parse_metadata_files(
    kind: BlockKind,
    files: &[Vec<u8>],
) -> Result<Vec<MetadataBlock>, OmsError> {
    let mut blocks = Vec::new();
    let mut seen = BTreeMap::new();
    for bytes in files {
        let file = OmsFile::parse_metadata(bytes)?;
        for object in file.objects {
            if seen.insert(object.id, ()).is_some() {
                return Err(OmsError::DuplicateObjectId { id: object.id });
            }
            let name = match object.attribute(0x8169).map(|a| &a.value) {
                Some(AttributeValue::Text(text)) => text.clone(),
                Some(_) => {
                    return Err(OmsError::UnexpectedAttributeValue {
                        object: object.id,
                        id: 0x8169,
                        expected: "text",
                    });
                }
                None => {
                    return Err(OmsError::MissingAttribute {
                        object: object.id,
                        id: 0x8169,
                    });
                }
            };
            let number = match object.attribute(0x9359).map(|a| &a.value) {
                Some(AttributeValue::U16(value)) => u32::from(*value),
                Some(_) => {
                    return Err(OmsError::UnexpectedAttributeValue {
                        object: object.id,
                        id: 0x9359,
                        expected: "a 16-bit number",
                    });
                }
                None => u32::from(u16::from_be_bytes([object.id[2], object.id[3]])),
            };
            let code = match object.attribute(0x935B).map(|a| &a.value) {
                Some(AttributeValue::U16(value)) => Some(*value),
                _ => None,
            };
            blocks.push(MetadataBlock {
                id: object.id,
                kind,
                header_flags: object.flags,
                name,
                number,
                language: Language::from_code(kind, code),
                attributes: object.attributes,
                links: object.links,
                sub_objects: object.sub_objects,
            });
        }
    }
    Ok(blocks)
}

/// Parse body (`1/`) files of one class folder into their objects.
pub fn parse_body_files(files: &[Vec<u8>]) -> Result<Vec<OmsObject>, OmsError> {
    let mut objects = Vec::new();
    let mut seen = BTreeMap::new();
    for bytes in files {
        let file = OmsFile::parse(bytes)?;
        for object in file.objects {
            if seen.insert(object.id, ()).is_some() {
                return Err(OmsError::DuplicateObjectId { id: object.id });
            }
            objects.push(object);
        }
    }
    Ok(objects)
}

/// A metadata object joined to its body object by the four-byte id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    pub meta: MetadataBlock,
    pub body: OmsObject,
}

impl Block {
    pub fn id(&self) -> [u8; 4] {
        self.meta.id
    }

    pub fn documents(&self) -> Vec<Document<'_>> {
        self.body.documents()
    }

    pub fn network_count(&self) -> usize {
        self.body
            .documents()
            .iter()
            .filter(|document| document.attribute_id == 0x9365)
            .count()
    }

    /// Decompress one document, naming this block and the document on failure.
    pub fn decompress(
        &self,
        document: &Document<'_>,
        dictionaries: &Dictionaries,
    ) -> Result<Vec<u8>, DocumentError> {
        self.decompress_with_limit(document, dictionaries, dictionaries.limit())
    }

    pub fn decompress_with_limit(
        &self,
        document: &Document<'_>,
        dictionaries: &Dictionaries,
        limit: usize,
    ) -> Result<Vec<u8>, DocumentError> {
        zlib::decompress_with_limit(document.payload, dictionaries, limit).map_err(|error| {
            DocumentError {
                block: self.label(),
                document: document.label(),
                error,
            }
        })
    }

    pub fn label(&self) -> String {
        format!("{} {} {}", self.meta.kind, self.meta.number, self.meta.name)
    }
}

/// A decompression error with the block and document that caused it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocumentError {
    pub block: String,
    pub document: String,
    pub error: ZlibError,
}

impl fmt::Display for DocumentError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}: {}", self.block, self.document, self.error)
    }
}

impl std::error::Error for DocumentError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.error)
    }
}

/// Join metadata and body objects of one block kind by their id. Both sides
/// must hold exactly the same ids.
pub fn join_blocks(
    metadata: &[MetadataBlock],
    bodies: &[OmsObject],
) -> Result<Vec<Block>, OmsError> {
    let mut by_id = BTreeMap::new();
    for body in bodies {
        if by_id.insert(body.id, body.clone()).is_some() {
            return Err(OmsError::DuplicateObjectId { id: body.id });
        }
    }
    let mut joined = Vec::with_capacity(metadata.len());
    let mut used = BTreeMap::new();
    for meta in metadata {
        let body = by_id
            .remove(&meta.id)
            .ok_or(OmsError::OrphanMetadata { id: meta.id })?;
        used.insert(meta.id, ());
        joined.push(Block {
            meta: meta.clone(),
            body,
        });
    }
    if let Some(id) = by_id.keys().next().copied() {
        return Err(OmsError::OrphanBody { id });
    }
    Ok(joined)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::oms::Attribute;
    use crate::zlib::adler32;

    fn metadata_object(
        id: [u8; 4],
        flags: u8,
        name: &str,
        number: Option<u16>,
        lang: Option<u16>,
    ) -> Vec<u8> {
        let mut attrs = Vec::new();
        attrs.push(0xA3);
        attrs.extend_from_slice(&0x8169u16.to_be_bytes());
        attrs.extend_from_slice(&[0, 0x15, name.len() as u8]);
        attrs.extend_from_slice(name.as_bytes());
        if let Some(number) = number {
            attrs.push(0xA3);
            attrs.extend_from_slice(&0x9359u16.to_be_bytes());
            attrs.extend_from_slice(&[0, 0x03]);
            attrs.extend_from_slice(&number.to_be_bytes());
        }
        if let Some(lang) = lang {
            attrs.push(0xA3);
            attrs.extend_from_slice(&0x935Bu16.to_be_bytes());
            attrs.extend_from_slice(&[0, 0x03]);
            attrs.extend_from_slice(&lang.to_be_bytes());
        }
        object(id, flags, &attrs)
    }

    fn object(id: [u8; 4], flags: u8, attrs: &[u8]) -> Vec<u8> {
        let mut out = vec![0xA6];
        out.extend_from_slice(&id);
        out.push(flags);
        out.extend_from_slice(attrs);
        out
    }

    fn footer() -> Vec<u8> {
        let mut out = vec![0xAF, 0x20];
        out.extend_from_slice(&[0x33; 32]);
        out
    }

    fn body_object(id: [u8; 4], network_keys: &[u8]) -> Vec<u8> {
        let mut attrs = Vec::new();
        attrs.extend_from_slice(&[0xA3, 0x93, 0x65, 0x40, 0x14]);
        for &key in network_keys {
            attrs.extend_from_slice(&[key, 0]);
            let payload = [0x98, 0, 0, 2, 0x78, 0x7d, 0, 0, 0, 0, 0, 0, 0, 0];
            attrs.push(payload.len() as u8);
            attrs.extend_from_slice(&payload);
        }
        attrs.push(0);
        object(id, 0, &attrs)
    }

    #[test]
    fn metadata_and_bodies_join_by_id_not_by_order() {
        let meta_a = metadata_object([0, 0, 10, 1], 0x20, "A", Some(10), Some(4));
        let meta_b = metadata_object([0, 0, 10, 2], 0x20, "B", Some(2), Some(1));
        let mut meta_file = meta_a;
        meta_file.extend(meta_b);
        meta_file.extend(footer());
        let metas = parse_metadata_files(BlockKind::Fb, &[meta_file]).unwrap();
        let body_b = body_object([0, 0, 10, 2], &[1]);
        let body_a = body_object([0, 0, 10, 1], &[2, 3]);
        // body file order is the reverse of metadata order
        let mut bodies = body_b;
        bodies.extend(body_a);
        bodies.extend(footer());
        let parsed = parse_body_files(&[bodies]).unwrap();
        let joined = join_blocks(&metas, &parsed).unwrap();
        assert_eq!(joined.len(), 2);
        assert_eq!(joined[0].meta.number, 10);
        assert_eq!(joined[0].meta.name, "A");
        assert_eq!(joined[0].network_count(), 2);
        assert_eq!(joined[1].meta.name, "B");
        assert_eq!(joined[1].network_count(), 1);
        assert_eq!(joined[0].meta.language, Language::Scl);
        assert_eq!(joined[1].meta.language, Language::Stl);
    }

    #[test]
    fn metadata_and_body_ids_must_match() {
        let meta = metadata_object([0, 0, 10, 1], 0x20, "A", Some(10), Some(4));
        let mut m = meta;
        m.extend(footer());
        let metas = parse_metadata_files(BlockKind::Fb, &[m]).unwrap();
        let mut b = body_object([0, 0, 10, 2], &[]);
        b.extend(footer());
        let bodies = parse_body_files(&[b]).unwrap();
        assert_eq!(
            join_blocks(&metas, &bodies),
            Err(OmsError::OrphanMetadata { id: [0, 0, 10, 1] })
        );
    }

    #[test]
    fn missing_or_wrong_name_attributes_are_errors() {
        let mut no_name = vec![0xa6, 0, 0, 0, 1, 0x20];
        no_name.extend(footer());
        assert!(matches!(
            parse_metadata_files(BlockKind::Fc, &[no_name]),
            Err(OmsError::MissingAttribute { id: 0x8169, .. })
        ));
        let mut wrong = vec![0xa6, 0, 0, 0, 1, 0x20];
        wrong.extend_from_slice(&[0xa3, 0x81, 0x69, 0x00, 0x03, 0, 1]);
        wrong.extend(footer());
        assert!(matches!(
            parse_metadata_files(BlockKind::Fc, &[wrong]),
            Err(OmsError::UnexpectedAttributeValue { id: 0x8169, .. })
        ));
    }

    #[test]
    fn duplicate_ids_and_an_orphan_body_are_errors() {
        let body = body_object([0, 0, 1, 1], &[]);
        let mut one = body.clone();
        one.extend(footer());
        let mut two = body.clone();
        two.extend(footer());
        assert_eq!(
            parse_body_files(&[one.clone(), two]),
            Err(OmsError::DuplicateObjectId { id: [0, 0, 1, 1] })
        );
        let meta = metadata_object([0, 0, 1, 2], 0x20, "Other", Some(2), Some(4));
        let mut m = meta;
        m.extend(footer());
        let metas = parse_metadata_files(BlockKind::Fc, &[m]).unwrap();
        let bodies = parse_body_files(&[one]).unwrap();
        assert_eq!(
            join_blocks(&metas, &bodies),
            Err(OmsError::OrphanMetadata { id: [0, 0, 1, 2] })
        );
    }

    #[test]
    fn language_codes_follow_the_observed_table() {
        assert_eq!(Language::from_code(BlockKind::Fb, Some(1)), Language::Stl);
        assert_eq!(
            Language::from_code(BlockKind::Fb, Some(2)),
            Language::LadClassic
        );
        assert_eq!(Language::from_code(BlockKind::Fb, Some(4)), Language::Scl);
        assert_eq!(Language::from_code(BlockKind::Db, Some(5)), Language::Db);
        assert_eq!(Language::from_code(BlockKind::Udt, None), Language::Udt);
        assert_eq!(
            Language::from_code(BlockKind::Db, Some(201)),
            Language::MotionDb
        );
        assert_eq!(Language::MotionDb.as_str(), "Motion_DB");
    }

    #[test]
    fn decompression_error_names_block_and_document() {
        let meta = MetadataBlock {
            id: [0, 0, 1, 7],
            kind: BlockKind::Fc,
            header_flags: 0x20,
            name: "Demo".into(),
            number: 7,
            language: Language::Stl,
            attributes: Vec::<Attribute>::new(),
            links: Vec::new(),
            sub_objects: Vec::new(),
        };
        let body = parse_body_files(&[{
            let mut b = body_object([0, 0, 1, 7], &[2]);
            b.extend(footer());
            b
        }])
        .unwrap()
        .remove(0);
        let block = Block { meta, body };
        let docs = block.documents();
        let error = block
            .decompress(&docs[0], &Dictionaries::new())
            .unwrap_err();
        assert!(error.to_string().contains("FC 7 Demo"), "{error}");
        assert!(
            error.to_string().contains("attribute 0x9365 key 2"),
            "{error}"
        );
        assert_eq!(error.error, ZlibError::UnknownDictionary { id: 0 });
        let _ = adler32(b"");
    }
}
