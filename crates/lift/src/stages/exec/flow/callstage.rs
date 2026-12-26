//! A call's staging: the results the code leaves in the scratch area and
//! the outputs it copies into their actuals after the call; the call's
//! arguments are evaluated in source order before it.

use super::ValueId;
use crate::{ast::Expr, error::Reason};
use std::collections::BTreeMap;

pub(super) type CallId = usize;

/// The calls whose staging the code has not finished. Two obligations
/// keep the source's order of evaluation: the results left in the scratch
/// area are used exactly once, in the order the calls ran, by the next
/// statement, branch condition or call (`pending`); the outputs of the
/// last call are copied into their variables before anything else runs
/// but the statement using its result (`open`). Neither crosses a block
/// edge.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(in crate::exec) struct Staging {
    pending: Vec<CallId>,
    /// The calls of this block already read: a FOR header's test and its
    /// increment read the step's one spill again ([`Staging::consume`]).
    read: Vec<CallId>,
    open: Option<OpenCall>,
}

/// A call whose staged outputs are still to be copied out, each by the
/// next transfer of its scratch cell into a variable.
#[derive(Debug, Clone, PartialEq, Eq)]
struct OpenCall {
    call: CallId,
    emitted: Emitted,
    /// Argument index → what its copy must be.
    missing: BTreeMap<usize, Binding>,
    /// The outputs copied into elements through a pointer: argument index
    /// and the pointer, computed before the call in the source's order.
    pointed: Vec<(usize, ValueId)>,
}

/// What the copy of an output did to its open call.
pub(super) struct Bound {
    pub(super) emitted: Emitted,
    /// The copy names the output's actual.
    pub(super) fill: bool,
    /// When the copy is the call's last: its outputs copied through
    /// pointers, by argument index, in the order of the pointers.
    pub(super) order: Vec<usize>,
}

/// Where the lifted code has the call while its outputs are copied out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Emitted {
    /// Its result waits in the scratch area; the expression using it
    /// renders the call later.
    Pending,
    /// The block's statement at this index is the call or the assignment
    /// of its result.
    Statement(usize),
}

/// What a staged argument still waits for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::exec) enum Binding {
    /// An output: copied into any variable, which becomes the actual.
    Output,
    /// An in/out: copied back into the variable or element it was copied
    /// in from.
    InOut(Expr),
    /// An S5 timer's BI or Q, which the code copies after the result's
    /// assignment, if at all (oracle lift253 FB 3997).
    Optional,
}

impl Staging {
    /// No call may start while the last one's outputs are copied out.
    pub(in crate::exec) fn ready(&self) -> Result<(), Reason> {
        match self.open {
            Some(_) => Err(Reason::CallOutput),
            None => Ok(()),
        }
    }

    /// A result left in the scratch area for the expression around the
    /// call: the latest results its arguments used are taken, the call's
    /// own result waits after the others.
    pub(super) fn defer(&mut self, id: CallId, used: &[CallId]) -> Result<(), Reason> {
        let Some(rest) = self.pending.len().checked_sub(used.len()) else {
            return Err(Reason::CallOrder);
        };
        if self.pending[rest..] != *used {
            return Err(Reason::CallOrder);
        }
        self.pending.truncate(rest);
        self.pending.push(id);
        Ok(())
    }

    /// A later test of a CASE over a call's result reads the result
    /// again from its scratch word, after the first test took it
    /// (oracle lift235h FB 3940): nothing is pending then.
    pub(in crate::exec) fn consume_test(&mut self, used: &[CallId]) -> Result<(), Reason> {
        match self.consume(used) {
            Err(_) if self.pending.is_empty() && self.open.is_none() => Ok(()),
            result => result,
        }
    }

    /// A timer call whose outputs left are optional ends with anything
    /// else that is not its copy: its statement and the outputs nothing
    /// copied.
    pub(super) fn close_optional(&mut self, used: &[CallId]) -> Option<(usize, Vec<usize>)> {
        let open = self.open.as_ref()?;
        let Emitted::Statement(index) = open.emitted else {
            return None;
        };
        if used.contains(&open.call) || open.missing.values().any(|b| *b != Binding::Optional) {
            return None;
        }
        let unbound = open.missing.keys().copied().collect();
        self.open = None;
        Some((index, unbound))
    }

    /// The pending results are exactly the ones `used` read, in call
    /// order.
    ///
    /// A value one test reads twice is one use: a FOR's step is one
    /// evaluation whose spill both tests look at (`L LW 6; L W#16#0; >=I`,
    /// `L LW 6; ==I`; oracle pr1123o FC23501, lift113 FC3246).
    pub(super) fn consume(&mut self, used: &[CallId]) -> Result<(), Reason> {
        let mut distinct: Vec<CallId> = Vec::new();
        for &call in used {
            if distinct.last() != Some(&call) {
                distinct.push(call);
            }
        }
        if distinct != self.pending {
            // A call this block already read, met again from its spill.
            let again = !distinct.is_empty()
                && self.pending.is_empty()
                && distinct.iter().all(|call| self.read.contains(call));
            if !again {
                return Err(Reason::CallOrder);
            }
            return Ok(());
        }
        self.read.extend(&self.pending);
        self.pending.clear();
        Ok(())
    }

