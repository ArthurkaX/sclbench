//! The program model: blocks as the lifter asks for them, their variables,
//! the names of instance DBs, and the STRUCT members taken from callees.

pub(crate) mod instance_names;
pub(in crate::project) mod program;
pub(in crate::project) mod struct_actuals;
pub mod variables;
