//! What each value of a DB starts with by its declarations: the initial
//! value its declaration gives (`cnt : INT := 5;`), else its type's default.
//! A DB's values that differ from these were set apart from the
//! declarations (in the DB editor, or by the program before an upload), and
//! say what the member holds.
//!
//! The initial values are those of the declaring record, in the same form
//! as an FB's ([`Interface::initial_values`]): a global DB's own SSBPART
//! holds them after its list (a project's DB with `ARRAY [1 .. 127] OF WORD
//! := W#16#0` marks the array `10 0c` and ends with header bytes 5-6 of
//! their length), an instance DB's are its FB's. They are written into a
//! zero image of the DB's size and laid out as the DB's own values are, so
//! both print alike and pair one to one.

use crate::{
    DbMember, Interface,
    db_ssb::{DbOrigin, db_origin},
    db_values::db_contents,
    interface::{DataType, Datum, InitialValue, MultiInstance},
};
use std::collections::HashMap;

/// The literal each value of a DB starts with by its declarations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeclaredStart {
    /// One per value of [`db_contents`] over the DB's own image, in the
    /// same order.
    pub literals: Vec<Option<String>>,
    /// Whether every initial value was read and placed; when not, the
    /// values without one are their types' defaults.
    pub initial_known: bool,
}

/// The start values of the DB whose SSBPART is `ssbpart` and whose image
/// is `image_len` bytes; `fb_record` is the interface record of its FB for
/// an instance DB.
pub fn db_declared_start(
    ssbpart: &[u8],
    image_len: usize,
    fb_record: Option<&[u8]>,
) -> DeclaredStart {
    let members = db_contents(ssbpart, &vec![0; image_len]).members;
    let mut image = Image {
        bytes: vec![0; image_len],
        by_path: members.iter().map(|m| (m.path.as_str(), m)).collect(),
        members: &members,
        missed: false,
    };
    let read = match db_origin(ssbpart) {
        Some(DbOrigin::Global | DbOrigin::Udt(_)) => {
            let record = Interface::from_ssbpart(ssbpart);
            record.initial_values().map(|values| {
                // the DB's one root STRUCT is declaration 0
                if let Some(root) = values.get(&0) {
                    image.place("", root);
                }
            })
        }
        Some(DbOrigin::Fb(_)) => {
            fb_record.and_then(|record| image.interface(&Interface::from_ssbpart(record)))
        }
        _ => None,
    };
    let initial_known = read.is_some() && !image.missed;
    let bytes = image.bytes;
    DeclaredStart {
        literals: db_contents(ssbpart, &bytes)
            .values
            .into_iter()
            .map(|value| value.literal)
            .collect(),
        initial_known,
    }
}

/// A zero image of the DB being given the initial values, by member path.
struct Image<'a> {
    bytes: Vec<u8>,
    members: &'a [DbMember],
    by_path: HashMap<&'a str, &'a DbMember>,
    /// A value had no member to go to.
    missed: bool,
}

impl<'a> Image<'a> {
    /// The FB's declarations' values, each root found by its positional
    /// name (`STAT3`: the record and the DB number their entries alike)
    /// and only when its kind is the declaration's.
    fn interface(&mut self, record: &Interface) -> Option<()> {
        let values = record.initial_values()?;
        for (index, declaration) in record.declarations().iter().enumerate() {
            let value = values.get(&index);
            let multi = record.multi_instance_of(index);
            if value.is_none() && multi.is_none() {
                continue;
            }
            let member = self.by_path.get(declaration.name.as_str()).copied();
            if !member.is_some_and(|m| same_kind(declaration.ty, m.ty)) {
                self.missed = true;
                continue;
            }
            if let Some(value) = value {
                self.place(&declaration.name, value);
            }
            if let Some(multi) = multi {
                self.multi_instance(&declaration.name, multi);
            }
        }
        Some(())
    }

    /// A multi-instance's members are its STRUCT's, in record order.
    fn multi_instance(&mut self, path: &str, multi: &MultiInstance) {
        let children = self.children(path);
        for (index, value) in &multi.initial_values {
            match children.get(*index) {
                Some(child) => self.place(&child.path, value),
                None => self.missed = true,
            }
        }
        for (index, nested) in &multi.nested {
            match children.get(*index) {
                Some(child) => self.multi_instance(&child.path, nested),
                None => self.missed = true,
            }
        }
    }

