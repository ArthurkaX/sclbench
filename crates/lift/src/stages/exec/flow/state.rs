//! The machine state at a point of the code and how states meet: at a
//! join only what every path agrees on survives, at a loop header what
//! the loop writes is forgotten.

use super::{
    Cond, Machine, Uses, Value, ValueId,
    call::{CallId, Staging},
    copy::PendingCopy,
    logic::{CondId, Nest, OrBit},
    scratch::{bytes, span},
    text::PendingText,
};
use crate::{
    frame::{ActualWrite, Frame},
    machine::{At, BitCell, Cell, Place, Pointed},
};
use sclbench_mc7::Width;
use std::{
    collections::{BTreeMap, BTreeSet},
    ops::Range,
};

/// A value in a scratch cell. The cell's width, not the value's type, is
/// what a later write overlaps: a double word or a word may hold a
/// narrower value (`fits`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Spill {
    pub(super) value: ValueId,
    pub(super) width: Width,
    /// The order of the store among the block's spills: an FC's inputs
    /// are copied into their cells in the source's order of evaluation
    /// ([`super::call`]'s `evaluation_order`).
    pub(super) seq: u32,
    /// How many times in a row the value went into this cell: unoptimized
    /// code stages each function's result where another function or an
    /// operation takes it, so the count tells conversions without code
    /// apart ([`super::Machine::stagings`]).
    pub(super) times: u8,
    /// Whether the code read the cell back right after storing it, past
    /// only another operand's staging and copies of the OK flag, `T LD
    /// 16; L LD 16`: a function's staging (`walk::staged_reloads`), while
    /// a CASE's selector is read after another load, `T LW 6; L 1; L LW
    /// 6` (oracle lift556 FC13250).
    pub(super) reread: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct State {
    pub(super) accu1: Option<ValueId>,
    pub(super) accu2: Option<ValueId>,
    /// The current AND term; with the OR bit clear, the RLO itself.
    pub(super) rlo: Option<CondId>,
    /// `/FC`: whether the next logic operation continues a chain.
    pub(super) chain: Option<bool>,
    pub(super) or_bit: Option<OrBit>,
    /// Whether the RLO is the constant of a `SET` or `CLR` no `=` into a
    /// variable stored since ([`super::Machine::spilled_holder`]).
    pub(super) rlo_reset: Option<bool>,
    /// Open brackets; empty at every block edge.
    pub(super) nest: Vec<Nest>,
    pub(super) br: Option<CondId>,
    /// Where the value of BR came from, for a read of ENO.
    pub(super) br_origin: BrOrigin,
    /// The EN of the call the code is about to make (or has made), while
    /// the region its guard skips is open.
    pub(super) en: Option<Guard>,
    /// The pointer `LAR1` loaded: an array element's address.
    pub(super) ar1: Option<ValueId>,
    /// The BLOCK_DB a register holds when the code opened it by a value
    /// (through.rs).
    pub(super) db: Option<ValueId>,
    pub(super) di: Option<ValueId>,
    pub(super) vars: Vars,
    pub(super) scratch: BTreeMap<u16, Spill>,
    pub(super) scratch_bits: BTreeMap<(u16, u8), ScratchBit>,
    /// What the pointers staged for calls point at, by scratch word.
    pub(super) pointers: BTreeMap<u16, Pointed>,
    /// Scalar places resolved for POINTER formals, apart from aggregate
    /// pointer state whose extent comes from the formal.
    pub(super) pointer_places: BTreeMap<u16, Place>,
    /// What the ANYs staged for a call name, by scratch byte.
    pub(super) anys: BTreeMap<u16, Place>,
    /// The parts of ANYs and pointers built at run time in the formals of
    /// called instances, by formal and byte (any.rs).
    pub(super) built: BTreeMap<(usize, u16), ValueId>,
    /// A branch built different instance-reference parts, so none of its
    /// partial reference stores can safely be discarded at a call.
    pub(super) built_unknown: bool,
    /// The anonymous STRINGs in scratch holding a call's STRING result,
    /// by their first byte (call.rs).
    pub(super) texts: BTreeMap<u16, CallId>,
    /// The anonymous DATE_AND_TIMEs in scratch holding a call's result an
    /// ANY later names, by their first byte (call.rs).
    pub(super) datetimes: BTreeMap<u16, CallId>,
    /// The calls whose results or outputs the code has not taken yet.
    pub(super) staging: Staging,
    /// The stores into inputs and in/outs of multi-instances among the
    /// block's statements, in order; those that end the statements are the
    /// arguments of the next call of their instance. A block edge clears
    /// them.
    pub(super) instance_args: Vec<InstanceArg>,
    /// The in/outs a call of their multi-instance just wrote, by member.
    pub(super) instance_outs: BTreeMap<usize, CopyBack>,
    /// A whole copy whose moves have begun (copy.rs).
    pub(super) copy: Option<PendingCopy>,
    /// A STRING constant whose moves have begun (text.rs).
    pub(super) text: Option<PendingText>,
    pub(super) payload: Option<super::text::PayloadCopy>,
    /// The constant the code just stored into a variable: ACCU1 still holds
    /// it, so a shift right after reads the variable, not the
    /// literal (an STL `L B#16#7A; T #ch; SLW 8`).
    pub(super) literal_stored: Option<(super::ValueId, crate::machine::Cell)>,
    /// Whether the step before the current one, and the current one, are
    /// the load of a literal: only a store right after the load keeps the
    /// literal in ACCU1 as the variable's value.
    pub(super) loaded_before: bool,
    pub(super) loading_now: bool,
    /// The STRING's first double word CHAR_TO_STRING's value was just
    /// stored to, which ACCU1 still holds for the next statement's
    /// STRING_TO_CHAR (text/chars.rs).
    pub(super) head_stored: Option<(super::ValueId, crate::machine::TextCell)>,
    /// The STRING whose capacity the code just stored, the target of the
    /// SFC 20 call that copies into it (text.rs).
    pub(super) text_setup: Option<crate::machine::TextRef>,
    /// The timer started and not yet reset: its function, number, S and
    /// TV (timer.rs).
    pub(super) timer: Option<super::timer::Started>,
    /// The call each S5 timer's reset made, which its loads and checks
    /// read.
    pub(super) timers:
        BTreeMap<crate::machine::TcTarget, (super::call::CallId, super::timer::Func)>,
}

