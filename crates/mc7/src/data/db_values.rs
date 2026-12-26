use std::collections::BTreeMap;

use crate::{
    db_ssb::{DbEntry, DbShape, parse_db_entries_with},
    interface::{
        AREA_BYTES, Bounds, Cursor, DataType, InstanceBlock, Section, TypeShape, TypeTree,
        element_count,
    },
    literal::*,
};

/// One stored value of a DB: its positional path (`STAT2.IN0`, `STAT5[1, 2]`)
/// and the literal STEP 7 prints for it, `None` when STEP 7 prints no line
/// although the value takes its place in the DB (an ANY pointing nowhere).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DbValue {
    pub path: String,
    pub literal: Option<String>,
    /// The elementary type the value is stored as.
    pub ty: DataType,
    /// What a source to compile writes where `literal` does not give the
    /// stored bits back.
    pub exact: Option<Exact>,
}

/// A source's value line where STEP 7's own does not compile back to the
/// stored bits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Exact {
    /// This literal does (a REAL STEP 7's seven digits round to its
    /// neighbour).
    Literal(String),
    /// No line does: the value is the one a DB gets without a line (a
    /// POINTER of zeros, which STEP 7 prints as `P#P 0.0`, area 0x80).
    LeftOut,
    /// Neither: the DB is copied, not compiled. An ANY of count 0, which
    /// STEP 7 prints as `P#DB2.DBX 0.0 BYTE 0` and refuses to compile (an
    /// SFB's instance DB of a real upload, probed alone in an import: `BYTE 0`
    /// wrote no block, `BYTE 1` and no line did, each with other bits). A
    /// REAL that is not a number, and a STRING whose current length passes
    /// its capacity (its text runs into the next members): each wrote no
    /// block when a real upload was rebuilt. An infinite REAL and a STRING
    /// whose first byte is not its capacity go with them: no literal gives
    /// those bytes, and a copy keeps them. A source that must compile such
    /// a DB anyway (its original goes back after) leaves the line out.
    /// An all-zero DATE_AND_TIME has no legal STEP 7 literal that gives its
    /// bytes: a source compiles `DT#90-1-1-0:0:0.000`, the values differ.
    ZeroDt,
    Copied,
}

impl DbValue {
    /// The `path := literal;` line of the DB source, if STEP 7 prints one.
    pub fn line(&self) -> Option<String> {
        let literal = self.literal.as_ref()?;
        Some(format!("{} := {literal};", self.path))
    }

    /// The line as a source to compile wants it: [`DbValue::exact`] in
    /// place of STEP 7's literal.
    pub fn exact_line(&self) -> Option<String> {
        let literal = match self.exact.as_ref() {
            Some(Exact::Literal(literal)) => literal.as_str(),
            Some(Exact::LeftOut | Exact::Copied) => return None,
            Some(Exact::ZeroDt) => "DT#90-1-1-0:0:0.000",
            None => self.literal.as_ref()?.as_str(),
        };
        Some(format!("{} := {literal};", self.path))
    }
}

/// The values and pointer bytes of a DB that no source writes back: a
/// member no literal compiles to ([`Exact::Copied`]), an all-zero
/// DATE_AND_TIME ([`Exact::ZeroDt`]), and an instance DB's IN_OUT pointer
/// bytes when nonzero (the CPU writes the actual parameter address there at
/// each call, no source gives it). Each entry names the member and why.
pub fn db_uncompilable(ssbpart: &[u8], image: &[u8]) -> Vec<String> {
    let contents = db_contents(ssbpart, image);
    let mut out = Vec::new();
    for v in contents.values {
        match v.exact {
            Some(Exact::Copied) if v.ty == DataType::Any && v.literal.is_none() => {
                out.push(format!(
                    "{} (ANY runtime pointer, no source literal gives its bytes)",
                    v.path
                ));
            }
            Some(Exact::Copied) => out.push(v.path),
            Some(Exact::ZeroDt) => out.push(format!(
                "{} (zero DT, no literal writes all-zero bytes)",
                v.path
            )),
            Some(Exact::Literal(_) | Exact::LeftOut) | None => {}
        }
    }
    for p in contents.pointers {
        let nonzero = image
            .get(p.byte..p.byte + 6)
            .is_some_and(|b| b.iter().any(|x| *x != 0));
        if nonzero {
            out.push(format!(
                "{} (in-out pointer, the CPU writes the address, no source gives it)",
                p.path
            ));
        }
    }
    out
}

/// Render positional DB actual values from the MC5CODE value image.
/// Declaration names and layout come only from the DB's SSBPART record.
pub fn db_actual_values(ssbpart: &[u8], image: &[u8]) -> Vec<String> {
    db_values(ssbpart, image)
        .iter()
        .filter_map(DbValue::line)
        .collect()
}

/// Every stored value of the DB in storage order, printed or not, so that
/// names from a declaration can be matched one to one.
pub fn db_values(ssbpart: &[u8], image: &[u8]) -> Vec<DbValue> {
    db_contents(ssbpart, image).values
}

/// A member of a DB where an actual parameter may name it (`DB3.dtm`): its
/// path, where it starts, how many bytes it takes and its type, STRUCT and
/// UDT alike being `Struct`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DbMember {
    pub path: String,
    pub byte: usize,
    pub bit: u8,
    /// Whole bytes; 0 for a BOOL.
    pub size: usize,
    pub ty: DataType,
    /// What the member holds, to tell a STRUCT from its first STRUCT
    /// member.
    pub shape: Option<TypeShape>,
    /// The FB or SFB a multi-instance member is an instance of.
    pub instance: Option<InstanceBlock>,
    /// The whole type including nested block numbers; `None` when unavailable.
    pub(crate) tree: Option<TypeTree>,
    /// Whether the DB declaration text puts this member's path through a
    /// UDT; `None` when no declaration text named it.
    pub(crate) udt_path: Option<bool>,
    /// The member's first value, whose declared name begins with the
    /// member's.
    first_value: usize,
}

impl DbMember {
    /// Declared in the DB's own STRUCT, not inside another member.
    pub fn top_level(&self) -> bool {
        segment_ends(&self.path).len() == 1
    }
}

/// The values and the members of a DB, with positional paths until
/// [`DbContents::name`] gives them the declared ones.
#[derive(Debug, Clone, Default)]
pub struct DbContents {
    pub values: Vec<DbValue>,
    pub members: Vec<DbMember>,
    /// The 6-byte pointers an instance DB holds for its IN_OUT composites:
    /// bytes of the DB that belong to no member.
    pub pointers: Vec<PointerSlot>,
    /// Bits of the DB no literal shows, which a compiled source sets on its
    /// own whatever the DB held.
    pub unshown: Vec<Unshown>,
}

/// Bits no literal shows: `mask` of each byte in `bytes`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unshown {
    pub bytes: std::ops::Range<usize>,
    pub mask: u8,
    pub kind: UnshownKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum UnshownKind {
    /// A STRING's bytes past its current length, which the program may have
    /// left there and a compile writes as zeros (a real upload's DBs of
    /// texts rebuilt: `'Op'` over an older `'Op Only'`, the tail zeroed).
    StringTail,
    /// The weekday of a DATE_AND_TIME, the low nibble of its last byte:
    /// a compile works it out from the date (a real upload's DB rebuilt:
    /// a Tuesday stored as weekday 2, compiled as 3).
    Weekday,
    /// Bits no member holds: the rest of a byte of BOOLs, a byte before a
    /// word, which the program may have written whole and a compile writes
    /// as zeros (a real upload's instance DBs rebuilt: bits 2 and 3 of a
    /// byte holding two BOOLs).
    Padding,
}

/// Where an instance DB keeps the pointer to an IN_OUT composite's actual
/// parameter (`IO2`, positional path).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PointerSlot {
    pub path: String,
    pub byte: usize,
}

/// The declared name of one member of a DB, from its declaration text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeclaredName {
    /// The full path of one stored value: `s.a`, `arr[1]`, with the
    /// elementary type its declaration gives, if the text names one.
    Path { path: String, ty: Option<DataType> },
    /// A member whose type has no declaration text (a UDT the folder does
    /// not keep): STEP 7 prints the declared prefix (`x`, `arr[0]`) and
    /// below it the positional names of the stored record
    /// (`x.STAT1.STAT2`). It takes every following value under that
    /// member.
    Opaque(String),
}

impl DeclaredName {
    /// Plain paths, one per value.
    pub fn paths<I, S>(paths: I) -> Vec<DeclaredName>
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        paths
            .into_iter()
            .map(|p| Self::Path {
                path: p.into(),
                ty: None,
            })
            .collect()
    }
}

impl DbContents {
    /// Put the declared S7 attributes of a declaration text on the DB's
    /// member type trees. The top-level member of a matched declaration
    /// carries its nested attributes too; names are not compared.
    pub fn apply_declaration_attributes(
        &mut self,
        text: &str,
        interfaces: &BTreeMap<String, String>,
    ) {
        let attributes = crate::interface::DeclarationAttributes::new(text, interfaces);
        for member in &mut self.members {
            if member.path.contains('.') || member.path.contains('[') {
                continue;
            }
            let Some(tree) = &mut member.tree else {
                continue;
            };
            attributes.apply(tree, &member.path);
        }
    }

    /// Gives values and members the declared paths when `names` (from the
    /// declaration text) line up with the values: a `Path` takes one value,
    /// an `Opaque` prefix every following value below the same positional
    /// member (see [`opaque_extent`]), each named by the prefix and its
    /// positional rest. A member takes as many path segments of its first
    /// value's name as its positional path has: `STAT1[0]` of `arr[0].x` is
    /// `arr[0]`. Says whether the names lined up; if not, nothing changes.
    pub fn name(&mut self, names: Vec<DeclaredName>) -> bool {
        self.name_with_udts(names, &[])
    }

