//! Where the variables of one home lie: scalars at their addresses, ARRAYs
//! by their first element and stride, and the STRUCTs held by value.

use super::{Aggregate, Aggregates, Home, only};
use crate::{
    machine::{At, Element, Kind, TextCell, TextPart, TextRef},
    shape::{array_of, datetime_array, extent, string_array},
};
use sclbench_mc7::{Bounds, DataType, TypeShape, Width};
use std::sync::Arc;

/// What an element holds: a scalar, or a DATE_AND_TIME, which no statement
/// reads by element but a copy of the whole element moves (oracle lift178
/// FC 3720). Only a scalar is an accumulator value: 64 bits of storage are
/// not one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Content {
    Scalar(Kind),
    DateAndTime,
    Text { capacity: u8 },
}

pub(super) const DATE_AND_TIME_BITS: u32 = 64;

impl Content {
    pub(super) fn of(ty: DataType) -> Option<Content> {
        match ty {
            DataType::DateAndTime => Some(Content::DateAndTime),
            _ => Kind::of(ty).map(Content::Scalar),
        }
    }

    pub(crate) fn bits(self) -> u32 {
        match self {
            Content::Scalar(kind) => kind.bits(),
            Content::DateAndTime => DATE_AND_TIME_BITS,
            Content::Text { capacity } => (u32::from(capacity) + 2) * 8,
        }
    }

    pub(crate) fn scalar(self) -> Option<Kind> {
        match self {
            Content::Scalar(kind) => Some(kind),
            Content::DateAndTime | Content::Text { .. } => None,
        }
    }

    pub(crate) fn name(self) -> &'static str {
        match self {
            Content::Scalar(kind) => kind.name(),
            Content::DateAndTime => "DATE_AND_TIME",
            Content::Text { .. } => "STRING",
        }
    }
}

/// An ARRAY of a lifted type: where it starts, its dimensions and the
/// bits one step of each moves. The members of an ARRAY OF STRUCT's
/// elements are arrays too (`recs[k].val`, `tabs[k].arr[i]`), one
/// dimension per subscript on the way (`Projection`), a DATE_AND_TIME
/// member among them: it is part of the element's type, and a copy of the
/// member alone goes through the element's pointer (oracle lift178 FC 3720).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ArrayLayout {
    pub(crate) var: usize,
    pub(crate) home: Home,
    /// The bit address of the first element.
    pub(super) base: u32,
    /// The bit address of the declaration holding it: the array's own, or
    /// the STRUCT's it is a member of. A pointer to an element has it as
    /// its displacement and adds `base - root` (oracle lift35 FB 2306).
    pub(super) root: u32,
    pub(crate) element: Content,
    pub(crate) dims: Vec<Bounds>,
    /// The bits one step of each dimension moves: row-major from the
    /// element's for an ARRAY of scalars, the STRUCT's size for a
    /// dimension of an ARRAY OF STRUCT; 0 for a dimension of one index,
    /// whose step nothing shows.
    pub(crate) factors: Vec<u32>,
    /// The subscript groups as SCL writes them.
    pub(crate) groups: Vec<Group>,
    /// The whole array's declared type, which an ARRAY formal matches exactly;
    /// none for a view, whose bounds the code suggests, and for a projection,
    /// whose member is named by its groups.
    pub(crate) array_shape: Option<Arc<TypeShape>>,
    /// The declared shape of the STRUCT a projection names at each member-path
    /// prefix, from the whole element (`kept = 0`) to the last STRUCT; empty
    /// for a whole array. The type of the place is taken from here, never
    /// rebuilt from its rendered name.
    pub(crate) member_shapes: Vec<Option<Arc<TypeShape>>>,
}

/// One `[..]` of an element's name: how many dimensions it takes and the
/// member path after it, `.arr` of `tabs[k].arr[i]`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Group {
    pub(crate) rank: usize,
    pub(crate) member: String,
}

/// The member names a projection takes after its last subscript group,
/// `["st", "k1"]` of `feeds[i].st.k1`; none for an ARRAY of scalars or a
/// member that is an ARRAY.
pub(super) fn member_names(groups: &[Group]) -> Option<Vec<&str>> {
    let member = groups.last()?.member.as_str();
    let names = member
        .split('.')
        .filter(|name| !name.is_empty())
        .collect::<Vec<_>>();
    (!names.is_empty() && !member.contains('[')).then_some(names)
}