    fn place(&mut self, path: &str, value: &InitialValue) {
        match value {
            InitialValue::Scalar(datum) => match self.by_path.get(path).copied() {
                Some(member) => self.write(member, *datum),
                None => self.missed = true,
            },
            InitialValue::Text(text) => self.text(path, text),
            InitialValue::Array(runs) => {
                let elements = self.elements(path);
                let data = runs
                    .iter()
                    .flat_map(|run| std::iter::repeat_n(run.value, usize::from(run.repeat)));
                let mut placed = 0;
                for (element, datum) in elements.iter().zip(data) {
                    self.write(element, datum);
                    placed += 1;
                }
                let wanted: usize = runs.iter().map(|run| usize::from(run.repeat)).sum();
                self.missed |= placed < wanted;
            }
            InitialValue::Struct(members) => {
                let children = self.children(path);
                for (index, value) in members {
                    match children.get(*index) {
                        Some(child) => self.place(&child.path, value),
                        None => self.missed = true,
                    }
                }
            }
            InitialValue::Element(value) => {
                for element in self.elements(path) {
                    self.place(&element.path, value);
                }
            }
        }
    }

    /// The members one level below `path`, in declaration order (the
    /// members are listed after their own members, so siblings keep their
    /// order); the DB's top-level members below the root `""`.
    fn children(&self, path: &str) -> Vec<&'a DbMember> {
        self.members
            .iter()
            .filter(|m| match path {
                "" => m.top_level(),
                _ => m
                    .path
                    .strip_prefix(path)
                    .and_then(|rest| rest.strip_prefix('.'))
                    .is_some_and(|rest| !rest.contains(['.', '['])),
            })
            .collect()
    }

    /// The elements of the ARRAY at `path`, in storage order.
    fn elements(&self, path: &str) -> Vec<&'a DbMember> {
        self.members
            .iter()
            .filter(|m| {
                m.path.strip_prefix(path).is_some_and(|rest| {
                    rest.starts_with('[') && rest.find(']') == Some(rest.len() - 1)
                })
            })
            .collect()
    }

    /// A STRING's length byte and characters after its capacity byte.
    fn text(&mut self, path: &str, text: &[u8]) {
        let Some(member) = self.by_path.get(path).copied() else {
            self.missed = true;
            return;
        };
        let Ok(length) = u8::try_from(text.len()) else {
            self.missed = true;
            return;
        };
        let mut bytes = vec![length];
        bytes.extend_from_slice(text);
        self.put(member.byte + 1, &bytes);
    }

    /// `datum` at `member`, big-endian as a DB image holds it.
    fn write(&mut self, member: &DbMember, datum: Datum) {
        let bytes: Vec<u8> = match datum {
            Datum::Bool(set) => {
                if let Some(byte) = self.bytes.get_mut(member.byte) {
                    let mask = 1u8 << (member.bit & 7);
                    *byte = if set { *byte | mask } else { *byte & !mask };
                } else {
                    self.missed = true;
                }
                return;
            }
            Datum::Int(v) => v.to_be_bytes().to_vec(),
            Datum::DInt(v) | Datum::Time(v) => v.to_be_bytes().to_vec(),
            Datum::Real(v) => v.to_bits().to_be_bytes().to_vec(),
            Datum::Byte(v) | Datum::Char(v) => vec![v],
            Datum::Word(v) | Datum::Date(v) | Datum::S5Time(v) => v.to_be_bytes().to_vec(),
            Datum::DWord(v) | Datum::TimeOfDay(v) => v.to_be_bytes().to_vec(),
            Datum::DateAndTime(v) => v.to_vec(),
        };
        self.put(member.byte, &bytes);
    }

    fn put(&mut self, at: usize, bytes: &[u8]) {
        match self.bytes.get_mut(at..at + bytes.len()) {
            Some(target) => target.copy_from_slice(bytes),
            None => self.missed = true,
        }
    }
}

