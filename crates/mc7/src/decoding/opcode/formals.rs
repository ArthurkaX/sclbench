//! Rules that need the block interface to know what the bytes are: FB BOOL
//! stores, FC formals and named locals. They run before the field groups,
//! because the same bytes without a declaration belong to a field group.
//! An FB's AR2-relative accesses (`A DIX [AR2,..]`) need no rule here: the
//! names pass names them.

use super::Decoded;
use crate::{instr::*, interface::*};

pub(super) fn rule(tail: &[u8], iface: &Interface) -> Option<Decoded> {
    local_tar(tail, iface)
        .or_else(|| local_load(tail))
        .or_else(|| pointer_formal(tail, iface))
        .or_else(|| bool_store_formal(tail, iface))
        .or_else(|| formal_slot(tail, iface))
}

fn local_tar(tail: &[u8], iface: &Interface) -> Option<Decoded> {
    // TAR1/TAR2 to the first local double word name it (legacy rule).
    if let [0xfe, operation @ (0x67 | 0x6f), 0x00, 0x00, ..] = *tail
        && iface.local_name(0).is_some()
    {
        let mnemonic = if operation == 0x67 {
            mn!("TAR1")
        } else {
            mn!("TAR2")
        };
        return Some(Decoded::typed(
            4,
            mnemonic,
            Operand::LocalName { offset: 0 },
        ));
    }
    None
}

fn pointer_formal(tail: &[u8], iface: &Interface) -> Option<Decoded> {
    if let [0xfb, 0xcb, hi, lo] = tail.get(..4).unwrap_or(&[]) {
        let parameter = u16::from_be_bytes([*hi, *lo]);
        let index = (parameter / 2).wrapping_sub(1) as usize;
        if parameter >= 2 && parameter.is_multiple_of(2) && index < iface.call_formals().len() {
            let formal = Operand::Parameter(ParameterRef::CallFormal { index });
            return Some(Decoded::typed(
                4,
                mn!("L"),
                Operand::PointerTo(Box::new(formal)),
            ));
        }
    }
    None
}

fn bool_store_formal(tail: &[u8], iface: &Interface) -> Option<Decoded> {
    if let [0xfb, 0x92, hi, lo] = tail.get(..4).unwrap_or(&[]) {
        let parameter = u16::from_be_bytes([*hi, *lo]);
        // FC BOOL OUT and IN_OUT stores: the formal's two-byte parameter
        // slot is the operand. An FB stores its formals through DI, never
        // through this word; reading it as an instance bit named an FC's
        // `#OUT3` as `DIX 4.0`.
        if let Some(index) = parameter
            .checked_div(2)
            .and_then(|slot| slot.checked_sub(1))
            && let Some(declaration) = iface.declarations.get(index as usize)
            && declaration.section.is_formal()
            && declaration.ty == DataType::Bool
        {
            let section = match declaration.section {
                Section::In => ParameterSection::In,
                Section::Out => ParameterSection::Out,
                _ => ParameterSection::Io,
            };
            return Some(Decoded::typed(
                4,
                mn!("="),
                Operand::Parameter(ParameterRef::FcSlot {
                    slot: index as usize,
                    section,
                }),
            ));
        }
    }
    None
}

/// The FC formal index of a two-byte parameter slot (`02` is the first).
fn slot_index(hi: u8, lo: u8) -> usize {
    (u16::from_be_bytes([hi, lo]) / 2).saturating_sub(1) as usize
}

