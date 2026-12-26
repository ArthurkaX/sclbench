//! Load and transfer (families.md 2): short `0 g 0 ss 0 1 t`, direct
//! `7E 0aaa 0tss`, memory-indirect `BA/BB t ppp d aaa`, register-indirect
//! `BE 0aaa r t ss` and area-crossing `FB 0000 r t ss`.

use super::{Decoded, area, pointer_cell, register};
use crate::Mnemonic;
use crate::instr::*;

fn mnemonic(transfer: bool) -> Mnemonic {
    if transfer { mn!("T") } else { mn!("L") }
}

fn width(ss: u8) -> Option<Width> {
    match ss {
        1 => Some(Width::Byte),
        2 => Some(Width::Word),
        3 => Some(Width::Dword),
        _ => None,
    }
}

/// Area 0 of the load/transfer forms is the periphery: PI on a load, PQ
/// on a transfer (oracle cat_lt1).
fn cell_area(code: u8, transfer: bool) -> Option<Area> {
    match (code, transfer) {
        (0, false) => Some(Area::Pi),
        (0, true) => Some(Area::Pq),
        _ => area(code),
    }
}

/// `0 g 0 ss 0 1 t  n`: M (g = 0) or I/Q by address bit 7 (g = 1).
pub(super) fn short(opcode: u8, address: u8) -> Option<Decoded> {
    let width = width((opcode >> 3) & 0x03)?;
    let (area, offset) = match (opcode & 0x40 != 0, address & 0x80 != 0) {
        (false, _) => (Area::M, address),
        (true, false) => (Area::I, address),
        (true, true) => (Area::Q, address & 0x7f),
    };
    let operand = Operand::Cell {
        area,
        width,
        offset: u16::from(offset),
    };
    Some(Decoded::typed(2, mnemonic(opcode & 0x01 != 0), operand))
}

/// `7E 0aaa 0tss  A16`.
pub(super) fn direct(spec: u8, offset: u16) -> Option<Decoded> {
    if spec & 0x88 != 0 {
        return None;
    }
    let transfer = spec & 0x04 != 0;
    let operand = Operand::Cell {
        area: cell_area(spec >> 4, transfer)?,
        width: width(spec & 0x03)?,
        offset,
    };
    Some(Decoded::typed(4, mnemonic(transfer), operand))
}

/// `BA/BB  t ppp d aaa  A16`: the cell address is the double word at A16 in
/// area ppp; BA moves a byte, BB a word (d = 0) or double word (d = 1).
pub(super) fn memory_indirect(opcode: u8, spec: u8, offset: u16) -> Option<Decoded> {
    let width = match (opcode, spec & 0x08 != 0) {
        (0xba, false) => Width::Byte,
        (0xbb, false) => Width::Word,
        (0xbb, true) => Width::Dword,
        _ => return None,
    };
    let transfer = spec & 0x80 != 0;
    let target = cell_area(spec & 0x07, transfer)?;
    let via = pointer_cell((spec >> 4) & 0x07, Width::Dword, offset)?;
    let operand = Operand::MemoryIndirect {
        target: IndirectTarget::Area(target, width),
        via: Box::new(via),
    };
    Some(Decoded::typed(4, mnemonic(transfer), operand))
}

fn indirect(area: Option<Area>, spec: u8, bits: u16) -> Option<Decoded> {
    let operand = Operand::RegisterIndirect {
        area,
        width: width(spec & 0x03)?,
        register: register(spec & 0x08 != 0),
        byte: bits / 8,
        bit: (bits % 8) as u8,
    };
    Some(Decoded::typed(4, mnemonic(spec & 0x04 != 0), operand))
}

/// `BE 0aaa r t ss  P16` (area-internal).
pub(super) fn register_indirect(spec: u8, bits: u16) -> Option<Decoded> {
    if spec & 0x80 != 0 {
        return None;
    }
    let area = cell_area((spec >> 4) & 0x07, spec & 0x04 != 0)?;
    indirect(Some(area), spec, bits)
}

/// `FB 0000 r t ss  P16` (area-crossing).
pub(super) fn area_crossing(operation: u8, bits: u16) -> Option<Decoded> {
    indirect(None, operation, bits)
}

#[cfg(test)]
mod tests {
    use super::super::tests::render;

