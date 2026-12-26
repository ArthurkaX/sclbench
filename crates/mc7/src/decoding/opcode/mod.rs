//! MC7 opcode groups (catalog/families.md): one `match` on the first
//! byte(s) dispatches to one function per group, and each group decodes its
//! fields into a typed operand. The block interface only names what the
//! fields address; it never decides the length or the instruction.

mod accu;
mod bits;
mod blocks;
mod constants;
mod formals;
mod jumps;
mod load;
mod registers;
mod status;
mod timers;

use crate::{Mnemonic, instr::*, interface::*};

/// One instruction recognised by `rule`: its length in bytes, mnemonic and
/// operand.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Decoded {
    pub width: usize,
    pub mnemonic: Mnemonic,
    pub operand: Option<Operand>,
    /// STEP 7 shows the operand of the instruction before this one, not
    /// one its bytes hold (`bits::flagged_nop`); the scan fills it in.
    pub repeats_operand: bool,
}

impl Decoded {
    fn typed(width: usize, mnemonic: Mnemonic, operand: Operand) -> Self {
        Decoded {
            width,
            mnemonic,
            operand: Some(operand),
            repeats_operand: false,
        }
    }

    fn bare(width: usize, mnemonic: Mnemonic) -> Self {
        Decoded {
            width,
            mnemonic,
            operand: None,
            repeats_operand: false,
        }
    }

    fn repeating(width: usize, mnemonic: Mnemonic) -> Self {
        Decoded {
            repeats_operand: true,
            ..Decoded::bare(width, mnemonic)
        }
    }
}

fn word(hi: u8, lo: u8) -> u16 {
    u16::from_be_bytes([hi, lo])
}

/// Area codes shared by the bit, load and indirect groups (families.md 1.2,
/// 2.2): 1 I, 2 Q, 3 M, 4 DB, 5 DI, 6 L. Area 0 differs per group.
fn area(code: u8) -> Option<Area> {
    match code {
        1 => Some(Area::I),
        2 => Some(Area::Q),
        3 => Some(Area::M),
        4 => Some(Area::Db),
        5 => Some(Area::Di),
        6 => Some(Area::L),
        _ => None,
    }
}

/// The memory cell holding a pointer or number (families.md 1.3, 2.3, 6):
/// area 3 M, 4 DB, 5 DI, 6 L; the other codes are not memory.
fn pointer_cell(code: u8, width: Width, offset: u16) -> Option<Operand> {
    let area = match code {
        3..=6 => area(code)?,
        _ => return None,
    };
    // An address in L is a local and takes its name (oracle cat_memind FC
    // 1360: `L DBB [#t_d]`, `= DBX [#t_s.p]`, `L T [#t_w]`; an uploaded
    // project's oracle: `OPN DI [#TEMP3]` for LW 2).
    Some(match area {
        Area::L => Operand::local(width, offset),
        area => Operand::Cell {
            area,
            width,
            offset,
        },
    })
}

fn register(ar2: bool) -> AddressRegister {
    if ar2 {
        AddressRegister::Ar2
    } else {
        AddressRegister::Ar1
    }
}

/// A word only a call frame stages (`constants::frame_word`).
pub(crate) fn frame_word(code: &[u8], p: usize) -> Option<Decoded> {
    constants::frame_word(code.get(p..)?)
}

/// One instruction at `p`, or `None` when no group recognises its fields
/// (the caller emits `Unknown` of `length` bytes).
pub(crate) fn rule(code: &[u8], p: usize, iface: &Interface) -> Option<Decoded> {
    let tail = code.get(p..)?;
    let decoded = formals::rule(tail, iface).or_else(|| group(tail))?;
    // A rule never reads past the code it was given.
    (decoded.width <= tail.len()).then_some(decoded)
}

/// The field groups: the bytes alone say what they are, without the interface.
fn group(tail: &[u8]) -> Option<Decoded> {
    group_lower(tail).or_else(|| group_upper(tail))
}

