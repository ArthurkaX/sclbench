//! Databases, UDTs and the program model: DB declarations, layout, names
//! and generated sources, the lifted program interface, and the lifter.

pub mod code;
pub(in crate::project) mod db_actuals;
pub(in crate::project) mod db_layout;
pub(crate) mod db_names;
pub(in crate::project) mod db_source;
pub(in crate::project) mod known_blocks;
pub mod lift;
pub(in crate::project) mod scl_members;
pub(in crate::project) mod set_values;
pub(in crate::project) mod udt_layout;
pub(in crate::project) mod udt_shape;
pub(in crate::project) mod udt_source;
pub(in crate::project) mod udt_synth;
