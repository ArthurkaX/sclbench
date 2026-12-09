//! The wholes the code copies by words and double words: a STRUCT, a
//! DATE_AND_TIME and an element of an ARRAY OF STRUCT. `x := y` of two
//! of one type is a double word move per four bytes at the same offsets
//! of both, a word move for the last two (oracle lift176 FC 3707: a
//! 6-byte STRUCT is `L DBD [AR1,P#0.0]; T DBD 2; L DBW [AR1,P#4.0]; T DBW
//! 6`, a 2-byte one a single `DBW`). An element by a constant subscript
//! is a direct address (FC 3708), by a variable one the pointer in AR1,
//! with the displacement of the declaration holding the array plus the
//! chunk's offset (lift174 FB 3701, `list` at DI 12: `DID [AR1,P#12.0]`,
//! `DID [AR1,P#16.0]`; in a DB the displacement counts from 0, FC 3698).

use super::{
    Aggregate, Frame, Home, Pointee,
    layout::{
        ArrayLayout, Content, DATE_AND_TIME_BITS, Group, Space, bit_address, element_offset, span,
        steps,
    },
};
use crate::{
    ast::{DeclType, Expr, Subscripts, VarDecl},
    declare::array_head,
    machine::{At, Bits, ChunkAt, Element, Kind},
    shape::extent,
};
use sclbench_mc7::{AddressRegister, Area, Bounds, Operand, Width};
use std::collections::BTreeSet;

const DATE_AND_TIME_BYTES: u16 = 8;

/// An ARRAY OF STRUCT seen whole: the members of its elements are
/// projections (projection.rs) with the array's dimensions first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Record {
    /// A projection of it, whose name is the array's.
    pub(crate) var: usize,
    pub(crate) home: Home,
    /// The declaration holding the array ([`ArrayLayout::root`]).
    pub(crate) root: u32,
    /// The first element.
    pub(crate) base: u32,
    pub(crate) dims: Vec<Bounds>,
    pub(crate) factors: Vec<u32>,
    /// One element's bits: the step of a dimension.
    bits: u32,
    /// The projections of its members.
    members: Vec<usize>,
    pub(crate) part: Part,
    /// How many subscript groups of its members' names the element takes:
    /// 1 for an element of the outer array, 2 for an element of an ARRAY OF
    /// STRUCT nested in it, `rec[i].steps[j]` (oracle lacc1204).
    pub(crate) depth: usize,
    /// The groups before the last one taken, which tell two nested arrays
    /// of one shape apart.
    nested: Vec<Group>,
}

/// What of each element a record is: the element, or a DATE_AND_TIME
/// member of it by its path, a whole of its own (`one := tab[x].tm`,
/// oracle lift178 FC 3720: `L LD [AR1,P#8.0]` with the pointer of
/// `tab[x]` plus the member's offset).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Part {
    Element,
    DateAndTime(String),
    /// An ARRAY of scalars member of each element by its path, a whole of
    /// its own: `rec.arr[idx].mm := tm` stores the double words of `tm`
    /// through the pointer of `rec.arr[idx]` plus the member's offset
    /// (oracle lift395c FB9890, FB9892).
    Array(String),
    /// A STRUCT member of each element by its path, a whole of its own:
    /// `rec.arr[idx].sub := vw[0]` stores the word of the 16-BOOL `sub`
    /// through the pointer of `rec.arr[idx]` plus its offset (oracle
    /// lift403e FB9960).
    Struct(String),
}

impl Record {
    /// The bits from the declaration holding the array to its first
    /// element, which a pointer adds.
    pub(crate) fn offset(&self) -> u32 {
        self.base - self.root
    }

    /// The subscript groups of an element's name: those of the arrays it is
    /// nested in, `rec[r].steps[i]`, then its own with `member` after them.
    pub(crate) fn groups(&self, mut subscripts: Vec<Expr>, member: String) -> Vec<Subscripts> {
        let mut groups = Vec::new();
        for outer in &self.nested {
            let rest = subscripts.split_off(outer.rank.min(subscripts.len()));
            groups.push(Subscripts {
                subscripts: std::mem::replace(&mut subscripts, rest),
                member: outer.member.clone(),
            });
        }
        groups.push(Subscripts { subscripts, member });
        groups
    }

    fn end(&self) -> u32 {
        self.base + span(&self.dims, &self.factors, self.bits)
    }

    /// The subscripts of the element starting at `bit`.
    fn item_at(&self, bit: u32) -> Option<Vec<i32>> {
        let (steps, rest) = steps(&self.dims, &self.factors, bit.checked_sub(self.base)?)?;
        (rest == 0).then(|| {
            steps
                .iter()
                .zip(&self.dims)
                .map(|(&step, dim)| i32::from(dim.lower) + i32::try_from(step).unwrap_or(0))
                .collect()
        })
    }
}

/// A whole the code may copy, and what makes two of them one type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Whole {
    pub(crate) of: WholeOf,
    pub(crate) bytes: u16,
    pub(crate) shape: Shape,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum WholeOf {
    /// A STRUCT or a DATE_AND_TIME variable.
    Var(usize),
    /// An element by constant subscripts.
    Item {
        record: Record,
        subscripts: Vec<i32>,
    },
    /// The element the pointer in AR1 addresses.
    Pointed(Record),
    /// A whole of an AT view over `base` the lifter declares
    /// (`StructView`).
    View { base: usize, layout: ViewLayout },
}

