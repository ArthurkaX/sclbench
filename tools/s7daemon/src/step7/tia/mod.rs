//! Client for the read-only `s7tia.exe` helper (Siemens TIA Portal Openness).

pub mod cli;
pub mod client;
pub mod create;
pub mod protocol;
pub mod select;
pub mod sync;
pub mod sync_plan;

#[cfg(test)]
mod tests;

pub use client::TiaClient;
pub use protocol::{
    BlockEntry, CompileMessage, CreateBlockOutcome, CreateFileInput, CreateResult, ExportOutcome,
    HELPER_EXE, Hello, OpennessVersion, PROTOCOL, ProcessInfo, ProgramInfo, Progress, TagFailure,
    TagInput, TiaError,
};
pub use select::pick_process;
