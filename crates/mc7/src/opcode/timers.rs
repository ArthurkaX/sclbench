//! Timers and counters (families.md 3): short `0 c ooo 100` and bit forms,
//! long `FB 111c nnnn` and memory-indirect `BF c ppp nnnn`. All forms share
//! one operation nibble.

use super::{Decoded, pointer_cell};
use crate::Mnemonic;
use crate::instr::*;

fn kind(counter: bool) -> TimerCounter {
    if counter {
        TimerCounter::Counter
    } else {
        TimerCounter::Timer
    }
}

/// The operation nibble (oracles cat_bits1, cat_tcb1): 0–5 the bit
/// operations, 6 L, 8 + ooo the timer/counter operations. Timers have no
/// CD/S/CU; counters have no SE/SD/SS/SP.
fn operation(kind: TimerCounter, nibble: u8) -> Option<Mnemonic> {
    let counter = kind == TimerCounter::Counter;
    Some(match (nibble, counter) {
        (0x0, _) => mn!("A"),
        (0x1, _) => mn!("AN"),
        (0x2, _) => mn!("O"),
        (0x3, _) => mn!("ON"),
        (0x4, _) => mn!("X"),
        (0x5, _) => mn!("XN"),
        (0x6, _) => mn!("L"),
        (0x8, _) => mn!("FR"),
        (0x9, _) => mn!("LC"),
        (0xa, false) => mn!("SF"),
        (0xa, true) => mn!("CD"),
        (0xb, false) => mn!("SE"),
        (0xb, true) => mn!("S"),
        (0xc, false) => mn!("SD"),
        (0xd, false) => mn!("SS"),
        (0xd, true) => mn!("CU"),
        (0xe, false) => mn!("SP"),
        (0xf, _) => mn!("R"),
        _ => return None,
    })
}

fn direct(width: usize, kind: TimerCounter, nibble: u8, number: u16) -> Option<Decoded> {
    let mnemonic = operation(kind, nibble)?;
    Some(Decoded::typed(
        width,
        mnemonic,
        Operand::TimerCounter { kind, number },
    ))
}

/// Short `0 c ooo 100  n` (and `0 c 000 010  n` for L).
pub(super) fn short(opcode: u8, number: u8) -> Option<Decoded> {
    let nibble = if opcode & 0x07 == 0x02 {
        0x6
    } else {
        0x8 | (opcode >> 3) & 0x07
    };
    direct(2, kind(opcode & 0x40 != 0), nibble, u16::from(number))
}

/// Short bit forms `1 c 111 n0o  n`: A O AN ON on T (F8…) or C (B8…).
pub(super) fn short_bit(opcode: u8, number: u8) -> Option<Decoded> {
    let nibble = match opcode & 0x07 {
        0 => 0x0,
        1 => 0x2,
        4 => 0x1,
        5 => 0x3,
        _ => return None,
    };
    direct(2, kind(opcode & 0x40 == 0), nibble, u16::from(number))
}

/// Long `FB 111c nnnn  N16`: numbers above 255 and X/XN.
pub(super) fn long(operation: u8, number: u16) -> Option<Decoded> {
    direct(4, kind(operation & 0x10 != 0), operation & 0x0f, number)
}

/// `FB tk pppp`: operation k on the FC TIMER (t = A) or COUNTER (t = B)
/// parameter in slot word pppp (oracle tcparam1 FC1640). STEP 7 declares
/// TIMER and COUNTER parameters only as IN.
pub(super) fn parameter(spec: u8, slot_word: u16) -> Option<Decoded> {
    if slot_word < 2 || !slot_word.is_multiple_of(2) {
        return None;
    }
    let kind = kind(spec & 0x10 != 0);
    let mnemonic = operation(kind, spec & 0x0f)?;
    let slot = (slot_word / 2).saturating_sub(1) as usize;
    Some(Decoded::typed(
        4,
        mnemonic,
        Operand::Parameter(ParameterRef::FcSlot {
            slot,
            section: ParameterSection::In,
        }),
    ))
}

/// `BF c ppp nnnn  A16`: the number is the word at A16 in area ppp.
pub(super) fn memory_indirect(spec: u8, offset: u16) -> Option<Decoded> {
    let kind = kind(spec & 0x80 != 0);
    let mnemonic = operation(kind, spec & 0x0f)?;
    let via = pointer_cell((spec >> 4) & 0x07, Width::Word, offset)?;
    let operand = Operand::MemoryIndirect {
        target: IndirectTarget::TimerCounter(kind),
        via: Box::new(via),
    };
    Some(Decoded::typed(4, mnemonic, operand))
}

#[cfg(test)]
mod tests {
    use super::super::tests::render;

