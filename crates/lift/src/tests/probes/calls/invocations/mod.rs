mod call_chain;
mod call_empty_list;
mod call_en;
mod call_en_constant;
mod call_first;
mod call_folds;
mod call_output_operand_order;
mod call_result_any;
mod conversion_calls;
mod function_first;
mod function_first_fuzz;
mod function_first_kinds;
mod function_reloads;
mod read_before_call;

pub(in crate::tests) use call_chain::*;
pub(in crate::tests) use call_empty_list::*;
pub(in crate::tests) use call_en::*;
pub(in crate::tests) use call_en_constant::*;
pub(in crate::tests) use call_first::*;
pub(in crate::tests) use call_folds::*;
pub(in crate::tests) use call_output_operand_order::{
    CALL_OUTPUT_OPERAND_ORDER, CALL_OUTPUT_OPERAND_ORDER_CALLEES,
};
pub(in crate::tests) use call_result_any::*;
pub(in crate::tests) use conversion_calls::*;
pub(in crate::tests) use function_first::*;
pub(in crate::tests) use function_first_fuzz::*;
pub(in crate::tests) use function_first_kinds::*;
pub(in crate::tests) use function_reloads::*;
pub(in crate::tests) use read_before_call::*;
