//! The `FF cccc oooo` page (families.md 8): a bit operation on a status
//! condition, the nesting openers AN( ON( X( XN( and NOP 1. Operation 8 (the
//! jumps) belongs to the jump group.

use super::Decoded;
use crate::instr::*;

fn condition(code: u8) -> Option<Status> {
    Some(match code {
        0x0 => Status::Os,
        0x1 => Status::Ov,
        0x2 => Status::Positive,
        0x4 => Status::Negative,
        0x5 => Status::Unordered,
        0x6 => Status::NotZero,
        0x8 => Status::Zero,
        0xa => Status::NotNegative,
        0xc => Status::NotPositive,
        0xe => Status::Br,
        _ => return None,
    })
}

pub(super) fn page(spec: u8) -> Option<Decoded> {
    let operation = match spec {
        0xf1 => return Some(Decoded::bare(2, mn!("AN("))),
        0xf3 => return Some(Decoded::bare(2, mn!("ON("))),
        0xf4 => return Some(Decoded::bare(2, mn!("X("))),
        0xf5 => return Some(Decoded::bare(2, mn!("XN("))),
        0xff => return Some(Decoded::bare(2, mn!("NOP 1"))),
        _ => match spec & 0x0f {
            0 => mn!("A"),
            1 => mn!("AN"),
            2 => mn!("O"),
            3 => mn!("ON"),
            4 => mn!("X"),
            5 => mn!("XN"),
            _ => return None,
        },
    };
    let status = condition(spec >> 4)?;
    Some(Decoded::typed(2, operation, Operand::Status(status)))
}

#[cfg(test)]
mod tests {
    use super::super::tests::render;

    #[test]
    fn decodes_status_operations_by_their_fields() {
        // Oracles cat_tcb1 (FC610–FC611) and cat_bits1 (synthetic sources).
        let cases: &[(&[u8], &str)] = &[
            (&[0xff, 0x80], "A ==0"),
            (&[0xff, 0xe5], "XN BR"),
            (&[0xff, 0x03], "ON OS"),
            (&[0xff, 0x12], "O OV"),
            (&[0xff, 0x54], "X UO"),
            (&[0xff, 0xc1], "AN <=0"),
            (&[0xff, 0x30], "Unknown"),
            (&[0xff, 0x06], "Unknown"),
            (&[0xff, 0xf1], "AN("),
            (&[0xff, 0xf3], "ON("),
            (&[0xff, 0xf4], "X("),
            (&[0xff, 0xf5], "XN("),
            (&[0xff, 0xf0], "Unknown"),
            (&[0xff, 0xff], "NOP 1"),
        ];
        for (bytes, expected) in cases {
            assert_eq!(render(bytes), *expected, "{bytes:02X?}");
        }
    }

    #[test]
    fn status_bit_operands_are_operation_and_condition() {
        // probe43 confirmed the whole matrix: low nibble operation, high
        // nibble condition; FF FF stays NOP 1.
        let cases: &[(&[u8], &str)] = &[
            (&[0xff, 0x02], "O OS"),
            (&[0xff, 0x11], "AN OV"),
            (&[0xff, 0x25], "XN >0"),
            (&[0xff, 0x40], "A <0"),
            (&[0xff, 0x53], "ON UO"),
            (&[0xff, 0x64], "X <>0"),
            (&[0xff, 0x83], "ON ==0"),
            (&[0xff, 0xa1], "AN >=0"),
            (&[0xff, 0xc2], "O <=0"),
            (&[0xff, 0xe0], "A BR"),
            (&[0xff, 0xff], "NOP 1"),
        ];
        for (bytes, expected) in cases {
            assert_eq!(render(bytes), *expected, "{bytes:02X?}");
        }
    }
}