impl ArrayLayout {
    /// Whether a STRUCT place keeping `kept` names of this projection is a
    /// whole element of its outer group: the projection of an ARRAY that
    /// is the first member of the elements, which names no STRUCT member
    /// of its own (oracle lift410g FB9949).
    pub(crate) fn whole_outer(&self, kept: usize) -> bool {
        kept == 0 && self.groups.len() > 1 && member_names(&self.groups).is_none()
    }

    /// The declared type of the row of STRUCTs a projection's last group
    /// indexes (`valves` of `stations[k].valves[j].cmd.opn`): the ARRAY of
    /// that group's dimensions whose element is the STRUCT the whole
    /// element's shape (`member_shapes[0]`) declares. None when the last
    /// group names a scalar, an ARRAY member, or a STRUCT that records no
    /// shape: bytes alone never tell two rows of STRUCTs apart.
    pub(crate) fn struct_row_shape(&self) -> Option<TypeShape> {
        let last = self.groups.last()?;
        if self.groups.len() < 2 || member_names(&self.groups).is_none() {
            return None;
        }
        let element = self.member_shapes.first()?.as_deref()?;
        if !matches!(element, TypeShape::Struct(_)) {
            return None;
        }
        let inner = self.dims.len().checked_sub(last.rank)?;
        Some(TypeShape::Array {
            bounds: self.dims[inner..].to_vec(),
            element: Box::new(element.clone()),
        })
    }

    /// An ARRAY of scalars starting at `base`.
    pub(super) fn of(
        var: usize,
        home: Home,
        base: u32,
        root: u32,
        element: Kind,
        dims: &[Bounds],
    ) -> Self {
        ArrayLayout {
            var,
            home,
            base,
            root,
            element: Content::Scalar(element),
            dims: dims.to_vec(),
            factors: row_major(dims, element.bits()),
            groups: vec![Group {
                rank: dims.len(),
                member: String::new(),
            }],
            array_shape: None,
            member_shapes: Vec::new(),
        }
    }

    /// Eight-byte DATE_AND_TIME elements (oracle lift378 FC9324).
    pub(super) fn of_datetime(
        var: usize,
        home: Home,
        base: u32,
        root: u32,
        dims: &[Bounds],
    ) -> Self {
        ArrayLayout {
            var,
            home,
            base,
            root,
            element: Content::DateAndTime,
            dims: dims.to_vec(),
            factors: row_major(dims, DATE_AND_TIME_BITS),
            groups: vec![Group {
                rank: dims.len(),
                member: String::new(),
            }],
            array_shape: None,
            member_shapes: Vec::new(),
        }
    }

    /// An ARRAY of fixed-capacity STRINGs, whose index step includes its
    /// two length bytes and rounds up to a word (oracle lift368 FC8801;
    /// aligned STRING element stride is covered by mc7 layprobe1).
    pub(super) fn of_text(
        var: usize,
        home: Home,
        base: u32,
        root: u32,
        capacity: u8,
        dims: &[Bounds],
    ) -> Self {
        let element = Content::Text { capacity };
        ArrayLayout {
            var,
            home,
            base,
            root,
            element,
            dims: dims.to_vec(),
            factors: row_major(dims, element.bits().next_multiple_of(16)),
            groups: vec![Group {
                rank: dims.len(),
                member: String::new(),
            }],
            array_shape: None,
            member_shapes: Vec::new(),
        }
    }

    /// The whole array's declared type, for an exact ARRAY formal match.
    pub(super) fn with_array_shape(mut self, shape: Option<Arc<TypeShape>>) -> Self {
        self.array_shape = shape;
        self
    }

    /// The layout of an ARRAY declared as `shape`: of scalars, of
    /// DATE_AND_TIMEs (oracle lift378 FC9324, lift389) or of STRINGs
    /// (lift368 FC8801), wherever it is declared; none for any other
    /// ARRAY. It carries `shape` for an exact ARRAY formal match.
    pub(super) fn of_shape(
        var: usize,
        home: Home,
        base: u32,
        root: u32,
        shape: &TypeShape,
    ) -> Option<Self> {
        let layout = if let Some((dims, capacity)) = string_array(shape) {
            ArrayLayout::of_text(var, home, base, root, capacity, &dims)
        } else if let Some(dims) = datetime_array(shape) {
            ArrayLayout::of_datetime(var, home, base, root, &dims)
        } else {
            let (element, dims) = array_of(shape)?;
            ArrayLayout::of(var, home, base, root, element, dims)
        };
        Some(layout.with_array_shape(Some(Arc::new(shape.clone()))))
    }

