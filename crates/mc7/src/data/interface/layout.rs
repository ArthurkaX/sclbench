use super::*;

/// The elements of an ARRAY, or the characters of a STRING, by address.
pub(crate) fn array_shape(entry: &SsbEntry) -> Option<ArrayShape> {
    if entry.ty == DataType::String {
        return entry.capacity.map(ArrayShape::string_chars);
    }
    if entry.array_bounds.is_empty() {
        return None;
    }
    let element = entry.element.as_deref()?;
    Some(ArrayShape {
        dims: entry.array_bounds.clone(),
        element: entry.element_type?,
        element_size: element_stride(element),
        header: 0,
        element_shape: array_shape(element).map(Box::new),
    })
}

/// Where the next field of an area, a STRUCT or a formal section goes:
/// BOOLs pack bit by bit, any other field closes a started byte of BOOLs
/// and starts on its alignment. The one placement rule of the interface
/// (sections, STRUCT members, system formals).
#[derive(Default, Clone, Copy)]
pub(crate) struct Cursor {
    /// The first byte no field has touched yet, before `bools`.
    pub(crate) byte: u16,
    /// BOOLs already placed in `byte`.
    bools: u8,
}

impl Cursor {
    pub(crate) fn place_bool(&mut self) -> (u16, u8) {
        let at = (self.byte, self.bools);
        self.bools += 1;
        if self.bools == 8 {
            self.byte = self.byte.saturating_add(1);
            self.bools = 0;
        }
        at
    }

    /// The start of a non-BOOL field of `layout`.
    pub(crate) fn place(&mut self, layout: SizeAlignment) -> u16 {
        let start = self.align(layout.alignment);
        self.byte = start.saturating_add(layout.size);
        start
    }

    /// Where the next field of `alignment` starts, once a started byte of
    /// BOOLs is closed: a composite starts here and its members follow.
    pub(crate) fn align(&mut self, alignment: u16) -> u16 {
        self.close_bools();
        self.byte = self
            .byte
            .div_ceil(alignment.max(1))
            .saturating_mul(alignment.max(1));
        self.byte
    }

    /// The byte and bit the next BOOL would take.
    pub(crate) fn position(self) -> (u16, u8) {
        (self.byte, self.bools)
    }

    /// Ends on a word: a formal section, a STRUCT, an ARRAY. A started byte
    /// of BOOLs is full and what follows begins on a word.
    pub(crate) fn close_word(&mut self) {
        self.align(2);
    }

    /// Ends a started byte of BOOLs: the next row of a BOOL ARRAY.
    pub(crate) fn close_bools(&mut self) {
        if self.bools > 0 {
            self.byte = self.byte.saturating_add(1);
            self.bools = 0;
        }
    }
}

