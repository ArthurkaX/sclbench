use crate::calls::system_formals;
use std::collections::BTreeMap;

mod decl_text;
mod declared;
mod initial;
mod layout;
mod lookup;
mod members;
mod multi;
mod record;
mod rename;
mod render;
mod ssb;
mod text;
mod types;

pub(crate) use crate::datatype::SizeAlignment;
pub use crate::datatype::{DataType, Section};
pub use decl_text::{
    ParsedInterfaceText, TextDeclaration, UdtLayout, UdtTexts, parse_interface_text, section_names,
};
pub use declared::{ArrayIndices, DeclaredType, array_indices, split_comment};
pub use initial::{Datum, InitialValue, Run};
pub(crate) use layout::*;
pub(crate) use members::*;
pub use members::{MemberSpace, StructMember};
pub use multi::{EmbeddedEntry, MultiInstance};
pub use rename::MemberRename;
pub(crate) use text::DeclarationAttributes;
pub(crate) use types::*;
pub use types::{Bounds, CallFormal, Declaration, InstanceBlock, LocalAddress, TypeShape};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstanceAccess {
    Absolute,
    Ar2Relative,
}

/// A declared temporary and where it starts in L: a BOOL at its packed
/// bit, any other type at a whole byte.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalSlot {
    pub name: String,
    pub ty: DataType,
    pub byte: u16,
    pub bit: Option<u8>,
    /// The first byte after the temporary; its own byte for a BOOL.
    pub end: u16,
}

impl Interface {
    /// Every declaration in record order: formals by their call slot (an
    /// FC's `ParameterRef::FcSlot` indexes this list), then statics and
    /// temporaries.
    pub fn declarations(&self) -> &[Declaration] {
        &self.declarations
    }

    /// Where declaration `index` starts in the instance/local layout, when
    /// the interface record has its layout: `(byte, bit)` (a BOOL's bit is
    /// `Some`). `None` when the record gives no address for it.
    pub fn declaration_address(&self, index: usize) -> Option<(u16, Option<u8>)> {
        let (mut formal, mut stat, mut local) = (0usize, 0usize, 0usize);
        for (i, declaration) in self.declarations.iter().enumerate() {
            let range = if declaration.section.is_formal() {
                let r = self.fb_formal_ranges.get(formal);
                formal += 1;
                r
            } else if declaration.section == Section::Stat {
                let r = self.fb_static_ranges.get(stat);
                stat += 1;
                r
            } else if declaration.section == Section::Temp {
                let r = self.local_ranges.get(local);
                local += 1;
                r
            } else {
                None
            };
            if i == index {
                return range.map(|r| (r.start, r.bit));
            }
        }
        None
    }

    /// The comment stored on declaration `index`, if the record or its
    /// declaration text has one.
    pub fn declaration_comment(&self, index: usize) -> Option<&str> {
        self.comments.get(&index).map(String::as_str)
    }

    /// The type an FC returns; `None` for VOID. A STRING keeps the record's
    /// capacity: an FC declared `: STRING[16]` holds `13 06 FE` (STRING
    /// [254]) in its record (holdout D, FC244), and a caller compiles
    /// against the record, so a header without the capacity, or one written
    /// as BYTE, fails it ("Invalid data type" at the assignment of the result
    /// to a STRING[16]). A STRUCT is the UDT the FC was declared with, which
    /// the record does not name ([`ReturnType::Struct`]).
    pub fn return_type(&self) -> Option<ReturnType> {
        let result = self
            .declarations
            .iter()
            .find(|d| d.section == Section::Return)?;
        Some(match (&result.shape, result.ty) {
            (Some(TypeShape::String { capacity }), _) => {
                ReturnType::Named(format!("STRING [{capacity}]"))
            }
            (shape, DataType::Struct) => ReturnType::Struct(shape.clone()),
            (_, ty) => ReturnType::Named(ty.ssb_name().to_owned()),
        })
    }

    /// The temporaries in L by address; `None` when the record did not
    /// give their layout.
    pub fn locals(&self) -> Option<Vec<LocalSlot>> {
        self.temp_layout_known.then(|| {
            self.local_ranges
                .iter()
                .map(|range| LocalSlot {
                    name: range.name.clone(),
                    ty: range.ty,
                    byte: range.start,
                    bit: range.bit,
                    end: range.end,
                })
                .collect()
        })
    }

