//! Where an absolute DB address (`DB15.DBW 6`) lands among the members of
//! the DB, under the names the layer shows. The layout is the one
//! `sclbench_mc7::db_contents` gives the DB source; this only names its
//! members and tells which of them an access touches.

use super::super::core::{
    naming::{InstanceNames, RootName, rename_root},
    subblocks::{code_subblock, declaration_text},
};
use crate::project::db_names::name_declared;
use sclbench_mc7::{
    BlockKind, DataType, DbContents, DbMember, DbOrigin, InstanceBlock, TypeShape, Width,
    db_contents,
};
use sclbench_s7p::Block;
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet},
};

/// The members of one DB, every depth, where each starts and what it is.
#[derive(Debug, Clone)]
pub struct DbLayout {
    pub db: u16,
    /// The DB's symbol, under the layer's name for it.
    pub symbol: Option<String>,
    pub origin: DbOrigin,
    /// The DB's length in bytes: its value image.
    pub size: usize,
    /// Members in the order the layout gives them: a STRUCT or ARRAY after
    /// its members.
    pub members: Vec<Placed>,
}

/// One member of a DB, IN_OUT pointers included.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Placed {
    /// The path the name layer keys it by (`STAT3[2].STAT5`).
    pub positional: String,
    /// The path shown: declared or the layer's names.
    pub shown: String,
    pub byte: usize,
    /// For a BOOL.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bit: Option<u8>,
    /// Whole bytes; 0 for a BOOL.
    pub size: usize,
    #[serde(rename = "type")]
    pub ty: String,
    #[serde(skip)]
    kind: Kind,
}

/// What a member is to an access.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Bool,
    /// An elementary value, or one no load takes whole (STRING,
    /// DATE_AND_TIME, ANY): an access touches part of it.
    Value(DataType),
    /// A STRUCT, an ARRAY or a multi-instance: what it holds are members
    /// of their own.
    Container(Option<InstanceBlock>),
    /// The 6-byte pointer an instance DB holds for an IN_OUT composite.
    Pointer,
}

/// The bytes (and the bit of a `DBX`) an access reads or writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Access {
    pub width: Width,
    pub byte: usize,
    pub bit: u8,
}

impl Access {
    fn bytes(self) -> usize {
        match self.width {
            Width::Bit | Width::Byte => 1,
            Width::Word => 2,
            Width::Dword => 4,
        }
    }

    fn end(self) -> usize {
        self.byte + self.bytes()
    }
}

/// An access by address that is not inside its DB: the CPU stops on it
/// (or goes to OB121) and the cells it means are no members of the DB.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Overrun {
    pub db: u16,
    /// The DB's symbol, under the layer's name for it.
    pub symbol: Option<String>,
    pub byte: usize,
    pub bit: u8,
    /// `DBX`, `DBB`, `DBW` or `DBD`.
    pub area: &'static str,
    /// The DB's length in bytes.
    pub length: usize,
}

impl Overrun {
    /// `DB15.DBW 6`, `DB15.DBX 2.3`.
    pub fn address(&self) -> String {
        let bit = match self.area {
            "DBX" => format!(".{}", self.bit),
            _ => String::new(),
        };
        format!("DB{}.{} {}{bit}", self.db, self.area, self.byte)
    }
}

/// The accesses past a DB's end met while a block's text gets its member
/// comments, each once.
#[derive(Debug, Default)]
pub(in crate::project) struct Overruns(RefCell<BTreeSet<Overrun>>);

impl Overruns {
    pub(in crate::project) fn see(&self, layout: &DbLayout, access: Access) {
        if layout.locate(access) != Location::Outside {
            return;
        }
        self.0.borrow_mut().insert(Overrun {
            db: layout.db,
            symbol: layout.symbol.clone(),
            byte: access.byte,
            bit: access.bit,
            area: match access.width {
                Width::Bit => "DBX",
                Width::Byte => "DBB",
                Width::Word => "DBW",
                Width::Dword => "DBD",
            },
            length: layout.size,
        });
    }

    /// What was seen since the last take, by DB and address.
    pub(in crate::project) fn take(&self) -> Vec<Overrun> {
        std::mem::take(&mut *self.0.borrow_mut())
            .into_iter()
            .collect()
    }
}

