//! Constants (families.md 6): `28 xx` and `30 tt v16` / `38 tt v32`, where
//! the type byte tt picks the literal form.

use super::{Decoded, registers::pointer_area};
use crate::instr::*;

/// The low `digits` nibbles of `value` are decimal digits and nothing is
/// above them.
fn is_bcd(value: u16, digits: u32) -> bool {
    (0..digits).all(|digit| (value >> (4 * digit)) & 0x0f <= 9) && value >> (4 * digits) == 0
}

fn bcd_value(value: u16) -> u16 {
    (0..3)
        .rev()
        .fold(0, |sum, digit| sum * 10 + ((value >> (4 * digit)) & 0x0f))
}

fn load(width: usize, constant: Constant) -> Decoded {
    Decoded::typed(width, mn!("L"), Operand::Const(constant))
}

/// `30 tt v16` (oracle cat_const1). C# and S5T# with a digit above 9 are no
/// value STEP 7 can write.
pub(super) fn word(format: u8, hi: u8, lo: u8) -> Option<Decoded> {
    let value = u16::from_be_bytes([hi, lo]);
    let constant = match format {
        0x02 => Constant::Binary(u32::from(value)),
        0x03 => Constant::Int(value as i16),
        0x05 => Constant::Char([0, 0, hi, lo]),
        0x06 => Constant::Bytes2([hi, lo]),
        0x07 => Constant::Word(value),
        0x08 if is_bcd(value, 3) => Constant::Counter(bcd_value(value)),
        0x0a => Constant::Date(value),
        0x0c if is_bcd(value & 0x0fff, 3) && value >> 14 == 0 => Constant::S5Time(value),
        _ => return None,
    };
    Some(load(4, constant))
}

/// `38 tt v32` (oracles cat_const1, cat_const2).
pub(super) fn double(format: u8, bytes: [u8; 4]) -> Option<Decoded> {
    let value = u32::from_be_bytes(bytes);
    let constant = match format {
        0x01 => Constant::Real(value),
        0x02 => Constant::Binary(value),
        0x03 => Constant::Dint(value as i32),
        0x04 => {
            let bits = value & 0x00ff_ffff;
            return Some(Decoded::typed(
                6,
                mn!("L"),
                Operand::Pointer {
                    area: pointer_area(bytes[0])?,
                    byte: bits / 8,
                    bit: (bits % 8) as u8,
                },
            ));
        }
        0x05 => Constant::Char(bytes),
        0x06 => Constant::Bytes4(bytes),
        0x07 => Constant::Dword(value),
        0x09 => Constant::Time(value as i32),
        0x0b if value < 86_400_000 => Constant::TimeOfDay(value),
        _ => return None,
    };
    Some(load(6, constant))
}

/// Words only an STL call frame stages (oracle cat_call2, FC 530 and 533):
/// the head of an ANY actual, and an area pointer into the caller's locals
/// as the callee sees them, onto a timer or onto a counter. The scan tries
/// them inside a frame only; elsewhere they stay unknown.
pub(super) fn frame_word(window: &[u8]) -> Option<Decoded> {
    match *window {
        [0x30, 0x00, 0x10, ty, ..] => Some(load(4, Constant::AnyHead(ty))),
        [0x38, 0x04, area, b1, b2, b3, ..] => {
            let bits = u32::from_be_bytes([0, b1, b2, b3]);
            let pointer = match area {
                0x87 => FramePointer::V {
                    byte: bits / 8,
                    bit: (bits % 8) as u8,
                },
                0x1d => FramePointer::Timer(u16::try_from(bits).ok()?),
                0x1c => FramePointer::Counter(u16::try_from(bits).ok()?),
                _ => return None,
            };
            Some(load(6, Constant::FramePointer(pointer)))
        }
        _ => None,
    }
}

/// `28 xx`: `L B#16#xx`.
pub(super) fn byte(value: u8) -> Decoded {
    load(2, Constant::Byte(value))
}

#[cfg(test)]
mod tests {
    use super::super::tests::render;