    /// Mark every member as lying in a UDT's tree: a DB declared as a
    /// whole by a UDT (`DATA_BLOCK DB n UDT m`) is one UDT boundary.
    pub fn mark_udt_members(&mut self) {
        for member in &mut self.members {
            member.udt_path = Some(true);
        }
    }

    /// [`Self::name`] with, per declared value path, whether declaration
    /// text puts it through a UDT.
    pub fn name_with_udts(&mut self, names: Vec<DeclaredName>, udts: &[Option<bool>]) -> bool {
        let Some(paths) = self.declared_paths(&names) else {
            return false;
        };
        for member in &mut self.members {
            let depth = segment_ends(&member.path).len();
            let declared = paths
                .get(member.first_value)
                .and_then(|name| Some(&name[..*segment_ends(name).get(depth.checked_sub(1)?)?]));
            if let Some(declared) = declared {
                member.path = declared.to_owned();
                member.udt_path = udts.get(member.first_value).copied().flatten();
            }
        }
        for (value, path) in self.values.iter_mut().zip(paths) {
            value.path = path;
        }
        true
    }

    /// One declared path per value, or `None` when the names do not use up
    /// the values exactly.
    fn declared_paths(&self, names: &[DeclaredName]) -> Option<Vec<String>> {
        let mut paths = Vec::with_capacity(self.values.len());
        for name in names {
            match name {
                DeclaredName::Path { path, .. } => {
                    self.values.get(paths.len())?;
                    paths.push(path.clone());
                }
                DeclaredName::Opaque(prefix) => {
                    let rest = &self.values[paths.len()..];
                    let extent = opaque_extent(prefix, rest)?;
                    paths.extend(
                        rest[..extent.count]
                            .iter()
                            .map(|value| format!("{prefix}{}", &value.path[extent.prefix_len..])),
                    );
                }
            }
        }
        (paths.len() == self.values.len()).then_some(paths)
    }

    /// For names that do not line up with the values as a whole (a
    /// declaration text edited after the DB was compiled), gives the
    /// members before the two part their declared paths; the values keep
    /// theirs. Each value up to there has a declared path of its own type
    /// and shape, and a member counts only when the value after its last
    /// one lines up too, so its declared member ends where the stored one
    /// does and SCL lays both out alike. A STRING or an opaque member ends
    /// the run, as its size is not compared. Returns how many values lined
    /// up.
    pub fn name_lined_up(&mut self, names: &[DeclaredName]) -> usize {
        let count = self.lined_up(names);
        let paths: Vec<&str> = names[..count]
            .iter()
            .filter_map(|name| match name {
                DeclaredName::Path { path, .. } => Some(path.as_str()),
                DeclaredName::Opaque(_) => None,
            })
            .collect();
        let extents: Vec<usize> = self
            .members
            .iter()
            .map(|member| self.member_values(member))
            .collect();
        for (member, extent) in self.members.iter_mut().zip(extents) {
            if extent == 0 || member.first_value + extent >= count {
                continue;
            }
            let name = paths[member.first_value];
            let depth = segment_ends(&member.path).len();
            if let Some(&end) = segment_ends(name).get(depth.saturating_sub(1)) {
                member.path = name[..end].to_owned();
            }
        }
        count
    }

    /// How many values from the first have a declared path of their type
    /// whose segments pair one to one with the positional ones: the same
    /// indices, and each positional member always under the same declared
    /// one.
    fn lined_up(&self, names: &[DeclaredName]) -> usize {
        let mut declared_of = BTreeMap::<&str, &str>::new();
        let mut positional_of = BTreeMap::<&str, &str>::new();
        for (at, (value, name)) in self.values.iter().zip(names).enumerate() {
            let DeclaredName::Path { path, ty: Some(ty) } = name else {
                return at;
            };
            let (stored, declared) = (segment_ends(&value.path), segment_ends(path));
            if *ty != value.ty || *ty == DataType::String || stored.len() != declared.len() {
                return at;
            }
            let mut start = (0, 0);
            for (&s, &d) in stored.iter().zip(&declared) {
                let (positional, named) = (&value.path[..s], &path[..d]);
                let (s_segment, d_segment) = (&value.path[start.0..s], &path[start.1..d]);
                let paired = if s_segment.starts_with('[') || d_segment.starts_with('[') {
                    s_segment == d_segment
                } else {
                    *declared_of.entry(positional).or_insert(named) == named
                        && *positional_of.entry(named).or_insert(positional) == positional
                };
                if !paired {
                    return at;
                }
                start = (s, d);
            }
        }
        self.values.len().min(names.len())
    }

    /// How many values lie under `member`, from its first one on.
    fn member_values(&self, member: &DbMember) -> usize {
        self.values
            .get(member.first_value..)
            .unwrap_or_default()
            .iter()
            .take_while(|value| {
                value
                    .path
                    .strip_prefix(member.path.as_str())
                    .is_some_and(|tail| {
                        tail.is_empty() || tail.starts_with('.') || tail.starts_with('[')
                    })
            })
            .count()
    }
}

/// The values under one opaque member: how many, and how long their shared
/// positional prefix is.
struct OpaqueExtent {
    count: usize,
    prefix_len: usize,
}

/// The values of `rest` that belong to the member `prefix` declares: the
/// positional prefix of the first value cut at `prefix`'s segment depth
/// (`x` is `STAT0`, `arr[0]` is `STAT0[0]`), and every following value under
/// it. `None` when the first value is not that deep.
fn opaque_extent(prefix: &str, rest: &[DbValue]) -> Option<OpaqueExtent> {
    let first = &rest.first()?.path;
    let depth = segment_ends(prefix).len();
    let prefix_len = *segment_ends(first).get(depth.checked_sub(1)?)?;
    let shared = &first[..prefix_len];
    let count = rest
        .iter()
        .take_while(|value| {
            value
                .path
                .strip_prefix(shared)
                .is_some_and(|tail| tail.is_empty() || tail.starts_with('.'))
        })
        .count();
    Some(OpaqueExtent { count, prefix_len })
}

/// Where each segment of a value path ends: `a[1, 2].b` has `a`, `[1, 2]`
/// and `b`.
fn segment_ends(path: &str) -> Vec<usize> {
    fn close(ends: &mut Vec<usize>, at: usize) {
        if at > 0 && ends.last() != Some(&at) {
            ends.push(at);
        }
    }
    let mut ends = Vec::new();
    let mut in_index = false;
    for (at, c) in path.char_indices() {
        match c {
            '[' => {
                close(&mut ends, at);
                in_index = true;
            }
            ']' => {
                in_index = false;
                close(&mut ends, at + 1);
            }
            '.' if !in_index => close(&mut ends, at),
            _ => {}
        }
    }
    close(&mut ends, path.len());
    ends
}

/// The DB's values and members as its SSBPART record lays them out over
/// the MC5CODE value image.
pub fn db_contents(ssbpart: &[u8], image: &[u8]) -> DbContents {
    db_contents_with(ssbpart, image, None)
}

/// [`db_contents`] numbering the members of nested instances by the stamps
/// of the project's FBs.
pub fn db_contents_with(
    ssbpart: &[u8],
    image: &[u8],
    stamps: Option<&crate::InstanceStamps>,
) -> DbContents {
    let Some(roots) = parse_db_entries_with(ssbpart, stamps) else {
        return DbContents::default();
    };
    let mut layout = DbLayout {
        image,
        cursor: Cursor::default(),
        section: Section::Stat,
        contents: DbContents::default(),
        covered: vec![0; image.len()],
    };
    for root in &roots {
        layout.entry(root, String::new());
    }
    layout.padding();
    layout.contents
}

pub(crate) struct DbLayout<'a> {
    image: &'a [u8],
    cursor: Cursor,
    /// Parameter area of the entry being laid out; STAT by default.
    section: Section,
    contents: DbContents,
    /// The bits of each byte of the image a member holds.
    covered: Vec<u8>,
}