    /// The bit address of the first element in its home.
    pub(crate) fn base(&self) -> u32 {
        self.base
    }

    /// The bits from the declaration holding the array to its first
    /// element, which a pointer adds.
    pub(crate) fn offset(&self) -> u32 {
        self.base - self.root
    }

    /// The type of an element as a value: none for a DATE_AND_TIME.
    pub(crate) fn kind(&self) -> Option<Kind> {
        self.element.scalar()
    }

    /// The element `bit` lies in and the bits into it.
    pub(super) fn locate(&self, bit: u32) -> Option<(u32, u32)> {
        let (steps, rest) = steps(&self.dims, &self.factors, bit.checked_sub(self.base)?)?;
        let item = steps
            .iter()
            .zip(&self.dims)
            .fold(0, |item, (step, dim)| item * extent(*dim) + step);
        Some((item, rest))
    }

    /// The bit after the last element.
    pub(super) fn end(&self) -> u32 {
        self.base + span(&self.dims, &self.factors, self.element.bits())
    }

    /// Whether bit address `bit` lies in one of the elements.
    pub(super) fn holds(&self, bit: u32) -> bool {
        // Outside `base..end` no element holds it: a large DB asks this of
        // each member against each of its arrays, most of them elsewhere.
        if bit < self.base || bit >= self.end() {
            return false;
        }
        split(&self.dims, &self.factors, bit - self.base, |_, _| ())
            .is_some_and(|rest| rest < self.element.bits())
    }

    /// The subscripts of element `item`: row-major, the last subscript
    /// runs fastest.
    pub(crate) fn subscripts(&self, item: u32) -> Vec<i32> {
        subscripts(&self.dims, item)
    }
}

/// The dimensions by the bits a step moves, the largest first: the order
/// in which a bit offset splits into steps.
pub(crate) fn by_factor(factors: &[u32]) -> Vec<usize> {
    let mut order = (0..factors.len()).collect::<Vec<_>>();
    order.sort_by_key(|&dim| std::cmp::Reverse(factors[dim]));
    order
}

/// The steps along each dimension `offset` bits from the first element
/// make, split greedily by the largest step first, and the bits left
/// into the element; none past a dimension's last index.
pub(super) fn steps(dims: &[Bounds], factors: &[u32], offset: u32) -> Option<(Vec<u32>, u32)> {
    let mut steps = vec![0; dims.len()];
    let rest = split(dims, factors, offset, |dim, step| steps[dim] = step)?;
    Some((steps, rest))
}

/// [`steps`] without allocating: each dimension's step goes to `step`,
/// the dimensions in [`by_factor`]'s order (the largest factor first, a
/// tie by position), and the bits left are returned. `holds` asks it of
/// every member of a DB against each array around it.
fn split(
    dims: &[Bounds],
    factors: &[u32],
    offset: u32,
    mut step: impl FnMut(usize, u32),
) -> Option<u32> {
    let mut rest = offset;
    let mut done = untaken(factors.len());
    while let Some(dim) = next_by_factor(factors, &mut done) {
        let factor = factors[dim];
        if factor == 0 {
            continue;
        }
        let steps = rest / factor;
        if steps >= extent(dims[dim]) {
            return None;
        }
        step(dim, steps);
        rest -= steps * factor;
    }
    Some(rest)
}

/// The dimensions taken so far by [`next_by_factor`], a bit each, those
/// past `len` taken from the start. SCL declares at most 6 dimensions.
fn untaken(len: usize) -> u64 {
    if len >= 64 { 0 } else { u64::MAX << len }
}

/// The dimension not yet taken with the largest factor, the first of a tie.
fn next_by_factor(factors: &[u32], done: &mut u64) -> Option<usize> {
    let dim = (0..factors.len().min(64))
        .filter(|&dim| *done & (1 << dim) == 0)
        .max_by_key(|&dim| (factors[dim], std::cmp::Reverse(dim)))?;
    *done |= 1 << dim;
    Some(dim)
}