/// What a view of the lifter holds: a whole a copy moves, or the STRUCT a
/// called instance declares its IN_OUT formal with (oracle lift405 FB9991).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ViewShape {
    Whole(Shape),
    Declared(DeclType),
}

/// How a whole lies in the variable an AT view of the lifter covers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ViewLayout {
    /// Element `index` of `ARRAY[0..count - 1] OF STRUCT`: the variable
    /// holds whole elements from its start (oracle lift403e FB9960-FB9962);
    /// a plain STRUCT when `count` is 1 (oracle stv1 FC953).
    Elements { index: u16, count: u16 },
    /// Member `value` of `STRUCT padding : ARRAY[0..padding - 1] OF BYTE;
    /// value : .. END_STRUCT`, the whole at an even offset that holds no
    /// whole number of its size (oracle lift404 FB9980-FB9983).
    Padded { padding: u16 },
    /// Element of `ARRAY[lower..lower + count - 1] OF STRUCT` by a variable
    /// subscript: the view itself when `padding` is 0, else the `value` of
    /// a STRUCT padded to it. The code puts the variable's address in the
    /// displacement and the padding less the lower bound's share in the
    /// pointer, `ITD; L L#1; -D; L L#48; *D; L L#48; +D; TAR2; +D; LAR1;
    /// L DID [AR1,P#6.0]` (oracle lift407 FB9995, FB9996 alike).
    Indexed {
        padding: u16,
        lower: i16,
        count: u16,
    },
}

impl ViewLayout {
    /// Whether wholes of both layouts lie in one declared view.
    pub(crate) fn same_view(self, other: ViewLayout) -> bool {
        match (self, other) {
            (ViewLayout::Elements { count, .. }, ViewLayout::Elements { count: other, .. }) => {
                count == other
            }
            (ViewLayout::Padded { padding }, ViewLayout::Padded { padding: other }) => {
                padding == other
            }
            (ViewLayout::Indexed { .. }, ViewLayout::Indexed { .. }) => self == other,
            _ => false,
        }
    }
}

/// An AT view over `base` laid out by `layout`, its STRUCT or its `value`
/// shaped like the whole a copy moves into or out of it: STEP 7 keeps no
/// view in the interface (oracle lift403e FB9960-FB9962, lift404).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct StructView {
    pub(crate) base: usize,
    pub(crate) layout: ViewLayout,
    pub(crate) shape: ViewShape,
    pub(crate) name: String,
}

impl Shape {
    /// Whether the two shapes lay out alike: the same members at the same
    /// offsets, of the same types and dimensions, whatever they are called.
    /// An upload's STRUCTs get a generated name per member, so two STRUCTs
    /// of one UDT are told by this and not by `==`.
    pub(crate) fn same_layout(&self, other: &Shape) -> bool {
        let alike = |a: &Leaf, b: &Leaf| {
            a.offset == b.offset && a.bits == b.bits && a.content == b.content && a.dims == b.dims
        };
        match (self, other) {
            (Shape::DateAndTime, Shape::DateAndTime) => true,
            (Shape::Struct(a), Shape::Struct(b)) => {
                a.len() == b.len() && a.iter().zip(b).all(|(a, b)| alike(a, b))
            }
            (Shape::Array(a), Shape::Array(b)) => alike(a, b),
            _ => false,
        }
    }

    /// A STRUCT of `bytes` laid out by the moves that copy it, a DWORD per
    /// four bytes and a WORD for the last two, `part0`, `part4`, ..: the
    /// type of two views a copy goes between when neither side declares
    /// one, `tv[k] := entrylist[idx + 2]` (oracle lift407 FB9997, lift418).
    pub(crate) fn of_moves(bytes: u16) -> Option<Shape> {
        if bytes < 2 || !bytes.is_multiple_of(2) {
            return None;
        }
        let leaves = (0..bytes)
            .step_by(4)
            .map(|byte| Leaf {
                offset: u32::from(byte) * 8,
                path: format!(".part{byte}"),
                bits: if bytes - byte >= 4 { 32 } else { 16 },
                content: Content::Scalar(Kind::Bits(if bytes - byte >= 4 {
                    Bits::DWord
                } else {
                    Bits::Word
                })),
                dims: Vec::new(),
            })
            .collect();
        Some(Shape::Struct(leaves))
    }

    /// The members of a STRUCT of this shape, in the order of their
    /// offsets, which lays them out alike; none for a member the leaves
    /// do not spell, an element of an ARRAY OF STRUCT member.
    pub(crate) fn members(&self) -> Option<Vec<VarDecl>> {
        let Shape::Struct(leaves) = self else {
            return None;
        };
        let mut members = Vec::new();
        for leaf in leaves {
            let path = leaf.path.strip_prefix('.')?;
            let path = leaf.array_member(path)?;
            if path.contains('[') {
                return None;
            }
            let names = path.split('.').collect::<Vec<_>>();
            let (last, outer) = names.split_last()?;
            let mut level = &mut members;
            for name in outer {
                level = struct_member(level, name)?;
            }
            if level.iter().any(|decl: &VarDecl| decl.name == *last) {
                return None;
            }
            level.push(VarDecl {
                name: (*last).to_owned(),
                ty: DeclType::Named(leaf.type_name()),
                init: None,
                at: None,
                comment: None,
            });
        }
        Some(members)
    }

