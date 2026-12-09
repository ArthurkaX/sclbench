//! Bit logic (families.md 1): short, long, memory-indirect and
//! register-indirect forms of A AN O ON X XN S R = FP FN.

use super::{Decoded, area, pointer_cell, register};
use crate::Mnemonic;
use crate::instr::*;

/// `1 g ooo bbb  address` (families.md 1.1): g = I/Q (address bit 7 = Q)
/// over M; ooo A O S = AN ON R.
pub(super) fn short(opcode: u8, address: u8) -> Decoded {
    let mnemonic = match (opcode >> 3) & 0x07 {
        0 => mn!("A"),
        1 => mn!("O"),
        2 => mn!("S"),
        3 => mn!("="),
        4 => mn!("AN"),
        5 => mn!("ON"),
        _ => mn!("R"),
    };
    let (area, byte) = match (opcode & 0x40 != 0, address & 0x80 != 0) {
        (false, _) => (Area::M, address),
        (true, false) => (Area::I, address),
        (true, true) => (Area::Q, address & 0x7f),
    };
    let operand = Operand::Bit {
        area,
        byte: u16::from(byte),
        bit: opcode & 0x07,
    };
    Decoded::typed(2, mnemonic, operand)
}

/// The two-byte operation of the "area 0" slot of groups 01/05/09/41/49
/// (`INVI`, `BEC`, `NEGI`, `AW`, `OW`): the bit group's own non-bit operation.
pub(super) fn slot_operation(group: u8) -> Option<Mnemonic> {
    Some(match group {
        0x01 => mn!("INVI"),
        0x05 => mn!("BEC"),
        0x09 => mn!("NEGI"),
        0x41 => mn!("AW"),
        0x49 => mn!("OW"),
        _ => return None,
    })
}

/// `G  N aaa 0 bbb  A16` (families.md 1.2). A named BOOL temp gets its name
/// in the names pass. Fields (oracle probe s1q6, STEP 7's text of patched
/// bytes): aaa 1..6 an area, 0 the half-area P of `N` (`AN P 10.0`), 7 a
/// timer number (`A T 10`, the bit nibble 0); a bit nibble of 8 or more is
/// no bit (`flagged`).
pub(super) fn long(group: u8, spec: u8, byte: u16) -> Option<Decoded> {
    let negated = spec & 0x80 != 0;
    let mnemonic = match (group, negated) {
        (0x00, false) => mn!("A"),
        (0x00, true) => mn!("AN"),
        (0x01, false) => mn!("O"),
        (0x01, true) => mn!("ON"),
        (0x05, false) => mn!("X"),
        (0x05, true) => mn!("XN"),
        (0x09, false) => mn!("S"),
        (0x09, true) => mn!("R"),
        (0x41, false) => mn!("="),
        (0x49, false) => mn!("FP"),
        (0x49, true) => mn!("FN"),
        _ => return None,
    };
    let area_code = (spec >> 4) & 0x07;
    if area_code == 7 {
        return (spec & 0x0f == 0).then(|| {
            let timer = Operand::TimerCounter {
                kind: TimerCounter::Timer,
                number: byte,
            };
            Decoded::typed(4, mnemonic, timer)
        });
    }
    if spec & 0x08 != 0 {
        return flagged(group, spec, byte);
    }
    let area = long_area(group, negated, area_code)?;
    let bit = spec & 0x07;
    Some(Decoded::typed(
        4,
        mnemonic,
        Operand::Bit { area, byte, bit },
    ))
}

/// The area field of a long bit form: `area`, except area 0 of the negated
/// half, which is P (oracle runs pr1123t FC23504 and pr1123p FC23639: `00 80
/// 87 00` is `AN P 34560.0`; probe s1q6: `01 80` ON, `05 80` XN, `09 80` R,
/// `49 80` FN; `41 80` is rejected by STEP 7). Area 0 of the `A` half is the
/// two-byte slot (`slot_operation`, `NOP 0`).
fn long_area(group: u8, negated: bool, code: u8) -> Option<Area> {
    match (negated, code) {
        (true, 0) => Some(Area::P),
        _ => area(code),
    }
    .filter(|_| group != 0x41 || !negated)
}

