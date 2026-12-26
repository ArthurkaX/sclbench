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
//! The listing sums the canonical `P#4090.0` steps from the sequence
//! itself (Q24 §1), so the same bytes fold whatever AR2 held before the
//! save; older runs still fold from the register facts.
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
    network_starts: &[usize],
) -> (Vec<Instr>, Vec<usize>) {
    if iface.instance_access != Some(InstanceAccess::Ar2Relative) {
        let spans = vec![1; instructions.len()];
        return (instructions, spans);
    }
    let landings = Landings::of(&instructions);
    let residual = residual_frames(&instructions);
    let mut out = Vec::with_capacity(instructions.len());
    let mut spans = Vec::with_capacity(instructions.len());
    let mut index = 0;
    while index < instructions.len() {
        let candidate = far_access(
            &instructions[index..],
            iface,
            registers,
            &landings,
            fold,
            network_starts,
        );
        match candidate {
            Some((folded, len, raw_statements))
                if !(fold == Fold::Named
                    && residual[index..index + len].iter().any(|inside| *inside)) =>
            {
                let count = folded.len();
                out.extend(folded);
                if count == 1 {
                    spans.push(if raw_statements { len } else { 1 });
                } else if count == 2 {
                    spans.push(len - 2);
                    spans.push(2);
                } else {
                    spans.push(len);
                    spans.extend(std::iter::repeat_n(1, count - 1));
                }
                index += len;
            }
            _ => {
                out.push(instructions[index].clone());
                spans.push(1);
                index += 1;
            }
        }
    }
    (out, spans)
}

/// Instructions inside an unfolded frame remain raw: no far access there
/// is folded in the listing.
fn residual_frames(instructions: &[Instr]) -> Vec<bool> {
    let mut inside = vec![false; instructions.len()];
    let mut depth = 0usize;
    for (index, instruction) in instructions.iter().enumerate() {
        match crate::frames::bld(instruction) {
            Some(1 | 3 | 7 | 9 | 14 | 16) => {
                depth += 1;
                inside[index] = true;
            }
            Some(2 | 4 | 8 | 10 | 15 | 17) if depth > 0 => {
                inside[index] = true;
                depth -= 1;
            }
            _ if depth > 0 => inside[index] = true,
            _ => {}
        }
    }
    inside
}

