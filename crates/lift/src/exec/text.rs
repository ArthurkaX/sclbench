//! Assignments of a STRING constant: the header word, the capacity and the
//! length, then the characters, each four as a double word from the first
//! and the rest one byte at a time (oracle lift192 FB 3760: `s := 'abc'`
//! of a `STRING[12]` is `L W#16#C03; T DIW [AR2,P#0.0]; L B#16#61; T
//! DIB [AR2,P#2.0]; ...`, `s := 'abcdefghi'` two double words and a byte;
//! `s := ''` the header alone, lift193). A STRING's bytes are no value of
//! their own: the moves make one statement or the block is refused.
//!
//! `t := s` of two STRINGs held by value calls SFC 20 with an ANY
//! to each, the target's capacity stored between the two (oracle lift191
//! FC 3756, lift192 FC 3761: `.. T LD 22; L B#16#5; T LB 8; L
//! DW#16#10130001; ..; UC SFC 20`, its RET_VAL in the scratch area and
//! never read). The capacity alone is the mark of the assignment: a call
//! of SFC 20 written as such has none.

mod chars;
mod payload;
pub(super) use chars::TextStage;
pub(super) use payload::{LoadedText, PayloadCopy};

use super::{Machine, Uses, Value, ValueId, call::TEXT_RESULT, scratch::span, state::State};
use crate::{
    ast::{Expr, Stmt},
    error::Reason,
    machine::{
        Arith, At, Bits, CallSite, Callee, Cell, Element, Formal, Function, FunctionKind, Indexed,
        Literal, Num, Pass, Place, PointerBase, Space, TextCell, TextEnd, TextFrom, TextMove,
        TextPart, TextRef, Ty, Within,
    },
};
use sclbench_mc7::{Section, Width};
use std::ops::Range;

/// SFC 20, the block move.
const BLOCK_MOVE: Function = Function {
    kind: FunctionKind::Sfc,
    number: 20,
};

/// RET_VAL of SFC 20, an INT.
const RESULT_BYTES: u16 = 2;

/// A STRING constant the code built in scratch for a call or a copy: its
/// characters and the bytes it spans, header and all, which its consumer
/// spends.
pub(super) struct ScratchText {
    pub(super) chars: Vec<u8>,
    pub(super) extent: Range<u32>,
}

/// The constant a STRING's header began, still filling.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct PendingText {
    owner: TextRef,
    chars: Chars,
}

/// The characters of a constant, moved in order: as many as the header's
/// length.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Chars {
    len: u8,
    chars: Vec<u8>,
}

impl Chars {
    /// The width of the next move: a double word while four or more
    /// characters remain.
    fn next_width(&self) -> Width {
        match usize::from(self.len) - self.chars.len() {
            4.. => Width::Dword,
            _ => Width::Byte,
        }
    }

    /// The next move's characters: the one expected, at the next index.
    fn take(&mut self, first: u8, width: Width, value: u32) -> Result<(), Reason> {
        if usize::from(first) != self.chars.len() + 1 || width != self.next_width() {
            return Err(Reason::Text);
        }
        match width {
            Width::Dword => self.chars.extend(value.to_be_bytes()),
            _ => self
                .chars
                .push(u8::try_from(value).map_err(|_| Reason::Text)?),
        }
        Ok(())
    }

    fn filled(&self) -> bool {
        self.chars.len() == usize::from(self.len)
    }
}

/// What a store through AR1 into a DB asks of the STRING array its
/// address names.
enum Asked {
    /// The part the lowering chose by the DB's first STRING array.
    Part(TextPart),
    /// The access it could not place: its offset from the element.
    Offset(u16, Width),
}