/// The bits from the first element to the end of the last, of elements of
/// `bits`.
pub(super) fn span(dims: &[Bounds], factors: &[u32], bits: u32) -> u32 {
    let last = dims
        .iter()
        .zip(factors)
        .map(|(&dim, &factor)| extent(dim).saturating_sub(1) * factor)
        .sum::<u32>();
    last + bits
}

/// The steps of the dimensions of an array of `bits`-wide elements stored
/// row-major; a dimension of one index has none, as in a projection, so a
/// term of the next dimension's step is not taken for it. A row of BOOLs
/// fills whole bytes: `ARRAY[1..3, 1..5] OF BOOL` steps 8 and 1, the next
/// member at byte 4 (oracle lift144 FC 3567), `ARRAY[1..3, 1..9]` 16 and
/// 1 (lift144b FB 3572), `ARRAY[0..1, 1..2, 1..3]` 16, 8 and 1 (FC 3567).
pub(super) fn row_major(dims: &[Bounds], bits: u32) -> Vec<u32> {
    let mut factors = vec![0; dims.len()];
    let mut factor = bits;
    for (dim, bounds) in dims.iter().enumerate().rev() {
        if extent(*bounds) > 1 {
            factors[dim] = factor;
        }
        factor *= extent(*bounds);
        if bits == 1 && dim + 1 == dims.len() {
            factor = factor.next_multiple_of(8);
        }
    }
    factors
}

/// Whether the steps nest: each step is at least the span of the smaller
/// ones plus an element, so splitting an address greedily by the largest
/// step first names one element (sol t871). Row-major steps nest exactly.
pub(super) fn nested(dims: &[Bounds], factors: &[u32], bits: u32) -> bool {
    let mut order = (0..dims.len())
        .filter(|&dim| factors[dim] > 0)
        .collect::<Vec<_>>();
    order.sort_by_key(|&dim| factors[dim]);
    let mut span = Some(bits);
    for dim in order {
        let Some(below) = span.filter(|&below| below <= factors[dim]) else {
            return false;
        };
        let reach = (extent(dims[dim]) - 1).checked_mul(factors[dim]);
        span = reach.and_then(|reach| reach.checked_add(below));
    }
    span.is_some()
}

/// The bits from the first element of an array to element `item`, its
/// subscripts row-major, by the dimensions' `factors` ([`row_major`]): a
/// row of BOOLs fills whole bytes, so element 5 of `ARRAY[1..3, 1..5] OF
/// BOOL` is bit 8, not 5 (sol t898).
pub(super) fn element_offset(dims: &[Bounds], factors: &[u32], item: u32) -> Option<u32> {
    let mut rest = item;
    let mut offset = 0u32;
    for (dim, factor) in dims.iter().zip(factors).rev() {
        let count = extent(*dim);
        if count == 0 {
            return None;
        }
        offset = (rest % count)
            .checked_mul(*factor)
            .and_then(|step| offset.checked_add(step))?;
        rest /= count;
    }
    (rest == 0).then_some(offset)
}

/// The bit address of the last element of an array starting at `base`
/// with index steps `factors`.
pub(super) fn last_element(base: u32, dims: &[Bounds], factors: &[u32]) -> Option<u32> {
    let count = dims
        .iter()
        .try_fold(1u32, |count, dim| count.checked_mul(extent(*dim)))?;
    let offset = element_offset(dims, factors, count.checked_sub(1)?)?;
    base.checked_add(offset)
}

/// A scalar variable at its address: a BOOL at its packed bit, any other
/// type at a whole byte.
#[derive(Debug, Clone, Copy)]
pub(super) struct Slot {
    pub(super) byte: u16,
    pub(super) bit: Option<u8>,
    pub(super) var: usize,
}

/// A STRUCT or an ARRAY OF STRUCT at its byte, and which of the two:
/// both are passed by their address, and a generated variable (a DB's
/// member, an adopted instance's) has no declaration to tell. `shape` is
/// the declared type there, through which a typed actual is selected.
#[derive(Debug, Clone)]
pub(super) struct AggregateSlot {
    pub(super) slot: Slot,
    pub(super) kind: Aggregate,
    pub(super) shape: Option<Arc<TypeShape>>,
}

