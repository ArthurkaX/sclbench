//! Facts about the machine state along the control flow of a code subblock.
//!
//! They are computed on the scanned instructions, before any pass folds
//! call frames or composite accesses and before the label pass replaces the
//! numeric jump distances: a fold hides the register effects of the words it
//! takes, and the numeric distances are the control flow.

mod cells;
mod cfg;
mod fact;
mod registers;

pub(crate) use cells::local_dword;
pub use fact::{RegisterBase, RegisterFact};
pub(crate) use registers::register_facts;
pub use registers::{RegisterFacts, RegisterState, Registers};
