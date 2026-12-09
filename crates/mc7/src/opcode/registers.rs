//! Address registers (families.md 5): the `FE` page.

use super::{Decoded, pointer_cell};
use crate::instr::*;

/// `FE 0ppp r t 11  A16`: LAR/TAR with a double word in area ppp.
pub(super) fn memory(operation: u8, offset: u16) -> Option<Decoded> {
    let mnemonic = match operation & 0x0c {
        0x00 => mn!("LAR1"),
        0x04 => mn!("TAR1"),
        0x08 => mn!("LAR2"),
        _ => mn!("TAR2"),
    };
    let cell = pointer_cell((operation >> 4) & 0x07, Width::Dword, offset)?;
    Some(Decoded::typed(4, mnemonic, cell))
}

/// The area byte of a 32-bit area pointer (oracle cat_lt2): 00 none
/// (area-internal), 80 P, 81 I, 82 Q, 83 M, 84 DBX, 85 DIX, 86 L.
pub(super) fn pointer_area(code: u8) -> Option<Option<Area>> {
    Some(match code {
        0x00 => None,
        0x80 => Some(Area::P),
        0x81 => Some(Area::I),
        0x82 => Some(Area::Q),
        0x83 => Some(Area::M),
        0x84 => Some(Area::Db),
        0x85 => Some(Area::Di),
        0x86 => Some(Area::L),
        _ => return None,
    })
}

/// `FE 03/0B  area  b23..b0`: LAR1/LAR2 with an area pointer constant.
pub(super) fn load_pointer(operation: u8, area: u8, bits: [u8; 3]) -> Option<Decoded> {
    let bits = u32::from_be_bytes([0, bits[0], bits[1], bits[2]]);
    let operand = Operand::Pointer {
        area: pointer_area(area)?,
        byte: bits / 8,
        bit: (bits % 8) as u8,
    };
    let mnemonic = if operation == 0x03 {
        mn!("LAR1")
    } else {
        mn!("LAR2")
    };
    Some(Decoded::typed(6, mnemonic, operand))
}

/// `FE 02/0A  P16`: +AR1/+AR2 with an area-internal pointer.
pub(super) fn add_pointer(operation: u8, bits: u16) -> Decoded {
    let operand = Operand::Pointer {
        area: None,
        byte: u32::from(bits / 8),
        bit: (bits % 8) as u8,
    };
    let mnemonic = if operation == 0x02 {
        mn!("+AR1")
    } else {
        mn!("+AR2")
    };
    Decoded::typed(4, mnemonic, operand)
}

