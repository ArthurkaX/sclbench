//! The cells an operand names: the variable, element, STRING part or
//! scratch word at an address, and the bit of it, direct or through a
//! pointer (`cell_via`); where a parameter's pointer points (`place`).

use super::{
    Absolute, Address, Aggregate, Aggregates, Found, Frame, Home, Owner, Pointee, area_crossing,
    caller_local,
    layout::{ArrayLayout, Content, Space, bit_address},
    scalar_element, scalar_place,
};
use crate::machine::{At, BitCell, Cell, Element, Kind, Place, TextCell, TextPart, TextRef};
use sclbench_mc7::{
    AddressRegister, Area, DataType, Operand, ParamDescriptor, ParameterRef, Status, Width,
};

impl Frame<'_> {
    /// The variable of `width` at a direct address of `home`, or the
    /// element of an array there; `None` when what is declared there has
    /// another type, or the elements of two arrays lie there.
    pub(super) fn direct(&self, address: Address) -> Option<Found> {
        let Address {
            home,
            byte,
            bit,
            width,
        } = address;
        let space = self.space(home)?;
        let packed = (width == Width::Bit).then_some(bit);
        if width != Width::Bit && bit != 0 {
            return None;
        }
        let mut vars = space
            .vars_at(byte, packed)
            .filter(|&var| Kind::of(self.ty(var)).is_some_and(|kind| kind.fits(width)));
        let var = vars.next();
        if vars.next().is_some() {
            return None;
        }
        let has_slot = space.vars_at(byte, packed).next().is_some();
        // A variable without a scalar kind (an ANY) leaves its bytes to a
        // view over it (lift257 FC4003, lift133 FC3475; liftgate261).
        if let Some(var) = var {
            return Some(Found::Var(var));
        }
        if let Some(text) = self.text_at(space, byte, width) {
            return text.map(Found::Text);
        }
        // Only a view names a narrower part of a scalar (view.rs).
        let mut items = space.items(bit_address(byte, bit), width);
        match (items.next(), items.next()) {
            (None, _) if has_slot => None,
            (None, _) => Some(Found::Free),
            (Some(element), None) => Some(Found::Element(element)),
            (Some(_), Some(_)) => None,
        }
    }

    /// The part of a STRING an access of `width` at `byte` names: `None`
    /// outside every STRING, `Some(None)` for one that names no part, a
    /// double word over the header.
    pub(super) fn text_at(
        &self,
        space: &Space,
        byte: u16,
        width: Width,
    ) -> Option<Option<TextCell>> {
        let held: Vec<_> = space
            .aggregates
            .iter()
            .filter_map(|held| {
                let Aggregate::Text { capacity } = held.kind else {
                    return None;
                };
                let offset = byte.checked_sub(held.slot.byte)?;
                (offset < u16::from(capacity) + 2).then_some((
                    TextRef::Var(held.slot.var),
                    offset,
                    capacity,
                ))
            })
            .collect();
        let address = bit_address(byte, 0);
        let elements = space.all_arrays().filter_map(|array| {
            let Content::Text { capacity } = array.element else {
                return None;
            };
            let (item, bits) = array.locate(address)?;
            if bits % 8 != 0 {
                return None;
            }
            let offset = u16::try_from(bits / 8).ok()?;
            (offset < u16::from(capacity) + 2).then_some((
                TextRef::Element(Element {
                    array: array.var,
                    at: At::Item(item),
                    absolute: None,
                }),
                offset,
                capacity,
            ))
        });
        // A STRING a constant address names in an element of an array of
        // STRUCT is also a declared member of it: the member's own name
        // stands, the projection is for subscripts computed at run time.
        let mut found = if held.is_empty() {
            elements.collect::<Vec<_>>()
        } else {
            held
        }
        .into_iter();
        let (owner, offset, capacity) = found.next()?;
        if found.next().is_some() {
            return None;
        }
        let part = text_part(offset, width, capacity, matches!(owner, TextRef::Var(_)));
        Some(part.map(|part| TextCell { owner, part }))
    }

    /// The home and address of an operand the code reaches by address:
    /// L directly, the instance relative to AR2, an instance DB through
    /// the DB register (lowering qualifies an access with the DB it opened).
    pub(super) fn located(operand: &Operand) -> Option<Address> {
        let at = |home, byte, bit, width| Address {
            home,
            byte,
            bit,
            width,
        };
        match *operand {
            Operand::Qualified { db, ref inner } => match **inner {
                Operand::Cell {
                    area: Area::Db,
                    width,
                    offset,
                } => Some(at(Home::Db(db), offset, 0, width)),
                Operand::Bit {
                    area: Area::Db,
                    byte,
                    bit,
                } => Some(at(Home::Db(db), byte, bit, Width::Bit)),
                _ => None,
            },
            Operand::Local { width, offset } => Some(at(Home::Local, offset, 0, width)),
            Operand::Bit {
                area: Area::L,
                byte,
                bit,
            } => Some(at(Home::Local, byte, bit, Width::Bit)),
            Operand::RegisterIndirect {
                area: Some(Area::Di),
                register: AddressRegister::Ar2,
                width,
                byte,
                bit,
            } => Some(at(Home::Instance, byte, bit, width)),
            _ => Absolute::of(operand).map(|absolute| {
                at(
                    Home::Memory(absolute.memory),
                    absolute.byte,
                    absolute.bit,
                    absolute.width,
                )
            }),
        }
    }

    pub(super) fn indexed_text(&self, operand: &Operand) -> Option<Element> {
        let (db, operand) = match operand {
            Operand::Qualified { db, inner } => (Some(*db), &**inner),
            _ => (None, operand),
        };
        let Operand::RegisterIndirect {
            area: Some(area),
            width: Width::Byte,
            register: AddressRegister::Ar1,
            byte,
            bit: 0,
        } = *operand
        else {
            return None;
        };
        let home = match (area, db) {
            (Area::L, None) => Home::Local,
            (Area::Di, None) => Home::Instance,
            (Area::Db, Some(db)) => Home::Db(db),
            _ => return None,
        };
        self.space(home)?.indexed_text(bit_address(byte, 0))
    }

    /// A part of an element of an ARRAY OF STRING of a global DB, reached
    /// through AR1 which holds the element's address in the DB: `T DBW
    /// [AR1,P#0.0]` the header, `T DBB [AR1,P#2.0]` the characters of a
    /// literal (oracle lstl1204 FC35001: `L W#16#A02; LAR1 LD 2; OPN DB
    /// 35000; T DBW [AR1,P#0.0]; L B#16#61; LAR1 LD 2; T DBB [AR1,P#2.0]`).
    /// Which array of the DB, and so its capacity, follows from the
    /// address in AR1, where execution knows it.
    pub(super) fn indexed_text_part(&self, operand: &Operand) -> Option<TextCell> {
        if let Operand::RegisterIndirect {
            area: Some(area @ (Area::L | Area::Di)),
            width,
            register: AddressRegister::Ar1,
            byte,
            bit: 0,
        } = *operand
        {
            let home = if area == Area::L {
                Home::Local
            } else {
                Home::Instance
            };
            return self
                .space(home)?
                .indexed_text_part(bit_address(byte, 0), width);
        }
        let Operand::Qualified { db, inner } = operand else {
            return None;
        };
        let Operand::RegisterIndirect {
            area: Some(Area::Db),
            width,
            register: AddressRegister::Ar1,
            byte,
            bit: 0,
        } = **inner
        else {
            return None;
        };
        let arrays = &self.space(Home::Db(*db))?.text_arrays;
        let first = arrays.first()?;
        let capacity = arrays
            .iter()
            .filter_map(|array| match array.element {
                Content::Text { capacity } => Some(capacity),
                _ => None,
            })
            .max()?;
        Some(TextCell {
            owner: TextRef::Element(Element {
                array: first.var,
                at: At::Pointer,
                absolute: None,
            }),
            part: text_part(byte, width, capacity, false)?,
        })
    }

    /// Whether `address` is the OK flag's bit: the second after the
    /// temporaries, `L 2.1` after an INT (oracle lift4 FC 1767, lift139
    /// FC 3517), set by every block's prologue `SET; SAVE; = L 2.1`.
    pub(super) fn is_flag(&self, address: Address) -> bool {
        address.home == Home::Local
            && address.width == Width::Bit
            && bit_address(address.byte, address.bit) == self.scratch_bit + 1
    }

    /// Whether `operand` names the OK flag's bit.
    pub(crate) fn names_flag(&self, operand: &Operand) -> bool {
        Frame::located(operand).is_some_and(|address| self.is_flag(address))
    }

    /// The scratch bit the compiler keeps the RLO of an operand in, `n`
    /// places after the OK flag's: `= L 30.2` beside the flag at `L 30.1`
    /// (oracle fz1117n31 FB20011 spills to `L 32.2`, FB20027 to `L 30.2`).
    pub(crate) fn spill_bit(&self, n: usize) -> BitCell {
        let at = self.scratch_bit + 2 + n as u32;
        BitCell::Scratch {
            byte: (at / 8) as u16,
            bit: (at % 8) as u8,
        }
    }

    /// ENO's variable: the BR bit a read names.
    pub(crate) fn eno(&self) -> Option<usize> {
        self.eno
    }

    /// The OK flag's variable.
    pub(crate) fn flag(&self) -> Option<usize> {
        self.flag
    }

    /// Whether a free address is the compiler's scratch area: in L after
    /// the temporaries; the instance has none.
    pub(super) fn scratch(&self, address: Address) -> bool {
        address.home == Home::Local && bit_address(address.byte, address.bit) >= self.scratch_bit
    }

    /// The member of the actual of pointer formal `formal` at an
    /// area-crossing `[AR1,P#byte.bit]`: the formal's prologue loaded AR1
    /// with the pointer to its actual (lift39 FC 2380).
    pub(super) fn through(ar1: Option<Pointee>, operand: &Operand) -> Option<Address> {
        let Some(Pointee::Actual(formal)) = ar1 else {
            return None;
        };
        let (width, byte, bit) = area_crossing(operand)?;
        Some(Address {
            home: Home::Formal(formal),
            byte,
            bit,
            width,
        })
    }

    /// The element of an array of the actual of pointer formal `formal`
    /// at an area-crossing `[AR1,P#byte.bit]` while AR1 holds a pointer
    /// the code computed from the actual's address: `a[k]` of an FC's
    /// `ARRAY[0..3] OF INT` input is `TAR1; L LD 2; +D; LAR1; L W
    /// [AR1,P#0.0]` (oracle lift128 FC 3430).
    pub(super) fn pointee_element(
        &self,
        ar1: Option<Pointee>,
        operand: &Operand,
        width: Width,
    ) -> Option<Element> {
        let Some(Pointee::Element(formal)) = ar1 else {
            return None;
        };
        let (found, byte, bit) = area_crossing(operand)?;
        (found == width)
            .then(|| {
                self.formals
                    .get(&formal)?
                    .indexed(bit_address(byte, bit), width)
            })
            .flatten()
    }

    /// The STRING part an FC's ARRAY OF STRING formal addresses through
    /// AR1 once the code computed the pointer: the element is the pointer's
    /// (resolved when the access executes), the displacement is the
    /// declaration's address and the part's offset in the element (oracle
    /// lift369 FC8901's IN_OUT element copy, lsta1204 `t := arr[i]`).
    pub(super) fn pointee_text(&self, ar1: Option<Pointee>, operand: &Operand) -> Option<TextCell> {
        let Some(Pointee::Element(formal)) = ar1 else {
            return None;
        };
        let (width, byte, bit) = area_crossing(operand)?;
        if bit != 0 {
            return None;
        }
        let mut found = self
            .formals
            .get(&formal)?
            .arrays
            .iter()
            .filter_map(|array| {
                let Content::Text { capacity } = array.element else {
                    return None;
                };
                let offset = byte.checked_sub(u16::try_from(array.root / 8).ok()?)?;
                let part = text_part(offset, width, capacity, false)?;
                Some((array.var, part))
            });
        let (array, part) = found.next()?;
        found.next().is_none().then_some(TextCell {
            owner: TextRef::Element(Element {
                array,
                at: At::Pointer,
                absolute: None,
            }),
            part,
        })
    }

    /// The STRUCT and the ARRAY starting at `byte` of `home`
    /// (`Space::aggregates_at`).
    pub(crate) fn aggregates_at(&self, home: Home, byte: u16) -> Option<Aggregates> {
        let space = self.space(home)?;
        let mut aggregates = space.aggregates_at(byte).unwrap_or_default();
        aggregates.origin = Some((home, byte));
        if let Some(Some(text)) = self.text_at(space, byte, Width::Word)
            && text.part == TextPart::Header
        {
            aggregates.text = Some(text.owner);
        }
        (aggregates.vars().next().is_some()
            || space.aggregates.iter().any(|held| held.slot.byte == byte))
        .then_some(aggregates)
    }

    /// The one declared scalar, ARRAY element, or aggregate beginning at
    /// a staged POINTER address. A POINTER carries no extent, so aliases
    /// at the same address remain ambiguous and are refused.
    pub(crate) fn pointed_at(&self, home: Home, byte: u16, bit: u8) -> Option<Place> {
        self.pointed_at_inner(home, byte, bit, false)
    }

    /// A formal descriptor can name a declared STRUCT member directly.
    /// Other pointer sources keep the stricter top-level scalar rule.
    pub(crate) fn pointed_at_formal(&self, var: usize, byte: u16, bit: u8) -> Option<Place> {
        self.pointed_at_inner(Home::Formal(var), byte, bit, true)
    }

    pub(super) fn pointed_at_inner(
        &self,
        home: Home,
        byte: u16,
        bit: u8,
        allow_members: bool,
    ) -> Option<Place> {
        if self.aggregates_at(home, byte).is_some() {
            return None;
        }
        let mut places = Vec::new();
        for width in [Width::Bit, Width::Byte, Width::Word, Width::Dword] {
            let Some(found) = self.direct(Address {
                home,
                byte,
                bit,
                width,
            }) else {
                continue;
            };
            let place = match found {
                Found::Var(var) => {
                    if !allow_members && matches!(self.vars[var].owner, Owner::Member) {
                        continue;
                    }
                    let Some(kind) = Kind::of(self.ty(var)) else {
                        continue;
                    };
                    scalar_place(var, kind)
                }
                Found::Element(element) => {
                    let Some(kind) = self.array(element.array).and_then(ArrayLayout::kind) else {
                        continue;
                    };
                    scalar_element(element, kind)
                }
                Found::Text(_) | Found::Free => continue,
            };
            if !places.contains(&place) {
                places.push(place);
            }
        }
        match places.as_slice() {
            [place] => Some(*place),
            _ => None,
        }
    }

    /// The first double word of an FB's STRING IN_OUT: STRING_TO_CHAR and
    /// CHAR_TO_STRING read and write the double word at the instance byte
    /// where the IN_OUT's pointer lies, `L DID [AR2,P#4.0]` for the one
    /// after `ci` and `co` (oracle lstr1204 FB26057-FB26083, FB26197-FB26223,
    /// in every capacity and option set). As the head an FC's STRING formal
    /// has, it is the STRING's first double word in the source.
    fn in_out_text_head(&self, address: Address) -> Option<TextCell> {
        if address.home != Home::Instance || address.width != Width::Dword || address.bit != 0 {
            return None;
        }
        let var = self
            .instance
            .pointers
            .iter()
            .find(|slot| slot.byte == address.byte)?
            .var;
        (self.vars[var].ty == DataType::String
            && self.vars[var].section == sclbench_mc7::Section::InOut)
            .then_some(TextCell {
                owner: TextRef::Var(var),
                part: TextPart::Head,
            })
    }

    pub(crate) fn cell(&self, operand: &Operand) -> Option<Cell> {
        self.cell_via(operand, None)
    }

    pub(crate) fn bit_cell(&self, operand: &Operand) -> Option<BitCell> {
        self.bit_cell_via(operand, None)
    }

    /// The cell of an operand, `[AR1,P#k]` in the actual of STRUCT formal
    /// `ar1` when AR1 points at it.
    pub(crate) fn cell_via(&self, operand: &Operand, ar1: Option<Pointee>) -> Option<Cell> {
        if let Some(text) = self.pointee_text(ar1, operand) {
            return Some(Cell::Text(text));
        }
        let address = match Frame::through(ar1, operand) {
            Some(address) => address,
            None => {
                for width in [Width::Byte, Width::Word, Width::Dword] {
                    if let Some(element) = self.pointee_element(ar1, operand, width) {
                        return Some(Cell::Element(element));
                    }
                }
                if let Operand::Parameter(ParameterRef::FcSlot { slot, .. }) = *operand {
                    let declaration = self.declarations.get(slot)?;
                    // `L #sv` of a STRING formal of an FC: the actual's
                    // first double word, which STRING_TO_CHAR and
                    // CHAR_TO_STRING read and write (oracle lstr1204 FC
                    // in/out variants, mega11 FC222 an output).
                    if declaration.ty == DataType::String
                        && matches!(
                            declaration.section,
                            sclbench_mc7::Section::Out | sclbench_mc7::Section::InOut
                        )
                        && self.block == super::BlockType::Fc
                    {
                        return Some(Cell::Text(TextCell {
                            owner: TextRef::Var(slot),
                            part: TextPart::Head,
                        }));
                    }
                    let value = Kind::of(declaration.ty).and_then(Kind::value);
                    return (declaration.section.is_formal() && value.is_some())
                        .then_some(Cell::Var(slot));
                }
                for width in [Width::Byte, Width::Word, Width::Dword] {
                    if let Some(element) = self.indexed(operand, width) {
                        return Some(Cell::Element(element));
                    }
                }
                if let Some(element) = self.indexed_text(operand) {
                    return Some(Cell::Text(TextCell {
                        owner: TextRef::Element(element),
                        part: TextPart::Max,
                    }));
                }
                if let Some(text) = self.indexed_text_part(operand) {
                    return Some(Cell::Text(text));
                }
                Frame::located(operand)?
            }
        };
        if let Some(var) = self.overlay_member(address) {
            return Some(Cell::Var(var));
        }
        if address.width == Width::Bit {
            return None;
        }
        if let Some(text) = self.in_out_text_head(address) {
            return Some(Cell::Text(text));
        }
        match self.direct(address)? {
            Found::Var(var) => Some(Cell::Var(var)),
            Found::Element(element) => Some(Cell::Element(element)),
            Found::Text(text) => Some(Cell::Text(text)),
            Found::Free => self.scratch(address).then_some(Cell::Scratch {
                offset: address.byte,
                width: address.width,
            }),
        }
    }

    /// The bit of an operand, `[AR1,P#k]` in the actual of STRUCT formal
    /// `ar1` when AR1 points at it.
    pub(crate) fn bit_cell_via(&self, operand: &Operand, ar1: Option<Pointee>) -> Option<BitCell> {
        if matches!(operand, Operand::Status(Status::Br)) {
            return self.eno.map(BitCell::Var);
        }
        let address = match Frame::through(ar1, operand) {
            Some(address) => address,
            None => {
                if let Some(element) = self.pointee_element(ar1, operand, Width::Bit) {
                    return Some(BitCell::Element(element));
                }
                if let Operand::Parameter(ParameterRef::FcSlot { slot, .. }) = *operand {
                    let declaration = self.declarations.get(slot)?;
                    return (declaration.section.is_formal() && declaration.ty == DataType::Bool)
                        .then_some(BitCell::Var(slot));
                }
                if let Some(element) = self.indexed(operand, Width::Bit) {
                    return Some(BitCell::Element(element));
                }
                Frame::located(operand)?
            }
        };
        // No overlay view is of bits (`overlay_need`): a bit is no view's.
        if address.width != Width::Bit {
            return None;
        }
        if let Some(flag) = self.flag.filter(|_| self.is_flag(address)) {
            return Some(BitCell::Var(flag));
        }
        match self.direct(address)? {
            Found::Var(var) => Some(BitCell::Var(var)),
            Found::Element(element) => Some(BitCell::Element(element)),
            Found::Text(_) => None,
            Found::Free => self.scratch(address).then_some(BitCell::Scratch {
                byte: address.byte,
                bit: address.bit,
            }),
        }
    }

    /// The scratch word a STRUCT formal's pointer is staged at, by the
    /// parameter pointer to it.
    pub(crate) fn pointer(&self, descriptor: &ParamDescriptor) -> Option<u16> {
        let (offset, 0) = caller_local(descriptor)? else {
            return None;
        };
        let word = Operand::Local {
            width: Width::Word,
            offset,
        };
        matches!(self.cell(&word), Some(Cell::Scratch { .. })).then_some(offset)
    }

    /// The local cell a parameter pointer points to, of the formal's kind:
    /// a temporary of that type, an element of a temporary ARRAY of it
    /// (oracle lift65 FC 2632: `qo := tf[7]` is `P#L 0.6`, `wo := tw[2]`
    /// `P#L 4.0`), or the scratch area.
    pub(crate) fn place(&self, descriptor: &ParamDescriptor, kind: Kind) -> Option<Place> {
        if let Some(place) = self.memory_place(descriptor, kind) {
            return Some(place);
        }
        let (byte, bit) = caller_local(descriptor)?;
        let place = match kind {
            Kind::Bool => Place::Bit(self.bit_cell(&Operand::Bit {
                area: Area::L,
                byte,
                bit,
            })?),
            // A BLOCK_DB actual is a DB's number (Pass::Db).
            Kind::BlockDb => return None,
            Kind::Num(_) | Kind::Bits(_) | Kind::Time(_) | Kind::Char => {
                let ty = kind.value()?;
                let cell = (bit == 0)
                    .then(|| {
                        self.cell(&Operand::Local {
                            width: ty.width()?,
                            offset: byte,
                        })
                    })
                    .flatten()?;
                if let Cell::Var(var) = cell
                    && self.value_ty(var) != Some(ty)
                {
                    return None;
                }
                Place::Cell(cell)
            }
        };
        match place {
            Place::Cell(Cell::Element(element)) | Place::Bit(BitCell::Element(element)) => {
                let layout = self.array(element.array)?;
                (layout.kind() == Some(kind) && matches!(element.at, At::Item(_))).then_some(place)
            }
            _ => Some(place),
        }
    }
}

/// The part of a STRING of `capacity` an access of `width` at `offset` from
/// its start names; `None` for one that names no part. A double word over
/// the header is a part only of a STRING held as a variable (`whole`).
pub(super) fn text_part(offset: u16, width: Width, capacity: u8, whole: bool) -> Option<TextPart> {
    match (offset, width) {
        (0, Width::Word) => Some(TextPart::Header),
        (0, Width::Dword) => whole.then_some(TextPart::Head),
        (0, Width::Byte) => Some(TextPart::Max),
        (1, Width::Byte) => Some(TextPart::Len),
        (1, Width::Word | Width::Dword) => {
            let bytes = if width == Width::Dword { 4 } else { 2 };
            (bytes <= u16::from(capacity) + 1).then_some(TextPart::Payload { width })
        }
        (2.., Width::Byte | Width::Word | Width::Dword) => {
            let bytes = match width {
                Width::Dword => 4,
                Width::Word => 2,
                _ => 1,
            };
            let first = u8::try_from(offset - 1).ok()?;
            (u16::from(first) + bytes - 1 <= u16::from(capacity))
                .then_some(TextPart::Chars { first, width })
        }
        _ => None,
    }
}
