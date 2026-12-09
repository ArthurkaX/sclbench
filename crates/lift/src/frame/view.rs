//! AT views the block declares over its scalars, `tb AT t : ARRAY[0..15]
//! OF BOOL`. The interface keeps no trace of them: a view adds no
//! storage, and the code reaches its elements inside the variable it
//! overlays, `tb[8] := c` is `= L 1.0` into WORD `t` at L 0.0 and
//! `tb[i] := a` is `L #i; ITD; LAR1; = L [AR1,P#0.0]` (oracle lift119 FC
//! 3350, FC 3352). The frame declares one where the code reaches into a
//! scalar by a narrower width: an ARRAY over the whole variable of
//! elements of that width, BOOLs, BYTEs (`L LB 1` into a DWORD, lift120
//! FC 3360) or WORDs (`L LW 2`, FC 3361). A variable may carry several,
//! one per width (FC 3360). Over an ARRAY of scalars the view keeps the
//! ARRAY's dimensions and splits each element in one more (lift183).

use super::{
    Address, Aggregate, BlockType, Frame, Home, Owner, Var,
    layout::{
        ArrayLayout, Content, DATE_AND_TIME_BITS, Group, Slot, Space, bit_address, row_major,
    },
    projection::Projection,
};
use crate::lower::{FormalReach, PointerFrom};
use crate::machine::{Bits, Cell, Kind};
use sclbench_mc7::{AddressRegister, Area, Bounds, DataType, Operand, Section, Width};
use std::collections::{BTreeMap, BTreeSet};

/// The lower bounds indexed accesses subtract, by displacement and width
/// ([`crate::lower::CodeFacts::lowers`]).
pub(super) type Lowers = BTreeMap<(u16, Width), BTreeSet<i32>>;

/// A view the frame declares: the ARRAY variable `var` over `base`.
#[derive(Debug, Clone, Copy)]
pub(super) struct View {
    pub(super) var: usize,
    pub(super) base: usize,
    /// The variables of an ARRAY OF STRUCT view's members, one projection
    /// each: the first and how many.
    pub(super) members: Option<(usize, usize)>,
}

/// What an `ARRAY OF STRUCT` AT view would overlay: the variable, and the
/// bytes from its start to a whole's and of the variable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct StructViewBase {
    pub(crate) var: usize,
    pub(crate) offset: u16,
    pub(crate) bytes: u16,
}

/// A STRUCT AT view with padding, inferred from an access that starts
/// inside a scalar array element rather than at its element boundary.
#[derive(Debug, Clone, Copy)]
pub(super) struct OverlayView {
    var: usize,
    base: usize,
    home: HomeKey,
    start: u32,
    offset: u16,
    width: Width,
    field: usize,
}

/// A view a block needs: elements of `width` over the scalar `base` of
/// `home`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Need {
    home: HomeKey,
    base: usize,
    width: WidthKey,
    /// The lower bound of a view wider than the ARRAY's elements, `words
    /// AT flags : ARRAY[1..8] OF DWORD`; a narrower one's is 0.
    lower: i16,
    /// Whether the code reaches the BOOLs as the members of an ARRAY OF
    /// STRUCT ([`crate::lower::CodeFacts::members`]).
    members: bool,
}

/// Where an access reaches: its home, first bit and width.
#[derive(Debug, Clone, Copy)]
struct Reach {
    home: HomeKey,
    bit: u32,
    width: Width,
}

/// A scalar of a home: its variable, first bit and size.
#[derive(Debug, Clone, Copy)]
struct Scalar {
    var: usize,
    start: u32,
    bits: u32,
}

/// What a view overlays: the first bit, the bits of one element (the
/// scalar itself, for a scalar), which the view's last dimension splits,
/// and the dimensions of an ARRAY before it.
#[derive(Debug, Clone)]
struct Overlaid {
    start: u32,
    element: u32,
    dims: Vec<Bounds>,
}

/// The homes a view lies in: the temporaries, or an FB's instance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum HomeKey {
    Local,
    Instance,
}

/// The widths a view's elements have.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum WidthKey {
    Bit,
    Byte,
    Word,
    Dword,
}

impl WidthKey {
    fn of(width: Width) -> Option<WidthKey> {
        match width {
            Width::Bit => Some(WidthKey::Bit),
            Width::Byte => Some(WidthKey::Byte),
            Width::Word => Some(WidthKey::Word),
            Width::Dword => Some(WidthKey::Dword),
        }
    }

    fn kind(self) -> Kind {
        match self {
            WidthKey::Bit => Kind::Bool,
            WidthKey::Byte => Kind::Bits(Bits::Byte),
            WidthKey::Word => Kind::Bits(Bits::Word),
            WidthKey::Dword => Kind::Bits(Bits::DWord),
        }
    }

    /// The suffix of the view's name.
    fn suffix(self) -> &'static str {
        match self {
            WidthKey::Bit => "bits",
            WidthKey::Byte => "bytes",
            WidthKey::Word => "words",
            WidthKey::Dword => "dwords",
        }
    }
}

impl HomeKey {
    fn home(self) -> Home {
        match self {
            HomeKey::Local => Home::Local,
            HomeKey::Instance => Home::Instance,
        }
    }
}