/// FC formals addressed by their parameter slot: `FB C1–C3` L (IO, IN, IN),
/// `FB C5` T OUT, `FB C6/C7` T IO, `FB D8` OPN of a block parameter, and bit
/// operations on a BOOL formal, one operation byte per operation with the
/// negated twin next to it: 80 A, 81 AN, 82 O, 83 ON, 84 X, 85 XN, 90 S,
/// 91 R, 92 =. Aligned corpus examples recorded in the oracle notes.
///
/// Two more only the SCL compiler writes, for a BLOCK_DB input: `FB CA`
/// loads the DB's number, `BLOCK_DB_TO_WORD(dbp)` (oracle lift92 FC
/// 2960), and `FB D9` opens it in the DI register, for the second DB of a
/// statement: `WORD_TO_BLOCK_DB(w).DX[0, 1] AND dbp.DX[1, 0]` is `OPN DB
/// [LW 2]; A DBX 0.1; FB D9 00 02; A DIX 1.0` (FC 2964). STEP 7's own text
/// of `FB CA` is `L P##dbp` (oracle run pr1123u, blocks without declaration
/// text); the operand stays a formal slot for the lifter and only the
/// section marks the pointer form. STEP 7 prints `FB D9` as `OPN #dbp`,
/// with no DI (oracle lift92 unlinked, FC 2964); `OPN DI #dbp` does not
/// compile (lift92a FC 2971).
fn formal_slot(tail: &[u8], iface: &Interface) -> Option<Decoded> {
    let [0xfb, operation, hi, lo, ..] = *tail else {
        return None;
    };
    // `FB D2` of a declared BLOCK_FB formal is `UC #formal`. Only the
    // BLOCK_FB input form has bytes; other formal types and conditional
    // calls stay Unknown. The compiled frames are the evidence, and the
    // import into STEP 7 compiled such calls back to the same code; there
    // is no STEP 7 text oracle.
    if operation == 0xd2 {
        let parameter = u16::from_be_bytes([hi, lo]);
        if parameter < 2 || !parameter.is_multiple_of(2) {
            return None;
        }
        let slot = slot_index(hi, lo);
        let declaration = iface.declarations.get(slot)?;
        if declaration.section == Section::In && declaration.ty == DataType::BlockFb {
            return Some(Decoded::typed(
                4,
                mn!("UC"),
                Operand::Parameter(ParameterRef::FcSlot {
                    slot,
                    section: ParameterSection::In,
                }),
            ));
        }
        return None;
    }
    use ParameterSection::{In, Io, Out};
    let (mnemonic, section) = match operation {
        0xc1 => (mn!("L"), Io),
        0xc2 | 0xc3 => (mn!("L"), In),
        0xc5 => (mn!("T"), Out),
        0xc6 | 0xc7 => (mn!("T"), Io),
        0xca => (mn!("L"), ParameterSection::BlockDbNumber),
        0xd8 | 0xd9 => (mn!("OPN"), Io),
        0x80 => (mn!("A"), Io),
        0x81 => (mn!("AN"), Io),
        0x82 => (mn!("O"), Io),
        0x83 => (mn!("ON"), Io),
        0x84 => (mn!("X"), Io),
        0x85 => (mn!("XN"), Io),
        0x90 => (mn!("S"), Io),
        0x91 => (mn!("R"), Io),
        0x92 => (mn!("="), Io),
        _ => return None,
    };
    let slot = slot_index(hi, lo);
    // The slot is two bytes wide; only a BOOL formal has a bit to operate
    // on, so a slot the block declares as anything else is not a bit
    // operation. Without declarations the slot number is all there is.
    let bit_operation = matches!(operation, 0x80..=0x85 | 0x90..=0x92);
    let boolean = iface.declarations.is_empty()
        || iface
            .declarations
            .get(slot)
            .is_some_and(|d| d.section.is_formal() && d.ty == DataType::Bool);
    let formal = Operand::Parameter(ParameterRef::FcSlot { slot, section });
    let operand = if operation == 0xd9 {
        Operand::InRegister {
            kind: BlockKind::Di,
            inner: Box::new(formal),
        }
    } else {
        formal
    };
    (!bit_operation || boolean).then(|| Decoded::typed(4, mnemonic, operand))
}