/// A call's EN: the code saves the condition into BR, tests it again and
/// jumps over the call, `A en; SAVE; CLR; A en; JCN m; <call>; m:`. The
/// lifted code has the call with `EN := en` in place of the jump.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Guard {
    pub(super) cond: crate::ast::Expr,
    /// Whether the state is the one of the code the jump skips, rather
    /// than the state at the jump.
    pub(super) inside: bool,
}

/// What BR holds, as far as the source can say: ENO is read by name, and
/// the recompiled source must leave BR as the code did before that read.
/// Only a SAVE nothing explains is excluded.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum BrOrigin {
    /// As the prologue's `SET; SAVE` leaves it.
    #[default]
    Entry,
    /// A block call set it (the callee's BR).
    Called,
    /// The `SAVE` of a call's EN, `A en; SAVE; CLR; A en; JCN`.
    Guarded,
    /// A `SAVE` the source has no way to write.
    Stray,
}

impl BrOrigin {
    /// What two paths leave: the worse of the two.
    pub(super) fn join(self, other: BrOrigin) -> BrOrigin {
        let rank = |origin| match origin {
            BrOrigin::Entry => 0,
            BrOrigin::Called => 1,
            BrOrigin::Guarded => 2,
            BrOrigin::Stray => 3,
        };
        if rank(other) > rank(self) {
            other
        } else {
            self
        }
    }
}

/// What the variables hold, as far as rendering them needs: their
/// versions, and the values and conditions their last stores left in them.
/// A call keeps a copy of it from right before the call
/// ([`super::Statement`]).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Vars {
    /// Bumped on every store; a load of an older version is stale.
    pub(super) versions: Versions,
    /// The value a variable got by its last store, while it holds it.
    pub(super) holders: BTreeMap<usize, ValueId>,
    /// The condition a BOOL variable got by its last store, while it holds it.
    pub(super) bit_holders: BTreeMap<usize, CondId>,
    /// `VAR_OUTPUT` variables holding a constant across a branch, which
    /// STEP 7 does not keep held if `TAK` brings the constant back.
    pub(super) out_across_branch: BTreeSet<usize>,
    /// Constants loaded back from a scratch cell in the block walked: its
    /// `TAK` brings back what the code just reloaded, not what ACCU2 kept
    /// across a branch. Empty between blocks.
    pub(super) reloaded_in_block: BTreeSet<ValueId>,
}

