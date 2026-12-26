//! What the code tells of `Scl_CreateDebugInfo`. The option adds no
//! checks: it keeps loads and stores the optimized code leaves out, which
//! execution passes over, and scales a subscript the way the optimized
//! code does not (oracle lift221, lift222). Each shape that tells it is a
//! [`DebugSign`] with its evidence; [`read`] finds them and weighs them.
//!
//! Split by concern: [`signs`] holds the signs and the reading, [`read`]
//! the dispatch, and one module per family of shapes — [`calls`],
//! [`reloads`], [`taken`], [`swaps`], [`clears`], [`zeros`], [`bits`],
//! [`identity`], [`bounds`] — over the mnemonics [`words`] names.

mod bits;
mod bounds;
mod calls;
mod clears;
mod identity;
mod read;
mod reloads;
mod signs;
mod swaps;
mod taken;
mod words;
mod zeros;

#[cfg(test)]
mod test_support;

pub(crate) use bits::reloaded_bit;
pub(crate) use read::{dead_reads, read};
pub(crate) use reloads::kept_reload;
pub use signs::{DebugEvidence, DebugSign, DebugVerdict, FoundSign};
pub(crate) use taken::{taken_for_a_comparison, taken_for_commutative};

pub(crate) use signs::{Code, Reading, Temps};
