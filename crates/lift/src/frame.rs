//! The block's declarations as the lifter addresses them: variables by
//! declaration index, temporaries and ARRAY elements by local address, an
//! FB's formals and statics by their address in the instance, and the
//! compiler's scratch area after the temporaries.

pub(crate) use crate::machine::{Aggregate, Aggregates, AnySlot, Home, InstanceId, Memory};
use crate::{
    ast::{DeclType, Expr, Init, Repeat, VarDecl},
    date_time::DateAndTime,
    error::{Reason, Unsupported},
    machine::{
        At, BitCell, Bits, Callee, Cell, Element, Indexed, Kind, Place, TextCell, TextEnd, TextRef,
        Ty, Within,
    },
    shape::{array_of, datetime_array, string_array, struct_fields},
};
use sclbench_mc7::{
    AddressRegister, Area, BlockKind, Bounds, DataType, Datum, Declaration, GlobalAddress,
    InitialValue, InstanceBlock, Operand, ParamArea, ParamDescriptor, Section, StructMember,
    TimerCounter, TypeShape, Width,
};
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

mod any;
mod build;
mod cells;
mod chunk;
mod layout;
mod passing;
mod projection;
mod textview;
mod typed;
mod view;

pub(crate) use any::{AnyHeader, AnyPart};
pub(crate) use chunk::{Part, Shape, StructView, ViewLayout, ViewShape, Whole, WholeOf};
pub(crate) use layout::{ArrayLayout, by_factor};
use layout::{Content, DATE_AND_TIME_BITS, Space, bit_address};
pub(crate) use passing::{ActualWrite, Passing};
pub(crate) use typed::Wanted;

/// The kind of block lifted: only an FB has an instance.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BlockType {
    Fc,
    Fb,
}

/// Where AR1 points for an access through it without an area: at the
/// actual of pointer formal `var`, as the formal's prologue loaded it, or
/// at an element of an array of that actual, a pointer the code computed
/// from the actual's address while the DB register stays at its DB.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Pointee {
    Actual(usize),
    Element(usize),
}

/// The item of `items` when it is the only one.
fn only(mut items: impl Iterator<Item = usize>) -> Option<usize> {
    match (items.next(), items.next()) {
        (Some(item), None) => Some(item),
        _ => None,
    }
}

/// A direct address in an absolute area the code names: `bit` counts for
/// a BOOL only.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Absolute {
    pub(crate) memory: Memory,
    pub(crate) byte: u16,
    pub(crate) bit: u8,
    pub(crate) width: Width,
}

impl Absolute {
    /// Whether two typed direct addresses name any of the same bits.
    pub(crate) fn overlaps(self, other: Self) -> bool {
        if self.memory != other.memory {
            return false;
        }
        let (start, end) = self.range();
        let (other_start, other_end) = other.range();
        start < other_end && other_start < end
    }

    fn range(self) -> (u32, u32) {
        let start = u32::from(self.byte) * 8
            + if self.width == Width::Bit {
                u32::from(self.bit)
            } else {
                0
            };
        let bits = match self.width {
            Width::Bit => 1,
            Width::Byte => 8,
            Width::Word => 16,
            Width::Dword => 32,
        };
        (start, start + bits)
    }
}

impl Absolute {
    /// The operand's absolute address, when it has one.
    pub(crate) fn of(operand: &Operand) -> Option<Absolute> {
        let (area, byte, bit, width) = match *operand {
            Operand::Bit { area, byte, bit } => (area, byte, bit, Width::Bit),
            Operand::Cell {
                area,
                width,
                offset,
            } => (area, offset, 0, width),
            _ => return None,
        };
        Some(Absolute {
            memory: Memory::of(area)?,
            byte,
            bit,
            width,
        })
    }

    /// The name SCL gives it, `M1.0`, `MB5`, `PIW256`, and its type.
    fn declared(self) -> (String, DataType) {
        let prefix = self.memory.prefix();
        let (size, ty) = match self.width {
            Width::Bit => {
                return (
                    format!("{prefix}{}.{}", self.byte, self.bit),
                    DataType::Bool,
                );
            }
            Width::Byte => ("B", DataType::Byte),
            Width::Word => ("W", DataType::Word),
            Width::Dword => ("D", DataType::DWord),
        };
        (format!("{prefix}{size}{}", self.byte), ty)
    }
}

/// A direct address in a home: the bit counts for a BOOL only.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Address {
    home: Home,
    byte: u16,
    bit: u8,
    width: Width,
}

/// What a direct address of a home holds.
enum Found {
    Var(usize),
    Element(Element),
    Text(TextCell),
    /// Nothing declared: the scratch area in L, an undeclared address in
    /// the instance.
    Free,
}

/// A variable the lifter names: a declaration of the block, by its index,
/// or a member of an instance the block calls (`u1.a`), numbered after the
/// declarations.
#[derive(Debug)]
struct Var {
    name: String,
    ty: DataType,
    /// The section of the block declaring it: this one, or the FB of the
    /// instance a member belongs to.
    section: Section,
    owner: Owner,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Owner {
    Block,
    /// A formal or static of an instance, and its name in the FB: the
    /// formal of a call's argument.
    Instance {
        instance: InstanceId,
        formal: String,
    },
    /// A member of a global DB.
    Data,
    /// An absolute address, `MW2`: global as a DB's member is.
    Absolute,
    /// A member of a STRUCT the block holds by value.
    Member,
    /// An AT view the frame declares over the block's scalar `base`
    /// (view.rs).
    View {
        base: usize,
    },
    /// The OK flag, which SCL names without declaring it.
    Flag,
}

/// An ARRAY OF STRUCT view the frame declares: its dimensions and its
/// members by name and type.
pub(crate) struct MemberView<'f> {
    pub(crate) dims: &'f [sclbench_mc7::Bounds],
    pub(crate) members: Vec<(&'f str, &'static str)>,
}

/// An instance of an FB the block calls and where it lives.
#[derive(Debug, Clone, Copy)]
struct Instance {
    block: InstanceBlock,
    at: InstanceAt,
}

/// The most bits `+AR2 P#..` adds: P#4095.7, a positive 16-bit word.
const LARGEST_AR2_SHIFT: u32 = 0x7fff;

#[derive(Debug, Clone, Copy)]
enum InstanceAt {
    /// A multi-instance static, `var`, starting at `byte` of this block's
    /// instance.
    Multi { var: usize, byte: u16 },
    /// Instance DB `number`.
    Db { number: u16 },
}

/// The block's declarations as the lifter uses them: each variable by its
/// declaration index, the temporaries and the instance by address, and
/// where the compiler's scratch area starts.
pub(crate) struct Frame<'a> {
    pub(crate) declarations: &'a [Declaration],
    /// The members of the STRUCTs the block holds by value.
    pub(crate) members: Vec<StructMember>,
    /// The initial values by variable.
    initial: &'a BTreeMap<usize, InitialValue>,
    local: Space,
    /// Empty for an FC.
    instance: Space,
    /// The global DBs the code names, by number: instance DBs and data.
    globals: BTreeMap<u16, Space>,
    /// The actuals of an FC's pointer formals, by formal: the members of a
    /// STRUCT and the elements of an ARRAY by the byte counted from the
    /// actual's start.
    formals: BTreeMap<usize, Space>,
    /// The absolute addresses the code names, by area.
    memory: BTreeMap<Memory, Space>,
    /// Direct addresses and their ranges, by absolute variable index.
    absolutes: Vec<(usize, Absolute)>,
    /// The declarations, then the members of the instances.
    vars: Vec<Var>,
    instances: Vec<Instance>,
    /// The AT views the code needs, by variable.
    views: Vec<view::View>,
    /// STRUCT AT views inferred from unaligned accesses into byte arrays.
    overlay_views: Vec<view::OverlayView>,
    /// Views over STRINGs, declared where the code reads a byte of one.
    text_views: Vec<textview::TextView>,
    /// The types called instances declare their IN_OUT STRUCTs with, by
    /// the variable of the pointer the caller stores: an actual of another
    /// type is passed through a view of this one (oracle lift405 FB9991).
    formal_types: BTreeMap<usize, crate::ast::DeclType>,
    pub(crate) block: BlockType,
    /// The first local bit after the temporaries. The compiler's bits
    /// follow bit by bit: one BOOL temporary at L 0.0 puts ENO at L 0.2
    /// and a spill at L 0.3 (oracle lift4 FC 1767), none puts them at
    /// L 0.1 and L 0.2.
    scratch_bit: u32,
    /// The OK flag's variable; none in the frame an instance's members
    /// come from.
    flag: Option<usize>,
    /// ENO, the BR bit SCL reads by name (`IF ENO THEN`, `EN := ENO`);
    /// like the flag it is no declaration.
    eno: Option<usize>,
}

