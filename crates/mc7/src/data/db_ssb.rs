//! The declaration list of a DB's SSBPART: a header, then one record per
//! declaration, each starting with a type byte and a section byte whose low
//! three bits are the parameter area.

use crate::ordinal::{InstanceStamps, Ordinal};
use crate::{
    instr::BlockKind,
    interface::{Bounds, DataType, InstanceBlock, InstanceCount, Section},
    sfb::sfb_member_names,
};

/// What a DB was made from, as the first SSBPART bytes say.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DbOrigin {
    /// `05`: a global DB, one STRUCT root.
    Global,
    /// `0a lo hi`: an instance DB of FB `lo hi`; its roots are the FB's
    /// declarations, each with its parameter area.
    Fb(u16),
    /// `0b n`: the instance DB of SFB `n`; its roots are the SFB's members.
    Sfb(u16),
    /// `0c lo hi`: a global DB declared from UDT `lo hi`; its records are a
    /// global DB's (one STRUCT root). Evidence: the PLCSIM upload of
    /// testproj/mega, DB40 = UDT41 `0c 29 00`, DB41 a STRUCT `05`.
    Udt(u16),
}

impl DbOrigin {
    /// A DB whose declaration list is one STRUCT of its own members: a
    /// global DB, declared as a STRUCT or from a UDT.
    pub fn is_global(self) -> bool {
        matches!(self, DbOrigin::Global | DbOrigin::Udt(_))
    }
}

/// The origin of the DB whose SSBPART is given, `None` for an unknown header.
pub fn db_origin(ssbpart: &[u8]) -> Option<DbOrigin> {
    Some(match ssbpart {
        [5, ..] => DbOrigin::Global,
        [0x0a, lo, hi, ..] => DbOrigin::Fb(u16::from_le_bytes([*lo, *hi])),
        [0x0c, lo, hi, ..] => DbOrigin::Udt(u16::from_le_bytes([*lo, *hi])),
        [0x0b, number, ..] => DbOrigin::Sfb((*number).into()),
        _ => return None,
    })
}

pub(crate) struct DbEntry {
    /// The path segment: `STAT3`, `IN0`, an SFB member's name; `None` for a
    /// DB root, an array element and an instance's STRUCT.
    pub name: Option<String>,
    pub section: Section,
    pub shape: DbShape,
    /// The FB or SFB a multi-instance's STRUCT is an instance of, when the
    /// record names it (not in the bare `15 sec 11` form).
    pub instance: Option<InstanceBlock>,
}

pub(crate) enum DbShape {
    Scalar(DataType),
    String {
        capacity: u8,
    },
    /// An IN_OUT STRUCT, ARRAY, STRING or DATE_AND_TIME of an instance DB:
    /// the DB holds a pointer to the actual parameter, not the value.
    Pointer,
    Struct(Vec<DbEntry>),
    Array {
        bounds: Vec<Bounds>,
        element: Box<DbEntry>,
    },
}

/// The roots of the DB's declaration list, `None` when the list does not
/// parse or names a system block whose interface is not known.
pub(crate) fn parse_db_entries(ssbpart: &[u8]) -> Option<Vec<DbEntry>> {
    parse_db_entries_with(ssbpart, None)
}

/// [`parse_db_entries`] with the project's FB stamps, which decide whether a
/// nested instance's members restart their numbering.
pub(crate) fn parse_db_entries_with(
    ssbpart: &[u8],
    stamps: Option<&InstanceStamps>,
) -> Option<Vec<DbEntry>> {
    let kind = db_origin(ssbpart)?;
    let length = u16::from_le_bytes([*ssbpart.get(3)?, *ssbpart.get(4)?]);
    let end = (7 + usize::from(length)).min(ssbpart.len());
    let parse = |instance_count| {
        SsbParser {
            bytes: ssbpart,
            cursor: 7,
            end,
            kind,
            instance_count,
            ordinal: Ordinal::default(),
            stamps,
            containers: Vec::new(),
        }
        .roots()
    };
    parse(InstanceCount::NestedTwice)
        .filter(|parsed| parsed.exact)
        .or_else(|| parse(InstanceCount::Direct))
        .map(|parsed| parsed.roots)
}

