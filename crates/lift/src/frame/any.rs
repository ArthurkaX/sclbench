//! ANY parameters (oracle lift131, lift133): ten bytes, a header (the S7
//! id 0x10, a type code and a count), the DB number and the area pointer.
//! The compiler builds one for each actual it passes and copies one in
//! three moves; the variable an ANY names follows from its address and,
//! where several start there, from the header.

use super::{
    Address, Aggregate, ArrayLayout, BlockType, Found, Frame, Home, Wanted,
    layout::{DATE_AND_TIME_BITS, bit_address, member_names, span},
};
use crate::{
    machine::{At, BitCell, Bits, Cell, Element, Kind, Num, Place, Temporal},
    shape::extent,
};
use sclbench_mc7::{DataType, Operand, TypeShape, Width};
use std::collections::BTreeSet;

/// The type code of a DATE_AND_TIME, with a count of one: `DB3665.plain`
/// is `L DW#16#100E0001` (oracle lift165 FC 3667).
const DATE_AND_TIME: u8 = 0x0E;

/// The type code of a STRING, with a count of one whatever its capacity:
/// `s2 := s1` of a `STRING[8]` and a `STRING[16]` passes two ANYs `L
/// DW#16#10130001` to SFC 20 (oracle lift189 FB 3750).
const STRING: u8 = 0x13;

/// Ten bytes holding an ANY: a variable of type ANY, or the scratch area.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AnySlot {
    Var(usize),
    Scratch(u16),
}

/// One of the three moves that read or write an ANY: its operand, the
/// byte of the ANY it moves and its width.
pub(crate) struct AnyPart<'o> {
    pub(crate) operand: &'o Operand,
    pub(crate) byte: u16,
    pub(crate) width: Width,
}

/// What an ANY's header says it points at: `count` values of a type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct AnyHeader {
    code: u8,
    count: u16,
}

/// The type code of BYTE, which an ANY to a STRUCT or an ARRAY OF BOOL
/// counts in.
const BYTE: u8 = 0x02;

impl AnyHeader {
    pub(crate) fn one_string() -> Self {
        AnyHeader {
            code: STRING,
            count: 1,
        }
    }

    /// The width of one scalar an absolute I/Q/M address names through an
    /// ANY: `IX`/`IB`/`IW`/`ID` actuals get BOOL/BYTE/WORD/DWORD headers of
    /// count 1 (oracle lift400, each area × width; lift290 for IW).
    pub(crate) fn absolute_width(self) -> Option<sclbench_mc7::Width> {
        use sclbench_mc7::Width;
        if self.count != 1 {
            return None;
        }
        Some(match self.code {
            0x01 => Width::Bit,
            BYTE => Width::Byte,
            0x04 => Width::Word,
            0x06 => Width::Dword,
            _ => return None,
        })
    }

    /// The header of `count` BYTEs, which a STRUCT's is.
    pub(crate) fn bytes(count: u16) -> Self {
        AnyHeader { code: BYTE, count }
    }

    /// The header in the first double word: `DW#16#1005000A` is ten
    /// INTs (lift131 FC 3463).
    pub(crate) fn of(dword: u32) -> Option<Self> {
        let [id, code, high, low] = dword.to_be_bytes();
        (id == 0x10).then_some(AnyHeader {
            code,
            count: u16::from_be_bytes([high, low]),
        })
    }
}

impl Frame<'_> {
    /// The arrays of `home` whose single elements an ANY with `header`
    /// may name: an element passed by a variable subscript is an ANY
    /// built at run time, its header the element's type with a count of
    /// one (`DB3837.wv[k]` is `L DW#16#10040001`, oracle lift213 FC 3839).
    pub(crate) fn any_arrays(
        &self,
        header: AnyHeader,
        home: Home,
    ) -> impl Iterator<Item = &ArrayLayout> {
        let space = self.space(home).filter(|_| header.count == 1);
        let arrays = space.into_iter().flat_map(move |space| {
            // A global DB's STRING arrays take part here only.
            let text = if header.code == STRING {
                space.text_arrays.as_slice()
            } else {
                &[]
            };
            space.arrays.iter().chain(text)
        });
        arrays.filter(move |array| {
            array.kind().and_then(code) == Some(header.code)
                || (header.code == DATE_AND_TIME
                    && matches!(array.element, super::layout::Content::DateAndTime))
                || (header.code == STRING
                    && matches!(array.element, super::layout::Content::Text { .. }))
        })
    }

    /// A STRUCT of an element of an ARRAY OF STRUCT at constant `bit`,
    /// which no variable names: the STRUCT of a projection whose element
    /// starts there, the whole element (oracle lift215 FC 3849,
    /// `DB3847.keys[2]`) or a STRUCT member of it (lift226 FC 3898,
    /// `DB3894.feeds[3].st`).
    fn any_struct_item(&self, header: AnyHeader, home: Home, bit: u32) -> Option<Place> {
        let mut found = self.any_structs(header, home).filter_map(|(array, kept)| {
            let (item, rest) = array.locate(bit)?;
            (rest == 0).then_some(Element {
                array: array.var,
                at: At::StructItem { item, kept },
                absolute: None,
            })
        });
        match (found.next(), found.next()) {
            (Some(element), None) => Some(Place::Cell(Cell::Element(element))),
            _ => None,
        }
    }

    /// The STRUCTs in the elements of the ARRAYs OF STRUCT of `home` that
    /// an ANY with `header` may name, each as the projection of its first
    /// member and how many names of that member's path it keeps. The
    /// whole element keeps none, its bytes its step in the innermost
    /// dimension (`DB3837.arr[k]` of a STRUCT of an INT and a WORD is `L
    /// DW#16#10020004`, oracle lift213 FC 3839); a STRUCT member keeps its
    /// own names, its bytes its members' rounded up to a word
    /// (`DB3894.feeds[i].st` of 16 BOOLs is `L DW#16#10020002`, lift226 FC
    /// 3895). Only the projection of the member at the STRUCT's start
    /// resolves the address. An ANY carries no type, so a STRUCT and the
    /// members at its start with the same size name the same bytes: the
    /// outermost is taken, unlike a typed formal (lift376 FC9128), which
    /// must tell them apart by shape.
    pub(crate) fn any_structs(
        &self,
        header: AnyHeader,
        home: Home,
    ) -> impl Iterator<Item = (&ArrayLayout, usize)> {
        let mut last = None;
        self.typed_structs(header, home, Wanted::Any)
            .filter(move |(array, _)| {
                let fresh = last != Some(array.var);
                last = Some(array.var);
                fresh
            })
    }
}