    /// The type of a whole of this shape spelled for a declaration: a
    /// STRUCT of its members or the ARRAY.
    pub(crate) fn decl_type(&self) -> Option<DeclType> {
        match self {
            Shape::Struct(_) => Some(DeclType::Struct {
                array: None,
                members: self.members()?,
            }),
            Shape::Array(leaf) => Some(DeclType::Named(leaf.type_name())),
            Shape::DateAndTime => None,
        }
    }
}

/// The members of STRUCT member `name`, the last of `level` or a new one;
/// none when an earlier member has that name.
fn struct_member<'a>(level: &'a mut Vec<VarDecl>, name: &str) -> Option<&'a mut Vec<VarDecl>> {
    let last = level.last().is_some_and(|decl| decl.name == name);
    if !last {
        if level.iter().any(|decl| decl.name == name) {
            return None;
        }
        level.push(VarDecl {
            name: name.to_owned(),
            ty: DeclType::Struct {
                array: None,
                members: Vec::new(),
            },
            init: None,
            at: None,
            comment: None,
        });
    }
    match &mut level.last_mut()?.ty {
        DeclType::Struct {
            array: None,
            members,
        } => Some(members),
        _ => None,
    }
}

/// The type of a whole as an assignment compares it: a DATE_AND_TIME, or
/// a STRUCT by its members' names, types and offsets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Shape {
    DateAndTime,
    Struct(Vec<Leaf>),
    /// An ARRAY of scalars but BOOL by its element type and dimensions.
    Array(Leaf),
}

/// A member of a STRUCT: a scalar or a DATE_AND_TIME, or an ARRAY of
/// them (`dims`), by its path from the STRUCT, `.a`, `.recs[#1].val`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Leaf {
    offset: u32,
    path: String,
    bits: u32,
    content: Content,
    dims: Vec<Bounds>,
}

