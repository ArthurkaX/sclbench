//! Collapse of the access macros S7-SCL emits for members of a composite
//! formal: `BLD 5`, then `L P##formal`, two `LAR1` and an access through AR1
//! with the member's offset. The macro becomes one access to `#member`; the
//! address arithmetic around it is dropped.

use crate::{
    InstanceAccess, Mnemonic, datatype::fits_width, instr::*, interface::Interface,
    names::parameter_name,
};

/// Collapse each independently delimited `BLD 5` macro. Instructions between
/// macros are ordinary code, even when they address local cells.
pub(crate) fn collapse_composite_access(instructions: Vec<Instr>, iface: &Interface) -> Vec<Instr> {
    let mut output = Vec::with_capacity(instructions.len());
    let mut index = 0;
    while index < instructions.len() {
        if !is_marker(&instructions[index]) {
            output.push(instructions[index].clone());
            index += 1;
            continue;
        }
        let end = (index + 1..instructions.len())
            .find(|&at| is_marker(&instructions[at]))
            .unwrap_or(instructions.len());
        if let Some((member_at_index, member)) =
            matched_member(&instructions[index + 1..end], iface)
        {
            let macro_end = index + 1 + member_at_index;
            let mut replacement = instructions[macro_end].clone();
            // The access carries the bytes of the whole macro it stands for.
            replacement.offset = instructions[index].offset;
            replacement.bytes = instructions[index..=macro_end]
                .iter()
                .flat_map(|instruction| instruction.bytes.iter().copied())
                .collect();
            if let InstrKind::Op { operand, .. } = &mut replacement.kind {
                *operand = Some(member);
            }
            replacement.label =
                Labels::joined(instructions[index].label.clone(), replacement.label.take());
            output.push(replacement);
            index += member_at_index + 2;
        } else {
            output.extend(instructions[index..end].iter().cloned());
            index = end;
        }
    }
    output
}

fn matched_member(instructions: &[Instr], iface: &Interface) -> Option<(usize, Operand)> {
    match recognize_shape(instructions, iface)? {
        Shape::FcFormal {
            access_index,
            root,
            access,
        }
        | Shape::FbInOut {
            access_index,
            root,
            access,
        } => member_operand(access, &root, iface).map(|member| (access_index, member)),
    }
}

enum Shape<'a> {
    FcFormal {
        access_index: usize,
        root: String,
        access: &'a Instr,
    },
    FbInOut {
        access_index: usize,
        root: String,
        access: &'a Instr,
    },
}

struct FbInOutParts<'a> {
    save_accu: &'a Instr,
    tak: &'a Instr,
    save_status: &'a Instr,
    db_word: &'a Instr,
    staged_db: &'a Instr,
    open_db: &'a Instr,
    pointer: &'a Instr,
    load_pointer: &'a Instr,
    restore_status: &'a Instr,
    restore_accu: &'a Instr,
    access: &'a Instr,
}

struct FcFormalParts<'a> {
    save_a: &'a Instr,
    tak: &'a Instr,
    save_b: &'a Instr,
    pointer: &'a Instr,
    first_lar: &'a Instr,
    db_word: &'a Instr,
    staged_db: &'a Instr,
    open_db: &'a Instr,
    pointer_tail: &'a Instr,
    second_lar: &'a Instr,
    restore_b: &'a Instr,
    access: &'a Instr,
}

fn recognize_shape<'a>(instructions: &'a [Instr], iface: &'a Interface) -> Option<Shape<'a>> {
    recognize_fb_inout(instructions, iface).or_else(|| recognize_fc_formal(instructions, iface))
}

fn recognize_fb_inout<'a>(instructions: &'a [Instr], iface: &'a Interface) -> Option<Shape<'a>> {
    match instructions {
        [
            save_accu,
            tak,
            save_status,
            db_word,
            staged_db,
            open_db,
            pointer,
            load_pointer,
            restore_status,
            restore_accu,
            access,
            ..,
        ] if fb_inout_shape(
            FbInOutParts {
                save_accu,
                tak,
                save_status,
                db_word,
                staged_db,
                open_db,
                pointer,
                load_pointer,
                restore_status,
                restore_accu,
                access,
            },
            iface,
        ) =>
        {
            let instance_byte = fb_ar2_byte(db_word)?;
            let root = iface
                .fb_formals
                .get(&instance_byte.checked_mul(8)?)?
                .clone();
            Some(Shape::FbInOut {
                access_index: 10,
                root,
                access,
            })
        }
        _ => None,
    }
}

