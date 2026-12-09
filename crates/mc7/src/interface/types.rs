use crate::{
    calls::SystemFormal,
    datatype::{DataType, Section},
};

#[derive(Debug)]
pub(crate) struct SsbEntry {
    pub(crate) ty: DataType,
    pub(crate) section: Section,
    pub(crate) label: String,
    pub(crate) array_len: Option<u32>,
    /// STRING's declared capacity, the byte after the section.
    pub(crate) capacity: Option<u8>,
    pub(crate) element_type: Option<DataType>,
    pub(crate) array_bounds: Vec<Bounds>,
    pub(crate) element: Option<Box<SsbEntry>>,
    pub(crate) members: Vec<SsbEntry>,
    /// The block a multi-instance static instantiates.
    pub(crate) instance_block: Option<InstanceBlock>,
}

/// The block a multi-instance static instantiates: an FB (`15 lo hi 11 ..`)
/// or an SFB (`1b lo hi 11 ..`; oracle sfbinst1 FB 1670, `t : SFB 4` is
/// `1b 04 00 11 04 07` and the seven members of TON).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InstanceBlock {
    pub kind: crate::instr::BlockKind,
    pub number: u16,
}

#[derive(Debug, Clone)]
pub(crate) struct LocalRange {
    pub(crate) start: u16,
    pub(crate) end: u16,
    /// A BOOL range occupies one packed bit at its starting byte.
    pub(crate) bit: Option<u8>,
    pub(crate) name: String,
    pub(crate) ty: DataType,
    pub(crate) array: Option<ArrayShape>,
}

/// A declared ARRAY, or the characters of a STRING: every dimension, so
/// one rule names the element at an address in any space (TEMP, statics,
/// STRUCT members, DB).
#[derive(Debug, Clone)]
pub(crate) struct ArrayShape {
    pub(crate) dims: Vec<Bounds>,
    pub(crate) element: DataType,
    pub(crate) element_size: u16,
    /// Bytes before the first element: a STRING's two length bytes.
    pub(crate) header: u16,
    /// The characters of each element of an ARRAY OF STRING.
    pub(crate) element_shape: Option<Box<ArrayShape>>,
}

/// An element an address inside an array reaches.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Element {
    /// 1 = an element of the array, 2 = a character of an element.
    pub(crate) depth: usize,
    pub(crate) indices: Vec<i16>,
    pub(crate) ty: DataType,
    /// Bytes, 0 for a BOOL.
    pub(crate) size: u16,
}

impl ArrayShape {
    /// The index of each dimension of the element at `relative` bytes and
    /// bit `bit` from the start of the array. Row-major, the last index runs
    /// fastest (oracle sclidiom1 FC1613: `grid[1, 2]` of `ARRAY[0..2, 0..3]
    /// OF REAL` at 16 is `LD 40`). BOOL elements are packed bits, element k
    /// within a row of the last dimension at byte k / 8, bit k % 8 (`bits[3]`
    /// at 64 is `L 64.3`), each row on a byte of its own
    /// ([`array_bytes`]); any other element sits on a whole multiple of
    /// its size, at bit 0. A position outside the array or inside an element
    /// names nothing.
    pub(crate) fn indices(&self, relative: u16, bit: u8) -> Option<Vec<i16>> {
        let relative = relative.checked_sub(self.header)?;
        let linear = if self.element == DataType::Bool {
            let row = self.dims.last()?.extent();
            let row_bytes = row.div_ceil(8).max(1);
            let in_row = (u32::from(relative) % row_bytes) * 8 + u32::from(bit);
            if bit > 7 || in_row >= row {
                return None;
            }
            u32::from(relative) / row_bytes * row + in_row
        } else {
            if bit != 0 || self.element_size == 0 || !relative.is_multiple_of(self.element_size) {
                return None;
            }
            u32::from(relative / self.element_size)
        };
        let mut rest = linear;
        let mut indices = Vec::with_capacity(self.dims.len());
        for bounds in self.dims.iter().rev() {
            let extent = i32::from(bounds.upper) - i32::from(bounds.lower) + 1;
            let extent = u32::try_from(extent).ok().filter(|extent| *extent > 0)?;
            let index = i32::from(bounds.lower) + i32::try_from(rest % extent).ok()?;
            indices.push(i16::try_from(index).ok()?);
            rest /= extent;
        }
        if self.dims.is_empty() || rest != 0 {
            return None;
        }
        indices.reverse();
        Some(indices)
    }

    /// Bytes an element takes as a candidate's size: 0 for a BOOL.
    pub(crate) fn candidate_size(&self) -> u16 {
        if self.element == DataType::Bool {
            0
        } else {
            self.element_size
        }
    }
}