impl Frame<'_> {
    /// The STRUCT places of `home` an ANY with `header` may name among the
    /// elements of its ARRAYs OF STRUCT, each as the projection of its first
    /// member and how many names of that member's path it keeps. The whole
    /// element keeps none, its bytes its step in the innermost dimension
    /// (`DB3837.arr[k]` of a STRUCT of an INT and a WORD is `L
    /// DW#16#10020004`, oracle lift213 FC 3839); a STRUCT member keeps its
    /// own names, its bytes its members' rounded up to a word
    /// (`DB3894.feeds[i].st` of 16 BOOLs is `L DW#16#10020002`, lift226 FC
    /// 3895). A projection carries the declared type of each prefix, so a
    /// typed formal takes exactly its own shape (lift376 FC9128, lift382)
    /// and an ANY, which carries no type, keeps the outermost place of one
    /// array.
    pub(crate) fn typed_structs<'a>(
        &'a self,
        header: AnyHeader,
        home: Home,
        wanted: Wanted<'a>,
    ) -> impl Iterator<Item = (&'a ArrayLayout, usize)> + 'a {
        let arrays = self
            .space(home)
            .filter(|_| header.code == BYTE)
            .map_or(&[][..], |space| space.arrays.as_slice());
        arrays.iter().flat_map(move |array| {
            let names = member_names(&array.groups).unwrap_or_default();
            let bits = u32::from(header.count) * 8;
            if names.is_empty() {
                return self
                    .outer_element_bits(array)
                    .filter(|&size| size == bits && wanted.matches(None))
                    .map(|_| (array, 0))
                    .into_iter()
                    .collect::<Vec<_>>();
            }
            (0..names.len())
                .filter_map(move |kept| {
                    let size = if kept == 0 {
                        *array.factors.last()?
                    } else {
                        struct_bits(self, arrays, array, &names[..kept])?
                    };
                    if size != bits {
                        return None;
                    }
                    let shape = array
                        .member_shapes
                        .get(kept)
                        .and_then(|shape| shape.as_deref());
                    wanted.matches(shape).then_some((array, kept))
                })
                .collect::<Vec<_>>()
        })
    }

    /// A constant STRUCT reference can name a declaration or an array
    /// element/member at the same address (lift382 FC9703–FC9705).
    pub(crate) fn typed_struct_at(
        &self,
        header: AnyHeader,
        home: Home,
        bit: u32,
        wanted: Wanted<'_>,
    ) -> Option<Place> {
        let space = self.space(home)?;
        let direct = space.aggregates.iter().filter_map(|held| {
            if held.kind != Aggregate::Struct || bit_address(held.slot.byte, 0) != bit {
                return None;
            }
            let shape = held.shape.as_deref()?;
            if !wanted.matches(Some(shape)) {
                return None;
            }
            if crate::shape::struct_bytes(shape).map(AnyHeader::bytes) != Some(header) {
                return None;
            }
            Some((Place::Cell(Cell::Var(held.slot.var)), Some(shape)))
        });
        let elements = self
            .typed_structs(header, home, wanted)
            .filter_map(|(array, kept)| {
                let (item, rest) = array.locate(bit)?;
                if rest != 0 {
                    return None;
                }
                let shape = array
                    .member_shapes
                    .get(kept)
                    .and_then(|shape| shape.as_deref());
                Some((
                    Place::Cell(Cell::Element(Element {
                        array: array.var,
                        at: At::StructItem { item, kept },
                        absolute: None,
                    })),
                    shape,
                ))
            });
        // A DB member and the projected element naming it are one place
        // (oracle lift232h FC3925): of one declared type at one address,
        // where several of an unknown type are refused.
        let mut candidates = direct.chain(elements);
        let (first, shape) = candidates.next()?;
        let mut others = candidates.peekable();
        (others.peek().is_none() || shape.is_some() && others.all(|(_, other)| other == shape))
            .then_some(first)
    }
}
impl Frame<'_> {
    /// The ARRAY members of the elements of ARRAYs OF STRUCT of `home`
    /// an ANY with `header` may name whole, each as the projection of the
    /// member's elements: the header is the member's, the type of its
    /// elements and their count, `rec[k].body` of `body : ARRAY[1..64] OF
    /// BYTE` is `L DW#16#10020040` (oracle lift271 FB 4051). An ARRAY OF
    /// BOOL member is not probed.
    pub(crate) fn any_rows(
        &self,
        header: AnyHeader,
        home: Home,
    ) -> impl Iterator<Item = &ArrayLayout> {
        let arrays = self
            .space(home)
            .map_or(&[][..], |space| space.arrays.as_slice());
        arrays
            .iter()
            .filter(move |array| row_header(array) == Some(header))
    }

    /// Contiguous trailing dimensions named by an ANY (lift379 FC9430).
    /// A count of one is an element (`any_arrays`). Dimensions of one
    /// index leave the count unchanged, but the slices of the same count
    /// compile differently (lift386: `b[idx]` subtracts 1, `b[idx, 1]`
    /// adds -1), so both stay candidates and the caller refuses them.
    pub(crate) fn any_slices(
        &self,
        header: AnyHeader,
        home: Home,
    ) -> impl Iterator<Item = (&ArrayLayout, usize)> {
        let arrays = self
            .space(home)
            .map_or(&[][..], |space| space.arrays.as_slice());
        arrays.iter().flat_map(move |array| {
            let eligible = matches!(array.groups.as_slice(), [group] if group.member.is_empty());
            (1..array.dims.len())
                .filter_map(move |rank| {
                    // Rows of DATE_AND_TIMEs too, `DB9833.grid[idx]`
                    // (lift389 FC9836: `L DW#16#100E0003`).
                    let element = match array.element {
                        super::layout::Content::Scalar(Kind::Bool) => return None,
                        super::layout::Content::Scalar(kind) => code(kind)?,
                        super::layout::Content::DateAndTime => DATE_AND_TIME,
                        super::layout::Content::Text { .. } => return None,
                    };
                    let count = array.dims[array.dims.len() - rank..]
                        .iter()
                        .map(|&dim| extent(dim))
                        .product::<u32>();
                    if count == 1 {
                        return None;
                    }
                    let candidate = AnyHeader {
                        code: element,
                        count: u16::try_from(count).ok()?,
                    };
                    (eligible && candidate == header).then_some((array, rank))
                })
                .collect::<Vec<_>>()
        })
    }

    /// A trailing slice of a multidimensional ARRAY at constant `bit`,
    /// `DB9833.grid[2]` (lift389 FC9836): the slice whose first element
    /// is there, when one alone is.
    fn any_slice_item(&self, header: AnyHeader, home: Home, bit: u32) -> Option<Place> {
        let mut found = self.any_slices(header, home).filter_map(|(array, rank)| {
            let (item, rest) = array.locate(bit)?;
            let inner = array.dims.len().checked_sub(rank)?;
            let first = array.subscripts(item)[inner..]
                .iter()
                .zip(&array.dims[inner..])
                .all(|(subscript, dim)| *subscript == i32::from(dim.lower));
            (rest == 0 && first).then_some(Element {
                array: array.var,
                at: At::SliceItem { item, rank },
                absolute: None,
            })
        });
        match (found.next(), found.next()) {
            (Some(element), None) => Some(Place::Cell(Cell::Element(element))),
            _ => None,
        }
    }

    /// An ARRAY member of an element of an ARRAY OF STRUCT at constant
    /// `bit`, `rec[2].body` (lift271 FB 4053): the projection whose
    /// member's first element is there.
    fn any_row_item(&self, header: AnyHeader, home: Home, bit: u32) -> Option<Place> {
        let mut found = self.any_rows(header, home).filter_map(|array| {
            let (item, rest) = array.locate(bit)?;
            let rank = array.groups.last()?.rank;
            let inner = array.dims.len().checked_sub(rank)?;
            let first = array.subscripts(item)[inner..]
                .iter()
                .zip(&array.dims[inner..])
                .all(|(subscript, dim)| *subscript == i32::from(dim.lower));
            (rest == 0 && first).then_some(Element {
                array: array.var,
                at: At::RowItem { item },
                absolute: None,
            })
        });
        match (found.next(), found.next()) {
            (Some(element), None) => Some(Place::Cell(Cell::Element(element))),
            _ => None,
        }
    }
}

