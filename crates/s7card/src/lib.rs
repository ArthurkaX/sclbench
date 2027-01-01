//! Reading S7-1500 / PLCSIM Advanced OMSSTORE files without touching the disk.
//!
//! The crate parses the tagged object files, joins metadata and bodies by the
//! four-byte object id, and decompresses the wrapped XML documents with their
//! Adler-32 preset dictionaries. File system access belongs to the caller.

pub mod block;
pub mod lad;
pub mod ob_attrs;
pub mod oms;
pub mod tags;
pub mod tech_objects;
pub mod tech_params;
pub mod text;
pub mod xml;
pub mod zlib;

pub use block::{
    Block, BlockKind, DocumentError, Language, MetadataBlock, join_blocks, parse_body_files,
    parse_metadata_files,
};
pub use lad::{LadBlockInput, LadTrigger, LadXmlError, render_lad_xml};
pub use ob_attrs::{
    ATTR_CYCLE_NS, ATTR_PHASE_NS, ATTR_PRIORITY, CYCLIC_INTERRUPT_LINK_TAG, MC_LINK_TAG,
    OB_EVENT_CLASS_FOLDER, ObAttributes, format_ob_attributes_table, parse_event_objects,
    read_ob_attributes,
};
pub use oms::{
    Attribute, AttributeValue, BlobEntry, Document, OmsError, OmsFile, OmsObject, StructField,
    StructValue, SubObject,
};
pub use tags::{
    TAG_CLASS_FOLDER, TAG_COMMENTS_ATTR, TAG_TABLE_ATTR, TagArea, TagError, TagIssues, TagRow,
    TagTable, parse_tag_object, sort_tag_rows,
};
pub use tech_objects::{TechObject, TechObjectList, TechObjectStatus};
pub use tech_params::{
    TechParamResult, TechParamRow, ToStructIndex, extract_tech_parameters,
    format_tech_parameters_table,
};
pub use text::{BlockTextInput, RenderedBlock, TextError, render_block, render_db_or_udt};
pub use xml::decode_xml_name;
pub use zlib::{
    Dictionaries, ZlibError, adler32, decompress, decompress_with_limit, is_compressed,
};
