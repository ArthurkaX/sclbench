use super::super::{
    Machine, State, Uses, Value,
    state::{Key, Spill},
};
use super::{Binding, Effect};
use crate::{
    ast::Expr,
    error::Reason,
    frame::{ActualWrite, Aggregate, Wanted},
    machine::{BitCell, Cell, Kind, Place, Pointed, TextCell, TextPart, TextRef},
};
use sclbench_mc7::Section;

impl Machine<'_> {
    /// The actual of an argument passed by its value's cell: a temporary
    /// by its address, an element by its subscripts, an input staged in
    /// the scratch area by what it holds; an output's actual is the
    /// variable it is copied into after the call, an in/out's the one it
    /// was copied in from and is copied back into.
    pub(in crate::exec) fn value_argument(
        &mut self,
        state: &State,
        section: Section,
        kind: Kind,
        place: Place,
        uses: &mut Uses,
    ) -> Result<(Expr, Option<Binding>), Reason> {
        Ok(match (section, place) {
            (_, Place::Cell(Cell::Var(var)) | Place::Bit(BitCell::Var(var))) => {
                (Expr::Var(self.frame.name(var).to_owned()), None)
            }
            (_, Place::Cell(Cell::Element(element)) | Place::Bit(BitCell::Element(element))) => {
                let access = self.access(state, element)?;
                (
                    self.target(&state.vars, &self.accesses[access], uses)?,
                    None,
                )
            }
            (Section::In, place) => (self.staged(state, place, kind, uses)?, None),
            (Section::Out, _) => (Expr::Var(String::new()), Some(Binding::Output)),
            (Section::InOut, place) => {
                let actual = self.in_out(state, place, kind, uses)?;
                (actual.clone(), Some(Binding::InOut(actual)))
            }
            _ => return Err(Reason::CallParameter),
        })
    }
    /// Where a STRING result goes: the variable assigned, or an anonymous
    /// STRING[254] the code made empty in scratch for a call or a copy
    /// that reads it (oracle lift208 FB 3818: `L W#16#FE00; T LW 10; ..;
    /// L W#16#0; T LW 266; L DW#16#87000050; T LD 268; UC FC 20 {.., P#L
    /// 266.0}`).
    pub(super) fn text_result(
        &self,
        state: &State,
        scratch: u16,
        aggregate: Aggregate,
    ) -> Result<(Place, Effect), Reason> {
        if let Some(&Pointed::Scratch(byte)) = state.pointers.get(&scratch) {
            self.empty_text(state, byte)?;
            return Ok((Place::Cell(Cell::ScratchText(byte)), Effect::Held(byte)));
        }
        if let Some(&Pointed::Vars(actual)) = state.pointers.get(&scratch)
            && matches!(aggregate, Aggregate::Text { .. })
            && let Some(owner @ TextRef::Element(_)) = actual.text_ref()
        {
            let cell = TextCell {
                owner,
                part: TextPart::Header,
            };
            return Ok((
                Place::Cell(Cell::Text(cell)),
                Effect::Written(ActualWrite::Any(Place::Cell(Cell::Text(cell)))),
            ));
        }
        let var = self.pointee(state, scratch, aggregate, Wanted::Any)?;
        Ok((
            Place::Cell(Cell::Var(var)),
            Effect::Written(ActualWrite::Aggregate(var)),
        ))
    }
    /// The STRUCT, ARRAY or STRING whose pointer is staged at scratch
    /// word `scratch`, for a formal of type `aggregate`.
    pub(in crate::exec) fn pointee(
        &self,
        state: &State,
        scratch: u16,
        aggregate: Aggregate,
        wanted: Wanted<'_>,
    ) -> Result<usize, Reason> {
        match state.pointers.get(&scratch) {
            Some(Pointed::Vars(actual)) if matches!(aggregate, Aggregate::Text { .. }) => {
                actual.of(aggregate)
            }
            Some(Pointed::Vars(actual)) => self.frame.typed_aggregate(*actual, aggregate, wanted),
            _ => None,
        }
        .ok_or(Reason::CallParameter)
    }
    /// An input or in/out staged in the scratch area: what the cell holds,
    /// converted to the formal's type as a store would be: an INT staged
    /// for a WORD input is INT_TO_WORD, which has no code (oracle lift123h
    /// FB 3392: `L #first; L #i; +I; T LW 2; .. UC SFC 24 {P#L 2.0, ..}`).
    fn staged(
        &mut self,
        state: &State,
        place: Place,
        kind: Kind,
        uses: &mut Uses,
    ) -> Result<Expr, Reason> {
        match (place, kind) {
            (
                Place::Cell(cell @ Cell::Scratch { .. }),
                Kind::Num(_) | Kind::Bits(_) | Kind::Time(_) | Kind::Char,
            ) => {
                let value = self.load(state, cell)?;
                let ty = kind.value().ok_or(Reason::Mixed)?;
                // An elementary actual staged in a cell is the variable the
                // code loaded, never the TEMP that holds the same value: a
                // TEMP, or a member of one, is passed by its own address
                // (`P#L 4.0`) whatever the options and the block, `tmpre14 :=
                // inre20; FC(.., b := inre20)` is `L #inre20; T #tmpre14; ..
                // L #inre20; T LD 16` (the pairwise fuzzer, seed 238's
                // FB20503; oracle lift699 FC15583-FC15590, FB15587-FB15590).
                // An FB's static is staged, and in optimized code with the
                // same bytes as the variable it holds (FB15583, FB15585), so
                // it keeps the holder's name; a global DB member is loaded
                // from its own cell (FC15593).
                if let Value::Load { var, version } = self.nodes[value].value
                    && self.nodes[value].ty == ty
                    && state.vars.version(Key::Var(var)) == version
                    && self
                        .holder(&state.vars.holders, value)
                        .is_some_and(|holder| self.frame.is_temp(holder))
                {
                    return Ok(Expr::Var(self.frame.name(var).to_owned()));
                }
                self.converted(state, value, ty, uses)
            }
            (Place::Bit(BitCell::Scratch { byte, bit }), Kind::Bool) => {
                let held = *state
                    .scratch_bits
                    .get(&(byte, bit))
                    .ok_or(Reason::UnknownState)?;
                self.cond(&state.vars, held.cond, uses)
            }
            _ => Err(Reason::CallParameter),
        }
    }
    /// The variable or array element an in/out staged in the scratch area
    /// was copied in from: the one that holds the value, even a constant
    /// (oracle lift15h FB 1736: `keep := 7; ... acc := keep` stages the 7
    /// still in the accumulators). An element by a variable index is
    /// copied back through the pointer computed before the call (oracle
    /// lift69 FB 2675 `L DIW [AR1,P#18.0]; T LW 4; .. UC ..; L LW 4; LAR1
    /// LD 10; T DIW [AR1,P#18.0]`).
    fn in_out(
        &mut self,
        state: &State,
        place: Place,
        kind: Kind,
        uses: &mut Uses,
    ) -> Result<Expr, Reason> {
        if let (
            Place::Cell(Cell::Scratch { offset, .. }),
            Kind::Num(_) | Kind::Bits(_) | Kind::Time(_) | Kind::Char,
        ) = (place, kind)
            && let Some(&Spill { value, .. }) = state.scratch.get(&offset)
            && let Some(var) = self.holder(&state.vars.holders, value)
        {
            return Ok(Expr::Var(self.frame.name(var).to_owned()));
        }
        match self.staged(state, place, kind, uses)? {
            actual @ (Expr::Var(_) | Expr::Index { .. }) => Ok(actual),
            _ => Err(Reason::CallParameter),
        }
    }
}
