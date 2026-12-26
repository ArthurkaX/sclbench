mod a_case_end_before_a_loop_head;
mod forward_jcn_else;
mod guard_join;
mod relay_in_then;
mod then_falls_in;
mod unthreaded_jumps;

pub(in crate::tests) use a_case_end_before_a_loop_head::{
    A_CASE_END_BEFORE_A_LOOP_HEAD, A_CASE_END_BEFORE_A_LOOP_HEAD_CALLEES,
    A_CASE_END_BEFORE_A_LOOP_HEAD_DBS,
};
pub(in crate::tests) use forward_jcn_else::*;
pub(in crate::tests) use guard_join::*;
pub(in crate::tests) use relay_in_then::*;
pub(in crate::tests) use then_falls_in::*;
pub(in crate::tests) use unthreaded_jumps::*;