/// The two-byte `FE` forms: accumulator ↔ address register, AR1 ↔ AR2, CAR
/// and SRD with a count (`FE C0 + n`, six bits of count, 0..63). The count
/// is not limited to 32: SCL's own `SHR(IN := d, N := 40)` on a DWORD is
/// `FE E8`, `L #d; SRD 40` (oracle lift30 FC2204).
pub(super) fn short(operation: u8) -> Option<Decoded> {
    let ar2 = Operand::AddressRegister(AddressRegister::Ar2);
    Some(match operation {
        0x01 => Decoded::typed(2, mn!("LAR1"), ar2),
        0x09 => Decoded::typed(2, mn!("TAR1"), ar2),
        0x04 => Decoded::bare(2, mn!("LAR1")),
        0x05 => Decoded::bare(2, mn!("TAR1")),
        0x06 => Decoded::bare(2, mn!("+AR1")),
        0x08 => Decoded::bare(2, mn!("CAR")),
        0x0c => Decoded::bare(2, mn!("LAR2")),
        0x0d => Decoded::bare(2, mn!("TAR2")),
        0x0e => Decoded::bare(2, mn!("+AR2")),
        0xc0..=0xff => {
            let count = Operand::Const(Constant::Int(i16::from(operation - 0xc0)));
            Decoded::typed(2, mn!("SRD"), count)
        }
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::super::tests::render;

    #[test]
    fn decodes_address_register_operations_by_their_fields() {
        // Oracles cat_lt1, cat_lt2 and cat_accu1 (synthetic sources).
        let cases: &[(&[u8], &str)] = &[
            (&[0xfe, 0x33, 0x00, 0x04], "LAR1 MD 4"),
            (&[0xfe, 0x4b, 0x00, 0x08], "LAR2 DBD 8"),
            (&[0xfe, 0x57, 0x00, 0x0c], "TAR1 DID 12"),
            (&[0xfe, 0x6f, 0x00, 0x10], "TAR2 LD 16"),
            (&[0xfe, 0x6b, 0x00, 0x00], "LAR2 LD 0"),
            (&[0xfe, 0x63, 0x00, 0x18], "LAR1 LD 24"),
            (&[0xfe, 0x03, 0x00, 0x00, 0x00, 0x2b], "LAR1 P#5.3"),
            (&[0xfe, 0x03, 0x00, 0x07, 0xff, 0xff], "LAR1 P#65535.7"),
            (&[0xfe, 0x0b, 0x85, 0x00, 0x00, 0x08], "LAR2 P#DIX 1.0"),
            (&[0xfe, 0x03, 0x83, 0x00, 0x00, 0x2b], "LAR1 P#M 5.3"),
            (&[0xfe, 0x02, 0x00, 0x08], "+AR1 P#1.0"),
            (&[0xfe, 0x0a, 0x00, 0x01], "+AR2 P#0.1"),
            (&[0xfe, 0x01], "LAR1 AR2"),
            (&[0xfe, 0x09], "TAR1 AR2"),
            (&[0xfe, 0x0c], "LAR2"),
            (&[0xfe, 0x08], "CAR"),
            (&[0xfe, 0xc0], "SRD 0"),
            (&[0xfe, 0xe0], "SRD 32"),
            // SCL's SHR on a DWORD with a count past 32 (lift30 FC2204).
            (&[0xfe, 0xe8], "SRD 40"),
            (&[0xfe, 0xff], "SRD 63"),
        ];
        for (bytes, expected) in cases {
            assert_eq!(render(bytes), *expected, "{bytes:02X?}");
        }
    }

    #[test]
    fn impossible_address_register_fields_are_unknown() {
        let cases: &[&[u8]] = &[
            &[0xfe, 0x13, 0x00, 0x04],
            &[0xfe, 0x03, 0x87, 0x00, 0x00, 0x08],
        ];
        for bytes in cases {
            assert_eq!(render(bytes), "Unknown", "{bytes:02X?}");
        }
    }

    #[test]
    fn address_register_forms_seen_in_decoded_blocks() {
        let cases: &[(&[u8], &str)] = &[
            (&[0xfe, 0x04], "LAR1"),
            (&[0xfe, 0x05], "TAR1"),
            (&[0xfe, 0x06], "+AR1"),
            (&[0xfe, 0x0c], "LAR2"),
            (&[0xfe, 0x0d], "TAR2"),
            (&[0xfe, 0x00], "Unknown"),
            (&[0xfe, 0x02, 0, 0], "+AR1 P#0.0"),
            (&[0xfe, 0x0a, 0, 64], "+AR2 P#8.0"),
            (&[0xfe, 0x03, 0x83, 0, 0, 0x20], "LAR1 P#M 4.0"),
            (&[0xfe, 0x0b, 0x82, 0, 0, 0x40], "LAR2 P#Q 8.0"),
            (&[0xfe, 0x33, 0, 4], "LAR1 MD 4"),
            (&[0xfe, 0x4f, 0, 4], "TAR2 DBD 4"),
            (&[0xfe, 0x01], "LAR1 AR2"),
        ];
        for (bytes, expected) in cases {
            assert_eq!(render(bytes), *expected, "{bytes:02X?}");
        }
    }
}