struct ParsedRoots {
    roots: Vec<DbEntry>,
    /// The last entry ended exactly at the list length.
    exact: bool,
}

/// How an entry is named in its parent.
#[derive(Clone, Copy)]
enum Naming {
    /// A DB root, an array element or an instance's STRUCT.
    Unnamed,
    /// `STAT3`, `IN0`: the parameter area and the declaration ordinal.
    Positional,
    /// A member of an SFB instance: its interface name. It still takes its
    /// ordinal (the member after a 10-member RDREC instance at `STAT38`
    /// prints as `STAT49`).
    Interface(&'static str),
}

impl Naming {
    fn member(names: Option<&'static [&'static str]>, index: usize) -> Self {
        names
            .and_then(|names| names.get(index))
            .map_or(Self::Positional, |name| Self::Interface(name))
    }
}

/// Where the STRUCT of a multi-instance starts after its type and section bytes.
#[derive(Clone, Copy, PartialEq, Eq)]
enum InstanceForm {
    /// `15 sec 11 …`
    Bare,
    /// `15 sec lo hi 11 …`
    Numbered,
    /// `15 lo hi 11 sec …` in instance DBs: the byte read as the section is
    /// the low byte of the block number, so the section is the STRUCT's.
    NumberFirst,
}

impl InstanceForm {
    fn struct_offset(self) -> usize {
        match self {
            Self::Bare => 0,
            Self::Numbered => 2,
            Self::NumberFirst => 1,
        }
    }

    /// The block number of the instance, `cursor` just past the type and
    /// section bytes.
    fn number(self, bytes: &[u8], cursor: usize) -> Option<u16> {
        let at = match self {
            Self::Bare => return None,
            Self::Numbered => cursor,
            Self::NumberFirst => cursor - 1,
        };
        Some(u16::from_le_bytes([*bytes.get(at)?, *bytes.get(at + 1)?]))
    }
}

struct SsbParser<'a> {
    stamps: Option<&'a InstanceStamps>,
    /// The FB numbers of the instances being read, innermost last.
    containers: Vec<Option<u16>>,
    bytes: &'a [u8],
    cursor: usize,
    end: usize,
    kind: DbOrigin,
    instance_count: InstanceCount,
    ordinal: Ordinal,
}