impl Frame<'_> {
    /// The chunk an `L` or `T` of a word or double word addresses, when
    /// it lies in a whole: at a direct address, or at `[AR1,P#n]` of a
    /// home holding an ARRAY OF STRUCT whose elements reach that far from
    /// the declaration holding it.
    pub(crate) fn chunk_at(
        &self,
        operand: &Operand,
        ar1: Option<Pointee>,
    ) -> Option<(Home, ChunkAt, Width)> {
        if let Some(address) = Frame::through(ar1, operand).or_else(|| Frame::located(operand)) {
            if !matches!(address.width, Width::Byte | Width::Word | Width::Dword)
                || address.bit != 0
            {
                return None;
            }
            let bit = bit_address(address.byte, 0);
            let in_aggregate = self.holding(address.home, bit).next().is_some();
            let in_record = self
                .records(address.home)
                .iter()
                .any(|record| (record.base..record.end()).contains(&bit));
            return (in_aggregate || in_record).then_some((
                address.home,
                ChunkAt::Direct(address.byte),
                address.width,
            ));
        }
        let (home, width, byte) = self
            .pointed_home(operand)
            .or_else(|| Frame::pointed_actual(ar1, operand))?;
        let displacement = bit_address(byte, 0);
        let in_record = self.records(home).iter().any(|record| {
            displacement
                .checked_sub(record.root)
                .is_some_and(|offset| offset < record.bits)
        });
        // An element of an ARRAY OF STRUCT view over the variable there,
        // which the copy tells (oracle lift407 FB9995).
        (in_record || self.struct_view_base(home, byte).is_some()).then_some((
            home,
            ChunkAt::Pointer(byte),
            width,
        ))
    }

    /// The home, width and displacement of a word or double word at
    /// `[AR1,P#n]` in L, the instance or a DB lowering qualified.
    fn pointed_home(&self, operand: &Operand) -> Option<(Home, Width, u16)> {
        let (db, operand) = match operand {
            Operand::Qualified { db, inner } => (Some(*db), &**inner),
            _ => (None, operand),
        };
        let Operand::RegisterIndirect {
            area: Some(area),
            width: width @ (Width::Byte | Width::Word | Width::Dword),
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
        Some((home, width, byte))
    }

    /// The home, width and displacement of a word or double word at an
    /// area-crossing `[AR1,P#n]` while AR1 holds a pointer the code
    /// computed from a pointer formal's actual, `arr[idx] := arr[3]` of an
    /// FC's ARRAY OF DATE_AND_TIME: `TAR1; L LD 10; +D; LAR1; L LD 6; T D
    /// [AR1,P#0.0]` (oracle lift389 FC9831).
    fn pointed_actual(ar1: Option<Pointee>, operand: &Operand) -> Option<(Home, Width, u16)> {
        let Some(Pointee::Element(formal)) = ar1 else {
            return None;
        };
        let Operand::RegisterIndirect {
            area: None,
            width: width @ (Width::Byte | Width::Word | Width::Dword),
            register: AddressRegister::Ar1,
            byte,
            bit: 0,
        } = *operand
        else {
            return None;
        };
        Some((Home::Formal(formal), width, byte))
    }

    /// The wholes starting at `byte` of `home`.
    pub(crate) fn wholes_at(&self, home: Home, byte: u16) -> Vec<Whole> {
        let Some(space) = self.space(home) else {
            return Vec::new();
        };
        let held = space
            .aggregates
            .iter()
            .filter(|held| held.slot.byte == byte)
            .filter_map(|held| {
                let var = held.slot.var;
                let (bytes, shape) = match held.kind {
                    Aggregate::Struct => {
                        let bytes = self.struct_bytes(home, var)?;
                        (
                            bytes,
                            self.struct_shape(space, var, bit_address(byte, 0), bytes)?,
                        )
                    }
                    Aggregate::DateAndTime => (DATE_AND_TIME_BYTES, Shape::DateAndTime),
                    Aggregate::Array | Aggregate::Text { .. } => return None,
                };
                Some(Whole {
                    of: WholeOf::Var(var),
                    bytes,
                    shape,
                })
            });
        let arrays = scalar_arrays(space)
            .filter(|(array, _)| array.base == bit_address(byte, 0))
            .map(|(array, bytes)| Whole {
                of: WholeOf::Var(array.var),
                bytes,
                shape: Shape::Array(Leaf {
                    offset: 0,
                    path: String::new(),
                    bits: array.end() - array.base,
                    content: array.element,
                    dims: array.dims.clone(),
                }),
            });
        let held = held.collect::<Vec<_>>();
        // A DB lists each element of its ARRAY OF DATE_AND_TIME as a
        // member, `stamps[2]`, held as a variable: the element's record
        // names that storage again (oracle lift389 FC9835).
        let named = |whole: &Whole| {
            whole.shape == Shape::DateAndTime
                && held.iter().any(|held| held.shape == Shape::DateAndTime)
        };
        let items = self
            .direct_records(home)
            .filter_map(|record| {
                let subscripts = record.item_at(bit_address(byte, 0))?;
                self.record_whole(space, record, |record| WholeOf::Item { record, subscripts })
            })
            .filter(|whole| !named(whole))
            .collect::<Vec<_>>();
        held.into_iter().chain(arrays).chain(items).collect()
    }

    /// The records a direct address may start a whole of: the elements. A
    /// DATE_AND_TIME member of an element by a constant subscript is a
    /// variable of its own, held as an aggregate (`tab[1].tm`); its record
    /// serves the pointer (`tab[x].tm`, oracle lift178 FC 3720). One
    /// storage named twice would make two pairs of one size, which
    /// `pairs` refuses as ambiguous. An element of an ARRAY OF
    /// DATE_AND_TIME is no variable, so its record serves both
    /// (`arr[2] := arr[1]`, oracle lift389 FC9831).
    fn direct_records(&self, home: Home) -> impl Iterator<Item = Record> {
        self.records(home)
            .into_iter()
            .filter(|record| match &record.part {
                Part::Element | Part::Struct(_) | Part::Array(_) => true,
                Part::DateAndTime(member) => member.is_empty(),
            })
    }

    /// The elements `[AR1,P#displacement]` may start: of the arrays held
    /// by the declaration at that address; the pointer tells which.
    pub(crate) fn pointed(&self, home: Home, displacement: u16) -> Vec<Whole> {
        let Some(space) = self.space(home) else {
            return Vec::new();
        };
        self.records(home)
            .into_iter()
            .filter(|record| record.root == bit_address(displacement, 0))
            .filter_map(|record| self.record_whole(space, record, WholeOf::Pointed))
            .collect()
    }

    fn record_whole(
        &self,
        space: &Space,
        record: Record,
        of: impl FnOnce(Record) -> WholeOf,
    ) -> Option<Whole> {
        let bytes = u16::try_from(record.bits / 8).ok()?;
        if let Part::DateAndTime(_) = record.part {
            return Some(Whole {
                of: of(record),
                bytes,
                shape: Shape::DateAndTime,
            });
        }
        if let Part::Array(_) = record.part {
            let array = space.all_arrays().find(|array| array.var == record.var)?;
            let rank = record.dims.len();
            let (dims, factors) = (array.dims.get(rank..)?, array.factors.get(rank..)?);
            return Some(Whole {
                of: of(record),
                bytes,
                shape: Shape::Array(Leaf {
                    offset: 0,
                    path: String::new(),
                    bits: span(dims, factors, array.element.bits()),
                    content: array.element,
                    dims: dims.to_vec(),
                }),
            });
        }
        let leaves = space
            .all_arrays()
            .filter(|member| record.members.contains(&member.var))
            .map(|member| record_leaf(&record, member))
            .map(|mut leaf| {
                if let Part::Struct(prefix) = &record.part {
                    leaf.path = leaf.path.split_off(prefix.len());
                }
                leaf
            })
            .collect();
        let shape = complete(leaves, bytes)?;
        Some(Whole {
            of: of(record),
            bytes,
            shape,
        })
    }

    /// The members of STRUCT `var` of `bytes` starting at bit `start` of
    /// `space`.
    fn struct_shape(&self, space: &Space, var: usize, start: u32, bytes: u16) -> Option<Shape> {
        let prefix = self.name(var);
        let members = self
            .with_members(var)
            .filter(|&member| member != var)
            .collect::<BTreeSet<_>>();
        let path = |member: usize| self.name(member).strip_prefix(prefix).map(str::to_owned);
        let mut leaves = Vec::new();
        for slot in space
            .slots
            .iter()
            .filter(|slot| members.contains(&slot.var))
        {
            let kind = Kind::of(self.ty(slot.var))?;
            leaves.push(Leaf {
                offset: bit_address(slot.byte, slot.bit.unwrap_or(0)).checked_sub(start)?,
                path: path(slot.var)?,
                bits: kind.bits(),
                content: Content::Scalar(kind),
                dims: Vec::new(),
            });
        }
        for array in space
            .all_arrays()
            .filter(|array| members.contains(&array.var))
        {
            leaves.push(Leaf {
                offset: array.base.checked_sub(start)?,
                path: path(array.var)? + &groups_path(&array.groups),
                bits: array.end() - array.base,
                content: array.element,
                dims: array.dims.clone(),
            });
        }
        for held in space
            .aggregates
            .iter()
            .filter(|held| held.kind == Aggregate::DateAndTime && members.contains(&held.slot.var))
        {
            leaves.push(Leaf {
                offset: bit_address(held.slot.byte, 0).checked_sub(start)?,
                path: path(held.slot.var)?,
                bits: DATE_AND_TIME_BITS,
                content: Content::DateAndTime,
                dims: Vec::new(),
            });
        }
        // A STRING member is part of the STRUCT's bytes too, which the
        // copy moves in double words with the rest (oracle mega11 FC204,
        // `u1 := u2` of a UDT holding a STRING[8]).
        for held in space
            .aggregates
            .iter()
            .filter(|held| members.contains(&held.slot.var))
        {
            let Aggregate::Text { capacity } = held.kind else {
                continue;
            };
            let content = Content::Text { capacity };
            leaves.push(Leaf {
                offset: bit_address(held.slot.byte, 0).checked_sub(start)?,
                path: path(held.slot.var)?,
                bits: content.bits(),
                content,
                dims: Vec::new(),
            });
        }
        complete(leaves, bytes)
    }

    /// The ARRAYs OF STRUCT of `home`, from their members' projections: one
    /// record per array name, declaration, rank and steps of the array's
    /// own dimensions. The first element starts where the array does when
    /// the home holds the array as an aggregate, else at its first member.
    pub(crate) fn records(&self, home: Home) -> Vec<Record> {
        let Some(space) = self.space(home) else {
            return Vec::new();
        };
        let mut records: Vec<Record> = Vec::new();
        for array in space.all_arrays() {
            for depth in 1..=array.groups.len() {
                self.add_record(home, array, depth, &mut records);
            }
        }
        records.retain_mut(|record| {
            if record.depth > 1 {
                return true;
            }
            let name = self.name(record.var);
            let held = space
                .aggregates
                .iter()
                .filter(|held| held.kind == Aggregate::Array && self.name(held.slot.var) == name);
            let mut starts = held.map(|held| bit_address(held.slot.byte, 0)).peekable();
            if starts.peek().is_none() {
                return true;
            }
            match starts.find(|&start| start <= record.base) {
                Some(start) => {
                    record.base = start;
                    true
                }
                None => false,
            }
        });
        let structs = records
            .iter()
            .filter(|record| record.part == Part::Element)
            .flat_map(|record| {
                let structs = match record.depth {
                    1 => self.struct_parts(space, record),
                    _ => Vec::new(),
                };
                structs.into_iter().chain(self.array_parts(space, record))
            })
            .collect::<Vec<_>>();
        records.extend(structs);
        let times = space.arrays.iter().filter_map(|time| {
            let (Content::DateAndTime, [group]) = (time.element, time.groups.as_slice()) else {
                return None;
            };
            Some(Record {
                var: time.var,
                home,
                root: time.root,
                base: time.base,
                dims: time.dims.clone(),
                factors: time.factors.clone(),
                bits: DATE_AND_TIME_BITS,
                members: vec![time.var],
                part: Part::DateAndTime(group.member.clone()),
                depth: 1,
                nested: Vec::new(),
            })
        });
        records.extend(times);
        // A member array spanning the whole element is a record of its own
        // too: an ARRAY copies into it (`rec.row[idx].intv := tint`, oracle
        // lift417 FB9979), a STRUCT into the element (`big := bigs[tail -
        // 1]`, probe FC3699), which the copy's pairs tell apart.
        let members = space
            .all_arrays()
            .filter_map(|array| member_array(home, array))
            .collect::<Vec<_>>();
        records.extend(members);
        records.extend(
            space
                .all_arrays()
                .filter_map(|array| row_array(home, array)),
        );
        records
    }

    /// The record of the elements `array` has at `depth` subscript groups,
    /// joining the one its siblings made.
    fn add_record(&self, home: Home, array: &ArrayLayout, depth: usize, records: &mut Vec<Record>) {
        let taken = &array.groups[..depth];
        if taken.last().is_none_or(|group| group.member.is_empty()) {
            return;
        }
        let rank = taken.iter().map(|group| group.rank).sum::<usize>();
        let (Some(dims), Some(factors)) = (array.dims.get(..rank), array.factors.get(..rank))
        else {
            return;
        };
        let nested = taken[..depth - 1].to_vec();
        let name = self.name(array.var);
        let same = records.iter_mut().find(|record| {
            self.name(record.var) == name
                && record.root == array.root
                && record.dims == dims
                && record.factors == factors
                && record.depth == depth
                && record.nested == nested
        });
        match same {
            Some(record) => {
                record.base = record.base.min(array.base);
                record.members.push(array.var);
            }
            None => {
                let Some(bits) = factors.iter().copied().filter(|&f| f > 0).min() else {
                    return;
                };
                records.push(Record {
                    var: array.var,
                    home,
                    root: array.root,
                    base: array.base,
                    dims: dims.to_vec(),
                    factors: factors.to_vec(),
                    bits,
                    members: vec![array.var],
                    part: Part::Element,
                    depth,
                    nested,
                });
            }
        }
    }

    /// The records of the STRUCT members of `element`'s elements, at any
    /// depth: the members whose path from the element starts with the
    /// STRUCT's, `.sub.a`. A STRUCT starts at its first member and fills
    /// whole words.
    fn struct_parts(&self, space: &Space, element: &Record) -> Vec<Record> {
        let members = space
            .all_arrays()
            .filter(|array| element.members.contains(&array.var))
            .filter_map(|array| {
                let path = &array.groups.first()?.member;
                Some((path.as_str(), array))
            })
            .collect::<Vec<_>>();
        let prefixes = members
            .iter()
            .flat_map(|(path, _)| {
                path.match_indices('.')
                    .map(|(at, _)| &path[..at])
                    .filter(|prefix| !prefix.is_empty() && !prefix.contains('['))
            })
            .collect::<BTreeSet<_>>();
        prefixes
            .into_iter()
            .filter_map(|prefix| {
                let under = members
                    .iter()
                    .filter(|(path, _)| {
                        path.strip_prefix(prefix)
                            .is_some_and(|rest| rest.starts_with('.'))
                    })
                    .map(|(_, array)| *array)
                    .collect::<Vec<_>>();
                let first = under.iter().map(|array| array.base).min()?;
                let end = under
                    .iter()
                    .map(|array| array.base + record_leaf(element, array).bits)
                    .max()?;
                Some(Record {
                    base: first,
                    bits: (end - first).div_ceil(16) * 16,
                    members: under.iter().map(|array| array.var).collect(),
                    part: Part::Struct(prefix.to_owned()),
                    ..element.clone()
                })
            })
            .collect()
    }

    /// The records of the ARRAY OF STRUCT members of `element`'s elements,
    /// `rows[i].cells[j].lo`: the member's elements as one whole, as the
    /// source's `rows[2].cells := rows[0].cells` copies them, in words
    /// from the first member to the last (oracle lstc1204b FC36206,
    /// FC36210: the unrolled double words recompile with 4 bytes less
    /// local data than the source's one copy, VM round lsx1204b).
    fn array_parts(&self, space: &Space, element: &Record) -> Vec<Record> {
        // The member's own group is the element's last, its elements' the
        // one after: `deep[i].g[j].r[k].p` is depth 2 with `.r`.
        let depth = element.depth;
        let members = space
            .all_arrays()
            .filter(|array| element.members.contains(&array.var))
            .filter(|array| {
                array.groups.len() == depth + 1
                    && !array.groups[depth - 1].member.is_empty()
                    && !array.groups[depth].member.is_empty()
            })
            .collect::<Vec<_>>();
        let paths = members
            .iter()
            .map(|array| array.groups[depth - 1].member.as_str())
            .collect::<BTreeSet<_>>();
        paths
            .into_iter()
            .filter_map(|path| {
                let under = members
                    .iter()
                    .filter(|array| array.groups[depth - 1].member == path)
                    .copied()
                    .collect::<Vec<_>>();
                let first = under.iter().map(|array| array.base).min()?;
                let end = under
                    .iter()
                    .map(|array| array.base + record_leaf(element, array).bits)
                    .max()?;
                Some(Record {
                    base: first,
                    bits: (end - first).div_ceil(16) * 16,
                    members: under.iter().map(|array| array.var).collect(),
                    part: Part::Struct(path.to_owned()),
                    ..element.clone()
                })
            })
            .collect()
    }

    /// The variables a copy into `whole` writes.
    pub(crate) fn whole_vars(&self, whole: &WholeOf) -> Vec<usize> {
        match whole {
            WholeOf::Var(var) => self.with_members(*var).collect(),
            WholeOf::Item { record, .. } | WholeOf::Pointed(record) => record.members.clone(),
            WholeOf::View { base, .. } => self.with_members(*base).collect(),
        }
    }

    /// The variables a store of a chunk may change: the members of every
    /// whole holding it.
    pub(crate) fn chunk_written(&self, home: Home, at: ChunkAt) -> Vec<usize> {
        let records = self.records(home);
        match at {
            ChunkAt::Direct(byte) => {
                let bit = bit_address(byte, 0);
                let vars = self
                    .holding(home, bit)
                    .flat_map(|var| self.with_members(var))
                    .collect::<Vec<_>>();
                let records = records
                    .into_iter()
                    .filter(|record| (record.base..record.end()).contains(&bit));
                vars.into_iter()
                    .chain(records.flat_map(|record| record.members))
                    .collect()
            }
            ChunkAt::Pointer(byte) => {
                let bit = bit_address(byte, 0);
                records
                    .into_iter()
                    .filter(|record| record.root <= bit)
                    .flat_map(|record| record.members)
                    .collect()
            }
        }
    }

    /// The STRUCTs, DATE_AND_TIMEs and ARRAYs of scalars of `home` holding
    /// `bit`.
    fn holding(&self, home: Home, bit: u32) -> impl Iterator<Item = usize> + '_ {
        let held = self.space(home).map(|space| &space.aggregates[..]);
        let held = held.unwrap_or(&[]).iter().filter_map(move |held| {
            let start = bit_address(held.slot.byte, 0);
            let bytes = match held.kind {
                Aggregate::Struct => self.struct_bytes(home, held.slot.var)?,
                Aggregate::DateAndTime => DATE_AND_TIME_BYTES,
                Aggregate::Array | Aggregate::Text { .. } => return None,
            };
            (start..start + u32::from(bytes) * 8)
                .contains(&bit)
                .then_some(held.slot.var)
        });
        let arrays = self.space(home).into_iter().flat_map(scalar_arrays);
        held.chain(arrays.filter_map(move |(array, bytes)| {
            (array.base..array.base + u32::from(bytes) * 8)
                .contains(&bit)
                .then_some(array.var)
        }))
    }

    /// Where scalar `var` lies: its home and byte.
    pub(crate) fn spot_of(&self, var: usize) -> Option<(Home, u16)> {
        self.homes()
            .find_map(|(home, space)| {
                space
                    .slots
                    .iter()
                    .find(|slot| slot.var == var && slot.bit.is_none())
                    .map(|slot| (home, slot.byte))
            })
            .or_else(|| self.overlay_spot(var))
    }

    /// Where STRING `var` held by value lies: its home and byte.
    pub(crate) fn text_spot(&self, var: usize) -> Option<(Home, u16)> {
        self.homes().find_map(|(home, space)| {
            space
                .aggregates
                .iter()
                .find(|held| held.slot.var == var && matches!(held.kind, Aggregate::Text { .. }))
                .map(|held| (home, held.slot.byte))
        })
    }

    /// Where an element lies: its home and byte by a constant subscript,
    /// or the displacement of the declaration holding it by the pointer.
    pub(crate) fn element_spot(&self, element: Element) -> Option<(Home, ChunkAt)> {
        let layout = self.array(element.array)?;
        match element.at {
            At::Item(item) => {
                let bit = layout.base + element_offset(&layout.dims, &layout.factors, item)?;
                (bit % 8 == 0)
                    .then(|| Some((layout.home, ChunkAt::Direct(u16::try_from(bit / 8).ok()?))))
                    .flatten()
            }
            At::Pointer => (layout.root % 8 == 0)
                .then(|| {
                    Some((
                        layout.home,
                        ChunkAt::Pointer(u16::try_from(layout.root / 8).ok()?),
                    ))
                })
                .flatten(),
            At::Value(_)
            | At::Offset(_)
            | At::Struct { .. }
            | At::StructItem { .. }
            | At::Row { .. }
            | At::Slice { .. }
            | At::SliceItem { .. }
            | At::RowItem { .. } => None,
        }
    }

    pub(super) fn homes(&self) -> impl Iterator<Item = (Home, &Space)> {
        [(Home::Local, &self.local), (Home::Instance, &self.instance)]
            .into_iter()
            .chain(
                self.globals
                    .iter()
                    .map(|(&db, space)| (Home::Db(db), space)),
            )
            .chain(
                self.formals
                    .iter()
                    .map(|(&var, space)| (Home::Formal(var), space)),
            )
    }
}

