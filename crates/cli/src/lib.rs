//! The library behind the `sclbench` binary: one module per subcommand, and
//! [`project::view`], the same project data for front ends other than the
//! command line (the desktop GUI).

// First, so that its `out!` and `outln!` are in scope in every module after it.
#[macro_use]
pub mod exit;
pub mod compare;
pub mod docs;
pub mod hmi;
pub mod import;
pub mod inspect;
pub mod io;
pub mod naming;
pub mod project;
pub use project::stl::sysif;
pub mod report;
pub use report::{evidence, highlight, status};
mod symbols;
pub mod text;
pub use compare::tia_verify;
pub mod view_apply;
