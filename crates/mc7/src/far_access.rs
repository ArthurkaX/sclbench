//! An instance member beyond the reach of an `[AR2,P#y]` offset. STEP 7
//! saves AR2 in a local double word, moves it by steps of `+AR2 P#..`,
//! accesses the member and restores AR2:
//!
//! ```text
//! TAR2 LD n; +AR2 P#4090.0 (k times); = DIX [AR2,P#y]; LAR2 LD n
//! ```
//!
//! and its source shows the four as the one access `= #member` (oracle
//! farstat1: FB 1675 from STL steps by `P#4090.0`, FB 1676 from SCL by
//! `P#4095.7`, both to statics past 18000 bytes). The member's address is
//! what the register facts say AR2 holds at the access plus `y`, so the
//! fold needs AR2 to be the instance's start when it is saved and the
//! member to exist there; otherwise the instructions stay as they are.
//!
//! The lifter reads the fold as well (`decode_machine`): S7-SCL reaches a
//! multi-instance's formal past 18000 bytes this way (oracle farstat1
//! FB 1676 for a static, lift274 FB 4066 for a multi-instance), and the access is the member's.

use crate::{
    Mnemonic,
    flow::{RegisterFacts, local_dword},
    frames::Landings,
    instr::*,
    interface::{InstanceAccess, Interface},
    names::instance_name,
};

/// Which far accesses fold.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Fold {
    /// The listing's: an access to a member the interface names, as
    /// STEP 7's source shows it.
    Named,
    /// The machine view's: any address in the instance, whose meaning the
    /// lifter's frame decides (a word of a multi-instance's ANY formal has
    /// no member of its own).
    Addressed,
}

pub(crate) fn fold_far_accesses(
    instructions: Vec<Instr>,
    iface: &Interface,
    registers: &RegisterFacts,
    fold: Fold,
) -> Vec<Instr> {
    if iface.instance_access != Some(InstanceAccess::Ar2Relative) {
        return instructions;
    }
    let landings = Landings::of(&instructions);
    let mut out = Vec::with_capacity(instructions.len());
    let mut index = 0;
    while index < instructions.len() {
        match far_access(&instructions[index..], iface, registers, &landings, fold) {
            Some((folded, len)) => {
                out.extend(folded);
                index += len;
            }
            None => {
                out.push(instructions[index].clone());
                index += 1;
            }
        }
    }
    out
}

/// The folded access at the start of `rest`, after the `CLR` the moves
/// may hold, and how many instructions it spans.
fn far_access(
    rest: &[Instr],
    iface: &Interface,
    registers: &RegisterFacts,
    landings: &Landings,
    fold: Fold,
) -> Option<(Vec<Instr>, usize)> {
    let cell = saved_ar2(rest.first()?, mn!("TAR2"))?;
    let moves = rest[1..].iter().take_while(|i| moves_ar2(i)).count();
    // S7-SCL starts a bit's logic after the moves, `+AR2 P#4095.7; CLR;
    // A DIX [AR2,P#5776.5]; LAR2 LD 122` (oracle lift274 FB 4066); the listing keeps STEP 7's text.
    let cleared = usize::from(
        fold == Fold::Addressed
            && rest
                .get(1 + moves)
                .is_some_and(|i| i.mnemonic() == Some(mn!("CLR"))),
    );
    let (access, restore) = (
        rest.get(1 + moves + cleared)?,
        rest.get(2 + moves + cleared)?,
    );
    let spanned = &rest[..3 + moves + cleared];
    if moves == 0
        || saved_ar2(restore, mn!("LAR2")) != Some(cell)
        || spanned[1..].iter().any(|i| i.label.is_some())
        || landings.inside(spanned)
        || registers.instance_shift(rest[0].offset)? != 0
    {
        return None;
    }
    let InstrKind::Op {
        mnemonic,
        operand:
            Some(Operand::RegisterIndirect {
                area: Some(Area::Di),
                register: AddressRegister::Ar2,
                width,
                byte,
                bit,
            }),
    } = access.kind
    else {
        return None;
    };
    let bits = registers
        .instance_shift(access.offset)?
        .checked_add(u32::from(byte) * 8 + u32::from(bit))?;
    let (byte, bit) = (u16::try_from(bits / 8).ok()?, (bits % 8) as u8);
    if fold == Fold::Named {
        instance_name(iface, width, byte, bit)?;
    }
    let bytes = |spanned: &[Instr]| spanned.iter().flat_map(|i| i.bytes.clone()).collect();
    let operand = Operand::RegisterIndirect {
        area: Some(Area::Di),
        register: AddressRegister::Ar2,
        width,
        byte,
        bit,
    };
    // The CLR takes the save and the moves, the access the restore.
    let mut folded = match cleared {
        0 => vec![Instr::op(
            rest[0].offset,
            bytes(spanned),
            mnemonic,
            Some(operand),
        )],
        _ => vec![
            Instr::op(
                rest[0].offset,
                bytes(&spanned[..2 + moves]),
                mn!("CLR"),
                None,
            ),
            Instr::op(
                access.offset,
                bytes(&spanned[2 + moves..]),
                mnemonic,
                Some(operand),
            ),
        ],
    };
    folded[0].label = rest[0].label.clone();
    Some((folded, spanned.len()))
}

