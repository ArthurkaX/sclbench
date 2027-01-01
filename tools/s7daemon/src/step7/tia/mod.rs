//! Client for the read-only `s7tia.exe` helper (Siemens TIA Portal Openness).

pub mod cli;
pub mod client;
pub mod create;
pub mod ob_attributes;
pub mod protocol;
pub mod select;
pub mod sync;
pub mod sync_plan;
pub mod tech_objects;
pub mod tech_params;

#[cfg(test)]
mod tests;

pub use client::TiaClient;
pub use protocol::{
    BlockEntry, BlockRename, CompileMessage, CreateBlockOutcome, CreateFileInput, CreateResult,
    ExportOutcome, HELPER_EXE, Hello, ObAttributeInput, ObAttributeOutcome, OpennessVersion,
    PROTOCOL, ProcessInfo, ProgramInfo, Progress, RenameOutcome, TagFailure, TagInput,
    TechObjectInput, TechObjectOutcome, TechParamInput, TechParamOutcome, TiaError,
};
pub use select::pick_process;