impl DbLayout<'_> {
    fn push(&mut self, path: String, ty: DataType, literal: Option<String>) {
        self.contents.values.push(DbValue {
            path,
            literal,
            ty,
            exact: None,
        });
    }
    fn entry(&mut self, entry: &DbEntry, path: String) {
        // TEMP lives in the local stack, not in the instance DB: no bytes,
        // no line (oracle dbval1, DB21 of an FB with an INT TEMP).
        if entry.section == Section::Temp {
            return;
        }
        // STEP 7 starts every parameter area — and therefore the first entry
        // of IN, OUT, IN_OUT and STAT after the previous one — on a word
        // boundary, regardless of the bits or bytes the previous area ended
        // with.
        if entry.section != self.section {
            self.cursor.close_word();
            self.section = entry.section;
        }
        let path = match &entry.name {
            Some(name) if path.is_empty() => name.clone(),
            Some(name) => format!("{path}.{name}"),
            None => path,
        };
        if let Some(alignment) = db_alignment(&entry.shape) {
            self.cursor.align(alignment);
        }
        let (byte, bit) = self.cursor.position();
        let (byte, first_value) = (usize::from(byte), self.contents.values.len());
        let member = member_type(&entry.shape)
            .filter(|_| !path.is_empty())
            .map(|ty| (ty, type_shape(&entry.shape), path.clone()));
        match &entry.shape {
            DbShape::Scalar(DataType::Marker) => {}
            DbShape::Scalar(DataType::Bool) => self.layout_bool(path),
            DbShape::Scalar(ty) => self.layout_scalar(*ty, path),
            DbShape::String { capacity } => self.layout_string(*capacity, path),
            // An IN_OUT composite's actual parameter: a 6-byte DB pointer.
            DbShape::Pointer => {
                if !path.is_empty() {
                    self.contents.pointers.push(PointerSlot { path, byte });
                }
                self.cover(byte..byte + 6, 0xff);
                self.advance(6);
            }
            DbShape::Struct(members) => self.layout_struct(members, path),
            DbShape::Array { bounds, element } => self.layout_array(bounds, element, path),
        }
        if let Some((ty, shape, path)) = member {
            let size = if ty == DataType::Bool {
                0
            } else {
                usize::from(self.cursor.byte) - byte
            };
            self.contents.members.push(DbMember {
                path,
                byte,
                bit,
                size,
                ty,
                shape,
                instance: entry.instance,
                tree: type_tree(entry),
                udt_path: None,
                first_value,
            });
        }
    }

    fn cover(&mut self, bytes: std::ops::Range<usize>, mask: u8) {
        for byte in self.covered.iter_mut().take(bytes.end).skip(bytes.start) {
            *byte |= mask;
        }
    }

    /// The bits no member holds, up to the word where the last member ends:
    /// past it the layout knows nothing. An instance DB's members end
    /// without a STRUCT to close their word.
    fn padding(&mut self) {
        let mut cursor = self.cursor;
        cursor.close_word();
        let end = usize::from(cursor.position().0);
        for (at, covered) in self.covered.iter().enumerate().take(end) {
            if *covered == 0xff {
                continue;
            }
            let mask = !covered;
            match self.contents.unshown.last_mut() {
                Some(last)
                    if last.kind == UnshownKind::Padding
                        && last.mask == 0xff
                        && mask == 0xff
                        && last.bytes.end == at =>
                {
                    last.bytes.end = at + 1;
                }
                _ => self.contents.unshown.push(Unshown {
                    bytes: at..at + 1,
                    mask,
                    kind: UnshownKind::Padding,
                }),
            }
        }
    }

    fn advance(&mut self, bytes: usize) {
        let bytes = u16::try_from(bytes).unwrap_or(u16::MAX);
        self.cursor.byte = self.cursor.byte.saturating_add(bytes);
    }

    /// A STRUCT and an ARRAY take whole words: STRUCT (BOOL, BOOL, BOOL)
    /// and ARRAY [1..3] OF BYTE pass as ANY BYTE 2 and BYTE 4, and the
    /// member after them starts on the next word (oracle cat_nest2, DB 6).
    fn layout_struct(&mut self, members: &[DbEntry], path: String) {
        for member in members {
            self.entry(member, path.clone());
        }
        self.cursor.close_word();
    }

    fn layout_array(&mut self, bounds: &[Bounds], element: &DbEntry, path: String) {
        // A DB holds at most one value per bit of its area: an array that
        // runs backwards, or whose elements (with those of the arrays
        // around it) would pass that, is not laid out element by element.
        let budget = AREA_BYTES as usize * 8;
        match element_count(bounds) {
            Some(count) if self.contents.values.len() + count as usize <= budget => {}
            _ => return,
        }
        let mut indices = vec![Vec::new()];
        for Bounds { lower, upper } in bounds {
            let mut expanded = Vec::new();
            for prefix in &indices {
                for index in *lower..=*upper {
                    let mut next = prefix.clone();
                    next.push(index);
                    expanded.push(next);
                }
            }
            indices = expanded;
        }
        // Each row of the last dimension starts on a byte: the BOOLs of
        // ARRAY [-1..0, 0..1, 2..3] OF BOOL fill bits 0-1 of four
        // consecutive bytes (oracle dbval1, DB12).
        let row = bounds.last().map_or(1, |last| {
            (i32::from(last.upper) - i32::from(last.lower) + 1).max(1) as usize
        });
        for (position, index) in indices.iter().enumerate() {
            if position % row == 0 {
                self.cursor.close_bools();
            }
            let indexed = format!(
                "{path}[{}]",
                index
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join(", ")
            );
            self.entry(element, indexed);
        }
        self.cursor.close_word();
    }

    fn layout_bool(&mut self, path: String) {
        let (byte, bit) = self.cursor.place_bool();
        self.cover(usize::from(byte)..usize::from(byte) + 1, 1 << bit);
        if let (Some(byte), true) = (self.image.get(usize::from(byte)), !path.is_empty()) {
            let value = byte & (1 << bit) != 0;
            self.push(
                path,
                DataType::Bool,
                Some(if value { "TRUE" } else { "FALSE" }.to_string()),
            );
        }
    }

    fn layout_string(&mut self, capacity: u8, path: String) {
        let width = usize::from(capacity) + 2;
        let start = usize::from(self.cursor.byte);
        self.cover(start..start + width, 0xff);
        if let Some(&actual_length) = self.image.get(start + 1) {
            let mut value = String::new();
            for byte in self
                .image
                .iter()
                .skip(start + 2)
                .take(usize::from(actual_length))
            {
                value.push_str(&step7_char(*byte));
            }
            self.push(path, DataType::String, Some(format!("'{value}'")));
            if (actual_length > capacity || self.image.get(start) != Some(&capacity))
                && let Some(value) = self.contents.values.last_mut()
            {
                value.exact = Some(Exact::Copied);
            }
            let tail = start + 2 + usize::from(actual_length);
            if tail < start + width {
                self.contents.unshown.push(Unshown {
                    bytes: tail..start + width,
                    mask: 0xff,
                    kind: UnshownKind::StringTail,
                });
            }
        }
        self.advance(width);
    }

    fn layout_scalar(&mut self, ty: DataType, path: String) {
        // BOOL and STRING have their own shapes and never reach here.
        let Some(width) = ty.db_width() else {
            return;
        };
        let start = usize::from(self.cursor.byte);
        self.cover(start..start + width, 0xff);
        if let Some(raw) = self.image.get(start..start.saturating_add(width)) {
            self.push(path, ty, db_literal(ty, raw));
            if ty == DataType::DateAndTime {
                self.contents.unshown.push(Unshown {
                    bytes: start + 7..start + 8,
                    mask: 0x0f,
                    kind: UnshownKind::Weekday,
                });
                if raw[..8].iter().all(|b| *b == 0)
                    && let Some(value) = self.contents.values.last_mut()
                {
                    value.exact = Some(Exact::ZeroDt);
                }
            }
            // STEP 7 prints a POINTER of zeros as `P#P 0.0` (oracle
            // cat_call_fbany DB140), which compiles to area 0x80; a DB source
            // without the line keeps the zeros (oracle dbp302 DB303 and DB305,
            // megaimp14 DB302)
            if ty == DataType::Pointer
                && raw.iter().all(|b| *b == 0)
                && let Some(value) = self.contents.values.last_mut()
            {
                value.exact = Some(Exact::LeftOut);
            }
            if ty == DataType::Any
                && let Some(value) = self.contents.values.last_mut()
                && (raw.get(2..4) == Some(&[0, 0]) && value.literal.is_some()
                    || value.literal.is_none() && raw.get(1).is_some_and(|t| *t != 0))
            {
                value.exact = Some(Exact::Copied);
            }
            if let (DataType::Real, Ok(bits), Some(value)) = (
                ty,
                <[u8; 4]>::try_from(raw),
                self.contents.values.last_mut(),
            ) {
                let real = f32::from_be_bytes(bits);
                value.exact = match source_real(real) {
                    None => Some(Exact::Copied),
                    Some(text) if text == format_real(real) => None,
                    Some(text) => Some(Exact::Literal(text)),
                };
            }
        }
        self.advance(width);
    }
}

/// Where a DB starts an entry of `shape`: a BYTE or CHAR on the next byte,
/// everything else but a BOOL on a word; `None` packs a BOOL into the next
/// bit. Not `ssb_layout`: an entry of an unknown type starts on a word here.
fn db_alignment(shape: &DbShape) -> Option<u16> {
    match shape {
        DbShape::Scalar(DataType::Bool | DataType::Marker) => None,
        DbShape::Scalar(DataType::Byte | DataType::Char) => Some(1),
        _ => Some(2),
    }
}

/// The type a member of `shape` has for an actual parameter; none for the
/// pointer an instance DB keeps for an IN_OUT composite.
fn member_type(shape: &DbShape) -> Option<DataType> {
    match shape {
        DbShape::Scalar(DataType::Marker) | DbShape::Pointer => None,
        DbShape::Scalar(ty) => Some(*ty),
        DbShape::String { .. } => Some(DataType::String),
        DbShape::Struct(_) => Some(DataType::Struct),
        DbShape::Array { .. } => Some(DataType::Array),
    }
}

/// The whole declared type of a DB entry, with nested block numbers.
fn type_tree(entry: &DbEntry) -> Option<TypeTree> {
    let shape = match &entry.shape {
        DbShape::Pointer => return None,
        DbShape::Scalar(ty) => TypeTree::Scalar(*ty),
        DbShape::String { capacity } => TypeTree::String {
            capacity: *capacity,
        },
        DbShape::Struct(members) => TypeTree::Struct(
            members
                .iter()
                .filter(|member| member.section != Section::Temp)
                .map(type_tree)
                .collect::<Option<_>>()?,
        ),
        DbShape::Array { bounds, element } => TypeTree::Array {
            bounds: bounds.clone(),
            element: Box::new(type_tree(element)?),
        },
    };
    Some(match entry.instance {
        Some(block) => TypeTree::Instance {
            block,
            shape: Box::new(shape),
        },
        None => shape,
    })
}