/// The local double word of `TAR2 LD n` / `LAR2 LD n`.
fn saved_ar2(instruction: &Instr, mnemonic: Mnemonic) -> Option<u16> {
    match &instruction.kind {
        InstrKind::Op {
            mnemonic: found,
            operand,
        } if *found == mnemonic => local_dword(operand.as_ref()),
        _ => None,
    }
}

fn moves_ar2(instruction: &Instr) -> bool {
    matches!(
        instruction.kind,
        InstrKind::Op {
            mnemonic: mn!("+AR2"),
            operand: Some(Operand::Pointer { area: None, .. }),
        }
    )
}

#[cfg(test)]
mod tests {
    use crate::{
        AddressRegister, Blocks, InstanceAccess, Instr, Interface, Operand, Width,
        test_support::hex,
    };

    /// Oracle run farstat1: the code and interface subblocks of FB 1675
    /// (STL, `+AR2 P#4090.0` steps) and FB 1676 (SCL, `+AR2 P#4095.7`
    /// steps); `fx`, `fi` and `fd` lie past `big : ARRAY [1..9000] OF WORD`.
    #[test]
    fn a_far_static_access_folds_into_its_member() {
        let rows = [
            (
                "79 58 00 00 fe 6f 00 00 fe 0a 7f d0 fe 0a 7f d0 fe 0a 7f d0 fe 0a 7f d0 \
                 79 da 33 50 fe 6b 00 00 fe 6f 00 00 fe 0a 7f d0 fe 0a 7f d0 fe 0a 7f d0 \
                 fe 0a 7f d0 be 5a 33 60 fe 6b 00 00 13 0a 1a 14 fe 6f 00 00 fe 0a 7f d0 \
                 fe 0a 7f d0 fe 0a 7f d0 fe 0a 7f d0 be 5f 33 70 fe 6b 00 00 fe 6f 00 00 \
                 fe 0a 7f d0 fe 0a 7f d0 fe 0a 7f d0 fe 0a 7f d0 79 58 33 50 fe 6b 00 00 \
                 98 01 65 00",
                "01 00 00 11 00 00 00 01 01 10 04 01 01 00 28 23 04 04 01 04 05 04 06 04",
                &[
                    "A #IN0", "= #STAT2", "L #STAT3", "T MW 10", "L MD 20", "T #STAT4", "A #STAT2",
                    "= M 1.0",
                ][..],
            ),
            (
                "68 1d 68 2c 41 61 00 00 79 58 00 00 fe 6f 00 02 fe 0a 7f ff fe 0a 7f ff \
                 fe 0a 7f ff 79 da b2 a3 fe 6b 00 02 fe 6f 00 02 fe 0a 7f ff fe 0a 7f ff \
                 fe 0a 7f ff be 5a b2 b3 fe 6b 00 02 30 03 00 01 79 00 fe 6f 00 02 fe 0a \
                 7f ff fe 0a 7f ff fe 0a 7f ff be 5e b2 b3 fe 6b 00 02 68 1e fe 6f 00 02 \
                 fe 0a 7f ff fe 0a 7f ff fe 0a 7f ff be 5f b2 c3 fe 6b 00 02 79 da 00 10 \
                 00 61 00 00 68 2c 65 00",
                "01 00 00 13 00 00 00 01 01 01 02 10 04 01 01 00 28 23 04 04 01 04 05 04 06 04",
                &[
                    "SET", "SAVE", "= L 0.1", "A #IN0", "= #STAT3", "L #STAT4", "L 1", "+I",
                    "T #STAT4", "ITD", "T #STAT5", "= #OUT1", "A L 0.1", "SAVE",
                ][..],
            ),
        ];
        for (code, ssb, expected) in rows {
            let mut iface = Interface::from_ssbpart(&hex(ssb));
            iface.instance_access = Some(crate::InstanceAccess::Ar2Relative);
            let text: Vec<_> =
                crate::test_support::decode_every_prefix(&hex(code), &iface, &Blocks::default())
                    .iter()
                    .map(|instruction| instruction.text())
                    .collect();
            assert_eq!(text, expected, "{code}");
        }
    }

    /// FB 1675's `+AR2` and `L DIW [AR2,P#y]` without the save around
    /// them: nothing folds, and the access is named by `y` alone, as STEP 7
    /// names `[AR2,P#y]` after a `+AR2` (oracle cat_ar2w FB 1420).
    #[test]
    fn a_moved_ar2_access_without_the_save_is_named_by_its_offset() {
        let mut iface = Interface::from_ssbpart(&hex(
            "01 00 00 11 00 00 00 01 01 10 04 01 01 00 28 23 04 04 01 04 05 04 06 04",
        ));
        iface.instance_access = Some(crate::InstanceAccess::Ar2Relative);
        let text: Vec<_> = crate::test_support::decode_every_prefix(
            &hex("fe 0a 7f d0 be 5a 33 60"),
            &iface,
            &Blocks::default(),
        )
        .iter()
        .map(|instruction| instruction.text())
        .collect();
        assert_eq!(text, ["+AR2 P#4090.0", "L #STAT1[822]"]);
    }

