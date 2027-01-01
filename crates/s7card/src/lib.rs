//! Reading S7-1500 / PLCSIM Advanced OMSSTORE files without touching the disk.
//!
//! The crate parses the tagged object files, joins metadata and bodies by the
//! four-byte object id, and decompresses the wrapped XML documents with their
//! Adler-32 preset dictionaries. File system access belongs to the caller.

pub mod block;
pub mod oms;
pub mod tags;
pub mod text;
pub mod xml;
pub mod zlib;

pub use block::{
    Block, BlockKind, DocumentError, Language, MetadataBlock, join_blocks, parse_body_files,
    parse_metadata_files,
};
pub use oms::{
    Attribute, AttributeValue, BlobEntry, Document, OmsError, OmsFile, OmsObject, StructField,
    StructValue, SubObject,
};
pub use tags::{
    TAG_CLASS_FOLDER, TAG_COMMENTS_ATTR, TAG_TABLE_ATTR, TagArea, TagError, TagIssues, TagRow,
    TagTable, parse_tag_object, sort_tag_rows,
};
pub use text::{BlockTextInput, RenderedBlock, TextError, render_block, render_db_or_udt};
pub use xml::decode_xml_name;
pub use zlib::{
    Dictionaries, ZlibError, adler32, decompress, decompress_with_limit, is_compressed,
};