/// Where an access lands. Nothing is guessed: an access that is not one
/// whole member says what it touches instead.
#[derive(Debug, Clone, PartialEq)]
pub enum Location<'a> {
    /// Exactly one member, of the access's width.
    Whole(&'a Placed),
    /// Inside one member larger than the access (a byte of an INT, of a
    /// STRING, of an IN_OUT pointer).
    PartOf(&'a Placed),
    /// Several members, or one and bytes no member takes; `within` is the
    /// innermost STRUCT or ARRAY holding the whole access.
    Spans {
        parts: Vec<&'a Placed>,
        padding: bool,
        within: Option<&'a Placed>,
    },
    /// Bytes or a bit no member takes.
    Padding { within: Option<&'a Placed> },
    /// At or past the end of the DB.
    Outside,
}

/// The multi-instance a member lies in, and the member inside it.
#[derive(Debug, Clone, PartialEq)]
pub struct InInstance<'a> {
    pub instance: &'a Placed,
    pub block: InstanceBlock,
    /// The member's path inside the instance, positional and shown.
    pub positional: String,
    pub shown: String,
}

/// How a layout's members are named.
pub(in crate::project) struct Naming<'a> {
    /// The DB's contents under the paths its declaration text gives, when
    /// they line up with the stored values.
    pub declared: Option<DbContents>,
    /// The layer's names of the DB's roots: its FB's or its own.
    pub roots: &'a [RootName],
    /// The layer's names of an FB's variables, for its multi-instances.
    pub fb_roots: &'a dyn Fn(u16) -> &'a [RootName],
}

impl DbLayout {
    /// DB `b` under the layer's names; `None` for a DB whose declaration
    /// list does not parse (nothing about its bytes is certain then).
    pub(in crate::project) fn of(
        b: &Block,
        texts: &BTreeMap<String, String>,
        instances: &InstanceNames,
        symbol: Option<String>,
    ) -> Option<Self> {
        let code = code_subblock(b)?;
        let header = Header {
            db: u16::try_from(b.number).ok()?,
            symbol,
            origin: sclbench_mc7::db_origin(&code.interface)?,
            size: code.code.len(),
        };
        let positional = db_contents(&code.interface, &code.code);
        let mut named = positional.clone();
        let declared =
            declaration_text(b).is_some_and(|text| name_declared(&mut named, &text, texts));
        let naming = Naming {
            declared: declared.then_some(named),
            roots: instances.of_db(b.number, &code.interface),
            fb_roots: &|fb| instances.of_fb(fb),
        };
        Self::laid_out(header, &positional, &naming)
    }

    /// The layout of `positional` (a DB's contents with positional paths)
    /// with the names `naming` gives.
    pub(in crate::project) fn laid_out(
        header: Header,
        positional: &DbContents,
        naming: &Naming<'_>,
    ) -> Option<Self> {
        if positional.members.is_empty() && positional.pointers.is_empty() {
            return None;
        }
        let instances = Instances::of(&positional.members);
        let mut members = Vec::with_capacity(positional.members.len());
        for (index, member) in positional.members.iter().enumerate() {
            let (shown, declared) = match &naming.declared {
                Some(named) => (named.members.get(index)?.path.clone(), true),
                None => (member.path.clone(), false),
            };
            members.push(Placed {
                shown: instances.rename(shown, &member.path, declared, naming),
                ..placed(member)
            });
        }
        for pointer in &positional.pointers {
            members.push(Placed {
                positional: pointer.path.clone(),
                shown: instances.rename(pointer.path.clone(), &pointer.path, false, naming),
                byte: pointer.byte,
                bit: None,
                size: 6,
                ty: "IN_OUT pointer".to_owned(),
                kind: Kind::Pointer,
            });
        }
        let end = members.iter().map(Placed::end).max().unwrap_or(0);
        Some(DbLayout {
            db: header.db,
            symbol: header.symbol,
            origin: header.origin,
            // a DB without its value image is as long as its members
            size: if header.size == 0 { end } else { header.size },
            members,
        })
    }
}

/// What a layout knows of its DB besides the members.
pub(in crate::project) struct Header {
    pub db: u16,
    pub symbol: Option<String>,
    pub origin: DbOrigin,
    pub size: usize,
}