/// The header of an ANY to the whole ARRAY member whose elements
/// projection `array` takes: the elements of the last group's dimensions.
fn row_header(array: &ArrayLayout) -> Option<AnyHeader> {
    let [_, .., last] = array.groups.as_slice() else {
        return None;
    };
    if let Some(shape) = array.struct_row_shape() {
        return struct_row_header(array, &shape);
    }
    let kind = array.kind().filter(|&kind| kind != Kind::Bool)?;
    if !last.member.is_empty() {
        return None;
    }
    let inner = array.dims.len().checked_sub(last.rank)?;
    let count = array.dims[inner..]
        .iter()
        .map(|&dim| extent(dim))
        .product::<u32>();
    Some(AnyHeader {
        code: code(kind)?,
        count: u16::try_from(count).ok()?,
    })
}

/// The header of an ANY to a whole row of STRUCTs, `DB1.stations[2].valves`
/// of six 14-byte elements is BYTE × 84 (oracle mega11 FC152): the bytes
/// of the elements, which the declared element's size gives; the step of
/// the row's last dimension must be that size, else the projection is not
/// the row the shape says.
fn struct_row_header(array: &ArrayLayout, shape: &TypeShape) -> Option<AnyHeader> {
    let TypeShape::Array { bounds, element } = shape else {
        return None;
    };
    let size = crate::shape::struct_bytes(element)?;
    let step = *array.factors.last()?;
    if step != 0 && step != u32::from(size) * 8 {
        return None;
    }
    let count = bounds.iter().map(|&dim| extent(dim)).product::<u32>();
    Some(AnyHeader::bytes(
        u16::try_from(count.checked_mul(u32::from(size))?).ok()?,
    ))
}