fn group_lower(tail: &[u8]) -> Option<Decoded> {
    match *tail {
        // The "area 0" slots of the bit groups are operand-less
        // instructions (families.md 4.1, 7). In group 00 the bit nibble does
        // not count: `00 04` and `00 0A` are a two-byte `NOP 0` in STEP 7's
        // text (oracle runs pr1123t FC23504, pr1123p FC23639, lift653
        // FC1651 and FC1659), the instruction after them two bytes on.
        [0x00, 0x00..=0x0f, ..] => Some(Decoded::bare(2, mn!("NOP 0"))),
        // Area 0 of the A half in the other groups: the two-byte operation
        // whatever the bit nibble (oracle probe s1q6: `01 05 00 0A` is
        // `INVI`, then `NOP 0` for `00 0A`).
        [group @ (0x01 | 0x05 | 0x09 | 0x41 | 0x49), 0x00..=0x0f, ..] => {
            bits::slot_operation(group).map(|mnemonic| Decoded::bare(2, mnemonic))
        }
        [0x51, 0x00, ..] => Some(Decoded::bare(2, mn!("XOW"))),
        [0x59, 0x00, ..] => Some(Decoded::bare(2, mn!("-I"))),
        [0x79, 0x00, ..] => Some(Decoded::bare(2, mn!("+I"))),
        [0xbf, 0x00, ..] => Some(Decoded::bare(2, mn!(")"))),
        [0x58, 0x00, hi, lo, ..] => Some(Decoded::typed(
            4,
            mn!("+"),
            Operand::Const(Constant::Int(word(hi, lo) as i16)),
        )),
        [
            group @ (0x00 | 0x01 | 0x05 | 0x09 | 0x41 | 0x49),
            spec,
            hi,
            lo,
            ..,
        ] => bits::long(group, spec, word(hi, lo)),
        [group @ (0x51 | 0x58 | 0x59), spec, hi, lo, ..] => {
            bits::memory_indirect(group, spec, word(hi, lo))
        }
        [0x79, spec, hi, lo, ..] => bits::register_indirect(spec, word(hi, lo)),
        [0xfb, operation @ 0x10..=0x2f, hi, lo, ..] => bits::area_crossing(operation, word(hi, lo)),
        [0xba, 0x00, ..] => Some(Decoded::bare(2, mn!("A("))),
        [0xbb, 0x00, ..] => Some(Decoded::bare(2, mn!("O("))),
        [opcode @ (0xba | 0xbb), spec, hi, lo, ..] => {
            load::memory_indirect(opcode, spec, word(hi, lo))
        }
        [0x7e, spec, hi, lo, ..] => load::direct(spec, word(hi, lo)),
        [0xbe, spec, hi, lo, ..] => load::register_indirect(spec, word(hi, lo)),
        [0xfb, operation @ 0x01..=0x0f, hi, lo, ..] => load::area_crossing(operation, word(hi, lo)),
        [
            opcode @ (0x0a | 0x0b | 0x12 | 0x13 | 0x1a | 0x1b | 0x4a | 0x4b | 0x52 | 0x53 | 0x5a
            | 0x5b),
            address,
            ..,
        ] => load::short(opcode, address),
        [0x28, value, ..] => Some(constants::byte(value)),
        [0x30, format, hi, lo, ..] => constants::word(format, hi, lo),
        [0x38, format, b1, b2, b3, b4, ..] => constants::double(format, [b1, b2, b3, b4]),
        [0xfe, operation @ (0x03 | 0x0b), area, b1, b2, b3, ..] => {
            registers::load_pointer(operation, area, [b1, b2, b3])
        }
        [0xfe, operation @ (0x02 | 0x0a), hi, lo, ..] => {
            Some(registers::add_pointer(operation, word(hi, lo)))
        }
        [0xfe, operation @ 0x30..=0x6f, hi, lo, ..] if operation & 0x03 == 0x03 => {
            registers::memory(operation, word(hi, lo))
        }
        [0xfe, operation, ..] => registers::short(operation),
        [0x60, 0x05, b1, b2, b3, b4, ..] => Some(Decoded::typed(
            6,
            mn!("+"),
            Operand::Const(Constant::Dint(i32::from_be_bytes([b1, b2, b3, b4]))),
        )),
        [0x60, operation, ..] => accu::arithmetic(operation),
        _ => None,
    }
}