/// The shape of a DB entry; `None` for an instance's pointer to an IN_OUT
/// actual, which holds no value of its own.
fn type_shape(shape: &DbShape) -> Option<TypeShape> {
    Some(match shape {
        DbShape::Pointer => return None,
        DbShape::Scalar(ty) => TypeShape::Scalar(*ty),
        DbShape::String { capacity } => TypeShape::String {
            capacity: *capacity,
        },
        DbShape::Struct(members) => TypeShape::Struct(
            members
                .iter()
                .filter(|member| member.section != Section::Temp)
                .map(|member| type_shape(&member.shape))
                .collect::<Option<_>>()?,
        ),
        DbShape::Array { bounds, element } => TypeShape::Array {
            bounds: bounds.clone(),
            element: Box::new(type_shape(&element.shape)?),
        },
    })
}

#[cfg(test)]
pub(crate) mod fixtures {
    use super::*;
    pub(crate) use crate::test_support::hex;

    /// DB 3 of oracle run cat_call2: s : STRUCT (INT, REAL), arr :
    /// ARRAY[0..9] OF INT, u : UDT 100 (INT, REAL), str : STRING, dtm :
    /// DATE_AND_TIME, then i, r, s5, tm, dte, todx, cx.
    pub(crate) fn cat_call2_db3_positional() -> DbContents {
        let ssb = hex(concat!(
            "05 03 00 2d 00 00 00 11 04 0c 11 04 02 05 04 08 04 10 04 01 00 00 09 00 05 04",
            " 11 04 02 05 04 08 04 13 04 fe 0e 04 05 04 08 04 0c 04 0b 04 09 04 0a 04 03 04",
        ));
        db_contents(&ssb, &[0; 316])
    }

    pub(crate) fn cat_call2_db3() -> DbContents {
        let mut contents = cat_call2_db3_positional();
        let mut names = vec!["s.a".to_owned(), "s.b".to_owned()];
        names.extend((0..10).map(|i| format!("arr[{i}]")));
        names.extend(
            [
                "u.a", "u.b", "str", "dtm", "i", "r", "s5", "tm", "dte", "todx", "cx",
            ]
            .map(String::from),
        );
        assert!(contents.name(DeclaredName::paths(names)));
        contents
    }

    /// DB 1695 of probe ptrdb1: b0, b1 : BYTE, w : WORD, arr : ARRAY[0..3]
    /// OF BYTE at 4, iarr : ARRAY[0..1] OF INT at 8, x, y : BOOL at 12.0
    /// and 12.1, s : STRUCT (q : INT) at 14.
    pub(crate) fn ptrdb1_db1695() -> DbContents {
        let ssb = hex(concat!(
            "05 9f 06 24 00 00 00 11 04 08 02 04 02 04 04 04 10 04 01 00 00 03 00 02 04",
            " 10 04 01 00 00 01 00 05 04 01 04 01 04 11 04 01 05 04 00",
        ));
        let mut contents = db_contents(&ssb, &[0; 16]);
        let mut names = vec!["b0".to_owned(), "b1".to_owned(), "w".to_owned()];
        names.extend((0..4).map(|i| format!("arr[{i}]")));
        names.extend((0..2).map(|i| format!("iarr[{i}]")));
        names.extend(["x", "y", "s.q"].map(String::from));
        assert!(contents.name(DeclaredName::paths(names)));
        contents
    }

    /// DB 5 of oracle run cat_nest1: arr : ARRAY[1..3] OF UDT 110 (inner :
    /// UDT 100 (a INT, b REAL), z INT), s : STRUCT (t : STRUCT (a INT, b
    /// REAL), c INT), o : STRUCT (i : STRUCT (a INT, b REAL)).
    pub(crate) fn cat_nest1_db5() -> DbContents {
        let ssb = hex(concat!(
            "05 05 00 2c 00 00 00 11 04 03 10 04 01 01 00 03 00 11 04 02 11 04 02 05 04 08 04",
            " 05 04 11 04 02 11 04 02 05 04 08 04 05 04 11 04 01 11 04 02 05 04 08 04 00",
        ));
        let mut contents = db_contents(&ssb, &[0; 38]);
        let mut names: Vec<_> = (1..=3)
            .flat_map(|i| ["inner.a", "inner.b", "z"].map(|leaf| format!("arr[{i}].{leaf}")))
            .collect();
        names.extend(["s.t.a", "s.t.b", "s.c", "o.i.a", "o.i.b"].map(String::from));
        assert!(contents.name(DeclaredName::paths(names)));
        contents
    }

    /// DB 6 of oracle run cat_nest2: f, g : STRUCT of three BOOLs, ab :
    /// ARRAY[1..3] OF BOOL, ay : ARRAY[1..3] OF BYTE, sb : STRUCT (b BYTE),
    /// ch : ARRAY[1..5] OF CHAR, n : INT.
    pub(crate) fn cat_nest2_db6_positional() -> DbContents {
        let ssb = hex(concat!(
            "05 06 00 37 00 00 00 11 04 07 11 04 03 01 04 01 04 01 04 11 04 03 01 04 01 04",
            " 01 04 10 04 01 01 00 03 00 01 04 10 04 01 01 00 03 00 02 04 11 04 01 02 04 10",
            " 04 01 01 00 05 00 03 04 05 04",
        ));
        db_contents(&ssb, &[0; 20])
    }

    pub(crate) fn cat_nest2_db6() -> DbContents {
        let mut contents = cat_nest2_db6_positional();
        let mut names: Vec<_> = ["f", "g"]
            .into_iter()
            .flat_map(|s| ["p", "q", "r"].map(|leaf| format!("{s}.{leaf}")))
            .collect();
        names.extend((1..=3).map(|i| format!("ab[{i}]")));
        names.extend((1..=3).map(|i| format!("ay[{i}]")));
        names.push("sb.b".to_owned());
        names.extend((1..=5).map(|i| format!("ch[{i}]")));
        names.push("n".to_owned());
        assert!(contents.name(DeclaredName::paths(names)));
        contents
    }

    /// DB 891 of oracle run cat_esc2: s : STRUCT (m : STRUCT (p BOOL)), k
    /// INT.
    pub(crate) fn cat_esc2_db891() -> DbContents {
        let ssb = hex("05 7b 03 0d 00 00 00 11 04 02 11 04 01 11 04 01 01 04 05 04");
        let mut contents = db_contents(&ssb, &[0; 4]);
        assert!(contents.name(DeclaredName::paths(["s.m.p", "k"])));
        contents
    }

    /// DB 1101 of oracle run cat_call_io2: m_pre BYTE, m_u : UDT 1100 (x
    /// BOOL, y INT, z REAL), m_s : STRUCT (b BOOL, w WORD), m_arr :
    /// ARRAY[1..4] OF INT, m_str : STRING[10], m_dt : DATE_AND_TIME, m_plain
    /// INT; the members start at 2, 10, 14, 22, 34 and 42.
    pub(crate) fn cat_call_io2_db1101() -> DbContents {
        let ssb = hex(concat!(
            "05 4d 04 25 00 00 00 11 04 07 02 04 11 04 03 01 04 05 04 08 04 11 04 02 01 04 04 04",
            " 10 04 01 01 00 04 00 05 04 13 04 0a 0e 04 05 04 00",
        ));
        let mut contents = db_contents(&ssb, &[0; 44]);
        let mut names = vec!["m_pre", "m_u.x", "m_u.y", "m_u.z", "m_s.b", "m_s.w"]
            .into_iter()
            .map(String::from)
            .collect::<Vec<_>>();
        names.extend((1..=4).map(|i| format!("m_arr[{i}]")));
        names.extend(["m_str", "m_dt", "m_plain"].map(String::from));
        assert!(contents.name(DeclaredName::paths(names)));
        contents
    }

    /// DB 1280 of oracle run cat_ptrpath: a INT, s : STRUCT (x BYTE, y
    /// BYTE, arr : ARRAY[1..2] OF STRUCT (b0 BYTE, b1 BYTE, w WORD, c :
    /// ARRAY[0..3] OF BYTE)), d DWORD; s starts at 2, s.arr at 4, 8 bytes
    /// per element.
    pub(crate) fn cat_ptrpath_db1280() -> DbContents {
        let ssb = hex(concat!(
            "05 00 05 27 00 00 00 11 04 03 05 04 11 04 03 02 04 02 04 10 04 01 01 00 02 00",
            " 11 04 04 02 04 02 04 04 04 10 04 01 00 00 03 00 02 04 06 04",
        ));
        let mut contents = db_contents(&ssb, &[0; 24]);
        let mut names = vec!["a", "s.x", "s.y"]
            .into_iter()
            .map(String::from)
            .collect::<Vec<_>>();
        for i in 1..=2 {
            names.extend(["b0", "b1", "w"].map(|leaf| format!("s.arr[{i}].{leaf}")));
            names.extend((0..4).map(|j| format!("s.arr[{i}].c[{j}]")));
        }
        names.push("d".to_owned());
        assert!(contents.name(DeclaredName::paths(names)));
        contents
    }