    /// A statement at `index` in its block: it uses the pending results,
    /// and while a call's outputs are copied out only the statement using
    /// that call's result may run, once no output waits whose actual it
    /// would still need (oracle lift15h FB 1736: `last := FC2021(x := a,
    /// neg := m, acc := keep)` copies `neg`, assigns `last`, then copies
    /// `acc` back: `A L 0.2; = #m; L LW 10; T #last; L LW 4; T #keep`).
    pub(super) fn admit(
        &mut self,
        used: &[CallId],
        index: usize,
        setup: bool,
    ) -> Result<(), Reason> {
        // A FOR writes its counter before the loop and reads its header's
        // expressions after: that store is the loop's own code, not a
        // statement of the source (oracle pr1123o FC23501, lift113 FC3246).
        if setup && used.is_empty() && !self.pending.is_empty() {
            return Ok(());
        }
        if let Some(open) = &mut self.open {
            if !used.contains(&open.call) || open.missing.values().any(|b| *b == Binding::Output) {
                return Err(Reason::CallOutput);
            }
            open.emitted = Emitted::Statement(index);
        }
        self.consume(used)
    }

    pub(super) fn open(
        &mut self,
        call: CallId,
        emitted: Emitted,
        missing: BTreeMap<usize, Binding>,
        pointed: Vec<(usize, ValueId)>,
    ) {
        if !missing.is_empty() {
            self.open = Some(OpenCall {
                call,
                emitted,
                missing,
                pointed,
            });
        }
    }

    /// The copy of argument `arg` of `call` into `actual`: where the call
    /// is, when the copy names an output's actual.
    pub(super) fn bind(
        &mut self,
        call: CallId,
        arg: usize,
        actual: &Expr,
        pointer: Option<ValueId>,
    ) -> Result<Bound, Reason> {
        let open = self.open.as_mut().ok_or(Reason::CallOutput)?;
        if open.call != call {
            return Err(Reason::CallOutput);
        }
        let fill = match open.missing.remove(&arg) {
            Some(Binding::Output | Binding::Optional) => true,
            Some(Binding::InOut(expected)) if *actual == expected => false,
            Some(Binding::InOut(_)) | None => return Err(Reason::CallOutput),
        };
        open.pointed.extend(pointer.map(|pointer| (arg, pointer)));
        let mut bound = Bound {
            emitted: open.emitted,
            fill,
            order: Vec::new(),
        };
        if open.missing.is_empty() {
            bound.order = by_pointer(std::mem::take(&mut open.pointed));
            self.open = None;
        }
        Ok(bound)
    }

    /// At a block edge: no result waits and no output, unless the block
    /// falls into a loop header whose FOR's own expressions read the waiting
    /// call (`setup`, see [`Staging::consume`]).
    pub(in crate::exec) fn settled(&self, setup: bool) -> Result<(), Reason> {
        if !self.pending.is_empty() && !setup {
            return Err(Reason::CallOrder);
        }
        self.ready()
    }
}

/// Arguments by index, in the order of their pointers.
pub(super) fn by_pointer(mut pointed: Vec<(usize, ValueId)>) -> Vec<usize> {
    pointed.sort_by_key(|&(_, pointer)| pointer);
    pointed.into_iter().map(|(arg, _)| arg).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A FOR's step is one evaluation read back from its spill: the header
    /// tests its sign and again, and the increment adds it, so the same call
    /// is met three times (oracle pr1123o FC23501, lift113 FC3246).
    #[test]
    fn a_step_read_again_from_its_spill_is_no_second_use() {
        let mut staging = Staging {
            pending: vec![0],
            read: Vec::new(),
            open: None,
        };
        assert_eq!(staging.consume(&[0, 0]), Ok(()));
        assert!(staging.pending.is_empty());
        // The increment reads the spill again: the call was already read.
        assert_eq!(staging.consume(&[0]), Ok(()));
        // A call never read before is still an order violation.
        assert_eq!(staging.consume(&[7]), Err(Reason::CallOrder));
        // The loop's counter setup may stand between the call and the
        // header reading it (oracle pr1123o FC23501).
        let mut staging = Staging {
            pending: vec![0],
            read: Vec::new(),
            open: None,
        };
        assert_eq!(staging.admit(&[], 1, true), Ok(()));
        assert_eq!(staging.pending, vec![0]);
    }
}
