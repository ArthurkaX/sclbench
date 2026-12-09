//! Clean-room MC7 decoding workbench. Opcode meanings are derived by comparing
//! bytes from STEP 7 project records with STEP 7's own “Generate source” STL;
//! no third-party opcode catalog is used.

// First: `mn!` is used by the modules below.
#[macro_use]
mod mnemonic;

mod blocks;
mod calls;
mod composite;
mod datatype;
mod db_declaration;
mod db_paths;
mod db_ssb;
mod db_start;
mod db_values;
mod decode;
mod editor;
mod far_access;
mod flow;
mod frames;
mod instance_names;
pub use instance_names::name_instances;
mod instr;
mod interface;
mod labels;
mod literal;
mod names;
mod network;
mod opcode;
mod open_db;
mod ordinal;
pub use ordinal::InstanceStamps;
mod reached;
mod render;
mod sfb;
mod symbols;
mod sysif;
mod tcparam;
mod written_actuals;

#[cfg(test)]
mod test_support;

pub use blocks::{Blocks, DbMembers};
pub use db_declaration::db_struct_declaration;
pub use db_ssb::{DbOrigin, db_origin};
pub use db_start::{DeclaredStart, db_declared_start};
pub use db_values::{
    DbContents, DbMember, DbValue, DeclaredName, Exact, PointerSlot, Unshown, UnshownKind,
    db_actual_values, db_contents, db_contents_with, db_values,
};
pub use decode::{
    CoverageFault, DecodedCode, HiddenBytes, HiddenKind, decode, decode_code, decode_machine,
    decode_with_calls, decode_with_network_table,
};
pub use editor::{
    Binding, Callee, EditorEntry, EditorMember, EditorRecord, EditorSymbol, InterfaceStamp,
    MemberPlace, WrittenActual, WrittenCall, WrittenParameter,
};
pub use flow::{RegisterBase, RegisterFact, RegisterFacts, RegisterState, Registers};
pub use frames::fc::unfolded_actuals;
pub use instr::{
    AddressRegister, Area, Argument, BlockKind, Call, CallForm, CallTarget, Constant, DbAddress,
    IndirectTarget, Instr, InstrKind, Jump, Labels, Operand, ParamArea, ParamDescriptor,
    ParameterRef, ParameterSection, Register, Status, TimerCounter, Width,
};
pub use interface::{
    ArrayIndices, Bounds, CallFormal, DataType, Datum, Declaration, DeclaredType, EmbeddedEntry,
    InitialValue, InstanceAccess, InstanceBlock, Interface, LocalAddress, LocalSlot, MemberRename,
    MemberSpace, MultiInstance, ParsedInterfaceText, ReturnType, Run, Section, StructMember,
    TextDeclaration, TypeShape, UdtLayout, UdtTexts, array_indices, parse_interface_text,
    section_names, split_comment,
};
pub use literal::{duration_units, format_date, format_tod};
pub use mnemonic::Mnemonic;
pub use network::NetworkTable;
pub use reached::{PointerPart, Reached};
pub use render::{ListingLine, listing, stl, stl_lines, stl_with_calls, stl_with_network_table};
pub use sfb::sfb_member_names;
pub use symbols::{GlobalAddress, GlobalSymbols, symbolic_db_path};
