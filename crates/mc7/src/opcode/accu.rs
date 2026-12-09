//! Accumulator instructions (families.md 4): arithmetic `60 xx`, compare
//! `tt ccc00000`, the `68 xx` convert/shift/word-logic page, shifts with a
//! count and the accumulator/register moves.

use super::Decoded;
use crate::Mnemonic;
use crate::instr::*;

fn count(value: u8) -> Operand {
    Operand::Const(Constant::Int(i16::from(value)))
}

/// `60 xx` (families.md 4.2); `60 05` is `+ L#v` and decoded by the caller.
pub(super) fn arithmetic(operation: u8) -> Option<Decoded> {
    let mnemonic = match operation {
        0x00 => mn!("/I"),
        0x01 => mn!("MOD"),
        0x02 => mn!("ABS"),
        0x03 => mn!("/R"),
        0x04 => mn!("*I"),
        0x06 => mn!("NEGR"),
        0x07 => mn!("*R"),
        0x08 => mn!("ENT"),
        0x09 => mn!("-D"),
        0x0a => mn!("*D"),
        0x0b => mn!("-R"),
        0x0d => mn!("+D"),
        0x0e => mn!("/D"),
        0x0f => mn!("+R"),
        0x10 => mn!("SIN"),
        0x11 => mn!("COS"),
        0x12 => mn!("TAN"),
        0x13 => mn!("LN"),
        0x14 => mn!("SQRT"),
        0x18 => mn!("ASIN"),
        0x19 => mn!("ACOS"),
        0x1a => mn!("ATAN"),
        0x1b => mn!("EXP"),
        0x1c => mn!("SQR"),
        _ => return None,
    };
    Some(Decoded::bare(2, mnemonic))
}

/// `tt ccc0 0000` (families.md 4.3): tt 21 INT, 39 DINT, 31 REAL; ccc the
/// relation flags GT 001, LT 010, EQ 100 (000 and 111 do not exist).
pub(super) fn compare(kind: u8, relation: u8) -> Option<Decoded> {
    const INT: [Mnemonic; 6] = [
        mn!(">I"),
        mn!("<I"),
        mn!("<>I"),
        mn!("==I"),
        mn!(">=I"),
        mn!("<=I"),
    ];
    const DINT: [Mnemonic; 6] = [
        mn!(">D"),
        mn!("<D"),
        mn!("<>D"),
        mn!("==D"),
        mn!(">=D"),
        mn!("<=D"),
    ];
    const REAL: [Mnemonic; 6] = [
        mn!(">R"),
        mn!("<R"),
        mn!("<>R"),
        mn!("==R"),
        mn!(">=R"),
        mn!("<=R"),
    ];
    let table = match kind {
        0x21 => INT,
        0x39 => DINT,
        _ => REAL,
    };
    if relation & 0x1f != 0 {
        return None;
    }
    let index = usize::from(relation >> 5).checked_sub(1)?;
    Some(Decoded::bare(2, *table.get(index)?))
}

/// Shifts and rotates with a count operand (families.md 4.5); STEP 7
/// rejects counts past 15 (word) and 32 (double word).
pub(super) fn shift(operation: u8, amount: u8) -> Option<Decoded> {
    let (mnemonic, limit) = match operation {
        0x61 => (mn!("SLW"), 15),
        0x69 => (mn!("SRW"), 15),
        0x29 => (mn!("SLD"), 32),
        0x71 => (mn!("SSD"), 32),
        0x64 => (mn!("RLD"), 32),
        _ => (mn!("RRD"), 32),
    };
    (amount <= limit).then(|| Decoded::typed(2, mnemonic, count(amount)))
}

/// `11 nn` INC, `19 nn` DEC, `10 nn` BLD (families.md 4.4).
pub(super) fn immediate(operation: u8, amount: u8) -> Decoded {
    let mnemonic = match operation {
        0x11 => mn!("INC"),
        0x19 => mn!("DEC"),
        _ => mn!("BLD"),
    };
    Decoded::typed(2, mnemonic, count(amount))
}

/// Word logic (families.md 4.6): high nibble 3 AND, 4 OR, 5 XOR; low
/// nibble 4 word with a constant, 6/7 double word with/without one.
fn logic(operation: u8) -> Option<Mnemonic> {
    Some(match (operation >> 4, operation & 0x0f) {
        (3, 4) => mn!("AW"),
        (4, 4) => mn!("OW"),
        (5, 4) => mn!("XOW"),
        (3, 6 | 7) => mn!("AD"),
        (4, 6 | 7) => mn!("OD"),
        (5, 6 | 7) => mn!("XOD"),
        _ => return None,
    })
}

