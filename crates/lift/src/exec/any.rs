//! ANY parameters (lower/any.rs): an ANY the code builds or copies names
//! a variable or element, which a call's argument or an ANY variable's
//! assignment prints; the callee may write through it.

use std::collections::BTreeMap;

use super::{Machine, Uses, Value, ValueId, scratch::span, state::State};
use crate::{
    ast::{Expr, Stmt},
    error::Reason,
    frame::{AnyHeader, AnySlot, ArrayLayout, BlockType, Home, ViewLayout, ViewShape, Wanted},
    machine::{
        AnyFrom, Arith, At, BitCell, Bits, Built, Cell, Convert, Element, Kind, Literal, Logic,
        Place, PointerArea, PointerBase, Space, Through,
    },
};

/// The bytes of an ANY.
pub(super) const ANY: u16 = 10;

impl Machine<'_> {
    /// The moves of an ANY: into the scratch area, where a call's list
    /// points, or into a variable of type ANY, an assignment.
    pub(super) fn any_move(
        &mut self,
        state: &mut State,
        from: AnyFrom,
        to: AnySlot,
        stmts: &mut Vec<Stmt>,
    ) -> Result<(), Reason> {
        state.accu1 = None;
        state.accu2 = None;
        state.ar1 = None;
        // The moves may open a DB by its number (lower/any.rs).
        state.db = None;
        let named = match from {
            AnyFrom::Place(place) => place,
            AnyFrom::Scratch(byte) => *state.anys.get(&byte).ok_or(Reason::UnknownState)?,
        };
        match to {
            AnySlot::Scratch(byte) => {
                self.forget_scratch(state, span(byte, ANY));
                state.anys.insert(byte, named);
            }
            AnySlot::Var(var) => {
                let mut uses = Uses::new();
                let value = self.any_actual(state, named, &mut uses)?;
                let stmt = self.assign(var, value);
                self.push(state, stmt, uses, stmts)?;
                self.store(state, var);
                self.instance_arg(state, var, named.holder(), stmts.len() - 1);
            }
        }
        Ok(())
    }

    /// A part of an ANY or of a pointer built in the formal `var` of a
    /// called instance (lower/call.rs): with the last part stored, the
    /// element it names is the formal's argument, as an ANY moved into
    /// the formal whole is.
    pub(super) fn build_reference(
        &mut self,
        state: &mut State,
        var: usize,
        byte: u16,
        built: &Built,
        stmts: &mut Vec<Stmt>,
    ) -> Result<(), Reason> {
        let value = state.accu1.ok_or(Reason::UnknownState)?;
        state.remember_built(var, byte, value);
        let part = |byte: u16| state.built.get(&(var, byte)).copied();
        let named = match built {
            Built::Any => match (part(0), part(4), part(6)) {
                (Some(header), Some(number), Some(pointer)) => {
                    self.indexed_parts(header, number, pointer)?
                }
                _ => return Ok(()),
            },
            Built::Struct { bytes, shape } => {
                let (Some(number), Some(pointer)) = (part(0), part(2)) else {
                    return Ok(());
                };
                let wanted = Wanted::Shape(Some(shape.as_ref()));
                match self.staged_parts_shape(number, pointer, *bytes, wanted) {
                    Ok(named) => named,
                    Err(reason) => {
                        let (actual, holder) = self
                            .formal_view(var, number, pointer, *bytes)
                            .ok_or(reason)?;
                        state.built.retain(|&(of, _), _| of != var);
                        return self.bind_built(
                            state,
                            var,
                            actual,
                            Uses::new(),
                            Some(holder),
                            stmts,
                        );
                    }
                }
            }
        };
        state.built.retain(|&(of, _), _| of != var);
        let mut uses = Uses::new();
        let actual = self.any_actual(state, named, &mut uses)?;
        self.bind_built(state, var, actual, uses, named.holder(), stmts)
    }

    /// The argument built in formal `var` of a called instance.
    fn bind_built(
        &mut self,
        state: &mut State,
        var: usize,
        actual: Expr,
        uses: Uses,
        holder: Option<usize>,
        stmts: &mut Vec<Stmt>,
    ) -> Result<(), Reason> {
        let stmt = self.assign(var, actual);
        self.push(state, stmt, uses, stmts)?;
        self.store(state, var);
        self.instance_arg(state, var, holder, stmts.len() - 1);
        Ok(())
    }

    /// An IN_OUT STRUCT's actual at a constant place of the instance that
    /// no variable of the formal's type starts: the `value` of a view of
    /// that type over the STRUCT or array holding the place, as SCL
    /// requires one type for both (oracle lift405 FB9991, FB9992); and
    /// that holder, which the call writes.
    fn formal_view(
        &mut self,
        var: usize,
        number: ValueId,
        pointer: ValueId,
        bytes: u16,
    ) -> Option<(Expr, usize)> {
        let ty = self.frame.formal_type_of(var)?.clone();
        if !matches!(self.nodes[number].value, Value::InstanceDb) {
            return None;
        }
        let sum = self.sum(pointer)?;
        let instance = BTreeMap::from([(PointerBase::Instance, 1)]);
        if !sum.terms.is_empty() || sum.bases != instance || sum.constant % 16 != 0 {
            return None;
        }
        let byte = u16::try_from(sum.constant / 8).ok()?;
        let base = self.frame.struct_view_base(Home::Instance, byte)?;
        if base.offset + bytes > base.bytes {
            return None;
        }
        let layout = ViewLayout::Padded {
            padding: base.offset,
        };
        let name = self.view_name(base.var, layout, ViewShape::Declared(ty));
        Some((Expr::Var(format!("{name}.value")), base.var))
    }

    /// The actual an ANY names, as SCL writes it.
    pub(super) fn any_actual(
        &mut self,
        state: &State,
        named: Place,
        uses: &mut Uses,
    ) -> Result<Expr, Reason> {
        match named {
            Place::Cell(Cell::Var(var)) | Place::Bit(BitCell::Var(var)) => {
                Ok(Expr::Var(self.frame.name(var).to_owned()))
            }
            Place::Cell(Cell::Through(through)) | Place::Bit(BitCell::Through(through)) => {
                let access = self.through_access(state, through)?;
                self.target(&state.vars, &self.accesses[access], uses)
            }
            Place::Cell(Cell::Element(element)) | Place::Bit(BitCell::Element(element)) => {
                let access = self.access(state, element)?;
                self.target(&state.vars, &self.accesses[access], uses)
            }
            Place::Cell(Cell::Scratch { offset, width }) => {
                let spill = state
                    .scratch
                    .get(&offset)
                    .filter(|spill| spill.width == width)
                    .ok_or(Reason::CallParameter)?;
                self.expr(&state.vars, spill.value, uses)
            }
            Place::ScratchValue { offset, kind } => {
                let spill = state.scratch.get(&offset).ok_or(Reason::CallParameter)?;
                if !kind.fits(spill.width) {
                    return Err(Reason::CallParameter);
                }
                let value = self.expr(&state.vars, spill.value, uses)?;
                let to = kind.value().ok_or(Reason::CallParameter)?;
                match Convert::implicit(self.nodes[spill.value].ty, to)? {
                    Some(convert) => Ok(Expr::Call {
                        name: convert.function(),
                        args: vec![value],
                    }),
                    None => Ok(value),
                }
            }
            _ => Err(Reason::CallParameter),
        }
    }

    /// The element an ANY built at run time names, from what the code
    /// stored at `scratch`: the header, the DB number and the area
    /// pointer, the element's address computed like an array pointer and
    /// marked with its area (`L LD 12; OD DW#16#84000000; T LD 8` for
    /// `DB3837.wv[k]`, oracle lift213 FC 3839; `L DINO` as the number of
    /// an FB's static, FB 3841; area V and no DB for a temporary, FC 3840).
    pub(super) fn indexed_any(&self, state: &State, scratch: u16) -> Result<Place, Reason> {
        let spilled = |byte: u16| state.scratch.get(&byte).map(|spill| spill.value);
        let parts = (spilled(scratch), spilled(scratch + 4), spilled(scratch + 6));
        let (Some(header), Some(number), Some(pointer)) = parts else {
            if let (Some(header), Some(crate::machine::Pointed::Scratch(byte))) =
                (spilled(scratch), state.pointers.get(&(scratch + 4)))
            {
                let header = self
                    .bits_constant(header, Bits::DWord)
                    .and_then(AnyHeader::of)
                    .ok_or(Reason::CallParameter)?;
                let bit = u32::from(*byte) * 8;
                return self
                    .frame
                    .any_local_value(header, crate::frame::Home::Local, bit)
                    .ok_or(Reason::CallParameter);
            }
            if let (Some(header), Some(crate::machine::Pointed::Vars(vars))) =
                (spilled(scratch), state.pointers.get(&(scratch + 4)))
            {
                let header = self
                    .bits_constant(header, Bits::DWord)
                    .and_then(AnyHeader::of)
                    .ok_or(Reason::CallParameter)?;
                let mut vars = vars.vars();
                let var = vars.next().ok_or(Reason::CallParameter)?;
                if vars.next().is_some() {
                    return Err(Reason::CallParameter);
                }
                let layout = self.frame.array(var).ok_or(Reason::CallParameter)?;
                let address = layout.base();
                if let crate::frame::Home::Db(db) = layout.home {
                    if let Some(place) = self.frame.any_actual(header, layout.home, address) {
                        return Ok(place);
                    }
                    return self.absolute_db_any_number(header, db, address);
                }
            }
            return Err(Reason::CallParameter);
        };
        self.indexed_parts(header, number, pointer)
    }

    /// The element an ANY built at run time names, from its header, DB
    /// number and area pointer.
    fn indexed_parts(
        &self,
        header: ValueId,
        number: ValueId,
        pointer: ValueId,
    ) -> Result<Place, Reason> {
        let header = self
            .bits_constant(header, Bits::DWord)
            .and_then(AnyHeader::of)
            .ok_or(Reason::CallParameter)?;
        self.described_place(header, number, pointer)
    }

    /// The place an ANY of `header` names, from its DB number and area
    /// pointer: a constant address or an indexed element.
    fn described_place(
        &self,
        header: AnyHeader,
        number: ValueId,
        pointer: ValueId,
    ) -> Result<Place, Reason> {
        if let Value::Const(Literal::Bits {
            bits: Bits::DWord,
            value,
        }) = self.nodes[pointer].value
        {
            return self.constant_place(header, number, value);
        }
        self.indexed_place(header, number, pointer)
    }

    /// The place a constant area pointer names: a memory area's bit
    /// address, a local address, or a DB's — resolved through the
    /// declaration when the header names no absolute width, else as the
    /// absolute address the ANY holds.
    fn constant_place(
        &self,
        header: AnyHeader,
        number: ValueId,
        value: u32,
    ) -> Result<Place, Reason> {
        let area = PointerArea::of(value & 0xFF00_0000).ok_or(Reason::CallParameter)?;
        if let PointerArea::Memory(memory) = area {
            return self.memory_any_place(header, memory, value & 0x00FF_FFFF);
        }
        if area == PointerArea::Local {
            if let Some(place) = self
                .frame
                .any_actual(header, Home::Local, value & 0x00FF_FFFF)
            {
                return Ok(place);
            }
            return self
                .frame
                .any_local_value(header, Home::Local, value & 0x00FF_FFFF)
                .ok_or(Reason::CallParameter);
        }
        if area == PointerArea::Db {
            // The ANY's width and address are authoritative here. A
            // declared scalar at the same byte may have a different
            // type (or start elsewhere), so resolving through the
            // declaration can reject a valid absolute DB access. A
            // header with no absolute width names a declared place,
            // a row of DATE_AND_TIMEs, `DB9833.grid[2]` as
            // `DW#16#100E0003` (oracle lift389 FC9836).
            let address = value & 0x00FF_FFFF;
            if header.absolute_width().is_none()
                && let Some(home) = self.any_home(number, area)
                && let Some(place) = self.frame.any_actual(header, home, address)
            {
                return Ok(place);
            }
            return self.absolute_db_any(header, number, address);
        }
        Err(Reason::CallParameter)
    }

    /// The place a computed area pointer names: a memory area's constant
    /// bit address, or the one element of the local area or a DB whose
    /// layout the offset addresses.
    fn indexed_place(
        &self,
        header: AnyHeader,
        number: ValueId,
        pointer: ValueId,
    ) -> Result<Place, Reason> {
        // An FB's own static is the instance's address register plus its
        // offset, no area ORed in (as for a STRUCT, `staged_parts_shape`);
        // the optimized `txt` of `DB7100.items[i].text := txt` stages it
        // between TAK pairs (oracle lacc1204 FB7105).
        let (area, offset) = match self.area_and_offset(pointer) {
            Ok(found) => found,
            Err(_) if matches!(self.nodes[number].value, Value::InstanceDb) => {
                (PointerArea::Db, pointer)
            }
            Err(reason) => return Err(reason),
        };
        if let PointerArea::Memory(memory) = area {
            let sum = self.sum(offset).ok_or(Reason::CallParameter)?;
            let address = u32::try_from(sum.constant)
                .ok()
                .filter(|_| sum.terms.is_empty() && sum.bases.is_empty())
                .ok_or(Reason::CallParameter)?;
            return self.memory_any_place(header, memory, address);
        }
        let home = self.any_home(number, area).ok_or(Reason::CallParameter)?;
        let sum = self.sum(offset).ok_or(Reason::ArrayIndex)?;
        let lone = (sum.terms.len() == 1)
            .then(|| self.lone_subscript(offset))
            .flatten();
        let candidates: Vec<_> = self.frame.any_slices(header, home).collect();
        let scalars = self
            .frame
            .any_arrays(header, home)
            .map(|layout| (layout, At::Value(offset)));
        let structs = self.frame.any_structs(header, home).map(|(layout, kept)| {
            let address = offset;
            (layout, At::Struct { address, kept })
        });
        let rows = self
            .frame
            .any_rows(header, home)
            .map(|layout| (layout, At::Row { address: offset }));
        let slices = self.slices(offset, lone, &candidates);
        let mut found = scalars
            .chain(structs)
            .chain(rows)
            .chain(slices)
            .filter(|(layout, _)| sum.addresses(layout).is_some());
        let (first, second) = (found.next(), found.next());
        let (first, second) = outermost(first, second);
        let (Some((layout, at)), None) = (first, second) else {
            // The instance register's own offset is a static's address
            // (`TAR2; + L#32`, oracle lacc1204 FB7105 `txt`).
            let own = home == Home::Instance
                && sum.bases.len() == 1
                && sum.bases.get(&PointerBase::Instance) == Some(&1);
            let constant =
                (first.is_none() && sum.terms.is_empty() && (own || sum.bases.is_empty()))
                    .then(|| u32::try_from(sum.constant).ok())
                    .flatten();
            if let (Some(bit), true) = (constant, own) {
                return self
                    .frame
                    .any_actual(header, home, bit)
                    .ok_or(Reason::ArrayIndex);
            }
            if let (Some(address), Home::Db(_)) = (constant, home) {
                return self.absolute_db_any(header, number, address);
            }
            return constant
                .and_then(|bit| self.frame.any_local_value(header, home, bit))
                .ok_or(Reason::ArrayIndex);
        };
        let element = Element {
            array: layout.var,
            at,
            absolute: None,
        };
        Ok(match (at, layout.kind()) {
            (At::Value(_), Some(Kind::Bool)) => Place::Bit(BitCell::Element(element)),
            _ => Place::Cell(Cell::Element(element)),
        })
    }

    /// The slices of `header`'s arrays the offset may address, of the rank
    /// the one subscript written alone tells.
    fn slices<'a>(
        &self,
        offset: ValueId,
        lone: Option<bool>,
        candidates: &'a [(&'a ArrayLayout, usize)],
    ) -> impl Iterator<Item = (&'a ArrayLayout, At)> + 'a {
        candidates
            .iter()
            // Only where slices of one array of different ranks remain: a
            // row of an ARRAY OF ARRAY, the only candidate, adds `L#-1` too
            // (oracle lift379 FC9430).
            .filter(move |(layout, rank)| {
                let rivals = candidates
                    .iter()
                    .filter(|(other, _)| other.var == layout.var)
                    .count();
                rivals < 2 || lone.is_none_or(|lone| lone == (rank + 1 == layout.dims.len()))
            })
            .map(move |&(layout, rank)| {
                (
                    layout,
                    At::Slice {
                        address: offset,
                        rank,
                    },
                )
            })
    }

    /// Whether the one variable subscript of an index is written alone or
    /// in a group with constant ones, when the code tells: alone, the
    /// optimized code subtracts the lower bound, `b[idx]` as `ITD; L L#1;
    /// -D`; in a group, it adds the constant subscripts' share folded with
    /// the bound, `b[idx, 1]` as `ITD; L L#-1; +D` (oracle lift386 FC9806,
    /// FC9808 of `ARRAY[1..2, 1..1, 1..3] OF INT`, ANYs of one length).
    fn lone_subscript(&self, value: ValueId) -> Option<bool> {
        match self.nodes[value].value {
            Value::Arith { op, left, right } => {
                let widened = matches!(
                    self.nodes[left].value,
                    Value::Convert {
                        convert: Convert::IntToDInt,
                        ..
                    }
                );
                let constant = matches!(
                    self.nodes[right].value,
                    Value::Const(Literal::DInt(c)) if c != 0
                );
                match op {
                    Arith::Sub | Arith::Add if widened && constant => Some(op == Arith::Sub),
                    Arith::Add | Arith::Sub | Arith::Mul => self
                        .lone_subscript(left)
                        .or_else(|| self.lone_subscript(right)),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    /// The absolute I/Q/M scalar an ANY actual names (oracle lift400: BOOL,
    /// BYTE, WORD and DWORD in each of the three areas; lift290 for IW).
    fn memory_any_place(
        &self,
        header: AnyHeader,
        memory: crate::frame::Memory,
        address: u32,
    ) -> Result<Place, Reason> {
        let width = header.absolute_width().ok_or(Reason::CallParameter)?;
        let bit = u8::try_from(address % 8).map_err(|_| Reason::CallParameter)?;
        let bool_width = width == sclbench_mc7::Width::Bit;
        if bit != 0 && !bool_width {
            return Err(Reason::CallParameter);
        }
        let through = Through {
            space: Space::Memory(memory),
            width,
            byte: u16::try_from(address / 8).map_err(|_| Reason::CallParameter)?,
            bit,
            indexed: false,
        };
        Ok(if bool_width {
            Place::Bit(BitCell::Through(through))
        } else {
            Place::Cell(Cell::Through(through))
        })
    }

    /// The element of an ARRAY OF STRUCT a pointer to a STRUCT formal of
    /// `bytes` names, staged at `scratch` as the DB number and the area
    /// pointer: computed like an ANY's, `L W#16#F4F; T LW 4; TAK; T LD
    /// 10; OD DW#16#84000000; T LD 6` for `DB3919.units[i].enc`, or a
    /// constant, `L DW#16#84000100` for `units[2].enc` (oracle lift232 FC
    /// 3921). A
    /// constant one names a STRUCT variable too when another STRUCT starts
    /// at its byte, which only the size tells apart, `DB3928.single.enc`
    /// at the start of `single` (lift233h FC 3931).
    pub(super) fn staged_struct(
        &self,
        state: &State,
        scratch: u16,
        bytes: u16,
        wanted: Wanted<'_>,
    ) -> Result<Place, Reason> {
        let spilled = |byte: u16| state.scratch.get(&byte).map(|spill| spill.value);
        let (Some(number), Some(pointer)) = (spilled(scratch), spilled(scratch + 2)) else {
            return Err(Reason::CallParameter);
        };
        self.staged_parts_shape(number, pointer, bytes, wanted)
    }

    /// DATE_AND_TIME element passed through a dynamic descriptor (lift379 FC9424).
    pub(super) fn staged_datetime(&self, state: &State, scratch: u16) -> Result<Place, Reason> {
        let number = state
            .scratch
            .get(&scratch)
            .ok_or(Reason::CallParameter)?
            .value;
        let pointer = state
            .scratch
            .get(&(scratch + 2))
            .ok_or(Reason::CallParameter)?
            .value;
        let header = AnyHeader::of(0x100E_0001).ok_or(Reason::CallParameter)?;
        self.described_place(header, number, pointer)
    }

    /// The STRING element a staged six-byte reference at `scratch` names:
    /// the DB number word and the area pointer of an ANY without its header
    /// (oracle lift367 FC8701, the second operand of EQ_STRNG).
    pub(super) fn staged_text(&self, state: &State, scratch: u16) -> Result<Place, Reason> {
        let value = |byte: u16| {
            state
                .scratch
                .get(&byte)
                .map(|held| held.value)
                .ok_or(Reason::CallParameter)
        };
        let (number, pointer) = (value(scratch)?, value(scratch + 2)?);
        let header = AnyHeader::one_string();
        // A constant reference names a declared STRING in any home, a DB's
        // too (oracle lift240h FB3955), unlike an ANY whose width is
        // authoritative.
        if let Some(constant) = self.bits_constant(pointer, Bits::DWord) {
            let area = PointerArea::of(constant & 0xFF00_0000).ok_or(Reason::CallParameter)?;
            let home = self.any_home(number, area).ok_or(Reason::CallParameter)?;
            return self
                .frame
                .any_actual(header, home, constant & 0x00FF_FFFF)
                .ok_or(Reason::CallParameter);
        }
        self.described_place(header, number, pointer)
    }

    /// The area and the bit offset of an area pointer built at run time:
    /// `P#area offset` or an offset ORed with the area byte alone
    /// (`OD DW#16#87000000`, oracle lift367 FC8701).
    fn area_and_offset(&self, pointer: ValueId) -> Result<(PointerArea, ValueId), Reason> {
        match self.nodes[pointer].value {
            Value::AreaPointer { area, offset } => Ok((area, offset)),
            Value::BitLogic {
                op: Logic::Or,
                left,
                right,
            } => {
                let area = |value: ValueId| match self.nodes[value].value {
                    Value::Const(Literal::Bits {
                        bits: Bits::DWord,
                        value,
                    }) if value & 0x00FF_FFFF == 0 => PointerArea::of(value & 0xFF00_0000),
                    _ => None,
                };
                match (area(right), area(left)) {
                    (Some(area), _) => Ok((area, left)),
                    (None, Some(area)) => Ok((area, right)),
                    (None, None) => Err(Reason::CallParameter),
                }
            }
            _ => Err(Reason::CallParameter),
        }
    }

    /// The element a pointer to a STRUCT of `bytes` names, from its DB
    /// number and area pointer.
    fn staged_parts_shape(
        &self,
        number: ValueId,
        pointer: ValueId,
        bytes: u16,
        wanted: Wanted<'_>,
    ) -> Result<Place, Reason> {
        let header = AnyHeader::bytes(bytes);
        if let Some(constant) = self.bits_constant(pointer, Bits::DWord) {
            let area = PointerArea::of(constant & 0xFF00_0000).ok_or(Reason::CallParameter)?;
            let home = self.any_home(number, area).ok_or(Reason::CallParameter)?;
            return self
                .frame
                .typed_struct_at(header, home, constant & 0x00FF_FFFF, wanted)
                .ok_or(Reason::CallParameter);
        }
        // An FB's own static by a constant subscript is the instance's
        // address register plus its offset, no area ORed in: `L DINO; T
        // LW 12; TAR2; + L#64; T LD 14` for `slots[2]` (lift232h FB 3927).
        let (area, offset) = match self.nodes[pointer].value {
            Value::AreaPointer { area, offset } => (area, offset),
            _ if matches!(self.nodes[number].value, Value::InstanceDb) => {
                (PointerArea::Db, pointer)
            }
            _ => return Err(Reason::CallParameter),
        };
        let home = self.any_home(number, area).ok_or(Reason::CallParameter)?;
        let sum = self.sum(offset).ok_or(Reason::ArrayIndex)?;
        let mut found = self
            .frame
            .typed_structs(header, home, wanted)
            .filter(|(layout, _)| sum.addresses(layout).is_some());
        let (Some((layout, kept)), None) = (found.next(), found.next()) else {
            return Err(Reason::CallParameter);
        };
        Ok(Place::Cell(Cell::Element(Element {
            array: layout.var,
            at: At::Struct {
                address: offset,
                kept,
            },
            absolute: None,
        })))
    }

    /// DB absolute accesses preserve the ANY's width even when it differs
    /// from the declared DB scalar type (oracle lift333 FC6150).
    fn absolute_db_any(
        &self,
        header: AnyHeader,
        number: ValueId,
        address: u32,
    ) -> Result<Place, Reason> {
        let db = self
            .bits_constant(number, Bits::Word)
            .and_then(|value| u16::try_from(value).ok())
            .ok_or(Reason::CallParameter)?;
        self.absolute_db_any_number(header, db, address)
    }

    fn absolute_db_any_number(
        &self,
        header: AnyHeader,
        db: u16,
        address: u32,
    ) -> Result<Place, Reason> {
        let width = header.absolute_width().ok_or(Reason::CallParameter)?;
        let bit = u8::try_from(address % 8).map_err(|_| Reason::CallParameter)?;
        if bit != 0 && width != sclbench_mc7::Width::Bit {
            return Err(Reason::CallParameter);
        }
        let through = Through {
            space: Space::Db(db),
            width,
            byte: u16::try_from(address / 8).map_err(|_| Reason::CallParameter)?,
            bit,
            indexed: false,
        };
        Ok(if width == sclbench_mc7::Width::Bit {
            Place::Bit(BitCell::Through(through))
        } else {
            Place::Cell(Cell::Through(through))
        })
    }

    /// The home an ANY's DB number and area name: a DB by its number, the
    /// FB's instance by the instance DB's, the caller's temporaries by
    /// area V and no DB.
    fn any_home(&self, number: ValueId, area: PointerArea) -> Option<Home> {
        match (area, &self.nodes[number].value) {
            (PointerArea::Db, Value::InstanceDb) if self.frame.block == BlockType::Fb => {
                Some(Home::Instance)
            }
            (area, _) => match (area, self.bits_constant(number, Bits::Word)?) {
                (PointerArea::Local, 0) => Some(Home::Local),
                (PointerArea::Db, number) if number != 0 => {
                    Some(Home::Db(u16::try_from(number).ok()?))
                }
                _ => None,
            },
        }
    }

    /// The value of a constant bit string of `bits`.
    pub(super) fn bits_constant(&self, value: ValueId, bits: Bits) -> Option<u32> {
        match self.nodes[value].value {
            Value::Const(Literal::Bits { bits: of, value }) if of == bits => Some(value),
            _ => None,
        }
    }
}

type Found<'a> = Option<(&'a ArrayLayout, At)>;

/// Of two places an ANY of one header names, an element of an ARRAY OF
/// STRUCT whole and its first member whole, which share the bytes when the
/// STRUCT has that member alone, the element: an ANY carries no type, and
/// the outermost place is the one SCL writes without a member name
/// (`ta[i] := tb[i]` of 64-byte STRUCTs of one ARRAY member is
/// `L DW#16#10020040` and `(i - 1) * 512`, oracle lq28a FC52000).
fn outermost<'a>(first: Found<'a>, second: Found<'a>) -> (Found<'a>, Found<'a>) {
    match (first, second) {
        (Some((layout, whole @ At::Struct { kept: 0, .. })), Some((other, At::Row { .. })))
        | (Some((other, At::Row { .. })), Some((layout, whole @ At::Struct { kept: 0, .. })))
            if layout.var == other.var =>
        {
            (Some((layout, whole)), None)
        }
        pair => pair,
    }
}