/// A member with its positional path as both names, the shown one for
/// the caller to set.
fn placed(member: &DbMember) -> Placed {
    let kind = match member.ty {
        DataType::Bool => Kind::Bool,
        DataType::Struct | DataType::Array => Kind::Container(member.instance),
        ty => Kind::Value(ty),
    };
    let ty = match (member.instance, &member.shape) {
        (Some(block), _) => format!("{}{}", block.kind, block.number),
        (None, Some(shape)) => shape_text(shape),
        (None, None) => member.ty.declaration_name().to_owned(),
    };
    Placed {
        positional: member.path.clone(),
        shown: member.path.clone(),
        byte: member.byte,
        bit: (kind == Kind::Bool).then_some(member.bit),
        size: member.size,
        ty,
        kind,
    }
}

/// The multi-instances of FBs in a DB, outermost first: what lies in one
/// is named by that FB's variables.
pub(in crate::project) struct Instances {
    /// (positional path, path segments, FB number)
    found: Vec<InstanceRoot>,
}

struct InstanceRoot {
    path: String,
    depth: usize,
    fb: u16,
}

impl Instances {
    pub(in crate::project) fn of(members: &[DbMember]) -> Self {
        let mut found = members
            .iter()
            .filter_map(|m| match m.instance {
                Some(InstanceBlock {
                    kind: BlockKind::Fb,
                    number,
                }) => Some(InstanceRoot {
                    path: m.path.clone(),
                    depth: m.path.split('.').count(),
                    fb: number,
                }),
                _ => None,
            })
            .collect::<Vec<_>>();
        found.sort_by_key(|root| root.depth);
        Instances { found }
    }

    /// `shown` (the path of the member at `positional`) with the DB's
    /// roots renamed, then below each multi-instance its FB's variables.
    fn rename(
        &self,
        shown: String,
        positional: &str,
        declared: bool,
        naming: &Naming<'_>,
    ) -> String {
        self.renamed(shown, positional, declared, naming.roots, naming.fb_roots)
    }

    /// [`Self::rename`] with the DB's `roots` and each FB's `fb_roots`.
    pub(in crate::project) fn renamed<'r>(
        &self,
        mut shown: String,
        positional: &str,
        declared: bool,
        roots: &[RootName],
        fb_roots: &dyn Fn(u16) -> &'r [RootName],
    ) -> String {
        rename_root(&mut shown, roots, declared);
        for root in &self.found {
            let inside = positional
                .strip_prefix(root.path.as_str())
                .is_some_and(|rest| rest.starts_with('.'));
            let roots = fb_roots(root.fb);
            if !inside || roots.is_empty() {
                continue;
            }
            let segments = shown.split('.').collect::<Vec<_>>();
            if segments.len() <= root.depth {
                continue;
            }
            let (head, tail) = segments.split_at(root.depth);
            let mut tail = tail.join(".");
            rename_root(&mut tail, roots, declared);
            shown = format!("{}.{tail}", head.join("."));
        }
        shown
    }
}

impl Placed {
    fn end(&self) -> usize {
        self.byte + self.size.max(1)
    }

    fn is_container(&self) -> bool {
        matches!(self.kind, Kind::Container(_))
    }

    /// Whether the member takes any of the access's bytes; a BOOL is
    /// touched by a `DBX` only at its own bit.
    fn touches(&self, access: Access) -> bool {
        match (self.kind, access.width) {
            (Kind::Bool, Width::Bit) => self.byte == access.byte && self.bit == Some(access.bit),
            _ => self.byte < access.end() && access.byte < self.end(),
        }
    }

    fn holds(&self, access: Access) -> bool {
        self.kind != Kind::Bool && self.byte <= access.byte && access.end() <= self.end()
    }

    fn is_whole(&self, access: Access) -> bool {
        match self.kind {
            Kind::Bool => access.width == Width::Bit,
            Kind::Value(ty) => self.byte == access.byte && value_width(ty) == Some(access.width),
            Kind::Container(_) | Kind::Pointer => false,
        }
    }
}

/// The width one load reads a scalar with. Block numbers, timers and
/// counters are words too: an FB passes its BLOCK_DB parameter on with
/// `L DIW n`, as it does an INT.
fn value_width(ty: DataType) -> Option<Width> {
    match ty {
        DataType::BlockFb
        | DataType::BlockFc
        | DataType::BlockDb
        | DataType::BlockSdb
        | DataType::Counter
        | DataType::Timer => Some(Width::Word),
        ty => ty.load_width(),
    }
}

