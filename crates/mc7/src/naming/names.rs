//! Interface names in a pass of their own. The opcode groups decide what the
//! bytes are and keep the address (`Operand::Local`, `Operand::Parameter`, an
//! L bit); this pass, the last one before text, replaces the address by the
//! name the interface gives it. Every pass between the scan and this one
//! (call frames, composite access, `OPN DB`, written actuals) sees addresses.
use crate::{
    datatype::fits_width,
    instr::*,
    interface::{InstanceAccess, Interface, MemberSpace},
};

pub(crate) fn name_operands(instructions: &mut [Instr], iface: &Interface) {
    for instruction in instructions {
        match &mut instruction.kind {
            InstrKind::Op {
                mnemonic: mn!("L") | mn!("LAR1") | mn!("LAR2"),
                operand: Some(operand @ Operand::Pointer { .. }),
            } => {
                if let Some(named) = pointer_name(iface, operand) {
                    *operand = named;
                }
            }
            InstrKind::Op {
                operand: Some(operand),
                ..
            }
            | InstrKind::BlockCall { block: operand, .. } => name_operand(operand, iface),
            // The frame passes leave addresses in the actuals.
            InstrKind::Call(call) => {
                for argument in &mut call.args {
                    name_operand(&mut argument.actual, iface);
                }
            }
            InstrKind::Op { operand: None, .. } | InstrKind::Unknown => {}
        }
    }
}

pub(crate) fn name_operand(operand: &mut Operand, iface: &Interface) {
    let named = match operand {
        Operand::MemoryIndirect { via, .. } => return name_operand(via, iface),
        Operand::PointerTo(inner)
        | Operand::Qualified { inner, .. }
        | Operand::InRegister { inner, .. } => {
            return name_operand(inner, iface);
        }
        Operand::Local { width, offset } => Some(local(iface, *width, *offset)),
        Operand::LocalName { offset } => iface.local_name(*offset).map(symbol),
        Operand::Bit {
            area: Area::L,
            byte,
            bit,
        } => iface
            .member_at(MemberSpace::Local, *byte, *bit, |member| {
                fits_width(member.ty, Width::Bit)
            })
            .as_deref()
            .map(symbol),
        Operand::Bit {
            area: Area::Di,
            byte,
            bit,
        } if iface.instance_access == Some(InstanceAccess::Absolute) => {
            instance_name(iface, Width::Bit, *byte, *bit).map(Operand::Symbol)
        }
        Operand::Cell {
            area: Area::Di,
            width,
            offset,
        } if iface.instance_access == Some(InstanceAccess::Absolute) => {
            instance_name(iface, *width, *offset, 0).map(Operand::Symbol)
        }
        Operand::RegisterIndirect {
            area: Some(Area::Di),
            register: AddressRegister::Ar2,
            width,
            byte,
            bit,
        } if iface.instance_access == Some(InstanceAccess::Ar2Relative) => {
            instance_name(iface, *width, *byte, *bit).map(Operand::Symbol)
        }
        Operand::Parameter(parameter) => {
            let name = parameter_name(iface, parameter).map(Operand::Symbol);
            match parameter {
                ParameterRef::FcSlot {
                    section: ParameterSection::BlockDbNumber,
                    ..
                } => name.map(|name| Operand::PointerTo(Box::new(name))),
                _ => name,
            }
        }
        _ => None,
    };
    if let Some(named) = named {
        *operand = named;
    }
}

/// `L P#L 2.0` is `L P##t_s` when a top-level declaration starts at that
/// address: a temporary, or in an FB a formal held by value or a static
/// (`P#DIX`; oracle cat_ptrloc FC 1220 and FB 1221, cat_ptrloc3 FB 1223).
/// `LAR1`/`LAR2` with a pointer constant name it the same way, and a BOOL
/// declaration is named at its bit (`P#L 2.1` is `P##t_c`; cat_larptr FC
/// 1240 and FB 1241, cat_larptr2 FC 1242 and FB 1243). A STRUCT member, an
/// array element in the middle and a byte inside keep the address; so do
/// `P#M` and `P#DBX`.
fn pointer_name(iface: &Interface, operand: &Operand) -> Option<Operand> {
    let Operand::Pointer { area, byte, bit } = *operand else {
        return None;
    };
    let byte = u16::try_from(byte).ok()?;
    let start = match area? {
        Area::L => iface.temp_at(byte, bit),
        Area::Di => iface.instance_at(byte, bit),
        _ => None,
    }?;
    Some(Operand::PointerTo(Box::new(symbol(start.name))))
}