impl<'a> Frame<'a> {
    pub(crate) fn initial(&self, var: usize) -> Option<&'a InitialValue> {
        self.initial.get(&var)
    }

    pub(crate) fn name(&self, var: usize) -> &str {
        &self.vars[var].name
    }

    /// The direct addresses the code names, by the variable name each has
    /// (`M1.0`, `MW2`).
    pub(crate) fn absolute_names(&self) -> impl Iterator<Item = (&str, Absolute)> {
        self.absolutes
            .iter()
            .map(|&(var, absolute)| (self.name(var), absolute))
    }

    /// The variable a statement of the lifted body names, for the model
    /// (`crate::model`), which reads the body back against the code.
    pub(crate) fn var_named(&self, name: &str) -> Option<usize> {
        self.vars.iter().position(|var| var.name == name)
    }

    /// Whether a variable has `name`, as SCL compares names.
    pub(crate) fn has_name(&self, name: &str) -> bool {
        self.vars
            .iter()
            .any(|var| var.name.eq_ignore_ascii_case(name))
    }

    /// Whether `name` is a member of a multi-instance, `inst.o`.
    pub(crate) fn instance_member(&self, name: &str) -> bool {
        self.vars
            .iter()
            .any(|var| var.name == name && matches!(var.owner, Owner::Instance { .. }))
    }

    pub(crate) fn ty(&self, var: usize) -> DataType {
        self.vars[var].ty
    }

    /// The capacity of STRING `var` held by value.
    pub(crate) fn text_capacity(&self, var: usize) -> Option<u8> {
        self.homes()
            .flat_map(|(_, space)| &space.aggregates)
            .find_map(|held| match held.kind {
                Aggregate::Text { capacity } if held.slot.var == var => Some(capacity),
                _ => None,
            })
    }

    pub(crate) fn text_owner_capacity(&self, owner: TextRef) -> Option<u8> {
        match owner {
            TextRef::Var(var) => self.text_capacity(var),
            TextRef::Element(element) => match self.array(element.array)?.element {
                Content::Text { capacity } => Some(capacity),
                _ => None,
            },
        }
    }

    /// Resolve a constant byte displacement into an entire formal STRING element.
    pub(crate) fn formal_text(&self, index: usize, byte: u16) -> Option<TextRef> {
        let var = self
            .formal_at(index)
            .filter(|&var| self.is_pointer_formal(var))?;
        if byte == 0 && self.text_capacity(var).is_some() {
            return Some(TextRef::Var(var));
        }
        let array = self.array(var)?;
        if !matches!(array.element, Content::Text { .. }) {
            return None;
        }
        let (item, rest) = array.locate(array.base.checked_add(u32::from(byte) * 8)?)?;
        (rest == 0).then_some(TextRef::Element(Element {
            array: var,
            at: At::Item(item),
            absolute: None,
        }))
    }

    /// Whole ARRAY OF STRING assignments require identical bounds and capacity.
    pub(crate) fn same_text_arrays(&self, a: usize, b: usize) -> bool {
        match (self.array(a), self.array(b)) {
            (Some(a), Some(b)) => same_text_layout(a, b),
            _ => false,
        }
    }

    /// A whole `ARRAY OF STRUCT` assignment requires the same declared
    /// elements on both sides: the compiler moves them with one SFC20 and
    /// writes no member of its own (oracle pr1124d FB24300, `dst := src`).
    /// A whole `ARRAY OF DINT` assignment takes no SFC20 at all, and is
    /// unrolled to `L #src[k]; T #dst[k]`, so this predicate never sees it.
    ///
    /// The types are taken from the aggregate each variable is held by: an
    /// `ARRAY OF STRUCT` element's members are projections of it, so its own
    /// layout carries no declared shape (`ArrayLayout::array_shape` is
    /// `None`), and the aggregate at its base byte is the only record.
    pub(crate) fn same_struct_arrays(&self, a: usize, b: usize) -> bool {
        let (Some(left), Some(right)) = (self.aggregate_shape(a), self.aggregate_shape(b)) else {
            return false;
        };
        // Both sides are the same declared type, and it is an ARRAY whose
        // elements are STRUCTs: `dst := src` of that type is what the SFC20
        // copies, and any narrower type has its own path.
        same_struct_layout(left, right)
    }

    /// The declared type of a STRUCT place an ANY names: a STRUCT variable
    /// or a whole element or STRUCT member of an ARRAY OF STRUCT (the
    /// declared type of its projection's prefix), or a whole row of STRUCTs
    /// of such an element (the declared ARRAY of them). None when the place
    /// is anything else or its declaration carries no type.
    pub(crate) fn struct_place_shape(&self, place: Place) -> Option<Cow<'_, TypeShape>> {
        match place {
            Place::Cell(Cell::Var(var)) => {
                let spaces = [&self.local, &self.instance]
                    .into_iter()
                    .chain(self.globals.values())
                    .chain(self.formals.values())
                    .chain(self.memory.values());
                let held = spaces.filter_map(|space| space.aggregate(var)).next()?;
                (held.kind == Aggregate::Struct)
                    .then_some(held.shape.as_deref())
                    .flatten()
                    .map(Cow::Borrowed)
            }
            // A whole row of STRUCTs in an element, `DB1.stations[2].valves`:
            // the declared ARRAY of its elements (oracle mega11 FC152).
            Place::Cell(Cell::Element(Element {
                array,
                at: At::Row { .. } | At::RowItem { .. },
                ..
            })) => self.array(array)?.struct_row_shape().map(Cow::Owned),
            Place::Cell(Cell::Element(Element {
                array,
                at: At::Struct { kept, .. } | At::StructItem { kept, .. },
                ..
            })) => {
                let layout = self.array(array)?;
                if let Some(shape) = layout.member_shapes.get(kept) {
                    return shape
                        .as_deref()
                        .filter(|shape| matches!(shape, TypeShape::Struct(_)))
                        .map(Cow::Borrowed);
                }
                // The projection of an element's first member that is an
                // ARRAY names no member of its own and records no shapes:
                // the whole element is the element of the declared ARRAY
                // OF STRUCT the layout starts (mega upload FB105,
                // `DB8.stats[idx]`).
                match self.array_root_shape(layout)? {
                    TypeShape::Array { bounds, element }
                        if kept == 0
                            && layout.whole_outer(0)
                            && bounds.len() == layout.groups.first()?.rank
                            && matches!(**element, TypeShape::Struct(_)) =>
                    {
                        Some(Cow::Borrowed(&**element))
                    }
                    _ => None,
                }
            }
            _ => None,
        }
    }

    /// The declared ARRAY OF STRUCT an array layout starts, among the
    /// aggregates at its first byte (the elements' own STRUCTs start there
    /// too).
    fn array_root_shape(&self, layout: &ArrayLayout) -> Option<&TypeShape> {
        let byte = u16::try_from(layout.base / 8).ok()?;
        let mut roots = self
            .space(layout.home)?
            .aggregates
            .iter()
            .filter(|held| held.slot.byte == byte && held.kind == Aggregate::Array);
        match (roots.next(), roots.next()) {
            (Some(root), None) => root.shape.as_deref(),
            _ => None,
        }
    }

    /// The declared type of the STRUCT or ARRAY OF STRUCT a variable is
    /// held by, at the byte its layout begins.
    fn aggregate_shape(&self, var: usize) -> Option<&TypeShape> {
        let array = self.array(var)?;
        let held = self.space(array.home)?.aggregate_slot_at(array.base)?;
        held.shape.as_deref()
    }

    /// The section of a variable in this block, or of a member in the FB
    /// it belongs to.
    pub(crate) fn section(&self, var: usize) -> Section {
        self.vars[var].section
    }

    /// The section of declaration `var`, if it has one.
    pub(crate) fn declaration_section(&self, var: usize) -> Option<Section> {
        self.declarations
            .get(var)
            .map(|declaration| declaration.section)
    }

    /// A member's name in its FB.
    pub(crate) fn formal(&self, var: usize) -> Option<&str> {
        match &self.vars[var].owner {
            Owner::Instance { formal, .. } => Some(formal),
            Owner::Block
            | Owner::Data
            | Owner::Absolute
            | Owner::Member
            | Owner::View { .. }
            | Owner::Flag => None,
        }
    }

    /// The instance a member belongs to.
    pub(crate) fn instance_of(&self, var: usize) -> Option<InstanceId> {
        match self.vars[var].owner {
            Owner::Instance { instance, .. } => Some(instance),
            Owner::Block
            | Owner::Data
            | Owner::Absolute
            | Owner::Member
            | Owner::View { .. }
            | Owner::Flag => None,
        }
    }

    /// The name a call of `instance` gives it: its multi-instance static,
    /// or the FB and the DB (`FB1830.DB1830`).
    pub(crate) fn instance_name(&self, instance: InstanceId) -> String {
        let Instance { block, at } = self.instances[instance.index()];
        match at {
            InstanceAt::Multi { var, .. } => self.name(var).to_owned(),
            InstanceAt::Db { number } => format!("{}{}.DB{number}", block.kind, block.number),
        }
    }

    /// The variables a call of `callee` may write besides an FC's outputs:
    /// an FB any member of its instance, an input too, and any block every
    /// global DB, an instance DB or not, and every absolute address (no
    /// evidence narrows what a block writes there).
    pub(crate) fn clobbered(&self, callee: Callee) -> BTreeSet<usize> {
        let own = match callee {
            Callee::Fc(_) => None,
            Callee::Instance(instance) => Some(instance),
        };
        (0..self.vars.len())
            .filter(|&var| {
                self.is_shared(var) || own.is_some_and(|own| self.instance_of(var) == Some(own))
            })
            .collect()
    }

    /// The variables of global DBs and absolute addresses: any call may
    /// write them, and so may a store through a DB a value names.
    pub(crate) fn shared(&self) -> impl Iterator<Item = usize> + '_ {
        (0..self.vars.len()).filter(|&var| self.is_shared(var))
    }

    pub(crate) fn is_shared(&self, var: usize) -> bool {
        matches!(self.vars[var].owner, Owner::Data | Owner::Absolute)
            || self
                .instance_of(var)
                .is_some_and(|id| matches!(self.instances[id.index()].at, InstanceAt::Db { .. }))
    }

    /// The instance DB `db` of `block`; the frame holds FBs' only
    /// (`Program::instance_fb`).
    pub(crate) fn global(&self, block: InstanceBlock, db: u16) -> Option<InstanceId> {
        self.instances
            .iter()
            .position(|instance| {
                instance.block == block
                    && matches!(instance.at, InstanceAt::Db { number } if number == db)
            })
            .map(InstanceId::new)
    }

    /// Whether a call of `instance` runs with AR2 saved around it: a call
    /// of an instance DB loads AR2 (lift20 FB 1832), one of a multi-instance
    /// moves it there and back (lift18 FB 1792) by `+AR2`, which adds at
    /// most P#4095.7; one past that is reached by `TAR2; + L#n; LAR2` and
    /// AR2 is saved (oracle lift271 FB 4052, lift274).
    pub(crate) fn loads_ar2(&self, instance: InstanceId) -> bool {
        match self.instances[instance.index()].at {
            InstanceAt::Db { .. } => true,
            InstanceAt::Multi { byte, .. } => bit_address(byte, 0) > LARGEST_AR2_SHIFT,
        }
    }

    /// The FB or SFB `instance` runs.
    pub(crate) fn block_of(&self, instance: InstanceId) -> InstanceBlock {
        self.instances[instance.index()].block
    }

    /// The FB or SFB a multi-instance static instantiates.
    pub(crate) fn instance_block(&self, var: usize) -> Option<InstanceBlock> {
        self.instances
            .iter()
            .find(|instance| matches!(instance.at, InstanceAt::Multi { var: at, .. } if at == var))
            .map(|instance| instance.block)
    }

    /// The multi-instance of FB or SFB `block` at bit `base` of the instance.
    pub(crate) fn embedded(&self, block: InstanceBlock, base: u32) -> Option<InstanceId> {
        self.instances
            .iter()
            .position(|instance| {
                instance.block == block
                    && matches!(instance.at, InstanceAt::Multi { byte, .. } if bit_address(byte, 0) == base)
            })
            .map(InstanceId::new)
    }

    /// The type of a variable's value, `None` for a BOOL.
    pub(crate) fn value_ty(&self, var: usize) -> Option<Ty> {
        Kind::of(self.ty(var))?.value()
    }

    /// Whether `var` is a BOOL.
    pub(crate) fn is_bool(&self, var: usize) -> bool {
        Kind::of(self.ty(var)) == Some(Kind::Bool)
    }

    /// Whether `var` is a member of a global data DB, which the compiler
    /// opens first (`OPN DB n`).
    pub(crate) fn in_global_db(&self, var: usize) -> bool {
        self.vars[var].owner == Owner::Data
    }

    /// The DB and the byte of `var` when it is a member of a global data
    /// DB not at a bit: where an absolute `DB1.DW[2]` writes it.
    pub(crate) fn data_byte(&self, var: usize) -> Option<(u16, u16)> {
        if self.vars[var].owner != Owner::Data {
            return None;
        }
        self.globals.iter().find_map(|(&number, space)| {
            space
                .slots
                .iter()
                .find(|slot| slot.var == var && slot.bit.is_none())
                .map(|slot| (number, slot.byte))
        })
    }

    pub(crate) fn is_return(&self, var: usize) -> bool {
        let var = &self.vars[var];
        var.owner == Owner::Block && var.section == Section::Return
    }

    /// Whether the compiler takes ACCU1 to hold the variable it stored
    /// there last. Not a function's return value, which SCL reads by the
    /// FC's name (lift169h FC 3681) but no probe has shown held after `T
    /// #RET_VAL`, nor a STRUCT member: `t.a := i; t.b := i * 2` is `L #i;
    /// T #t.a; L 2; *I`, and `t.b := t.a * 2` loads `#t.a` again (oracle
    /// lift33 FB 2271, liftgate27). Nor an absolute address: `MD60 :=
    /// DINT_TO_DWORD(k)` followed by a use of MD60 is `L #k; T MD 60; L MD
    /// 60`, and `PQW258 := MW2; MW4 := MW2` loads MW2 again (oracle lift57h
    /// FC 2575, lift59 FC 2590); a read of PQW258 does not compile (FC 2591).
    /// Nor an FC's output or in/out, which it reaches through the
    /// parameter's pointer: `w := s; FC2786 := w` is `T #s; T #w; L #w`,
    /// `io := s; w := io + 1` loads `#io` again (oracle lift78 FC 2782,
    /// 2786); an FB's formals are held (lift77 FB 2780). Nor a called
    /// instance's input: `part(which := k, src := rec[k].body)` is `L #k;
    /// T #part.which; ITD; ..` and `rec[part.which]` loads `#part.which`
    /// again (oracle lift271 FB 4051, liftgate280). Nor a global DB's
    /// variable: `DB1.v := 5; z := DB1.v + k` is `L 5; T DB1.DBW 0; L DBW
    /// 0; L #k; +I` (oracle lift481 FC11201, FC11205).
    pub(crate) fn held_after_store(&self, var: usize) -> bool {
        let var = &self.vars[var];
        match (&var.owner, var.section) {
            (Owner::Block, Section::Return)
            | (Owner::Member | Owner::Absolute | Owner::Data | Owner::Instance { .. }, _) => false,
            (Owner::Block, Section::Out | Section::InOut) => self.block != BlockType::Fc,
            _ => true,
        }
    }

    /// Whether `var` is an FC's output or in/out formal: the value the
    /// caller reads back through the parameter's pointer, which an FC's code
    /// never holds in ACCU1 after storing it (`held_after_store`), but which
    /// the option does carry in ACCU2 for a `TAK`
    /// ([`crate::checks::taken_for_commutative`]): `T #kv; L #kyc; DTR; TAK;
    /// +R` for `kv := kx; kr := kx + DINT_TO_REAL(kyc)` (oracle lift802
    /// FC18609 against FC18610).
    pub(crate) fn fc_formal(&self, var: usize) -> bool {
        let var = &self.vars[var];
        self.block == BlockType::Fc
            && var.owner == Owner::Block
            && matches!(var.section, Section::Out | Section::InOut)
    }

    /// Whether a bit `var` is read again after it was assigned only with
    /// `Scl_CreateDebugInfo` in optimized code: a TEMP (oracle lift677
    /// FC14689 against FC14690, lift678 FB14864 against FB14865), an FB's
    /// own formal or static, not an FC's formal, which it reads again
    /// either way (lift657 FC14081-FC14096, lift677 FC14692-FC14694). The
    /// OK flag's own cell is one: `A #go; = L 0.3; A L 0.3; = #done` for `OK
    /// := go; done := OK` with the option, `A #go; = L 0.3; = #done`
    /// without (oracle lblk1204c FC37009, FC37013 against FC37023, FC37027).
    /// Of the optimized blocks with the OK flag, 46 have a bit assigned and
    /// read again at once with the option (lblk1204c, lgoto1204) and none
    /// without.
    pub(crate) fn rereads_with_debug(&self, var: usize) -> bool {
        self.flag == Some(var)
            || self.is_temp(var)
            || self.block != BlockType::Fc && self.own_var(var)
    }

    /// Whether `var` is a TEMP of the block itself, not a member of one.
    pub(crate) fn is_temp(&self, var: usize) -> bool {
        self.vars[var].owner == Owner::Block && self.vars[var].section == Section::Temp
    }

    /// Whether `var` is a formal or static of the block's own, not a
    /// member of a STRUCT or of a multi-instance.
    pub(crate) fn own_var(&self, var: usize) -> bool {
        let var = &self.vars[var];
        var.owner == Owner::Block
            && matches!(
                var.section,
                Section::In | Section::Out | Section::InOut | Section::Stat
            )
    }

    /// Whether ACCU1 still holds `var` after a load of it: an FC's formals
    /// are loaded again after a comparison, with the option or without,
    /// `L #tb; L #c; <>I; JCN A7d1; L #c; T #tb` for `WHILE tb <> c DO tb
    /// := c` with the input `c` (oracle lift591 FC13568-FC13589, lift29
    /// FC2185).
    pub(crate) fn held_after_load(&self, var: usize) -> bool {
        let formal = matches!(
            (&self.vars[var].owner, self.vars[var].section),
            (Owner::Block, Section::In | Section::Out | Section::InOut)
        );
        self.held_after_store(var) && !(formal && self.block == BlockType::Fc)
    }

    /// The arrays of STRINGs a global DB declares.
    pub(crate) fn text_arrays_in(&self, db: u16) -> impl Iterator<Item = &ArrayLayout> {
        self.arrays().filter(move |array| {
            array.home == Home::Db(db) && matches!(array.element, Content::Text { .. })
        })
    }

    /// The part of an element of the STRING array `array` an access of
    /// `width` at `byte` from the element's start names.
    pub(crate) fn element_text_part(
        &self,
        array: usize,
        byte: u16,
        width: Width,
    ) -> Option<crate::machine::TextPart> {
        match self.array(array)?.element {
            Content::Text { capacity } => layout::text_part(byte, width, capacity, false),
            _ => None,
        }
    }

    /// `part` as a part of an element of the STRING array `array`, when
    /// that array's capacity holds it.
    pub(crate) fn text_part_fits(
        &self,
        array: usize,
        part: crate::machine::TextPart,
    ) -> Option<crate::machine::TextPart> {
        use crate::machine::TextPart;
        let Content::Text { capacity } = self.array(array)?.element else {
            return None;
        };
        let fits = match part {
            TextPart::Chars { first, width } => {
                let bytes = match width {
                    Width::Dword => 4,
                    Width::Word => 2,
                    _ => 1,
                };
                u16::from(first) + bytes - 1 <= u16::from(capacity)
            }
            TextPart::Payload { width } => {
                (if width == Width::Dword { 4 } else { 2 }) <= u16::from(capacity) + 1
            }
            _ => true,
        };
        fits.then_some(part)
    }

    /// The variables a copy into `end` writes: the STRING, or the arrays
    /// an element at a variable index may be of.
    pub(crate) fn text_end_vars(&self, end: TextEnd) -> Vec<usize> {
        match end {
            TextEnd::Ref(owner) => vec![owner.var()],
            TextEnd::Indexed(Indexed {
                within: Within::Formal(array),
                ..
            }) => vec![array],
            TextEnd::Indexed(Indexed {
                within: Within::Db(db),
                ..
            }) => self.text_arrays_in(db).map(|array| array.var).collect(),
        }
    }

    /// The arrays a pointer element of `var` may address: those of the
    /// declaration holding it with elements of its width; the pointer's
    /// constant tells them apart (oracle lift36 FB 2325).
    pub(crate) fn siblings(&self, var: usize) -> impl Iterator<Item = &ArrayLayout> {
        let of = self.array(var);
        self.arrays().filter(move |array| {
            of.is_some_and(|of| {
                array.home == of.home
                    && array.root == of.root
                    && (array.element.bits() == of.element.bits()
                        || (matches!(array.home, Home::Db(_))
                            && matches!(array.element, Content::Text { .. })
                            && matches!(of.element, Content::Text { .. })))
            })
        })
    }

    /// The arrays of `home` that are declared as they stand, neither a
    /// member of a STRUCT nor a view or projection.
    pub(crate) fn whole_arrays(&self, home: Home) -> impl Iterator<Item = &ArrayLayout> {
        self.arrays().filter(move |array| {
            array.home == home && array.offset() == 0 && array.array_shape.is_some()
        })
    }

    pub(crate) fn array(&self, var: usize) -> Option<&ArrayLayout> {
        self.arrays().find(|array| array.var == var)
    }

    /// The dimensions and members of a view the frame declares as an
    /// ARRAY OF STRUCT, each member by name and type; none for a view of
    /// scalars.
    pub(crate) fn view_members(&self, view: usize) -> Option<MemberView<'_>> {
        let (first, count) = self.views.iter().find(|v| v.var == view)?.members?;
        let layouts = (first..first + count)
            .map(|member| self.array(member))
            .collect::<Option<Vec<_>>>()?;
        let members = layouts
            .iter()
            .map(|layout| match layout::member_names(&layout.groups)?[..] {
                [name] => Some((name, layout.element.name())),
                _ => None,
            })
            .collect::<Option<Vec<_>>>()?;
        Some(MemberView {
            dims: &layouts.first()?.dims,
            members,
        })
    }

    /// The arrays an element of the lifted text named `name` may be of:
    /// a projection has the name of the array it projects.
    pub(crate) fn arrays_named<'n>(
        &'n self,
        name: &'n str,
    ) -> impl Iterator<Item = &'n ArrayLayout> {
        self.arrays()
            .filter(move |array| self.name(array.var) == name)
    }

    /// Whether some array of global DB `db` has a dimension that steps
    /// `bits` bits, or elements of that size.
    pub(crate) fn declares_stride(&self, db: u16, bits: i64) -> bool {
        self.arrays().any(|array| {
            array.home == Home::Db(db)
                && (array.factors.iter().any(|&step| i64::from(step) == bits)
                    || i64::from(array.element.bits()) == bits)
        })
    }

    /// Whether a dimension of some array of the frame runs from `lower` to
    /// `upper`.
    pub(crate) fn declares_bounds(&self, (lower, upper): (i32, i32)) -> bool {
        self.arrays()
            .flat_map(|array| &array.dims)
            .any(|dim| i32::from(dim.lower) == lower && i32::from(dim.upper) == upper)
    }

    /// The arrays of L, the instance, the actuals of STRUCT formals and the
    /// global DBs.
    fn arrays(&self) -> impl Iterator<Item = &ArrayLayout> {
        self.local
            .arrays
            .iter()
            .chain(&self.instance.arrays)
            .chain(self.formals.values().flat_map(|space| &space.arrays))
            .chain(self.globals.values().flat_map(|space| &space.arrays))
            .chain(self.globals.values().flat_map(|space| &space.text_arrays))
    }

    fn space(&self, home: Home) -> Option<&Space> {
        match home {
            Home::Local => Some(&self.local),
            Home::Instance => Some(&self.instance),
            Home::Db(number) => self.globals.get(&number),
            Home::Formal(var) => self.formals.get(&var),
            Home::Memory(memory) => self.memory.get(&memory),
        }
    }

    fn space_mut(&mut self, home: Home) -> Option<&mut Space> {
        match home {
            Home::Local => Some(&mut self.local),
            Home::Instance => Some(&mut self.instance),
            Home::Db(number) => self.globals.get_mut(&number),
            Home::Formal(var) => self.formals.get_mut(&var),
            Home::Memory(memory) => self.memory.get_mut(&memory),
        }
    }

    /// An array element through AR1: `[AR1,P#byte.bit]` with the area of
    /// the array's home; lowering qualifies one in the DB register with
    /// the DB it opened.
    fn indexed(&self, operand: &Operand, width: Width) -> Option<Element> {
        let (db, operand) = match operand {
            Operand::Qualified { db, inner } => (Some(*db), &**inner),
            _ => (None, operand),
        };
        let Operand::RegisterIndirect {
            area: Some(area),
            width: found,
            register: AddressRegister::Ar1,
            byte,
            bit,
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
        (found == width)
            .then(|| self.space(home)?.indexed(bit_address(byte, bit), width))
            .flatten()
    }

    /// The kind of a formal of type TIMER or COUNTER.
    pub(crate) fn timer_counter(&self, slot: usize) -> Option<TimerCounter> {
        let declaration = self.declarations.get(slot)?;
        if !declaration.section.is_formal() {
            return None;
        }
        match declaration.ty {
            DataType::Timer => Some(TimerCounter::Timer),
            DataType::Counter => Some(TimerCounter::Counter),
            _ => None,
        }
    }

    /// The formal at `index` among the block's formals, by which `L P##`
    /// names it.
    pub(crate) fn formal_at(&self, index: usize) -> Option<usize> {
        self.declarations
            .iter()
            .enumerate()
            .filter(|(_, declaration)| declaration.section.is_formal())
            .nth(index)
            .map(|(var, _)| var)
    }

    /// The variable `var` and the variables of its members: a member's
    /// name is its path from the declaration (`t.a`, `DB2383.st.b`).
    pub(crate) fn with_members(&self, var: usize) -> impl Iterator<Item = usize> + '_ {
        let name = self.name(var);
        (0..self.vars.len()).filter(move |&other| {
            let path = self.name(other);
            other == var
                || path
                    .strip_prefix(name)
                    .is_some_and(|rest| rest.starts_with(['.', '[']))
        })
    }

    /// Whether the FC's formal `var` is a STRUCT or ARRAY passed by a
    /// pointer, whose actual the frame knows by member or element.
    pub(crate) fn is_pointer_formal(&self, var: usize) -> bool {
        self.formals.contains_key(&var)
    }

    /// The IN_OUT STRUCT or ARRAY of an instance the block calls whose
    /// pointer a store of the DB number into `word` and the area pointer
    /// into `dword` passes.
    pub(crate) fn reference_stored(&self, word: &Operand, dword: &Operand) -> Option<usize> {
        let word = Frame::located(word).filter(|at| at.width == Width::Word)?;
        let dword = Frame::located(dword).filter(|at| at.width == Width::Dword)?;
        if dword.home != word.home || word.byte.checked_add(2) != Some(dword.byte) {
            return None;
        }
        self.space(word.home)?
            .pointers
            .iter()
            .find(|slot| slot.byte == word.byte)
            .map(|slot| slot.var)
            .filter(|&var| matches!(self.vars[var].owner, Owner::Instance { .. }))
    }

    /// Whether `var` is a variable the block declares, not a member of a
    /// STRUCT it holds.
    pub(crate) fn is_declared(&self, var: usize) -> bool {
        !matches!(self.vars[var].owner, Owner::Member)
    }

    /// Whether `var` is the pointer of an instance's IN_OUT STRUCT or
    /// ARRAY.
    pub(crate) fn is_reference(&self, var: usize) -> bool {
        matches!(self.vars[var].owner, Owner::Instance { .. })
            && std::iter::once(&self.instance)
                .chain(self.globals.values())
                .any(|space| space.pointers.iter().any(|slot| slot.var == var))
    }

    /// The FB's formal whose pointer the instance keeps at `byte`, or the
    /// scalar IN_OUT there that the code reaches views of as if it did
    /// (oracle lift422 FB10008).
    pub(crate) fn pointer_in_instance(&self, byte: u16) -> Option<usize> {
        self.instance
            .pointers
            .iter()
            .find(|slot| slot.byte == byte)
            .map(|slot| slot.var)
            .or_else(|| self.in_out_scalar_at(byte))
            .filter(|&var| self.is_pointer_formal(var))
    }
}