/// The folded access at the start of `rest`, after the `CLR` the moves
/// may hold, how many instructions it spans, and whether its source lists
/// those raw statements (a handwritten run) or one folded statement.
fn far_access(
    rest: &[Instr],
    iface: &Interface,
    registers: &RegisterFacts,
    landings: &Landings,
    fold: Fold,
    network_starts: &[usize],
) -> Option<(Vec<Instr>, usize, bool)> {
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
    {
        return None;
    }
    if fold == Fold::Named {
        let end = spanned
            .last()?
            .offset
            .checked_add(spanned.last()?.bytes.len())?;
        if network_starts
            .iter()
            .any(|&start| start > rest[0].offset && start < end)
        {
            return None;
        }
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
    if fold == Fold::Named && !named_access_op(mnemonic) {
        return None;
    }
    let canonical = crate::frames::ar2_run(&rest[1..], crate::frames::Ar2Kind::Memory);
    let (byte, bit, raw_statements) = if fold == Fold::Named
        && let crate::frames::Ar2Run::Steps { count, bits: steps } = canonical
        && count == moves
    {
        // Q24 §1: the canonical STL expansion sums its own full steps and
        // remainder whatever AR2 holds before the save.
        let remainder = u32::from(byte) * 8 + u32::from(bit);
        if remainder >= crate::frames::AR2_STEP_BITS {
            return None;
        }
        let total = steps.checked_add(remainder)?;
        if total <= crate::frames::AR2_STEP_BITS {
            return None;
        }
        let (byte, bit) = (u16::try_from(total / 8).ok()?, (total % 8) as u8);
        instance_name(iface, width, byte, bit)?;
        (byte, bit, false)
    } else {
        if registers.instance_shift(rest[0].offset)? != 0 {
            return None;
        }
        let bits = registers
            .instance_shift(access.offset)?
            .checked_add(u32::from(byte) * 8 + u32::from(bit))?;
        let (byte, bit) = (u16::try_from(bits / 8).ok()?, (bits % 8) as u8);
        if fold == Fold::Named {
            instance_name(iface, width, byte, bit)?;
        }
        (byte, bit, true)
    };
    let operand = Operand::RegisterIndirect {
        area: Some(Area::Di),
        register: AddressRegister::Ar2,
        width,
        byte,
        bit,
    };
    let folded = fold_far_ops(
        rest[0].offset,
        rest[0].label.clone(),
        spanned,
        moves,
        cleared,
        access.offset,
        mnemonic,
        operand,
    );
    Some((folded, spanned.len(), raw_statements))
}

fn named_access_op(mnemonic: Mnemonic) -> bool {
    matches!(
        mnemonic,
        mn!("A")
            | mn!("AN")
            | mn!("O")
            | mn!("ON")
            | mn!("X")
            | mn!("XN")
            | mn!("=")
            | mn!("S")
            | mn!("R")
            | mn!("FP")
            | mn!("FN")
            | mn!("L")
            | mn!("T")
    )
}

#[allow(clippy::too_many_arguments)]
fn fold_far_ops(
    start_offset: usize,
    label: Option<crate::instr::Labels>,
    spanned: &[Instr],
    moves: usize,
    cleared: usize,
    access_offset: usize,
    mnemonic: Mnemonic,
    operand: Operand,
) -> Vec<Instr> {
    let bytes = |slice: &[Instr]| slice.iter().flat_map(|i| i.bytes.clone()).collect();
    let mut folded = match cleared {
        0 => vec![Instr::op(
            start_offset,
            bytes(spanned),
            mnemonic,
            Some(operand),
        )],
        _ => vec![
            Instr::op(start_offset, bytes(&spanned[..2 + moves]), mn!("CLR"), None),
            Instr::op(
                access_offset,
                bytes(&spanned[2 + moves..]),
                mnemonic,
                Some(operand),
            ),
        ],
    };
    folded[0].label = label;
    folded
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

    /// The canonical STL expansion sums its own full steps with the
    /// operand's remainder even after a bare call lost the incoming AR2.
    #[test]
    fn a_named_far_access_sums_its_steps_after_a_bare_call() {
        let code = hex(
            "75 c8 79 58 00 00 fe 6f 00 00 fe 0a 7f d0 fe 0a 7f d0 fe 0a 7f d0 fe 0a 7f d0 \
             79 da 33 50 fe 6b 00 00 fe 6f 00 00 fe 0a 7f d0 fe 0a 7f d0 fe 0a 7f d0 \
             fe 0a 7f d0 be 5a 33 60 fe 6b 00 00 13 0a 1a 14 fe 6f 00 00 fe 0a 7f d0 \
             fe 0a 7f d0 fe 0a 7f d0 fe 0a 7f d0 be 5f 33 70 fe 6b 00 00 fe 6f 00 00 \
             fe 0a 7f d0 fe 0a 7f d0 fe 0a 7f d0 fe 0a 7f d0 79 58 33 50 fe 6b 00 00 \
             98 01 65 00",
        );
        let mut iface = Interface::from_ssbpart(&hex(
            "01 00 00 11 00 00 00 01 01 10 04 01 01 00 28 23 04 04 01 04 05 04 06 04",
        ));
        iface.instance_access = Some(crate::InstanceAccess::Ar2Relative);
        let text: Vec<_> =
            crate::test_support::decode_every_prefix(&code, &iface, &Blocks::default())
                .iter()
                .map(|instruction| instruction.text())
                .collect();
        assert_eq!(
            text,
            [
                "UC FB 200",
                "A #IN0",
                "= #STAT2",
                "L #STAT3",
                "T MW 10",
                "L MD 20",
                "T #STAT4",
                "A #STAT2",
                "= M 1.0",
            ]
        );
        assert!(!text.iter().any(|line| line.contains("+AR2")));
    }

    /// A network start inside the expansion keeps it literal, and a
    /// comment stored at the folded statement stays on it.
    #[test]
    fn a_far_access_does_not_cross_a_network_start_and_keeps_comments() {
        let code = hex(
            "79 58 00 00 fe 6f 00 00 fe 0a 7f d0 fe 0a 7f d0 fe 0a 7f d0 fe 0a 7f d0 \
             79 da 33 50 fe 6b 00 00 fe 6f 00 00 fe 0a 7f d0 fe 0a 7f d0 fe 0a 7f d0 \
             fe 0a 7f d0 be 5a 33 60 fe 6b 00 00 13 0a 1a 14 fe 6f 00 00 fe 0a 7f d0 \
             fe 0a 7f d0 fe 0a 7f d0 fe 0a 7f d0 be 5f 33 70 fe 6b 00 00 fe 6f 00 00 \
             fe 0a 7f d0 fe 0a 7f d0 fe 0a 7f d0 fe 0a 7f d0 79 58 33 50 fe 6b 00 00 \
             98 01 65 00",
        );
        let mut iface = Interface::from_ssbpart(&hex(
            "01 00 00 11 00 00 00 01 01 10 04 01 01 00 28 23 04 04 01 04 05 04 06 04",
        ));
        iface.instance_access = Some(crate::InstanceAccess::Ar2Relative);
        let blocks = Blocks::default();
        let mut table = crate::NetworkTable {
            code_lengths: vec![8, code.len() - 8],
            ..crate::NetworkTable::default()
        };
        let text = crate::stl_with_network_table(&code, &iface, &blocks, Some(&table));
        assert!(text.contains("TAR2 LD 0"), "{text}");
        assert!(text.contains("= DIX [AR2,P#1642.0]"), "{text}");
        table.code_lengths = vec![code.len()];
        table.network_texts = Some(vec![crate::NetworkText {
            entries: vec![crate::NetworkEntry {
                statement: 2,
                kind: crate::NetworkEntryKind::Inline("kept".into()),
            }],
            ..crate::NetworkText::default()
        }]);
        let lines = crate::stl_lines(&code, &iface, &blocks, Some(&table));
        let stat = lines
            .iter()
            .find(|line| line.text.contains("= #STAT2"))
            .expect("folded access");
        assert_eq!(stat.comments, ["kept"]);
    }

    /// A handwritten four-statement far access: one noncanonical `+AR2`
    /// step, whose raw statements each count as a source line.
    const FAR_FOLD: &str = "fe 6f 00 00 fe 0a 7f c8 79 da 00 58 fe 6b 00 00";

    fn far_fold_interface() -> Interface {
        let mut iface = Interface::from_ssbpart(&hex(
            "01 00 00 0b 00 00 00 10 01 01 00 00 03 10 02 01 01 01",
        ));
        iface.instance_access = Some(crate::InstanceAccess::Ar2Relative);
        iface
    }

    fn far_fold_lines(code: &str, entries: Vec<crate::NetworkEntry>) -> Vec<crate::ListingLine> {
        let iface = far_fold_interface();
        let code = hex(code);
        let table = crate::NetworkTable {
            code_lengths: vec![code.len()],
            network_texts: Some(vec![crate::NetworkText {
                title: String::new(),
                comment: String::new(),
                entries,
            }]),
            ..crate::NetworkTable::default()
        };
        crate::stl_lines(&code, &iface, &Blocks::default(), Some(&table))
    }

    fn inline_entries(
        statements: std::ops::RangeInclusive<usize>,
        prefix: &str,
    ) -> Vec<crate::NetworkEntry> {
        statements
            .map(|statement| crate::NetworkEntry {
                statement,
                kind: crate::NetworkEntryKind::Inline(format!(" {prefix}{statement}")),
            })
            .collect()
    }

    /// A compiler-generated canonical far access is one source statement:
    /// the stored comment on the following rendered statement stays there.
    #[test]
    fn canonical_far_access_keeps_rendered_statement_comments() {
        let canonical = "fe 6f 00 00 fe 0a 7f d0 fe 0a 7f d0 fe 0a 7f d0 \
                         fe 0a 7f d0 79 da 33 50 fe 6b 00 00";
        let mut iface = Interface::from_ssbpart(&hex(
            "01 00 00 11 00 00 00 01 01 10 04 01 01 00 28 23 04 04 01 04 05 04 06 04",
        ));
        iface.instance_access = Some(crate::InstanceAccess::Ar2Relative);
        let code = hex(&format!("{canonical} 68 1d"));
        let table = crate::NetworkTable {
            code_lengths: vec![code.len()],
            network_texts: Some(vec![crate::NetworkText {
                entries: vec![crate::NetworkEntry {
                    statement: 2,
                    kind: crate::NetworkEntryKind::Inline(" after".into()),
                }],
                ..crate::NetworkText::default()
            }]),
            ..crate::NetworkTable::default()
        };
        let lines = crate::stl_lines(&code, &iface, &Blocks::default(), Some(&table));
        let code_lines: Vec<_> = lines.iter().filter(|line| line.offset.is_some()).collect();
        assert_eq!(code_lines.len(), 2, "{lines:?}");
        assert_eq!(code_lines[0].comments, Vec::<String>::new());
        assert_eq!(code_lines[1].comments, [" after"]);
    }

    /// A comment on a fold's first raw statement is on the fold's line (this
    /// already held before raw statements were counted; kept as a guard).
    #[test]
    fn folded_far_access_keeps_a_comment_on_the_first_statement() {
        let lines = far_fold_lines(&format!("{FAR_FOLD} 68 1d"), inline_entries(1..=1, "first"));
        let code_lines: Vec<_> = lines.iter().filter(|line| line.offset.is_some()).collect();
        assert_eq!(code_lines.len(), 2, "{lines:?}");
        assert_eq!(code_lines[0].comments, [" first1"]);
        assert_eq!(code_lines[1].comments, Vec::<String>::new());
    }

    /// A comment stored on the raw statement after the fold belongs to that
    /// statement, not to the fold.
    #[test]
    fn folded_far_access_keeps_a_comment_on_the_statement_after() {
        let lines = far_fold_lines(&format!("{FAR_FOLD} 68 1d"), inline_entries(5..=5, "after"));
        let code_lines: Vec<_> = lines.iter().filter(|line| line.offset.is_some()).collect();
        assert_eq!(code_lines.len(), 2, "{lines:?}");
        assert_eq!(code_lines[0].comments, Vec::<String>::new());
        assert_eq!(code_lines[1].comments, [" after5"]);
    }

    /// A comment on every raw statement inside a fold stays on the fold's
    /// line, in order.
    #[test]
    fn folded_far_access_comments_inside_the_fold_stay_in_order() {
        let lines = far_fold_lines(&format!("{FAR_FOLD} 68 1d"), inline_entries(1..=4, "first"));
        let code_lines: Vec<_> = lines.iter().filter(|line| line.offset.is_some()).collect();
        assert_eq!(code_lines.len(), 2, "{lines:?}");
        assert_eq!(
            code_lines[0].comments,
            [" first1", " first2", " first3", " first4"]
        );
        assert_eq!(code_lines[1].comments, Vec::<String>::new());
    }

    /// Standalone comments inside a fold stay after the fold's line, in order,
    /// before the next statement's comments.
    #[test]
    fn folded_far_access_standalone_comments_inside_stay_in_order() {
        let entries = (1..=4)
            .map(|statement| crate::NetworkEntry {
                statement,
                kind: crate::NetworkEntryKind::Comment(format!(" first{statement}")),
            })
            .collect();
        let lines = far_fold_lines(&format!("{FAR_FOLD} 68 1d"), entries);
        let texts: Vec<_> = lines.iter().map(|line| line.text.as_str()).collect();
        let fold = lines
            .iter()
            .position(|line| line.offset.is_some())
            .expect("folded access");
        assert_eq!(
            &texts[fold + 1..fold + 5],
            ["// first1", "// first2", "// first3", "// first4"],
            "{texts:?}"
        );
        assert!(texts[fold + 5].contains("SET"), "{texts:?}");
    }

    /// Two folds in a row each keep the comments of their own raw statements,
    /// and the comment after the second fold stays on the next statement.
    #[test]
    fn folded_far_access_comments_stay_on_two_folds_in_a_row() {
        let mut entries = inline_entries(1..=4, "first");
        entries.extend((5..=8).map(|statement| crate::NetworkEntry {
            statement,
            kind: crate::NetworkEntryKind::Inline(format!(" second{}", statement - 4)),
        }));
        entries.push(crate::NetworkEntry {
            statement: 9,
            kind: crate::NetworkEntryKind::Inline(" after".into()),
        });
        let lines = far_fold_lines(&format!("{FAR_FOLD} {FAR_FOLD} 68 1d"), entries);
        let code_lines: Vec<_> = lines.iter().filter(|line| line.offset.is_some()).collect();
        assert_eq!(code_lines.len(), 3, "{lines:?}");
        assert_eq!(
            code_lines[0].comments,
            [" first1", " first2", " first3", " first4"]
        );
        assert_eq!(
            code_lines[1].comments,
            [" second1", " second2", " second3", " second4"]
        );
        assert_eq!(code_lines[2].comments, [" after"]);
    }

    /// A far access inside a residual raw frame stays literal.
    #[test]
    fn a_named_far_access_inside_a_residual_frame_stays_literal() {
        let mut iface = Interface::from_ssbpart(&hex(
            "01 00 00 11 00 00 00 01 01 10 04 01 01 00 28 23 04 04 01 04 05 04 06 04",
        ));
        iface.instance_access = Some(crate::InstanceAccess::Ar2Relative);
        let code = hex(
            "10 03 79 58 00 00 fe 6f 00 00 fe 0a 7f d0 fe 0a 7f d0 fe 0a 7f d0 fe 0a 7f d0 \
             79 da 33 50 fe 6b 00 00 10 04",
        );
        let text: Vec<_> = crate::decode_code(&code, &iface, &Blocks::default(), None)
            .instructions
            .iter()
            .map(Instr::text)
            .collect();
        assert!(text.iter().any(|line| line == "TAR2 LD 0"), "{text:?}");
        assert!(!text.iter().any(|line| line.contains("#STAT2")), "{text:?}");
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