    /// The FB formals the instance holds by value and the statics, by
    /// where each starts in the instance (DI), like [`Interface::locals`]
    /// for L. An IN_OUT of a composite type is the pointer the instance
    /// keeps. The record lays out the formals of any block this way; only
    /// an FB's code addresses them so.
    pub fn instance(&self) -> Vec<LocalSlot> {
        self.instance_ranges()
            .map(|(byte, range)| LocalSlot {
                name: range.name.clone(),
                ty: range.ty,
                byte,
                bit: range.bit,
                end: byte.saturating_add(range.end - range.start),
            })
            .collect()
    }

    /// The initial values (`cnt : INT := 5;`) by declaration index; `None`
    /// when the record holds values this crate does not decode. The record
    /// ends with them, and its header gives their length (oracle lift14
    /// FB 1704: `01 00 00 0c 00 07 00`, three statics with section `0c`,
    /// and the seven bytes `05 00 01 00 00 c0 3f` of INT 5, TRUE and REAL
    /// 1.5).
    pub fn initial_values(&self) -> Option<&BTreeMap<usize, InitialValue>> {
        (!self.initial_values_unread).then_some(&self.initial_values)
    }

    /// The declaration at `index` when it is a multi-instance (`u1 : FB
    /// 1790;` is `15 fe 06 11 04 03 ..`, oracle lift18 FB 1792).
    pub fn multi_instance_of(&self, index: usize) -> Option<&MultiInstance> {
        self.multi_instances.get(&index)
    }

    /// Every FB or SFB the interface names as a multi-instance, nested
    /// ones included: what a source compiling against it needs the
    /// interface of, even when the recorded initial values do not decode.
    pub fn instance_blocks(&self) -> &[InstanceBlock] {
        &self.instance_blocks
    }
}

/// What an FC returns ([`Interface::return_type`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReturnType {
    /// The type as a source header writes it: `INT`, `STRING [254]`.
    Named(String),
    /// A STRUCT: SCL declares no other composite result ("Invalid or missing
    /// function type" for `: STRUCT` and `: ARRAY`, oracle lq43b), so the FC
    /// was declared with a UDT, which its record holds expanded, the number
    /// nowhere (oracle lq43c FC60300 : UDT60300: RET_VAL `11 06 02 05 02 08
    /// 02`, a STRUCT of INT and REAL). `None` without the record's shape.
    Struct(Option<TypeShape>),
}

#[derive(Debug, Clone, Default)]
pub struct Interface {
    /// How an FB's code reaches its instance; `None` for a block without one
    /// (FC, OB), which never names a DI access as a formal or static.
    pub instance_access: Option<InstanceAccess>,
    pub(crate) declarations: Vec<Declaration>,
    pub(crate) type_names: BTreeMap<String, String>,
    /// The declared type tree by declaration name, including block numbers.
    pub(crate) type_trees: BTreeMap<String, TypeTree>,
    /// Which declaration-text members lie on a path through a UDT: the
    /// top-level declaration name (empty key for the declaration itself),
    /// then each positional placeholder. `None` when the text says nothing
    /// about the path.
    pub(crate) text_udts: BTreeMap<String, BTreeMap<String, bool>>,
    pub(crate) local_names: BTreeMap<u16, String>,
    pub(crate) fb_formals: BTreeMap<u16, String>,
    /// The FB formals the instance holds by value, by byte offset.
    pub(crate) fb_formal_ranges: Vec<LocalRange>,
    pub(crate) fb_static_names: BTreeMap<u16, String>,
    pub(crate) fb_static_ranges: Vec<LocalRange>,
    pub(crate) fb_static_base: Option<u16>,
    pub(crate) local_ranges: Vec<LocalRange>,
    pub(crate) temp_layout_known: bool,
    /// The members of the STRUCTs the block holds by value.
    pub(crate) members: Vec<MemberSlot>,
    /// The initial values by declaration index ([`initial`]).
    pub(crate) initial_values: BTreeMap<usize, InitialValue>,
    /// A comment to print after a declaration, by declaration index: none
    /// from the code; a name layer gives them.
    pub(crate) comments: BTreeMap<usize, String>,
    /// Comments to print after STRUCT members, by declaration name and
    /// member position below it (first element only, as member names are).
    pub(crate) member_comments: BTreeMap<(String, Vec<usize>), String>,
    /// Whether the record holds initial values not decoded.
    pub(crate) initial_values_unread: bool,
    /// The multi-instance statics by declaration index.
    pub(crate) multi_instances: BTreeMap<usize, MultiInstance>,
    /// Every multi-instance block the record names, at any nesting depth
    /// (including UDT-expanded members), whatever their initial values.
    pub(crate) instance_blocks: Vec<InstanceBlock>,
    /// Whether the declarations carry STEP 7's own names: a declaration text
    /// was applied, or a system block's table gave them.
    pub(crate) names_declared: bool,
    /// Whether the formals are only the built-in table's: their SYSTEM
    /// shapes are not proven, so a composite actual keeps the table's
    /// type and size rule instead of a type tree.
    pub(crate) system_table: bool,
    /// Whether a name layer renamed a declaration ([`Interface::rename_declaration`]).
    pub(crate) renamed: bool,
    /// The interface time stamp of the block's code subblock (`TIMESTAMP2`),
    /// which a caller's CALL record holds as it was when the caller was
    /// written; set by the project loader.
    pub stamp: Option<crate::editor::InterfaceStamp>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::hex;