impl Frame<'_> {
    /// The I, Q or M address a parameter pointer passes, `P#M 100.0` for
    /// `act := M100.0` (oracle lift244 FC 3966), as the formal's kind.
    fn memory_place(&self, descriptor: &ParamDescriptor, kind: Kind) -> Option<Place> {
        let ParamDescriptor::Pointer { area, bit_address } = *descriptor else {
            return None;
        };
        let area = match area {
            ParamArea::I => Area::I,
            ParamArea::Q => Area::Q,
            ParamArea::M => Area::M,
            _ => return None,
        };
        let byte = u16::try_from(bit_address / 8).ok()?;
        let bit = u8::try_from(bit_address % 8).ok()?;
        if kind == Kind::Bool {
            return Some(Place::Bit(self.bit_cell(&Operand::Bit {
                area,
                byte,
                bit,
            })?));
        }
        match kind.value()? {
            ty if bit == 0 => {
                let cell = self.cell(&Operand::Cell {
                    area,
                    width: ty.width()?,
                    offset: byte,
                })?;
                match cell {
                    Cell::Var(var) if self.value_ty(var) == Some(ty) => Some(Place::Cell(cell)),
                    _ => None,
                }
            }
            _ => None,
        }
    }
}

/// The byte and bit of the caller's local data a parameter pointer points
/// to (area V).
fn caller_local(descriptor: &ParamDescriptor) -> Option<(u16, u8)> {
    let ParamDescriptor::Pointer {
        area: ParamArea::V,
        bit_address,
    } = *descriptor
    else {
        return None;
    };
    Some((
        u16::try_from(bit_address / 8).ok()?,
        u8::try_from(bit_address % 8).ok()?,
    ))
}