impl Placed {
    /// Which bit of this member a `DBX` inside it is: the bit number of the
    /// value for a 1, 2 or 4 byte number (big-endian: the first byte holds the
    /// highest bits), else the byte and bit counted from the member's start.
    fn bit_of(&self, access: Access) -> String {
        let offset = access.byte - self.byte;
        match self.kind {
            Kind::Value(_) if matches!(self.size, 1 | 2 | 4) => {
                format!(
                    "bit {}",
                    (self.size - 1 - offset) * 8 + usize::from(access.bit)
                )
            }
            _ => format!("byte {offset} bit {}", access.bit),
        }
    }
}

impl DbLayout {
    pub fn locate(&self, access: Access) -> Location<'_> {
        if access.end() > self.size {
            return Location::Outside;
        }
        let parts = self
            .members
            .iter()
            .filter(|m| !m.is_container() && m.touches(access))
            .collect::<Vec<_>>();
        let padding = (access.byte..access.end()).any(|byte| {
            let one = Access {
                width: Width::Byte,
                byte,
                bit: 0,
            };
            !parts.iter().any(|part| part.touches(one))
        });
        let within = self.innermost(access);
        match parts.as_slice() {
            [] => Location::Padding { within },
            [one] if !padding && one.is_whole(access) => Location::Whole(one),
            [one] if one.holds(access) => Location::PartOf(one),
            _ => Location::Spans {
                parts,
                padding,
                within,
            },
        }
    }

    /// The innermost STRUCT or ARRAY that holds the whole access.
    fn innermost(&self, access: Access) -> Option<&Placed> {
        self.members
            .iter()
            .filter(|m| m.is_container() && m.size > 0 && m.holds(access))
            .min_by_key(|m| (m.size, std::cmp::Reverse(m.positional.split('.').count())))
    }

    /// The innermost multi-instance of an FB or SFB that `member` lies in.
    pub fn instance_of(&self, member: &Placed) -> Option<InInstance<'_>> {
        let instance = self
            .members
            .iter()
            .filter(|m| {
                member
                    .positional
                    .strip_prefix(m.positional.as_str())
                    .is_some_and(|rest| rest.starts_with('.'))
            })
            .filter_map(|m| match m.kind {
                Kind::Container(Some(block)) => Some((m, block)),
                _ => None,
            })
            .max_by_key(|(m, _)| m.positional.split('.').count())?;
        let (instance, block) = instance;
        let depth = instance.positional.split('.').count();
        let tail = |path: &str| path.split('.').skip(depth).collect::<Vec<_>>().join(".");
        Some(InInstance {
            instance,
            block,
            positional: tail(&member.positional),
            shown: tail(&member.shown),
        })
    }

    /// The variable at the top of the DB that is the `index`-th in the
    /// order they lie in (the order they are declared in): `None` when the
    /// DB does not hold `count` of them, as the declarations compared do.
    pub fn top_level(&self, index: usize, count: usize) -> Option<&Placed> {
        let mut top: Vec<&Placed> = (self.members.iter())
            .filter(|m| !m.positional.contains(['.', '[']))
            .collect();
        top.sort_by_key(|m| (m.byte, m.bit));
        (top.len() == count)
            .then(|| top.get(index).copied())
            .flatten()
    }

    /// The multi-instance of `block` starting at `byte`: what an FB
    /// called with this DB in DI and AR2 pointing there runs with.
    pub fn instance_at(&self, byte: usize, block: InstanceBlock) -> Option<&Placed> {
        self.members
            .iter()
            .find(|m| m.byte == byte && m.kind == Kind::Container(Some(block)))
    }

    /// The DB as the STL shows it: `"Sym"` or `DB15`.
    pub fn db_name(&self) -> String {
        match &self.symbol {
            Some(symbol) => sclbench_mc7::symbol_reference(symbol),
            None => format!("DB{}", self.db),
        }
    }

    /// Member `path` of the DB: `"Sym".path` or `DB15.path`.
    pub fn display(&self, path: &str) -> String {
        match &self.symbol {
            Some(symbol) => sclbench_mc7::symbolic_db_path(symbol, path),
            None => format!("DB{}.{path}", self.db),
        }
    }

    /// The comment for the access itself: `comment`, and for one bit of a
    /// larger member which bit it is. `DBX 102.0` of a WORD at 102 is bit 8
    /// of it (the high byte comes first), which `part of DB22.STAT4` leaves
    /// to be worked out, and read as bit 0 it is wrong.
    pub fn comment_at(&self, access: Access) -> String {
        let location = self.locate(access);
        match (&location, access.width) {
            (Location::PartOf(member), Width::Bit) => {
                format!(
                    "{} of {}",
                    member.bit_of(access),
                    self.display(&member.shown)
                )
            }
            _ => self.comment(&location),
        }
    }

    /// What an STL comment says of `location`: the member, or why the
    /// access is not one.
    pub fn comment(&self, location: &Location<'_>) -> String {
        const LISTED: usize = 3;
        match location {
            Location::Whole(member) => self.display(&member.shown),
            Location::PartOf(member) => format!("part of {}", self.display(&member.shown)),
            Location::Spans { parts, padding, .. } => {
                let mut shown = parts
                    .iter()
                    .take(LISTED)
                    .map(|part| self.display(&part.shown))
                    .collect::<Vec<_>>();
                if parts.len() > LISTED {
                    shown.push(format!("{} more", parts.len() - LISTED));
                }
                if *padding {
                    shown.push("padding".to_owned());
                }
                format!("spans {}", shown.join(", "))
            }
            Location::Padding { within } => match within {
                Some(member) => format!("padding in {}", self.display(&member.shown)),
                None => format!("padding in {}", self.db_name()),
            },
            Location::Outside => {
                format!("past the end of {} ({} bytes)", self.db_name(), self.size)
            }
        }
    }
}