fn group_upper(tail: &[u8]) -> Option<Decoded> {
    match *tail {
        [kind @ (0x21 | 0x31 | 0x39), relation, ..] => accu::compare(kind, relation),
        [0x68, operation @ (0x34 | 0x44 | 0x54), hi, lo, ..] => {
            accu::logic_constant(operation, Constant::Word(word(hi, lo)))
        }
        [0x68, operation @ (0x36 | 0x46 | 0x56), b1, b2, b3, b4, ..] => accu::logic_constant(
            operation,
            Constant::Dword(u32::from_be_bytes([b1, b2, b3, b4])),
        ),
        [0x68, operation @ 0x3a..=0x3d, ..] => blocks::mcr(operation),
        [0x68, operation, ..] => accu::page68(operation),
        [
            operation @ (0x29 | 0x61 | 0x64 | 0x69 | 0x71 | 0x74),
            amount,
            ..,
        ] => accu::shift(operation, amount),
        [operation @ (0x10 | 0x11 | 0x19), amount, ..] => Some(accu::immediate(operation, amount)),
        [0x70, 0x09, hi, lo, ref entries @ ..] => jumps::list(word(hi, lo), entries),
        [0x70, operation @ (0x08 | 0x0b), hi, lo, ..] => jumps::page70(operation, word(hi, lo)),
        [0x70, operation, ..] => accu::page70(operation),
        [
            0xfb,
            operation @ (0x00 | 0x3c | 0x3d | 0x4c | 0x4d | 0x7c),
            ..,
        ] => accu::page_fb(operation),
        // Operation 8 of the `FF cccc oooo` page is the jump (families.md 8).
        [0xff, spec, hi, lo, ..] if spec & 0x0f == 0x08 => jumps::conditional(spec, word(hi, lo)),
        [0xff, spec, ..] => status::page(spec),
        [0x20, number, ..] => Some(blocks::open_short(number)),
        [opcode @ (0x1d | 0x3d | 0x55 | 0x75), number, ..] => {
            Some(blocks::call_short(opcode, number))
        }
        [0xfb, operation @ 0x30..=0x7f, hi, lo, ..] => blocks::page_fb(operation, word(hi, lo)),
        [0x65, operation, ..] => blocks::end(operation),
        [0xfb, operation @ 0xa0..=0xbf, hi, lo, ..] => timers::parameter(operation, word(hi, lo)),
        [0xfb, operation @ 0xe0..=0xff, hi, lo, ..] => timers::long(operation, word(hi, lo)),
        [0xbf, spec @ 0x01..=0xff, hi, lo, ..] => timers::memory_indirect(spec, word(hi, lo)),
        [
            opcode @ (0xb8 | 0xb9 | 0xbc | 0xbd | 0xf8 | 0xf9 | 0xfc | 0xfd),
            number,
            ..,
        ] => timers::short_bit(opcode, number),
        // `0 c ooo 100`; 64 and 74 (the counters' SD/SP slots) are RLD/RRD.
        [opcode @ (0x02 | 0x42), number, ..] => timers::short(opcode, number),
        [opcode @ 0x00..=0x7f, number, ..]
            if opcode & 0x87 == 0x04 && !matches!(opcode, 0x64 | 0x74) =>
        {
            timers::short(opcode, number)
        }
        // `1 g ooo bbb`; operation 111 is the timer/counter slot and the
        // BA/BB/BE/BF/FB/FE/FF pages.
        [opcode @ 0x80..=0xff, address, ..] if opcode & 0x38 != 0x38 => {
            Some(bits::short(opcode, address))
        }
        _ => None,
    }
}