    /// Temporaries keep their declared order and packing: INT, two BOOLs in
    /// one byte, INT (oracle lift3b FC 1731, an SCL FC with IN a, b: INT,
    /// OUT res: INT, x: BOOL, TEMP v1: INT, g1, g2: BOOL, v2: INT).
    #[test]
    fn locals_list_the_temporaries_by_address() {
        let ssb = [
            0x01, 0x00, 0x00, 0x10, 0x00, 0x00, 0x00, 0x05, 0x01, 0x05, 0x01, 0x05, 0x02, 0x01,
            0x02, 0x05, 0x05, 0x01, 0x05, 0x01, 0x05, 0x05, 0x05, 0x00,
        ];
        let mut iface = Interface::from_ssbpart(&ssb);
        iface.apply_declaration_text(
            "VAR_INPUT\na : INT;\nb : INT;\nEND_VAR\nVAR_OUTPUT\nres : INT;\nx : BOOL;\n\
             END_VAR\nVAR_TEMP\nv1 : INT;\ng1 : BOOL;\ng2 : BOOL;\nv2 : INT;\nEND_VAR\n",
        );
        let slot = |name: &str, ty, byte, bit, end| LocalSlot {
            name: name.into(),
            ty,
            byte,
            bit,
            end,
        };
        assert_eq!(
            iface.locals(),
            Some(vec![
                slot("v1", DataType::Int, 0, None, 2),
                slot("g1", DataType::Bool, 2, Some(0), 2),
                slot("g2", DataType::Bool, 2, Some(1), 2),
                slot("v2", DataType::Int, 4, None, 6),
            ])
        );
        let names = iface
            .declarations()
            .iter()
            .map(|d| (d.name.as_str(), d.section))
            .collect::<Vec<_>>();
        assert_eq!(
            &names[..4],
            [
                ("a", Section::In),
                ("b", Section::In),
                ("res", Section::Out),
                ("x", Section::Out),
            ]
        );
    }
    /// An FC's result, one row per case: a STRING with its capacity
    /// (holdout D FC244, `FUNCTION FC244 : STRING[16]`: IN0 DATE_AND_TIME,
    /// RET_VAL `13 06 FE`), an elementary type by its name, VOID, and a UDT
    /// as the STRUCT the record expands it to (oracle lq43c: FC60300 :
    /// UDT60300, a STRUCT of INT and REAL; FC60301 : UDT60301, which holds
    /// UDT60300 and a BOOL; each with IN x INT and a TEMP of its UDT).
    #[test]
    fn return_type_by_case() {
        use DataType::{Bool, Int, Real};
        let pair = TypeShape::Struct(vec![TypeShape::Scalar(Int), TypeShape::Scalar(Real)]);
        let named = |ty: &str| Some(ReturnType::Named(ty.to_owned()));
        let rows: [(&str, Option<ReturnType>); 5] = [
            (
                "01 00 00 07 00 00 00 0e 01 13 06 fe 05 05",
                named("STRING [254]"),
            ),
            ("01 00 00 06 00 00 00 0e 01 05 06 05 05", named("INT")),
            ("01 00 00 04 00 00 00 0e 01 05 05", None),
            (
                "01 00 00 10 00 00 00 05 01 11 06 02 05 02 08 02 11 05 02 05 05 08 05 00",
                Some(ReturnType::Struct(Some(pair.clone()))),
            ),
            (
                "01 00 00 1a 00 00 00 05 01 11 06 02 11 02 02 05 02 08 02 01 02 \
                 11 05 02 11 05 02 05 05 08 05 01 05 00",
                Some(ReturnType::Struct(Some(TypeShape::Struct(vec![
                    pair,
                    TypeShape::Scalar(Bool),
                ])))),
            ),
        ];
        for (bytes, expected) in rows {
            let iface = Interface::from_ssbpart(&hex(bytes));
            assert_eq!(iface.return_type(), expected, "{bytes}");
        }
    }