/// The variables of one home by address.
#[derive(Debug, Default)]
pub(super) struct Space {
    pub(super) slots: Vec<Slot>,
    pub(super) arrays: Vec<ArrayLayout>,
    /// The ARRAYs OF STRING of a global DB, laid out for the element a
    /// variable index reaches only: at a constant address an element is
    /// one of the DB's listed members (oracle lift808 FC25205).
    pub(super) text_arrays: Vec<ArrayLayout>,
    /// The STRUCTs and ARRAYs OF STRUCT held by value: a STRUCT's members
    /// are variables of their own, an ARRAY OF STRUCT's its projections.
    pub(super) aggregates: Vec<AggregateSlot>,
    /// The pointers to the actuals of an FB's IN_OUT STRUCTs and ARRAYs,
    /// in its own instance or one the block calls.
    pub(super) pointers: Vec<Slot>,
    /// The first bit after the variables.
    pub(super) end: u32,
}

impl Space {
    /// The slots of the variables a view splits by width: the scalars, and
    /// the DATE_AND_TIMEs, which the compiler keeps in eight bytes of
    /// their own (`v AT t : ARRAY[0..7] OF BYTE`, oracle mega11 FC64).
    pub(super) fn scalar_slots(&self) -> impl Iterator<Item = Slot> + '_ {
        let times = self
            .aggregates
            .iter()
            .filter(|held| held.kind == Aggregate::DateAndTime)
            .map(|held| held.slot);
        self.slots.iter().copied().chain(times)
    }

    /// The members `projection` of the elements of ARRAYs OF STRUCT held
    /// by the declaration at `root`, as variable `var`.
    pub(super) fn add_projection(
        &mut self,
        var: usize,
        home: Home,
        root: u32,
        projection: Projection,
    ) {
        let Projection {
            base,
            element,
            dims,
            factors,
            groups,
            member_shapes,
            ..
        } = projection;
        self.arrays.push(ArrayLayout {
            var,
            home,
            base,
            root,
            element,
            dims,
            factors,
            groups,
            array_shape: None,
            member_shapes,
        });
    }

    /// Whether the elements of `array` are members of an array laid out
    /// already: its first and its last.
    pub(super) fn covers(&self, array: &ArrayLayout) -> bool {
        let held = |bit| self.arrays.iter().any(|laid| laid.holds(bit));
        held(array.base) && last_element(array.base, &array.dims, &array.factors).is_some_and(held)
    }

    /// The STRUCT or ARRAY OF STRUCT `var` held by value.
    pub(super) fn aggregate(&self, var: usize) -> Option<&AggregateSlot> {
        self.aggregates
            .iter()
            .find(|aggregate| aggregate.slot.var == var)
    }

    /// The one STRUCT or ARRAY OF STRUCT held at the bit address `bit`: an
    /// aggregate is registered at its first byte, which is where the layout
    /// of an ARRAY OF STRUCT begins. Two aggregates at one byte name no
    /// actual, as `aggregates_at` refuses them.
    pub(super) fn aggregate_slot_at(&self, bit: u32) -> Option<&AggregateSlot> {
        let byte = u16::try_from(bit / 8).ok()?;
        if bit_address(byte, 0) != bit {
            return None;
        }
        let mut held = self
            .aggregates
            .iter()
            .filter(|aggregate| aggregate.slot.byte == byte);
        match (held.next(), held.next()) {
            (Some(one), None) => Some(one),
            _ => None,
        }
    }

    /// The STRUCT and the ARRAY starting at `byte`, each when one alone
    /// starts there: an ARRAY OF STRUCT starts where its first element
    /// does, a STRUCT in a DB where its first member STRUCT does, so two
    /// STRUCTs or two ARRAYs at one byte name no actual. An ARRAY is a
    /// whole one, not the members of an ARRAY OF STRUCT's elements
    /// (`recs[k].val`) nor an array inside an element; an ARRAY OF STRUCT
    /// is held as a STRUCT is, its elements' members its projections
    /// (oracle lift152 FC 3609, `FC3606(recs := tmp)`).
    pub(super) fn aggregates_at(&self, byte: u16) -> Option<Aggregates> {
        let held = |kind| {
            self.aggregates
                .iter()
                .filter(move |aggregate| aggregate.slot.byte == byte && aggregate.kind == kind)
                .map(|aggregate| aggregate.slot.var)
        };
        let start = bit_address(byte, 0);
        let whole = self
            .arrays
            .iter()
            .filter(|array| {
                array.base == start
                    && matches!(array.groups.as_slice(), [group] if group.member.is_empty())
            })
            .map(|array| array.var);
        let aggregates = Aggregates::new(
            None,
            only(held(Aggregate::Struct)),
            only(whole.chain(held(Aggregate::Array))),
            only(held(Aggregate::DateAndTime)),
            only(
                self.aggregates
                    .iter()
                    .filter(|aggregate| {
                        aggregate.slot.byte == byte
                            && matches!(aggregate.kind, Aggregate::Text { .. })
                    })
                    .map(|aggregate| aggregate.slot.var),
            )
            .map(TextRef::Var),
        );
        aggregates.vars().next().is_some().then_some(aggregates)
    }

    pub(super) fn var_at(&self, byte: u16, bit: Option<u8>) -> Option<usize> {
        self.slots
            .iter()
            .find(|slot| slot.byte == byte && slot.bit == bit)
            .map(|slot| slot.var)
    }

    /// Variables starting at an address. Absolute memory can have a BOOL
    /// bit and a BYTE/WORD/DWORD view at the same byte (oracle lift259 FC4011).
    pub(super) fn vars_at(&self, byte: u16, bit: Option<u8>) -> impl Iterator<Item = usize> + '_ {
        self.slots
            .iter()
            .filter(move |slot| slot.byte == byte && slot.bit == bit)
            .map(|slot| slot.var)
    }

    /// The elements of arrays of `width` values at a direct address: one
    /// where the arrays do not overlap. Two name the address ambiguously,
    /// and the access is refused rather than given to the first (sol t872:
    /// `a : ARRAY[1..3] OF INT` at bit 0 and `b : ARRAY[1..2] OF INT` at
    /// bit 32 from metadata that overlaps).
    pub(super) fn items(&self, bit: u32, width: Width) -> impl Iterator<Item = Element> {
        self.arrays.iter().filter_map(move |array| {
            let (item, rest) = array.locate(bit)?;
            (array.kind()?.fits(width) && rest == 0).then_some(Element {
                array: array.var,
                at: At::Item(item),
                absolute: None,
            })
        })
    }

    /// The element of an array of `width` values at `[AR1,P#byte.bit]`:
    /// the displacement is the address of the declaration holding the
    /// array. Of a STRUCT holding several such arrays, the first; which
    /// one the pointer addresses follows from its constant
    /// (`Frame::siblings`).
    pub(super) fn indexed(&self, root: u32, width: Width) -> Option<Element> {
        self.arrays
            .iter()
            .find(|array| array.root == root && array.kind().is_some_and(|kind| kind.fits(width)))
            .map(|array| Element {
                array: array.var,
                at: At::Pointer,
                absolute: None,
            })
    }

    /// The part of an element of the one ARRAY OF STRING of this space
    /// whose element a store of `width` at the bit `address` reaches: the
    /// pointer holds the element's offset from the array's declaration,
    /// the displacement adds the array's own (oracle lstl1204 FB35071:
    /// `T DIW [AR1,P#2.0]` for the header, `T DIB [AR1,P#4.0]` for the
    /// first character of `st[j] := 'ab'`, `st` at byte 2).
    pub(super) fn indexed_text_part(&self, address: u32, width: Width) -> Option<TextCell> {
        let mut found = self.arrays.iter().filter_map(|array| {
            let Content::Text { capacity } = array.element else {
                return None;
            };
            let offset = u16::try_from(address.checked_sub(array.root)? / 8).ok()?;
            let part = text_part(offset, width, capacity, false)?;
            Some(TextCell {
                owner: TextRef::Element(Element {
                    array: array.var,
                    at: At::Pointer,
                    absolute: None,
                }),
                part,
            })
        });
        let cell = found.next()?;
        found.next().is_none().then_some(cell)
    }

    /// The arrays of the space, the DB's STRING arrays too: a whole copy moves
    /// them at constant addresses.
    pub(super) fn all_arrays(&self) -> impl Iterator<Item = &ArrayLayout> {
        self.arrays.iter().chain(&self.text_arrays)
    }

    /// The STRING element reached by a byte store at its pointer header.
    pub(super) fn indexed_text(&self, root: u32) -> Option<Element> {
        let mut arrays = self
            .arrays
            .iter()
            .filter(|array| array.root == root && matches!(array.element, Content::Text { .. }));
        let array = match arrays.next() {
            Some(array) => array,
            // A global DB's STRING arrays: which one the pointer addresses
            // follows from its sum (`Frame::siblings`).
            None => self.text_arrays.iter().find(|array| array.root == root)?,
        };
        arrays.next().is_none().then_some(Element {
            array: array.var,
            at: At::Pointer,
            absolute: None,
        })
    }
}