fn symbol(name: &str) -> Operand {
    Operand::Symbol(name.to_owned())
}

/// A local cell names only a declaration or array element with the access
/// width; otherwise the local stays an address (as the STL editor shows an undeclared one).
fn local(iface: &Interface, width: Width, offset: u16) -> Operand {
    if let Some(member) = iface.member_at(MemberSpace::Local, offset, 0, |member| {
        fits_width(member.ty, width)
    }) {
        return symbol(&member);
    }
    Operand::Cell {
        area: Area::L,
        width,
        offset,
    }
}

/// An FB reaches its own formals and statics relative to AR2, which holds
/// the instance's start (`L DIB [AR2,P#1.0]` is `#in_y`, oracle cat_call1
/// FB 601; DIW/DID and the bits likewise).
pub(crate) fn instance_name(iface: &Interface, width: Width, byte: u16, bit: u8) -> Option<String> {
    // An FC's formals are pointers in its call slots; DI there is a plain
    // address (oracle cat_fbv1, FC 1230).
    iface.instance_access?;
    iface.member_at(MemberSpace::Instance, byte, bit, |member| {
        fits_width(member.ty, width)
    })
}

pub(crate) fn parameter_name(iface: &Interface, parameter: &ParameterRef) -> Option<String> {
    match *parameter {
        ParameterRef::FcSlot { slot, section } => {
            Some(iface.positional_symbol(slot, section.prefix()))
        }
        ParameterRef::CallFormal { index } => {
            iface.call_formals().into_iter().nth(index).map(|f| f.name)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Mnemonic;
    use crate::interface::{
        ArrayShape, Bounds, DataType, Declaration, LocalRange, MemberSlot, Section,
    };

    #[test]
    fn code_version1_names_absolute_instance_addresses() {
        let bytes = [
            0x7e, 0x52, 0x00, 0x00, 0x7e, 0x56, 0x00, 0x02, 0x7e, 0x53, 0x00, 0x04, 0x1b, 0x0a,
            0x00, 0x50, 0x00, 0x08, 0x98, 0x01, 0x7e, 0x52, 0x00, 0x0a, 0x13, 0x0c, 0x65, 0x00,
        ];
        let mut absolute = Interface::from_ssbpart(&[
            1, 4, 0, 13, 0, 0, 0, 5, 1, 4, 4, 6, 4, 0x11, 4, 2, 1, 4, 4, 4,
        ]);
        absolute.apply_declaration_text(
            "VAR_INPUT\n in1 : INT;\nEND_VAR\nVAR\n s_w : WORD;\n s_d : DWORD;\n s_s : STRUCT\n  b : BOOL;\n  w : WORD;\n END_STRUCT;\nEND_VAR",
        );
        absolute.instance_access = Some(InstanceAccess::Absolute);
        let named = crate::stl(&bytes, &absolute);
        assert_eq!(
            named.lines().map(str::trim_start).collect::<Vec<_>>(),
            [
                "L #in1", "T #s_w", "L #s_d", "T MD 10", "A #s_s.b", "= M 1.0", "L #s_s.w",
                "T MW 12",
            ]
        );
        absolute.instance_access = None;
        let unnamed = crate::stl(&bytes, &absolute);
        assert_eq!(
            unnamed.lines().map(str::trim_start).collect::<Vec<_>>(),
            [
                "L DIW 0",
                "T DIW 2",
                "L DID 4",
                "T MD 10",
                "A DIX 8.0",
                "= M 1.0",
                "L DIW 10",
                "T MW 12",
            ]
        );
    }

    #[test]
    fn each_address_gets_its_name_or_its_fallback() {
        let declared = Interface {
            instance_access: Some(InstanceAccess::Ar2Relative),
            declarations: vec![Declaration {
                name: "port".into(),
                section: Section::In,
                ty: DataType::Int,
                shape: None,
            }],
            local_names: [(2, "local".into())].into(),
            local_ranges: vec![
                range("local", DataType::Int, 2, 4),
                bool_range("flag", 4, 0),
            ],
            type_names: [
                ("local".into(), "INT".into()),
                ("instance".into(), "BYTE".into()),
            ]
            .into(),
            fb_formals: [(8, "instance".into())].into(),
            fb_formal_ranges: vec![
                range("instance", DataType::Byte, 1, 2),
                bool_range("bit", 2, 3),
            ],
            ..Interface::default()
        };
        let with_locals = Interface {
            local_ranges: {
                let mut ranges = declared.local_ranges.clone();
                ranges.push(LocalRange {
                    bit: None,
                    start: 18,
                    end: 82,
                    name: "t_pad".into(),
                    ty: DataType::Array,
                    array: Some(ArrayShape {
                        dims: vec![Bounds {
                            lower: 0,
                            upper: 63,
                        }],
                        element: DataType::Byte,
                        element_size: 1,
                        header: 0,
                        element_shape: None,
                    }),
                });
                ranges
            },
            ..declared.clone()
        };
        let bare = Interface::default();
        let local = |width, offset| Operand::Local { width, offset };
        let parameter = Operand::Parameter;
        let instance = |width, register, byte, bit| Operand::RegisterIndirect {
            area: Some(Area::Di),
            width,
            register,
            byte,
            bit,
        };
        let rows = [
            (local(Width::Word, 2), &declared, "#local"),
            // Oracle cat_ar2w: the INT at byte 2 is not a byte access.
            (local(Width::Byte, 2), &declared, "LB 2"),
            (local(Width::Word, 4), &declared, "LW 4"),
            (local(Width::Word, 2), &with_locals, "#local"),
            (local(Width::Dword, 2), &with_locals, "LD 2"),
            (local(Width::Word, 6), &with_locals, "LW 6"),
            // cat_lt1 FC 204, cat_call1 FC 515: a byte load names the
            // element of a BYTE array, a word load inside it stays absolute.
            (local(Width::Byte, 20), &with_locals, "#t_pad[2]"),
            (local(Width::Word, 20), &with_locals, "LW 20"),
            (local(Width::Byte, 82), &with_locals, "LB 82"),
            (local(Width::Byte, 3), &bare, "LB 3"),
            (
                Operand::PointerTo(Box::new(Operand::LocalName { offset: 2 })),
                &declared,
                "P##local",
            ),
            (Operand::LocalName { offset: 0 }, &bare, "L 0.0"),
            (
                Operand::Bit {
                    area: Area::L,
                    byte: 4,
                    bit: 0,
                },
                &declared,
                "#flag",
            ),
            (
                Operand::Bit {
                    area: Area::L,
                    byte: 5,
                    bit: 1,
                },
                &declared,
                "L 5.1",
            ),
            (
                parameter(ParameterRef::FcSlot {
                    slot: 0,
                    section: ParameterSection::In,
                }),
                &declared,
                "#port",
            ),
            (
                parameter(ParameterRef::FcSlot {
                    slot: 2,
                    section: ParameterSection::Out,
                }),
                &declared,
                "#OUT2",
            ),
            (
                instance(Width::Byte, AddressRegister::Ar2, 1, 0),
                &declared,
                "#instance",
            ),
            (
                instance(Width::Bit, AddressRegister::Ar2, 2, 3),
                &declared,
                "#bit",
            ),
            (
                instance(Width::Byte, AddressRegister::Ar1, 1, 0),
                &declared,
                "DIB [AR1,P#1.0]",
            ),
            (
                instance(Width::Word, AddressRegister::Ar2, 3, 0),
                &declared,
                "DIW [AR2,P#3.0]",
            ),
            (
                parameter(ParameterRef::CallFormal { index: 0 }),
                &declared,
                "#port",
            ),
        ];
        for (operand, iface, expected) in rows {
            let mut instruction = Instr::op(0, vec![], mn!("L"), Some(operand.clone()));
            name_operands(std::slice::from_mut(&mut instruction), iface);
            assert_eq!(
                instruction.operand_text().as_deref(),
                Some(expected),
                "{operand:?}"
            );
        }
    }

    #[test]
    fn instance_names_require_the_model_and_member_load_width() {
        let mut iface = Interface {
            instance_access: Some(InstanceAccess::Ar2Relative),
            fb_formal_ranges: vec![
                range("in1", DataType::Int, 0, 2),
                range("s_d", DataType::DWord, 2, 6),
                range("s_w", DataType::Word, 6, 8),
                bool_range("s_b", 8, 0),
                range("dbp", DataType::BlockDb, 10, 12),
            ],
            fb_formals: [
                (0, "in1".into()),
                (16, "s_d".into()),
                (48, "s_w".into()),
                (64, "s_b".into()),
                (80, "dbp".into()),
            ]
            .into(),
            type_names: [
                ("in1".into(), "INT".into()),
                ("s_d".into(), "DWORD".into()),
                ("s_w".into(), "WORD".into()),
                ("dbp".into(), "BLOCK_DB".into()),
            ]
            .into(),
            ..Interface::default()
        };
        let rows = [
            (Width::Word, 0, 0, Some("in1")),
            (Width::Dword, 0, 0, None),
            (Width::Byte, 0, 0, None),
            (Width::Dword, 2, 0, Some("s_d")),
            (Width::Word, 2, 0, None),
            (Width::Dword, 6, 0, None),
            (Width::Byte, 2, 0, None),
            (Width::Bit, 8, 0, Some("s_b")),
            (Width::Word, 10, 0, None),
            (Width::Byte, 10, 0, None),
        ];
        for (width, byte, bit, expected) in rows {
            assert_eq!(
                instance_name(&iface, width, byte, bit).as_deref(),
                expected,
                "{width:?} at {byte}.{bit}"
            );
        }
        iface.instance_access = None;
        assert_eq!(instance_name(&iface, Width::Word, 0, 0), None);
    }

    fn range(name: &str, ty: DataType, start: u16, end: u16) -> LocalRange {
        LocalRange {
            bit: None,
            start,
            end,
            name: name.into(),
            ty,
            array: None,
        }
    }

    fn bool_range(name: &str, start: u16, bit: u8) -> LocalRange {
        LocalRange {
            start,
            end: start,
            bit: Some(bit),
            name: name.into(),
            ty: DataType::Bool,
            array: None,
        }
    }

    fn member(
        space: MemberSpace,
        byte: u16,
        bit: Option<u8>,
        ty: DataType,
        path: &str,
    ) -> MemberSlot {
        MemberSlot {
            space,
            root: path.split('.').next().unwrap_or_default().into(),
            byte,
            bit,
            ty,
            size: 0,
            depth: 1,
            array: None,
            placeholder: String::new(),
            path: path.into(),
            named: true,
            of_instance: None,
            recorded: false,
            tree: None,
        }
    }

    fn row(operand: Operand, mnemonic: Mnemonic, iface: &Interface) -> String {
        let mut instruction = Instr::op(0, vec![], mnemonic, Some(operand));
        name_operands(std::slice::from_mut(&mut instruction), iface);
        instruction.operand_text().unwrap_or_default()
    }

    /// Oracle sclview1 FB 998: the SCL compiler's temporaries are undeclared,
    /// and the STL editor shows their addresses, never a positional name.
    #[test]
    fn an_undeclared_local_prints_as_its_address() {
        let bare = Interface::default();
        let local = |width, offset| Operand::Local { width, offset };
        let rows = [
            (mn!("T"), local(Width::Word, 2), "LW 2"),
            (mn!("TAR2"), local(Width::Dword, 8), "LD 8"),
            (mn!("L"), local(Width::Word, 12), "LW 12"),
            (
                mn!("="),
                Operand::Bit {
                    area: Area::L,
                    byte: 0,
                    bit: 1,
                },
                "L 0.1",
            ),
        ];
        for (mnemonic, operand, expected) in rows {
            assert_eq!(
                row(operand.clone(), mnemonic, &bare),
                expected,
                "{operand:?}"
            );
        }
    }

    fn pointer(area: Area, byte: u32, bit: u8) -> Operand {
        Operand::Pointer {
            area: Some(area),
            byte,
            bit,
        }
    }

    /// Oracle cat_ptrloc FC 1220 and cat_ptrloc2 FC 1222: `t_i : INT`,
    /// `t_s : STRUCT b0, b1 : BOOL; w : WORD; d : DWORD`, `t_a : ARRAY [1..3]
    /// OF INT`, `t_r : REAL`.
    fn temporaries() -> Interface {
        let local = |byte, bit, ty, path| member(MemberSpace::Local, byte, bit, ty, path);
        Interface {
            local_names: [(0, "t_i".into()), (2, "t_s".into()), (10, "t_a".into())].into(),
            type_names: [("t_s".into(), "STRUCT".into())].into(),
            local_ranges: vec![
                range("t_i", DataType::Int, 0, 2),
                range("t_s", DataType::Struct, 2, 10),
                range("t_a", DataType::Array, 10, 16),
                range("t_r", DataType::Real, 16, 20),
            ],
            members: vec![
                local(2, Some(0), DataType::Bool, "t_s.b0"),
                local(2, Some(1), DataType::Bool, "t_s.b1"),
                local(4, None, DataType::Word, "t_s.w"),
                local(6, None, DataType::DWord, "t_s.d"),
            ],
            ..Interface::default()
        }
    }

    /// Oracle cat_ptrloc3 FB 1223: `i_s : STRUCT b0 : BOOL; w : WORD` (an
    /// input held by value), statics `s_i : INT`, `s_s : STRUCT b0, b1 :
    /// BOOL; w : WORD; d : DWORD`, `t_s : STRUCT x : BOOL; i : INT` as a
    /// temporary.
    fn instance() -> Interface {
        let at = |byte, bit, ty, path| member(MemberSpace::Instance, byte, bit, ty, path);
        Interface {
            instance_access: Some(InstanceAccess::Ar2Relative),
            fb_static_base: Some(32),
            fb_formals: [(0, "i_s".into())].into(),
            fb_formal_ranges: vec![range("i_s", DataType::Struct, 0, 4)],
            fb_static_names: [(0, "s_i".into()), (2, "s_s".into())].into(),
            fb_static_ranges: vec![
                range("s_i", DataType::Int, 0, 2),
                range("s_s", DataType::Struct, 2, 10),
            ],
            local_names: [(0, "t_s".into())].into(),
            local_ranges: vec![range("t_s", DataType::Struct, 0, 4)],
            members: vec![
                at(0, Some(0), DataType::Bool, "i_s.b0"),
                at(2, None, DataType::Word, "i_s.w"),
                at(6, Some(0), DataType::Bool, "s_s.b0"),
                at(6, Some(1), DataType::Bool, "s_s.b1"),
                at(8, None, DataType::Word, "s_s.w"),
                at(10, None, DataType::DWord, "s_s.d"),
                member(MemberSpace::Local, 0, Some(0), DataType::Bool, "t_s.x"),
                member(MemberSpace::Local, 2, None, DataType::Int, "t_s.i"),
            ],
            ..Interface::default()
        }
    }

    #[test]
    fn a_pointer_constant_names_a_declaration_that_starts_there() {
        let (fc, fb) = (temporaries(), instance());
        let rows = [
            (pointer(Area::L, 0, 0), &fc, "P##t_i"),
            (pointer(Area::L, 2, 0), &fc, "P##t_s"),
            (pointer(Area::L, 10, 0), &fc, "P##t_a"),
            (pointer(Area::L, 16, 0), &fc, "P##t_r"),
            // A STRUCT member, an element in the middle, a byte inside.
            (pointer(Area::L, 4, 0), &fc, "P#L 4.0"),
            (pointer(Area::L, 2, 1), &fc, "P#L 2.1"),
            (pointer(Area::L, 12, 0), &fc, "P#L 12.0"),
            (pointer(Area::L, 3, 0), &fc, "P#L 3.0"),
            // FB 1223: formals held by value and statics are DI offsets.
            (pointer(Area::Di, 0, 0), &fb, "P##i_s"),
            (pointer(Area::Di, 4, 0), &fb, "P##s_i"),
            (pointer(Area::Di, 6, 0), &fb, "P##s_s"),
            (pointer(Area::Di, 8, 0), &fb, "P#DIX 8.0"),
            (pointer(Area::L, 0, 0), &fb, "P##t_s"),
            (pointer(Area::M, 2, 0), &fc, "P#M 2.0"),
            (pointer(Area::Db, 2, 0), &fc, "P#DBX 2.0"),
        ];
        for (operand, iface, expected) in rows {
            assert_eq!(
                row(operand.clone(), mn!("L"), iface),
                expected,
                "{operand:?}"
            );
        }
    }

    /// Oracle cat_larptr2 FC 1242 (`t_i : INT; t_b, t_c : BOOL; t_r :
    /// ARRAY [0..3] OF WORD`) and FB 1243 (`i_i : INT; i_b : BOOL` in,
    /// `s_r : ARRAY [0..3] OF WORD` static), cat_larptr FC 1240.
    #[test]
    fn lar_and_bool_pointer_constants_name_the_declaration_too() {
        let fc = Interface {
            local_ranges: vec![
                range("t_i", DataType::Int, 0, 2),
                bool_range("t_b", 2, 0),
                bool_range("t_c", 2, 1),
                range("t_r", DataType::Array, 4, 12),
            ],
            ..Interface::default()
        };
        let fb = Interface {
            instance_access: Some(InstanceAccess::Ar2Relative),
            fb_static_base: Some(32),
            fb_formal_ranges: vec![range("i_i", DataType::Int, 0, 2), bool_range("i_b", 2, 0)],
            fb_static_ranges: vec![range("s_r", DataType::Array, 0, 8)],
            ..Interface::default()
        };
        let rows = [
            (mn!("L"), pointer(Area::L, 2, 0), &fc, "P##t_b"),
            (mn!("L"), pointer(Area::L, 2, 1), &fc, "P##t_c"),
            (mn!("L"), pointer(Area::L, 4, 0), &fc, "P##t_r"),
            (mn!("LAR1"), pointer(Area::L, 2, 1), &fc, "P##t_c"),
            (mn!("LAR2"), pointer(Area::L, 0, 0), &fc, "P##t_i"),
            (mn!("LAR2"), pointer(Area::L, 6, 0), &fc, "P#L 6.0"),
            (mn!("LAR1"), pointer(Area::L, 1, 0), &fc, "P#L 1.0"),
            (mn!("LAR1"), pointer(Area::M, 2, 0), &fc, "P#M 2.0"),
            (mn!("L"), pointer(Area::Di, 2, 0), &fb, "P##i_b"),
            (mn!("L"), pointer(Area::Di, 4, 0), &fb, "P##s_r"),
            (mn!("LAR1"), pointer(Area::Di, 0, 0), &fb, "P##i_i"),
            (mn!("LAR2"), pointer(Area::Di, 6, 0), &fb, "P#DIX 6.0"),
        ];
        for (mnemonic, operand, iface, expected) in rows {
            assert_eq!(
                row(operand.clone(), mnemonic, iface),
                expected,
                "{mnemonic} {operand:?}"
            );
        }
    }

    #[test]
    fn a_member_of_a_temporary_struct_is_named_when_the_width_fits() {
        let fc = temporaries();
        let local = |width, offset| Operand::Local { width, offset };
        let bit = |byte, bit| Operand::Bit {
            area: Area::L,
            byte,
            bit,
        };
        let rows = [
            (local(Width::Word, 4), "#t_s.w"),
            (local(Width::Dword, 6), "#t_s.d"),
            (bit(2, 0), "#t_s.b0"),
            (bit(2, 1), "#t_s.b1"),
            // Not one member: the address stays.
            (local(Width::Dword, 4), "LD 4"),
            (local(Width::Byte, 4), "LB 4"),
            (local(Width::Word, 6), "LW 6"),
            (bit(4, 3), "L 4.3"),
        ];
        for (operand, expected) in rows {
            assert_eq!(row(operand.clone(), mn!("L"), &fc), expected, "{operand:?}");
        }
    }

    #[test]
    fn a_member_of_an_instance_struct_is_named_not_its_struct() {
        let fb = instance();
        let at = |width, byte, bit| Operand::RegisterIndirect {
            area: Some(Area::Di),
            width,
            register: AddressRegister::Ar2,
            byte,
            bit,
        };
        let rows = [
            (at(Width::Word, 8, 0), "#s_s.w"),
            (at(Width::Dword, 10, 0), "#s_s.d"),
            (at(Width::Bit, 6, 0), "#s_s.b0"),
            (at(Width::Bit, 6, 1), "#s_s.b1"),
            (at(Width::Word, 2, 0), "#i_s.w"),
            (at(Width::Bit, 0, 0), "#i_s.b0"),
            // The first byte of the STRUCT is a BOOL; a word there is no
            // member and no `#s_s` either (cat_ptrloc3 printed `L #s_s`).
            (at(Width::Word, 6, 0), "DIW [AR2,P#6.0]"),
            (at(Width::Dword, 8, 0), "DID [AR2,P#8.0]"),
            (at(Width::Word, 0, 0), "DIW [AR2,P#0.0]"),
            // A scalar static still answers to its name.
            (at(Width::Word, 4, 0), "#s_i"),
        ];
        for (operand, expected) in rows {
            assert_eq!(row(operand.clone(), mn!("L"), &fb), expected, "{operand:?}");
        }
        let local = Operand::Local {
            width: Width::Word,
            offset: 2,
        };
        assert_eq!(row(local, mn!("L"), &fb), "#t_s.i");
    }

    #[test]
    fn fc_does_not_name_instance_accesses_and_names_local_address_register_cells() {
        let iface = Interface {
            declarations: vec![
                Declaration {
                    name: "i_x".into(),
                    section: Section::In,
                    ty: DataType::Int,
                    shape: None,
                },
                Declaration {
                    name: "i_y".into(),
                    section: Section::In,
                    ty: DataType::DInt,
                    shape: None,
                },
                Declaration {
                    name: "t_d".into(),
                    section: Section::Temp,
                    ty: DataType::DWord,
                    shape: None,
                },
                Declaration {
                    name: "t_p".into(),
                    section: Section::Temp,
                    ty: DataType::DWord,
                    shape: None,
                },
                Declaration {
                    name: "t_i".into(),
                    section: Section::Temp,
                    ty: DataType::Int,
                    shape: None,
                },
            ],
            local_names: [(0, "t_d".into()), (4, "t_p".into()), (8, "t_i".into())].into(),
            local_ranges: vec![
                range("t_d", DataType::DWord, 0, 4),
                range("t_p", DataType::DWord, 4, 8),
                range("t_i", DataType::Int, 8, 10),
            ],
            type_names: [
                ("t_d".into(), "DWORD".into()),
                ("t_p".into(), "DWORD".into()),
                ("t_i".into(), "INT".into()),
            ]
            .into(),
            fb_formals: [(0, "i_x".into()), (16, "i_y".into())].into(),
            ..Interface::default()
        };
        let code = [
            0xfe, 0x63, 0, 0, 0xfe, 0x67, 0, 4, 0xfe, 0x6b, 0, 0, 0xfe, 0x6f, 0, 4, 0xbe, 0x5b, 0,
            0, 0xbe, 0x5f, 0, 0x20, 0xbe, 0x5a, 0, 0x10, 0x7e, 0x66, 0, 8, 0x79, 0x58, 0, 1, 0x98,
            1, 0x65, 0,
        ];
        let actual = crate::decode::tests::lines(&code, &iface);
        assert_eq!(
            actual,
            [
                "LAR1 #t_d",
                "TAR1 #t_p",
                "LAR2 #t_d",
                "TAR2 #t_p",
                "L DID [AR2,P#0.0]",
                "T DID [AR2,P#4.0]",
                "L DIW [AR2,P#2.0]",
                "T #t_i",
                "A DIX [AR2,P#0.1]",
                "= M 1.0",
            ]
        );
    }
}