    #[test]
    fn decodes_loads_and_transfers_by_their_fields() {
        // Oracle cat_lt1 (synthetic source, every area × width × form).
        let cases: &[(&[u8], &str)] = &[
            (&[0x0a, 0x05], "L MB 5"),
            (&[0x13, 0xff], "T MW 255"),
            (&[0x1a, 0x00], "L MD 0"),
            (&[0x4a, 0x05], "L IB 5"),
            (&[0x53, 0x85], "T QW 5"),
            (&[0x5a, 0xff], "L QD 127"),
            (&[0x7e, 0x01, 0x00, 0x06], "L PIB 6"),
            (&[0x7e, 0x07, 0x01, 0x00], "T PQD 256"),
            (&[0x7e, 0x16, 0x00, 0x80], "T IW 128"),
            (&[0x7e, 0x41, 0x00, 0x06], "L DBB 6"),
            (&[0x7e, 0x57, 0x00, 0x06], "T DID 6"),
            (&[0xba, 0x33, 0x00, 0x02], "L MB [MD 2]"),
            (&[0xbb, 0x43, 0x01, 0x2c], "L MW [DBD 300]"),
            (&[0xbb, 0xdc, 0x00, 0x04], "T DBD [DID 4]"),
            (&[0xbb, 0x38, 0x00, 0x02], "L PID [MD 2]"),
            (&[0xbb, 0xe8, 0x00, 0x04], "T PQD [LD 4]"),
            (&[0xbe, 0x13, 0x00, 0x10], "L ID [AR1,P#2.0]"),
            (&[0xbe, 0x03, 0x00, 0x10], "L PID [AR1,P#2.0]"),
            (&[0xbe, 0x0f, 0x00, 0x10], "T PQD [AR2,P#2.0]"),
            (&[0xbe, 0x15, 0x00, 0x10], "T IB [AR1,P#2.0]"),
            (&[0xfb, 0x02, 0x00, 0x10], "L W [AR1,P#2.0]"),
            (&[0xfb, 0x0f, 0x00, 0x10], "T D [AR2,P#2.0]"),
        ];
        for (bytes, expected) in cases {
            assert_eq!(render(bytes), *expected, "{bytes:02X?}");
        }
    }

    #[test]
    fn impossible_load_fields_are_unknown() {
        let cases: &[&[u8]] = &[
            // Width 0, area 7, a byte access with d set, a pointer in I.
            &[0x7e, 0x10, 0x00, 0x06],
            &[0x7e, 0x71, 0x00, 0x06],
            &[0xba, 0x3b, 0x00, 0x02],
            &[0xbb, 0x13, 0x00, 0x02],
            &[0xbe, 0x70, 0x00, 0x10],
        ];
        for bytes in cases {
            assert_eq!(render(bytes), "Unknown", "{bytes:02X?}");
        }
    }

    #[test]
    fn short_and_long_direct_loads_name_their_area_and_width() {
        let cases: &[(&[u8], &str)] = &[
            (&[0x0a, 0x7f], "L MB 127"),
            (&[0x13, 0x80], "T MW 128"),
            (&[0x1a, 0xff], "L MD 255"),
            (&[0x4a, 0x7f], "L IB 127"),
            (&[0x4b, 0xff], "T QB 127"),
            (&[0x52, 0x80], "L QW 0"),
            (&[0x53, 0x80], "T QW 0"),
            (&[0x5a, 0x80], "L QD 0"),
            (&[0x5b, 0x80], "T QD 0"),
            (&[0x7e, 0x01, 0x00, 0x07], "L PIB 7"),
            (&[0x7e, 0x07, 0x01, 0x00], "T PQD 256"),
            (&[0x7e, 0x11, 0x00, 0x80], "L IB 128"),
            (&[0x7e, 0x25, 0x00, 0x80], "T QB 128"),
            (&[0x7e, 0x32, 0x01, 0x00], "L MW 256"),
            (&[0x7e, 0x42, 0x00, 0x00], "L DBW 0"),
            (&[0x7e, 0x57, 0x00, 0x10], "T DID 16"),
            (&[0x7e, 0x01, 0x7f, 0xff], "L PIB32767"),
            (&[0x7e, 0x11, 0x7f, 0xff], "L IB 32767"),
        ];
        for (bytes, expected) in cases {
            assert_eq!(render(bytes), *expected, "{bytes:02X?}");
        }
    }

