//! Wire types for `s7tia.exe` (JSON lines, matching `s7com::protocol` shape).

use serde::{Deserialize, Serialize};
use std::fmt;

pub const PROTOCOL: u32 = 2;
pub const HELPER_EXE: &str = "s7tia.exe";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpennessVersion {
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub path: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hello {
    pub protocol: u32,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub pointer_bits: u32,
    #[serde(default)]
    pub openness: Vec<OpennessVersion>,
    #[serde(default)]
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProcessInfo {
    pub pid: u32,
    #[serde(default)]
    pub project_path: String,
    #[serde(default)]
    pub mode: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProgramInfo {
    #[serde(default)]
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub order_number: String,
    #[serde(default)]
    pub firmware: String,
    #[serde(default)]
    pub family: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlockEntry {
    pub name: String,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub number: i32,
    #[serde(default)]
    pub language: String,
    #[serde(default)]
    pub folder: String,
    #[serde(default)]
    pub consistent: bool,
    #[serde(default)]
    pub know_how: bool,
    #[serde(default)]
    pub modified: String,
    #[serde(default)]
    pub code_modified: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportOutcome {
    pub name: String,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub ok: Option<String>,
    #[serde(default)]
    pub error: Option<String>,
    #[serde(default)]
    pub know_how: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreateFileInput {
    pub name: String,
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub needs: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TagInput {
    pub name: String,
    #[serde(rename = "type")]
    pub data_type: String,
    pub address: String,
    #[serde(default)]
    pub comment: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TechObjectInput {
    pub name: String,
    #[serde(rename = "type")]
    pub obj_type: String,
    pub version: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub number: Option<i32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TechObjectOutcome {
    pub name: String,
    #[serde(default, rename = "type")]
    pub obj_type: String,
    #[serde(default)]
    pub version: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub number: Option<i32>,
    #[serde(default)]
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub number_error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TechParamInput {
    pub object: String,
    pub name: String,
    #[serde(rename = "type")]
    pub param_type: String,
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TechParamOutcome {
    pub object: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub value: String,
    #[serde(default)]
    pub ok: bool,
    #[serde(default)]
    pub skipped: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObAttributeInput {
    pub block: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cycle_us: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub phase_us: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub priority: Option<i32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObAttributeOutcome {
    pub block: String,
    #[serde(default)]
    pub attribute: String,
    #[serde(default)]
    pub value: i64,
    #[serde(default)]
    pub ok: bool,
    #[serde(default)]
    pub skipped: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TagFailure {
    pub name: String,
    #[serde(default)]
    pub error: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlockRename {
    pub block: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RenameOutcome {
    pub block: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub ok: bool,
    #[serde(default)]
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreateBlockOutcome {
    pub name: String,
    #[serde(default)]
    pub ok: bool,
    #[serde(default)]
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompileMessage {
    #[serde(default)]
    pub path: String,
    #[serde(default)]
    pub description: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreateResult {
    #[serde(default)]
    pub project_path: String,
    #[serde(default)]
    pub compile_state: String,
    #[serde(default)]
    pub errors: i32,
    #[serde(default)]
    pub warnings: i32,
    #[serde(default)]
    pub messages: Vec<CompileMessage>,
    #[serde(default)]
    pub blocks: Vec<CreateBlockOutcome>,
    #[serde(default)]
    pub tags: i32,
    #[serde(default)]
    pub tags_failed: i32,
    #[serde(default)]
    pub tag_failures: Vec<TagFailure>,
    #[serde(default)]
    pub tag_comment_failures: Vec<TagFailure>,
    #[serde(default)]
    pub renames: Vec<RenameOutcome>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tech_objects: Vec<TechObjectOutcome>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tech_params: Vec<TechParamOutcome>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ob_attributes: Vec<ObAttributeOutcome>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub languages: Vec<String>,
    #[serde(default)]
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Progress {
    #[serde(default)]
    pub phase: String,
    pub done: usize,
    pub total: usize,
    #[serde(default)]
    pub item: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Reply {
    pub id: u64,
    #[serde(default)]
    pub ok: Option<serde_json::Value>,
    #[serde(default)]
    pub err: Option<String>,
    #[serde(default)]
    pub progress: Option<Progress>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TiaError {
    HelperMissing(String),
    NoTiaRunning,
    NoProjectOpen,
    PermissionRefused(String),
    Other(String),
}

impl TiaError {
    pub fn from_wire_err(msg: &str) -> TiaError {
        let lower = msg.to_ascii_lowercase();
        if lower.contains("permission refused")
            || lower.contains("access denied")
            || lower.contains("user declined")
        {
            TiaError::PermissionRefused(msg.to_string())
        } else {
            TiaError::Other(msg.to_string())
        }
    }
}

impl fmt::Display for TiaError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TiaError::HelperMissing(p) => write!(f, "s7tia helper not found: {p}"),
            TiaError::NoTiaRunning => write!(f, "no TIA Portal process is running"),
            TiaError::NoProjectOpen => write!(f, "no project is open in TIA Portal"),
            TiaError::PermissionRefused(m) => write!(f, "{m}"),
            TiaError::Other(m) => write!(f, "{m}"),
        }
    }
}

impl std::error::Error for TiaError {}