/// The version of each variable and of the global memory, 0 for one never
/// stored. Dense by variable: a store into a STRUCT or an ARRAY bumps every
/// member it overlaps, so a block reading a large DB carries thousands of
/// versions through every join and every call's copy of [`Vars`], and a
/// map of them was most of the lifter's time on such blocks.
#[derive(Debug, Clone, Default)]
pub(super) struct Versions {
    vars: Vec<u32>,
    global: u32,
}

impl Versions {
    pub(super) fn get(&self, key: Key) -> u32 {
        match key {
            Key::Var(var) => self.vars.get(var).copied().unwrap_or(0),
            Key::Global => self.global,
        }
    }

    pub(super) fn set(&mut self, key: Key, version: u32) {
        match key {
            Key::Var(var) => {
                if var >= self.vars.len() {
                    self.vars.resize(var + 1, 0);
                }
                self.vars[var] = version;
            }
            Key::Global => self.global = version,
        }
    }

    /// The keys whose versions differ, a variable missing from the shorter
    /// side counting as never stored.
    pub(super) fn differing(&self, other: &Versions) -> Vec<Key> {
        let len = self.vars.len().max(other.vars.len());
        let var = |versions: &Versions, i: usize| versions.vars.get(i).copied().unwrap_or(0);
        let vars = (0..len)
            .filter(|&i| var(self, i) != var(other, i))
            .map(Key::Var);
        let global = (self.global != other.global).then_some(Key::Global);
        vars.chain(global).collect()
    }
}

/// Equal when every key has the same version, however far each vector
/// grew.
impl PartialEq for Versions {
    fn eq(&self, other: &Versions) -> bool {
        self.differing(other).is_empty()
    }
}

impl Eq for Versions {}

/// What a load's version is of: a variable, or the global memory as the
/// absolute accesses see it, the global DBs and the areas I, Q, M and the
/// periphery (through.rs). Stores into a global DB or an absolute address,
/// through a register or AR1, and calls change it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Key {
    Var(usize),
    Global,
}

/// The argument of a call whose in/out the code copies back next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct CopyBack {
    pub(super) call: CallId,
    pub(super) arg: usize,
}

/// A store into a member of a multi-instance: the statement, the member,
/// and the variable whose value it stores, if any.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct InstanceArg {
    pub(super) stmt: usize,
    pub(super) var: usize,
    pub(super) source: Option<usize>,
}

/// What a loop writes, so that its header forgets it.
#[derive(Default)]
pub(super) struct Written {
    pub(super) vars: BTreeSet<usize>,
    /// The loop changes the global memory ([`Key::Global`]).
    pub(super) global: bool,
    /// Byte ranges of the scratch area.
    pub(super) scratch: Vec<Range<u32>>,
    pub(super) scratch_bits: BTreeSet<(u16, u8)>,
}