/// `68 34/44/54 v16` and `68 36/46/56 v32`: word logic with a constant.
pub(super) fn logic_constant(operation: u8, constant: Constant) -> Option<Decoded> {
    let width = match constant {
        Constant::Word(_) => 4,
        _ => 6,
    };
    Some(Decoded::typed(
        width,
        logic(operation)?,
        Operand::Const(constant),
    ))
}

/// The two-byte `68 xx` page (families.md 4.4–4.6). MCR (68 3A–3D) is a
/// block instruction and stays with the block group.
pub(super) fn page68(operation: u8) -> Option<Decoded> {
    // SSI n: the count sits in the high nibble of `68 n1`.
    if operation & 0x0f == 0x01 {
        return Some(Decoded::typed(2, mn!("SSI"), count(operation >> 4)));
    }
    let mnemonic = match operation {
        0x37 | 0x47 | 0x57 => logic(operation)?,
        0x06 => mn!("DTR"),
        0x07 => mn!("NEGD"),
        0x08 => mn!("ITB"),
        0x0a => mn!("DTB"),
        0x0c => mn!("BTI"),
        0x0d => mn!("INVD"),
        0x0e => mn!("BTD"),
        0x1a => mn!("CAW"),
        0x1b => mn!("CAD"),
        0x1c => mn!("CLR"),
        0x1d => mn!("SET"),
        0x1e => mn!("ITD"),
        0x2c => mn!("SAVE"),
        0x2d => mn!("NOT"),
        0x2e => mn!("PUSH"),
        0x3e => mn!("POP"),
        0x4e => mn!("LEAVE"),
        0x5c => mn!("RND"),
        0x5d => mn!("RND-"),
        0x5e => mn!("RND+"),
        0x5f => mn!("TRUNC"),
        // Shifts without operand, count from ACCU 2: `68 xy`, x 1 left /
        // 2 right, y 2 word, 3 dword, 4 SSI, 5 SSD, 7 rotate, 8 via CC1.
        0x12 => mn!("SLW"),
        0x22 => mn!("SRW"),
        0x13 => mn!("SLD"),
        0x23 => mn!("SRD"),
        0x24 => mn!("SSI"),
        0x25 => mn!("SSD"),
        0x17 => mn!("RLD"),
        0x27 => mn!("RRD"),
        0x18 => mn!("RLDA"),
        0x28 => mn!("RRDA"),
        _ => return None,
    };
    Some(Decoded::bare(2, mnemonic))
}

/// `70 02` TAK, `70 06/07` L/T STW; the other `70 xx` are jumps.
pub(super) fn page70(operation: u8) -> Option<Decoded> {
    let stw = Operand::Register(Register::Stw);
    Some(match operation {
        0x02 => Decoded::bare(2, mn!("TAK")),
        0x06 => Decoded::typed(2, mn!("L"), stw),
        0x07 => Decoded::typed(2, mn!("T"), stw),
        _ => return None,
    })
}