/// `st[1, 2]`, as the interface names an element's members.
pub(super) fn element_path(array: &str, subscripts: &[i32]) -> String {
    let subscripts = subscripts.iter().map(i32::to_string).collect::<Vec<_>>();
    format!("{array}[{}]", subscripts.join(", "))
}

pub(super) fn bit_address(byte: u16, bit: u8) -> u32 {
    u32::from(byte) * 8 + u32::from(bit)
}

/// The subscripts of element `item` of an array of `dims`: row-major, the
/// last subscript runs fastest.
pub(super) fn subscripts(dims: &[Bounds], item: u32) -> Vec<i32> {
    let mut rest = item;
    let mut subscripts = dims
        .iter()
        .rev()
        .map(|dim| {
            let index = rest % extent(*dim);
            rest /= extent(*dim);
            i32::from(dim.lower) + i32::try_from(index).unwrap_or(i32::MAX)
        })
        .collect::<Vec<_>>();
    subscripts.reverse();
    subscripts
}

/// One member of every element, seen as an array.
pub(super) struct Projection {
    /// The path up to the first subscript, `tabs`.
    pub(super) name: String,
    /// The bit address of the first element.
    pub(super) base: u32,
    pub(super) element: Content,
    pub(super) dims: Vec<Bounds>,
    pub(super) factors: Vec<u32>,
    pub(super) groups: Vec<Group>,
    /// The declared shape of the STRUCT at each member-path prefix; see
    /// [`ArrayLayout::member_shapes`](super::layout::ArrayLayout).
    pub(super) member_shapes: Vec<Option<Arc<TypeShape>>>,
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

#[cfg(test)]
mod tests {
    use super::*;
    use sclbench_mc7::DataType;