impl Written {
    /// A pointer element may be in any array of the declaration holding
    /// it.
    pub(super) fn place(&mut self, place: Place, frame: &Frame) {
        match place {
            Place::Cell(Cell::Var(var)) | Place::Bit(BitCell::Var(var)) => {
                self.vars.extend(frame.overlapping(var));
            }
            Place::Cell(Cell::Chunk(chunk)) => {
                for var in frame.chunk_written(chunk.home, chunk.at) {
                    self.vars.extend(frame.overlapping(var));
                }
                if chunk.absolute.is_some() {
                    self.vars.extend(frame.shared());
                    self.global = true;
                }
            }
            Place::Cell(Cell::Text(text)) => match text.owner {
                crate::machine::TextRef::Var(var) => self.vars.extend(frame.overlapping(var)),
                crate::machine::TextRef::Element(element) => {
                    self.vars.extend(frame.overlapping(element.array));
                }
            },
            Place::Cell(Cell::Through(_)) | Place::Bit(BitCell::Through(_)) => {
                self.vars.extend(frame.shared());
                self.global = true;
            }
            Place::Cell(Cell::Element(element)) | Place::Bit(BitCell::Element(element)) => {
                self.vars.extend(frame.overlapping(element.array));
                if element.absolute.is_some() {
                    self.vars.extend(frame.shared());
                    self.global = true;
                }
                if matches!(
                    element.at,
                    At::Pointer
                        | At::Value(_)
                        | At::Offset(_)
                        | At::Struct { .. }
                        | At::StructItem { .. }
                        | At::Row { .. }
                        | At::Slice { .. }
                        | At::SliceItem { .. }
                        | At::RowItem { .. }
                ) {
                    self.vars
                        .extend(frame.siblings(element.array).map(|array| array.var));
                }
            }
            Place::Cell(Cell::Scratch { offset, width }) => {
                self.scratch.push(span(offset, bytes(width)));
            }
            Place::ScratchValue { offset, kind } => {
                let width = kind
                    .value()
                    .and_then(crate::machine::Ty::width)
                    .unwrap_or(Width::Bit);
                self.scratch.push(span(offset, bytes(width)));
            }
            Place::Cell(Cell::ScratchText(byte)) => {
                self.scratch.push(span(byte, super::call::TEXT_RESULT));
            }
            Place::Bit(BitCell::Scratch { byte, bit }) => {
                self.scratch_bits.insert((byte, bit));
            }
        }
    }

    /// What a call may write through an actual it is given by address.
    pub(super) fn by(&mut self, actual: ActualWrite, frame: &Frame) {
        if let ActualWrite::Any(Place::ScratchValue { offset, kind }) = actual {
            let width = kind
                .value()
                .and_then(crate::machine::Ty::width)
                .unwrap_or(Width::Bit);
            self.scratch.push(span(offset, bytes(width)));
        }
        // A store shares the storage of the views over it ([`Machine::store`]).
        for var in frame.written_by(actual) {
            self.vars.extend(frame.overlapping(var));
        }
    }

    /// The versions the loop changes, the variables' before the global memory.
    pub(super) fn keys(&self) -> impl Iterator<Item = Key> + '_ {
        let global = self.global.then_some(Key::Global);
        self.vars.iter().map(|&var| Key::Var(var)).chain(global)
    }
}

impl State {
    /// Keep a reference construction from combining an overwritten part
    /// with bytes left by an earlier construction.
    pub(super) fn remember_built(&mut self, var: usize, byte: u16, value: ValueId) {
        if self.built.contains_key(&(var, byte)) {
            self.built.retain(|&(of, _), _| of != var);
            self.built_unknown = true;
        }
        self.built.insert((var, byte), value);
    }
}

pub(super) fn has_pending_reference(state: &State) -> bool {
    state.built_unknown || !state.built.is_empty()
}

