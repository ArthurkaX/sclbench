mod bounds_after_a_flag_store;
mod bounds_end;
mod flag_copy_landed;
mod flag_copy_unchained;
mod reset_constants;
mod reused_accu;
mod reused_accu_checks;
mod reused_rlo;
mod stored_bound_saves;

pub(in crate::tests) use bounds_after_a_flag_store::{
    BOUNDS_AFTER_A_FLAG_STORE, BOUNDS_AFTER_A_FLAG_STORE_CALLEES, BOUNDS_AFTER_A_FLAG_STORE_DBS,
};
pub(in crate::tests) use bounds_end::*;
pub(in crate::tests) use flag_copy_landed::*;
pub(in crate::tests) use flag_copy_unchained::*;
pub(in crate::tests) use reset_constants::*;
pub(in crate::tests) use reused_accu::*;
pub(in crate::tests) use reused_accu_checks::*;
pub(in crate::tests) use reused_rlo::*;
pub(in crate::tests) use stored_bound_saves::*;