/// The bits of the STRUCT `prefix` names in the elements `array` is a
/// projection of, when `array` takes its first member: from that member
/// to the end of the last, rounded up to a word; an ARRAY member ends
/// after its last element (a member of WORDs, BYTEs and ARRAYs OF BYTE is `L DW#16#10020040`, oracle
/// lift278 FB 4081).
fn struct_bits(
    frame: &Frame<'_>,
    arrays: &[ArrayLayout],
    array: &ArrayLayout,
    prefix: &[&str],
) -> Option<u32> {
    let outer = &array.groups[..array.groups.len() - 1];
    let mut end = array.base;
    for other in arrays {
        let same = other.home == array.home
            && frame.name(other.var) == frame.name(array.var)
            && other.dims.starts_with(&array.dims)
            && other.factors.starts_with(&array.factors)
            && other.groups.len() >= array.groups.len()
            && other.groups[..outer.len()] == *outer
            && other.groups[outer.len()].rank == array.groups[outer.len()].rank;
        if !same {
            continue;
        }
        let path = other.groups[outer.len()]
            .member
            .split('.')
            .filter(|name| !name.is_empty())
            .collect::<Vec<_>>();
        if !path.starts_with(prefix) {
            continue;
        }
        if other.base < array.base {
            return None;
        }
        let rank = array.dims.len();
        let inner = span(
            other.dims.get(rank..)?,
            other.factors.get(rank..)?,
            other.element.bits(),
        );
        end = end.max(other.base + inner);
    }
    Some((end - array.base).div_ceil(16) * 16)
}

/// BYTE count of all aligned elements, including padding after odd sizes.
fn text_array_header(capacity: u8, count: u32) -> Option<AnyHeader> {
    let stride = (u32::from(capacity) + 2).next_multiple_of(2);
    Some(AnyHeader::bytes(
        u16::try_from(count.checked_mul(stride)?).ok()?,
    ))
}

/// The type code of `kind` (lift133 FC 3471, each type alone).
fn code(kind: Kind) -> Option<u8> {
    Some(match kind {
        Kind::Bool => 0x01,
        Kind::Bits(Bits::Byte) => BYTE,
        Kind::Char => 0x03,
        Kind::Bits(Bits::Word) => 0x04,
        Kind::Num(Num::Int) => 0x05,
        Kind::Bits(Bits::DWord) => 0x06,
        Kind::Num(Num::DInt) => 0x07,
        Kind::Num(Num::Real) => 0x08,
        Kind::Time(Temporal::Date) => 0x09,
        Kind::Time(Temporal::TimeOfDay) => 0x0A,
        Kind::Time(Temporal::Time) => 0x0B,
        Kind::Time(Temporal::S5Time) => 0x0C,
        Kind::BlockDb => return None,
    })
}

/// The kinds an ANY to one value names.
const SCALARS: [Kind; 12] = [
    Kind::Bool,
    Kind::Bits(Bits::Byte),
    Kind::Char,
    Kind::Bits(Bits::Word),
    Kind::Num(Num::Int),
    Kind::Bits(Bits::DWord),
    Kind::Num(Num::DInt),
    Kind::Num(Num::Real),
    Kind::Time(Temporal::Date),
    Kind::Time(Temporal::TimeOfDay),
    Kind::Time(Temporal::Time),
    Kind::Time(Temporal::S5Time),
];