    #[test]
    fn decodes_timer_and_counter_operations_by_their_fields() {
        // Oracles cat_bits1 and cat_tcb1 (synthetic sources).
        let cases: &[(&[u8], &str)] = &[
            (&[0x02, 0x00], "L T 0"),
            (&[0x42, 0x07], "L C 7"),
            (&[0x04, 0x00], "FR T 0"),
            (&[0x34, 0xff], "SP T 255"),
            (&[0x3c, 0x01], "R T 1"),
            (&[0x4c, 0x01], "LC C 1"),
            (&[0x54, 0x00], "CD C 0"),
            (&[0x5c, 0x00], "S C 0"),
            (&[0x6c, 0x00], "CU C 0"),
            (&[0x7c, 0xff], "R C 255"),
            (&[0xf8, 0x00], "A T 0"),
            (&[0xfd, 0x03], "ON T 3"),
            (&[0xbc, 0x00], "AN C 0"),
            (&[0xfb, 0xe0, 0x01, 0x00], "A T 256"),
            (&[0xfb, 0xe5, 0x00, 0x00], "XN T 0"),
            (&[0xfb, 0xee, 0x01, 0x00], "SP T 256"),
            (&[0xfb, 0xf6, 0x07, 0xff], "L C 2047"),
            (&[0xbf, 0x30, 0x00, 0x02], "A T [MW 2]"),
            (&[0xbf, 0x4e, 0x00, 0x04], "SP T [DBW 4]"),
            (&[0xbf, 0xbb, 0x00, 0x02], "S C [MW 2]"),
            (&[0xbf, 0xed, 0x00, 0x08], "CU C [LW 8]"),
        ];
        for (bytes, expected) in cases {
            assert_eq!(render(bytes), *expected, "{bytes:02X?}");
        }
    }

    #[test]
    fn fc_parameters_follow_the_operation_fields() {
        // Oracle tcparam1 FC1640: the absent operations remain unknown.
        let rows = [
            (0, "A", "A"),
            (1, "AN", "AN"),
            (2, "O", "O"),
            (3, "ON", "ON"),
            (4, "X", "X"),
            (5, "XN", "XN"),
            (6, "L", "L"),
            (7, "", ""),
            (8, "FR", "FR"),
            (9, "LC", "LC"),
            (10, "SF", "CD"),
            (11, "SE", "S"),
            (12, "SD", ""),
            (13, "SS", "CU"),
            (14, "SP", ""),
            (15, "R", "R"),
        ];
        for (op, timer, counter) in rows {
            for (base, slot, mnemonic) in [(0xa0, 4, timer), (0xb0, 6, counter)] {
                let expected = if mnemonic.is_empty() {
                    "Unknown".to_owned()
                } else {
                    format!("{mnemonic} #IN{}", slot / 2 - 1)
                };
                assert_eq!(render(&[0xfb, base + op, 0, slot]), expected);
            }
        }
    }

    #[test]
    fn missing_timer_and_counter_operations_are_unknown() {
        let cases: &[&[u8]] = &[
            // Counters have no SD/SP, nibble 7 is no operation, area I holds
            // no number.
            &[0xfb, 0xfc, 0x00, 0x01],
            &[0xfb, 0xe7, 0x00, 0x01],
            &[0xbf, 0xbe, 0x00, 0x02],
            &[0xbf, 0x10, 0x00, 0x02],
        ];
        for bytes in cases {
            assert_eq!(render(bytes), "Unknown", "{bytes:02X?}");
        }
    }

    #[test]
    fn timer_and_counter_forms_seen_in_decoded_blocks() {
        let cases: &[(&[u8], &str)] = &[
            (&[0x34, 0x01], "SP T 1"),
            (&[0x6c, 0x02], "CU C 2"),
            (&[0xbf, 0x66, 0, 2], "L T [LW 2]"),
            (&[0xbf, 0x36, 0, 4], "L T [MW 4]"),
            (&[0xbf, 0xb6, 0, 6], "L C [MW 6]"),
        ];
        for (bytes, expected) in cases {
            assert_eq!(render(bytes), *expected, "{bytes:02X?}");
        }
    }

    #[test]
    fn status_bit_families_of_timers_and_counters_follow_the_opcode_pairs() {
        // Short form (F8/FC/F9/FD, B8/BC/B9/BD) and the long FB E4/E5, F4/F5.
        let cases: &[(&[u8], &str)] = &[
            (&[0xf8, 2], "A T 2"),
            (&[0xfc, 2], "AN T 2"),
            (&[0xf9, 2], "O T 2"),
            (&[0xfd, 2], "ON T 2"),
            (&[0xfb, 0xe4, 0, 2], "X T 2"),
            (&[0xfb, 0xe5, 0, 2], "XN T 2"),
            (&[0xb8, 3], "A C 3"),
            (&[0xbc, 3], "AN C 3"),
            (&[0xb9, 3], "O C 3"),
            (&[0xbd, 3], "ON C 3"),
            (&[0xfb, 0xf4, 0, 3], "X C 3"),
            (&[0xfb, 0xf5, 0, 3], "XN C 3"),
        ];
        for (bytes, expected) in cases {
            assert_eq!(render(bytes), *expected, "{bytes:02X?}");
        }
    }
}