/// The width, byte and bit of an area-crossing `[AR1,P#byte.bit]`.
fn area_crossing(operand: &Operand) -> Option<(Width, u16, u8)> {
    match *operand {
        Operand::RegisterIndirect {
            area: None,
            register: AddressRegister::Ar1,
            width,
            byte,
            bit,
        } => Some((width, byte, bit)),
        _ => None,
    }
}

fn scalar_place(var: usize, kind: Kind) -> Place {
    match kind {
        Kind::Bool => Place::Bit(BitCell::Var(var)),
        _ => Place::Cell(Cell::Var(var)),
    }
}

fn scalar_element(element: Element, kind: Kind) -> Place {
    match kind {
        Kind::Bool => Place::Bit(BitCell::Element(element)),
        _ => Place::Cell(Cell::Element(element)),
    }
}

/// A whole `ARRAY OF STRUCT` assignment requires both sides to be the same
/// declared type, an ARRAY whose elements are STRUCTs. Anything narrower has
/// its own path: a DINT array is unrolled, a plain STRUCT copied member by
/// member, and a STRING array is `same_text_layout`.
fn same_struct_layout(left: &TypeShape, right: &TypeShape) -> bool {
    left == right
        && matches!(left, TypeShape::Array { element, .. }
            if matches!(**element, TypeShape::Struct(_)))
}