fn recognize_fc_formal<'a>(instructions: &'a [Instr], iface: &'a Interface) -> Option<Shape<'a>> {
    match instructions {
        [
            save_a,
            tak,
            save_b,
            pointer,
            first_lar,
            db_word,
            staged_db,
            open_db,
            pointer_tail,
            second_lar,
            restore_b,
            access,
            ..,
        ] if pointer_root(pointer, iface)
            .is_some_and(|root| member_operand(access, &root, iface).is_some())
            && fc_formal_shape(
                FcFormalParts {
                    save_a,
                    tak,
                    save_b,
                    pointer,
                    first_lar,
                    db_word,
                    staged_db,
                    open_db,
                    pointer_tail,
                    second_lar,
                    restore_b,
                    access,
                },
                None,
            ) =>
        {
            let root = pointer_root(pointer, iface)?;
            Some(Shape::FcFormal {
                access_index: 11,
                root,
                access,
            })
        }
        [
            save_a,
            tak,
            save_b,
            pointer,
            first_lar,
            db_word,
            staged_db,
            open_db,
            pointer_tail,
            second_lar,
            restore_b,
            restore_a,
            access,
            ..,
        ] if pointer_root(pointer, iface)
            .is_some_and(|root| member_operand(access, &root, iface).is_some())
            && fc_formal_shape(
                FcFormalParts {
                    save_a,
                    tak,
                    save_b,
                    pointer,
                    first_lar,
                    db_word,
                    staged_db,
                    open_db,
                    pointer_tail,
                    second_lar,
                    restore_b,
                    access,
                },
                Some(restore_a),
            ) =>
        {
            let root = pointer_root(pointer, iface)?;
            Some(Shape::FcFormal {
                access_index: 12,
                root,
                access,
            })
        }
        _ => None,
    }
}

fn fb_inout_shape(parts: FbInOutParts<'_>, iface: &Interface) -> bool {
    let FbInOutParts {
        save_accu,
        tak,
        save_status,
        db_word,
        staged_db,
        open_db,
        pointer,
        load_pointer,
        restore_status,
        restore_accu,
        access,
    } = parts;
    let (Some((accu, Width::Dword)), Some((status, Width::Dword))) =
        (local_write(save_accu), local_write(save_status))
    else {
        return false;
    };
    let Some(db_scratch) = local_cell(staged_db, mn!("T"), Width::Word) else {
        return false;
    };
    iface.instance_access == Some(InstanceAccess::Ar2Relative)
        && tak.mnemonic() == Some(mn!("TAK"))
        && fb_ar2_read(db_word, mn!("L"), Width::Word)
        && fb_ar2_read(pointer, mn!("L"), Width::Dword)
        && load_pointer.mnemonic() == Some(mn!("LAR1"))
        && open_db_is_staged(open_db, db_scratch)
        && local_cell(restore_status, mn!("L"), Width::Dword) == Some(status)
        && local_cell(restore_accu, mn!("L"), Width::Dword) == Some(accu)
        && fb_ar2_byte(pointer).is_some_and(|pointer_byte| {
            fb_ar2_byte(db_word).and_then(|byte| byte.checked_add(2)) == Some(pointer_byte)
        })
        && [
            save_accu,
            tak,
            save_status,
            db_word,
            staged_db,
            open_db,
            pointer,
            load_pointer,
            restore_status,
            restore_accu,
            access,
        ]
        .iter()
        .all(|instruction| instruction.label.is_none())
}