impl Frame<'_> {
    /// Declares the views the code's `operands` reach into.
    pub(super) fn add_views(
        &mut self,
        operands: &[&Operand],
        lowers: &Lowers,
        members: &BTreeSet<u16>,
    ) {
        let mut needs = operands
            .iter()
            .filter_map(|operand| self.need(operand, lowers, members))
            .collect::<BTreeSet<_>>();
        // A view of members holds every bit a BOOL ARRAY's would.
        let membered = needs
            .iter()
            .filter(|need| need.members)
            .map(|need| (need.home, need.base, need.width))
            .collect::<BTreeSet<_>>();
        needs
            .retain(|need| need.members || !membered.contains(&(need.home, need.base, need.width)));
        // A constant subscript shows no bound: the view takes the one an
        // index subtracts, if any.
        let bounded = needs
            .iter()
            .filter(|need| need.lower != 0)
            .map(|need| (need.home, need.base, need.width))
            .collect::<BTreeSet<_>>();
        needs.retain(|need| {
            need.lower != 0 || !bounded.contains(&(need.home, need.base, need.width))
        });
        for need in needs {
            self.add_view(need);
        }
    }

    /// Declares the views an FC reaches through the pointer of a scalar
    /// formal, `w_bits AT w : ARRAY[0..15] OF BOOL`: the formal's actual
    /// is a space of its own holding the formal at byte 0 and its views,
    /// element `i` of a BOOL view at bit `i` of it as over a temporary
    /// (oracle lift120 FC 3363, lift419 FC9986-FC9992: `wb[15]` is `A
    /// [AR1,P#1.7]`, `dw2[1]` of a DWORD `L W [AR1,P#2.0]`).
    ///
    /// An FB reaches a view over a scalar IN_OUT through the pointer the
    /// instance would keep at the IN_OUT's byte were it a STRUCT, while it
    /// holds the scalar there: a space as an FC's formal's, at the bytes
    /// the code reads, whatever they hold (oracle lift422 FB10008,
    /// FB10009, lift423 FB10013).
    pub(super) fn add_formal_views(
        &mut self,
        reaches: &BTreeMap<PointerFrom, BTreeSet<FormalReach>>,
    ) {
        for (&through, reached) in reaches {
            let base = match (self.block, through) {
                (BlockType::Fc, PointerFrom::Parameter(index)) => self.formal_at(index),
                (BlockType::Fb, PointerFrom::Instance(byte)) => self
                    .instance
                    .pointers
                    .iter()
                    .find(|slot| slot.byte == byte)
                    .map(|slot| slot.var)
                    .or_else(|| self.in_out_scalar_at(byte)),
                _ => None,
            };
            let Some(base) = base else {
                continue;
            };
            // A STRUCT formal is reached by its members through the same
            // pointer: a view only where a byte lies inside a member.
            if self.struct_formal(base) {
                if reached.iter().any(|reach| self.inside_member(base, reach)) {
                    self.add_formal_view(base, Width::Byte);
                }
                continue;
            }
            // An ARRAY formal has its space already, a scalar one takes a
            // space holding it at byte 0.
            if !self.formals.contains_key(&base) && self.scalar_bits(base).is_some() {
                let mut space = Space::default();
                space.slots.push(Slot {
                    byte: 0,
                    bit: None,
                    var: base,
                });
                self.formals.insert(base, space);
            }
            let widths = reached
                .iter()
                .map(|reach| reach.width)
                .collect::<BTreeSet<_>>();
            for width in widths {
                self.add_formal_view(base, width);
            }
        }
    }

    /// Whether formal `base` is a STRUCT the block declares and passes by
    /// its address.
    fn struct_formal(&self, base: usize) -> bool {
        self.vars[base].owner == Owner::Block
            && self.vars[base].ty == DataType::Struct
            && self
                .struct_spans(Home::Formal(base))
                .any(|(var, ..)| var == base)
    }

    /// Whether a byte access through the pointer of STRUCT formal `base`
    /// lies in a member that is no BYTE of its own: `rawb[0] := 1` over a
    /// WORD at the STRUCT's first bytes is `T LB 0` through its pointer
    /// (oracle mega11 FC195).
    fn inside_member(&self, base: usize, reach: &FormalReach) -> bool {
        let address = Address {
            home: Home::Formal(base),
            byte: reach.byte.unwrap_or(0),
            bit: 0,
            width: Width::Byte,
        };
        reach.width == Width::Byte
            && reach.byte.is_some()
            && self.scalar_holding(address).is_some_and(|member| {
                member.bits > 8 && self.vars[member.var].owner == Owner::Member
            })
    }

    /// The FB's scalar IN_OUT at `byte` of its instance.
    pub(super) fn in_out_scalar_at(&self, byte: u16) -> Option<usize> {
        self.instance
            .slots
            .iter()
            .find(|slot| slot.byte == byte && slot.bit.is_none())
            .map(|slot| slot.var)
            .filter(|&var| self.vars[var].section == Section::InOut)
            .filter(|&var| matches!(self.vars[var].owner, Owner::Block))
    }

    /// A view of `width` elements over formal `base`, splitting each
    /// element of an ARRAY formal in one more dimension (oracle lift422
    /// FC10010: `ab[17]` of `ARRAY[0..1] OF WORD` is `A [AR1,P#2.1]`).
    fn add_formal_view(&mut self, base: usize, width: Width) {
        let home = Home::Formal(base);
        let Some(width) = WidthKey::of(width).filter(|&width| width != WidthKey::Dword) else {
            return;
        };
        let kind = width.kind();
        let Some(overlaid) = self.overlaid(home, base) else {
            return;
        };
        let Some(upper) = (kind.bits() < overlaid.element)
            .then(|| i16::try_from(overlaid.element / kind.bits() - 1).ok())
            .flatten()
        else {
            return;
        };
        let var = self.vars.len();
        self.vars.push(Var {
            name: self.view_name(base, width),
            ty: DataType::Array,
            section: self.vars[base].section,
            owner: Owner::View { base },
        });
        let mut dims = overlaid.dims;
        dims.push(Bounds { lower: 0, upper });
        let start = overlaid.start;
        let layout = ArrayLayout::of(var, home, start, start, kind, &dims);
        if let Some(space) = self.formals.get_mut(&base) {
            space.arrays.push(layout);
        }
        self.views.push(View {
            var,
            base,
            members: None,
        });
    }

    /// Declares byte-padded STRUCT views needed by accesses that an ARRAY
    /// view cannot express, as in `value` after two padding bytes (oracle
    /// lift265 FC4035).
    pub(super) fn add_overlay_views(&mut self, operands: &[&Operand]) {
        let needs = operands
            .iter()
            .filter_map(|operand| self.overlay_need(operand))
            .collect::<BTreeSet<_>>();
        for (home, base, offset, width) in needs {
            self.add_overlay_view(home, base, offset, width, bits_type(width));
        }
    }

    /// The words and double words of an ANY or a DATE_AND_TIME of the
    /// block that the code only moves to or from INT or DINT variables, and
    /// their type: `cnt := view.num` of `view AT tmp : STRUCT syn : BYTE;
    /// typ : BYTE; num : INT; ..` is `L LW 2; T #cnt`, which an ARRAY OF
    /// WORD reads as WORD_TO_INT, and with Scl_SetOKFlag that conversion
    /// copies the OK flag where the code does not (oracle mega11 FC157). A
    /// padded view's `value` of the type compiles to the same load.
    pub(super) fn typed_uses(
        &self,
        operands: &[&Operand],
        moves: &[(&Operand, &Operand)],
    ) -> BTreeMap<Address, DataType> {
        let mut uses = BTreeMap::<Address, usize>::new();
        for address in operands
            .iter()
            .filter_map(|operand| self.typed_spot(operand))
        {
            *uses.entry(address).or_default() += 1;
        }
        let mut types = BTreeMap::<Address, Vec<DataType>>::new();
        for &(from, to) in moves {
            for (spot, other) in [(from, to), (to, from)] {
                let Some(address) = self.typed_spot(spot) else {
                    continue;
                };
                let ty = match self.cell_via(other, None) {
                    Some(Cell::Var(var)) => self.vars[var].ty,
                    _ => continue,
                };
                let fits = matches!(
                    (address.width, ty),
                    (Width::Word, DataType::Int) | (Width::Dword, DataType::DInt)
                );
                if fits {
                    types.entry(address).or_default().push(ty);
                }
            }
        }
        types
            .into_iter()
            .filter_map(|(address, tys)| {
                let ty = *tys.first()?;
                let alike = tys.iter().all(|&other| other == ty);
                (alike && uses.get(&address) == Some(&tys.len())).then_some((address, ty))
            })
            .collect()
    }

    /// A word or a double word at a whole byte of an ANY or a
    /// DATE_AND_TIME the block declares.
    fn typed_spot(&self, operand: &Operand) -> Option<Address> {
        let address = Frame::located(operand)?;
        let home = match address.home {
            Home::Local => HomeKey::Local,
            Home::Instance => HomeKey::Instance,
            _ => return None,
        };
        let size = match address.width {
            Width::Word => 16,
            Width::Dword => 32,
            Width::Bit | Width::Byte => return None,
        };
        let scalar = self.scalar_holding(address)?;
        let offset = bit_address(address.byte, address.bit).checked_sub(scalar.start)?;
        let var = &self.vars[scalar.var];
        (self.declared_in(home, var.section)
            && var.owner == Owner::Block
            && matches!(var.ty, DataType::Any | DataType::DateAndTime)
            && offset + size <= scalar.bits
            && offset.is_multiple_of(8))
        .then_some(address)
    }

    /// Declares a padded view for each of the `typed` words and double
    /// words ([`Frame::typed_uses`]).
    pub(super) fn add_typed_views(&mut self, typed: &BTreeMap<Address, DataType>) {
        for (&address, &ty) in typed {
            let home = match address.home {
                Home::Local => HomeKey::Local,
                Home::Instance => HomeKey::Instance,
                _ => continue,
            };
            let Some(scalar) = self.scalar_holding(address) else {
                continue;
            };
            let bit = bit_address(address.byte, address.bit);
            let Some(offset) = bit
                .checked_sub(scalar.start)
                .and_then(|offset| u16::try_from(offset / 8).ok())
            else {
                continue;
            };
            self.add_overlay_view(home, scalar.var, offset, address.width, ty);
        }
    }

    /// Whether a view over a variable of `section` in `home` is declared
    /// where the variable is.
    fn declared_in(&self, home: HomeKey, section: Section) -> bool {
        match (home, section) {
            (HomeKey::Local, Section::Temp) => true,
            (HomeKey::Instance, Section::In | Section::Out | Section::Stat) => {
                self.block == BlockType::Fb
            }
            _ => false,
        }
    }

    fn overlay_need(&self, operand: &Operand) -> Option<(HomeKey, usize, u16, Width)> {
        let address = Frame::located(operand)?;
        let home = match address.home {
            Home::Local => HomeKey::Local,
            Home::Instance => HomeKey::Instance,
            _ => return None,
        };
        if address.width == Width::Bit || address.bit != 0 {
            return None;
        }
        let size = WidthKey::of(address.width)?.kind().bits();
        self.space(address.home)?
            .arrays
            .iter()
            .find_map(|array| {
                let (start, bits) = self.array_span(address.home, array.var)?;
                let element = array.kind()?.bits();
                let bit = bit_address(address.byte, address.bit);
                let offset = bit.checked_sub(start)?;
                let end = offset.checked_add(size)?;
                let declared = match (home, self.vars[array.var].section) {
                    (HomeKey::Local, Section::Temp) => true,
                    (HomeKey::Instance, Section::In | Section::Out | Section::Stat) => {
                        self.block == BlockType::Fb
                    }
                    _ => false,
                };
                (declared
                    && matches!(element, 1 | 8)
                    && size > element
                    && end <= bits
                    && !offset.is_multiple_of(size)
                    && offset.is_multiple_of(8))
                .then(|| {
                    Some((
                        home,
                        array.var,
                        u16::try_from(offset / 8).ok()?,
                        address.width,
                    ))
                })?
            })
            .or_else(|| self.member_overlay_need(address, home))
            .or_else(|| self.scalar_overlay_need(address, home))
    }

    /// A word or a double word inside an ANY or a DATE_AND_TIME of the
    /// block, off its own boundary: `view.ptr` of `view AT tmp : STRUCT
    /// syn : BYTE; typ : BYTE; num : INT; blk : WORD; ptr : DWORD; END_STRUCT`
    /// is `L LD 6` of the ANY's ten bytes, which no ARRAY of DWORDs
    /// reaches, as a padded view's `value` compiles (oracle mega11 FC157).
    fn scalar_overlay_need(
        &self,
        address: Address,
        home: HomeKey,
    ) -> Option<(HomeKey, usize, u16, Width)> {
        let size = WidthKey::of(address.width)?.kind().bits();
        let bit = bit_address(address.byte, address.bit);
        let scalar = self.scalar_holding(address)?;
        let offset = bit.checked_sub(scalar.start)?;
        let var = &self.vars[scalar.var];
        let declared = match (home, var.section) {
            (HomeKey::Local, Section::Temp) => true,
            (HomeKey::Instance, Section::In | Section::Out | Section::Stat) => {
                self.block == BlockType::Fb
            }
            _ => false,
        };
        (declared
            && var.owner == Owner::Block
            && matches!(var.ty, DataType::Any | DataType::DateAndTime)
            && size > 8
            && offset + size <= scalar.bits
            && offset.is_multiple_of(8)
            && !offset.is_multiple_of(size))
        .then(|| {
            Some((
                home,
                scalar.var,
                u16::try_from(offset / 8).ok()?,
                address.width,
            ))
        })?
    }

    /// A word inside a wider scalar member of a STRUCT the block declares:
    /// SCL reaches it through a view over the whole STRUCT, `tv.d_w0 :=
    /// INT_TO_WORD(i)` is `L #i; T LW 4` into DWORD `t.d` at L 2.0, as
    /// `t_overlay_2.value` of a padded view compiles (oracle lift409
    /// FB9944, FB9945 alike).
    fn member_overlay_need(
        &self,
        address: Address,
        home: HomeKey,
    ) -> Option<(HomeKey, usize, u16, Width)> {
        let size = WidthKey::of(address.width)?.kind().bits();
        let bit = bit_address(address.byte, address.bit);
        let member = self.scalar_holding(address)?;
        if self.vars[member.var].owner == Owner::Block
            || member.bits <= size
            || bit + size > member.start + member.bits
        {
            return None;
        }
        let (base, start, _) = self.held_span(address.home, bit)?;
        let declared = match (home, self.vars[base].section) {
            (HomeKey::Local, Section::Temp) => true,
            (HomeKey::Instance, Section::In | Section::Out | Section::Stat) => {
                self.block == BlockType::Fb
            }
            _ => false,
        };
        let offset = bit.checked_sub(start)?;
        (declared && self.vars[base].ty == DataType::Struct && offset.is_multiple_of(16))
            .then(|| Some((home, base, u16::try_from(offset / 8).ok()?, address.width)))?
    }

    fn add_overlay_view(
        &mut self,
        home: HomeKey,
        base: usize,
        offset: u16,
        width: Width,
        value: DataType,
    ) {
        let taken = |name: &str| {
            self.vars
                .iter()
                .any(|var| var.name.eq_ignore_ascii_case(name))
        };
        let stem = format!("{}_overlay_{offset}", self.name(base));
        let name = (0..)
            .map(|n| {
                if n == 0 {
                    stem.clone()
                } else {
                    format!("{stem}{n}")
                }
            })
            .find(|name| !taken(name))
            .unwrap_or(stem);
        let var = self.vars.len();
        self.vars.push(Var {
            name: name.clone(),
            ty: DataType::Struct,
            section: self.section(base),
            owner: Owner::View { base },
        });
        let field = self.vars.len();
        self.vars.push(Var {
            name: format!("{name}.value"),
            ty: value,
            section: self.section(base),
            owner: Owner::Member,
        });
        let start = self
            .array_span(home.home(), base)
            .map(|(start, _)| start)
            .or_else(|| self.struct_start(home.home(), base))
            .or_else(|| self.start(home.home(), base))
            .unwrap_or(0);
        self.overlay_views.push(OverlayView {
            var,
            base,
            home,
            start,
            offset,
            width,
            field,
        });
    }

    /// The padding of an overlay view and the type of its `value`.
    pub(crate) fn overlay_shape(&self, var: usize) -> Option<(u16, DataType)> {
        self.overlay_views
            .iter()
            .find(|view| view.var == var)
            .map(|view| (view.offset, self.vars[view.field].ty))
    }

    /// Where the `value` of an overlay view lies, for a whole copy a load
    /// of it begins (oracle lift404 FB9983).
    pub(super) fn overlay_spot(&self, field: usize) -> Option<(Home, u16)> {
        let view = self.overlay_views.iter().find(|view| view.field == field)?;
        let bit = view.start + u32::from(view.offset) * 8;
        Some((view.home.home(), u16::try_from(bit / 8).ok()?))
    }

    pub(super) fn overlay_member(&self, address: Address) -> Option<usize> {
        self.overlay_views.iter().find_map(|view| {
            let home = match view.home {
                HomeKey::Local => Home::Local,
                HomeKey::Instance => Home::Instance,
            };
            (address.home == home
                && address.width == view.width
                && address.bit == 0
                && bit_address(address.byte, 0) == view.start + u32::from(view.offset) * 8)
                .then_some(view.field)
        })
    }

    fn overlay_members(&self, base: usize) -> impl Iterator<Item = usize> + '_ {
        self.overlay_views
            .iter()
            .filter(move |view| view.base == base)
            .map(|view| view.field)
    }

    fn add_view(&mut self, need: Need) {
        let narrower = self
            .overlaid(need.home.home(), need.base)
            .is_some_and(|overlaid| need.width.kind().bits() < overlaid.element);
        if need.lower != 0 || !narrower {
            self.add_wider_view(need);
            return;
        }
        let Need {
            home, base, width, ..
        } = need;
        let kind = width.kind();
        let Some(overlaid) = self.overlaid(home.home(), base) else {
            return;
        };
        if need.members {
            self.add_member_view(home, base, overlaid);
            return;
        }
        let Ok(upper) = i16::try_from(overlaid.element / kind.bits() - 1) else {
            return;
        };
        let var = self.vars.len();
        self.vars.push(Var {
            name: self.view_name(base, width),
            ty: DataType::Array,
            section: self.vars[base].section,
            owner: Owner::View { base },
        });
        let mut dims = overlaid.dims;
        dims.push(Bounds { lower: 0, upper });
        let start = overlaid.start;
        let layout = ArrayLayout::of(var, home.home(), start, start, kind, &dims);
        let space = match home {
            HomeKey::Local => &mut self.local,
            HomeKey::Instance => &mut self.instance,
        };
        space.arrays.push(layout);
        self.views.push(View {
            var,
            base,
            members: None,
        });
    }

    /// `sw_bits AT sw : ARRAY[1..6] OF STRUCT x0 : BOOL; ..; x15 : BOOL;
    /// END_STRUCT` over `ARRAY[1..6] OF WORD`, a projection per member
    /// (oracle lift614 FB961-FB963).
    fn add_member_view(&mut self, home: HomeKey, base: usize, overlaid: Overlaid) {
        if overlaid.dims.is_empty() {
            return;
        }
        let var = self.vars.len();
        let name = self.view_name(base, WidthKey::Bit);
        let section = self.vars[base].section;
        self.vars.push(Var {
            name: name.clone(),
            ty: DataType::Array,
            section,
            owner: Owner::View { base },
        });
        let first = self.vars.len();
        for bit in 0..overlaid.element {
            let member = self.vars.len();
            self.vars.push(Var {
                name: name.clone(),
                // As an interface's ARRAY OF STRUCT gives its projections.
                ty: DataType::Array,
                section,
                owner: Owner::Member,
            });
            let space = match home {
                HomeKey::Local => &mut self.local,
                HomeKey::Instance => &mut self.instance,
            };
            space.add_projection(
                member,
                home.home(),
                overlaid.start,
                Projection {
                    name: name.clone(),
                    base: overlaid.start + bit,
                    element: Content::Scalar(Kind::Bool),
                    dims: overlaid.dims.clone(),
                    factors: row_major(&overlaid.dims, overlaid.element),
                    groups: vec![Group {
                        rank: overlaid.dims.len(),
                        member: format!(".x{bit}"),
                    }],
                    member_shapes: vec![None],
                },
            );
        }
        let count = usize::try_from(overlaid.element).unwrap_or(0);
        self.views.push(View {
            var,
            base,
            members: Some((first, count)),
        });
    }

    /// A view of elements wider than the ARRAY's under it, `words AT flags
    /// : ARRAY[1..8] OF DWORD` over `ARRAY[0..255] OF BOOL`, whose index
    /// counts from the bound the code subtracts (oracle lift250 FB 3988).
    fn add_wider_view(&mut self, need: Need) {
        let Need {
            home,
            base,
            width,
            lower,
            ..
        } = need;
        let kind = width.kind();
        let Some((start, bits)) = self.array_span(home.home(), base) else {
            return;
        };
        let count = bits / kind.bits();
        let Some(upper) = i16::try_from(count)
            .ok()
            .and_then(|count| lower.checked_add(count - 1))
        else {
            return;
        };
        let var = self.vars.len();
        self.vars.push(Var {
            name: self.view_name(base, width),
            ty: DataType::Array,
            section: self.vars[base].section,
            owner: Owner::View { base },
        });
        let dims = [Bounds { lower, upper }];
        let layout = ArrayLayout::of(var, home.home(), start, start, kind, &dims);
        let space = match home {
            HomeKey::Local => &mut self.local,
            HomeKey::Instance => &mut self.instance,
        };
        space.arrays.push(layout);
        self.views.push(View {
            var,
            base,
            members: None,
        });
    }

    /// The first bit and the bits of a one-dimensional ARRAY of scalars of
    /// the block's own.
    fn array_span(&self, home: Home, base: usize) -> Option<(u32, u32)> {
        let array = self
            .space(home)?
            .arrays
            .iter()
            .find(|array| array.var == base)?;
        let element = array.kind()?.bits();
        let own = array.root == array.base
            && array.groups.len() == 1
            && self.vars[base].owner == Owner::Block
            && array.factors == row_major(&array.dims, element);
        let mut items = 1u32;
        for dim in &array.dims {
            items = items.checked_mul(
                u32::try_from(i32::from(dim.upper) - i32::from(dim.lower) + 1).ok()?,
            )?;
        }
        own.then_some((array.base, items.checked_mul(element)?))
    }

    /// A view over `base` of elements wider than its own, when the code
    /// subtracts one lower bound from their index and they tile it.
    fn wider(&self, home: HomeKey, base: usize, reach: Reach, lowers: &Lowers) -> Option<Need> {
        let width = WidthKey::of(reach.width)?;
        let (start, bits) = self.array_span(home.home(), base)?;
        let element = self
            .space(home.home())?
            .arrays
            .iter()
            .find(|array| array.var == base)?
            .kind()?
            .bits();
        let size = width.kind().bits();
        let byte = u16::try_from(reach.bit / 8).ok()?;
        let [lower] = lowers.get(&(byte, reach.width))?.iter().collect::<Vec<_>>()[..] else {
            return None;
        };
        let lower = i16::try_from(*lower).ok()?;
        let tiles = start == reach.bit && size > element && bits.is_multiple_of(size);
        let declared = home == HomeKey::Local && self.vars[base].section == Section::Temp;
        (tiles && declared).then_some(Need {
            home,
            base,
            width,
            lower,
            members: false,
        })
    }

    /// `t_bits`, unless a variable has that name already.
    pub(super) fn view_name(&self, base: usize, width: WidthKey) -> String {
        let stem = format!("{}_{}", self.name(base), width.suffix());
        let taken = |name: &str| {
            self.vars
                .iter()
                .any(|var| var.name.eq_ignore_ascii_case(name))
        };
        (0..)
            .map(|n| match n {
                0 => stem.clone(),
                n => format!("{stem}{n}"),
            })
            .find(|name| !taken(name))
            .unwrap_or(stem)
    }

    /// The view an access needs: a direct address inside a scalar that is
    /// not the scalar, or an element through AR1 whose displacement is a
    /// scalar's address.
    fn need(&self, operand: &Operand, lowers: &Lowers, members: &BTreeSet<u16>) -> Option<Need> {
        if let Some(reach) = indexed_reach(operand) {
            let home = reach.home.home();
            let arrays = &self.space(home)?.arrays;
            let scalar = |array: &&ArrayLayout| array.root == reach.bit && array.kind().is_some();
            if let Some(array) = arrays.iter().find(scalar) {
                let membered = reach.width == Width::Bit
                    && u16::try_from(reach.bit / 8).is_ok_and(|byte| members.contains(&byte));
                return self
                    .viewable(reach.home, array.var, reach.width)
                    .map(|need| Need {
                        members: membered,
                        ..need
                    })
                    .or_else(|| self.wider(reach.home, array.var, reach, lowers));
            }
            let base = self.scalar_starting(home, reach.bit)?;
            return self.viewable(reach.home, base, reach.width);
        }
        let address = Frame::located(operand)?;
        let home = match address.home {
            Home::Local => HomeKey::Local,
            Home::Instance => HomeKey::Instance,
            _ => return None,
        };
        let found = self.direct(address);
        if !matches!(found, None | Some(super::Found::Free))
            && !(matches!(found, Some(super::Found::Element(_)))
                && self.wider_direct(home, address).is_some())
        {
            return None;
        }
        let Some(scalar) = self
            .scalar_holding(address)
            .filter(|scalar| self.vars[scalar.var].owner == Owner::Block)
            .or_else(|| self.struct_holding(address))
            .or_else(|| self.element_holding(address))
        else {
            return self.wider_direct(home, address);
        };
        let size = WidthKey::of(address.width)?.kind().bits();
        let offset = bit_address(address.byte, address.bit) - scalar.start;
        // Every copy of an ANY moves its last WORD, `T LW 8` (lift131 FC
        // 3464, lift230 FC 3912): no view's element.
        let copied = self.ty(scalar.var) == DataType::Any && offset == 64;
        let inside = !copied
            && offset + size <= scalar.bits
            && size < scalar.bits
            && offset.is_multiple_of(size);
        inside
            .then(|| self.viewable(home, scalar.var, address.width))
            .flatten()
            .or_else(|| self.wider_direct(home, address))
    }

    /// A view an address reaches with elements wider than the ARRAY's
    /// under it, `T LD 210; T LD 214` into `ARRAY[0..1, 0..31] OF BOOL`
    /// for `v[0] := 0; v[1] := 0`: the view
    /// starts at 0 unless an index shows its bound.
    fn wider_direct(&self, home: HomeKey, address: Address) -> Option<Need> {
        let width = WidthKey::of(address.width)?;
        let size = width.kind().bits();
        let bit = bit_address(address.byte, address.bit);
        let space = self.space(home.home())?;
        space.arrays.iter().find_map(|array| {
            let (start, bits) = self.array_span(home.home(), array.var)?;
            // DWORD views over BYTE and BOOL arrays can leave trailing bytes
            // uncovered (oracle lift264 FC4033/4034). Wider element arrays
            // are whole-array copies instead (oracle lift1985 FC1985).
            let element = array
                .kind()
                .filter(|&kind| matches!(kind, Kind::Bool | Kind::Bits(Bits::Byte)))?
                .bits();
            let tiles = (start..start + bits).contains(&bit)
                && size > element
                && (bit - start).is_multiple_of(size);
            let declared = home == HomeKey::Local && self.vars[array.var].section == Section::Temp;
            (tiles && declared).then_some(Need {
                home,
                base: array.var,
                width,
                lower: 0,
                members: false,
            })
        })
    }

    /// A view of `width` elements over `base`, when SCL declares one there:
    /// over a temporary, or a formal or static of an FB (lift119 FB 3355,
    /// FB 3356); an FC's formal and an FB's IN_OUT are reached through a
    /// pointer (`add_formal_views`).
    fn viewable(&self, home: HomeKey, base: usize, width: Width) -> Option<Need> {
        // A DWORD inside a scalar is the ANY's area pointer, which the
        // code copies with the ANY (oracle lift230 FC 3911), not a view.
        let width = WidthKey::of(width).filter(|&width| width != WidthKey::Dword)?;
        if width.kind().bits() >= self.overlaid(home.home(), base)?.element {
            return None;
        }
        let var = &self.vars[base];
        let declared = match (home, var.section) {
            (HomeKey::Local, Section::Temp) => true,
            (HomeKey::Instance, Section::In | Section::Out | Section::Stat) => {
                self.block == BlockType::Fb
            }
            _ => false,
        };
        (declared && var.owner == Owner::Block).then_some(Need {
            home,
            base,
            width,
            lower: 0,
            members: false,
        })
    }

    /// The variable an `ARRAY OF STRUCT` AT view over byte `byte` of
    /// `home` would overlay, and the bytes to `byte` from its start and
    /// in all: a scalar of the block or an ARRAY of scalars it declares,
    /// where SCL declares a view (`viewable`). STEP 7 keeps no trace of
    /// the view; a whole copy out of it or into it moves the words of the
    /// variable under it (oracle lift403e FB9960-FB9962).
    pub(crate) fn struct_view_base(&self, home: Home, byte: u16) -> Option<StructViewBase> {
        let key = match home {
            Home::Local => HomeKey::Local,
            Home::Instance => HomeKey::Instance,
            _ => return None,
        };
        let bit = bit_address(byte, 0);
        let address = Address {
            home,
            byte,
            bit: 0,
            width: Width::Byte,
        };
        let (var, start, bits) = self
            .scalar_holding(address)
            .filter(|scalar| self.vars[scalar.var].owner == Owner::Block)
            .map(|scalar| (scalar.var, scalar.start, scalar.bits))
            .or_else(|| self.held_span(home, bit))?;
        let declared = match (key, self.vars[var].section) {
            (HomeKey::Local, Section::Temp) => true,
            (HomeKey::Instance, Section::In | Section::Out | Section::Stat) => {
                self.block == BlockType::Fb
            }
            _ => false,
        };
        if !declared || self.vars[var].owner != Owner::Block || self.ty(var) == DataType::Any {
            return None;
        }
        Some(StructViewBase {
            var,
            offset: u16::try_from((bit - start) / 8).ok()?,
            bytes: u16::try_from(bits / 8).ok()?,
        })
    }

    /// The array of `home`, or the STRUCT, whose bits hold `bit`: its
    /// variable, first bit and bits.
    fn held_span(&self, home: Home, bit: u32) -> Option<(usize, u32, u32)> {
        let space = self.space(home)?;
        let arrays = space.arrays.iter().filter_map(|array| {
            let (start, bits) = self.array_span(home, array.var)?;
            Some((array.var, start, bits))
        });
        // A STRUCT the block declares (oracle lift405 FB9991, `holderview
        // AT holder : STRUCT ..`).
        let structs = self.struct_spans(home);
        arrays.chain(structs).find(|&(var, start, bits)| {
            self.vars[var].owner == Owner::Block && (start..start + bits).contains(&bit)
        })
    }

    /// The STRUCTs of `home` the block declares: variable, first bit and
    /// bits.
    fn struct_spans(&self, home: Home) -> impl Iterator<Item = (usize, u32, u32)> + '_ {
        self.space(home).into_iter().flat_map(move |space| {
            space
                .aggregates
                .iter()
                .filter(|held| held.kind == Aggregate::Struct)
                .filter_map(move |held| {
                    let bytes = self.struct_bytes(home, held.slot.var)?;
                    Some((
                        held.slot.var,
                        bit_address(held.slot.byte, 0),
                        u32::from(bytes) * 8,
                    ))
                })
        })
    }

    /// The STRUCT of the block whose bytes hold `bit`.
    fn held_struct(&self, home: Home, bit: u32) -> Option<(usize, u32, u32)> {
        self.struct_spans(home).find(|&(var, start, bits)| {
            self.vars[var].owner == Owner::Block && (start..start + bits).contains(&bit)
        })
    }

    /// The first bit of a STRUCT the block declares in `home`.
    fn struct_start(&self, home: Home, var: usize) -> Option<u32> {
        self.space(home)?
            .aggregates
            .iter()
            .find(|held| held.kind == Aggregate::Struct && held.slot.var == var)
            .map(|held| bit_address(held.slot.byte, 0))
    }

    /// The scalar of `home` whose bits hold `address`.
    fn scalar_holding(&self, address: Address) -> Option<Scalar> {
        let bit = bit_address(address.byte, address.bit);
        self.space(address.home)?.scalar_slots().find_map(|slot| {
            let bits = self.scalar_bits(slot.var)?;
            let start = bit_address(slot.byte, 0);
            (slot.bit.is_none() && start <= bit && bit < start + bits).then_some(Scalar {
                var: slot.var,
                start,
                bits,
            })
        })
    }

    /// The STRUCT the block declares whose bytes hold a byte of
    /// `address`, as one scalar: `rawb AT box : ARRAY[0..23] OF BYTE` over
    /// a UDT-typed variable is `T LB 1` into the WORD member at its first
    /// bytes (oracle mega11 FC196). No BOOL view over a STRUCT: no bytes
    /// of ours show one; a word of a STRUCT is a move of a whole copy.
    fn struct_holding(&self, address: Address) -> Option<Scalar> {
        if address.width != Width::Byte {
            return None;
        }
        let bit = bit_address(address.byte, address.bit);
        let (var, start, bits) = self.held_struct(address.home, bit)?;
        Some(Scalar { var, start, bits })
    }

    /// The element of an ARRAY of `home` whose bits hold `address`, as a
    /// scalar of its own: a view over the ARRAY splits each element.
    fn element_holding(&self, address: Address) -> Option<Scalar> {
        let bit = bit_address(address.byte, address.bit);
        self.space(address.home)?.arrays.iter().find_map(|array| {
            let overlaid = self.overlaid(address.home, array.var)?;
            let (_, rest) = array.locate(bit)?;
            let start = bit - rest;
            (rest < overlaid.element).then_some(Scalar {
                var: array.var,
                start,
                bits: overlaid.element,
            })
        })
    }

    /// The storage a view over `base` overlays: a scalar of the block, or
    /// an ARRAY of scalars it declares, whose view has its dimensions and
    /// one more splitting each element, `bits AT stw : ARRAY[1..6, 0..15]
    /// OF BOOL` over `stw : ARRAY[1..6] OF WORD` (oracle lift183 FB 3729:
    /// `bits[k, 7]` is `(k - 1) * 16 + 7` bits from `stw`).
    fn overlaid(&self, home: Home, base: usize) -> Option<Overlaid> {
        if let Some((_, start, bits)) = self.struct_spans(home).find(|&(var, ..)| var == base) {
            return Some(Overlaid {
                start,
                element: bits,
                dims: Vec::new(),
            });
        }
        if let Some(bits) = self.scalar_bits(base) {
            return Some(Overlaid {
                start: self.start(home, base)?,
                element: bits,
                dims: Vec::new(),
            });
        }
        let array = self
            .space(home)?
            .arrays
            .iter()
            .find(|array| array.var == base)?;
        let element = match array.kind()? {
            Kind::Bool => return None,
            kind => kind.bits(),
        };
        let own = array.root == array.base
            && array.groups.len() == 1
            && self.vars[base].owner == Owner::Block
            && array.factors == row_major(&array.dims, element);
        own.then(|| Overlaid {
            start: array.base,
            element,
            dims: array.dims.clone(),
        })
    }

    /// The scalar of `home` that starts at bit `bit`.
    fn scalar_starting(&self, home: Home, bit: u32) -> Option<usize> {
        self.space(home)?
            .scalar_slots()
            .find(|slot| slot.bit.is_none() && bit_address(slot.byte, 0) == bit)
            .map(|slot| slot.var)
            .filter(|&var| self.scalar_bits(var).is_some())
    }

    /// The bits of a scalar wider than a BOOL, or of an ANY's ten bytes,
    /// which a view splits as well (oracle lift230 FC 3911).
    fn scalar_bits(&self, var: usize) -> Option<u32> {
        if self.ty(var) == DataType::Any {
            return Some(80);
        }
        if self.ty(var) == DataType::DateAndTime {
            return Some(DATE_AND_TIME_BITS);
        }
        let kind = Kind::of(self.ty(var))?;
        (kind != Kind::Bool).then(|| kind.bits())
    }

    /// The first bit of `var` in `home`.
    fn start(&self, home: Home, var: usize) -> Option<u32> {
        self.space(home)?
            .scalar_slots()
            .find(|slot| slot.var == var && slot.bit.is_none())
            .map(|slot| bit_address(slot.byte, 0))
    }

    /// The views over `base`, in the order declared.
    pub(crate) fn views_of(&self, base: usize) -> impl Iterator<Item = usize> + '_ {
        self.views
            .iter()
            .filter(move |view| view.base == base)
            .map(|view| view.var)
            .chain(
                self.overlay_views
                    .iter()
                    .filter(move |view| view.base == base)
                    .map(|view| view.var),
            )
            .chain(self.text_views_of(base))
    }

    /// The base of view `var`.
    pub(crate) fn view_base(&self, var: usize) -> Option<usize> {
        self.views
            .iter()
            .find(|view| view.var == var)
            .map(|view| view.base)
            .or_else(|| {
                self.overlay_views
                    .iter()
                    .find(|view| view.var == var || view.field == var)
                    .map(|view| view.base)
            })
            .or_else(|| self.text_view_base(var))
    }

    /// `var` and the variables sharing its storage: a view's base and the
    /// other views over it. A store into one changes them all; an
    /// absolute address also changes the absolutes it overlaps, `MB20` and
    /// `M20.0` (lift261 FC4020-4023).
    pub(crate) fn overlapping(&self, var: usize) -> impl Iterator<Item = usize> + '_ {
        let base = self.view_base(var).unwrap_or(var);
        let absolute = self
            .absolutes
            .iter()
            .find(|(index, _)| *index == var)
            .map(|(_, a)| *a);
        std::iter::once(base)
            .chain(self.views_of(base))
            .chain(self.overlay_members(base))
            .chain(absolute.into_iter().flat_map(|address| {
                self.absolutes
                    .iter()
                    .filter(move |(_, candidate)| address.overlaps(*candidate))
                    .flat_map(|(index, _)| std::iter::once(*index).chain(self.views_of(*index)))
            }))
    }
}

/// The home, displacement and width of an element through AR1 in L or the
/// instance, `= L [AR1,P#0.0]`, `A DIX [AR1,P#10.0]` (lift120 FB 3364).
fn indexed_reach(operand: &Operand) -> Option<Reach> {
    let Operand::RegisterIndirect {
        area: Some(area),
        register: AddressRegister::Ar1,
        width,
        byte,
        bit,
    } = *operand
    else {
        return None;
    };
    let home = match area {
        Area::L => HomeKey::Local,
        Area::Di => HomeKey::Instance,
        _ => return None,
    };
    Some(Reach {
        home,
        bit: bit_address(byte, bit),
        width,
    })
}

/// The bit string of a width, an overlay view's `value` the code reaches
/// with no type of its own.
fn bits_type(width: Width) -> DataType {
    match width {
        Width::Byte => DataType::Byte,
        Width::Word => DataType::Word,
        Width::Dword => DataType::DWord,
        Width::Bit => DataType::Bool,
    }
}
