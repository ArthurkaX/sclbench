mod a_comparison_operand_taken_from_the_store;
mod a_stored_value_taken_for_commutative;
mod byte_widened_into_a_comparison;
mod compared_time_recasts;
mod held_compared_conversions;
mod kept_compared;
mod marked_pair;
mod pushed_self_comparisons;
mod widened_lasts;
mod widened_orders;

pub(in crate::tests) use a_comparison_operand_taken_from_the_store::{
    A_COMPARISON_OPERAND_TAKEN_FROM_DB, A_COMPARISON_OPERAND_TAKEN_FROM_DB_CALLEES,
    A_COMPARISON_OPERAND_TAKEN_FROM_DB_DBS, A_COMPARISON_OPERAND_TAKEN_FROM_DB_FB_CALLEES,
    A_COMPARISON_OPERAND_TAKEN_FROM_THE_STORE,
};
pub(in crate::tests) use a_stored_value_taken_for_commutative::A_STORED_VALUE_TAKEN_FOR_COMMUTATIVE;
pub(in crate::tests) use byte_widened_into_a_comparison::{
    BYTE_WIDENED_INTO_A_COMPARISON, BYTE_WIDENED_INTO_A_COMPARISON_CALLEES,
    BYTE_WIDENED_INTO_A_COMPARISON_DBS,
};
pub(in crate::tests) use compared_time_recasts::*;
pub(in crate::tests) use held_compared_conversions::*;
pub(in crate::tests) use kept_compared::*;
pub(in crate::tests) use marked_pair::*;
pub(in crate::tests) use pushed_self_comparisons::*;
pub(in crate::tests) use widened_lasts::*;
pub(in crate::tests) use widened_orders::*;