/// `INT`, `STRING[20]`, `STRUCT`, `ARRAY[1..4] OF STRUCT`.
pub(in crate::project) fn shape_text(shape: &TypeShape) -> String {
    match shape {
        TypeShape::Scalar(ty) => ty.declaration_name().to_owned(),
        TypeShape::String { capacity } => format!("STRING[{capacity}]"),
        TypeShape::Struct(_) => "STRUCT".to_owned(),
        TypeShape::Array { bounds, element } => {
            let bounds = bounds
                .iter()
                .map(|b| format!("{}..{}", b.lower, b.upper))
                .collect::<Vec<_>>();
            format!("ARRAY[{}] OF {}", bounds.join(", "), shape_text(element))
        }
    }
}

#[cfg(test)]
pub(in crate::project) mod tests {
    use super::*;

    /// A synthetic SSBPART: the header of `origin` (`05` global, `0a lo hi`
    /// an instance of an FB), then `list`.
    fn ssbpart(origin: &[u8], list: &[u8]) -> Vec<u8> {
        let mut bytes = origin.to_vec();
        bytes.resize(3, 0);
        bytes.extend_from_slice(&u16::try_from(list.len()).unwrap().to_le_bytes());
        bytes.extend_from_slice(&[0, 0]);
        bytes.extend_from_slice(list);
        bytes
    }

    /// DB 15 laid out from `list` of `origin`, `size` bytes of zeros.
    pub(in crate::project) fn layout(
        origin: &[u8],
        list: &[u8],
        size: usize,
        naming: &Naming<'_>,
    ) -> DbLayout {
        let ssbpart = ssbpart(origin, list);
        let header = Header {
            db: 15,
            symbol: None,
            origin: sclbench_mc7::db_origin(&ssbpart).unwrap(),
            size,
        };
        DbLayout::laid_out(header, &db_contents(&ssbpart, &vec![0; size]), naming).unwrap()
    }

    fn no_roots<'a>(_: u16) -> &'a [RootName] {
        &[]
    }

    pub(in crate::project) fn unnamed<'a>() -> Naming<'a> {
        Naming {
            declared: None,
            roots: &[],
            fb_roots: &no_roots,
        }
    }