fn fc_formal_shape(parts: FcFormalParts<'_>, restore_a: Option<&Instr>) -> bool {
    let FcFormalParts {
        save_a,
        tak,
        save_b,
        pointer,
        first_lar,
        db_word,
        staged_db,
        open_db,
        pointer_tail,
        second_lar,
        restore_b,
        access,
    } = parts;
    let (Some((scratch_a, Width::Dword)), Some((scratch_b, Width::Dword))) =
        (local_write(save_a), local_write(save_b))
    else {
        return false;
    };
    let Some(db_scratch) = local_cell(staged_db, mn!("T"), Width::Word) else {
        return false;
    };
    tak.mnemonic() == Some(mn!("TAK"))
        && first_lar.mnemonic() == Some(mn!("LAR1"))
        && register_indirect(db_word, mn!("L"), Width::Word, 0)
        && open_db_is_staged(open_db, db_scratch)
        && register_indirect(pointer_tail, mn!("L"), Width::Dword, 2)
        && second_lar.mnemonic() == Some(mn!("LAR1"))
        && local_cell(restore_b, mn!("L"), Width::Dword) == Some(scratch_b)
        && restore_a
            .is_none_or(|restore| local_cell(restore, mn!("L"), Width::Dword) == Some(scratch_a))
        && [
            save_a,
            tak,
            save_b,
            pointer,
            first_lar,
            db_word,
            staged_db,
            open_db,
            pointer_tail,
            second_lar,
            restore_b,
            access,
        ]
        .iter()
        .all(|instruction| instruction.label.is_none())
        && restore_a.is_none_or(|restore| restore.label.is_none())
}

fn open_db_is_staged(open_db: &Instr, db_scratch: u16) -> bool {
    matches!(
        open_db.operand(),
        Some(Operand::MemoryIndirect {
            target: IndirectTarget::Block(BlockKind::Db),
            via,
        }) if local_operand(via, Width::Word) == Some(db_scratch)
    )
}

fn fb_ar2_read(instruction: &Instr, mnemonic: Mnemonic, width: Width) -> bool {
    instruction.mnemonic() == Some(mnemonic)
        && matches!(instruction.operand(), Some(Operand::RegisterIndirect { area: Some(Area::Di), width: actual, register: AddressRegister::Ar2, bit: 0, .. }) if *actual == width)
}

fn fb_ar2_byte(instruction: &Instr) -> Option<u16> {
    match instruction.operand()? {
        Operand::RegisterIndirect {
            area: Some(Area::Di),
            register: AddressRegister::Ar2,
            byte,
            bit: 0,
            ..
        } => Some(*byte),
        _ => None,
    }
}

fn local_write(instruction: &Instr) -> Option<(u16, Width)> {
    if instruction.mnemonic() != Some(mn!("T")) {
        return None;
    }
    let operand = instruction.operand()?;
    [Width::Dword, Width::Word]
        .into_iter()
        .find_map(|width| local_operand(operand, width).map(|r| (r, width)))
}

fn local_cell(instruction: &Instr, mnemonic: Mnemonic, width: Width) -> Option<u16> {
    match (instruction.mnemonic(), instruction.operand()) {
        (Some(actual), Some(operand)) if actual == mnemonic => local_operand(operand, width),
        _ => None,
    }
}

fn local_operand(operand: &Operand, width: Width) -> Option<u16> {
    match operand {
        Operand::Cell {
            area: Area::L,
            width: actual,
            offset,
        } if *actual == width => Some(*offset),
        Operand::Local {
            width: actual,
            offset,
            ..
        } if *actual == width => Some(*offset),
        _ => None,
    }
}

fn register_indirect(instruction: &Instr, mnemonic: Mnemonic, width: Width, byte: u16) -> bool {
    instruction.mnemonic() == Some(mnemonic)
        && matches!(instruction.operand(), Some(Operand::RegisterIndirect { area: None, width: actual_width, register: AddressRegister::Ar1, byte: actual_byte, bit: 0 }) if *actual_width == width && *actual_byte == byte)
}

fn is_marker(instruction: &Instr) -> bool {
    instruction.mnemonic() == Some(mn!("BLD"))
        && matches!(
            instruction.operand(),
            Some(Operand::Const(Constant::Int(5 | 18)))
        )
}

/// The formal named by `L P##formal`: the scan leaves it as a typed parameter
/// reference, which the interface resolves.
fn pointer_root(instruction: &Instr, iface: &Interface) -> Option<String> {
    match (instruction.mnemonic()?, instruction.operand()?) {
        (mn!("L"), Operand::PointerTo(inner)) => match inner.as_ref() {
            Operand::Parameter(parameter) => parameter_name(iface, parameter),
            _ => None,
        },
        _ => None,
    }
}