    /// DB 1286 of oracle run cat_ptrpath2, the instance of FB 1285: in1 INT,
    /// st : STRUCT (n BYTE, m BYTE, arr : ARRAY[1..2] OF STRUCT (b0 BYTE, b1
    /// BYTE, w WORD, c : ARRAY[0..3] OF BOOL)), s_w WORD; st.arr at 4, 6
    /// bytes per element.
    pub(crate) fn cat_ptrpath2_db1286() -> DbContents {
        let ssb = hex(concat!(
            "0a 05 05 24 00 00 00 05 01 11 04 03 02 04 02 04 10 04 01 01 00 02 00 11 04 04",
            " 02 04 02 04 04 04 10 04 01 00 00 03 00 01 04 04 04 00",
        ));
        let mut contents = db_contents(&ssb, &[0; 18]);
        let mut names = vec!["in1", "st.n", "st.m"]
            .into_iter()
            .map(String::from)
            .collect::<Vec<_>>();
        for i in 1..=2 {
            names.extend(["b0", "b1", "w"].map(|leaf| format!("st.arr[{i}].{leaf}")));
            names.extend((0..4).map(|j| format!("st.arr[{i}].c[{j}]")));
        }
        names.push("s_w".to_owned());
        assert!(contents.name(DeclaredName::paths(names)));
        contents
    }