    /// Formals by section, each section on a word, BOOLs packed, then the
    /// statics (oracle lift14 FB 1717: IN b1 BOOL, i1 INT, b2 BOOL, d1
    /// DINT; OUT b3 BOOL, i2 INT; IN_OUT b4 BOOL, i3 INT; VAR b5, b6 BOOL,
    /// i4 INT). Its code reads b4 as `O DIX [AR2,P#14.0]` (79 5A 00 70),
    /// i3 as `L DIW [AR2,P#16.0]` and stores b6 at 18.1 (79 DA 00 91).
    #[test]
    fn instance_lists_formals_and_statics_by_address() {
        let ssb = [
            0x01, 0x00, 0x00, 0x16, 0x00, 0x00, 0x00, 0x01, 0x01, 0x05, 0x01, 0x01, 0x01, 0x07,
            0x01, 0x01, 0x02, 0x05, 0x02, 0x01, 0x03, 0x05, 0x03, 0x01, 0x04, 0x01, 0x04, 0x05,
            0x04, 0x00,
        ];
        let mut iface = Interface::from_ssbpart(&ssb);
        iface.apply_declaration_text(
            "VAR_INPUT\nb1 : BOOL;\ni1 : INT;\nb2 : BOOL;\nd1 : DINT;\nEND_VAR\n\
             VAR_OUTPUT\nb3 : BOOL;\ni2 : INT;\nEND_VAR\nVAR_IN_OUT\nb4 : BOOL;\n\
             i3 : INT;\nEND_VAR\nVAR\nb5 : BOOL;\nb6 : BOOL;\ni4 : INT;\nEND_VAR\n",
        );
        let slot = |name: &str, ty, byte, bit, end| LocalSlot {
            name: name.into(),
            ty,
            byte,
            bit,
            end,
        };
        use DataType::{Bool, DInt, Int};
        assert_eq!(
            iface.instance(),
            vec![
                slot("b1", Bool, 0, Some(0), 0),
                slot("i1", Int, 2, None, 4),
                slot("b2", Bool, 4, Some(0), 4),
                slot("d1", DInt, 6, None, 10),
                slot("b3", Bool, 10, Some(0), 10),
                slot("i2", Int, 12, None, 14),
                slot("b4", Bool, 14, Some(0), 14),
                slot("i3", Int, 16, None, 18),
                slot("b5", Bool, 18, Some(0), 18),
                slot("b6", Bool, 18, Some(1), 18),
                slot("i4", Int, 20, None, 22),
            ]
        );
        assert_eq!(iface.initial_values().map(BTreeMap::len), Some(0));
    }