impl Machine<'_> {
    /// A store into `var`, or a write a loop or call may make: a fresh
    /// version, so older loads of it are stale, and no value held.
    /// An AT view and the variable it overlays share their storage.
    pub(super) fn store(&mut self, state: &mut State, var: usize) {
        let frame = self.frame;
        for var in frame.overlapping(var) {
            let version = self.fresh();
            state.vars.invalidate(var, version);
        }
        // A register may hold the global DB of `var` (through.rs).
        if self.frame.is_shared(var) {
            self.bump(state, Key::Global);
        }
    }

    /// An absolute store, or a call, changes the global memory.
    pub(super) fn store_global(&mut self, state: &mut State) {
        self.bump(state, Key::Global);
    }

    fn bump(&mut self, state: &mut State, key: Key) {
        let version = self.fresh();
        state.vars.versions.set(key, version);
    }

    fn fresh(&mut self) -> u32 {
        self.next_version += 1;
        self.next_version - 1
    }

    /// What every predecessor agrees on; a variable stored differently on
    /// two paths gets a fresh version, so older loads of it are stale.
    pub(super) fn merge(&mut self, state: State, other: &State) -> State {
        if let (Some(mine), Some(theirs)) = (&state.en, &other.en)
            && mine.inside != theirs.inside
        {
            let (inside, outside) = if mine.inside {
                (state, other)
            } else {
                (other.clone(), &state)
            };
            return self.merge_guarded(inside.clone(), outside);
        }
        self.merge_flows(state, other)
    }

    /// The join of a call whose EN skipped it: what the call left stays
    /// (its result waits in the scratch area for the code after the join
    /// to take, whatever EN was), the rest is what both paths agree on.
    fn merge_guarded(&mut self, inside: State, outside: &State) -> State {
        let mut merged = self.merge_flows(inside.clone(), outside);
        merged.scratch = inside.scratch;
        merged.scratch_bits = inside.scratch_bits;
        merged.pointers = inside.pointers;
        merged.pointer_places = inside.pointer_places;
        merged.anys = inside.anys;
        merged.built = inside.built;
        merged.texts = inside.texts;
        merged.datetimes = inside.datetimes;
        merged.staging = inside.staging;
        merged.en = None;
        merged.br_origin = BrOrigin::Guarded;
        merged
    }

    fn merge_flows(&mut self, mut state: State, other: &State) -> State {
        state.built_unknown |= built_disagrees(&state.built, &other.built) || other.built_unknown;
        keep(&mut state.accu1, &other.accu1);
        keep(&mut state.accu2, &other.accu2);
        keep(&mut state.rlo, &other.rlo);
        keep(&mut state.chain, &other.chain);
        keep(&mut state.or_bit, &other.or_bit);
        keep(&mut state.rlo_reset, &other.rlo_reset);
        keep(&mut state.br, &other.br);
        if state.en != other.en {
            state.en = None;
        }
        state.br_origin = state.br_origin.join(other.br_origin);
        keep(&mut state.ar1, &other.ar1);
        keep(&mut state.db, &other.db);
        keep(&mut state.di, &other.di);
        for key in state.vars.versions.differing(&other.vars.versions) {
            self.bump(&mut state, key);
        }
        state
            .vars
            .holders
            .retain(|var, value| other.vars.holders.get(var) == Some(value));
        state
            .vars
            .bit_holders
            .retain(|var, cond| other.vars.bit_holders.get(var) == Some(cond));
        state
            .vars
            .out_across_branch
            .extend(&other.vars.out_across_branch);
        state
            .scratch
            .retain(|byte, value| other.scratch.get(byte) == Some(value));
        state
            .scratch_bits
            .retain(|bit, held| other.scratch_bits.get(bit) == Some(held));
        state
            .pointers
            .retain(|word, var| other.pointers.get(word) == Some(var));
        state
            .pointer_places
            .retain(|word, place| other.pointer_places.get(word) == Some(place));
        state
            .anys
            .retain(|byte, named| other.anys.get(byte) == Some(named));
        state
            .built
            .retain(|part, value| other.built.get(part) == Some(value));
        state
            .texts
            .retain(|byte, call| other.texts.get(byte) == Some(call));
        state
            .datetimes
            .retain(|byte, call| other.datetimes.get(byte) == Some(call));
        state
    }

    /// The header's state before the first pass: the accumulators are
    /// unknown (the compiler reloads at a loop header), each variable the
    /// loop writes gets one fresh version for the whole loop, and scratch
    /// cells it writes are forgotten.
    pub(super) fn widen(&mut self, mut state: State, written: &Written) -> State {
        let entry = state.vars.clone();
        state.accu1 = None;
        state.accu2 = None;
        state.ar1 = None;
        for key in written.keys() {
            match key {
                Key::Var(var) => self.store(&mut state, var),
                Key::Global => self.store_global(&mut state),
            }
        }
        for range in &written.scratch {
            self.forget_scratch(&mut state, range.clone());
        }
        for &(byte, bit) in &written.scratch_bits {
            self.forget_scratch_bit(&mut state, byte, bit);
        }
        self.freeze_hidden(&mut state, &entry);
        // A loop's summary counts a STRUCT a call writes where its pointer
        // is staged (walk.rs), so a call in the loop must find its pointer
        // staged in the loop too: one staged before it is refused.
        state.pointers.clear();
        state.pointer_places.clear();
        state.anys.clear();
        state.built.clear();
        state.texts.clear();
        state.datetimes.clear();
        state
    }
}