/// The length of an instruction from its first byte(s) (families.md):
/// what `Unknown` consumes when no group recognises the fields, so the next
/// instruction starts where STEP 7's does.
pub(crate) fn length(tail: &[u8]) -> usize {
    match *tail {
        [
            0x00 | 0x01 | 0x05 | 0x09 | 0x41 | 0x49 | 0x51 | 0x59 | 0x79 | 0xba | 0xbb | 0xbf,
            0x00,
            ..,
        ]
        | [0x00 | 0x01 | 0x05 | 0x09 | 0x41 | 0x49, 0x01..=0x0f, ..] => 2,
        [
            0x00 | 0x01 | 0x05 | 0x09 | 0x41 | 0x49 | 0x51 | 0x58 | 0x59 | 0x79,
            ..,
        ] => 4,
        [0x7e | 0xba | 0xbb | 0xbe | 0xbf | 0x30, ..] => 4,
        [0x38, ..] | [0x60, 0x05, ..] | [0x68, 0x36 | 0x46 | 0x56, ..] => 6,
        [0x68, 0x34 | 0x44 | 0x54, ..] | [0x70, 0x08 | 0x09 | 0x0b, ..] => 4,
        [0xff, condition, ..] if condition & 0x0f == 0x08 => 4,
        [0xfe, 0x03 | 0x0b, ..] => 6,
        [0xfe, 0x02 | 0x0a, ..] => 4,
        [0xfe, operation, ..]
            if operation & 0x03 == 0x03 && (3..=6).contains(&(operation >> 4)) =>
        {
            4
        }
        [0xfb, 0x00 | 0x3c | 0x3d | 0x4c | 0x4d | 0x7c, ..] => 2,
        [0xfb, ..] => 4,
        _ => 2,
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    /// The instruction at the start of `bytes` as `mnemonic operand`, or
    /// `Unknown` when no rule recognises it.
    pub(in crate::opcode) fn render(bytes: &[u8]) -> String {
        render_with(bytes, &Interface::default())
    }

    /// `render` for a block with the given interface.
    pub(in crate::opcode) fn render_with(bytes: &[u8], iface: &Interface) -> String {
        match rule(bytes, 0, iface) {
            Some(Decoded {
                width,
                mnemonic,
                operand,
                ..
            }) => {
                assert_eq!(width, bytes.len(), "{bytes:02X?} is {width} bytes");
                let mut instruction = crate::instr::Instr::op(0, bytes.to_vec(), mnemonic, operand);
                crate::names::name_operands(std::slice::from_mut(&mut instruction), iface);
                instruction.text()
            }
            None => "Unknown".to_owned(),
        }
    }

    #[test]
    fn the_first_bytes_fix_the_length() {
        let cases: &[(&[u8], usize)] = &[
            (&[0x00, 0x00], 2),
            (&[0x00, 0x1c], 4),
            (&[0x79, 0x00], 2),
            (&[0x79, 0x07], 4),
            (&[0x58, 0x00], 4),
            (&[0xbe, 0x00], 4),
            (&[0xbf, 0x00], 2),
            (&[0xbf, 0x36], 4),
            (&[0x38, 0x01], 6),
            (&[0x30, 0x0c], 4),
            (&[0x60, 0x05], 6),
            (&[0x60, 0x04], 2),
            (&[0x68, 0x36], 6),
            (&[0x68, 0x34], 4),
            (&[0x68, 0x2d], 2),
            (&[0x70, 0x09], 4),
            (&[0x70, 0x02], 2),
            (&[0xff, 0x48], 4),
            (&[0xff, 0x40], 2),
            (&[0xfe, 0x0b], 6),
            (&[0xfe, 0x0a], 4),
            (&[0xfe, 0x63], 4),
            (&[0xfe, 0x01], 2),
            (&[0xfe, 0x00], 2),
            (&[0xfb, 0x4c], 2),
            (&[0xfb, 0x70], 4),
            (&[0x83, 0x05], 2),
        ];
        for (bytes, expected) in cases {
            assert_eq!(length(bytes), *expected, "{bytes:02X?}");
        }
    }

    /// Every pair of first bytes a group decodes has the length `length`
    /// gives, so an `Unknown` of the same family spans what STEP 7's
    /// instruction does. The rest of the tail is tried as zeros and as
    /// ones.
    #[test]
    fn the_groups_agree_with_length() {
        let mut wrong = Vec::new();
        for fill in [0x00, 0xff] {
            for first in 0..=0xffu16 {
                for second in 0..=0xffu16 {
                    let mut tail = [fill; 8];
                    tail[0] = first as u8;
                    tail[1] = second as u8;
                    if let Some(decoded) = group(&tail)
                        && decoded.width != length(&tail)
                    {
                        wrong.push((tail[0], tail[1], fill, decoded.width, length(&tail)));
                    }
                }
            }
        }
        assert!(
            wrong.is_empty(),
            "{} pairs, first: {:02X?}",
            wrong.len(),
            &wrong[..wrong.len().min(20)]
        );
    }

    #[test]
    fn operand_less_slots_of_the_bit_groups_are_named_by_the_second_byte() {
        // The "area 0" slots of the bit groups (families.md 4.1, 7).
        let cases: &[(&[u8], &str)] = &[
            (&[0x01, 0x00], "INVI"),
            (&[0x09, 0x00], "NEGI"),
            (&[0x41, 0x00], "AW"),
            (&[0x49, 0x00], "OW"),
            (&[0x51, 0x00], "XOW"),
            (&[0x59, 0x00], "-I"),
            (&[0xbb, 0x00], "O("),
            (&[0x58, 0x00, 0x00, 0x10], "+ 16"),
        ];
        for (bytes, expected) in cases {
            assert_eq!(render(bytes), *expected, "{bytes:02X?}");
        }
    }
}