    fn ints(var: usize, base: u32, upper: i16) -> ArrayLayout {
        let int = Kind::of(DataType::Int).expect("INT is a scalar");
        let dims = [Bounds { lower: 1, upper }];
        ArrayLayout::of(var, Home::Local, base, base, int, &dims)
    }

    /// `a : ARRAY[1..3] OF INT` at bit 0 and `b : ARRAY[1..2] OF INT` at
    /// bit 32 both hold bit 32: two elements, which the frame refuses
    /// (sol t872); bit 16 is `a[2]` alone.
    #[test]
    fn overlapping_arrays_name_two_elements() {
        let space = Space {
            arrays: vec![ints(0, 0, 3), ints(1, 32, 2)],
            ..Space::default()
        };
        assert_eq!(space.items(32, Width::Word).count(), 2);
        assert_eq!(space.items(16, Width::Word).count(), 1);
    }

    /// Element offsets of BOOL arrays whose rows fill whole bytes (oracle
    /// lift144 FC 3567, lift151 FC 3604): one row per case, the bounds,
    /// the element and the bits from the first element.
    #[test]
    fn bool_rows_fill_whole_bytes() {
        let b = |lower, upper| Bounds { lower, upper };
        let cases: &[(&[Bounds], u32, Option<u32>)] = &[
            (&[b(1, 3), b(1, 5)], 1, Some(1)),
            (&[b(1, 3), b(1, 5)], 5, Some(8)),
            (&[b(1, 3), b(1, 5)], 14, Some(20)),
            (&[b(1, 3), b(1, 9)], 9, Some(16)),
            (&[b(0, 1), b(1, 2), b(1, 3)], 11, Some(16 + 8 + 2)),
            (&[b(1, 1), b(1, 5)], 4, Some(4)),
            (&[b(1, 3), b(1, 1)], 2, Some(16)),
            (&[b(1, 3), b(1, 5)], 15, None),
        ];
        for &(dims, item, offset) in cases {
            let factors = row_major(dims, 1);
            assert_eq!(
                element_offset(dims, &factors, item),
                offset,
                "{dims:?} {item}"
            );
        }
        let dims = &[b(1, 3), b(1, 5)];
        assert_eq!(last_element(8, dims, &row_major(dims, 1)), Some(28));
    }
}