    /// Global DB 15: BOOL, BOOL, INT, ARRAY [1..2] OF STRUCT (INT, BOOL),
    /// ARRAY [0..3] OF BYTE, STRING [4], REAL: 26 bytes.
    const GLOBAL: [u8; 37] = [
        0x11, 4, 7, // the DB's STRUCT, seven members
        1, 4, 1, 4, 5, 4, // BOOL 0.0, BOOL 0.1, INT 2
        0x10, 4, 1, 1, 0, 2, 0, 0x11, 4, 2, 5, 4, 1, 4, // ARRAY [1..2] OF STRUCT at 4
        0x10, 4, 1, 0, 0, 3, 0, 2, 4, // ARRAY [0..3] OF BYTE at 12
        0x13, 4, 4, // STRING [4] at 16
        8, 4, // REAL at 22
    ];

    fn at(width: Width, byte: usize, bit: u8) -> Access {
        Access { width, byte, bit }
    }

    fn root(positional: &str, name: &str) -> RootName {
        RootName {
            positional: positional.into(),
            declared: positional.into(),
            name: name.into(),
        }
    }

    #[test]
    fn only_an_access_past_the_end_is_an_overrun_listed_once() {
        use Width::{Bit, Byte, Dword, Word};
        let layout = layout(&[5], &GLOBAL, 26, &unnamed());
        // (access, the address listed)
        let cases = [
            (at(Bit, 25, 7), None),
            (at(Byte, 25, 0), None),
            (at(Word, 24, 0), None),
            (at(Dword, 22, 0), None),
            (at(Byte, 1, 0), None), // padding is inside
            (at(Bit, 26, 3), Some("DB15.DBX 26.3")),
            (at(Byte, 26, 0), Some("DB15.DBB 26")),
            (at(Word, 25, 0), Some("DB15.DBW 25")), // the second byte is out
            (at(Dword, 24, 0), Some("DB15.DBD 24")),
            (at(Word, 90, 0), Some("DB15.DBW 90")),
        ];
        let overruns = Overruns::default();
        for (access, want) in cases {
            overruns.see(&layout, access);
            overruns.see(&layout, access);
            let got: Vec<String> = overruns.take().iter().map(Overrun::address).collect();
            assert_eq!(got, Vec::from_iter(want), "{access:?}");
        }
    }

    #[test]
    fn an_access_is_one_member_part_of_one_or_says_what_it_spans() {
        use Width::{Bit, Byte, Dword, Word};
        let roots = [root("STAT3", "rows"), root("STAT3.STAT4", "speed")];
        let naming = Naming {
            roots: &roots,
            ..unnamed()
        };
        let layout = layout(&[5], &GLOBAL, 26, &naming);
        // (access, the comment STL shows)
        let cases = [
            (at(Bit, 0, 1), "DB15.STAT1"),
            (at(Bit, 0, 5), "padding in DB15"),
            (at(Byte, 0, 0), "spans DB15.STAT0, DB15.STAT1"),
            (at(Word, 0, 0), "spans DB15.STAT0, DB15.STAT1, padding"),
            (at(Byte, 1, 0), "padding in DB15"),
            (at(Word, 2, 0), "DB15.STAT2"),
            (at(Byte, 3, 0), "part of DB15.STAT2"),
            (at(Bit, 2, 0), "bit 8 of DB15.STAT2"),
            (at(Bit, 3, 1), "bit 1 of DB15.STAT2"),
            (at(Word, 8, 0), "DB15.rows[2].speed"),
            (at(Bit, 6, 0), "DB15.rows[1].STAT5"),
            (at(Byte, 7, 0), "padding in DB15.rows[1]"),
            (
                at(Dword, 4, 0),
                "spans DB15.rows[1].speed, DB15.rows[1].STAT5, padding",
            ),
            (at(Byte, 13, 0), "DB15.STAT6[1]"),
            (at(Bit, 13, 2), "bit 2 of DB15.STAT6[1]"),
            (at(Word, 13, 0), "spans DB15.STAT6[1], DB15.STAT6[2]"),
            (at(Dword, 2, 0), "spans DB15.STAT2, DB15.rows[1].speed"),
            (at(Word, 16, 0), "part of DB15.STAT7"),
            (at(Dword, 22, 0), "DB15.STAT8"),
            (at(Word, 22, 0), "part of DB15.STAT8"),
            (at(Dword, 24, 0), "past the end of DB15 (26 bytes)"),
            (at(Byte, 26, 0), "past the end of DB15 (26 bytes)"),
        ];
        for (access, comment) in cases {
            assert_eq!(layout.comment_at(access), comment, "{access:?}");
        }
        // a DBD over the INT and the next ARRAY is held by no member
        let spans = layout.locate(at(Dword, 2, 0));
        assert!(
            matches!(spans, Location::Spans { within: None, .. }),
            "{spans:?}"
        );
        let inside = layout.locate(at(Word, 13, 0));
        let within = match inside {
            Location::Spans { within, .. } => within.map(|m| m.positional.as_str()),
            _ => None,
        };
        assert_eq!(within, Some("STAT6"));
    }