    #[test]
    fn register_indirect_loads_follow_area_register_and_width_bits() {
        // Probe63: `L IB [AR1,P#3.0]` and the rest of the area byte; the
        // operation byte is area<<4 | AR2<<3 | T<<2 | width.
        let cases: &[(&[u8], &str)] = &[
            (&[0xbe, 0x11, 0x00, 0x18], "L IB [AR1,P#3.0]"),
            (&[0xbe, 0x15, 0x00, 0x18], "T IB [AR1,P#3.0]"),
            (&[0xbe, 0x21, 0x00, 0x19], "L QB [AR1,P#3.1]"),
            (&[0xbe, 0x2d, 0x00, 0x18], "T QB [AR2,P#3.0]"),
            (&[0xbe, 0x12, 0x00, 0x20], "L IW [AR1,P#4.0]"),
            (&[0xbe, 0x2f, 0x00, 0x20], "T QD [AR2,P#4.0]"),
            (&[0xbe, 0x61, 0x00, 0x08], "L LB [AR1,P#1.0]"),
            (&[0xbe, 0x62, 0, 0], "L LW [AR1,P#0.0]"),
            (&[0xbe, 0x63, 0, 8], "L LD [AR1,P#1.0]"),
            (&[0xbe, 0x65, 0, 0], "T LB [AR1,P#0.0]"),
            (&[0xbe, 0x66, 0, 16], "T LW [AR1,P#2.0]"),
            (&[0xbe, 0x67, 0, 48], "T LD [AR1,P#6.0]"),
            (&[0xbe, 0x42, 0, 16], "L DBW [AR1,P#2.0]"),
            (&[0xbe, 0x43, 0, 16], "L DBD [AR1,P#2.0]"),
            (&[0xbe, 0x5e, 0, 16], "T DIW [AR2,P#2.0]"),
            (&[0xfb, 0x0a, 0, 0], "L W [AR2,P#0.0]"),
            (&[0xfb, 0x01, 0, 16], "L B [AR1,P#2.0]"),
            (&[0xfb, 0x0e, 0, 16], "T W [AR2,P#2.0]"),
        ];
        for (bytes, expected) in cases {
            assert_eq!(render(bytes), *expected, "{bytes:02X?}");
        }
    }

    #[test]
    fn memory_indirect_loads_name_the_cell_holding_the_address() {
        let cases: &[(&[u8], &str)] = &[
            (&[0xbb, 0x64, 0, 4], "L DBW [LD 4]"),
            (&[0xba, 0x64, 0, 6], "L DBB [LD 6]"),
        ];
        for (bytes, expected) in cases {
            assert_eq!(render(bytes), *expected, "{bytes:02X?}");
        }
    }

    #[test]
    fn cat_memind_local_pointer_cells_use_declared_names_and_struct_members() {
        use crate::interface::{DataType, LocalRange, MemberSlot, MemberSpace};

        let iface = crate::interface::Interface {
            local_names: [(0, "t_d".into()), (6, "t_s".into())].into(),
            local_ranges: vec![
                LocalRange {
                    start: 0,
                    end: 4,
                    bit: None,
                    name: "t_d".into(),
                    ty: DataType::DWord,
                    array: None,
                },
                LocalRange {
                    start: 6,
                    end: 14,
                    bit: None,
                    name: "t_s".into(),
                    ty: DataType::Struct,
                    array: None,
                },
            ],
            members: vec![MemberSlot {
                space: MemberSpace::Local,
                root: "t_s".into(),
                byte: 8,
                bit: None,
                ty: DataType::DWord,
                size: 4,
                depth: 1,
                array: None,
                placeholder: String::new(),
                path: "t_s.p".into(),
                named: true,
                of_instance: None,
                recorded: false,
                tree: None,
            }],
            ..crate::interface::Interface::default()
        };
        let cases: &[(&[u8], &str)] = &[
            (&[0xba, 0x64, 0, 0], "L DBB [#t_d]"),
            (&[0xbb, 0x64, 0, 8], "L DBW [#t_s.p]"),
        ];
        for (bytes, expected) in cases {
            assert_eq!(super::super::tests::render_with(bytes, &iface), *expected);
        }
    }
}