/// The member of `root` that an access through AR1 at its byte and bit
/// offset reaches, as its typed composite operand. The access width must
/// fit the member's type, as for an instance access (oracle cat_ar2w FB
/// 1428): otherwise the macro stays.
fn member_operand(instruction: &Instr, root: &str, iface: &Interface) -> Option<Operand> {
    let Some(Operand::RegisterIndirect {
        register: AddressRegister::Ar1,
        width,
        byte,
        bit,
        ..
    }) = instruction.operand()
    else {
        return None;
    };
    let member =
        iface.pointee_member_parts(root, *byte, *bit, |member| fits_width(member.ty, *width))?;
    Some(Operand::Composite {
        root: member.root,
        suffix: member.suffix,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn op(offset: usize, mnemonic: Mnemonic, operand: Option<Operand>) -> Instr {
        Instr::op(offset, vec![0; 2], mnemonic, operand)
    }

    fn ar1(width: Width, byte: u16, bit: u8) -> Option<Operand> {
        Some(Operand::RegisterIndirect {
            area: None,
            width,
            register: AddressRegister::Ar1,
            byte,
            bit,
        })
    }

    fn macro_body(marker_label: Option<&str>) -> Vec<Instr> {
        let mut marker = op(0, mn!("BLD"), Some(Operand::Const(Constant::Int(5))));
        marker.label = marker_label.map(Labels::from);
        let pointer = Operand::PointerTo(Box::new(Operand::Parameter(ParameterRef::CallFormal {
            index: 0,
        })));
        vec![
            marker,
            op(
                2,
                mn!("T"),
                Some(Operand::Cell {
                    area: Area::L,
                    width: Width::Dword,
                    offset: 2,
                }),
            ),
            op(4, mn!("TAK"), None),
            op(
                6,
                mn!("T"),
                Some(Operand::Cell {
                    area: Area::L,
                    width: Width::Dword,
                    offset: 6,
                }),
            ),
            op(8, mn!("L"), Some(pointer)),
            op(10, mn!("LAR1"), None),
            op(12, mn!("L"), ar1(Width::Word, 0, 0)),
            op(
                14,
                mn!("T"),
                Some(Operand::Cell {
                    area: Area::L,
                    width: Width::Word,
                    offset: 8,
                }),
            ),
            op(
                16,
                mn!("OPN"),
                Some(Operand::MemoryIndirect {
                    target: IndirectTarget::Block(BlockKind::Db),
                    via: Box::new(Operand::Cell {
                        area: Area::L,
                        width: Width::Word,
                        offset: 8,
                    }),
                }),
            ),
            op(18, mn!("L"), ar1(Width::Dword, 2, 0)),
            op(20, mn!("LAR1"), None),
            op(
                22,
                mn!("L"),
                Some(Operand::Cell {
                    area: Area::L,
                    width: Width::Dword,
                    offset: 6,
                }),
            ),
            op(24, mn!("A"), ar1(Width::Bit, 2, 1)),
        ]
    }

    /// `rec : STRUCT a : INT; r0 : BOOL; ready : BOOL END_STRUCT` as an
    /// IN_OUT formal: `ready` is at 2.1 of what the pointer addresses.
    fn iface() -> Interface {
        let mut iface =
            Interface::from_ssbpart(&[1, 0, 0, 9, 0, 0, 0, 0x11, 3, 3, 5, 3, 1, 3, 1, 3]);
        iface.apply_declaration_text(
            "VAR_IN_OUT\n rec : STRUCT\n  a : INT;\n  r0 : BOOL;\n  ready : BOOL;\n END_STRUCT;\nEND_VAR",
        );
        iface
    }

    /// A width that fits no member at that address leaves the macro as
    /// written; the same address with a fitting width collapses.
    #[test]
    fn keeps_the_macro_when_the_width_fits_no_member() {
        let mut body = macro_body(None);
        // The last instruction is a fixture invariant.
        *body.last_mut().expect("the macro has an access") =
            op(24, mn!("L"), ar1(Width::Word, 2, 0));
        let expected = body.iter().map(Instr::text).collect::<Vec<_>>();
        let collapsed = collapse_composite_access(body, &iface());
        let text = collapsed.iter().map(Instr::text).collect::<Vec<_>>();
        assert_eq!(text, expected);
    }

    #[test]
    fn collapses_member_access() {
        let collapsed = collapse_composite_access(macro_body(None), &iface());
        let text = collapsed.iter().map(Instr::text).collect::<Vec<_>>();
        assert_eq!(text, ["A #rec.ready"]);
        assert!(matches!(
            collapsed[0].operand(),
            Some(Operand::Composite { root, suffix }) if root == "rec" && suffix == ".ready"
        ));
        // The access carries the whole macro, marker included: 13 words.
        assert_eq!((collapsed[0].offset, collapsed[0].bytes.len()), (0, 26));
    }

    #[test]
    fn keeps_the_label_of_a_dropped_marker() {
        let collapsed = collapse_composite_access(macro_body(Some("M001")), &iface());
        let text = collapsed.iter().map(Instr::text).collect::<Vec<_>>();
        assert_eq!(text, ["M001: A #rec.ready"]);
    }

    #[test]
    fn labelled_scratch_stays() {
        let mut body = macro_body(None);
        body[5].label = Some("M002".into());
        let expected = body.iter().map(Instr::text).collect::<Vec<_>>();
        let collapsed = collapse_composite_access(body, &iface());
        let text = collapsed.iter().map(Instr::text).collect::<Vec<_>>();
        // A labeled instruction prevents the run from matching as a whole.
        assert_eq!(text, expected);
    }

    #[test]
    fn local_loads_between_macro_runs_are_preserved() {
        let mut code = macro_body(None);
        code.push(op(
            14,
            mn!("L"),
            Some(Operand::Cell {
                area: Area::L,
                width: Width::Word,
                offset: 2,
            }),
        ));
        code.extend(macro_body(None).into_iter().map(|mut i| {
            i.offset += 14;
            i
        }));
        let text = collapse_composite_access(code, &iface())
            .iter()
            .map(Instr::text)
            .collect::<Vec<_>>();
        assert_eq!(text, ["A #rec.ready", "L LW 2", "A #rec.ready"]);
    }

    /// Oracle cat_compw FC1240: each member access has its own BLD 5; the
    /// ordinary `L LW 2` after the access is outside that run and survives.
    #[test]
    fn fc1240_bld5_run_keeps_a_following_word_load_with_named_and_positional_temps() {
        let code = [
            0x7e, 0x61, 0, 0, 0x10, 0x05, 0x7e, 0x67, 0, 0x0a, 0x70, 0x02, 0x7e, 0x67, 0, 0x0e,
            0xfb, 0xcb, 0, 4, 0xfe, 4, 0xfb, 2, 0, 0, 0x7e, 0x66, 0, 8, 0xfb, 0x68, 0, 8, 0xfb, 3,
            0, 0x10, 0xfe, 4, 0x7e, 0x63, 0, 0x0e, 0x7e, 0x63, 0, 0x0a, 0xfb, 5, 0, 0, 0x7e, 0x62,
            0, 2,
        ];
        let ssbpart = [
            1, 0, 0, 0x1a, 0, 0, 0, 0x11, 1, 2, 2, 1, 4, 1, 0x11, 2, 4, 2, 2, 2, 2, 4, 2, 6, 2, 2,
            5, 2, 5, 4, 5, 6, 5, 0,
        ];
        let declaration = "VAR_INPUT\n i_s : STRUCT\n  a : BYTE;\n  c : WORD;\n END_STRUCT;\nEND_VAR\nVAR_OUTPUT\n o_s : STRUCT\n  a : BYTE;\n  b : BYTE;\n  c : WORD;\n  d : DWORD;\n END_STRUCT;\nEND_VAR\nVAR_TEMP\n t_b0 : BYTE;\n t_b1 : BYTE;\n t_w : WORD;\n t_d : DWORD;\nEND_VAR";
        let mut named = crate::Interface::from_ssbpart(&ssbpart);
        named.apply_declaration_text(declaration);
        let lines = crate::decode::tests::lines(&code, &named);
        assert_eq!(lines, ["L #t_b0", "T #o_s.a", "L #t_w"]);
        let positional = crate::Interface::from_ssbpart(&ssbpart);
        let lines = crate::decode::tests::lines(&code, &positional);
        assert!(
            lines.last().is_some_and(|line| line.starts_with("L #TEMP")),
            "{lines:?}"
        );
    }

    /// Rows are `(SSBPART, declaration text, code, expected instruction)`.
    #[test]
    fn bld5_access_macros_collapse_to_the_member_path() {
        const MACRO_HEAD: [u8; 40] = [
            0x10, 0x05, 0x7e, 0x67, 0x00, 0x02, 0x70, 0x02, 0x7e, 0x67, 0x00, 0x06, 0xfb, 0xcb,
            0x00, 0x02, 0xfe, 0x04, 0xfb, 0x02, 0x00, 0x00, 0x7e, 0x66, 0x00, 0x00, 0xfb, 0x68,
            0x00, 0x00, 0xfb, 0x03, 0x00, 0x10, 0xfe, 0x04, 0x7e, 0x63, 0x00, 0x06,
        ];
        let struct_member = [
            &MACRO_HEAD[..],
            &[0x7e, 0x63, 0x00, 0x02, 0xfb, 0x10, 0x00, 0x00],
        ]
        .concat();
        let array_element = [
            &MACRO_HEAD[..],
            &[0x7e, 0x63, 0x00, 0x02, 0xfb, 0x02, 0x00, 0x10],
        ]
        .concat();
        let cases: &[(&[u8], &str, &[u8], &str)] = &[
            (
                &[
                    1, 0, 0, 17, 0, 0, 0, 0x11, 3, 2, 0x11, 3, 3, 1, 3, 1, 3, 4, 3, 0x11, 3, 1, 4,
                    3,
                ],
                "VAR_IN_OUT\n io_x : STRUCT\n  state : STRUCT\n   b0 : BOOL;\n   b1 : BOOL;\n   w : WORD;\n  END_STRUCT;\n  status : STRUCT\n   w2 : WORD;\n  END_STRUCT;\n END_STRUCT;\nEND_VAR",
                &struct_member,
                "A #io_x.state.b0",
            ),
            (
                &[
                    1, 0, 0, 12, 0, 0, 0, 0x10, 3, 1, 0, 0, 2, 0, 0x11, 3, 1, 4, 3, 0,
                ],
                "VAR_IN_OUT\n io_a : ARRAY [0 .. 2] OF STRUCT\n  w : WORD;\n END_STRUCT;\nEND_VAR",
                &array_element,
                "L #io_a[1].w",
            ),
        ];
        for (ssbpart, declaration, code, expected) in cases {
            let mut interface = crate::Interface::from_ssbpart(ssbpart);
            interface.apply_declaration_text(declaration);
            assert_eq!(crate::decode::tests::lines(code, &interface), [*expected]);
        }
    }

    /// Oracle cat_fbio FB 1270, with the instance pointer staged through
    /// `DIW 2` and `DID 4` before the AR1 member access.
    #[test]
    fn bld18_fb_inout_member_accesses_collapse() {
        const HEAD: [u8; 38] = [
            0x10, 0x12, 0x7e, 0x67, 0, 6, 0x70, 2, 0x7e, 0x67, 0, 10, 0xbe, 0x5a, 0, 0x10, 0x7e,
            0x66, 0, 14, 0xfb, 0x68, 0, 14, 0xbe, 0x5b, 0, 0x20, 0xfe, 4, 0x7e, 0x63, 0, 10, 0x7e,
            0x63, 0, 6,
        ];
        let cases: &[(&[u8], &str)] = &[
            (&[0xfb, 0x11, 0, 0], "AN #io_s.b0"),
            (&[0xfb, 0x21, 0, 1], "R #io_s.b1"),
            (&[0xfb, 2, 0, 0x10], "L #io_s.w"),
            (&[0xfb, 6, 0, 0x10], "T #io_s.w"),
            (&[0xfb, 7, 0, 0x20], "T #io_s.d"),
            (&[0xfb, 3, 0, 0x20], "L #io_s.d"),
        ];
        let ssbpart = [
            1, 0, 0, 0x13, 0, 0, 0, 5, 1, 0x11, 3, 4, 1, 3, 1, 3, 4, 3, 6, 3, 4, 4, 4, 5, 6, 5,
        ];
        let declaration = "VAR_IN_OUT\n io_s : STRUCT\n  b0 : BOOL;\n  b1 : BOOL;\n  w : WORD;\n  d : DWORD;\n END_STRUCT;\nEND_VAR\nVAR_TEMP\n t_w : WORD;\n t_d : DWORD;\nEND_VAR";
        let mut interface = crate::Interface::from_ssbpart(&ssbpart);
        interface.instance_access = Some(crate::InstanceAccess::Ar2Relative);
        interface.apply_declaration_text(declaration);
        for (access, expected) in cases {
            let code = [HEAD.as_slice(), *access].concat();
            assert_eq!(crate::decode::tests::lines(&code, &interface), [*expected]);
        }
    }
}