impl Frame<'_> {
    /// Whether `var` is an ANY.
    pub(crate) fn is_any(&self, var: usize) -> bool {
        self.ty(var) == DataType::Any
    }

    /// The ANY the moves `parts` read or write: each in the one home at
    /// its byte from the ANY's start, which is a variable of type ANY or
    /// the scratch area.
    pub(crate) fn any_slot(&self, parts: &[AnyPart<'_>]) -> Option<AnySlot> {
        let mut start = None;
        for part in parts {
            let at = Frame::located(part.operand)?;
            if at.width != part.width || at.bit != 0 {
                return None;
            }
            let first = (at.home, at.byte.checked_sub(part.byte)?);
            if *start.get_or_insert(first) != first {
                return None;
            }
        }
        let (home, byte) = start?;
        if let Some(var) = self.space(home)?.var_at(byte, None) {
            return self.is_any(var).then_some(AnySlot::Var(var));
        }
        let address = Address {
            home,
            byte,
            bit: 0,
            width: Width::Byte,
        };
        self.scratch(address).then_some(AnySlot::Scratch(byte))
    }

    /// What an ANY with `header` that points at bit `bit` of `home` names:
    /// the one variable or element starting there of the type and count
    /// the header gives, or the one holding all others that do.
    pub(crate) fn any_actual(&self, header: AnyHeader, home: Home, bit: u32) -> Option<Place> {
        if let Some(text) = self.any_scratch_text(header, home, bit) {
            return Some(text);
        }
        let found = self
            .any_scalar(header, home, bit)
            .into_iter()
            .chain(self.any_held_element(header, home, bit))
            .chain(self.any_aggregates(header, home, bit))
            .chain(self.any_struct_item(header, home, bit))
            .chain(self.any_row_item(header, home, bit))
            .chain(self.any_slice_item(header, home, bit))
            .collect::<Vec<_>>();
        match found.as_slice() {
            [place] => Some(*place),
            _ => self
                .enclosing(&found, header, home)
                .or_else(|| self.any_local_value(header, home, bit)),
        }
    }

    /// A STRING or DATE_AND_TIME element is a typed aggregate place; a
    /// STRING's ANY code and count are independent of its declared
    /// capacity (oracle lift369 FC8901), a DATE_AND_TIME's are `0x0E` and
    /// one (lift389 FC9834, `sx.arr[2]`).
    fn any_held_element(&self, header: AnyHeader, home: Home, bit: u32) -> Option<Place> {
        if header.count != 1 || !bit.is_multiple_of(8) {
            return None;
        }
        let space = self.space(home)?;
        // A DB lists each element of its ARRAY OF DATE_AND_TIME as a
        // member of its own, which names the place already (oracle lift389
        // FC9835, `FC9830(st := DB9833.rec.arr[1])`).
        let listed = space.aggregates.iter().any(|held| {
            held.kind == Aggregate::DateAndTime && bit_address(held.slot.byte, 0) == bit
        });
        // A STRING member of an element is one the declaration lists too: its
        // own name stands, the projection is for computed subscripts.
        let named = space.aggregates.iter().any(|held| {
            matches!(held.kind, Aggregate::Text { .. }) && bit_address(held.slot.byte, 0) == bit
        });
        let mut found = space.arrays.iter().filter_map(|array| {
            let held = match array.element {
                super::layout::Content::DateAndTime if listed => false,
                super::layout::Content::Text { .. } if named => false,
                super::layout::Content::Text { .. } => header.code == STRING,
                super::layout::Content::DateAndTime => header.code == DATE_AND_TIME,
                super::layout::Content::Scalar(_) => false,
            };
            if !held {
                return None;
            }
            let (item, offset) = array.locate(bit)?;
            (offset == 0).then_some(Place::Cell(Cell::Element(Element {
                array: array.var,
                at: At::Item(item),
                absolute: None,
            })))
        });
        let place = found.next()?;
        found.next().is_none().then_some(place)
    }

    /// An input expression passed through an ANY is stored in the compiler's
    /// local scratch area and named by its V-area pointer (oracle lift279
    /// FC4087: `T LW 12; ... L DW#16#87000060`).
    pub(crate) fn any_local_value(&self, header: AnyHeader, home: Home, bit: u32) -> Option<Place> {
        if home != Home::Local || header.count != 1 {
            return None;
        }
        let kind = SCALARS
            .into_iter()
            .find(|&kind| code(kind) == Some(header.code))?;
        let width = kind
            .value()
            .and_then(crate::machine::Ty::width)
            .unwrap_or(Width::Bit);
        let address = Address {
            home,
            byte: u16::try_from(bit / 8).ok()?,
            bit: u8::try_from(bit % 8).ok()?,
            width,
        };
        (address.bit == 0 && kind.value().is_some() && self.scratch(address)).then_some(
            Place::ScratchValue {
                offset: address.byte,
                kind,
            },
        )
    }

    /// The formal of an FC an ANY with `header` names, by its place among
    /// the formals: the compiler passes its pointer, `L W#16#0; T LW 12; L
    /// P##dout; T LD 14` (lift229 FC 3907). An input is no actual of an
    /// IN_OUT ANY, which SCL rejects.
    pub(crate) fn any_formal(&self, header: AnyHeader, index: usize) -> Option<Place> {
        if self.block != BlockType::Fc || header.count != 1 {
            return None;
        }
        let var = self.formal_at(index)?;
        let kind = Kind::of(self.ty(var))?;
        (code(kind)? == header.code).then_some(match kind {
            Kind::Bool => Place::Bit(BitCell::Var(var)),
            _ => Place::Cell(Cell::Var(var)),
        })
    }

    /// The ARRAY or STRUCT IN_OUT of an FB whose pointer slot the code
    /// copies into an ANY as it stands: the DB number word at the slot's
    /// byte and the area pointer after it (`L DIW [AR2,P#2.0]; T LW 6; L
    /// DID [AR2,P#4.0]; T LD 8`, oracle lblk1204b FB 32115). Nothing else
    /// reads the slot as a value, and the header must be the aggregate's.
    pub(crate) fn any_in_out(
        &self,
        header: AnyHeader,
        word: &Operand,
        dword: &Operand,
    ) -> Option<Place> {
        let (word, dword) = (Frame::located(word)?, Frame::located(dword)?);
        let whole =
            |at: &Address, width| at.home == Home::Instance && at.width == width && at.bit == 0;
        if self.block != BlockType::Fb
            || !whole(&word, Width::Word)
            || !whole(&dword, Width::Dword)
            || dword.byte != word.byte + 2
        {
            return None;
        }
        let var = self
            .instance
            .pointers
            .iter()
            .find(|slot| slot.byte == word.byte)?
            .var;
        matches!(self.ty(var), DataType::Array | DataType::Struct)
            .then_some(())
            .filter(|_| self.any_header(Home::Instance, var) == Some(header))?;
        Some(Place::Cell(Cell::Var(var)))
    }

    /// The array element an ANY with `header` names at bit `bit` of `home`
    /// when the code loaded `loaded` before building it: debug code loads
    /// an element by a constant subscript, not a whole ARRAY at the same
    /// bytes (`lower::any`, oracle lift228h FC 3903).
    pub(crate) fn any_loaded_element(
        &self,
        header: AnyHeader,
        home: Home,
        bit: u32,
        loaded: &Operand,
    ) -> Option<Place> {
        let at = Frame::located(loaded)?;
        if at.home != home || u32::from(at.byte) * 8 + u32::from(at.bit) != bit {
            return None;
        }
        match self.any_scalar(header, home, bit)? {
            place @ (Place::Cell(Cell::Element(_)) | Place::Bit(BitCell::Element(_))) => {
                Some(place)
            }
            _ => None,
        }
    }

    /// The anonymous STRING in scratch that took a call's result, copied
    /// by SFC 20 into the STRING assigned (oracle lift208 FB 3818: `L
    /// DW#16#10130001; T LD 276; L W#16#0; T LW 280; L DW#16#87000050; T
    /// LD 282` names `L 10`).
    fn any_scratch_text(&self, header: AnyHeader, home: Home, bit: u32) -> Option<Place> {
        let address = Address {
            home,
            byte: u16::try_from(bit / 8).ok()?,
            bit: 0,
            width: Width::Byte,
        };
        (header.code == STRING
            && header.count == 1
            && bit.is_multiple_of(8)
            && self.scratch(address))
        .then_some(Place::Cell(Cell::ScratchText(address.byte)))
    }

    /// Of STRUCTs starting at one byte with one header, the one holding
    /// the others: an ANY names bytes, and `st` and its only member
    /// `st.lhs` are the same two (oracle lift137 FB 3509). The outer one
    /// is the actual whose writes cover the others'. An ARRAY of one
    /// element and that element are the same bytes too, `aws : ARRAY[1..1]
    /// OF WORD` and `aws[1]`, both `L DW#16#10040001` at one address and
    /// compiled alike (lift224 FC 3888, FC 3889): the ARRAY holds its element.
    /// The outer one names these bytes only when its own header is the
    /// ANY's; otherwise an element of an ARRAY OF STRUCT and the row of
    /// BYTEs it holds are the same bytes, and the element holds the row:
    /// `DB13081.nest.sb[2]` with `sb[2].bt : ARRAY[1..8] OF BYTE` is BYTE ×
    /// 8, where the whole `nest.sb` is BYTE × 16 (oracle lift535 FC13085).
    fn enclosing(&self, found: &[Place], header: AnyHeader, home: Home) -> Option<Place> {
        let vars = found
            .iter()
            .map(|place| match place {
                Place::Cell(Cell::Var(var)) => Some(*var),
                Place::Cell(Cell::Element(Element {
                    array,
                    absolute: None,
                    ..
                })) => Some(*array),
                _ => None,
            })
            .collect::<Option<Vec<_>>>()?;
        let outer = vars.iter().copied().find(|&outer| {
            let members = self.with_members(outer).collect::<BTreeSet<_>>();
            vars.iter().all(|var| members.contains(var))
        })?;
        if self.any_header(home, outer) == Some(header) {
            return Some(Place::Cell(Cell::Var(outer)));
        }
        let mut items = found.iter().filter(|place| {
            matches!(
                place,
                Place::Cell(Cell::Element(Element {
                    at: At::StructItem { .. },
                    ..
                }))
            )
        });
        let item = items.next()?;
        items.next().is_none().then_some(*item)
    }

    /// The variable or array element of one value of the header's type
    /// at the address.
    fn any_scalar(&self, header: AnyHeader, home: Home, bit: u32) -> Option<Place> {
        if header.count != 1 {
            return None;
        }
        let kind = SCALARS
            .into_iter()
            .find(|&kind| code(kind) == Some(header.code))?;
        let width = kind.value().and_then(|ty| ty.width()).unwrap_or(Width::Bit);
        let address = Address {
            home,
            byte: u16::try_from(bit / 8).ok()?,
            bit: u8::try_from(bit % 8).ok()?,
            width,
        };
        let (cell, bit_cell) = match self.direct(address)? {
            Found::Var(var) if Kind::of(self.ty(var)) == Some(kind) => {
                (Cell::Var(var), BitCell::Var(var))
            }
            Found::Element(element) if self.array(element.array)?.kind() == Some(kind) => {
                (Cell::Element(element), BitCell::Element(element))
            }
            _ => return None,
        };
        Some(match kind {
            Kind::Bool => Place::Bit(bit_cell),
            _ => Place::Cell(cell),
        })
    }

    /// The STRUCTs, DATE_AND_TIMEs, STRINGs and whole ARRAYs starting at the
    /// address whose header is `header`: a STRUCT and its first member
    /// STRUCT start at one byte, `nest` and `nest.inner` (lift134 FC 3482),
    /// a STRUCT and its first member DATE_AND_TIME too (lift165 FC 3667),
    /// and only the header tells them apart.
    fn any_aggregates(
        &self,
        header: AnyHeader,
        home: Home,
        bit: u32,
    ) -> impl Iterator<Item = Place> + '_ {
        let space = self.space(home).filter(|_| bit.is_multiple_of(8));
        let held = space
            .into_iter()
            .flat_map(|space| &space.aggregates)
            .filter(move |aggregate| {
                matches!(
                    aggregate.kind,
                    Aggregate::Struct | Aggregate::DateAndTime | Aggregate::Text { .. }
                ) && bit_address(aggregate.slot.byte, 0) == bit
            })
            .map(|aggregate| aggregate.slot.var);
        let arrays = space
            .into_iter()
            .flat_map(|space| &space.arrays)
            .filter(move |array| {
                array.base == bit
                    && matches!(array.groups.as_slice(), [group] if group.member.is_empty())
            })
            .map(|array| array.var)
            .filter(|&var| self.ty(var) == DataType::Array);
        let structs = space
            .into_iter()
            .flat_map(|space| &space.arrays)
            .filter(move |array| array.base == bit && self.array_bytes(array) == Some(header))
            .map(|array| array.var);
        held.chain(arrays)
            .filter(move |&var| self.any_header(home, var) == Some(header))
            .chain(structs)
            .map(|var| Place::Cell(Cell::Var(var)))
    }

    /// The header of an ANY to STRUCT or ARRAY `var` of `home`: an ARRAY
    /// counts its elements, `ARRAY[0..2, 0..3] OF INT` twelve INTs (lift133
    /// FC 3471), `ARRAY[0..2] OF BYTE` three BYTEs (lift134 FC 3482); an
    /// ARRAY OF BOOL the bytes of its whole words, two for 3, 8 or 16 BOOLs
    /// and four for 24; a STRUCT its bytes, an even number (lift131 FC
    /// 3463, six for an INT and a REAL; lift134 FC 3482, two for a BYTE,
    /// six for five bytes). An ARRAY OF BOOL of more dimensions, whose rows
    /// fill whole bytes, is not probed.
    fn any_header(&self, home: Home, var: usize) -> Option<AnyHeader> {
        if self.ty(var) == DataType::DateAndTime {
            return Some(AnyHeader {
                code: DATE_AND_TIME,
                count: 1,
            });
        }
        if self.text_capacity(var).is_some() {
            return Some(AnyHeader {
                code: STRING,
                count: 1,
            });
        }
        if self.ty(var) == DataType::Array {
            let layout = self.array(var)?;
            let count = layout.dims.iter().map(|&dim| extent(dim)).product::<u32>();
            // lift375 FC8944: BYTE × 512 covers both STRING[254] elements.
            match layout.element {
                super::layout::Content::Text { capacity } => {
                    return text_array_header(capacity, count);
                }
                // lift389 FC9836: `DB9833.rec.arr` is DATE_AND_TIME × 2.
                super::layout::Content::DateAndTime => {
                    return Some(AnyHeader {
                        code: DATE_AND_TIME,
                        count: u16::try_from(count).ok()?,
                    });
                }
                super::layout::Content::Scalar(_) => {}
            }
            return match layout.kind()? {
                Kind::Bool if layout.dims.len() > 1 => None,
                Kind::Bool => Some(AnyHeader {
                    code: BYTE,
                    count: u16::try_from(count.div_ceil(16) * 2).ok()?,
                }),
                kind => Some(AnyHeader {
                    code: code(kind)?,
                    count: u16::try_from(count).ok()?,
                }),
            };
        }
        Some(AnyHeader {
            code: BYTE,
            count: self.struct_bytes(home, var)?,
        })
    }

    /// The bytes of STRUCT `var` of `home`, from its start to the end of
    /// its last member, rounded to a word: a DATE_AND_TIME member ends
    /// eight bytes after its start, `STRUCT w : DWORD; stamp :
    /// DATE_AND_TIME; END_STRUCT` is twelve bytes, a BYTE, a DATE_AND_TIME
    /// and a BOOL twelve too (lift165 FC 3667).
    pub(super) fn struct_bytes(&self, home: Home, var: usize) -> Option<u16> {
        let space = self.space(home)?;
        let start = bit_address(space.aggregate(var)?.slot.byte, 0);
        let members = self.with_members(var).collect::<BTreeSet<_>>();
        let scalars = space
            .slots
            .iter()
            .filter(|slot| members.contains(&slot.var))
            .map(|slot| match slot.bit {
                Some(bit) => Some(bit_address(slot.byte, bit) + 1),
                None => Some(bit_address(slot.byte, 0) + Kind::of(self.ty(slot.var))?.bits()),
            });
        let arrays = space
            .arrays
            .iter()
            .filter(|array| members.contains(&array.var))
            .map(|array| Some(array.end()));
        let stamps = space
            .aggregates
            .iter()
            .filter(|held| held.kind == Aggregate::DateAndTime && members.contains(&held.slot.var))
            .map(|held| Some(bit_address(held.slot.byte, 0) + DATE_AND_TIME_BITS));
        let texts = space.aggregates.iter().filter_map(|held| match held.kind {
            Aggregate::Text { capacity } if members.contains(&held.slot.var) => {
                Some(bit_address(held.slot.byte, 0) + (u32::from(capacity) + 2) * 8)
            }
            _ => None,
        });
        let end = scalars
            .chain(arrays)
            .chain(stamps)
            .chain(texts.map(Some))
            .collect::<Option<Vec<_>>>()?;
        let bits = end.into_iter().max()?.checked_sub(start)?;
        u16::try_from(bits.div_ceil(16) * 2).ok()
    }
}