/// A member of an element as a leaf of the element: its own subscripts
/// and member path after the array's.
impl Leaf {
    /// The type of the member as SCL declares it.
    /// The name of an ARRAY member from its path, `.data[#1]` of an ARRAY
    /// of one dimension is `data`: the marker is the ARRAY itself, not an
    /// element of an ARRAY OF STRUCT (oracle mega11 FC196, UDT15.data).
    fn array_member<'a>(&self, path: &'a str) -> Option<&'a str> {
        if self.dims.is_empty() {
            return Some(path);
        }
        path.strip_suffix(&format!("[#{}]", self.dims.len()))
    }

    fn type_name(&self) -> String {
        let element = match self.content {
            Content::Text { capacity } => format!("STRING[{capacity}]"),
            content => content.name().to_owned(),
        };
        match self.dims.is_empty() {
            true => element,
            false => format!("{} OF {element}", array_head(&self.dims)),
        }
    }
}

fn record_leaf(record: &Record, array: &ArrayLayout) -> Leaf {
    let rank = record.dims.len();
    let inner = array
        .dims
        .iter()
        .zip(&array.factors)
        .skip(rank)
        .map(|(&dim, &factor)| extent(dim).saturating_sub(1) * factor)
        .sum::<u32>();
    let first = array
        .groups
        .get(record.depth - 1)
        .map(|group| group.member.clone());
    Leaf {
        offset: array.base - record.base,
        path: first.unwrap_or_default()
            + &groups_path(array.groups.get(record.depth..).unwrap_or(&[])),
        bits: inner + array.element.bits(),
        content: array.element,
        dims: array.dims.get(rank..).unwrap_or(&[]).to_vec(),
    }
}