/// Array assignment requires the same declared bounds and STRING capacity.
fn same_text_layout(a: &ArrayLayout, b: &ArrayLayout) -> bool {
    matches!(a.element, Content::Text { .. }) && a.element == b.element && a.dims == b.dims
}

#[cfg(test)]
mod text_array_tests {
    use super::*;
    use sclbench_mc7::Bounds;

    #[test]
    fn copies_require_identical_shapes_and_capacities() {
        let array =
            |capacity, dims: &[Bounds]| ArrayLayout::of_text(0, Home::Local, 0, 0, capacity, dims);
        let dims = [Bounds { lower: 1, upper: 2 }];
        let base = array(254, &dims);
        let cases = [
            (array(254, &dims), true),
            (array(253, &dims), false),
            (array(254, &[Bounds { lower: 0, upper: 1 }]), false),
            (
                array(
                    254,
                    &[Bounds { lower: 1, upper: 1 }, Bounds { lower: 1, upper: 2 }],
                ),
                false,
            ),
        ];
        for (other, expected) in cases {
            assert_eq!(same_text_layout(&base, &other), expected);
        }
    }

    #[test]
    fn a_struct_array_copy_requires_the_same_declared_elements() {
        use TypeShape::{Array, Scalar};
        let dint = || Scalar(DataType::DInt);
        let struct_of = |fields: usize| Array {
            bounds: vec![Bounds { lower: 1, upper: 4 }],
            element: Box::new(TypeShape::Struct((0..fields).map(|_| dint()).collect())),
        };
        let plain = TypeShape::Struct(vec![dint(), dint()]);
        let cases = [
            // The identical STRUCT array on both sides is the one SFC20.
            (struct_of(4), struct_of(4), true),
            // A different member count is a different declared type.
            (struct_of(4), struct_of(3), false),
            // A plain STRUCT is copied member by member, not by SFC20.
            (plain.clone(), plain.clone(), false),
            // A whole DINT array is unrolled, and takes no SFC20.
            (
                Array {
                    bounds: vec![Bounds { lower: 1, upper: 4 }],
                    element: Box::new(dint()),
                },
                Array {
                    bounds: vec![Bounds { lower: 1, upper: 4 }],
                    element: Box::new(dint()),
                },
                false,
            ),
        ];
        for (left, right, expected) in cases {
            assert_eq!(same_struct_layout(&left, &right), expected);
        }
    }
}