/// Where each member of a STRUCT lies, counted from the STRUCT's start,
/// and the STRUCT's size in whole words: the one placement both the size of
/// a STRUCT ([`ssb_layout`]) and the names of its members
/// (`members::collect_leaves`) come from.
pub(crate) struct StructLayout {
    pub(crate) fields: Vec<Field>,
    pub(crate) size: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Field {
    pub(crate) byte: u16,
    /// The bit of a BOOL member.
    pub(crate) bit: Option<u8>,
    /// Bytes the member takes; 0 for a BOOL.
    pub(crate) size: u16,
}

/// A multi-instance is laid out as the instantiated FB's own instance: each
/// section starts on a word and an IN_OUT ARRAY, STRUCT, STRING or
/// DATE_AND_TIME takes the 6 bytes of its POINTER, as in
/// [`Interface::add_formal_layout`] (oracle msinst1 FB 1651: `ed : FB1650`
/// of `clk` IN, `q` OUT and `mem` STAT BOOLs at DIX 12 has `#ed.q` at
/// 14.0, and `tail` after it lies at 18.0).
pub(crate) fn struct_layout(entry: &SsbEntry) -> StructLayout {
    let instance = entry.instance_block.is_some();
    let mut cursor = Cursor::default();
    let mut section = None;
    let mut fields = Vec::with_capacity(entry.members.len());
    for member in &entry.members {
        // The section as declared: an initial value sets a bit of the code,
        // and `cv : CHAR := 'Q'` before `ct : CHAR` is one section (oracle
        // lift86 FB 2878, `inst : FB2877` takes the 28 bytes of FB 2877's
        // instance).
        let declared = member.declared_section();
        if instance && section != Some(declared) {
            cursor.close_word();
            section = Some(declared);
        }
        let field = if member.ty == DataType::Bool {
            let (byte, bit) = cursor.place_bool();
            Field {
                byte,
                bit: Some(bit),
                size: 0,
            }
        } else {
            let layout = if instance && is_pointer_formal(member) {
                POINTER
            } else {
                ssb_layout(member)
            };
            Field {
                byte: cursor.place(layout),
                bit: None,
                size: layout.size,
            }
        };
        fields.push(field);
    }
    cursor.close_word();
    StructLayout {
        fields,
        size: cursor.byte,
    }
}

/// The 6 bytes an FB instance keeps for a formal passed by pointer.
pub(crate) const POINTER: SizeAlignment = SizeAlignment {
    size: 6,
    alignment: 2,
};

/// An IN_OUT ARRAY, STRUCT, STRING or DATE_AND_TIME: passed to an FB by a
/// pointer its instance keeps, whatever the size of what it points to.
pub(crate) fn is_pointer_formal(entry: &SsbEntry) -> bool {
    entry.section == Section::InOut && entry.ty.is_composite()
}

/// The distance from one element of an ARRAY to the next: its size up to
/// its alignment, so an element of STRING [3] takes 6 bytes (oracle
/// layprobe1 FB 1661: `s : ARRAY [0..2] OF STRING [3]` at 0 has the INT
/// after it at 18, `t : ARRAY [1..2, 1..2] OF STRING [1]` at 20 the INT
/// after it at 36).
pub(crate) fn element_stride(element: &SsbEntry) -> u16 {
    let layout = ssb_layout(element);
    layout.size.next_multiple_of(layout.alignment.max(1))
}

pub(crate) fn type_layout(ty: DataType) -> SizeAlignment {
    ty.size_and_alignment()
}

/// A STRUCT and an ARRAY start on a word and take whole words, as in a DB
/// (`db_values::DbLayout::layout_struct`; oracle cat_nest2, FC 726: TEMP
/// `t : STRUCT` of three BOOLs passes as `P#L 0.0 BYTE 2`, the next
/// `u : ARRAY [1..3] OF BYTE` starts at L 2.0 and passes as BYTE 4).
pub(crate) fn ssb_layout(entry: &SsbEntry) -> SizeAlignment {
    let words = |size: u16| SizeAlignment {
        size: size.div_ceil(2) * 2,
        alignment: 2,
    };
    if matches!(
        entry.ty,
        DataType::Struct | DataType::PointerStruct | DataType::FbInstance
    ) && !entry.members.is_empty()
    {
        SizeAlignment {
            size: struct_layout(entry).size,
            alignment: 2,
        }
    } else if let (Some(count), Some(element_type), Some(element)) = (
        entry.array_len,
        entry.element_type,
        entry.element.as_deref(),
    ) {
        // The record's arrays fit an area (ssb::parse_ssb_entry checks
        // array_bytes), so the sizes below fit 16 bits.
        let size = |bytes: u32| u16::try_from(bytes).unwrap_or(u16::MAX);
        if element_type == DataType::Bool {
            words(if entry.array_bounds.is_empty() {
                size(count.div_ceil(8))
            } else {
                size(array_bytes(&entry.array_bounds, None).unwrap_or(u32::MAX))
            })
        } else {
            words(size(u32::from(element_stride(element)) * count))
        }
    } else if let Some(capacity) = entry.capacity {
        // Two length bytes and the characters, word aligned, as a DB lays
        // a STRING out (db_values::layout_string).
        SizeAlignment {
            size: u16::from(capacity) + 2,
            alignment: 2,
        }
    } else {
        type_layout(entry.ty)
    }
}

/// Width and alignment of a system-block formal in the parameter area. A
/// STRUCT occupies as many words as the reference gives it (SZL_HEADER is two
/// words) and an ANY is the ten-byte pointer every S7 interface reserves.
pub(crate) fn system_formal_layout(ty: DataType) -> SizeAlignment {
    match ty {
        DataType::Struct => SizeAlignment {
            size: 4,
            alignment: 2,
        },
        _ => type_layout(ty),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decode;

    /// One field per step: `B` a BOOL, `b` a BYTE, `w` an INT, `|` a
    /// section end; each placed field gives (byte, bit), and `closed` is
    /// the size once the last section is closed.
    #[test]
    fn cursor_packs_bools_aligns_fields_and_closes_sections() {
        struct Case {
            fields: &'static str,
            placed: &'static [(u16, u8)],
            closed: u16,
        }
        let cases = [
            Case {
                fields: "BBb",
                placed: &[(0, 0), (0, 1), (1, 0)],
                closed: 2,
            },
            Case {
                fields: "BBBBBBBBB",
                placed: &[
                    (0, 0),
                    (0, 1),
                    (0, 2),
                    (0, 3),
                    (0, 4),
                    (0, 5),
                    (0, 6),
                    (0, 7),
                    (1, 0),
                ],
                closed: 2,
            },
            Case {
                fields: "bw",
                placed: &[(0, 0), (2, 0)],
                closed: 4,
            },
            Case {
                fields: "B|B",
                placed: &[(0, 0), (2, 0)],
                closed: 4,
            },
            Case {
                fields: "b|w|B",
                placed: &[(0, 0), (2, 0), (4, 0)],
                closed: 6,
            },
        ];
        for Case {
            fields,
            placed: expected,
            closed,
        } in cases
        {
            let mut cursor = Cursor::default();
            let mut placed = Vec::new();
            for field in fields.chars() {
                match field {
                    'B' => placed.push(cursor.place_bool()),
                    'b' => placed.push((cursor.place(type_layout(DataType::Byte)), 0)),
                    'w' => placed.push((cursor.place(type_layout(DataType::Int)), 0)),
                    _ => cursor.close_word(),
                }
            }
            cursor.close_word();
            assert_eq!(
                (placed.as_slice(), cursor.byte),
                (expected, closed),
                "{fields}"
            );
        }
    }

    #[test]
    fn packs_boolean_locals_before_aligned_scalars() {
        let interface = Interface::from_ssbpart(&[
            0x01, 0, 0, 10, 0, 0, 0, 0x01, 0x05, 0x01, 0x05, 0x01, 0x05, 0x02, 0x05, 0x05, 0x05,
            0x50,
        ]);
        let decoded = decode(&[0x7e, 0x66, 0, 2], &interface);
        assert_eq!(decoded[0].operand_text().as_deref(), Some("#TEMP4"));
    }

    #[test]
    fn s5time_takes_one_word() {
        // Oracle run cat_call2: `t_s5 : S5TIME` at L 18, `t_tm : TIME` at L 20.
        let interface = Interface::from_ssbpart(&[
            0x01, 0, 0, 6, 0, 0, 0, // kind, number, list length, initial length
            0x0c, 0x05, // TEMP0 S5TIME
            0x0b, 0x05, // TEMP1 TIME
            0x05, 0x05, // TEMP2 INT
        ]);
        assert_eq!(interface.local_name(0), Some("TEMP0"));
        assert_eq!(interface.local_name(2), Some("TEMP1"));
        assert_eq!(interface.local_name(6), Some("TEMP2"));
    }

    #[test]
    fn temp_struct_and_array_take_whole_words() {
        // Oracle run cat_nest2, FC 726: `t` passes as P#L 0.0 BYTE 2 and
        // `u` as P#L 2.0 BYTE 4.
        let interface = Interface::from_ssbpart(&[
            0x01, 0, 0, 0x12, 0, 0, 0, // kind, number, list length, initial length
            0x11, 0x05, 0x03, 0x01, 0x05, 0x01, 0x05, 0x01, 0x05, // TEMP0 STRUCT of 3 BOOL
            0x10, 0x05, 0x01, 0x01, 0x00, 0x03, 0x00, 0x02, 0x05, // TEMP1 ARRAY[1..3] OF BYTE
        ]);
        // The STRUCT's three members take TEMP1..TEMP3.
        assert_eq!(interface.local_name(0), Some("TEMP0"));
        assert_eq!(interface.local_name(2), Some("TEMP4"));
    }

    #[test]
    fn fb_formal_bools_pack_and_sections_start_on_a_word() {
        // The layout of oracle run cat_call2, FB621, cut down.
        let interface = Interface::from_ssbpart(&[
            0x01, 0, 0, 8, 0, 0, 0, // kind, number, list length, initial length
            0x01, 0x01, // IN0 BOOL: 0.0
            0x02, 0x01, // IN1 BYTE: 1
            0x01, 0x02, // OUT2 BOOL: 2.0
            0x05, 0x03, // IO3 INT: 4
        ]);
        let formals = interface
            .fb_formals
            .iter()
            .map(|(&bit, name)| (bit, name.as_str()))
            .collect::<Vec<_>>();
        assert_eq!(formals, [(0, "IN0"), (8, "IN1"), (16, "OUT2"), (32, "IO3")]);
    }

    #[test]
    fn an_in_out_struct_of_an_fb_is_named_only_at_its_pointer() {
        // Oracle composite10 FB 1015: `LAR1 P##x` for an IN_OUT STRUCT, whose
        // six-byte POINTER the instance keeps.
        let mut interface = Interface::from_ssbpart(&[
            0x01, 0x04, 0x00, 0x09, 0x00, 0x00, 0x00, // list length 9
            0x11, 0x03, 0x02, 0x05, 0x01, 0x05, 0x01, // IO0 STRUCT of two INT
            0x05, 0x01, // IN3 INT: after the pointer, at 6
        ]);
        interface.instance_access = Some(InstanceAccess::Ar2Relative);
        let decoded = decode(
            &[
                0xfe, 0x03, 0x85, 0x00, 0x00, 0x00, // LAR1 P#DIX 0.0
                0xfe, 0x03, 0x85, 0x00, 0x00, 0x10, // LAR1 P#DIX 2.0
            ],
            &interface,
        );
        let operands = decoded
            .iter()
            .map(|instruction| instruction.operand_text().unwrap_or_default())
            .collect::<Vec<_>>();
        assert_eq!(operands, ["P##IO0", "P#DIX 2.0"]);
    }

    #[test]
    fn a_multi_instance_starts_each_section_on_a_word() {
        // Oracle msinst1 FB 1651: an instance of an FB with one BOOL in each
        // of IN, OUT and STAT takes 6 bytes, its OUT at +2.0 and its STAT at
        // +4.0, and the static BOOL after it starts at +6.0.
        let mut interface = Interface::from_ssbpart(&[
            0x01, 0x04, 0x00, 0x0e, 0x00, 0x00, 0x00, // list length 14
            0x15, 0x72, 0x06, 0x11, 0x04, 0x03, // STAT0 : FB 1650, three members
            0x01, 0x01, 0x01, 0x02, 0x01, 0x04, // its IN, OUT and STAT BOOL
            0x01, 0x04, // a static BOOL after the instance
        ]);
        interface.instance_access = Some(InstanceAccess::Ar2Relative);
        let decoded = decode(
            &[
                0x79, 0x58, 0x00, 0x00, // A [AR2,P#0.0]
                0x79, 0x58, 0x00, 0x10, // A [AR2,P#2.0]
                0x79, 0x58, 0x00, 0x20, // A [AR2,P#4.0]
                0x79, 0xda, 0x00, 0x30, // = [AR2,P#6.0]
            ],
            &interface,
        );
        let operands = decoded
            .iter()
            .map(|instruction| instruction.operand_text().unwrap_or_default())
            .collect::<Vec<_>>();
        assert_eq!(
            operands,
            ["#STAT0.IN0", "#STAT0.OUT1", "#STAT0.STAT2", "#STAT4"]
        );
    }

    #[test]
    fn an_in_out_array_of_a_multi_instance_is_a_pointer_without_elements() {
        // Oracle lift808 FB 25326: a multi-instance of an FB with IN `n` INT
        // and IN_OUT `v` ARRAY[0..3] OF DINT keeps `v`'s 6-byte pointer at
        // 2..7; `T DID [AR2,P#4.0]` lies inside it and is no element `v[1]`.
        let mut interface = Interface::from_ssbpart(&[
            0x01, 0x04, 0x00, 0x11, 0x00, 0x00, 0x00, // list length 17
            0x15, 0x72, 0x06, 0x11, 0x04, 0x02, // STAT0 : FB 1650, two members
            0x05, 0x01, // its IN INT
            0x10, 0x03, 0x01, 0x00, 0x00, 0x03, 0x00, 0x07,
            0x03, // IN_OUT ARRAY[0..3] OF DINT
        ]);
        interface.instance_access = Some(InstanceAccess::Ar2Relative);
        let decoded = decode(
            &[
                0x79, 0x58, 0x00, 0x00, // A [AR2,P#0.0]
                0xbe, 0x5f, 0x00, 0x20, // T DID [AR2,P#4.0]
            ],
            &interface,
        );
        let operands = decoded
            .iter()
            .map(|instruction| instruction.operand_text().unwrap_or_default())
            .collect::<Vec<_>>();
        assert_eq!(operands[1], "DID [AR2,P#4.0]");
        // The pointer is one slot of 6 bytes with no element shape.
        let pointer = interface
            .members
            .iter()
            .find(|slot| slot.byte == 2)
            .map(|slot| (slot.array.is_some(), slot.size));
        assert_eq!(pointer, Some((false, 6)));
    }

    #[test]
    fn an_initial_value_does_not_start_a_section_of_a_multi_instance() {
        // Oracle lift86 FB 2878: `inst : FB2877`, whose statics `cv : CHAR
        // := 'Q'; ct : CHAR` have the section codes 0c and 04, takes the 28
        // bytes of FB 2877's instance: the two CHARs share a word.
        let mut interface = Interface::from_ssbpart(&[
            0x01, 0x04, 0x00, 0x0c, 0x00, 0x01, 0x00, // list length 12, one value byte
            0x15, 0x72, 0x06, 0x11, 0x04, 0x02, // STAT0 : FB 1650, two members
            0x03, 0x0c, 0x03, 0x04, // its STAT CHARs, the first with a value
            0x01, 0x04, // a static BOOL after the instance
            0x51, // 'Q'
        ]);
        interface.instance_access = Some(InstanceAccess::Ar2Relative);
        let decoded = decode(&[0x79, 0x58, 0x00, 0x10], &interface); // A [AR2,P#2.0]
        assert_eq!(decoded[0].operand_text().as_deref(), Some("#STAT3"));
    }

    #[test]
    fn an_sfb_multi_instance_is_laid_out_and_named_as_its_sfb() {
        // Oracle sfbinst1 FB 1670: `t : SFB 4` after IN `go`, `lim`, OUT
        // `done` and STAT `n` is `1b 04 00 11 04 07` and TON's seven
        // members; `#t.IN` lies at 8.0, `#t.Q` at 14.0 and `tail` after the
        // instance at 30.0, numbered past the members.
        let mut interface = Interface::from_ssbpart(&[
            0x01, 0x00, 0x00, 0x20, 0x00, 0x00, 0x00, // list length 32
            0x01, 0x01, 0x05, 0x01, 0x01, 0x02, 0x05, 0x04, // go, lim, done, n
            0x1b, 0x04, 0x00, 0x11, 0x04, 0x07, // STAT4 : SFB 4, seven members
            0x01, 0x01, 0x0b, 0x01, 0x01, 0x02, 0x0b, 0x02, // IN, PT, Q, ET
            0x02, 0x04, 0x0b, 0x04, 0x0b, 0x04, // STATE, STIME, ATIME
            0x01, 0x04, 0x04, 0x04, // tail, w
        ]);
        interface.instance_access = Some(InstanceAccess::Ar2Relative);
        crate::name_instances(&mut interface, &crate::Blocks::default());
        let declared = interface
            .declarations
            .iter()
            .map(|declaration| (declaration.name.as_str(), declaration.ty))
            .collect::<Vec<_>>();
        assert_eq!(
            declared[4..],
            [
                ("STAT4", DataType::FbInstance),
                ("STAT12", DataType::Bool),
                ("STAT13", DataType::Word)
            ]
        );
        let decoded = decode(
            &[
                0x79, 0x58, 0x00, 0x40, // A [AR2,P#8.0]
                0x79, 0x58, 0x00, 0x70, // A [AR2,P#14.0]
                0x79, 0xda, 0x00, 0xf0, // = [AR2,P#30.0]
            ],
            &interface,
        );
        let operands = decoded
            .iter()
            .map(|instruction| instruction.operand_text().unwrap_or_default())
            .collect::<Vec<_>>();
        assert_eq!(operands, ["#STAT4.IN", "#STAT4.Q", "#STAT12"]);
    }

    #[test]
    fn each_row_of_a_bool_array_starts_on_a_byte() {
        // Oracle layprobe1 FB 1660: STAT0 `a : ARRAY [0..3, 0..2] OF BOOL`,
        // STAT1 `b : BOOL`, STAT2 `c : ARRAY [1..2, 1..3, 0..1] OF BOOL` at
        // 6, STAT3 `y : INT` at 12.
        let mut interface = Interface::from_ssbpart(&[
            0x01, 0x00, 0x00, 0x22, 0x00, 0x00, 0x00, // list length 34
            0x10, 0x04, 0x02, 0x00, 0x00, 0x03, 0x00, 0x00, 0x00, 0x02, 0x00, 0x01, 0x04, // a
            0x01, 0x04, // b
            0x10, 0x04, 0x03, 0x01, 0x00, 0x02, 0x00, 0x01, 0x00, 0x03, 0x00, 0x00, 0x00, 0x01,
            0x00, 0x01, 0x04, // c
            0x05, 0x04, // y
        ]);
        interface.instance_access = Some(InstanceAccess::Ar2Relative);
        let decoded = decode(
            &[
                0x79, 0x58, 0x00, 0x08, // A [AR2,P#1.0]
                0x79, 0x58, 0x00, 0x1a, // A [AR2,P#3.2]
                0x79, 0xda, 0x00, 0x20, // = [AR2,P#4.0]
                0x79, 0x58, 0x00, 0x48, // A [AR2,P#9.0]
                0x79, 0xda, 0x00, 0x59, // = [AR2,P#11.1]
            ],
            &interface,
        );
        let operands = decoded
            .iter()
            .map(|instruction| instruction.operand_text().unwrap_or_default())
            .collect::<Vec<_>>();
        assert_eq!(
            operands,
            [
                "#STAT0[1, 0]",
                "#STAT0[3, 2]",
                "#STAT1",
                "#STAT2[2, 1, 0]",
                "#STAT2[2, 3, 1]"
            ]
        );
    }

    #[test]
    fn an_array_element_takes_its_size_up_to_its_alignment() {
        // Oracle layprobe1 FB 1661: STAT0 `ARRAY [0..2] OF STRING [3]`,
        // STAT1 INT at 18, STAT2 `ARRAY [1..2, 1..2] OF STRING [1]` at 20,
        // STAT3 INT at 36, STAT4 `STRING [3]` at 38, STAT5 INT at 44.
        let mut interface = Interface::from_ssbpart(&[
            0x01, 0x00, 0x00, 0x21, 0x00, 0x00, 0x00, // list length 33
            0x10, 0x04, 0x01, 0x00, 0x00, 0x02, 0x00, 0x13, 0x04, 0x03, // STAT0
            0x05, 0x04, // STAT1
            0x10, 0x04, 0x02, 0x01, 0x00, 0x02, 0x00, 0x01, 0x00, 0x02, 0x00, 0x13, 0x04,
            0x01, // STAT2
            0x05, 0x04, // STAT3
            0x13, 0x04, 0x03, // STAT4
            0x05, 0x04, // STAT5
        ]);
        interface.instance_access = Some(InstanceAccess::Ar2Relative);
        let decoded = decode(
            &[
                0xbe, 0x5a, 0x00, 0x90, // L [AR2,P#18.0]
                0xbe, 0x5e, 0x01, 0x20, // T [AR2,P#36.0]
                0xbe, 0x5a, 0x01, 0x60, // L [AR2,P#44.0]
                0xfe, 0x03, 0x85, 0x00, 0x00, 0xa0, // LAR1 P#DIX 20.0
                0xfe, 0x03, 0x85, 0x00, 0x01, 0x30, // LAR1 P#DIX 38.0
            ],
            &interface,
        );
        let operands = decoded
            .iter()
            .map(|instruction| instruction.operand_text().unwrap_or_default())
            .collect::<Vec<_>>();
        assert_eq!(
            operands,
            ["#STAT1", "#STAT3", "#STAT5", "P##STAT2", "P##STAT4"]
        );
        let types = ["STAT0", "STAT4"].map(|name| interface.type_names[name].as_str());
        assert_eq!(types, ["ARRAY [0..2] OF STRING [3]", "STRING [3]"]);
    }

    #[test]
    fn keeps_fb_statics_separate_from_temp_storage() {
        let mut interface = Interface::from_ssbpart(&[
            0x01, 0x04, 0x00, 0x08, 0x00, 0x00, 0x00, 0x08, 0x01, 0x08, 0x02, 0x08, 0x04, 0x08,
            0x05,
        ]);
        interface.instance_access = Some(InstanceAccess::Ar2Relative);
        interface.apply_declaration_text(
            "VAR_INPUT\nnewValue : REAL;\nEND_VAR\nVAR_OUTPUT\nresult : REAL;\nEND_VAR\nVAR\nalpha : REAL;\nEND_VAR\nVAR_TEMP\ntempValue : REAL;\nEND_VAR",
        );
        let decoded = decode(
            &[0xbe, 0x5b, 0x00, 0x40, 0x7e, 0x67, 0x00, 0x00],
            &interface,
        );
        assert_eq!(decoded[0].operand_text().as_deref(), Some("#alpha"));
        assert_eq!(decoded[1].operand_text().as_deref(), Some("#tempValue"));
    }
}
