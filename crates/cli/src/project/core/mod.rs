//! Base types and helpers shared by the project's modules: the block
//! records and subblocks, declaration and interface text, name-layer data,
//! a variable and its scope, interface differences, and donor blocks.

pub mod blocks;
pub(in crate::project) mod declarations;
pub mod dump;
pub mod folders;
pub(crate) mod interfaces;
pub(in crate::project) mod layout;
pub mod naming;
pub(in crate::project) mod ob_start;
pub mod platform;
pub(in crate::project) mod subblocks;
pub mod variable;