    /// DB 1 of oracle run cat_call2: a : ARRAY[0..511] OF BYTE.
    pub(crate) fn cat_call2_db1() -> DbContents {
        let ssb = hex("05 01 00 0c 00 00 00 11 04 01 10 04 01 00 00 ff 01 02 04 00");
        let mut contents = db_contents(&ssb, &[0; 512]);
        assert!(contents.name(DeclaredName::paths((0..512).map(|i| format!("a[{i}]")))));
        contents
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn typed(names: &[(&str, DataType)]) -> Vec<DeclaredName> {
        names
            .iter()
            .map(|(path, ty)| DeclaredName::Path {
                path: (*path).to_owned(),
                ty: Some(*ty),
            })
            .collect()
    }

    fn member_paths(contents: &DbContents) -> Vec<&str> {
        contents.members.iter().map(|m| m.path.as_str()).collect()
    }

    /// DB 6 of cat_nest2 against a declaration text that types `g.r` a
    /// BYTE: `f` and its BOOLs keep their names, `g.p` too as `g.q` after
    /// it still lines up; `g.q` and `g` end at or past the parting.
    #[test]
    fn names_the_members_before_a_type_parts_them() {
        use DataType::{Bool, Byte};
        let mut contents = fixtures::cat_nest2_db6_positional();
        let names = typed(&[
            ("f.p", Bool),
            ("f.q", Bool),
            ("f.r", Bool),
            ("g.p", Bool),
            ("g.q", Bool),
            ("g.r", Byte),
        ]);
        assert!(!contents.clone().name(names.clone()));
        assert_eq!(contents.name_lined_up(&names), 5);
        assert_eq!(
            member_paths(&contents)[..8],
            [
                "f.p",
                "f.q",
                "f.r",
                "f",
                "g.p",
                "STAT4.STAT6",
                "STAT4.STAT7",
                "STAT4"
            ]
        );
        assert_eq!(contents.values[0].path, "STAT0.STAT1");
    }

    /// A BOOL the text moves from `g` into `f`: `STAT4.STAT5` would be
    /// `f.s`, while `STAT0` is `f` already, so the run ends before it and
    /// `f` itself, whose next value is that one, stays positional.
    #[test]
    fn a_member_paired_with_two_ends_the_run() {
        let mut contents = fixtures::cat_nest2_db6_positional();
        let names = typed(&[
            ("f.p", DataType::Bool),
            ("f.q", DataType::Bool),
            ("f.r", DataType::Bool),
            ("f.s", DataType::Bool),
        ]);
        assert_eq!(contents.name_lined_up(&names), 3);
        assert_eq!(
            member_paths(&contents)[..4],
            ["f.p", "f.q", "STAT0.STAT3", "STAT0"]
        );
    }

    /// An index the text bounds otherwise, or a name without a type, ends
    /// the run where it stands.
    #[test]
    fn other_indices_and_untyped_names_end_the_run() {
        use DataType::Bool;
        let mut leaves: Vec<(String, DataType)> = ["f", "g"]
            .into_iter()
            .flat_map(|s| ["p", "q", "r"].map(|leaf| (format!("{s}.{leaf}"), Bool)))
            .collect();
        leaves.extend((0..3).map(|i| (format!("ab[{i}]"), Bool)));
        let named: Vec<(&str, DataType)> = leaves.iter().map(|(p, t)| (p.as_str(), *t)).collect();
        let mut contents = fixtures::cat_nest2_db6_positional();
        assert_eq!(contents.name_lined_up(&typed(&named)), 6);
        let mut untyped = typed(&named[..2]);
        untyped.extend(DeclaredName::paths(["f.r"]));
        assert_eq!(
            fixtures::cat_nest2_db6_positional().name_lined_up(&untyped),
            2
        );
    }

    #[test]
    fn values_keep_their_stored_type() {
        let contents = fixtures::cat_nest2_db6_positional();
        let types: Vec<DataType> = contents.values.iter().map(|v| v.ty).collect();
        assert_eq!(types[6..9], [DataType::Bool; 3]);
        assert_eq!(types[9..12], [DataType::Byte; 3]);
        assert_eq!(types[13..18], [DataType::Char; 5]);
        assert_eq!(types[18], DataType::Int);
    }

    #[test]
    fn renders_synthetic_db_scalar_values_and_packed_bools() {
        let int_interface = [5, 0, 0, 5, 0, 0, 0, 0x11, 4, 1, 5, 4];
        assert_eq!(db_actual_values(&int_interface, &[0, 1]), ["STAT0 := 1;"]);

        let bool_interface = [5, 0, 0, 7, 0, 0, 0, 0x11, 4, 2, 1, 4, 1, 4];
        assert_eq!(
            db_actual_values(&bool_interface, &[0b10]),
            ["STAT0 := FALSE;", "STAT1 := TRUE;"]
        );
    }

    #[test]
    fn renders_composite_inout_as_instance_pointer_storage() {
        let ssbpart = [0x0a, 0, 0, 9, 0, 0, 0, 0x11, 3, 2, 1, 1, 1, 1, 5, 4, 0];
        assert_eq!(
            db_actual_values(&ssbpart, &[0, 1, 0x84, 0, 0, 0, 0, 7]),
            ["STAT3 := 7;"]
        );
    }

    /// Oracle cat_call_fbany, DB140 (IN ANY, IN POINTER, IN INT, all
    /// zeros): STEP 7 prints `p := P#P 0.0;`, which compiles to area 0x80
    /// (oracle dbp302 DB303); a source to compile leaves the line out, and
    /// the DB keeps the zeros (dbp302 DB305).
    #[test]
    fn a_pointer_of_zeros_is_left_out_of_a_source_to_compile() {
        let ssb = [
            0x0a, 0x8c, 0x00, 0x06, 0x00, 0x00, 0x00, 0x16, 0x01, 0x14, 0x01, 0x05, 0x01, 0x00,
        ];
        let mut image = [0u8; 18];
        image[0] = 0x10;
        let values = db_values(&ssb, &image);
        let lines = |line: fn(&DbValue) -> Option<String>| -> Vec<String> {
            values.iter().filter_map(line).collect()
        };
        assert_eq!(lines(DbValue::line), ["IN1 := P#P 0.0;", "IN2 := 0;"]);
        assert_eq!(lines(DbValue::exact_line), ["IN2 := 0;"]);
    }

    /// The bytes no literal shows: a STRING's past its current length, the
    /// weekday nibble of a DATE_AND_TIME, the bits no member holds (cat_call_io2 DB1101's layout:
    /// m_str STRING[10] at 22, m_dt at 34).
    #[test]
    fn a_string_tail_and_a_weekday_are_unshown() {
        let ssb = crate::test_support::hex(concat!(
            "05 4d 04 25 00 00 00 11 04 07 02 04 11 04 03 01 04 05 04 08 04 11 04 02 01 04 04 04",
            " 10 04 01 01 00 04 00 05 04 13 04 0a 0e 04 05 04 00",
        ));
        let mut image = [0u8; 44];
        image[22..25].copy_from_slice(&[10, 3, b'a']);
        let unshown = db_contents(&ssb, &image).unshown;
        let kinds = |kind| -> Vec<_> {
            (unshown.iter().filter(|u| u.kind == kind))
                .map(|u| (u.bytes.clone(), u.mask))
                .collect()
        };
        assert_eq!(kinds(UnshownKind::StringTail), [(27..34, 0xff)]);
        assert_eq!(kinds(UnshownKind::Weekday), [(41..42, 0x0f)]);
        // m_pre BYTE at 0, m_u.x BOOL at 2.0 before an INT, m_s.b at 10.0 before a WORD
        let padding = [
            (1..2, 0xff),
            (2..3, 0xfe),
            (3..4, 0xff),
            (10..11, 0xfe),
            (11..12, 0xff),
        ];
        assert_eq!(kinds(UnshownKind::Padding), padding);
    }

    /// A REAL that is not a finite number and a STRING longer than its
    /// capacity, or not starting with it, print, and no source compiles to them: the DB is copied (the layout
    /// of the test above: the REAL m_u.r at 6, m_str STRING[10] at 22).
    #[test]
    fn a_nan_and_an_overlong_string_make_their_db_copied() {
        let ssb = crate::test_support::hex(concat!(
            "05 4d 04 25 00 00 00 11 04 07 02 04 11 04 03 01 04 05 04 08 04 11 04 02 01 04 04 04",
            " 10 04 01 01 00 04 00 05 04 13 04 0a 0e 04 05 04 00",
        ));
        let copied = |image: &[u8]| -> Vec<String> {
            (db_contents(&ssb, image).values.into_iter())
                .filter(|v| v.exact == Some(Exact::Copied))
                .filter_map(|v| v.literal)
                .collect()
        };
        let mut image = [0u8; 44];
        image[6..10].copy_from_slice(&[0x40, 0x49, 0x0f, 0xdb]);
        image[22..24].copy_from_slice(&[10, 10]);
        assert!(copied(&image).is_empty());
        image[6..10].copy_from_slice(&[0x7f, 0xc0, 0, 0]);
        image[23] = 11;
        assert_eq!(
            copied(&image),
            ["NAN", "'$00$00$00$00$00$00$00$00$00$00$00'"]
        );
        image[6..10].copy_from_slice(&[0xff, 0x80, 0, 0]);
        image[22..24].copy_from_slice(&[0, 0]);
        assert_eq!(copied(&image), ["-INF", "''"]);
        let lines: Vec<_> = (db_contents(&ssb, &image).values.iter())
            .filter(|v| v.exact == Some(Exact::Copied))
            .map(|v| v.exact_line())
            .collect();
        assert_eq!(lines, [None, None]);
    }

    /// An ANY of count 0 prints as STEP 7 prints it, and its DB is copied:
    /// no source compiles to it (see [`Exact::Copied`]).
    #[test]
    fn an_any_of_count_zero_makes_its_db_copied() {
        let ssb = [
            0x0a, 0x8c, 0x00, 0x06, 0x00, 0x00, 0x00, 0x16, 0x01, 0x14, 0x01, 0x05, 0x01, 0x00,
        ];
        let mut image = [0u8; 18];
        image[..10].copy_from_slice(&[0x10, 0x02, 0, 0, 0, 2, 0x84, 0, 0, 0]);
        let values = db_values(&ssb, &image);
        assert_eq!(
            values[0].line().as_deref(),
            Some("IN0 := P#DB2.DBX 0.0 BYTE 0;")
        );
        assert_eq!(values[0].exact, Some(Exact::Copied));
        image[3] = 1;
        assert_eq!(db_values(&ssb, &image)[0].exact, None);
    }

    /// An ANY whose type STEP 7 prints no literal for (a block pointer in
    /// an instance DB) makes the DB copied: no source gives its bytes.
    #[test]
    fn an_any_without_a_literal_makes_its_db_copied() {
        let ssb = [
            0x0a, 0x8c, 0x00, 0x06, 0x00, 0x00, 0x00, 0x16, 0x01, 0x14, 0x01, 0x05, 0x01, 0x00,
        ];
        let mut image = [0u8; 18];
        image[..10].copy_from_slice(&[0x10, 0x17, 0, 1, 0, 0, 0, 0, 0, 0x1f]);
        let values = db_values(&ssb, &image);
        assert_eq!(values[0].line(), None);
        assert_eq!(values[0].exact, Some(Exact::Copied));
        assert_eq!(values[0].exact_line(), None);
        assert_eq!(
            db_uncompilable(&ssb, &image),
            ["IN0 (ANY runtime pointer, no source literal gives its bytes)"]
        );
        // NIL is what a source without the line writes back, so not copied
        image[..10].copy_from_slice(&[0x10, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(db_values(&ssb, &image)[0].exact, None);
        assert!(db_uncompilable(&ssb, &image).is_empty());
    }

    /// Oracle dbval1, DB21: an FB with IN ANY, IN INT, OUT INT, IN_OUT ANY,
    /// IN_OUT INT, two STATs and an INT TEMP; the IN_OUT ANY assigned here.
    #[test]
    fn prints_assigned_any_and_leaves_out_nil_any_and_temp() {
        let ssb = [
            0x0a, 0x14, 0, 0x10, 0, 0x0a, 0, 0x16, 0x01, 0x05, 0x09, 0x05, 0x0a, 0x16, 0x03, 0x05,
            0x03, 0x0a, 0x0c, 0x05, 0x0c, 0x05, 0x05,
        ];
        let mut image = [0u8; 32];
        image[0] = 0x10;
        image[10..14].copy_from_slice(&[0, 9, 0, 6]);
        image[14..24].copy_from_slice(&[0x10, 0x03, 0, 6, 0, 9, 0x84, 0, 0, 0]);
        image[26..32].copy_from_slice(&[0x01, 0x87, 0xfc, 0x0c, 0, 0x0b]);
        assert_eq!(
            db_actual_values(&ssb, &image),
            [
                "IN1 := 9;",
                "OUT2 := 6;",
                "IO3 := P#DB9.DBX 0.0 CHAR 6;",
                "IO4 := 0;",
                "STAT5 := TOD#7:8:9.100;",
                "STAT6 := 11;",
            ]
        );
        assert_eq!(
            db_values(&ssb, &image).len(),
            7,
            "the NIL ANY keeps its slot"
        );
    }

    /// Oracle dbval1, DB12: ARRAY [0..1, 1..2] OF INT and
    /// ARRAY [-1..0, 0..1, 2..3] OF BOOL with m1[0, 1, 3] := TRUE.
    #[test]
    fn starts_each_last_dimension_row_of_bools_on_a_byte() {
        let ssb = [
            0x05, 0x0c, 0, 0x21, 0, 0, 0, 0x11, 0x04, 0x02, 0x10, 0x04, 0x02, 0, 0, 0x01, 0, 0x01,
            0, 0x02, 0, 0x05, 0x04, 0x10, 0x04, 0x03, 0xff, 0xff, 0, 0, 0, 0, 0x01, 0, 0x02, 0,
            0x03, 0, 0x01, 0x04,
        ];
        let values = db_actual_values(&ssb, &[0, 1, 0, 0, 0, 0, 0, 4, 0, 0, 0, 2]);
        assert_eq!(values.len(), 12);
        assert_eq!(values[0], "STAT0[0, 1] := 1;");
        assert_eq!(values[3], "STAT0[1, 2] := 4;");
        assert!(values[4..11].iter().all(|line| line.ends_with(":= FALSE;")));
        assert_eq!(values[11], "STAT1[0, 1, 3] := TRUE;");
    }

    #[test]
    fn renders_synthetic_multi_instance_db_values() {
        let ssbpart = [
            0x0a, 0x77, 0x07, 0x0e, 0, 0, 0, 0x15, 0x78, 0x07, 0x11, 0x04, 0x03, 0x01, 0x04, 0x02,
            0x04, 0x05, 0x04, 0x05, 0x04, 0,
        ];
        assert_eq!(
            db_actual_values(&ssbpart, &[1, 0x2a, 0x12, 0x34, 0x56, 0x78]),
            [
                "STAT0.STAT0 := TRUE;",
                "STAT0.STAT1 := B#16#2A;",
                "STAT0.STAT2 := 4660;",
                "STAT4 := 22136;",
            ]
        );
    }

    #[test]
    fn renders_synthetic_instance_db_with_bool_int_and_sfb4() {
        let ssbpart = [
            0x0a, 0xc0, 0x03, 0x28, 0, 0, 0, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 2, 1, 2, 1, 2, 5, 4,
            5, 4, 0x1b, 4, 0, 0x11, 4, 7, 1, 1, 0x0b, 1, 1, 2, 0x0b, 2, 2, 4, 0x0b, 4, 0x0b, 4, 0,
        ];
        let values = db_actual_values(&ssbpart, &[0; 30]);
        assert_eq!(values.len(), 17);
        assert!(values.iter().any(|line| line == "STAT8 := 0;"));
        assert!(values.iter().any(|line| line == "STAT9 := 0;"));
        // The TON members take SFB 4's interface names wherever the instance
        // sits, not only as the first root.
        assert_eq!(values[10], "STAT10.IN := FALSE;");
        assert_eq!(values[16], "STAT10.ATIME := T#0MS;");
    }

    #[test]
    fn names_sfb_instance_members_from_the_sfb_interface() {
        // An RDREC (SFB 52) multi-instance, then an INT: IN BOOL, DWORD,
        // INT, INT; OUT BOOL x3, DWORD, INT; IN_OUT ANY.
        let mut ssbpart = vec![0x0a, 1, 0, 0, 0, 0, 0, 0x1b, 0x34, 0, 0x11, 4, 10];
        ssbpart.extend([
            1, 1, 6, 1, 5, 1, 5, 1, 1, 2, 1, 2, 1, 2, 6, 2, 5, 2, 0x16, 3, 5, 4,
        ]);
        let list_len = u16::try_from(ssbpart.len() - 7).unwrap();
        ssbpart[3..5].copy_from_slice(&list_len.to_le_bytes());
        let values = db_actual_values(&ssbpart, &[0; 40]);
        assert_eq!(values[0], "STAT0.REQ := FALSE;");
        assert_eq!(values[8], "STAT0.LEN := 0;");
        // RECORD points nowhere and prints nothing, but takes its ordinal.
        assert_eq!(values[9..], ["STAT11 := 0;"]);

        // The instance DB of a system block: its roots are the SFB's members.
        let bsend = [0x0b, 12, 0, 6, 0, 0, 0, 1, 1, 1, 1, 4, 1];
        assert_eq!(
            db_actual_values(&bsend, &[0b10, 0, 0, 7]),
            ["REQ := FALSE;", "R := TRUE;", "ID := W#16#7;"]
        );
        let unknown = [0x0b, 99, 0, 2, 0, 0, 0, 1, 1];
        assert!(db_actual_values(&unknown, &[0; 2]).is_empty());
    }

    /// Instance DB of an FB whose instance record holds `scalars` BOOLs and
    /// `nested` multi-instances of three members each, followed by an INT
    /// root; `outer_count` is the member count the record header carries.
    fn nested_instance_ssb(scalars: usize, nested: usize, outer_count: u8) -> Vec<u8> {
        let instance = [0x15, 7, 0, 0x11, 4, 3, 1, 1, 1, 2, 1, 4];
        let mut ssbpart = vec![0x0a, 1, 0, 0, 0, 0, 0, 0x15, 0x41, 0, 0x11, 4, outer_count];
        ssbpart.extend([1, 1].repeat(scalars));
        ssbpart.extend(instance.repeat(nested));
        ssbpart.extend_from_slice(&[5, 4]);
        let list_len = u16::try_from(ssbpart.len() - 7).unwrap();
        ssbpart[3..5].copy_from_slice(&list_len.to_le_bytes());
        ssbpart
    }

    #[test]
    fn reads_both_member_count_forms_of_nested_instances() {
        // (scalars, nested, count, first value of the last nested instance,
        // the INT root). An empty expectation: the count fits neither form.
        let cases: [(usize, usize, u8, &str, &str); 4] = [
            // Only the nested-twice form ends exactly: 4 + 2 * 2.
            (4, 2, 8, "STAT0.STAT8.IN0 := FALSE;", "STAT13 := 0;"),
            // Only the direct form: 3 + 1 nested; twice would overshoot to 5.
            (3, 1, 4, "STAT0.STAT3.IN0 := FALSE;", "STAT8 := 0;"),
            // Both end exactly: the second instance is a root, not a member.
            (4, 2, 6, "STAT9.IN0 := FALSE;", "STAT13 := 0;"),
            // 4 + 2 * 2 + the INT is 9; 10 overruns the list in both forms.
            (4, 2, 10, "", ""),
        ];
        for (scalars, nested, count, last_instance, root) in cases {
            let values = db_actual_values(&nested_instance_ssb(scalars, nested, count), &[0; 32]);
            if root.is_empty() {
                assert!(values.is_empty(), "count {count}: {values:?}");
                continue;
            }
            // The instance takes the STRUCT's section, not the number's low
            // byte (0x41), and its members are numbered from 0.
            assert_eq!(values[0], "STAT0.IN0 := FALSE;", "count {count}");
            assert_eq!(values.len(), scalars + 3 * nested + 1, "count {count}");
            assert_eq!(
                values[values.len() - 4],
                last_instance,
                "count {count}: {values:?}"
            );
            assert_eq!(values[values.len() - 1], root, "count {count}: {values:?}");
        }
    }

    #[test]
    fn reads_an_escaped_struct_member_count() {
        // 300 INT members: count byte 0xFF, then the count as a word.
        let mut ssb = vec![5, 0, 0, 0, 0, 0, 0, 0x11, 4, 0xff, 0x2c, 0x01];
        ssb.extend([5, 4].repeat(300));
        let list_len = u16::try_from(ssb.len() - 7).unwrap();
        ssb[3..5].copy_from_slice(&list_len.to_le_bytes());
        let mut image = vec![0; 600];
        image[598..].copy_from_slice(&[0x07, 0xe8]);
        let values = db_actual_values(&ssb, &image);
        assert_eq!(values.len(), 300);
        assert_eq!(values[0], "STAT0 := 0;");
        assert_eq!(values[299], "STAT299 := 2024;");
    }

    #[test]
    fn renders_synthetic_nested_db_structs() {
        let ssb = [
            5, 0, 0, 25, 0, 0, 0, 0x11, 4, 2, 0x11, 4, 4, 2, 4, 2, 4, 2, 4, 2, 4, 0x11, 4, 4, 2, 4,
            2, 4, 2, 4, 2, 4,
        ];
        let got = db_actual_values(&ssb, &[0; 8]);
        assert_eq!(got.len(), 8);
        assert_eq!(got[4], "STAT5.STAT6 := B#16#0;");
    }

    /// `x : UDT n, y : BYTE` and `arr : ARRAY [0..1] OF UDT n`, the UDT a
    /// STRUCT of a STRUCT of a BYTE, laid out by synthetic records.
    #[test]
    fn opaque_names_keep_the_positional_rest_below_the_declared_prefix() {
        use DeclaredName::Opaque;
        let path = |p: &str| DeclaredName::paths([p]).remove(0);
        let scalar = fixtures::hex("05 00 00 0d 00 00 00 11 04 02 11 04 01 11 04 01 02 04 02 04");
        let array = fixtures::hex(
            "05 00 00 12 00 00 00 11 04 01 10 04 01 00 00 01 00 11 04 01 11 04 01 02 04",
        );
        struct Case<'a> {
            ssb: &'a [u8],
            names: Vec<DeclaredName>,
            /// The value paths; `None` when the names do not line up.
            paths: Option<&'static [&'static str]>,
            /// The first top-level member's path.
            member: &'static str,
        }
        let cases = [
            Case {
                ssb: &scalar,
                names: vec![Opaque("x".into()), path("y")],
                paths: Some(&["x.STAT1.STAT2", "y"]),
                member: "x",
            },
            Case {
                ssb: &scalar,
                names: DeclaredName::paths(["x.a.b", "y"]),
                paths: Some(&["x.a.b", "y"]),
                member: "x",
            },
            Case {
                ssb: &scalar,
                names: vec![Opaque("x".into()), path("y"), path("z")],
                paths: None,
                member: "STAT0",
            },
            Case {
                ssb: &scalar,
                names: vec![Opaque("x.a.b.c".into()), path("y")],
                paths: None,
                member: "STAT0",
            },
            Case {
                ssb: &array,
                names: vec![Opaque("arr[0]".into()), Opaque("arr[1]".into())],
                paths: Some(&["arr[0].STAT1.STAT2", "arr[1].STAT1.STAT2"]),
                member: "arr",
            },
            Case {
                ssb: &array,
                names: vec![Opaque("arr[0]".into())],
                paths: None,
                member: "STAT0",
            },
        ];
        for case in cases {
            let mut contents = db_contents(case.ssb, &[0; 4]);
            let lined_up = contents.name(case.names.clone());
            assert_eq!(lined_up, case.paths.is_some(), "{:?}", case.names);
            let got: Vec<_> = contents.values.iter().map(|v| v.path.as_str()).collect();
            match case.paths {
                Some(paths) => assert_eq!(got, paths),
                None => assert!(got.iter().all(|path| path.starts_with("STAT"))),
            }
            let first_top = contents.members.iter().find(|member| member.top_level());
            assert_eq!(first_top.map(|m| m.path.as_str()), Some(case.member));
        }
    }

    #[test]
    fn db_members_take_the_declared_paths() {
        let contents = fixtures::cat_call2_db3();
        let top: Vec<_> = contents
            .members
            .iter()
            .filter(|member| member.top_level())
            .map(|member| (member.path.as_str(), member.byte, member.size, member.ty))
            .collect();
        assert_eq!(
            top[..5],
            [
                ("s", 0, 6, DataType::Struct),
                ("arr", 6, 20, DataType::Array),
                ("u", 26, 6, DataType::Struct),
                ("str", 32, 256, DataType::String),
                ("dtm", 288, 8, DataType::DateAndTime),
            ]
        );
        let nested = contents
            .members
            .iter()
            .find(|member| member.byte == 8 && member.ty == DataType::Int);
        assert_eq!(nested.map(|member| member.path.as_str()), Some("arr[1]"));
    }

    /// An all-zero DATE_AND_TIME cannot be given as an initial value: the
    /// exact line writes the accepted literal and marks the value ZeroDt.
    #[test]
    fn zero_dt_values_are_marked_and_write_the_accepted_literal() {
        let global = [
            0x05, 1, 0, 17, 0, 0, 0, 0x11, 4, 2, 0x11, 4, 1, 0x0e, 4, 0x10, 4, 1, 1, 0, 2, 0, 0x0e,
            4,
        ];
        let nested = db_contents(&global, &[0; 24]);
        let values: Vec<_> = nested.values.iter().collect();
        assert_eq!(values.len(), 3, "{values:?}");
        for value in &values {
            assert_eq!(value.ty, DataType::DateAndTime);
            assert_eq!(value.exact, Some(Exact::ZeroDt), "{value:?}");
            assert!(
                value
                    .exact_line()
                    .is_some_and(|line| line.contains("DT#90-1-1-0:0:0.000;")),
                "{value:?}"
            );
        }
        // a UDT-typed DB (0c lo hi) and an instance DB (0a fb) take the same
        // scalar path, inside a STRUCT or ARRAY as above
        let mut udt = global;
        udt[..3].copy_from_slice(&[0x0c, 41, 0]);
        let udt_values = db_contents(&udt, &[0; 24]).values;
        assert_eq!(udt_values.len(), 3);
        assert!(udt_values.iter().all(|v| v.exact == Some(Exact::ZeroDt)));
        let instance = [0x0a, 1, 0, 2, 0, 0, 0, 0x0e, 4];
        let inst = db_contents(&instance, &[0; 8]).values;
        assert_eq!(inst.len(), 1);
        assert_eq!(inst[0].exact, Some(Exact::ZeroDt));
        // DATE, TOD and S5TIME have legal zero literals and are not marked
        for (ty, literal) in [
            (DataType::Date, "D#1990-1-1"),
            (DataType::TimeOfDay, "TOD#0:0:0.000"),
            (DataType::S5Time, "S5T#0MS"),
        ] {
            let lit = db_literal(ty, &[0; 8]);
            assert_eq!(lit.as_deref(), Some(literal), "{ty:?}");
        }
    }

    /// Oracle run cat_nest2: STEP 7 passes each member of DB 6 to an ANY
    /// formal as P#DB6.DBX <byte>.0 BYTE <size>.
    #[test]
    fn db_structs_and_arrays_take_whole_words() {
        let contents = fixtures::cat_nest2_db6();
        let top: Vec<_> = contents
            .members
            .iter()
            .filter(|member| member.top_level())
            .map(|member| (member.path.as_str(), member.byte, member.size))
            .collect();
        assert_eq!(
            top,
            [
                ("f", 0, 2),
                ("g", 2, 2),
                ("ab", 4, 2),
                ("ay", 6, 4),
                ("sb", 10, 2),
                ("ch", 12, 6),
                ("n", 18, 2),
            ]
        );
    }

    #[test]
    fn renders_flat_instance_db_with_interface_sections() {
        let ssb = [0x0a, 42, 0, 4, 0, 0, 0, 1, 1, 4, 2];
        assert_eq!(
            db_actual_values(&ssb, &[1, 0, 0, 7]),
            ["IN0 := TRUE;", "OUT1 := W#16#7;"]
        );
    }

    #[test]
    fn starts_each_instance_db_parameter_area_on_a_word_boundary() {
        // IN: BYTE, INT, BOOL; OUT: INT, INT; STAT: BYTE, BOOL.
        // IN ends on bit 4.0, so OUT starts at byte 6 and STAT at byte 10.
        let ssb = [
            0x0a, 7, 0, 14, 0, 0, 0, // header: IN/OUT/IN_OUT/STAT area names
            2, 1, // IN0 BYTE
            5, 1, // IN1 INT
            1, 1, // IN2 BOOL
            5, 2, // OUT3 INT
            5, 2, // OUT4 INT
            2, 4, // STAT5 BYTE
            1, 4, // STAT6 BOOL
        ];
        let mut image = [0u8; 12];
        image[0] = 0x2a;
        image[2..4].copy_from_slice(&[0x00, 0x0f]);
        image[4] = 0x01;
        image[6..8].copy_from_slice(&[0x00, 0x64]);
        image[8..10].copy_from_slice(&[0x00, 0xc8]);
        image[10] = 0x2a;
        image[11] = 0x01;
        assert_eq!(
            db_actual_values(&ssb, &image),
            [
                "IN0 := B#16#2A;",
                "IN1 := 15;",
                "IN2 := TRUE;",
                "OUT3 := 100;",
                "OUT4 := 200;",
                "STAT5 := B#16#2A;",
                "STAT6 := TRUE;",
            ]
        );
    }

    /// An instance DB's roots are the FB's declarations, not a STRUCT, so
    /// nothing closes the word its last member ends in: the rest of that
    /// word is padding no value shows, and `verify` excuses it like a global
    /// DB's (a rebuilt upload's instance DB ends with such a byte). Every row
    /// is IN0 INT at 0 and one STAT after it, the STAT area starting on a
    /// word: a BYTE at 2 leaves byte 3, a BOOL at 2.0 leaves bits 1..7 of 2
    /// and byte 3, an INT at 2 ends on the word and leaves nothing.
    #[test]
    fn an_instance_db_pads_the_end_of_its_last_word() {
        /// One row: the STAT declaration's records, the value image, the
        /// members that must be laid out and the padding expected after them.
        struct Case {
            stat: &'static [u8],
            image: &'static [u8],
            members: &'static [(&'static str, usize, usize)],
            padding: &'static [(std::ops::Range<usize>, u8)],
        }
        let cases = [
            Case {
                stat: &[2, 4],
                image: &[0x00, 0x64, 0x2a, 0x00],
                members: &[("IN0", 0, 2), ("STAT1", 2, 1)],
                padding: &[(3..4, 0xff)],
            },
            Case {
                stat: &[1, 4],
                image: &[0x00, 0x64, 0x01, 0x00],
                members: &[("IN0", 0, 2), ("STAT1", 2, 0)],
                padding: &[(2..3, 0xfe), (3..4, 0xff)],
            },
            Case {
                stat: &[5, 4],
                image: &[0x00, 0x64, 0x00, 0xc8],
                members: &[("IN0", 0, 2), ("STAT1", 2, 2)],
                padding: &[],
            },
        ];
        for Case {
            stat,
            image,
            members,
            padding,
        } in cases
        {
            let records: Vec<u8> = [&[5, 1][..], stat].concat();
            let mut ssbpart = vec![0x0a, 1, 0, records.len() as u8, 0, 0, 0];
            ssbpart.extend_from_slice(&records);
            let contents = db_contents(&ssbpart, image);
            let laid_out: Vec<_> = contents
                .members
                .iter()
                .map(|member| (member.path.as_str(), member.byte, member.size))
                .collect();
            assert_eq!(laid_out, members, "{stat:?}");
            let unshown: Vec<_> = contents
                .unshown
                .iter()
                .filter(|unshown| unshown.kind == UnshownKind::Padding)
                .map(|unshown| (unshown.bytes.clone(), unshown.mask))
                .collect();
            assert_eq!(unshown, padding, "{stat:?}");
        }
    }

    #[test]
    fn starts_the_stat_area_after_a_trailing_output_bool() {
        // OUT ends with a BOOL at byte 2.0; STAT must not continue in 2.1.
        let ssb = [
            0x0a, 9, 0, 8, 0, 0, 0, //
            5, 2, // OUT0 INT
            1, 2, // OUT1 BOOL
            2, 4, // STAT2 BYTE
            1, 4, // STAT3 BOOL
        ];
        let mut image = [0u8; 6];
        image[..2].copy_from_slice(&[0x00, 0x64]);
        image[2] = 0x01;
        image[4] = 0x2a;
        image[5] = 0x01;
        assert_eq!(
            db_actual_values(&ssb, &image),
            [
                "OUT0 := 100;",
                "OUT1 := TRUE;",
                "STAT2 := B#16#2A;",
                "STAT3 := TRUE;",
            ]
        );
    }

    #[test]
    fn rounds_db_real_literals_to_step7_precision() {
        assert_eq!(format_real(30.078125), "3.007813e+01");
        assert_eq!(format_real(0.178), "1.780000e-01");
        assert_eq!(format_real(-0.7), "-7.000000e-01");
        assert_eq!(format_real(f32::NAN), "NAN");
    }

    /// STEP 7's seven digits of these singles compile to the neighbour
    /// (upload rebuilt in the mega import: DB1, DB13, DB314); the source
    /// literal reads back as the same bits, and a single the seven digits
    /// keep uses those.
    #[test]
    fn source_real_where_seven_digits_round_to_the_neighbour() {
        for (bits, step7, source) in [
            (0x404a_62c2_u32, "3.162278e+00", "3.1622777e+00"),
            (0xc19f_ffda, "-1.999993e+01", "-1.9999928e+01"),
            (0x41d8_0001, "2.700000e+01", "2.7000002e+01"),
            (0x41f0_a000, "3.007813e+01", "3.0078125e+01"),
            (0x3f33_3333, "7.000000e-01", "7.000000e-01"),
            (0x0080_0005, "1.175495e-38", "1.175495e-38"),
        ] {
            let value = f32::from_bits(bits);
            assert_eq!(format_real(value), step7, "{bits:08x}");
            assert_eq!(source_real(value).as_deref(), Some(source), "{bits:08x}");
        }
    }

    /// Oracle lden1205b/c: the singles a DB source writes; the others make
    /// their DB copied.
    #[test]
    fn real_values_only_a_copy_keeps() {
        for (bits, writable) in [
            (0x0000_0000_u32, true),
            (0x8000_0000, true),
            (0x0000_0020, false),
            (0x0000_0001, false),
            (0x0080_0000, false),
            (0x0080_0004, false),
            (0x0080_0005, true),
            (0x8080_0005, true),
            (0x0080_000c, true),
            (0x3f80_0000, true),
            (0x7f7f_fffd, true),
            (0x7f7f_fffe, false),
            (0x7f7f_ffff, false),
            (0x7f80_0000, false),
            (0x7fc0_0000, false),
        ] {
            assert_eq!(writable_real(f32::from_bits(bits)), writable, "{bits:08x}");
        }
    }

    /// Rows are `(SSBPART, data length, value count, first values)`.
    #[test]
    fn multi_instance_members_are_listed_under_their_instance_name() {
        let ton: &[u8] = &[
            0x0a, 0xcd, 0x03, 0x16, 0, 0, 0, 0x1b, 0x04, 0, 0x11, 0x04, 0x07, 0x01, 0x01, 0x0b,
            0x01, 0x01, 0x02, 0x0b, 0x02, 0x02, 0x04, 0x0b, 0x04, 0x0b, 0x04, 0x05, 0x04, 0,
        ];
        let nested: &[u8] = &[
            0x0a, 0xc3, 0x03, 0x1e, 0, 0, 0, 1, 1, 1, 1, 2, 1, 0x15, 0xc1, 0x03, 0x11, 4, 3, 1, 4,
            1, 4, 1, 4, 0x15, 0xc1, 0x03, 0x11, 4, 3, 1, 4, 1, 4, 1, 4, 0,
        ];
        let cases: &[(&[u8], usize, usize, &[&str])] = &[
            (
                ton,
                24,
                8,
                &[
                    "STAT0.IN := FALSE;",
                    "STAT0.PT := T#0MS;",
                    "STAT0.Q := FALSE;",
                    "STAT0.ET := T#0MS;",
                    "STAT0.STATE := B#16#0;",
                    "STAT0.STIME := T#0MS;",
                    "STAT0.ATIME := T#0MS;",
                ],
            ),
            (nested, 6, 9, &[]),
        ];
        for (ssbpart, data_len, count, first) in cases {
            let values = db_actual_values(ssbpart, &vec![0; *data_len]);
            assert_eq!(values.len(), *count);
            assert_eq!(&values[..first.len()], *first);
        }
    }
}