/// `L`/`T` of a local cell, named by the names pass (its name or the raw
/// cell).
fn local_load(tail: &[u8]) -> Option<Decoded> {
    match *tail {
        [0x7e, area @ (0x63 | 0x65..=0x67), hi, lo, ..] => {
            let mnemonic = if area == 0x63 { mn!("L") } else { mn!("T") };
            let width = match area {
                0x65 => Width::Byte,
                0x66 => Width::Word,
                _ => Width::Dword,
            };
            let operand = Operand::local(width, u16::from_be_bytes([hi, lo]));
            Some(Decoded::typed(4, mnemonic, operand))
        }
        [0x7e, area @ (0x61 | 0x62), hi, lo, ..] => {
            let width = if area == 0x61 {
                Width::Byte
            } else {
                Width::Word
            };
            let offset = u16::from_be_bytes([hi, lo]);
            let operand = Operand::local(width, offset);
            Some(Decoded::typed(4, mn!("L"), operand))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::render_with;
    use crate::interface::*;

    fn text(bytes: &[u8], iface: &Interface) -> String {
        let decoded = super::rule(bytes, iface).expect("a local-word block access");
        let mut instruction =
            crate::instr::Instr::op(0, bytes.to_vec(), decoded.mnemonic, decoded.operand);
        crate::names::name_operands(std::slice::from_mut(&mut instruction), iface);
        instruction.text()
    }

    #[test]
    fn fc_formals_are_addressed_by_their_parameter_slot() {
        let cases: &[(&[u8], &str)] = &[
            (&[0xfb, 0xc1, 0x00, 0x02], "L #IO0"),
            (&[0xfb, 0xc2, 0x00, 0x04], "L #IN1"),
            (&[0xfb, 0xc5, 0x00, 0x06], "T #OUT2"),
            (&[0xfb, 0xc7, 0x00, 0x02], "T #IO0"),
            (&[0xfb, 0xd8, 0x00, 0x02], "OPN #IO0"),
            (&[0xfb, 0xd9, 0x00, 0x02], "OPN #IO0"),
            (&[0xfb, 0xca, 0x00, 0x02], "L P##IO0"),
            (&[0xfb, 0x80, 0x00, 0x02], "A #IO0"),
            (&[0xfb, 0x85, 0x00, 0x04], "XN #IO1"),
            (&[0xfb, 0x92, 0x00, 0x06], "= #IO2"),
        ];
        for (bytes, expected) in cases {
            assert_eq!(text(bytes, &Interface::default()), *expected);
        }
        // A slot declared as no BOOL formal has no bit to operate on.
        let declaration = |name: &str, ty| Declaration {
            name: name.to_owned(),
            section: Section::In,
            ty,
            shape: None,
        };
        let declared = Interface {
            declarations: vec![
                declaration("x", DataType::Bool),
                declaration("n", DataType::Int),
            ],
            ..Interface::default()
        };
        assert_eq!(text(&[0xfb, 0x80, 0x00, 0x02], &declared), "A #x");
        assert_eq!(text(&[0xfb, 0xc2, 0x00, 0x04], &declared), "L #n");
        // FB CA of a BLOCK_DB formal (STEP 7's text, oracle run pr1123u).
        assert_eq!(text(&[0xfb, 0xca, 0x00, 0x04], &declared), "L P##n");
        assert_eq!(super::rule(&[0xfb, 0x80, 0x00, 0x04], &declared), None);
    }

    #[test]
    fn local_cells_without_a_declaration_are_addresses() {
        let cases: &[(&[u8], &str)] = &[
            (&[0x7e, 0x61, 0x00, 0x03], "L LB 3"),
            (&[0x7e, 0x61, 0x00, 0x01], "L LB 1"),
            (&[0x7e, 0x62, 0x00, 0x01], "L LW 1"),
            (&[0xfb, 0x83, 0x00, 0x04], "ON #IO1"),
        ];
        for (bytes, expected) in cases {
            assert_eq!(
                render_with(bytes, &Interface::default()),
                *expected,
                "{bytes:02X?}"
            );
        }
    }

    /// Rows are `(SSBPART of the block, instruction bytes, expected text)`.
    #[test]
    fn interface_names_what_the_instruction_bytes_address() {
        const TEMPS: &[u8] = &[
            0x01, 0x00, 0x00, 0x08, 0x00, 0x00, 0x00, 0x05, 0x01, 0x05, 0x01, 0x05, 0x05, 0x05,
            0x05, 0x4e,
        ];
        const BYTE_TEMP: &[u8] = &[1, 0, 0, 4, 0, 0, 0, 2, 5, 2, 5];
        const WORD_TEMP: &[u8] = &[1, 0, 0, 10, 0, 0, 0, 1, 3, 1, 5, 5, 5, 5, 5, 5, 5];
        const FB_STATICS: &[u8] = &[
            0x01, 0x00, 0x00, 0x08, 0x00, 0x00, 0x00, 0x05, 0x01, 0x08, 0x01, 0x05, 0x04, 0x08,
            0x04, 0x00,
        ];
        const INPUT_ONLY: &[u8] = &[1, 0, 0, 2, 0, 0, 0, 5, 1];
        const MIXED: &[u8] = &[
            1, 0, 0, 19, 0, 0, 0, 1, 1, 5, 1, 1, 2, 7, 3, 5, 4, 16, 4, 1, 0, 0, 2, 0, 5, 4,
        ];
        const BOOL_RETURN: &[u8] = &[1, 0, 0, 6, 0, 0, 0, 1, 1, 1, 1, 1, 6, 0];
        const POINTER_FORMALS: &[u8] = &[
            1, 0, 0, 24, 0, 0, 0, 5, 1, 0x16, 1, 0x14, 1, 0x10, 1, 1, 1, 0, 2, 0, 5, 1, 0x11, 1, 2,
            5, 1, 7, 1, 0x0e, 1, 0,
        ];
        const BOOL_OUT: &[u8] = &[1, 0, 0, 2, 0, 0, 0, 1, 2, 0];
        const BOOL_INOUT: &[u8] = &[1, 0, 0, 2, 0, 0, 0, 1, 3, 0];
        const INT_OUT: &[u8] = &[1, 0, 0, 2, 0, 0, 0, 5, 2, 0];
        const BYTE_OUT: &[u8] = &[1, 0, 0, 2, 0, 0, 0, 2, 2, 0];
        const BYTE_INOUT: &[u8] = &[1, 0, 0, 2, 0, 0, 0, 2, 3, 0];
        // Probe: `S #OUT0; R #OUT1` = FB 90 00 02 / FB 91 00 04 in a block
        // whose SSBPART has only outputs, `OPN #IN1` = FB D8 00 02 for the
        // second input, and `A #IN2` past an INT keeps its own slot.
        const OUTPUTS: &[u8] = &[1, 0, 0, 4, 0, 0, 0, 1, 2, 1, 2, 0];
        // BOOL IN, INT IN, BOOL IN: the slot is the two-byte parameter
        // offset, so the second BOOL is slot 6 as in the probe.
        const INPUTS: &[u8] = &[1, 0, 0, 6, 0, 0, 0, 1, 1, 5, 1, 1, 1];
        const TEMP_BYTE_OUT: &[u8] = &[1, 0, 0, 4, 0, 0, 0, 2, 1, 2, 5];
        const BOOL_OUTS: &[u8] = &[1, 0, 0, 4, 0, 0, 0, 5, 1, 1, 2, 0];
        const BOOL_IN_OUT: &[u8] = &[1, 0, 0, 8, 0, 0, 0, 1, 1, 5, 1, 1, 2, 7, 3, 0];
        let cases: &[(&[u8], &[u8], &str)] = &[
            (TEMPS, &[0x7e, 0x66, 0x00, 0x02], "T #TEMP3"),
            (TEMPS, &[0x7e, 0x62, 0x00, 0x02], "L #TEMP3"),
            (BYTE_TEMP, &[0x7e, 0x61, 0, 0], "L #TEMP0"),
            (WORD_TEMP, &[0x7e, 0x62, 0, 2], "L #TEMP2"),
            (FB_STATICS, &[0xbe, 0x5a, 0x00, 0x00], "L #IN0"),
            (FB_STATICS, &[0xbe, 0x5e, 0x00, 0x30], "T #STAT2"),
            (FB_STATICS, &[0xbe, 0x5b, 0x00, 0x10], "L #IN1"),
            (FB_STATICS, &[0xbe, 0x5f, 0x00, 0x40], "T #STAT3"),
            (INPUT_ONLY, &[0xbe, 0x5a, 0x00, 0x00], "L #IN0"),
            (MIXED, &[0xbe, 0x5f, 0x00, 0x30], "T #IO3"),
            (MIXED, &[0xbe, 0x5a, 0x00, 0x50], "L #STAT4"),
            (MIXED, &[0xbe, 0x5e, 0x00, 0x70], "T #STAT5[1]"),
            (BOOL_RETURN, &[0xfb, 0x92, 0, 6], "= #RET_VAL"),
            (POINTER_FORMALS, &[0xfb, 0xcb, 0, 2], "L P##IN0"),
            (POINTER_FORMALS, &[0xfb, 0xcb, 0, 4], "L P##IN1"),
            (POINTER_FORMALS, &[0xfb, 0xcb, 0, 6], "L P##IN2"),
            (POINTER_FORMALS, &[0xfb, 0xcb, 0, 8], "L P##IN3"),
            (POINTER_FORMALS, &[0xfb, 0xcb, 0, 10], "L P##IN4"),
            // The STRUCT at IN4 and its two members take IN4..IN6.
            (POINTER_FORMALS, &[0xfb, 0xcb, 0, 12], "L P##IN7"),
            (BOOL_OUT, &[0xfb, 0x92, 0, 2], "= #OUT0"),
            (BOOL_INOUT, &[0xfb, 0x92, 0, 2], "= #IO0"),
            (INT_OUT, &[0xfb, 0x92, 0, 2], "Unknown"),
            (BYTE_OUT, &[0xfb, 0xc5, 0, 2], "T #OUT0"),
            (BYTE_INOUT, &[0xfb, 0xc5, 0, 2], "T #IO0"),
            (OUTPUTS, &[0xfb, 0x90, 0x00, 0x02], "S #OUT0"),
            (OUTPUTS, &[0xfb, 0x91, 0x00, 0x04], "R #OUT1"),
            (OUTPUTS, &[0xfb, 0x85, 0x00, 0x04], "XN #OUT1"),
            (INPUTS, &[0xfb, 0xd8, 0x00, 0x02], "OPN #IN0"),
            (INPUTS, &[0xfb, 0x80, 0x00, 0x06], "A #IN2"),
            (INPUTS, &[0xfb, 0x84, 0x00, 0x04], "Unknown"),
            (TEMP_BYTE_OUT, &[0x7e, 0x65, 0, 0], "T #TEMP1"),
            (BOOL_OUTS, &[0xfb, 0x92, 0, 4], "= #OUT1"),
            (BOOL_IN_OUT, &[0x79, 0x58, 0, 0], "A #IN0"),
            (BOOL_IN_OUT, &[0x79, 0xda, 0, 0x20], "= #OUT2"),
        ];
        for (ssbpart, bytes, expected) in cases {
            let mut iface = Interface::from_ssbpart(ssbpart);
            iface.instance_access = Some(InstanceAccess::Ar2Relative);
            assert_eq!(render_with(bytes, &iface), *expected, "{bytes:02X?}");
        }
    }

    #[test]
    fn a_block_fb_input_formal_is_called_with_uc() {
        let declaration = |name: &str, ty| Declaration {
            name: name.to_owned(),
            section: Section::In,
            ty,
            shape: None,
        };
        let declared = Interface {
            declarations: vec![
                declaration("f", DataType::BlockFb),
                declaration("g", DataType::BlockFb),
                declaration("h", DataType::BlockFc),
            ],
            ..Interface::default()
        };
        assert_eq!(text(&[0xfb, 0xd2, 0x00, 0x02], &declared), "UC #f");
        assert_eq!(text(&[0xfb, 0xd2, 0x00, 0x04], &declared), "UC #g");
        for bad in [0x00, 0x01, 0x03, 0x05] {
            let bytes = [0xfb, 0xd2, 0x00, bad];
            assert_eq!(
                render_with(&bytes, &declared),
                "Unknown",
                "slot 00 {bad:02X}"
            );
            assert!(super::rule(&bytes, &declared).is_none());
        }
        assert!(super::rule(&[0xfb, 0xd2, 0x00, 0x02], &Interface::default()).is_none());
        assert!(super::rule(&[0xfb, 0xd2, 0x00, 0x06], &declared).is_none());
        assert!(super::rule(&[0xfb, 0xd1, 0x00, 0x02], &declared).is_none());
    }
}
