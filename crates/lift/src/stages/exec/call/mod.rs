//! Calls of FCs (oracle lift10). The S7-SCL compiler passes a temporary by
//! its own address and stages every other actual in its scratch area: an
//! input is computed into it before the call, an output or in/out copied
//! from it into its variable right after the call (`A L 10.4; = #z`, `L LW
//! 14; T #r`, FC 1934). A function's result lands in the temporary it is
//! assigned to (FC 1939 `s := FC1930(...)` passes `P#L 4.0`), otherwise in
//! a scratch cell the expression around the call reads (FC 1936 `L LW 16;
//! L LW 18; +I`).
//!
//! A result read from the scratch area is the call itself, so the call
//! moves to where its result is used. That is the source only when nothing
//! runs in between: the results still unused (`pending`) must all be used,
//! in the order the calls ran, by the next statement, branch condition or
//! call; anything else is `CallOrder`.

mod arguments;
mod common;
mod dispatch;
mod evaluation;
mod fc;
mod instance;
mod results;
mod statements;

pub(super) use super::callstage::{Binding, CallId, Emitted, Staging};
pub(super) use evaluation::in_source_order;
pub(super) use results::scratch_any_direction;

pub(super) use super::{DATETIME_RESULT, Destination, TEXT_RESULT};
use crate::{ast::Expr, frame::ActualWrite};
use std::ops::Range;

/// An FC's actual as the call resolves it, against the state before the
/// call: the expression, the copy the call needs after it, and what the
/// call's return does to the actual.
pub(super) struct Resolved {
    pub(super) actual: Expr,
    pub(super) binding: Option<Binding>,
    pub(super) effect: Option<Effect>,
}

/// What a call's return does to an actual passed by its address.
pub(super) enum Effect {
    /// The callee may write it: a STRUCT, ARRAY or STRING through its
    /// pointer, an input's too, or what an ANY names.
    Written(ActualWrite),
    /// A STRING constant built in scratch for the call, or a STRING
    /// result held there, spent by it (oracle lift198 FB 3783 `r := s =
    /// 'ab'`, lift208 FB 3821).
    Spent(Range<u32>),
    /// The anonymous STRING in scratch from this byte takes the call's
    /// STRING result.
    Held(u16),
    /// The anonymous DATE_AND_TIME in scratch from this byte takes the
    /// call's result, an ANY names it later.
    HeldDateTime(u16),
}