    /// Initial values by declaration index, one row per probe (oracle
    /// lift14 FB 1704, lift16, lift16b): the marked declarations of IN,
    /// OUT and VAR in order, a zero value unmarked (FB 1754 `f3 : REAL :=
    /// 0.0`), an ARRAY as its runs (FB 1769 also has an unmarked one).
    #[test]
    fn initial_values_decode_by_declaration() {
        use Datum::{
            Bool, Byte, Char, DInt, DWord, Date, DateAndTime, Int, Real, Time, TimeOfDay, Word,
        };
        let scalar = InitialValue::Scalar;
        let runs = |runs: &[(u16, Datum)]| {
            InitialValue::Array(
                runs.iter()
                    .map(|&(repeat, value)| Run { repeat, value })
                    .collect(),
            )
        };
        let text = |text: &str| InitialValue::Text(text.as_bytes().to_vec());
        let rows: [(&str, Vec<(usize, InitialValue)>); 16] = [
            (
                // lift189 FB 3750: VAR s1 STRING[8], s2 STRING[16] :=
                // 'init', n INT; the record ends on a byte after the values.
                "01 00 00 08 00 06 00 13 04 08 13 0c 10 05 04 10 04 69 6e 69 74 00",
                vec![(1, text("init"))],
            ),
            (
                // lift193 FB 3762: a STRING[4] := 'ab', n := 5, b
                // STRING[5] := 'abc', m := 6, c STRING[3] := '' (unmarked),
                // k := 7, d STRING := 'x$'y', e STRING[2], j := 8.
                "01 00 00 17 00 16 00 13 0c 04 05 0c 13 0c 05 05 0c 13 04 03 05 0c 13 0c fe \
                 13 04 02 05 0c 04 02 61 62 05 00 05 03 61 62 63 06 00 07 00 fe 03 78 27 79 08 00",
                vec![
                    (0, text("ab")),
                    (1, scalar(Int(5))),
                    (2, text("abc")),
                    (3, scalar(Int(6))),
                    (5, scalar(Int(7))),
                    (6, text("x'y")),
                    (8, scalar(Int(8))),
                ],
            ),
            (
                // FB 1704: VAR cnt INT := 5, act BOOL := TRUE, lim REAL := 1.5.
                "01 00 00 0c 00 07 00 05 01 05 02 01 02 05 0c 01 0c 08 0c 05 00 01 00 00 c0 3f",
                vec![
                    (3, scalar(Int(5))),
                    (4, scalar(Bool(true))),
                    (5, scalar(Real(1.5))),
                ],
            ),
            (
                // FB 1762: IN a INT := -1, d DINT := 2; OUT q DINT, m BOOL
                // := FALSE; VAR c INT := 32767, r REAL := 3.25, b BOOL := TRUE.
                "01 00 00 0e 00 0d 00 05 09 07 09 07 02 01 02 05 0c 08 0c 01 0c \
                 ff ff 02 00 00 00 ff 7f 00 00 50 40 01",
                vec![
                    (0, scalar(Int(-1))),
                    (1, scalar(DInt(2))),
                    (4, scalar(Int(32767))),
                    (5, scalar(Real(3.25))),
                    (6, scalar(Bool(true))),
                ],
            ),
            (
                // FB 1754: VAR f1 REAL := -2.5, f2 := 1.0E+3, f3 := 0.0.
                "01 00 00 0a 00 08 00 08 01 08 02 08 0c 08 0c 08 04 00 00 20 c0 00 00 7a 44 00",
                vec![(2, scalar(Real(-2.5))), (3, scalar(Real(1000.0)))],
            ),
            (
                // FB 1761: ARRAY[0..3] OF BOOL := TRUE, FALSE, TRUE, TRUE.
                "01 00 00 0d 00 10 00 05 01 01 02 10 0c 01 00 00 03 00 01 04 \
                 04 00 00 04 01 00 01 01 00 00 01 00 01 01 00 01",
                vec![(
                    2,
                    runs(&[
                        (1, Bool(true)),
                        (1, Bool(false)),
                        (1, Bool(true)),
                        (1, Bool(true)),
                    ]),
                )],
            ),
            (
                // FB 1766: ARRAY[0..3] OF REAL := 2(1.5), 2(-1.0).
                "01 00 00 0d 00 10 00 05 01 08 02 10 0c 01 00 00 03 00 08 04 \
                 02 00 00 02 02 00 00 00 c0 3f 02 00 00 00 80 bf",
                vec![(2, runs(&[(2, Real(1.5)), (2, Real(-1.0))]))],
            ),
            (
                // FB 1767: ARRAY[1..4] OF DINT := 1, 3(0).
                "01 00 00 0d 00 10 00 05 01 07 02 10 0c 01 01 00 04 00 07 04 \
                 02 00 00 02 01 00 01 00 00 00 03 00 00 00 00 00",
                vec![(2, runs(&[(1, DInt(1)), (3, DInt(0))]))],
            ),
            (
                // FB 1769: VAR p ARRAY[1..3] OF INT, k INT := 6, s
                // ARRAY[1..2] OF INT := 2(-4).
                "01 00 00 18 00 0a 00 05 01 05 02 10 04 01 01 00 03 00 05 04 05 0c \
                 10 0c 01 01 00 02 00 05 04 06 00 01 00 00 01 02 00 fc ff 00",
                vec![(3, scalar(Int(6))), (4, runs(&[(2, Int(-4))]))],
            ),
            (
                // FB 2180 (oracle lift29): IN w WORD := 16#1234, b BYTE :=
                // 16#7F; VAR sw WORD := W#16#00FF, sd DWORD := 16#DEADBEEF.
                // A BYTE takes one byte, WORD and DWORD little endian.
                "01 00 00 0c 00 09 00 04 09 02 09 04 02 04 0c 06 0c 02 04 \
                 34 12 7f ff 00 ef be ad de",
                vec![
                    (0, scalar(Word(0x1234))),
                    (1, scalar(Byte(0x7f))),
                    (3, scalar(Word(0x00ff))),
                    (4, scalar(DWord(0xdead_beef))),
                ],
            ),
            (
                // FB 2841 (oracle lift83): VAR tm TIME := T#5S.
                "01 00 00 04 00 04 00 07 02 0b 0c 88 13 00 00",
                vec![(1, scalar(Time(5000)))],
            ),
            (
                // FB 2843: VAR tv TIME_OF_DAY := TOD#1:0:0, tz TIME_OF_DAY.
                "01 00 00 06 00 04 00 07 02 0a 0c 0a 04 80 ee 36 00",
                vec![(1, scalar(TimeOfDay(3_600_000)))],
            ),
            (
                // FB 2844: VAR dv DATE := D#2001-01-01, dz DATE.
                "01 00 00 06 00 02 00 07 02 09 0c 09 04 b2 0f",
                vec![(1, scalar(Date(4018)))],
            ),
            (
                // FB 2845: IN ti TIME := T#250MS; VAR cv CHAR := 'x', cz CHAR.
                "01 00 00 08 00 05 00 0b 09 07 02 03 0c 03 04 fa 00 00 00 78",
                vec![(0, scalar(Time(250))), (2, scalar(Char(b'x')))],
            ),
            (
                // FB 3630 (oracle lift157): IN a, OUT o, VAR st, init
                // DATE_AND_TIME := DT#2020-01-02-03:04:05; BCD bytes as
                // they lie in memory.
                "01 00 00 0a 00 08 00 0e 01 0e 02 0e 04 0e 0c 0e 05 \
                 20 01 02 03 04 05 00 05 00",
                vec![(3, scalar(DateAndTime([0x20, 1, 2, 3, 4, 5, 0, 5])))],
            ),
            (
                // FB 2880 (oracle lift86): VAR tn TIME := -T#2S.
                "01 00 00 04 00 04 00 0b 02 0b 0c 30 f8 ff ff",
                vec![(1, scalar(Time(-2000)))],
            ),
        ];
        for (record, expected) in rows {
            let iface = Interface::from_ssbpart(&hex(record));
            let values = iface.initial_values().expect(record);
            assert_eq!(
                values.clone().into_iter().collect::<Vec<_>>(),
                expected,
                "{record}"
            );
        }
    }