/// A bit nibble of 8 or more, `G 0 aaa 1 bbb A16` with aaa an area, `A` half.
/// Group 00 is a four-byte `NOP` whose address STEP 7 does not show; it shows
/// the operand of the instruction before it instead (oracle runs pr1123t
/// FC23504 and lift653 FC1651: the same `00 1C FB C6` is `NOP I 32354.0`
/// after `A I 32354.0` and `NOP Q 32354.0` after `A Q 32354.0`; probe s1q6:
/// `NOP 9157` after `L 9157`). The other groups are shown as their two-byte
/// operation with the area and the address, the bit as 0 whatever the nibble
/// (probe s1q6: `01 3C 00 0A` is `INVI M 10.0`); that is STEP 7's text, not an
/// instruction it compiles. The negated half is rejected by STEP 7.
fn flagged(group: u8, spec: u8, byte: u16) -> Option<Decoded> {
    if spec & 0x80 != 0 {
        return None;
    }
    let area = area((spec >> 4) & 0x07)?;
    if group == 0x00 {
        return Some(Decoded::repeating(4, mn!("NOP")));
    }
    let operand = Operand::Bit { area, byte, bit: 0 };
    Some(Decoded::typed(4, slot_operation(group)?, operand))
}

/// `G  N ppp o ttt  A16` (families.md 1.3): the bit pointer is the double
/// word at A16 in area ppp, ttt the target area.
pub(super) fn memory_indirect(group: u8, spec: u8, offset: u16) -> Option<Decoded> {
    let mnemonic = match (group, spec & 0x08 != 0, spec & 0x80 != 0) {
        (0x51, false, false) => mn!("A"),
        (0x51, false, true) => mn!("AN"),
        (0x51, true, false) => mn!("O"),
        (0x51, true, true) => mn!("ON"),
        (0x58, false, false) => mn!("X"),
        (0x58, false, true) => mn!("XN"),
        (0x58, true, false) => mn!("S"),
        (0x58, true, true) => mn!("R"),
        (0x59, false, false) => mn!("="),
        (0x59, true, false) => mn!("FP"),
        (0x59, true, true) => mn!("FN"),
        _ => return None,
    };
    let target = area(spec & 0x07)?;
    let via = pointer_cell((spec >> 4) & 0x07, Width::Dword, offset)?;
    let operand = Operand::MemoryIndirect {
        target: IndirectTarget::Area(target, Width::Bit),
        via: Box::new(via),
    };
    Some(Decoded::typed(4, mnemonic, operand))
}

/// The operation of a register-indirect bit form (families.md 1.5): g picks
/// the table, ooo the row.
fn register_operation(g: bool, operation: u8) -> Option<Mnemonic> {
    Some(match (g, operation) {
        (false, 0) => mn!("A"),
        (false, 1) => mn!("AN"),
        (false, 2) => mn!("O"),
        (false, 3) => mn!("ON"),
        (false, 4) => mn!("X"),
        (false, 5) => mn!("XN"),
        (true, 0) => mn!("S"),
        (true, 1) => mn!("R"),
        (true, 2) => mn!("="),
        (true, 4) => mn!("FP"),
        (true, 5) => mn!("FN"),
        _ => return None,
    })
}

fn indirect_bit(area: Option<Area>, ar2: bool, bits: u16) -> Operand {
    Operand::RegisterIndirect {
        area,
        width: Width::Bit,
        register: register(ar2),
        byte: bits / 8,
        bit: (bits % 8) as u8,
    }
}

/// Area-internal `79  g aaa r ooo  P16` (families.md 1.5, oracle cat_bits1).
pub(super) fn register_indirect(spec: u8, bits: u16) -> Option<Decoded> {
    let mnemonic = register_operation(spec & 0x80 != 0, spec & 0x07)?;
    let area = area((spec >> 4) & 0x07)?;
    let operand = indirect_bit(Some(area), spec & 0x08 != 0, bits);
    Some(Decoded::typed(4, mnemonic, operand))
}

/// Area-crossing `FB  001g rooo  P16`, FB 10..2F (families.md 1.5): the area
/// comes from the address register.
pub(super) fn area_crossing(operation: u8, bits: u16) -> Option<Decoded> {
    let mnemonic = register_operation(operation & 0x20 != 0, operation & 0x07)?;
    let operand = indirect_bit(None, operation & 0x08 != 0, bits);
    Some(Decoded::typed(4, mnemonic, operand))
}

#[cfg(test)]
mod tests {
    use super::super::tests::render;

