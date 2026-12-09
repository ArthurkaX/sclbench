//! Jumps (families.md 5): every jump is 4 bytes, an opcode word and a
//! signed word distance from the jump itself; the label pass resolves it.

use super::Decoded;
use crate::Mnemonic;
use crate::instr::*;

fn relative(mnemonic: Mnemonic, words: i16) -> Decoded {
    let words = i32::from(words);
    Decoded::typed(4, mnemonic, Operand::Jump(Jump::Relative { words }))
}

/// `70 0B` JU, `70 08` LOOP.
pub(super) fn page70(operation: u8, words: u16) -> Option<Decoded> {
    let mnemonic = match operation {
        0x0b => mn!("JU"),
        0x08 => mn!("LOOP"),
        _ => return None,
    };
    Some(relative(mnemonic, words as i16))
}

/// `FF cccc 1000`: the status conditions of family 8, the odd ones the
/// RLO/BR jumps; condition 3 does not exist.
pub(super) fn conditional(spec: u8, words: u16) -> Option<Decoded> {
    let mnemonic = match spec >> 4 {
        0x0 => mn!("JOS"),
        0x1 => mn!("JO"),
        0x2 => mn!("JP"),
        0x4 => mn!("JM"),
        0x5 => mn!("JUO"),
        0x6 => mn!("JN"),
        0x7 => mn!("JNBI"),
        0x8 => mn!("JZ"),
        0x9 => mn!("JNB"),
        0xa => mn!("JPZ"),
        0xb => mn!("JCN"),
        0xc => mn!("JMZ"),
        0xd => mn!("JCB"),
        0xe => mn!("JBI"),
        0xf => mn!("JC"),
        _ => return None,
    };
    Some(relative(mnemonic, words as i16))
}

/// `70 09 nnnn`: JL with n list entries, each a `JU` (70 0B rel16) right
/// after it; JL's own label is the instruction after the last entry (oracle
/// cat_jmp1). A negative count or entries that are not JU are Unknown.
pub(super) fn list(count: u16, entries: &[u8]) -> Option<Decoded> {
    let count = usize::try_from(count as i16).ok()?;
    let entries = entries.get(..4 * count)?;
    if !entries
        .chunks(4)
        .all(|entry| entry.starts_with(&[0x70, 0x0b]))
    {
        return None;
    }
    // In words from the JL: its own two words plus two per entry.
    Some(relative(mn!("JL"), i16::try_from(2 + 2 * count).ok()?))
}

#[cfg(test)]
mod tests {
    use super::super::tests::render;

    #[test]
    fn decodes_jumps_by_their_fields() {
        // Oracle cat_jmp1 (synthetic sources).
        let cases: &[(&[u8], &str)] = &[
            (&[0x70, 0x0b, 0x00, 0x02], "JU +2"),
            (&[0x70, 0x08, 0xff, 0xff], "LOOP +65535"),
            (&[0xff, 0x08, 0x00, 0x84], "JOS +132"),
            (&[0xff, 0x68, 0xff, 0x7d], "JN +65405"),
            (&[0xff, 0x78, 0x13, 0x8a], "JNBI +5002"),
            (&[0xff, 0xe8, 0x4e, 0x22], "JBI +20002"),
            (&[0xff, 0xf8, 0x00, 0x02], "JC +2"),
            (&[0xff, 0x38, 0x00, 0x02], "Unknown"),
        ];
        for (bytes, expected) in cases {
            assert_eq!(render(bytes), *expected, "{bytes:02X?}");
        }
    }

    #[test]
    fn a_jump_list_counts_its_ju_entries() {
        // `JL LF | JU L1 | LF:` (cat_jmp1): one entry, JL lands 8 bytes on.
        let one: &[u8] = &[0x70, 0x09, 0x00, 0x01, 0x70, 0x0b, 0xff, 0xfb];
        let decoded = super::super::rule(one, 0, &Default::default()).unwrap();
        assert_eq!(
            (decoded.width, decoded.operand.map(|o| o.to_string())),
            (4, Some("+4".into()))
        );
        let empty: &[u8] = &[0x70, 0x09, 0x00, 0x00];
        assert_eq!(render(empty), "JL +2");
        // Not a JU entry, a missing entry, a negative count: Unknown.
        let cases: &[&[u8]] = &[
            &[0x70, 0x09, 0x00, 0x01, 0xff, 0xf8, 0x00, 0x02],
            &[0x70, 0x09, 0x00, 0x02, 0x70, 0x0b, 0x00, 0x02],
            &[0x70, 0x09, 0xff, 0xff, 0x70, 0x0b, 0x00, 0x02],
        ];
        for bytes in cases {
            assert_eq!(
                super::super::rule(bytes, 0, &Default::default()),
                None,
                "{bytes:02X?}"
            );
        }
    }
}