    /// The values of STRUCT members, by member index under the STRUCT's
    /// declaration (oracle lift33): IN, OUT and VAR, nested, a scalar
    /// between two STRUCTs, an ARRAY member, an ARRAY OF STRUCT whose
    /// element type has one value.
    #[test]
    fn struct_member_values_decode_as_a_tree() {
        use Datum::{Bool, Byte, DInt, Int};
        let scalar = InitialValue::Scalar;
        let members = |members: Vec<(usize, InitialValue)>| {
            InitialValue::Struct(members.into_iter().collect())
        };
        let runs = |runs: &[(u16, Datum)]| {
            InitialValue::Array(
                runs.iter()
                    .map(|&(repeat, value)| Run { repeat, value })
                    .collect(),
            )
        };
        let rows: [(&str, Vec<(usize, InitialValue)>); 9] = [
            (
                // FB 2261: VAR s STRUCT a INT := 5, b BOOL := TRUE.
                "01 00 00 0b 00 03 00 05 01 05 02 11 04 02 05 0c 01 0c 05 00 01 00",
                vec![(
                    2,
                    members(vec![(0, scalar(Int(5))), (1, scalar(Bool(true)))]),
                )],
            ),
            (
                // FB 2262: k BYTE := 16#12, arr ARRAY[1..4] OF BYTE := 1, 2, 3, 4.
                "01 00 00 12 00 11 00 05 01 02 02 11 04 02 02 0c 10 0c 01 01 00 04 00 02 04 \
                 12 04 00 00 04 01 00 01 01 00 02 01 00 03 01 00 04",
                vec![(
                    2,
                    members(vec![
                        (0, scalar(Byte(0x12))),
                        (
                            1,
                            runs(&[(1, Byte(1)), (1, Byte(2)), (1, Byte(3)), (1, Byte(4))]),
                        ),
                    ]),
                )],
            ),
            (
                // FB 2263: x INT := 1, inner STRUCT y INT := 2, z DINT := 3.
                "01 00 00 10 00 08 00 05 01 05 02 11 04 02 05 0c 11 04 02 05 0c 07 0c \
                 01 00 02 00 03 00 00 00 00",
                vec![(
                    2,
                    members(vec![
                        (0, scalar(Int(1))),
                        (1, members(vec![(0, scalar(Int(2))), (1, scalar(DInt(3)))])),
                    ]),
                )],
            ),
            (
                // FB 2264: IN p STRUCT a INT := 7, b BOOL.
                "01 00 00 09 00 02 00 11 01 02 05 09 01 01 05 02 07 00",
                vec![(0, members(vec![(0, scalar(Int(7)))]))],
            ),
            (
                // FB 2265: OUT r STRUCT a INT := -1, b BOOL := TRUE.
                "01 00 00 09 00 03 00 05 01 11 02 02 05 0a 01 0a ff ff 01 00",
                vec![(
                    1,
                    members(vec![(0, scalar(Int(-1))), (1, scalar(Bool(true)))]),
                )],
            ),
            (
                // FB 2266: s1 STRUCT a INT, b INT := 4; k INT := 9; s2 STRUCT c INT := 6.
                "01 00 00 12 00 06 00 05 01 05 02 11 04 02 05 04 05 0c 05 0c 11 04 01 05 0c \
                 04 00 09 00 06 00 00",
                vec![
                    (2, members(vec![(1, scalar(Int(4)))])),
                    (3, scalar(Int(9))),
                    (4, members(vec![(0, scalar(Int(6)))])),
                ],
            ),
            (
                // FB 2268: arr ARRAY[0..7] OF INT := 3(7), 2(0), 1, 2.
                "01 00 00 10 00 14 00 05 01 05 02 11 04 01 10 0c 01 00 00 07 00 05 04 \
                 04 00 00 04 03 00 07 00 02 00 00 00 01 00 01 00 01 00 02 00 00",
                vec![(
                    2,
                    members(vec![(
                        0,
                        runs(&[(3, Int(7)), (2, Int(0)), (1, Int(1)), (1, Int(2))]),
                    )]),
                )],
            ),
            (
                // FB 2269: a INT, b INT := 2, c INT, f BOOL, g BOOL := TRUE.
                "01 00 00 11 00 03 00 05 01 05 02 11 04 05 05 04 05 0c 05 04 01 04 01 0c \
                 02 00 01 00",
                vec![(
                    2,
                    members(vec![(1, scalar(Int(2))), (4, scalar(Bool(true)))]),
                )],
            ),
            (
                // FB 2270: s ARRAY[1..2] OF STRUCT a INT := 3, b BOOL.
                "01 00 00 12 00 02 00 05 01 05 02 10 04 01 01 00 02 00 11 04 02 05 0c 01 04 \
                 03 00 00",
                vec![(
                    2,
                    InitialValue::Element(Box::new(members(vec![(0, scalar(Int(3)))]))),
                )],
            ),
        ];
        for (record, expected) in rows {
            let iface = Interface::from_ssbpart(&hex(record));
            let values = iface.initial_values().expect(record);
            assert_eq!(
                values.clone().into_iter().collect::<Vec<_>>(),
                expected,
                "{record}"
            );
        }
    }