    #[test]
    fn decodes_bit_operations_by_their_fields() {
        // Oracle cat_bits1 (synthetic source, every operation × area).
        let cases: &[(&[u8], &str)] = &[
            (&[0x83, 0x05], "A M 5.3"),
            (&[0x9e, 0x06], "= M 6.6"),
            (&[0xb7, 0x7f], "R M 127.7"),
            (&[0xc3, 0x05], "A I 5.3"),
            (&[0xf3, 0x85], "R Q 5.3"),
            (&[0x05, 0x13, 0x00, 0x05], "X I 5.3"),
            (&[0x49, 0xa3, 0x00, 0x05], "FN Q 5.3"),
            (&[0x01, 0x63, 0x00, 0x05], "O L 5.3"),
            (&[0x05, 0xc3, 0x00, 0x05], "XN DBX 5.3"),
            (&[0x49, 0x52, 0x01, 0x00], "FP DIX 256.2"),
            (&[0x51, 0x31, 0x00, 0x02], "A I [MD 2]"),
            (&[0x51, 0x61, 0x00, 0xc8], "A I [LD 200]"),
            (&[0x58, 0xbb, 0x00, 0x02], "R M [MD 2]"),
            (&[0x59, 0x54, 0x00, 0x08], "= DBX [DID 8]"),
            (&[0x59, 0xdc, 0x00, 0x08], "FN DBX [DID 8]"),
            (&[0x79, 0x10, 0x00, 0x0b], "A I [AR1,P#1.3]"),
            (&[0x79, 0x94, 0x00, 0x0b], "FP I [AR1,P#1.3]"),
            (&[0x79, 0x5d, 0x00, 0x11], "XN DIX [AR2,P#2.1]"),
            (&[0xfb, 0x10, 0x00, 0x0b], "A [AR1,P#1.3]"),
            (&[0xfb, 0x2d, 0x00, 0x0b], "FN [AR2,P#1.3]"),
        ];
        for (bytes, expected) in cases {
            assert_eq!(render(bytes), *expected, "{bytes:02X?}");
        }
    }

    #[test]
    fn impossible_bit_fields_are_unknown() {
        let cases: &[&[u8]] = &[
            // Bit nibble above 7 in the negated half (probe s1q6: rejected),
            // area 7 with a bit nibble, `=` negated (`41 80`, `41 F0`).
            &[0x00, 0x9c, 0x00, 0x01],
            &[0x01, 0x9c, 0x00, 0x01],
            &[0x00, 0x73, 0x00, 0x01],
            &[0x00, 0xf3, 0x00, 0x01],
            &[0x41, 0x80, 0x00, 0x0a],
            &[0x41, 0xf0, 0x00, 0x0a],
            &[0x00, 0xac, 0x00, 0x0a],
            &[0x00, 0xcb, 0x00, 0x0a],
            &[0x41, 0x93, 0x00, 0x01],
            // Memory-indirect pointer in area I, `=` negated without FP.
            &[0x51, 0x13, 0x00, 0x02],
            &[0x59, 0xb3, 0x00, 0x02],
            // Register-indirect operation 6 and area 7.
            &[0x79, 0x16, 0x00, 0x0b],
            &[0x79, 0x70, 0x00, 0x0b],
        ];
        for bytes in cases {
            assert_eq!(render(bytes), "Unknown", "{bytes:02X?}");
        }
    }

    #[test]
    fn group_00_area_0_and_the_flagged_bit_nibble() {
        // STEP 7's text of oracle runs pr1123t FC23504, pr1123p FC23639 and
        // lift653 FC1651/FC1659. The flagged NOP's operand comes from the
        // instruction before it (decode.rs), so alone it is a bare `NOP`.
        let cases: &[(&[u8], &str)] = &[
            (&[0x00, 0x04], "NOP 0"),
            (&[0x00, 0x0a], "NOP 0"),
            (&[0x00, 0x80, 0x87, 0x00], "AN P 34560.0"),
            (&[0x00, 0x80, 0x7e, 0x62], "AN P 32354.0"),
            (&[0x00, 0x1c, 0xfb, 0xc6], "NOP"),
        ];
        for (bytes, expected) in cases {
            assert_eq!(render(bytes), *expected, "{bytes:02X?}");
        }
    }

