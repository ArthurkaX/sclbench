//! Clean-room MC7 decoding workbench. Opcode meanings are derived by comparing
//! bytes from STEP 7 project records with STEP 7's own “Generate source” STL;
//! no third-party opcode catalog is used.

// First: `mn!` is used by the modules below.
#[macro_use]
#[path = "decoding/mnemonic.rs"]
mod mnemonic;

#[path = "data/blocks.rs"]
mod blocks;
#[path = "naming/calls.rs"]
mod calls;
#[path = "decoding/composite.rs"]
mod composite;
#[path = "data/datatype.rs"]
mod datatype;
#[path = "data/db_declaration.rs"]
mod db_declaration;
#[path = "db_match.rs"]
pub mod db_match;
#[path = "data/db_paths.rs"]
mod db_paths;
#[path = "data/db_ssb.rs"]
mod db_ssb;
#[path = "data/db_start.rs"]
mod db_start;
#[path = "data/db_values.rs"]
mod db_values;
#[path = "decoding/decode.rs"]
mod decode;
#[path = "naming/editor.rs"]
mod editor;
#[path = "decoding/far_access.rs"]
mod far_access;
#[path = "decoding/flow/mod.rs"]
mod flow;
#[path = "data/frames/mod.rs"]
mod frames;
#[path = "naming/instance_names.rs"]
mod instance_names;
#[path = "layout.rs"]
pub mod layout;
pub use instance_names::name_instances;
#[path = "decoding/instr.rs"]
mod instr;
#[path = "data/interface/mod.rs"]
mod interface;
#[path = "data/interface_diff.rs"]
mod interface_diff;
#[path = "decoding/labels.rs"]
mod labels;
#[path = "naming/literal.rs"]
mod literal;
#[path = "naming/names.rs"]
mod names;
#[path = "decoding/network.rs"]
mod network;
#[path = "decoding/opcode/mod.rs"]
mod opcode;
#[path = "data/open_db.rs"]
mod open_db;
#[path = "decoding/open_formal.rs"]
mod open_formal;
#[path = "naming/ordinal.rs"]
mod ordinal;
pub use ordinal::InstanceStamps;
#[path = "decoding/reached.rs"]
mod reached;
#[path = "decoding/render.rs"]
mod render;
#[path = "data/sfb.rs"]
mod sfb;
#[path = "decoding/symbols.rs"]
mod symbols;
#[path = "data/sysif.rs"]
mod sysif;
#[path = "naming/tcparam.rs"]
mod tcparam;
#[path = "naming/written_actuals.rs"]
mod written_actuals;

#[cfg(test)]
mod test_support;

pub use blocks::{Blocks, DbMembers};
pub use db_declaration::{
    db_declaration, db_struct_declaration, db_struct_is_empty, db_struct_with_initials,
};
pub use db_ssb::{DbOrigin, db_origin};
pub use db_start::{DeclaredStart, db_declared_start};
pub use db_values::{
    DbContents, DbMember, DbValue, DeclaredName, Exact, PointerSlot, Unshown, UnshownKind,
    db_actual_values, db_contents, db_contents_with, db_uncompilable, db_values,
};
pub use decode::{
    CoverageFault, DecodedCode, HiddenBytes, HiddenKind, decode, decode_code, decode_machine,
    decode_machine_raw, decode_with_calls, decode_with_network_table,
};
pub use editor::{
    Binding, Callee, EditorEntry, EditorMember, EditorRecord, EditorSymbol, InterfaceStamp,
    MemberPlace, WrittenActual, WrittenCall, WrittenParameter,
};
pub use flow::{RegisterBase, RegisterFact, RegisterFacts, RegisterState, Registers};
pub use frames::fc::unfolded_actuals;
pub use instr::{
    AddressRegister, Area, Argument, BlockKind, Call, CallForm, CallTarget, Constant, DbAddress,
    IndirectTarget, Instr, InstrKind, Jump, Label, Labels, Operand, ParamArea, ParamDescriptor,
    ParameterRef, ParameterSection, Register, Status, TimerCounter, Width,
};
pub use interface::{
    ArrayIndices, Bounds, CallFormal, DataType, Datum, Declaration, DeclaredType, EmbeddedEntry,
    InitialValue, InstanceAccess, InstanceBlock, Interface, LocalAddress, LocalSlot, MemberRename,
    MemberSpace, MultiInstance, ParsedInterfaceText, ReturnType, Run, Section, StructMember,
    TextDeclaration, TypeShape, UdtLayout, UdtTexts, array_indices, parse_interface_text,
    section_names, split_comment,
};
pub use interface_diff::{InterfaceDiff, interface_is_empty, interface_note};
pub use labels::{has_generated_labels, neutralize_labels};
pub use literal::{duration_units, format_date, format_tod, source_real};
pub use mnemonic::Mnemonic;
pub use network::{
    BlockInfo, NetworkEntry, NetworkEntryKind, NetworkTable, NetworkText, block_info,
};
pub use reached::{PointerPart, Reached};
pub use render::{
    ListingLine, ListingPart, listing, listing_for_source, listing_for_source_with_spans,
    listing_with_spans, stl, stl_lines, stl_with_calls, stl_with_network_table,
};
pub use sfb::sfb_member_names;
pub use symbols::{GlobalAddress, GlobalSymbols, symbol_reference, symbolic_db_path};
pub use sysif::{built_in_system_library, install_system_library, system_library_present};