impl Frame<'_> {
    /// The bits of a whole element of an ARRAY OF STRUCT whose first member
    /// is an ARRAY, as the projection `array` of that member's elements
    /// holds it: the step of the outer group's innermost dimension.
    /// `DB9947.buf[k - 41]` of `buf : ARRAY[1..8] OF STRUCT z : ARRAY[1..120]
    /// OF CHAR; END_STRUCT` is `L DW#16#10020078` (oracle lift410g FB9949).
    /// Whether the member starts the element shows in the inner subscripts,
    /// which must be its lower bounds (checked where the access is made).
    pub(super) fn outer_element_bits(&self, array: &ArrayLayout) -> Option<u32> {
        let [outer, _, ..] = array.groups.as_slice() else {
            return None;
        };
        self.element_bits(array, outer.rank)
    }

    /// The bits of one element of an ARRAY OF STRUCT whose own dimensions are
    /// the first `rank`: the innermost one's step, or where that dimension
    /// has one index and steps by nothing the declared STRUCT's size, `ARRAY[1..1]
    /// OF STRUCT bits : ARRAY[0..63] OF BOOL; END_STRUCT` eight bytes (oracle
    /// lift535 FC13086).
    fn element_bits(&self, array: &ArrayLayout, rank: usize) -> Option<u32> {
        let step = match *array.factors.get(rank.checked_sub(1)?)? {
            0 => {
                let held = self.space(array.home)?.aggregates.iter().find(|held| {
                    held.kind == Aggregate::Array && bit_address(held.slot.byte, 0) == array.base
                })?;
                let TypeShape::Array { element, .. } = held.shape.as_deref()? else {
                    return None;
                };
                u32::from(crate::shape::struct_bytes(element)?) * 8
            }
            step => step,
        };
        (step > 0 && step.is_multiple_of(16)).then_some(step)
    }

    /// The header of an ANY to a whole ARRAY OF STRUCT, of which `array` is
    /// the projection of a member at an element's start: all its bytes,
    /// `ARRAY[0..2] OF STRUCT a : INT; b : REAL; END_STRUCT` eighteen (oracle
    /// lift133 FC 3471).
    fn array_bytes(&self, array: &ArrayLayout) -> Option<AnyHeader> {
        // The first group's dimensions are the ARRAY OF STRUCT's own, also
        // where the member is an ARRAY of its own, `ARRAY[1..2] OF STRUCT bits
        // : ARRAY[0..63] OF BOOL; END_STRUCT` BYTE × 16 (oracle lift535
        // FC13084).
        let first = array.groups.first()?;
        if first.member.is_empty()
            || array.groups.len() == 1 && member_names(&array.groups).is_none()
        {
            return None;
        }
        let step = self.element_bits(array, first.rank)?;
        let count = array.dims[..first.rank]
            .iter()
            .map(|&dim| extent(dim))
            .product::<u32>();
        Some(AnyHeader {
            code: BYTE,
            count: u16::try_from(count * step / 8).ok()?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Headers of our probes (lift131 FC 3463, lift133 FC 3471, lift134
    /// FC 3482): the S7 id, the type code, the count.
    #[test]
    fn headers() {
        let cases: &[(u32, Option<(u8, u16)>)] = &[
            (0x1005_000A, Some((0x05, 10))),
            (0x1002_0012, Some((BYTE, 18))),
            (0x1007_0001, Some((0x07, 1))),
            (0x1001_0001, Some((0x01, 1))),
            // Not an ANY: a pointer's area byte.
            (0x8400_0000, None),
        ];
        for &(dword, expected) in cases {
            let header = AnyHeader::of(dword).map(|header| (header.code, header.count));
            assert_eq!(header, expected, "{dword:#010X}");
        }
    }

    #[test]
    fn text_array_byte_headers() {
        // lift375 FC8944 supplies 0x10020200 for two STRING[254]s.
        for (capacity, count, expected) in [
            (254, 2, Some(0x1002_0200)),
            (8, 2, Some(0x1002_0014)),
            (3, 2, Some(0x1002_000c)),
            (254, 256, None),
        ] {
            let actual = text_array_header(capacity, count);
            assert_eq!(actual, expected.and_then(AnyHeader::of));
        }
        // A BYTE count that covers only part of FC8944's array is not its header.
        assert_ne!(text_array_header(254, 2), AnyHeader::of(0x1002_01ff));
    }

    /// Absolute actuals through an ANY: one scalar of the headers lift400
    /// shows; arrays and other types are not an absolute address.
    #[test]
    fn absolute_widths() {
        use sclbench_mc7::Width;
        let cases: &[(u8, u16, Option<Width>)] = &[
            (0x01, 1, Some(Width::Bit)),
            (0x02, 1, Some(Width::Byte)),
            (0x04, 1, Some(Width::Word)),
            (0x06, 1, Some(Width::Dword)),
            (0x05, 1, None),
            (0x02, 8, None),
        ];
        for &(code, count, expected) in cases {
            let header = AnyHeader { code, count };
            assert_eq!(header.absolute_width(), expected, "{code:#04X} × {count}");
        }
    }

    /// Each scalar has its own code, BOOL first (lift133 FC 3471).
    #[test]
    fn codes() {
        let codes = SCALARS.map(|kind| code(kind).unwrap_or_default());
        assert_eq!(codes, [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12]);
    }
}