    #[test]
    fn the_other_groups_of_the_bit_family_by_fields() {
        // STEP 7's text of oracle probe s1q6 (`G B1 00 0A`; its ~/Scratch
        // table EVIDENCE.md): group 00..49 rows, the bytes after the
        // `00 0A` of `INVI`/... being their own `NOP 0`.
        let ops = [
            (0x01u8, "INVI", "O", "ON"),
            (0x05, "BEC", "X", "XN"),
            (0x09, "NEGI", "S", "R"),
            (0x41, "AW", "=", ""),
            (0x49, "OW", "FP", "FN"),
        ];
        for (group, op, plain, negated) in ops {
            // Area 0, A half: the two-byte operation whatever the nibble.
            for b1 in [0x01u8, 0x05, 0x08, 0x0f] {
                assert_eq!(render(&[group, b1]), op, "{group:02X} {b1:02X}");
            }
            // Area 1..6 and a nibble of 8 or more: the bit shown as 0.
            for (b1, text) in [(0x18u8, "I"), (0x3c, "M"), (0x6f, "L"), (0x28, "Q")] {
                let want = format!("{op} {text} 10.0");
                assert_eq!(render(&[group, b1, 0, 0x0a]), want, "{group:02X} {b1:02X}");
            }
            // Area 7: a timer number; area 0 of the N half: P.
            assert_eq!(render(&[group, 0x70, 0, 0x0a]), format!("{plain} T 10"));
            if !negated.is_empty() {
                assert_eq!(render(&[group, 0xf0, 0, 0x0a]), format!("{negated} T 10"));
                assert_eq!(render(&[group, 0x80, 0, 0x0a]), format!("{negated} P 10.0"));
            }
        }
        assert_eq!(render(&[0x00, 0x70, 0, 0x0a]), "A T 10");
        assert_eq!(render(&[0x00, 0xf0, 0, 0x0a]), "AN T 10");
        assert_eq!(render(&[0x00, 0x80, 0, 0x0a]), "AN P 10.0");
    }

    #[test]
    fn direct_db_bits_need_no_open_db() {
        // Oracle cat_bits1, FC104 and FC110: no OPN before these.
        let cases: &[(&[u8], &str)] = &[
            (&[0x00, 0x43, 0, 5], "A DBX 5.3"),
            (&[0x00, 0xc3, 0, 5], "AN DBX 5.3"),
            (&[0x01, 0x43, 0, 5], "O DBX 5.3"),
            (&[0x01, 0xc3, 0, 5], "ON DBX 5.3"),
            (&[0x05, 0x43, 0, 5], "X DBX 5.3"),
            (&[0x05, 0xc3, 0, 5], "XN DBX 5.3"),
            (&[0x41, 0x43, 0, 5], "= DBX 5.3"),
            (&[0x09, 0x43, 0, 5], "S DBX 5.3"),
            (&[0x09, 0xc3, 0, 5], "R DBX 5.3"),
            (&[0x49, 0x43, 0, 5], "FP DBX 5.3"),
            (&[0x49, 0xc3, 0, 5], "FN DBX 5.3"),
            (&[0x00, 0x47, 0, 5], "A DBX 5.7"),
            (&[0x41, 0x40, 0, 6], "= DBX 6.0"),
            // Bit nibble 8 is no bit address (group 00: `flagged`).
            (&[0x01, 0x48, 0, 5], "INVI DBX 5.0"),
        ];
        for (bytes, expected) in cases {
            assert_eq!(render(bytes), *expected, "{bytes:02X?}");
        }
    }

    #[test]
    fn register_indirect_bits_follow_the_operation_and_area_fields() {
        // Oracle cat_bits1.
        let cases: &[(&[u8], &str)] = &[
            (&[0x79, 0x11, 0, 0x0b], "AN I [AR1,P#1.3]"),
            (&[0x79, 0x13, 0, 0x0b], "ON I [AR1,P#1.3]"),
            (&[0x79, 0x15, 0, 0x0b], "XN I [AR1,P#1.3]"),
            (&[0x79, 0x94, 0, 0x0b], "FP I [AR1,P#1.3]"),
            (&[0x79, 0x95, 0, 0x0b], "FN I [AR1,P#1.3]"),
            (&[0x79, 0xdc, 0, 0x11], "FP DIX [AR2,P#2.1]"),
            (&[0x79, 0xdd, 0, 0x11], "FN DIX [AR2,P#2.1]"),
            (&[0x79, 0x38, 0xff, 0xff], "A M [AR2,P#8191.7]"),
            (&[0x79, 0x10, 0, 3], "A I [AR1,P#0.3]"),
            (&[0x79, 0x9a, 0, 3], "= I [AR2,P#0.3]"),
            (&[0x79, 0x40, 0, 0], "A DBX [AR1,P#0.0]"),
            (&[0x79, 0xc1, 0, 8], "R DBX [AR1,P#1.0]"),
            (&[0x79, 0xd8, 0, 16], "S DIX [AR2,P#2.0]"),
        ];
        for (bytes, expected) in cases {
            assert_eq!(render(bytes), *expected, "{bytes:02X?}");
        }
    }

