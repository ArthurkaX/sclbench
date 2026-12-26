mod copied_reloads;
mod copies_after_a_narrowing_store;
mod reload_before_a_unary;
mod reloaded_bits;
mod reloaded_operands;
mod reloads_two_statements_after;
mod shared_first_folds;
mod shared_folds;
mod shared_swaps;
mod store_copies;

pub(in crate::tests) use copied_reloads::*;
pub(in crate::tests) use copies_after_a_narrowing_store::*;
pub(in crate::tests) use reload_before_a_unary::{
    RELOAD_BEFORE_A_UNARY, RELOAD_BEFORE_A_UNARY_CALLEES, RELOAD_BEFORE_A_UNARY_DBS,
};
pub(in crate::tests) use reloaded_bits::*;
pub(in crate::tests) use reloaded_operands::*;
pub(in crate::tests) use reloads_two_statements_after::*;
pub(in crate::tests) use shared_first_folds::*;
pub(in crate::tests) use shared_folds::*;
pub(in crate::tests) use shared_swaps::*;
pub(in crate::tests) use store_copies::*;