/// Whether a DB member of type `member` can be the declaration of type
/// `declared`: the same type, or a multi-instance laid out as a STRUCT.
fn same_kind(declared: DataType, member: DataType) -> bool {
    declared == member
        || member == DataType::Struct
            && matches!(declared, DataType::FbInstance | DataType::PointerStruct)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(text: &str) -> Vec<u8> {
        text.split_whitespace()
            .map(|byte| u8::from_str_radix(byte, 16).unwrap())
            .collect()
    }

    fn literals(start: &DeclaredStart) -> Vec<&str> {
        start
            .literals
            .iter()
            .map(|l| l.as_deref().unwrap_or("-"))
            .collect()
    }

    /// Oracle lift16 FB 1762: IN a INT := -1, d DINT := 2; OUT q DINT, m
    /// BOOL := FALSE (unmarked); VAR c INT := 32767, r REAL := 3.25, b BOOL
    /// := TRUE. Its instance DB's record is the FB's with the DB header and
    /// no values (as every instance DB of an upload): the values come from
    /// the FB, and without the FB every value starts at its type's default.
    #[test]
    fn an_instance_db_starts_with_its_fbs_initial_values() {
        let list = "05 09 07 09 07 02 01 02 05 0c 08 0c 01 0c";
        let fb = hex(&format!(
            "01 00 00 0e 00 0d 00 {list} ff ff 02 00 00 00 ff 7f 00 00 50 40 01"
        ));
        let db = hex(&format!("0a e2 06 0e 00 00 00 {list}"));
        let start = db_declared_start(&db, 20, Some(&fb));
        assert!(start.initial_known);
        assert_eq!(
            literals(&start),
            ["-1", "L#2", "L#0", "FALSE", "32767", "3.250000e+00", "TRUE"]
        );
        let start = db_declared_start(&db, 20, None);
        assert!(!start.initial_known);
        assert_eq!(
            literals(&start),
            ["0", "L#0", "L#0", "FALSE", "0", "0.000000e+00", "FALSE"]
        );
    }

    /// A global DB's own record holds its initial values after the list, as
    /// an FB's does (a project's DB with `ARRAY [1 .. 127] OF WORD :=
    /// W#16#0`, marked `10 0c`): `n : INT := 7; f : BOOL; a : ARRAY [1 ..
    /// 4] OF DINT := 2(1), 2(5);` under the root STRUCT.
    #[test]
    fn a_global_db_starts_with_its_own_initial_values() {
        let db = hex(
            "05 00 00 10 00 12 00 11 04 03 05 0c 01 04 10 0c 01 01 00 04 00 07 04
             07 00 02 00 00 02 02 00 01 00 00 00 02 00 05 00 00 00",
        );
        let start = db_declared_start(&db, 20, None);
        assert!(start.initial_known);
        assert_eq!(literals(&start), ["7", "FALSE", "L#1", "L#1", "L#5", "L#5"]);
    }

    /// Oracle lift19h FB 1818: `w : FB 1812` whose `cnt : INT := 5` is
    /// marked in the multi-instance's members; its instance DB starts the
    /// member `cnt` of `w` at 5.
    #[test]
    fn a_multi_instance_member_starts_with_its_value() {
        let list = "08 01 07 01 08 02 07 02 15 14 07 11 04 05 08 01 07 01 08 02 07 02 05 0c";
        let fb = hex(&format!("01 00 00 18 00 02 00 {list} 05 00 00"));
        let db = hex(&format!("0a 1a 07 18 00 00 00 {list}"));
        let start = db_declared_start(&db, 34, Some(&fb));
        assert!(start.initial_known);
        assert_eq!(literals(&start).last(), Some(&"5"));
        assert_eq!(literals(&start).iter().filter(|l| **l == "5").count(), 1);
    }

    /// A record whose values do not decode gives the types' defaults and
    /// says so.
    #[test]
    fn unread_initial_values_leave_the_defaults() {
        // FB 1762's record with one byte of values missing.
        let list = "05 09 07 09 07 02 01 02 05 0c 08 0c 01 0c";
        let fb = hex(&format!(
            "01 00 00 0e 00 0d 00 {list} ff ff 02 00 00 00 ff 7f 00 00 50 40"
        ));
        let db = hex(&format!("0a e2 06 0e 00 00 00 {list}"));
        let start = db_declared_start(&db, 20, Some(&fb));
        assert!(!start.initial_known);
        assert_eq!(literals(&start)[0], "0");
    }
}