    /// The machine view folds FB 1676's far `= #STAT3` into the access
    /// to its address, P#18004.0 (`TAR2 LD 2; +AR2 P#4095.7` three times;
    /// `= DIX [AR2,P#5716.3]; LAR2 LD 2`), named or not; a jump to the
    /// save lands on the access, one to a move inside keeps the moves.
    #[test]
    fn the_machine_view_folds_a_far_access_unless_a_jump_lands_inside() {
        let mut iface = Interface::from_ssbpart(&hex(
            "01 00 00 13 00 00 00 01 01 01 02 10 04 01 01 00 28 23 04 04 01 04 05 04 06 04",
        ));
        iface.instance_access = Some(crate::InstanceAccess::Ar2Relative);
        let far = "fe 6f 00 02 fe 0a 7f ff fe 0a 7f ff fe 0a 7f ff 79 da b2 a3 fe 6b 00 02";
        let rows = [("ff f8 00 02", Some(6)), ("ff f8 00 04", None)];
        for (jump, folded) in rows {
            let code = hex(&format!("{jump} {far} 41 61 00 00"));
            let machine = crate::decode_machine(&code, &iface, None);
            assert_eq!(machine.coverage_faults(code.len()), [], "{jump}");
            let access = machine.instructions.iter().find(|i| i.bytes.len() > 4);
            assert_eq!(access.map(|i| i.bytes.len() / 4), folded, "{jump}");
            if let Some(access) = access {
                assert_eq!(
                    access.operand(),
                    Some(&crate::Operand::RegisterIndirect {
                        area: Some(crate::Area::Di),
                        width: crate::Width::Bit,
                        register: crate::AddressRegister::Ar2,
                        byte: 18004,
                        bit: 0,
                    })
                );
            }
        }
    }

    /// S7-SCL keeps the cleared RLO before a far multi-instance bit read;
    /// both CLR and the access carry their original instruction bytes
    /// (oracle lift275 FB 4071).
    #[test]
    fn the_machine_view_keeps_clr_before_a_far_bit_access() {
        let mut iface = Interface::from_ssbpart(&hex(
            "01 00 00 24 00 00 00 05 01 05 02 10 04 01 01 00 08 00 01 04 10 04 01 01 00 28 23 04 04 15 e4 0f 11 04 04 01 01 01 02 05 02 05 04 00",
        ));
        iface.instance_access = Some(InstanceAccess::Ar2Relative);
        let code = hex(
            "68 1d 68 2c 41 61 00 00 be 5a 00 00 30 03 00 00 21 20 fe 6f 00 02 fe 0a 7f ff fe 0a 7f ff fe 0a 7f ff 79 da b2 b3 fe 6b 00 02 fe 6f 00 02 fe 0d 60 05 00 02 32 b0 fe 0c fb 72 0f e4 fe 6b 00 02 be 5a 00 00 30 03 00 02 21 20 ff b8 00 10 fe 6f 00 02 fe 0a 7f ff fe 0a 7f ff fe 0a 7f ff be 5a b2 d3 fe 6b 00 02 be 5e 00 10 fe 6f 00 02 fe 0a 7f ff fe 0a 7f ff fe 0a 7f ff 68 1c 79 58 b2 c3 fe 6b 00 02 ff b8 00 06 30 03 00 01 be 5e 00 10 be 5a 00 00 30 03 00 01 79 00 68 1e 38 03 00 00 00 01 60 09 fe 0d 60 0d be 5a 00 00 68 1e 70 02 7e 67 00 06 70 02 38 03 00 00 00 01 60 09 fe 0d 60 0d fe 6f 00 02 fe 0a 7f ff fe 0a 7f ff fe 0a 7f ff 68 1c 79 58 b2 c3 fe 6b 00 02 fe 04 79 50 00 20 fe 63 00 06 79 d2 00 20 00 61 00 00 68 2c 65 00",
        );
        let machine = crate::decode_machine(&code, &iface, None);
        let rows: Vec<_> = machine.instructions.iter().map(Instr::text).collect();
        let clr = machine
            .instructions
            .iter()
            .find(|i| i.mnemonic() == Some(mn!("CLR")));
        let access = machine.instructions.iter().find(|i| {
            i.operand().is_some_and(|op| {
                matches!(
                    op,
                    Operand::RegisterIndirect {
                        register: AddressRegister::Ar2,
                        width: Width::Bit,
                        ..
                    }
                )
            })
        });
        assert!(clr.is_some(), "{rows:?}");
        assert!(access.is_some(), "{rows:?}");
        assert!(clr.unwrap().bytes.len() > 2, "{rows:?}");
    }
}