    #[test]
    fn negated_register_indirect_db_and_instance_bits() {
        let cases: &[(&[u8], &str)] = &[
            (&[0x79, 0x51, 0, 3], "AN DIX [AR1,P#0.3]"),
            (&[0x79, 0x59, 0, 3], "AN DIX [AR2,P#0.3]"),
            (&[0x79, 0x53, 0, 3], "ON DIX [AR1,P#0.3]"),
            (&[0x79, 0x5b, 0, 3], "ON DIX [AR2,P#0.3]"),
            (&[0x79, 0x55, 0, 3], "XN DIX [AR1,P#0.3]"),
            (&[0x79, 0x5d, 0, 3], "XN DIX [AR2,P#0.3]"),
            (&[0x79, 0x41, 0, 3], "AN DBX [AR1,P#0.3]"),
            (&[0x79, 0x49, 0, 3], "AN DBX [AR2,P#0.3]"),
            (&[0x79, 0x43, 0, 3], "ON DBX [AR1,P#0.3]"),
            (&[0x79, 0x4b, 0, 3], "ON DBX [AR2,P#0.3]"),
            (&[0x79, 0x45, 0, 3], "XN DBX [AR1,P#0.3]"),
            (&[0x79, 0x4d, 0, 3], "XN DBX [AR2,P#0.3]"),
        ];
        for (bytes, expected) in cases {
            assert_eq!(render(bytes), *expected, "{bytes:02X?}");
        }
    }

    #[test]
    fn short_bit_operations_select_area_by_the_operand_byte_or_opcode() {
        // Oracle probe: `A Q 0.0` = C0 80, `S I 0.3` = D3 00, `= Q 0.0` =
        // D8 80, `R Q 0.1` = F1 80 in one block; the operand byte is the byte
        // number with bit 7 selecting Q (1) over I (0), and the operation and
        // bit number live in the opcode. `A Q 255.7` needs the 4-byte form.
        // The M-area twin (80..BF) comes from the same probe.
        let cases: &[(&[u8], &str)] = &[
            (&[0xc0, 0x00], "A I 0.0"),
            (&[0xc0, 0x7f], "A I 127.0"),
            (&[0xc0, 0x80], "A Q 0.0"),
            (&[0xc0, 0xff], "A Q 127.0"),
            (&[0xc3, 0x80], "A Q 0.3"),
            (&[0xc5, 0x8a], "A Q 10.5"),
            (&[0xc8, 0x80], "O Q 0.0"),
            (&[0xd3, 0x00], "S I 0.3"),
            (&[0xd8, 0x80], "= Q 0.0"),
            (&[0xdb, 0x00], "= I 0.3"),
            (&[0xe0, 0x00], "AN I 0.0"),
            (&[0xeb, 0x80], "ON Q 0.3"),
            (&[0xf1, 0x80], "R Q 0.1"),
            (&[0xf7, 0x00], "R I 0.7"),
            (&[0x80, 0x00], "A M 0.0"),
            (&[0x83, 0x00], "A M 0.3"),
            (&[0x88, 0x00], "O M 0.0"),
            (&[0x90, 0x00], "S M 0.0"),
            (&[0x9b, 0x00], "= M 0.3"),
            (&[0xa0, 0x00], "AN M 0.0"),
            (&[0xab, 0x00], "ON M 0.3"),
            (&[0xb3, 0x00], "R M 0.3"),
            (&[0x8a, 7], "O M 7.2"),
            (&[0x98, 255], "= M 255.0"),
        ];
        for (bytes, expected) in cases {
            assert_eq!(render(bytes), *expected, "{bytes:02X?}");
        }
    }