/// What the code shows the frame of the storage it reaches.
pub(crate) struct CodeFacts<'c> {
    /// The DBs it names.
    pub(crate) dbs: BTreeSet<u16>,
    /// The absolute addresses of I, Q, M and the periphery it names.
    pub(crate) absolutes: BTreeSet<Absolute>,
    /// The operands of its instructions, in the order of the code.
    pub(crate) operands: Vec<&'c Operand>,
    /// The FCs and SFCs it calls with a list, and the list.
    pub(crate) calls: Vec<(BlockKind, u16, &'c [ParamDescriptor])>,
    /// The lower bounds the index of an element through AR1 subtracts,
    /// by the element's displacement and width.
    pub(crate) lowers: BTreeMap<(u16, Width), BTreeSet<i32>>,
    /// The displacements of BOOLs reached as the members of an ARRAY OF
    /// STRUCT AT view.
    pub(crate) members: BTreeSet<u16>,
    /// The widths it reaches into formals through their pointers, by
    /// where it takes each pointer from.
    pub(crate) formal_reaches: BTreeMap<PointerFrom, BTreeSet<FormalReach>>,
    /// The operands of each load a transfer takes right after it, `L a; T
    /// b` as `(a, b)`.
    pub(crate) moves: Vec<(&'c Operand, &'c Operand)>,
}

/// Where the prologue takes the pointer to the actual from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum PointerFrom {
    /// An FC's parameter, by the formal's place among the formals.
    Parameter(usize),
    /// An FB's instance, at a byte.
    Instance(u16),
}

/// What an access through a formal's pointer reaches: its width and its
/// displacement from the formal's first byte.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct FormalReach {
    pub(crate) width: Width,
    /// None after AR1 was moved (`+AR1`): the displacement is then from
    /// another place than the formal's start.
    pub(crate) byte: Option<u16>,
}

pub(crate) fn global_address(absolute: Absolute) -> GlobalAddress {
    let area = match absolute.memory {
        Memory::I => Area::I,
        Memory::Q => Area::Q,
        Memory::M => Area::M,
        Memory::Pi => Area::Pi,
        Memory::Pq => Area::Pq,
    };
    match absolute.width {
        Width::Bit => GlobalAddress::Bit {
            area,
            byte: absolute.byte,
            bit: absolute.bit,
        },
        width => GlobalAddress::Cell {
            area,
            width,
            offset: absolute.byte,
        },
    }
}