impl SsbParser<'_> {
    fn roots(mut self) -> Option<ParsedRoots> {
        let names = match self.kind {
            DbOrigin::Sfb(sfb) => Some(sfb_member_names(sfb)?),
            DbOrigin::Global | DbOrigin::Udt(_) | DbOrigin::Fb(_) => None,
        };
        let mut roots = Vec::new();
        while self.cursor < self.end {
            let naming = match self.kind {
                DbOrigin::Global | DbOrigin::Udt(_) if roots.is_empty() => Naming::Unnamed,
                _ => Naming::member(names, roots.len()),
            };
            roots.push(self.entry(naming)?);
        }
        Some(ParsedRoots {
            roots,
            exact: self.cursor == self.end,
        })
    }

    /// The type and section bytes of the next record.
    fn header(&mut self) -> Option<(DataType, u8)> {
        let (&code, &section) = (
            self.bytes.get(self.cursor)?,
            self.bytes.get(self.cursor + 1)?,
        );
        if self.cursor + 2 > self.end {
            return None;
        }
        self.cursor += 2;
        Some((DataType::from_code(code), section))
    }

    fn entry(&mut self, naming: Naming) -> Option<DbEntry> {
        let (ty, section) = self.header()?;
        let instance = match ty {
            DataType::PointerStruct | DataType::FbInstance => self.instance_form(),
            _ => None,
        };
        let section = match instance {
            Some(InstanceForm::NumberFirst) => *self.bytes.get(self.cursor + 2)?,
            _ => section,
        };
        let section = Section::from_code(section & 7);
        let block = instance.and_then(|form| {
            Some(InstanceBlock {
                kind: match ty {
                    DataType::FbInstance => BlockKind::Sfb,
                    _ => BlockKind::Fb,
                },
                number: form.number(self.bytes, self.cursor)?,
            })
        });
        let name = self.name(naming, section);
        let shape = match (instance, ty) {
            (Some(form), ty) => self.instance(form, ty)?,
            (None, DataType::Struct) => self.structure(section, None)?,
            (None, DataType::Array) => self.array(section)?,
            (None, ty) => self.scalar(ty, section)?,
        };
        Some(DbEntry {
            name,
            section,
            shape,
            instance: block,
        })
    }

    fn instance_form(&self) -> Option<InstanceForm> {
        let at = |offset| self.bytes.get(self.cursor + offset) == Some(&0x11);
        if at(0) {
            Some(InstanceForm::Bare)
        } else if at(2) {
            Some(InstanceForm::Numbered)
        } else if matches!(self.kind, DbOrigin::Fb(_)) && at(1) {
            Some(InstanceForm::NumberFirst)
        } else {
            None
        }
    }

    fn name(&mut self, naming: Naming, section: Section) -> Option<String> {
        let name = match naming {
            Naming::Unnamed => return None,
            Naming::Interface(name) => name.to_string(),
            Naming::Positional => {
                let prefix = match (self.kind, section) {
                    (DbOrigin::Fb(_), Section::In) => "IN",
                    (DbOrigin::Fb(_), Section::Out) => "OUT",
                    (DbOrigin::Fb(_), Section::InOut) => "IO",
                    (DbOrigin::Fb(_), Section::Temp) => "TEMP",
                    _ => "STAT",
                };
                format!("{prefix}{}", self.ordinal.shown())
            }
        };
        self.ordinal.take();
        Some(name)
    }

    fn passed_by_pointer(&self, section: Section) -> bool {
        matches!(self.kind, DbOrigin::Fb(_)) && section == Section::InOut
    }

    /// Whether an instance of FB `number` counts its members from 0. Only an
    /// instance inside another FB instance can go on counting.
    fn restarts(&self, ty: DataType, number: Option<u16>) -> bool {
        let (Some(stamps), Some(Some(container)), Some(inner), DataType::PointerStruct) =
            (self.stamps, self.containers.last(), number, ty)
        else {
            return true;
        };
        stamps.restarts(*container, inner)
    }

    /// A multi-instance: the instance's STRUCT, whose members take the
    /// interface names of the SFB the record names.
    fn instance(&mut self, form: InstanceForm, ty: DataType) -> Option<DbShape> {
        let names = match ty {
            DataType::FbInstance => form
                .number(self.bytes, self.cursor)
                .and_then(sfb_member_names),
            _ => None,
        };
        let number = form.number(self.bytes, self.cursor);
        self.cursor += form.struct_offset();
        let restart = self.restarts(ty, number);
        let outer = restart.then(|| self.ordinal.enter_instance());
        self.containers.push(number);
        let shape = self
            .header()
            .and_then(|(_, section)| self.structure(Section::from_code(section & 7), names));
        self.containers.pop();
        if let Some(outer) = outer {
            self.ordinal.leave_instance(outer);
        }
        shape
    }

    /// A STRUCT's member count is one byte; 0xFF escapes to a little-endian
    /// word for 255 members and more. Evidence: three global DBs whose member
    /// lists (`ff 34 02`, `ff 35 02`, `ff dd 05`: 564, 565, 1501 one-pair
    /// members) end exactly at the list length.
    fn struct_member_count(&mut self) -> Option<usize> {
        let count = *self.bytes.get(self.cursor)?;
        self.cursor += 1;
        if count != 0xff {
            return Some(count.into());
        }
        let word = u16::from_le_bytes([
            *self.bytes.get(self.cursor)?,
            *self.bytes.get(self.cursor + 1)?,
        ]);
        self.cursor += 2;
        Some(word.into())
    }

    fn structure(
        &mut self,
        section: Section,
        names: Option<&'static [&'static str]>,
    ) -> Option<DbShape> {
        let count = self.struct_member_count()?;
        let mut members = Vec::with_capacity(count);
        let mut counted = 0;
        while counted < count {
            counted += self.member_weight();
            members.push(self.entry(Naming::member(names, members.len()))?);
        }
        if counted != count {
            return None;
        }
        Some(if self.passed_by_pointer(section) {
            DbShape::Pointer
        } else {
            DbShape::Struct(members)
        })
    }

    /// What the next member adds to its STRUCT's member count.
    fn member_weight(&self) -> usize {
        let code = self
            .bytes
            .get(self.cursor)
            .copied()
            .map(DataType::from_code);
        match (code, self.instance_count) {
            (Some(DataType::PointerStruct | DataType::FbInstance), InstanceCount::NestedTwice) => 2,
            _ => 1,
        }
    }

    fn array(&mut self, section: Section) -> Option<DbShape> {
        let dimensions = *self.bytes.get(self.cursor)?;
        self.cursor += 1;
        let bytes = self.bytes;
        let word = |at: usize| i16::from_le_bytes([bytes[at], bytes[at + 1]]);
        let mut bounds = Vec::with_capacity(dimensions.into());
        for _ in 0..dimensions {
            // `end` never passes the slice, so the four bytes are there.
            if self.cursor + 4 > self.end {
                return None;
            }
            bounds.push(Bounds {
                lower: word(self.cursor),
                upper: word(self.cursor + 2),
            });
            self.cursor += 4;
        }
        let element = self.entry(Naming::Unnamed)?;
        Some(if self.passed_by_pointer(section) {
            DbShape::Pointer
        } else {
            DbShape::Array {
                bounds,
                element: Box::new(element),
            }
        })
    }

    fn scalar(&mut self, ty: DataType, section: Section) -> Option<DbShape> {
        if ty == DataType::String {
            let capacity = *self.bytes.get(self.cursor)?;
            self.cursor += 1;
            return Some(if self.passed_by_pointer(section) {
                DbShape::Pointer
            } else {
                DbShape::String { capacity }
            });
        }
        Some(match ty {
            DataType::DateAndTime if self.passed_by_pointer(section) => DbShape::Pointer,
            DataType::InOutPointer => DbShape::Pointer,
            ty => DbShape::Scalar(ty),
        })
    }
}