    #[test]
    fn four_byte_bit_operations_carry_area_bit_and_byte_number() {
        // 4-byte form for byte numbers above the short ranges, probe bytes
        // (`A I 2114.0`, `A I 2114.3`, `AN I 2114.3`, `= Q 300.1`, `S M 999.7`)
        // plus the FP/FN area layout from the same probe.
        let cases: &[(&[u8], &str)] = &[
            (&[0x00, 0x10, 0x08, 0x42], "A I 2114.0"),
            (&[0x00, 0x13, 0x08, 0x42], "A I 2114.3"),
            (&[0x00, 0x93, 0x08, 0x42], "AN I 2114.3"),
            (&[0x00, 0x27, 0x00, 0xff], "A Q 255.7"),
            (&[0x41, 0x21, 0x01, 0x2c], "= Q 300.1"),
            (&[0x09, 0x37, 0x03, 0xe7], "S M 999.7"),
            (&[0x49, 0x13, 0x00, 0x01], "FP I 1.3"),
            (&[0x49, 0x23, 0x00, 0x01], "FP Q 1.3"),
            (&[0x49, 0xb0, 0x00, 0x01], "FN M 1.0"),
            (&[0x00, 0x10, 0xff, 0xff], "A I 65535.0"),
            (&[0x01, 0xe0, 0x00, 0x00], "ON L 0.0"),
            (&[0x01, 0xe3, 0, 0], "ON L 0.3"),
            (&[0x05, 0x17, 0, 127], "X I 127.7"),
            (&[0x05, 0xa1, 0, 128], "XN Q 128.1"),
            (&[0x09, 0x31, 1, 0], "S M 256.1"),
            (&[0x09, 0xb7, 0x0f, 0xff], "R M 4095.7"),
            (&[0x49, 0x30, 0, 1], "FP M 1.0"),
            (&[0x49, 0xb0, 0, 2], "FN M 2.0"),
        ];
        for (bytes, expected) in cases {
            assert_eq!(render(bytes), *expected, "{bytes:02X?}");
        }
    }

    #[test]
    fn local_and_instance_bits_pack_the_bit_into_the_area_byte() {
        let cases: &[(&[u8], &str)] = &[
            (&[0x00, 0x62, 0x00, 0x04], "A L 4.2"),
            (&[0x01, 0x61, 0x00, 0x04], "O L 4.1"),
            (&[0x05, 0xe2, 0x00, 0x04], "XN L 4.2"),
            (&[0x09, 0x60, 0x00, 0x04], "S L 4.0"),
            (&[0x09, 0xe1, 0x00, 0x04], "R L 4.1"),
            (&[0x41, 0x62, 0x00, 0x04], "= L 4.2"),
            (&[0x00, 0x50, 0x00, 0xc8], "A DIX 200.0"),
            (&[0x00, 0xd1, 0x00, 0x19], "AN DIX 25.1"),
            (&[0x01, 0x52, 0x00, 0x19], "O DIX 25.2"),
            (&[0x01, 0xd3, 0x00, 0x19], "ON DIX 25.3"),
            (&[0x05, 0x54, 0x00, 0x19], "X DIX 25.4"),
            (&[0x05, 0xd5, 0x00, 0x19], "XN DIX 25.5"),
            (&[0x09, 0x56, 0x00, 0x19], "S DIX 25.6"),
            (&[0x09, 0xd7, 0x00, 0x19], "R DIX 25.7"),
            (&[0x41, 0x50, 0x00, 0x19], "= DIX 25.0"),
        ];
        for (bytes, expected) in cases {
            assert_eq!(render(bytes), *expected, "{bytes:02X?}");
        }
    }

    #[test]
    fn memory_indirect_and_area_crossing_bits() {
        let cases: &[(&[u8], &str)] = &[
            (&[0x51, 0x31, 0, 10], "A I [MD 10]"),
            (&[0x51, 0x61, 0, 4], "A I [LD 4]"),
            (&[0xfb, 0x10, 0, 3], "A [AR1,P#0.3]"),
            (&[0xfb, 0x11, 0, 2], "AN [AR1,P#0.2]"),
            (&[0xfb, 0x13, 0, 2], "ON [AR1,P#0.2]"),
            (&[0xfb, 0x15, 0, 2], "XN [AR1,P#0.2]"),
            (&[0xfb, 0x19, 0, 2], "AN [AR2,P#0.2]"),
            (&[0xfb, 0x1b, 0, 2], "ON [AR2,P#0.2]"),
            (&[0xfb, 0x1d, 0, 2], "XN [AR2,P#0.2]"),
        ];
        for (bytes, expected) in cases {
            assert_eq!(render(bytes), *expected, "{bytes:02X?}");
        }
    }
}