/// The declaration of a variable of a block of type `block`, with its
/// initial value: `instance` is the FB a multi-instance static instantiates,
/// `members` the STRUCT members the interface names.
pub(crate) fn declare(
    declaration: &Declaration,
    instance: Option<InstanceBlock>,
    block: BlockType,
    members: &[StructMember],
    initial: Option<&InitialValue>,
) -> Result<VarDecl, Unsupported> {
    let refused = || {
        Unsupported::block(Reason::DeclarationType {
            name: declaration.name.clone(),
        })
    };
    let Some((array, fields)) = declaration.shape.as_ref().and_then(struct_fields) else {
        return Ok(VarDecl {
            name: declaration.name.clone(),
            ty: DeclType::Named(type_name(declaration, instance, block)?),
            init: initial.map(init).transpose()?,
            at: None,
            comment: None,
        });
    };
    // An FB holds its IN and OUT in the instance (oracle lift33 FB 2264,
    // 2265); an FC's STRUCT formal is passed by a pointer to its actual
    // (lift39 FC 2380, 2381, 2387), an FB's IN_OUT too (lift128 FB 3433),
    // and so is an ARRAY OF STRUCT (lift152 FC 3606, 3607, FB 3608).
    if declaration.section == Section::Return || instance.is_some() {
        return Err(refused());
    }
    let tree = Tree {
        root: &declaration.name,
        members,
    };
    let members = tree.fields(
        fields,
        &mut Vec::new(),
        member_values(initial, array.is_some())?,
    )?;
    Ok(VarDecl {
        name: declaration.name.clone(),
        ty: DeclType::Struct {
            array: array.as_deref().map(array_head),
            members,
        },
        init: None,
        at: None,
        comment: None,
    })
}

/// The values of a STRUCT's members by index: an ARRAY OF STRUCT holds the
/// element type's once (lift33 FB 2270).
fn member_values(
    value: Option<&InitialValue>,
    array: bool,
) -> Result<Option<&BTreeMap<usize, InitialValue>>, Unsupported> {
    match (value, array) {
        (None, _) => Ok(None),
        (Some(InitialValue::Struct(values)), false) => Ok(Some(values)),
        (Some(InitialValue::Element(element)), true) => member_values(Some(element), false),
        _ => Err(Unsupported::block(Reason::InitialValues)),
    }
}

/// The members of one STRUCT declaration as the interface names them.
struct Tree<'m> {
    root: &'m str,
    members: &'m [StructMember],
}

impl Tree<'_> {
    /// A member without a name or of a type not lifted.
    fn refused(&self) -> Unsupported {
        Unsupported::block(Reason::DeclarationType {
            name: self.root.to_owned(),
        })
    }

    /// The declarations of the members under `position`.
    fn fields(
        &self,
        fields: &[TypeShape],
        position: &mut Vec<usize>,
        values: Option<&BTreeMap<usize, InitialValue>>,
    ) -> Result<Vec<VarDecl>, Unsupported> {
        fields
            .iter()
            .enumerate()
            .map(|(index, field)| {
                position.push(index);
                let decl = self.field(
                    field,
                    position,
                    values.and_then(|values| values.get(&index)),
                );
                position.pop();
                decl
            })
            .collect()
    }

    fn field(
        &self,
        field: &TypeShape,
        position: &mut Vec<usize>,
        value: Option<&InitialValue>,
    ) -> Result<VarDecl, Unsupported> {
        let name = self
            .members
            .iter()
            .find(|member| member.root == self.root && member.named && member.position == *position)
            .and_then(|member| member.path.rsplit('.').next())
            .ok_or_else(|| self.refused())?
            .to_owned();
        let ty = match (field, struct_fields(field)) {
            (_, Some((array, fields))) => {
                let values = member_values(value, array.is_some())?;
                return Ok(VarDecl {
                    name,
                    ty: DeclType::Struct {
                        array: array.as_deref().map(array_head),
                        members: self.fields(fields, position, values)?,
                    },
                    init: None,
                    at: None,
                    comment: None,
                });
            }
            // A member DATE_AND_TIME (oracle lift159 FB 3642).
            (TypeShape::Scalar(DataType::DateAndTime), None) => Some(DATE_AND_TIME.to_owned()),
            // STRING is a leaf in the MC7 STRUCT shape, even though it has
            // a capacity rather than a scalar DataType (oracle lift362 FC8402).
            (TypeShape::String { capacity }, None) => Some(format!("STRING[{capacity}]")),
            (TypeShape::Scalar(ty), None) => Kind::of(*ty).map(|kind| kind.name().to_owned()),
            (array, None) => array_type(array),
        };
        Ok(VarDecl {
            name,
            ty: DeclType::Named(ty.ok_or_else(|| self.refused())?),
            init: value.map(init).transpose()?,
            at: None,
            comment: None,
        })
    }
}

/// The declared type as SCL in a block of type `block`: a scalar the
/// lifter lifts, an ARRAY of one held in L or the instance, or a static
/// instance of FB `instance` (`u1 : FB 1790;`, oracle lift18).
fn type_name(
    declaration: &Declaration,
    instance: Option<InstanceBlock>,
    block: BlockType,
) -> Result<String, Unsupported> {
    let refused = || {
        Unsupported::block(Reason::DeclarationType {
            name: declaration.name.clone(),
        })
    };
    if let Some(InstanceBlock { kind, number }) = instance {
        return match declaration.section {
            Section::Stat => Ok(format!("{kind}{number}")),
            _ => Err(refused()),
        };
    }
    // An ANY is an FC's or FB's formal (lift131 FC 3461, FB 3466) or a
    // temporary (lift133 FC 3477).
    if declaration.ty == DataType::Any {
        return match declaration.section {
            Section::In | Section::InOut | Section::Temp => Ok("ANY".to_owned()),
            _ => Err(refused()),
        };
    }
    // The parameter types that name an object, not a value: a TIMER, a
    // COUNTER or a block as a formal only. The upload names each by its
    // type code (mega upload FC217 `IN2 : TIMER`, FC279 `IN0 : BLOCK_FC`);
    // what the body does with the formal is the lowering's to refuse.
    if let Some(name) = parameter_object(declaration.ty) {
        return match declaration.section {
            Section::In => Ok(name.to_owned()),
            _ => Err(refused()),
        };
    }
    // POINTER formals keep the compiler's six-byte address representation
    // (oracle lift329 FC5901, lift330 FC5907 and FC5911).
    if declaration.ty == DataType::Pointer {
        return match declaration.section {
            Section::In | Section::InOut => Ok("POINTER".to_owned()),
            _ => Err(refused()),
        };
    }
    // A DATE_AND_TIME result too, written through its pointer like an
    // output (oracle lift808 FC25223, two constants by IF).
    // A DATE_AND_TIME lies where a STRUCT does: by value in L or the
    // instance, by a pointer as an FC's formal or an FB's IN_OUT (oracle
    // lift157 FC 3628, FB 3630, FC 3631; lift159 FB 3637).
    if declaration.ty == DataType::DateAndTime {
        return Ok(DATE_AND_TIME.to_owned());
    }
    // A STRING lies where a STRUCT does, its capacity in the declaration
    // (oracle lift189 FB 3750, FC 3751; `STRING` alone is `STRING[254]`,
    // lift191 FC 3756).
    // A STRING result too, written through its pointer like an output
    // (oracle lift207 FC 3811, FC 3816).
    if let Some(TypeShape::String { capacity }) = declaration.shape {
        return Ok(format!("STRING[{capacity}]"));
    }
    if declaration.ty != DataType::Array {
        return Kind::of(declaration.ty)
            .map(|kind| kind.name().to_owned())
            .ok_or_else(refused);
    }
    // An FB's static ARRAY lies in the instance (lift14 FB 1710, 1711),
    // and so do its IN and OUT (lift51c FB 2521); an FC's ARRAY formal is
    // passed by a pointer to its DB and address (lift12 FC 1983, 1984,
    // lift128 FC 3430), an FB's IN_OUT too (FB 3433).
    let held = matches!(
        (declaration.section, block),
        (Section::Temp | Section::Stat, _)
            | (Section::In | Section::Out, BlockType::Fb)
            | (Section::In | Section::Out | Section::InOut, BlockType::Fc)
            | (Section::InOut, BlockType::Fb)
    );
    if !held {
        return Err(refused());
    }
    declaration
        .shape
        .as_ref()
        .and_then(array_type)
        .ok_or_else(refused)
}