#[cfg(test)]
mod origin_tests {
    use super::*;

    /// Synthetic headers: the FB number is a little-endian word.
    #[test]
    fn origin_from_header() {
        assert_eq!(db_origin(&[5, 0, 0]), Some(DbOrigin::Global));
        assert_eq!(db_origin(&[0x0a, 0x2c, 0x01, 0]), Some(DbOrigin::Fb(300)));
        assert_eq!(db_origin(&[0x0b, 12, 0]), Some(DbOrigin::Sfb(12)));
        assert_eq!(
            db_origin(&[0x0c, 0x29, 0, 0x0d, 0]),
            Some(DbOrigin::Udt(41))
        );
        assert_eq!(db_origin(&[0x0c, 0x29]), None);
        assert_eq!(db_origin(&[0x0b]), None);
        assert_eq!(db_origin(&[9, 0, 0]), None);
    }
}

#[cfg(test)]
mod layout_tests {
    use crate::{BlockKind, PointerSlot, db_contents, interface::InstanceBlock};

    /// Synthetic instance DB of FB 1: an IN_OUT STRING[8] (a pointer in the
    /// DB), a multi-instance of FB 7 (BOOL IN, INT static) and an INT
    /// static.
    #[test]
    fn a_multi_instance_names_its_block_and_an_in_out_pointer_its_bytes() {
        let list = [0x13, 3, 8, 0x15, 7, 0, 0x11, 4, 2, 1, 1, 5, 4, 5, 4];
        let mut ssbpart = vec![0x0a, 1, 0, list.len() as u8, 0, 0, 0];
        ssbpart.extend_from_slice(&list);
        let contents = db_contents(&ssbpart, &[0; 12]);
        let fb7 = InstanceBlock {
            kind: BlockKind::Fb,
            number: 7,
        };
        // (path, byte, size, instance)
        let members = contents
            .members
            .iter()
            .map(|m| (m.path.as_str(), m.byte, m.size, m.instance))
            .collect::<Vec<_>>();
        assert_eq!(
            members,
            [
                ("STAT1.IN0", 6, 0, None),
                ("STAT1.STAT1", 8, 2, None),
                ("STAT1", 6, 4, Some(fb7)),
                ("STAT4", 10, 2, None),
            ]
        );
        let pointer = PointerSlot {
            path: "IO0".into(),
            byte: 0,
        };
        assert_eq!(contents.pointers, [pointer]);
    }
}