/// The record of `array` when it is an ARRAY of scalars that is a member of
/// each element of an ARRAY OF STRUCT, `arr[#1].mm[#2]`: its bits are the
/// whole member's, rounded to words as a whole copy moves them.
fn member_array(home: Home, array: &ArrayLayout) -> Option<Record> {
    let [outer, inner] = array.groups.as_slice() else {
        return None;
    };
    if outer.member.is_empty() || !inner.member.is_empty() || !array.base.is_multiple_of(8) {
        return None;
    }
    let Content::Scalar(_) = array.element else {
        return None;
    };
    let rank = outer.rank;
    let (dims, factors) = (array.dims.get(..rank)?, array.factors.get(..rank)?);
    let inner_bits = span(
        array.dims.get(rank..)?,
        array.factors.get(rank..)?,
        array.element.bits(),
    );
    Some(Record {
        var: array.var,
        home,
        root: array.root,
        base: array.base,
        dims: dims.to_vec(),
        factors: factors.to_vec(),
        bits: copied_bits(array.element, inner_bits),
        members: vec![array.var],
        part: Part::Array(outer.member.clone()),
        depth: 1,
        nested: Vec::new(),
    })
}

/// The record of the rows of `array` when it is a declared ARRAY of
/// scalars of two or more dimensions: `row := grid[n]` copies the last
/// dimension's elements as one ARRAY of its own, moved in words as a
/// whole of those bytes (oracle: mega FC288, `grid[n]` of `ARRAY[1..2,
/// 1..3] OF INT` is `L LD [AR1,P#0.0]; T LD 12; L LW [AR1,P#4.0]`).
fn row_array(home: Home, array: &ArrayLayout) -> Option<Record> {
    let [group] = array.groups.as_slice() else {
        return None;
    };
    let rank = array.dims.len().checked_sub(1).filter(|&rank| rank > 0)?;
    if !group.member.is_empty() || !array.base.is_multiple_of(8) || group.rank != array.dims.len() {
        return None;
    }
    let Content::Scalar(kind) = array.element else {
        return None;
    };
    if kind.bits() < 8 {
        return None;
    }
    let inner_bits = span(
        array.dims.get(rank..)?,
        array.factors.get(rank..)?,
        array.element.bits(),
    );
    Some(Record {
        var: array.var,
        home,
        root: array.root,
        base: array.base,
        dims: array.dims.get(..rank)?.to_vec(),
        factors: array.factors.get(..rank)?.to_vec(),
        bits: copied_bits(array.element, inner_bits),
        members: vec![array.var],
        part: Part::Array(String::new()),
        depth: 1,
        nested: Vec::new(),
    })
}