impl Machine<'_> {
    /// The scratch cells that reach a loop's header from before it keep
    /// the names of the entry. Only a FOR leaves such cells, its `BY` and
    /// `TO` evaluated once and its step's direction (`T LW 18` .. `L LW
    /// 18; +I`, `= L 16.2` .. `A L 16.2`), and its source writes the
    /// header's expressions at the entry, not where the test reads them: a
    /// variable the body overwrites is still the one the cells hold, `FOR
    /// i := 1 TO n BY j DO j := j + 1; ..` (oracle lift113 FC3252). A cell
    /// whose expression reads the same under the header's versions is left
    /// as it is.
    fn freeze_hidden(&mut self, state: &mut State, entry: &Vars) {
        let mut uses = Uses::new();
        let offsets: Vec<u16> = state.scratch.keys().copied().collect();
        for offset in offsets {
            let spill = state.scratch[&offset];
            let then = self.expr(entry, spill.value, &mut uses);
            let now = self.expr(&state.vars, spill.value, &mut uses);
            if let Ok(expr) = then
                && now.as_ref() != Ok(&expr)
            {
                let ty = self.nodes[spill.value].ty;
                let of = spill.value;
                let value = self.value(Value::Entry { of, expr }, ty);
                state.scratch.insert(offset, Spill { value, ..spill });
            }
        }
        let bits: Vec<(u16, u8)> = state.scratch_bits.keys().copied().collect();
        for bit in bits {
            let held = state.scratch_bits[&bit];
            let then = self.cond_now(entry, held.cond, &mut uses);
            let now = self.cond_now(&state.vars, held.cond, &mut uses);
            if let Ok(expr) = then
                && now.as_ref() != Ok(&expr)
            {
                let start = self.starts[held.cond];
                let cond = self.started(Cond::Entry(expr), start);
                state.scratch_bits.insert(bit, ScratchBit { cond, ..held });
            }
        }
    }
}

fn built_disagrees(
    left: &BTreeMap<(usize, u16), ValueId>,
    right: &BTreeMap<(usize, u16), ValueId>,
) -> bool {
    left != right
}

#[cfg(test)]
mod reference_tests {
    use super::*;

    #[test]
    fn branch_disagreement_keeps_incomplete_reference_visible() {
        let left = BTreeMap::from([((3, 0), 1)]);
        let right = BTreeMap::from([((3, 4), 2)]);
        assert!(built_disagrees(&left, &right));
        assert!(!built_disagrees(&left, &left));
    }

    #[test]
    fn overwritten_reference_part_is_not_combined_with_stale_parts() {
        let mut state = State::default();
        state.remember_built(3, 0, 1);
        state.remember_built(3, 4, 2);
        state.remember_built(3, 0, 3);
        assert!(has_pending_reference(&state));
        assert_eq!(state.built, BTreeMap::from([((3, 0), 3)]));
    }

    #[test]
    fn incomplete_reference_is_visible_at_call_boundary() {
        let mut state = State::default();
        state.remember_built(3, 0, 1);
        assert!(has_pending_reference(&state));
    }
}

/// A register both paths agree on, else unknown.
fn keep<T: PartialEq>(mine: &mut Option<T>, theirs: &Option<T>) {
    if mine != theirs {
        *mine = None;
    }
}

impl Vars {
    pub(super) fn version(&self, key: Key) -> u32 {
        self.versions.get(key)
    }

    /// `var` changed to an unknown value: version `version`, and neither
    /// the value nor the condition of its last store held.
    fn invalidate(&mut self, var: usize, version: u32) {
        self.versions.set(Key::Var(var), version);
        self.holders.remove(&var);
        self.bit_holders.remove(&var);
        self.out_across_branch.remove(&var);
    }
}

/// A BOOL in a scratch bit and what wrote it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct ScratchBit {
    pub(super) cond: CondId,
    pub(super) by: Writer,
}

/// What wrote a scratch bit: the order of the operands it is read beside
/// depends on it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Writer {
    /// `=`: the RLO of the terms before what follows, spilled.
    Spill,
    /// A call: a BOOL result or output.
    Call,
}