impl Machine<'_> {
    /// `T` into a part of a STRING: a move of a constant's assignment.
    pub(super) fn transfer_text(
        &mut self,
        state: &mut State,
        text: TextCell,
        value: ValueId,
        stmts: &mut Vec<Stmt>,
    ) -> Result<(), Reason> {
        if let Value::Text(source) = &self.nodes[value].value {
            if !source.current(state) {
                return Err(Reason::StaleValue);
            }
            return self.transfer_payload(state, source.cell, text, stmts);
        }
        if text.part == TextPart::Head {
            return self.transfer_head(state, text, value, stmts);
        }
        if self.stored_in_view(state, text) {
            return self.store_in_view(state, text, value, stmts);
        }
        let constant = self.text_constant(value, text.part)?;
        match text.part {
            TextPart::Header => {
                self.end_copy(state)?;
                let capacity = self
                    .frame
                    .text_owner_capacity(text.owner)
                    .ok_or(Reason::Text)?;
                let [max, len] = u16::try_from(constant)
                    .map_err(|_| Reason::Text)?
                    .to_be_bytes();
                if max != capacity || len > max {
                    return Err(Reason::Text);
                }
                state.text = Some(PendingText {
                    owner: text.owner,
                    chars: Chars {
                        len,
                        chars: Vec::new(),
                    },
                });
            }
            TextPart::Chars { first, width } => match state.text.as_mut() {
                Some(pending) if pending.owner == text.owner => {
                    pending.chars.take(first, width, constant)?;
                }
                _ => return Err(Reason::Text),
            },
            TextPart::Max => {
                let owner = self.resolve_text_owner(state, text.owner)?;
                let capacity = self.frame.text_owner_capacity(owner).ok_or(Reason::Text)?;
                if state.text.is_some()
                    || state.text_setup.is_some()
                    || constant != u32::from(capacity)
                {
                    return Err(Reason::Text);
                }
                state.text_setup = Some(owner);
                return Ok(());
            }
            TextPart::Len | TextPart::Head | TextPart::Payload { .. } => return Err(Reason::Text),
        }
        self.complete_text(state, stmts)
    }

    /// Whether a byte store into a STRING is a store into its view
    /// (frame/textview.rs) and no part of a literal's or a copy's moves:
    /// the length, or a character no header move is pending for.
    fn stored_in_view(&self, state: &State, text: TextCell) -> bool {
        let TextRef::Var(var) = text.owner else {
            return false;
        };
        self.frame.has_text_views(var)
            && match text.part {
                TextPart::Len => true,
                TextPart::Chars {
                    width: Width::Byte | Width::Word,
                    ..
                } => state.text.is_none(),
                _ => false,
            }
    }

    /// `view[k] := value`.
    fn store_in_view(
        &mut self,
        state: &mut State,
        text: TextCell,
        value: ValueId,
        stmts: &mut Vec<Stmt>,
    ) -> Result<(), Reason> {
        self.end_copy(state)?;
        let mut uses = Uses::new();
        let target = self.text_view_expr(text.owner, text.part)?;
        let value = self.expr(&state.vars, value, &mut uses)?;
        self.push(state, Stmt::Assign { target, value }, uses, stmts)?;
        self.store(state, text.owner.var());
        Ok(())
    }

    /// The constant a move into `part` stores: a word into the header, a
    /// byte or double word of characters.
    fn text_constant(&self, value: ValueId, part: TextPart) -> Result<u32, Reason> {
        let Value::Const(Literal::Bits { bits, value }) = self.nodes[value].value else {
            return Err(Reason::Text);
        };
        let expected = match part {
            TextPart::Header => Bits::Word,
            TextPart::Chars {
                width: Width::Dword,
                ..
            } => Bits::DWord,
            _ => Bits::Byte,
        };
        if bits == expected {
            Ok(value)
        } else {
            Err(Reason::Text)
        }
    }

    /// The constant as an expression: a literal, or CHAR_TO_STRING of its
    /// one character when the conversion copied the flag before it was
    /// built (oracle lq25a FC50001, FC50017: the same bytes as `'z'` with
    /// the copy; lchs1205 FC39722, FC39762).
    pub(super) fn text_literal(&mut self, chars: Vec<u8>) -> Result<Expr, Reason> {
        if !std::mem::take(&mut self.char_to_string) {
            return Ok(Expr::Text(chars));
        }
        match chars[..] {
            [byte] => Ok(Expr::Call {
                name: "CHAR_TO_STRING",
                args: vec![Expr::Char(byte)],
            }),
            _ => Err(Reason::Text),
        }
    }

    /// The assignment of the constant the moves have filled.
    fn complete_text(&mut self, state: &mut State, stmts: &mut Vec<Stmt>) -> Result<(), Reason> {
        let Some(pending) = state.text.take_if(|pending| pending.chars.filled()) else {
            return Ok(());
        };
        let mut uses = Uses::new();
        let stmt = Stmt::Assign {
            target: self.text_expr(state, pending.owner, &mut uses)?,
            value: self.text_literal(pending.chars.chars)?,
        };
        self.push(state, stmt, uses, stmts)?;
        if let TextRef::Var(var) = pending.owner {
            self.store(state, var);
        }
        if let TextRef::Element(element) = pending.owner {
            self.store(state, element.array);
        }
        Ok(())
    }

    pub(super) fn text_expr(
        &mut self,
        state: &State,
        owner: TextRef,
        uses: &mut Uses,
    ) -> Result<Expr, Reason> {
        match owner {
            TextRef::Var(var) => Ok(Expr::Var(self.frame.name(var).to_owned())),
            TextRef::Element(element) => {
                let access = self.access(state, element)?;
                self.target(&state.vars, &self.accesses[access], uses)
            }
        }
    }

    /// Whether two references are the one STRING: equal, or the element
    /// of one array the capacity store reached by the pointer in AR1 and
    /// the ANY built to it by the pointer's own address, whose subscripts
    /// are the same.
    fn same_text_owner(&self, a: TextRef, b: TextRef) -> bool {
        if a == b {
            return true;
        }
        let (TextRef::Element(a), TextRef::Element(b)) = (a, b) else {
            return false;
        };
        let subscripts = |element: crate::machine::Element| {
            let layout = self.frame.array(element.array)?;
            match element.at {
                At::Value(pointer) => self.sum(pointer)?.addresses(layout),
                At::Offset(pointer) => self.sum(pointer)?.subscripts(layout),
                _ => None,
            }
        };
        a.array == b.array
            && a.absolute == b.absolute
            && subscripts(a).is_some_and(|found| Some(found) == subscripts(b))
    }

    fn resolve_text_owner(&self, state: &State, owner: TextRef) -> Result<TextRef, Reason> {
        match owner {
            TextRef::Element(element) if element.at == At::Pointer => {
                let pointer = state.ar1.ok_or(Reason::ArrayIndex)?;
                self.element_at(element, pointer)
            }
            _ => Ok(owner),
        }
    }

    /// The element of the array holding `element` that `pointer`, a sum of
    /// the formal's address and offsets, addresses.
    fn element_at(&self, mut element: Element, pointer: ValueId) -> Result<TextRef, Reason> {
        let sum = self.sum(pointer).ok_or(Reason::ArrayIndex)?;
        // The pointer is the element's own address, `addresses`', or the
        // one relative to its declaration that a byte store through
        // `[AR1,P#root]` leaves, `subscripts`': they are one for an array
        // that starts its declaration.
        let mut layouts = self
            .frame
            .siblings(element.array)
            .filter(|layout| sum.addresses(layout).is_some() || sum.subscripts(layout).is_some());
        let layout = layouts.next().ok_or(Reason::ArrayIndex)?;
        if layouts.next().is_some() {
            return Err(Reason::ArrayIndex);
        }
        element.array = layout.var;
        element.at = match sum.addresses(layout) {
            Some(_) => At::Value(pointer),
            None => At::Offset(pointer),
        };
        Ok(TextRef::Element(element))
    }

    /// A store through AR1 the lowering took for an element of a scalar
    /// array of a global DB, `T DBW [AR1,P#0.0]`, which is a part of an
    /// element of the DB's ARRAY OF STRING when no scalar array fits the
    /// address in AR1 and exactly one STRING array does (oracle lstl1204
    /// FC35001: the header and characters of `names[j] := 'ab'` beside the
    /// INT array of `recs[].code`).
    pub(super) fn element_as_text(&self, state: &State, cell: Cell) -> Option<Cell> {
        let (db, asked) = match cell {
            Cell::Element(element) if element.at == At::Pointer => {
                let through = element.absolute?;
                let Space::Db(db) = through.space else {
                    return None;
                };
                let sum = self.sum(state.ar1?)?;
                if self
                    .frame
                    .siblings(element.array)
                    .any(|layout| sum.addresses(layout).is_some())
                {
                    return None;
                }
                (db, Asked::Offset(through.byte, through.width))
            }
            // A byte store the lowering could only take for a STRING's,
            // by the DB's first array: the array the address names.
            Cell::Text(TextCell {
                owner: TextRef::Element(element),
                part,
            }) if element.at == At::Pointer && element.absolute.is_none() => {
                let crate::frame::Home::Db(db) = self.frame.array(element.array)?.home else {
                    return None;
                };
                (db, Asked::Part(part))
            }
            _ => return None,
        };
        let sum = self.sum(state.ar1?)?;
        let mut fits = self
            .frame
            .text_arrays_in(db)
            .filter(|layout| sum.addresses(layout).is_some());
        let layout = fits.next()?;
        if fits.next().is_some() {
            return None;
        }
        let part = match asked {
            Asked::Part(part) => self.frame.text_part_fits(layout.var, part)?,
            Asked::Offset(byte, width) => self.frame.element_text_part(layout.var, byte, width)?,
        };
        Some(Cell::Text(TextCell {
            owner: TextRef::Element(Element {
                array: layout.var,
                at: At::Pointer,
                absolute: None,
            }),
            part,
        }))
    }

    /// The element of an ARRAY OF STRING the copy reaches by the offset it
    /// holds in scratch (lower/text.rs): the formal's address plus that
    /// value as the code adds them, or the address in the global DB the
    /// value is.
    fn indexed_owner(&mut self, state: &State, indexed: Indexed) -> Result<TextRef, Reason> {
        let offset = match state.scratch.get(&indexed.index) {
            Some(spill) if spill.width == Width::Dword => spill.value,
            _ => return Err(Reason::ArrayIndex),
        };
        let dint = Ty::Num(Num::DInt);
        let owner = match indexed.within {
            Within::Formal(array) => {
                let base = self.value(Value::Base(PointerBase::Formal(array)), dint);
                let pointer = self.value(
                    Value::Arith {
                        op: Arith::Add,
                        left: base,
                        right: offset,
                    },
                    dint,
                );
                let element = Element {
                    array,
                    at: At::Pointer,
                    absolute: None,
                };
                self.element_at(element, pointer)?
            }
            Within::Db(db) => {
                let sum = self.sum(offset).ok_or(Reason::ArrayIndex)?;
                let mut layouts = self
                    .frame
                    .text_arrays_in(db)
                    .filter(|layout| sum.addresses(layout).is_some());
                let layout = layouts.next().ok_or(Reason::ArrayIndex)?;
                if layouts.next().is_some() {
                    return Err(Reason::ArrayIndex);
                }
                TextRef::Element(Element {
                    array: layout.var,
                    at: At::Value(offset),
                    absolute: None,
                })
            }
        };
        let capacity = self.frame.text_owner_capacity(owner).ok_or(Reason::Text)?;
        match indexed.capacity {
            Some(stored) if stored != capacity => Err(Reason::Text),
            _ => Ok(owner),
        }
    }

    /// The place an ANY staged at `scratch` names, read as a STRING's.
    fn text_named(&self, state: &State, scratch: Option<u16>) -> Result<Place, Reason> {
        let scratch = scratch.ok_or(Reason::Text)?;
        match state.anys.get(&scratch) {
            Some(&place) => Ok(place),
            None => self.indexed_any(state, scratch).map_err(|_| Reason::Text),
        }
    }

    /// The STRING a place names, its capacity telling it is one.
    fn text_ref(&self, named: Place) -> Option<TextRef> {
        match named {
            Place::Cell(Cell::Var(var)) if self.frame.text_capacity(var).is_some() => {
                Some(TextRef::Var(var))
            }
            Place::Cell(Cell::Element(element))
                if self
                    .frame
                    .text_owner_capacity(TextRef::Element(element))
                    .is_some() =>
            {
                Some(TextRef::Element(element))
            }
            _ => None,
        }
    }

    /// The call of SFC 20 a capacity stored into STRING `target` set up:
    /// `target := source` of two STRINGs held by value, each passed by an
    /// ANY, the result left unread in the scratch area.
    pub(super) fn text_copy(
        &mut self,
        state: &mut State,
        target: TextRef,
        site: &CallSite,
        stmts: &mut Vec<Stmt>,
    ) -> Result<(), Reason> {
        if site.callee != Callee::Fc(BLOCK_MOVE) {
            return Err(Reason::Text);
        }
        let mut source = None;
        let mut moved = None;
        let mut result = None;
        for (formal, param) in site.formals() {
            match (formal, param.section, param.pass.clone()) {
                (
                    Formal::Result,
                    _,
                    Pass::Value {
                        place: Place::Cell(Cell::Scratch { offset, .. }),
                        ..
                    },
                ) => {
                    result = Some(offset);
                }
                (Formal::Arg(_), Section::In, Pass::Any { scratch }) => source = Some(scratch),
                (Formal::Arg(_), Section::Out, Pass::Any { scratch }) => moved = Some(scratch),
                _ => return Err(Reason::Text),
            }
        }
        let moved = self
            .text_named(state, moved)
            .ok()
            .and_then(|named| self.text_ref(named));
        let (Some(moved), Some(result)) = (moved, result) else {
            return Err(Reason::Text);
        };
        if !self.same_text_owner(moved, target) {
            return Err(Reason::Text);
        }
        let mut uses = Uses::new();
        let mut spent = None;
        let source_place = self.text_named(state, source)?;
        let value = match source_place {
            // A call's STRING result held in scratch (oracle lift208 FB
            // 3818 `DB3819.s := FC20(..)`).
            Place::Cell(Cell::ScratchText(byte)) => {
                if let Some((value, extent)) = self.scratch_char(state, byte, &mut uses) {
                    spent = Some(extent);
                    value
                } else {
                    let &call = state.texts.get(&byte).ok_or(Reason::Text)?;
                    spent = Some(span(byte, TEXT_RESULT));
                    self.invoke(call, &mut uses)
                }
            }
            source => {
                let source = self.text_ref(source).ok_or(Reason::Text)?;
                self.text_expr(state, source, &mut uses)?
            }
        };
        let stmt = Stmt::Assign {
            target: self.text_expr(state, target, &mut uses)?,
            value,
        };
        self.push(state, stmt, uses, stmts)?;
        Machine::clobbered(state);
        self.forget_scratch(state, span(result, RESULT_BYTES));
        if let Some(extent) = spent {
            self.forget_scratch(state, extent);
        }
        self.store(state, target.var());
        Ok(())
    }

    /// Whole STRING arrays use BYTE-count ANYs and an ignored SFC20 result
    /// (oracle lift375 FC8944, 0x10020200 at offsets 0x08 and 0x24). A whole
    /// `ARRAY OF STRUCT` assignment takes the same SFC20 with a WORD-count
    /// ANY on each side and the same unread result (oracle pr1124d FB24300),
    /// and is the source's own `dst := src` too.
    pub(super) fn text_array_copy(
        &mut self,
        state: &mut State,
        site: &CallSite,
        stmts: &mut Vec<Stmt>,
    ) -> Result<bool, Reason> {
        if site.callee != Callee::Fc(BLOCK_MOVE) {
            return Ok(false);
        }
        let mut source = None;
        let mut target = None;
        let mut result = None;
        for (formal, param) in site.formals() {
            match (formal, param.section, param.pass.clone()) {
                (
                    Formal::Result,
                    _,
                    Pass::Value {
                        place: Place::Cell(Cell::Scratch { offset, .. }),
                        ..
                    },
                ) => result = Some(offset),
                (Formal::Arg(_), Section::In, Pass::Any { scratch }) => {
                    source = state
                        .anys
                        .get(&scratch)
                        .copied()
                        .or_else(|| self.indexed_any(state, scratch).ok())
                }
                (Formal::Arg(_), Section::Out, Pass::Any { scratch }) => {
                    target = state
                        .anys
                        .get(&scratch)
                        .copied()
                        .or_else(|| self.indexed_any(state, scratch).ok())
                }
                _ => return Ok(false),
            }
        }
        let (Some(source), Some(target), Some(result)) = (source, target, result) else {
            return Ok(false);
        };
        if self.returned_words.contains(&result) {
            return Ok(false);
        }
        let (source_expr, target_expr) = match (source, target) {
            (Place::Cell(Cell::Var(source)), Place::Cell(Cell::Var(target)))
                if self.frame.same_text_arrays(source, target)
                    || self.frame.same_struct_arrays(source, target) =>
            {
                (
                    Expr::Var(self.frame.name(source).to_owned()),
                    Expr::Var(self.frame.name(target).to_owned()),
                )
            }
            // A STRUCT assigned a STRUCT of the same declared type, one or
            // both an element of an ARRAY OF STRUCT at a computed index
            // (mega upload FB105: `DB63.mirror := DB8.stats[idx]`).
            _ => {
                let same = match (
                    self.frame.struct_place_shape(source),
                    self.frame.struct_place_shape(target),
                ) {
                    (Some(left), Some(right)) => left == right,
                    _ => false,
                };
                if !same {
                    return Ok(false);
                }
                let mut uses = Uses::new();
                let value = self.any_actual(state, source, &mut uses)?;
                let target_expr = self.any_actual(state, target, &mut uses)?;
                let stmt = Stmt::Assign {
                    target: target_expr,
                    value,
                };
                self.push(state, stmt, uses, stmts)?;
                Machine::clobbered(state);
                self.forget_scratch(state, span(result, RESULT_BYTES));
                if let Some(var) = target.holder() {
                    self.store(state, var);
                }
                return Ok(true);
            }
        };
        let stmt = Stmt::Assign {
            target: target_expr,
            value: source_expr,
        };
        self.push(state, stmt, Uses::new(), stmts)?;
        Machine::clobbered(state);
        self.forget_scratch(state, span(result, RESULT_BYTES));
        if let Some(var) = target.holder() {
            self.store(state, var);
        }
        Ok(true)
    }

    /// `to := from` the compiler's copy loop makes (lower/text.rs).
    pub(super) fn text_move(
        &mut self,
        state: &mut State,
        moved: &TextMove,
        stmts: &mut Vec<Stmt>,
    ) -> Result<(), Reason> {
        self.end_copy(state)?;
        if let Some(index) = moved.index_in_accu {
            let offset = state.accu1.ok_or(Reason::UnknownState)?;
            self.spill(state, index, Width::Dword, offset)?;
        }
        let mut uses = Uses::new();
        let (value, spent) = match moved.from {
            TextFrom::Ref(owner) => (self.text_expr(state, owner, &mut uses)?, None),
            TextFrom::Indexed(indexed) => {
                let owner = self.indexed_owner(state, indexed)?;
                (self.text_expr(state, owner, &mut uses)?, None)
            }
            TextFrom::Scratch(byte) => {
                let text = self.scratch_text(state, byte)?;
                (self.text_literal(text.chars)?, Some(text.extent))
            }
        };
        let target = match moved.to {
            TextEnd::Ref(owner) => owner,
            TextEnd::Indexed(indexed) => self.indexed_owner(state, indexed)?,
        };
        let stmt = Stmt::Assign {
            target: self.text_expr(state, target, &mut uses)?,
            value,
        };
        self.push(state, stmt, uses, stmts)?;
        Machine::clobbered(state);
        let scratch = &moved.scratch;
        self.forget_scratch(state, span(scratch.start, scratch.end - scratch.start));
        if let Some(extent) = spent {
            self.forget_scratch(state, extent);
        }
        self.store(state, target.var());
        Ok(())
    }

    /// The header of an empty STRING[254] the code wrote at scratch byte
    /// `byte`, for a call's STRING result (oracle lift208 FB 3818).
    pub(super) fn empty_text(&self, state: &State, byte: u16) -> Result<(), Reason> {
        const EMPTY: u32 = 0xFE00;
        let spill = state.scratch.get(&byte).ok_or(Reason::Text)?;
        if spill.width == Width::Word && self.text_constant(spill.value, TextPart::Header)? == EMPTY
        {
            Ok(())
        } else {
            Err(Reason::Text)
        }
    }

    /// The constant the code built in scratch from `byte`: the header, then
    /// the characters as into a STRING.
    pub(super) fn scratch_text(&self, state: &State, byte: u16) -> Result<ScratchText, Reason> {
        let spilled = |offset: u16, width: Width, part: TextPart| {
            let spill = state.scratch.get(&offset).ok_or(Reason::Text)?;
            if spill.width != width {
                return Err(Reason::Text);
            }
            self.text_constant(spill.value, part)
        };
        let header = spilled(byte, Width::Word, TextPart::Header)?;
        let [max, len] = u16::try_from(header)
            .map_err(|_| Reason::Text)?
            .to_be_bytes();
        // An anonymous STRING as long as the constant (lift191 FB 3759,
        // lift198 FB 3783).
        if len != max {
            return Err(Reason::Text);
        }
        let mut text = Chars {
            len,
            chars: Vec::new(),
        };
        while !text.filled() {
            let first = u8::try_from(text.chars.len() + 1).map_err(|_| Reason::Text)?;
            let width = text.next_width();
            let offset = byte + 1 + u16::from(first);
            let value = spilled(offset, width, TextPart::Chars { first, width })?;
            text.take(first, width, value)?;
        }
        Ok(ScratchText {
            chars: text.chars,
            extent: span(byte, 2 + u16::from(len)),
        })
    }
}