    /// Instance DB 15 of FB 1: an IN_OUT STRING (a pointer in the DB), a
    /// multi-instance of FB 7 (BOOL IN, INT static) at 6, an INT at 10.
    #[test]
    fn a_member_of_a_multi_instance_is_named_by_its_fb() {
        use Width::{Bit, Byte, Word};
        let list = [0x13, 3, 8, 0x15, 7, 0, 0x11, 4, 2, 1, 1, 5, 4, 5, 4];
        let roots = [root("STAT1", "drive")];
        let inner = [root("IN0", "run"), root("STAT1", "count")];
        let fb_roots = |fb: u16| match fb {
            7 => &inner[..],
            _ => &[],
        };
        let naming = Naming {
            declared: None,
            roots: &roots,
            fb_roots: &fb_roots,
        };
        let layout = layout(&[0x0a, 1, 0], &list, 12, &naming);
        let cases = [
            (at(Bit, 6, 0), "DB15.drive.run"),
            (at(Word, 8, 0), "DB15.drive.count"),
            (at(Word, 2, 0), "part of DB15.IO0"),
            (at(Byte, 7, 0), "padding in DB15.drive"),
            (at(Word, 10, 0), "DB15.STAT4"),
            (at(Word, 12, 0), "past the end of DB15 (12 bytes)"),
        ];
        for (access, comment) in cases {
            assert_eq!(layout.comment_at(access), comment, "{access:?}");
        }
        let Location::Whole(member) = layout.locate(at(Bit, 6, 0)) else {
            panic!("DBX 6.0 is the BOOL IN of the instance");
        };
        // the source of the instance DB names its values the same way
        let ssbpart = ssbpart(&[0x0a, 1, 0], &list);
        let positional = db_contents(&ssbpart, &[0; 12]);
        let values = super::super::db_source::renamed_values(
            &positional,
            positional.clone(),
            false,
            &roots,
            &fb_roots,
        );
        let paths: Vec<&str> = values.iter().map(|v| v.path.as_str()).collect();
        assert_eq!(paths, ["drive.run", "drive.count", "STAT4"]);
        let found = layout.instance_of(member).expect("inside the instance");
        let fb7 = InstanceBlock {
            kind: BlockKind::Fb,
            number: 7,
        };
        assert_eq!(
            (found.block, found.positional.as_str(), found.shown.as_str()),
            (fb7, "IN0", "run")
        );
        assert_eq!(found.instance.positional, "STAT1");
        assert_eq!(found.instance.ty, "FB7");
        assert!(layout.instance_of(&layout.members[3]).is_none());
    }

    /// Instance DB 15 of FB 1: IN BLOCK_DB, IN TIMER, an INT static.
    #[test]
    fn a_block_number_or_timer_is_one_word() {
        use Width::{Byte, Word};
        let layout = layout(&[0x0a, 1, 0], &[0x19, 1, 0x1d, 1, 5, 4], 6, &unnamed());
        let cases = [
            (at(Word, 0, 0), "DB15.IN0"),
            (at(Byte, 1, 0), "part of DB15.IN0"),
            (at(Word, 2, 0), "DB15.IN1"),
            (at(Word, 4, 0), "DB15.STAT2"),
        ];
        for (access, comment) in cases {
            assert_eq!(layout.comment_at(access), comment, "{access:?}");
        }
    }

    #[test]
    fn a_symbol_names_the_db() {
        let mut layout = layout(&[5], &GLOBAL, 26, &unnamed());
        layout.symbol = Some("Recipe".into());
        let location = layout.locate(at(Width::Word, 2, 0));
        assert_eq!(layout.comment(&location), "\"Recipe\".STAT2");
        let location = layout.locate(at(Width::Word, 30, 0));
        assert_eq!(
            layout.comment(&location),
            "past the end of \"Recipe\" (26 bytes)"
        );
    }
}