impl ArrayShape {
    /// The characters of a `STRING [capacity]`: after the two length bytes,
    /// character i is `s[i]` (oracle strprobe1 FC 1690, strprobe2 FB 1693:
    /// a byte access to a character of a TEMP, static or formal STRING, of
    /// a STRUCT member; the length bytes, a word and a bit stay addresses).
    pub(crate) fn string_chars(capacity: u8) -> Self {
        ArrayShape {
            dims: vec![Bounds {
                lower: 1,
                upper: i16::from(capacity),
            }],
            element: DataType::Char,
            element_size: 1,
            header: 2,
            element_shape: None,
        }
    }

    /// The element that starts at `relative`/`bit`, and the character of
    /// an ARRAY OF STRING's element there, whose index follows the
    /// element's in one list (`arr[2, 1]`; oracle strprobe1 FC 1690).
    pub(crate) fn elements(&self, relative: u16, bit: u8) -> Vec<Element> {
        let mut found = Vec::new();
        if let Some(indices) = self.indices(relative, bit) {
            found.push(Element {
                depth: 1,
                indices,
                ty: self.element,
                size: self.candidate_size(),
            });
        }
        let Some(inner) = &self.element_shape else {
            return found;
        };
        let Some(within) = relative.checked_sub(self.header) else {
            return found;
        };
        let Some(start) = within
            .checked_rem(self.element_size)
            .map(|rest| within - rest)
        else {
            return found;
        };
        if let Some(outer) = self.indices(start + self.header, 0) {
            found.extend(
                inner
                    .elements(within - start, bit)
                    .into_iter()
                    .map(|inner| Element {
                        depth: inner.depth + 1,
                        indices: [outer.clone(), inner.indices].concat(),
                        ..inner
                    }),
            );
        }
        found
    }
}

impl LocalRange {
    /// The elements of an array of elementary values or BOOLs, or the
    /// characters of a STRING, at `offset.bit`.
    pub(crate) fn elements(&self, offset: u16, bit: u8) -> Vec<Element> {
        let Some(array) = &self.array else {
            return Vec::new();
        };
        let Some(relative) = offset.checked_sub(self.start) else {
            return Vec::new();
        };
        let mut elements = array.elements(relative, bit);
        elements
            .retain(|element| element.ty == DataType::Bool || element.ty.load_width().is_some());
        elements
    }
}

/// `base[i]`, `base[i, j]`, ... the way the STL editor writes an element.
pub(crate) fn element_path(base: &str, indices: &[i16]) -> String {
    let list: Vec<String> = indices.iter().map(i16::to_string).collect();
    format!("{base}[{}]", list.join(", "))
}

/// A temporary found by its address (`Interface::temp_at`); `size` in
/// bytes, 0 for a BOOL.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Temp<'a> {
    pub(crate) name: &'a str,
    pub(crate) ty: DataType,
    pub(crate) size: u16,
}

#[derive(Debug, Clone)]
pub struct Declaration {
    pub name: String,
    pub section: Section,
    pub ty: DataType,
    /// What a STRUCT, UDT or ARRAY holds; `None` when the declaration came
    /// without its record (a system block's table, a test).
    pub shape: Option<TypeShape>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallFormal {
    pub name: String,
    pub section: Section,
    pub ty: DataType,
    pub shape: Option<TypeShape>,
}

/// A type by what it holds, without names: a UDT is the STRUCT it expands
/// to, so a formal's type and a DB member's compare equal exactly when the
/// one is the other's type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TypeShape {
    Scalar(DataType),
    String {
        capacity: u8,
    },
    Struct(Vec<TypeShape>),
    Array {
        bounds: Vec<Bounds>,
        element: Box<TypeShape>,
    },
}

impl TypeShape {
    /// A STRUCT, or an ARRAY of them: a type with named members.
    pub(crate) fn holds_struct(&self) -> bool {
        match self {
            Self::Struct(_) => true,
            Self::Array { element, .. } => element.holds_struct(),
            Self::Scalar(_) | Self::String { .. } => false,
        }
    }

    /// The shape of an interface record; `None` for a multi-instance.
    pub(crate) fn of_entry(entry: &SsbEntry) -> Option<Self> {
        Some(match entry.ty {
            DataType::PointerStruct | DataType::FbInstance => return None,
            DataType::Struct => Self::Struct(
                entry
                    .members
                    .iter()
                    .map(Self::of_entry)
                    .collect::<Option<_>>()?,
            ),
            DataType::Array => Self::Array {
                bounds: entry.array_bounds.clone(),
                element: Box::new(Self::of_entry(entry.element.as_deref()?)?),
            },
            DataType::String => Self::String {
                capacity: entry.capacity?,
            },
            ty => Self::Scalar(ty),
        })
    }