    #[test]
    fn decodes_constants_by_their_type_byte() {
        // Oracles cat_const1 and cat_const2 (synthetic sources).
        let cases: &[(&[u8], &str)] = &[
            (&[0x28, 0x7f], "L B#16#7F"),
            (&[0x30, 0x03, 0xff, 0xff], "L -1"),
            (&[0x30, 0x02, 0x00, 0x05], "L 2#101"),
            (&[0x30, 0x05, 0x00, 0x41], "L 'A'"),
            (&[0x30, 0x05, 0x41, 0x42], "L 'AB'"),
            (&[0x30, 0x06, 0x01, 0x02], "L B#(1, 2)"),
            (&[0x30, 0x07, 0x00, 0x01], "L W#16#1"),
            (&[0x30, 0x08, 0x09, 0x99], "L C#999"),
            (&[0x30, 0x0a, 0x00, 0x01], "L D#1990-1-2"),
            (&[0x30, 0x0c, 0x00, 0x01], "L S5T#10MS"),
            (&[0x38, 0x01, 0x3f, 0x80, 0x00, 0x00], "L 1.000000e+00"),
            (
                &[0x38, 0x02, 0x00, 0x01, 0x00, 0x00],
                "L 2#10000000000000000",
            ),
            (&[0x38, 0x03, 0x00, 0x00, 0x00, 0x01], "L L#1"),
            (&[0x38, 0x04, 0x00, 0x00, 0x00, 0x00], "L P#0.0"),
            (&[0x38, 0x04, 0x80, 0x00, 0x00, 0x08], "L P#P 1.0"),
            (&[0x38, 0x04, 0x85, 0x00, 0x00, 0x0b], "L P#DIX 1.3"),
            (&[0x38, 0x05, 0x00, 0x41, 0x42, 0x43], "L 'ABC'"),
            (
                &[0x38, 0x06, 0xff, 0x00, 0x00, 0xff],
                "L B#(255, 0, 0, 255)",
            ),
            (&[0x38, 0x07, 0x00, 0x00, 0x00, 0x01], "L DW#16#1"),
            (&[0x38, 0x09, 0x00, 0x00, 0x00, 0x01], "L T#1MS"),
            (&[0x38, 0x0b, 0x02, 0x93, 0x2e, 0x00], "L TOD#12:0:0.000"),
        ];
        for (bytes, expected) in cases {
            assert_eq!(render(bytes), *expected, "{bytes:02X?}");
        }
    }

    #[test]
    fn impossible_constants_are_unknown() {
        let cases: &[&[u8]] = &[
            &[0x30, 0x08, 0x00, 0x0a],
            &[0x30, 0x0c, 0x40, 0x00],
            &[0x30, 0x0f, 0x00, 0x00],
            &[0x38, 0x04, 0x87, 0x00, 0x00, 0x00],
            &[0x38, 0x0b, 0x05, 0x26, 0x5c, 0x00],
        ];
        for bytes in cases {
            assert_eq!(render(bytes), "Unknown", "{bytes:02X?}");
        }
    }

    #[test]
    fn literals_seen_in_decoded_blocks() {
        let cases: &[(&[u8], &str)] = &[
            (&[0x30, 0x07, 0xff, 0xff], "L W#16#FFFF"),
            (&[0x30, 0x02, 0x00, 0xff], "L 2#11111111"),
            (&[0x30, 0x06, 0xff, 0xff], "L B#(255, 255)"),
            (&[0x30, 0x08, 0x01, 0x23], "L C#123"),
            (&[0x30, 0x05, 0x58, 0x59], "L 'XY'"),
            (&[0x30, 0x0c, 0x01, 0x00], "L S5T#1S"),
            (&[0x30, 0x0a, 0x30, 0x83], "L D#2024-1-2"),
            (&[0x30, 0x03, 0x00, 0x2a], "L 42"),
            (&[0x38, 0x07, 0x84, 0x00, 0x00, 0x00], "L DW#16#84000000"),
            (&[0x38, 0x03, 0, 0, 0, 0], "L L#0"),
            (&[0x38, 0x04, 0x83, 0, 0, 0], "L P#M 0.0"),
            (&[0x38, 0x04, 0x83, 7, 0xff, 0xff], "L P#M 65535.7"),
            (&[0x38, 0x04, 0x84, 0, 0, 0], "L P#DBX 0.0"),
            (&[0x38, 0x04, 0x81, 0, 0, 8], "L P#I 1.0"),
            (&[0x38, 0x04, 0x00, 0, 0, 0x28], "L P#5.0"),
            (&[0x38, 0x04], "Unknown"),
            (&[0x38, 0x05, b'W', b'X', b'Y', b'Z'], "L 'WXYZ'"),
            (&[0x38, 0x09, 0, 0, 3, 0xe8], "L T#1S"),
            (&[0x38, 0x0b, 0x02, 0xb3, 0x2c, 0x95], "L TOD#12:34:56.789"),
            (&[0x38, 0x07, 0, 0, 0, 0], "L DW#16#0"),
        ];
        for (bytes, expected) in cases {
            assert_eq!(render(bytes), *expected, "{bytes:02X?}");
        }
    }
}
