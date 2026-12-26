//! Families of the options' checks: what `Scl_SetOKFlag`'s checks, taken
//! out before lowering, still tell about the source.
//!
//! The checks are grouped by what they tell: conversions without code, debug-info
//! signs, flag copies and folds, bounds guards, held operands and control flow,
//! and STRING/STRUCT copies.

mod conversions;
mod debug;
mod folds;
mod guards;
mod operands;
mod strings_structs;