    /// The members of STRUCTs held by value, positioned by member index
    /// from the declaration down; the members of an ARRAY OF STRUCT's
    /// elements share the element STRUCT's positions (oracle lift33 FB 2263,
    /// 2270).
    #[test]
    fn struct_members_are_positioned_under_their_declaration() {
        let head = [
            "VAR_INPUT",
            "  i : INT;",
            "END_VAR",
            "VAR_OUTPUT",
            "  q : INT;",
            "END_VAR",
        ];
        // Path, position, byte and bit.
        type Member = (&'static str, Vec<usize>, u16, Option<u8>);
        let rows: [(&str, Vec<&str>, Vec<Member>); 2] = [
            (
                "01 00 00 10 00 08 00 05 01 05 02 11 04 02 05 0c 11 04 02 05 0c 07 0c \
                 01 00 02 00 03 00 00 00 00",
                vec![
                    "VAR",
                    "  s : STRUCT",
                    "   x : INT := 1;",
                    "   inner : STRUCT",
                    "    y : INT := 2;",
                    "    z : DINT := 3;",
                    "   END_STRUCT;",
                    "  END_STRUCT;",
                    "END_VAR",
                ],
                vec![
                    ("s.x", vec![0], 4, None),
                    ("s.inner", vec![1], 6, None),
                    ("s.inner.y", vec![1, 0], 6, None),
                    ("s.inner.z", vec![1, 1], 8, None),
                ],
            ),
            (
                "01 00 00 12 00 02 00 05 01 05 02 10 04 01 01 00 02 00 11 04 02 05 0c 01 04 \
                 03 00 00",
                vec![
                    "VAR",
                    "  s : ARRAY[1..2] OF STRUCT",
                    "   a : INT := 3;",
                    "   b : BOOL;",
                    "  END_STRUCT;",
                    "END_VAR",
                ],
                vec![
                    ("s[1].a", vec![0], 4, None),
                    ("s[1].b", vec![1], 6, Some(0)),
                    ("s[2].a", vec![0], 8, None),
                    ("s[2].b", vec![1], 10, Some(0)),
                ],
            ),
        ];
        for (record, text, expected) in rows {
            let mut iface = Interface::from_ssbpart(&hex(record));
            iface.instance_access = Some(InstanceAccess::Ar2Relative);
            let text = [head.as_slice(), &text].concat().join("\r\n");
            iface.apply_declaration_text(&text);
            let members = iface
                .struct_members()
                .into_iter()
                .map(|member| {
                    assert!(
                        member.named && member.space == MemberSpace::Instance,
                        "{}",
                        member.path
                    );
                    (member.path, member.position, member.byte, member.bit)
                })
                .collect::<Vec<_>>();
            let expected = expected
                .into_iter()
                .map(|(path, position, byte, bit)| (path.to_owned(), position, byte, bit))
                .collect::<Vec<_>>();
            assert_eq!(members, expected, "{text}");
        }
    }

    /// Records whose values do not read as the probes do are not decoded:
    /// a second run count that differs (FB 1764's `00 02` made `00 03`),
    /// values shorter than the header says.
    #[test]
    fn initial_values_not_read_otherwise() {
        for record in [
            "01 00 00 0d 00 0c 00 05 01 05 02 10 0c 01 01 00 05 00 05 04 \
             02 00 00 03 01 00 01 00 01 00 02 00",
            "01 00 00 06 00 03 00 05 01 05 02 05 0c 05 00",
            // A marked STRUCT, not seen (FB 2261's `11 04` made `11 0c`).
            "01 00 00 0b 00 03 00 05 01 05 02 11 0c 02 05 0c 01 0c 05 00 01 00",
        ] {
            let iface = Interface::from_ssbpart(&hex(record));
            assert_eq!(iface.initial_values(), None, "{record}");
        }
        let plain = "01 00 00 08 00 00 00 05 01 05 02 05 04 05 04 00";
        let iface = Interface::from_ssbpart(&hex(plain));
        assert_eq!(iface.initial_values().map(BTreeMap::len), Some(0));
    }
}