    /// The shape of a system block formal, known from its type alone for
    /// an elementary one: SFC0's `PDT` takes a DATE_AND_TIME by reference,
    /// and its actual is chosen among coincident places by that shape. A STRUCT,
    /// ARRAY or STRING formal carries no members or capacity in the
    /// library's list, and an ANY or POINTER takes any type.
    pub(crate) fn of_system(ty: DataType) -> Option<Self> {
        matches!(
            ty,
            DataType::Bool
                | DataType::Byte
                | DataType::Char
                | DataType::Word
                | DataType::Int
                | DataType::DWord
                | DataType::DInt
                | DataType::Real
                | DataType::Date
                | DataType::TimeOfDay
                | DataType::Time
                | DataType::S5Time
                | DataType::DateAndTime
        )
        .then_some(Self::Scalar(ty))
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FormalSpec {
    pub name: String,
    pub section: Section,
    pub ty: DataType,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bounds {
    pub lower: i16,
    pub upper: i16,
}

impl Bounds {
    /// The number of indices, 0 for bounds that run backwards: exact, as
    /// `-32768..32767` has 65536.
    pub(crate) fn extent(self) -> u32 {
        u32::try_from(i32::from(self.upper) - i32::from(self.lower) + 1).unwrap_or(0)
    }
}

/// The most bytes one area (L, a DB, an instance) addresses, taken in
/// whole words: offsets are 16 bits.
pub(crate) const AREA_BYTES: u32 = 0xfffe;

/// The elements of an ARRAY, or None when a dimension runs backwards.
pub(crate) fn element_count(dims: &[Bounds]) -> Option<u32> {
    dims.iter().try_fold(1u32, |count, bounds| {
        let extent = i32::from(bounds.upper) - i32::from(bounds.lower) + 1;
        count.checked_mul(u32::try_from(extent).ok().filter(|extent| *extent > 0)?)
    })
}

/// The bytes an ARRAY takes, elements `stride` bytes apart or, when
/// `stride` is None, BOOLs laid out by rows: each row of the last dimension
/// starts on a byte (oracle layprobe1 FB 1660: in `a : ARRAY [0..3, 0..2]
/// OF BOOL` `a[1, 0]` is DIX 1.0 and `a[3, 2]` DIX 3.2; oracle dbval1 DB12
/// lays a DB out the same way). None when a dimension runs backwards or
/// the array does not fit an area.
pub(crate) fn array_bytes(dims: &[Bounds], stride: Option<u16>) -> Option<u32> {
    let bytes = match (stride, dims.split_last()) {
        (Some(stride), _) => element_count(dims)?.checked_mul(u32::from(stride))?,
        (None, Some((last, outer))) => element_count(outer)?
            .checked_mul(element_count(std::slice::from_ref(last))?.div_ceil(8))?,
        (None, None) => 0,
    };
    (bytes <= AREA_BYTES).then_some(bytes)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LocalAddress {
    pub offset: u16,
    pub bit: Option<u8>,
}
impl From<&SystemFormal> for CallFormal {
    fn from(formal: &SystemFormal) -> Self {
        CallFormal {
            name: formal.name.clone(),
            section: formal.section,
            ty: formal.ty,
            shape: None,
        }
    }
}

/// How the member count of a multi-instance record (`15 lo hi 11 sec n`)
/// counts a nested multi-instance member. Both forms occur and nothing in the
/// header tells them apart: most instance DBs count every direct member once
/// (outer count 5 over 5 members, two of them nested instances), while one
/// SCL project and F-system instance DBs count a nested instance twice (count
/// 8 over 6 members with two nested instances, 14 over 13 with one). The
/// member list must end exactly at the list length, which picks the form.
/// When both forms end exactly, the nested-twice form is the right one: the
/// direct form then swallows the next root instance into the record (an SCL
/// instance DB whose upload names that instance as a root); on every other
/// corpus DB both readings print the same values.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum InstanceCount {
    Direct,
    NestedTwice,
}

impl InstanceCount {
    /// How much of its STRUCT's member count an FB's interface entry takes.
    pub(crate) fn weight(self, member: &SsbEntry) -> usize {
        match (self, member.instance_block) {
            (InstanceCount::NestedTwice, Some(_)) => 2,
            _ => 1,
        }
    }
}

/// The declaration or member a [`MemberRef`] stands for, by its index in
/// the interface's tables.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MemberTarget {
    /// `local_ranges[n]`: a temporary.
    Local(usize),
    /// `fb_formal_ranges[n]`: an FB's IN, OUT or IN_OUT declaration.
    Formal(usize),
    /// `fb_static_ranges[n]`: an FB's static.
    Static(usize),
    /// `members[n]`: a member of a composite declaration.
    Slot(usize),
}

impl SsbEntry {
    /// The section the entry is declared in: the code without its
    /// initial-value bit, a multi-instance being a static whatever its code.
    pub(super) fn declared_section(&self) -> Section {
        if self.instance_block.is_some() {
            Section::Stat
        } else {
            Section::from_code(self.section.code() & 7)
        }
    }

    /// How many positional numbers the entry takes: itself and every entry
    /// below it. An ARRAY's element has no number of its own, but the members
    /// of an element STRUCT do (the same count as `db_ssb`'s `Ordinal`).
    pub(crate) fn ordinal_weight(&self) -> usize {
        1 + self.inner_weight()
    }

    fn inner_weight(&self) -> usize {
        match &self.element {
            Some(element) => element.inner_weight(),
            None => self.members.iter().map(SsbEntry::ordinal_weight).sum(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_tables_preserve_legacy_spelling_and_unknown_fallbacks() {
        assert_eq!(DataType::from_code(0x15).ssb_name(), "BYTE");
        assert_eq!(DataType::from_code(0x15).declaration_name(), "POINTER");
        assert_eq!(DataType::from_code(10).declaration_name(), "TIME_OF_DAY");
        assert_eq!(DataType::from_code(13), DataType::Other(13));
        assert_eq!(DataType::from_code(0xfe).ssb_name(), "BYTE");
        assert_eq!(DataType::from_code(0xfe).db_width(), Some(1));
        assert!(Section::from_code(1).is_formal());
        assert!(!Section::from_code(4).is_formal());
        assert_eq!(Section::from_code(5).positional_prefix(), Some("TEMP"));
    }

    #[test]
    fn system_formals_know_only_elementary_shapes() {
        let rows = [
            (
                DataType::DateAndTime,
                Some(TypeShape::Scalar(DataType::DateAndTime)),
            ),
            (DataType::Int, Some(TypeShape::Scalar(DataType::Int))),
            (DataType::Any, None),
            (DataType::Pointer, None),
            (DataType::Struct, None),
            (DataType::Array, None),
            (DataType::String, None),
            (DataType::BlockDb, None),
        ];
        for (ty, shape) in rows {
            assert_eq!(TypeShape::of_system(ty), shape, "{ty:?}");
        }
    }

    /// FB 630's parameter declarations in its SSB (oracle run cat_call2).
    #[test]
    fn parameter_type_codes_name_their_declarations() {
        let rows = [
            (0x14, DataType::Pointer, "POINTER"),
            (0x16, DataType::Any, "ANY"),
            (0x17, DataType::BlockFb, "BLOCK_FB"),
            (0x18, DataType::BlockFc, "BLOCK_FC"),
            (0x19, DataType::BlockDb, "BLOCK_DB"),
            (0x1a, DataType::BlockSdb, "BLOCK_SDB"),
            (0x1c, DataType::Counter, "COUNTER"),
            (0x1d, DataType::Timer, "TIMER"),
        ];
        for (code, ty, name) in rows {
            assert_eq!(DataType::from_code(code), ty);
            assert_eq!(ty.code(), code);
            assert_eq!(ty.declaration_name(), name);
        }
    }

    fn shape(dims: &[(i16, i16)], element: DataType, element_size: u16) -> ArrayShape {
        ArrayShape {
            dims: dims
                .iter()
                .map(|&(lower, upper)| Bounds { lower, upper })
                .collect(),
            element,
            element_size,
            header: 0,
            element_shape: None,
        }
    }

    /// Oracle sclidiom1 FC1613 (`grid` at 16, `bits` at 64) plus the cases
    /// the rule must leave as addresses.
    #[test]
    fn array_elements_are_named_by_address() {
        let grid = shape(&[(0, 2), (0, 3)], DataType::Real, 4);
        let bits = shape(&[(0, 15)], DataType::Bool, 1);
        let offset = shape(&[(1, 2), (-1, 1)], DataType::Int, 2);
        let cube = shape(&[(0, 1), (0, 1), (0, 1)], DataType::Byte, 1);
        // Oracle layprobe1 FB 1660: `a : ARRAY [0..3, 0..2] OF BOOL` at 0
        // and `c : ARRAY [1..2, 1..3, 0..1] OF BOOL` at 6.
        let rows_a = shape(&[(0, 3), (0, 2)], DataType::Bool, 1);
        let rows_c = shape(&[(1, 2), (1, 3), (0, 1)], DataType::Bool, 1);
        let rows: [(&ArrayShape, u16, u8, Option<&str>); 25] = [
            (&grid, 0, 0, Some("a[0, 0]")),
            (&grid, 24, 0, Some("a[1, 2]")),
            (&grid, 44, 0, Some("a[2, 3]")),
            (&grid, 48, 0, None),
            (&grid, 26, 0, None),
            (&grid, 24, 1, None),
            (&bits, 0, 0, Some("a[0]")),
            (&bits, 0, 3, Some("a[3]")),
            (&bits, 1, 3, Some("a[11]")),
            (&bits, 1, 7, Some("a[15]")),
            (&bits, 2, 0, None),
            (&bits, 0, 8, None),
            (&offset, 0, 0, Some("a[1, -1]")),
            (&offset, 6, 0, Some("a[2, -1]")),
            (&offset, 10, 0, Some("a[2, 1]")),
            (&offset, 3, 0, None),
            (&cube, 5, 0, Some("a[1, 0, 1]")),
            (&rows_a, 0, 1, Some("a[0, 1]")),
            (&rows_a, 1, 0, Some("a[1, 0]")),
            (&rows_a, 2, 2, Some("a[2, 2]")),
            (&rows_a, 3, 2, Some("a[3, 2]")),
            (&rows_a, 0, 3, None),
            (&rows_a, 4, 0, None),
            (&rows_c, 0, 1, Some("a[1, 1, 1]")),
            (&rows_c, 5, 1, Some("a[2, 3, 1]")),
        ];
        for (array, relative, bit, expected) in rows {
            assert_eq!(
                array
                    .indices(relative, bit)
                    .map(|indices| element_path("a", &indices))
                    .as_deref(),
                expected,
                "{relative}.{bit}"
            );
        }
    }

    /// Oracle strprobe1 FC 1690: TEMP `s : STRING [4]` at 0 and `arr :
    /// ARRAY [1..2] OF STRING [2]` at 18 (elements 4 bytes apart).
    #[test]
    fn a_string_character_is_an_element_after_the_length_bytes() {
        let s = ArrayShape::string_chars(4);
        let arr = ArrayShape {
            element_shape: Some(Box::new(ArrayShape::string_chars(2))),
            ..shape(&[(1, 2)], DataType::String, 4)
        };
        let rows: [(&ArrayShape, u16, u8, &[&str]); 10] = [
            (&s, 0, 0, &[]),
            (&s, 1, 0, &[]),
            (&s, 2, 0, &["a[1]"]),
            (&s, 5, 0, &["a[4]"]),
            (&s, 6, 0, &[]),
            (&s, 2, 1, &[]),
            (&arr, 0, 0, &["a[1]"]),
            (&arr, 2, 0, &["a[1, 1]"]),
            (&arr, 4, 0, &["a[2]"]),
            (&arr, 7, 0, &["a[2, 2]"]),
        ];
        for (array, relative, bit, expected) in rows {
            let names: Vec<String> = array
                .elements(relative, bit)
                .iter()
                .map(|element| element_path("a", &element.indices))
                .collect();
            assert_eq!(names, expected, "{relative}.{bit}");
        }
        assert_eq!(arr.elements(7, 0)[0].depth, 2);
        assert_eq!(arr.elements(7, 0)[0].ty, DataType::Char);
    }

    #[test]
    fn a_range_names_the_element_at_its_absolute_address() {
        let range = |name: &str, start, end, array| LocalRange {
            start,
            end,
            bit: None,
            name: name.to_owned(),
            ty: DataType::Array,
            array: Some(array),
        };
        let grid = range("grid", 16, 64, shape(&[(0, 2), (0, 3)], DataType::Real, 4));
        let bits = range("bits", 64, 66, shape(&[(0, 15)], DataType::Bool, 1));
        let rows = [
            (&grid, 40, 0, Some("grid[1, 2]")),
            (&grid, 41, 0, None),
            (&bits, 64, 3, Some("bits[3]")),
            (&bits, 65, 3, Some("bits[11]")),
            (&bits, 63, 0, None),
        ];
        for (range, offset, bit, expected) in rows {
            assert_eq!(
                range
                    .elements(offset, bit)
                    .first()
                    .map(|element| element_path(&range.name, &element.indices))
                    .as_deref(),
                expected,
                "{offset}.{bit}"
            );
        }
    }
}