/// The two-byte `FB` forms (families.md 1.6, 2.6, 7): `O`, the data block
/// registers and CDB.
pub(super) fn page_fb(operation: u8) -> Option<Decoded> {
    let load = |register| Decoded::typed(2, mn!("L"), Operand::Register(register));
    Some(match operation {
        0x00 => Decoded::bare(2, mn!("O")),
        0x3c => load(Register::Dblg),
        0x3d => load(Register::Dilg),
        0x4c => load(Register::Dbno),
        0x4d => load(Register::Dino),
        0x7c => Decoded::bare(2, mn!("CDB")),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::super::tests::render;

    #[test]
    fn decodes_accumulator_instructions_by_their_fields() {
        // Oracle cat_accu1 (synthetic sources).
        let cases: &[(&[u8], &str)] = &[
            (&[0x60, 0x00], "/I"),
            (&[0x60, 0x0f], "+R"),
            (&[0x60, 0x1c], "SQR"),
            (&[0x60, 0x05, 0x00, 0x00, 0x80, 0x00], "+ L#32768"),
            (&[0x60, 0x05, 0xff, 0xff, 0xff, 0xff], "+ L#-1"),
            (&[0x60, 0x15], "Unknown"),
            (&[0x21, 0x80], "==I"),
            (&[0x39, 0x60], "<>D"),
            (&[0x31, 0xc0], "<=R"),
            (&[0x21, 0x20], ">I"),
            (&[0x21, 0x00], "Unknown"),
            (&[0x21, 0xe0], "Unknown"),
            (&[0x61, 0x0f], "SLW 15"),
            (&[0x69, 0x00], "SRW 0"),
            (&[0x29, 0x20], "SLD 32"),
            (&[0x71, 0x00], "SSD 0"),
            (&[0x71, 0x1f], "SSD 31"),
            (&[0x64, 0x20], "RLD 32"),
            (&[0x74, 0x01], "RRD 1"),
            (&[0x61, 0x10], "Unknown"),
            (&[0x29, 0x21], "Unknown"),
            (&[0x11, 0xff], "INC 255"),
            (&[0x19, 0x00], "DEC 0"),
            (&[0x10, 0x67], "BLD 103"),
            (&[0x68, 0x01], "SSI 0"),
            (&[0x68, 0x21], "SSI 2"),
            (&[0x68, 0xf1], "SSI 15"),
            (&[0x68, 0x12], "SLW"),
            (&[0x68, 0x23], "SRD"),
            (&[0x68, 0x24], "SSI"),
            (&[0x68, 0x25], "SSD"),
            (&[0x68, 0x17], "RLD"),
            (&[0x68, 0x28], "RRDA"),
            (&[0x68, 0x37], "AD"),
            (&[0x68, 0x57], "XOD"),
            (&[0x68, 0x34, 0x00, 0xff], "AW W#16#FF"),
            (&[0x68, 0x54, 0xf0, 0x0f], "XOW W#16#F00F"),
            (&[0x68, 0x46, 0x12, 0x34, 0x56, 0x78], "OD DW#16#12345678"),
            (&[0x68, 0x07], "NEGD"),
            (&[0x68, 0x5f], "TRUNC"),
            (&[0x68, 0x1d], "SET"),
            (&[0x68, 0x14], "Unknown"),
            (&[0x70, 0x02], "TAK"),
            (&[0x70, 0x06], "L STW"),
            (&[0x70, 0x07], "T STW"),
            (&[0xfb, 0x4c], "L DBNO"),
            (&[0xfb, 0x3d], "L DILG"),
            (&[0xfb, 0x7c], "CDB"),
            (&[0xfb, 0x00], "O"),
        ];
        for (bytes, expected) in cases {
            assert_eq!(render(bytes), *expected, "{bytes:02X?}");
        }
    }

    #[test]
    fn accumulator_forms_seen_in_decoded_blocks() {
        let cases: &[(&[u8], &str)] = &[
            (&[0x60, 0x01], "MOD"),
            (&[0x60, 0x1c], "SQR"),
            (&[0x68, 0x2d], "NOT"),
            (&[0x68, 0x5c], "RND"),
            (&[0x11, 0x03], "INC 3"),
            (&[0x29, 0x03], "SLD 3"),
            (&[0x61, 0x03], "SLW 3"),
            (&[0x69, 0x04], "SRW 4"),
            (&[0x68, 0x47], "OD"),
            (&[0x68, 0x08], "ITB"),
            (&[0x60, 0x00], "/I"),
            (&[0x60, 0x0a], "*D"),
            (&[0x39, 0x20], ">D"),
            (&[0x21, 0x20], ">I"),
            (&[0xfb, 0x3c], "L DBLG"),
            (&[0xfb, 0x3d], "L DILG"),
            (&[0xfb, 0x00], "O"),
            (&[0x10, 0x02], "BLD 2"),
            (&[0x10, 0x08], "BLD 8"),
            (&[0x64, 0x01], "RLD 1"),
            (&[0x64, 0x08], "RLD 8"),
            (&[0x74, 0x01], "RRD 1"),
            (&[0x74, 0x08], "RRD 8"),
            (&[0x68, 0x18], "RLDA"),
            (&[0x68, 0x28], "RRDA"),
        ];
        for (bytes, expected) in cases {
            assert_eq!(render(bytes), *expected, "{bytes:02X?}");
        }
    }

    #[test]
    fn word_and_doubleword_logic_takes_its_constant_from_the_following_bytes() {
        let cases: &[(&[u8], &str)] = &[
            (&[0x68, 0x37], "AD"),
            (&[0x68, 0x57], "XOD"),
            (&[0x68, 0x34, 0x00, 0xff], "AW W#16#FF"),
            (&[0x68, 0x44, 0x00, 0xff], "OW W#16#FF"),
            (&[0x68, 0x54, 0x00, 0xff], "XOW W#16#FF"),
            (&[0x68, 0x36, 0x00, 0x00, 0x00, 0xff], "AD DW#16#FF"),
            (&[0x68, 0x46, 0x00, 0x00, 0x00, 0xff], "OD DW#16#FF"),
            (&[0x68, 0x56, 0x00, 0x00, 0x00, 0xff], "XOD DW#16#FF"),
        ];
        for (bytes, expected) in cases {
            assert_eq!(render(bytes), *expected, "{bytes:02X?}");
        }
    }
}