/// An ARRAY of a lifted scalar, of STRINGs or of DATE_AND_TIMEs as SCL
/// writes its type, wherever it is declared (oracle lift378 FC9324,
/// lift389 FC9834).
fn array_type(shape: &TypeShape) -> Option<String> {
    if let Some((dims, capacity)) = string_array(shape) {
        return Some(format!("{} OF STRING[{capacity}]", array_head(&dims)));
    }
    if let Some(dims) = datetime_array(shape) {
        return Some(format!("{} OF {DATE_AND_TIME}", array_head(&dims)));
    }
    let (element, dims) = array_of(shape)?;
    Some(format!("{} OF {}", array_head(dims), element.name()))
}

const DATE_AND_TIME: &str = "DATE_AND_TIME";

/// `ARRAY[1..2, 0..3]`.
pub(crate) fn array_head(dims: &[Bounds]) -> String {
    let dims = dims
        .iter()
        .map(|dim| format!("{}..{}", dim.lower, dim.upper))
        .collect::<Vec<_>>()
        .join(", ");
    format!("ARRAY[{dims}]")
}

/// An initial value as SCL. A REAL's text is the shortest that reads back
/// as the same single; one that is not a number has no SCL literal.
fn init(value: &InitialValue) -> Result<Init, Unsupported> {
    Ok(match value {
        InitialValue::Scalar(datum) => Init::Value(literal(*datum)?),
        InitialValue::Text(bytes) => Init::Value(Expr::Text(bytes.clone())),
        InitialValue::Struct(_) | InitialValue::Element(_) => {
            return Err(Unsupported::block(Reason::InitialValues));
        }
        InitialValue::Array(runs) => Init::Runs(
            runs.iter()
                .map(|run| {
                    Ok(Repeat {
                        count: run.repeat,
                        value: literal(run.value)?,
                    })
                })
                .collect::<Result<_, Unsupported>>()?,
        ),
    })
}

fn literal(datum: Datum) -> Result<Expr, Unsupported> {
    Ok(match datum {
        Datum::Bool(value) => Expr::Bool(value),
        Datum::Int(value) => Expr::Int(i32::from(value)),
        Datum::DInt(value) => Expr::Int(value),
        Datum::Real(value) if value.is_finite() => Expr::Real(value.to_bits()),
        Datum::Real(_) => return Err(Unsupported::block(Reason::InitialValues)),
        Datum::Byte(value) => Expr::BitString {
            bits: Bits::Byte,
            value: value.into(),
        },
        Datum::Word(value) => Expr::BitString {
            bits: Bits::Word,
            value: value.into(),
        },
        Datum::DWord(value) => Expr::BitString {
            bits: Bits::DWord,
            value,
        },
        Datum::Time(millis) => Expr::Time(millis),
        Datum::TimeOfDay(millis) => Expr::TimeOfDay(millis),
        Datum::Date(days) => Expr::Date(days),
        Datum::Char(byte) => Expr::Char(byte),
        Datum::S5Time(word) => Expr::Time(canonical_s5time_millis(word)?),
        Datum::DateAndTime(raw) => Expr::DateAndTime(
            DateAndTime::of(raw).ok_or(Unsupported::block(Reason::InitialValues))?,
        ),
    })
}

/// The milliseconds an S5TIME initial value was written as (`T#2S` for an
/// S5TIME declaration; mega upload FB200: `00 02` is 2 s, `00 19` is 90 s).
/// The compiler stores the smallest time base whose three digits hold the
/// value (2 s as 200 x 10 ms, 90 s as 900 x 100 ms), so a word that is
/// not that encoding of its own time was written by something else and is
/// refused.
pub(crate) fn canonical_s5time_millis(word: u16) -> Result<i32, Unsupported> {
    let millis = crate::machine::s5time_millis(word);
    let canonical = (0u16..4).find_map(|base| {
        let unit = 10 * 10i32.pow(u32::from(base));
        let digits = millis / unit;
        (millis % unit == 0 && digits <= 999).then(|| {
            let bcd = (digits / 100) << 8 | ((digits / 10) % 10) << 4 | (digits % 10);
            base << 12 | bcd as u16
        })
    });
    if canonical == Some(word) {
        Ok(millis)
    } else {
        Err(Unsupported::block(Reason::InitialValues))
    }
}

pub(crate) fn member(name: &str, ty: DeclType) -> VarDecl {
    VarDecl {
        name: name.to_owned(),
        ty,
        init: None,
        at: None,
        comment: None,
    }
}

/// `STRUCT padding : ARRAY[0..padding - 1] OF BYTE; value : .. END_STRUCT`,
/// without the padding at 0.
pub(crate) fn padded(padding: u16, value: DeclType) -> DeclType {
    let mut members = Vec::new();
    if padding > 0 {
        members.push(member("padding", DeclType::Named(padding_type(padding))));
    }
    members.push(member("value", value));
    DeclType::Struct {
        array: None,
        members,
    }
}

fn padding_type(bytes: u16) -> String {
    format!("ARRAY[0..{}] OF BYTE", bytes - 1)
}

/// The SCL name of a parameter type that stands for a timer, a counter or a
/// block.
fn parameter_object(ty: DataType) -> Option<&'static str> {
    match ty {
        DataType::Timer => Some("TIMER"),
        DataType::Counter => Some("COUNTER"),
        DataType::BlockFc => Some("BLOCK_FC"),
        DataType::BlockFb => Some("BLOCK_FB"),
        DataType::BlockSdb => Some("BLOCK_SDB"),
        _ => None,
    }
}

/// The widths a view's elements have.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum WidthKey {
    Bit,
    Byte,
    Word,
    Dword,
}

impl WidthKey {
    pub(crate) fn of(width: Width) -> Option<WidthKey> {
        match width {
            Width::Bit => Some(WidthKey::Bit),
            Width::Byte => Some(WidthKey::Byte),
            Width::Word => Some(WidthKey::Word),
            Width::Dword => Some(WidthKey::Dword),
        }
    }

    pub(crate) fn kind(self) -> Kind {
        match self {
            WidthKey::Bit => Kind::Bool,
            WidthKey::Byte => Kind::Bits(Bits::Byte),
            WidthKey::Word => Kind::Bits(Bits::Word),
            WidthKey::Dword => Kind::Bits(Bits::DWord),
        }
    }

    /// The suffix of the view's name.
    pub(crate) fn suffix(self) -> &'static str {
        match self {
            WidthKey::Bit => "bits",
            WidthKey::Byte => "bytes",
            WidthKey::Word => "words",
            WidthKey::Dword => "dwords",
        }
    }
}

impl Frame<'_> {
    fn overlay_member(&self, address: Address) -> Option<usize> {
        self.overlay_views.iter().find_map(|view| {
            let home = match view.home {
                view::HomeKey::Local => Home::Local,
                view::HomeKey::Instance => Home::Instance,
            };
            (address.home == home
                && address.width == view.width
                && address.bit == 0
                && bit_address(address.byte, 0) == view.start + u32::from(view.offset) * 8)
                .then_some(view.field)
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