/// The ARRAYs of scalars of `space` and their bytes, which `x
/// := y` copies as a STRUCT of the same bytes: an `ARRAY [1..2] OF CHAR`
/// is one word move, `[1..4]` a double word (oracle lift273 FB 4059, FC
/// 4061).
fn scalar_arrays(space: &Space) -> impl Iterator<Item = (&ArrayLayout, u16)> {
    space.all_arrays().filter_map(|array| {
        let [group] = array.groups.as_slice() else {
            return None;
        };
        // Whole STRING arrays use the same moves as scalar arrays (lift374 FC8940).
        // BOOL arrays too: `rec.arr[idx].mm := tm` moves the double
        // words of an ARRAY [0..1, 0..31] OF BOOL (oracle lift395c FB9890).
        if !matches!(array.element, Content::Scalar(_) | Content::Text { .. }) {
            return None;
        }
        if !group.member.is_empty() || array.base % 8 != 0 {
            return None;
        }
        let bytes = u16::try_from(copied_bits(array.element, array.end() - array.base) / 8).ok()?;
        Some((array, bytes))
    })
}

/// The bits a whole copy of an array of `element` spanning `bits` moves:
/// a BOOL or BYTE array its bytes, the last one by a byte move, `b24 :=
/// tb24` of an ARRAY[0..23] OF BOOL is `L LW 2; T DIW [AR2,P#4.0]; L LB
/// 4; T DIB [AR2,P#6.0]`; any other array its words, an ARRAY[1..3] OF
/// CHAR one double word (oracle lift415b FB9961-FB9970).
fn copied_bits(element: Content, bits: u32) -> u32 {
    match element {
        Content::Scalar(Kind::Bool | Kind::Bits(Bits::Byte)) => bits.div_ceil(8) * 8,
        _ => bits.div_ceil(16) * 16,
    }
}

/// `[#1].val[#2]` of the groups `[1, ".val"]`, `[2, ""]`.
fn groups_path(groups: &[Group]) -> String {
    groups
        .iter()
        .map(|group| format!("[#{}]{}", group.rank, group.member))
        .collect()
}

/// The shape of leaves that fill `bytes` but for the byte before a
/// word-aligned member or the end: a member the lifter does not lay out
/// leaves a hole, and two STRUCTs alike but for it are not one type.
fn complete(mut leaves: Vec<Leaf>, bytes: u16) -> Option<Shape> {
    let mut covered = vec![false; usize::from(bytes)];
    for leaf in &leaves {
        let first = usize::try_from(leaf.offset / 8).ok()?;
        let end = usize::try_from((leaf.offset + leaf.bits).div_ceil(8)).ok()?;
        covered.get_mut(first..end)?.fill(true);
    }
    let holes =
        (0..covered.len()).any(|byte| !covered[byte] && !(byte % 2 == 1 && covered[byte - 1]));
    if leaves.is_empty() || holes {
        return None;
    }
    leaves.sort_by(|a, b| (a.offset, &a.path).cmp(&(b.offset, &b.path)));
    Some(Shape::Struct(leaves))
}
