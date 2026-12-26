//! The label pass: every jump target gets a label, every jump names it.

use crate::{instr::*, network::NetworkTable};
use std::collections::{BTreeMap, BTreeSet};

/// Replaces the targets of all jumps by labels and labels the instructions
/// they land on. `code_len` is the length of the decoded code: a jump to it
/// lands on a trailing `NOP 0` when the block ends with one.
pub(crate) fn resolve_jumps(
    instructions: &mut [Instr],
    code_len: usize,
    network_table: Option<&NetworkTable>,
) {
    let has_jump_list = has_jump_list(instructions);
    let resolve = Resolve::new(instructions, code_len);
    // Invalid destinations cannot carry labels. Preserve their bytes for the
    // same Unknown rendering used by the decoder.
    for instruction in instructions.iter_mut() {
        if matches!(instruction.jump(), Some(Jump::Relative { .. }))
            && resolve.target(instruction).is_none()
        {
            instruction.kind = InstrKind::Unknown;
        }
    }
    let mut targets = stored_jump_order(instructions, network_table, &resolve);
    let mut seen = targets.iter().copied().collect::<BTreeSet<_>>();
    targets.extend(
        jump_targets(instructions, has_jump_list, &resolve)
            .into_iter()
            .filter(|target| seen.insert(*target)),
    );
    let named = named_targets(instructions, network_table, &resolve);
    let symbolic = !named.is_empty() && named.len() == targets.len();
    // Taken before any jump is renamed: a renamed jump no longer has a
    // target.
    let landing = instructions
        .iter()
        .map(|instruction| resolve.target(instruction))
        .collect::<Vec<_>>();
    for (n, target) in targets.iter().enumerate() {
        let generated = || Label::generated(n + 1);
        let label = if symbolic {
            named
                .get(target)
                .cloned()
                .map(Label::Stored)
                .unwrap_or_else(generated)
        } else {
            generated()
        };
        // Every jump to a label carries its name, not only the first one.
        for (instruction, landing) in instructions.iter_mut().zip(&landing) {
            if *landing == Some(*target)
                && let InstrKind::Op {
                    operand: Some(Operand::Jump(jump)),
                    ..
                } = &mut instruction.kind
            {
                *jump = Jump::Label(label.clone());
            }
        }
        if let Some(instruction) = instructions
            .iter_mut()
            .find(|instruction| instruction.offset == *target)
        {
            instruction.label = Labels::joined(Some(label.into()), instruction.label.take());
        }
    }
}

/// The offset of a `NOP 0` that ends the code, if any.
fn terminal_nop(instructions: &[Instr], code_len: usize) -> Option<usize> {
    instructions
        .last()
        .filter(|instruction| {
            instruction.bytes == [0x00, 0x00]
                && instruction.offset.saturating_add(instruction.bytes.len()) == code_len
        })
        .map(|instruction| instruction.offset)
}

fn has_jump_list(instructions: &[Instr]) -> bool {
    instructions
        .iter()
        .any(|instruction| instruction.mnemonic() == Some(mn!("JL")))
}

/// Where the relative jumps of a decoded code land; shared by the label pass
/// and the control flow of the register facts (`flow`).
pub(crate) struct Resolve {
    code_len: usize,
    terminal_nop: Option<usize>,
    instruction_offsets: BTreeSet<usize>,
}

impl Resolve {
    pub(crate) fn new(instructions: &[Instr], code_len: usize) -> Resolve {
        let terminal_nop = if has_jump_list(instructions) {
            None
        } else {
            terminal_nop(instructions, code_len)
        };
        Resolve {
            code_len,
            terminal_nop,
            instruction_offsets: instructions
                .iter()
                .map(|instruction| instruction.offset)
                .collect(),
        }
    }

    /// The byte offset a jump lands on. A jump past the last instruction
    /// lands on the trailing `NOP 0`; only instruction starts are valid.
    pub(crate) fn target(&self, instruction: &Instr) -> Option<usize> {
        let target = usize::try_from(instruction.jump_target()?).ok()?;
        let target = match self.terminal_nop {
            Some(nop) if target == self.code_len => nop,
            _ => target,
        };
        self.instruction_offsets.contains(&target).then_some(target)
    }
}

/// Distinct jump targets in label order: by offset, except in a block with a
/// jump list, where STEP 7 numbers the `JU` targets first, then the `JL`
/// targets, then the rest, each in code order.
fn jump_targets(instructions: &[Instr], has_jump_list: bool, resolve: &Resolve) -> Vec<usize> {
    if has_jump_list {
        let group = |instruction: &Instr| match instruction.mnemonic() {
            Some(mn!("JU")) => 0,
            Some(mn!("JL")) => 1,
            _ => 2,
        };
        let mut ordered = Vec::new();
        for wanted in 0..3 {
            ordered.extend(
                instructions
                    .iter()
                    .filter(|instruction| group(instruction) == wanted)
                    .filter_map(|instruction| resolve.target(instruction)),
            );
        }
        // A target can come in several groups; it keeps its first number,
        // so no instruction carries two labels.
        let mut seen = BTreeSet::new();
        ordered.retain(|target| seen.insert(*target));
        ordered
    } else {
        let mut sorted = instructions
            .iter()
            .filter_map(|instruction| resolve.target(instruction))
            .collect::<Vec<_>>();
        sorted.sort_unstable();
        sorted.dedup();
        sorted
    }
}

/// Distinct jump targets in the order of the code subblock's jump table.
/// STEP 7 numbers generated labels (`M001`, …) in this order, not by offset:
/// in every uploaded block with labels of the gate rows (36 blocks, two
/// projects) the n-th distinct target of the table is `M00n`, while offset
/// order fitted 15 of them.
fn stored_jump_order(
    instructions: &[Instr],
    network_table: Option<&NetworkTable>,
    resolve: &Resolve,
) -> Vec<usize> {
    let mut seen = BTreeSet::new();
    network_table
        .map(|table| table.jump_offsets.as_slice())
        .unwrap_or_default()
        .iter()
        .filter_map(|offset| {
            instructions
                .iter()
                .find(|instruction| instruction.offset == *offset)
                .and_then(|instruction| resolve.target(instruction))
        })
        .filter(|target| seen.insert(*target))
        .collect()
}

/// STEP 7 stores the source label of every jump in the block's info
/// subblock, one per jump in the code subblock's jump table, in the same
/// order. They are used when they cover every jump target; otherwise the
/// labels are generated.
/// The stored label names of the jump targets of the unlabelled
/// `instructions`, by target offset.
pub(crate) fn stored_labels(
    instructions: &[Instr],
    code_len: usize,
    network_table: Option<&NetworkTable>,
) -> BTreeMap<usize, String> {
    named_targets(
        instructions,
        network_table,
        &Resolve::new(instructions, code_len),
    )
}

/// Whether any label of `instructions` was generated by the decoder (`Mnnn`)
/// rather than read from the block's stored label names.
pub fn has_generated_labels(instructions: &[Instr]) -> bool {
    instructions.iter().any(|instruction| {
        instruction.label.as_ref().is_some_and(|labels| {
            labels
                .names()
                .any(|label| matches!(label, Label::Generated(_)))
        }) || matches!(instruction.jump(), Some(Jump::Label(Label::Generated(_))))
    })
}

/// Renumbers every label in the order it is first defined in the code
/// (`M001`, `M002`, ...), both at the definition and at every jump that
/// names it. `project diff-text --ignore-label-names` uses this when one
/// side lost its stored source label names: the neutral numbers compare
/// label positions without giving either side invented names.
pub fn neutralize_labels(instructions: &mut [Instr]) {
    let mut map = BTreeMap::new();
    for instruction in instructions.iter() {
        if let Some(labels) = &instruction.label {
            for label in labels.names() {
                if !map.contains_key(label) {
                    let number = map.len() + 1;
                    map.insert(label.clone(), Label::generated(number));
                }
            }
        }
    }
    for instruction in instructions.iter_mut() {
        if let Some(labels) = &instruction.label {
            instruction.label = Some(
                labels.mapped(|label| map.get(label).cloned().unwrap_or_else(|| label.clone())),
            );
        }
        if let InstrKind::Op {
            operand: Some(Operand::Jump(Jump::Label(label))),
            ..
        } = &mut instruction.kind
            && let Some(neutral) = map.get(label)
        {
            *label = neutral.clone();
        }
    }
}

fn named_targets(
    instructions: &[Instr],
    network_table: Option<&NetworkTable>,
    resolve: &Resolve,
) -> BTreeMap<usize, String> {
    let mut named = BTreeMap::new();
    let Some(table) = network_table else {
        return named;
    };
    if table.jump_offsets.len() != table.labels.len() || table.labels.is_empty() {
        return named;
    }
    for (offset, name) in table.jump_offsets.iter().zip(&table.labels) {
        let target = instructions
            .iter()
            .find(|instruction| instruction.offset == *offset && instruction.jump().is_some())
            .and_then(|instruction| resolve.target(instruction));
        if let Some(target) = target
            && !name.is_empty()
        {
            named.insert(target, name.clone());
        }
    }
    named
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Mnemonic;
    use crate::{Interface, decode::tests::lines};

    fn jump(offset: usize, mnemonic: Mnemonic, jump: Jump) -> Instr {
        Instr::op(offset, vec![0; 4], mnemonic, Some(Operand::Jump(jump)))
    }

    fn nop(offset: usize) -> Instr {
        Instr::op(
            offset,
            vec![0, 0],
            mn!("NOP"),
            Some(Operand::Const(Constant::Int(0))),
        )
    }

    fn labels(instructions: &[Instr]) -> Vec<Option<String>> {
        instructions
            .iter()
            .map(|instruction| instruction.label.as_ref().map(Labels::to_string))
            .collect()
    }

    #[test]
    fn labels_targets_in_offset_order() {
        let mut code = vec![
            jump(0, mn!("JC"), Jump::Relative { words: 5 }),
            jump(4, mn!("JU"), Jump::Relative { words: 1 }),
            nop(6),
            nop(8),
            nop(10),
        ];
        resolve_jumps(&mut code, 12, None);
        assert_eq!(code[0].jump(), Some(&Jump::Label(Label::generated(2))));
        assert_eq!(code[1].jump(), Some(&Jump::Label(Label::generated(1))));
        assert_eq!(
            labels(&code),
            [None, None, Some("M001".into()), None, Some("M002".into())]
        );
    }

    #[test]
    fn generated_labels_follow_the_jump_table() {
        // The code above, whose table lists the jump at 0 first: its far
        // target is M001 although the near one comes first.
        let mut code = vec![
            jump(0, mn!("JC"), Jump::Relative { words: 5 }),
            jump(4, mn!("JU"), Jump::Relative { words: 1 }),
            nop(6),
            nop(8),
            nop(10),
        ];
        let table = NetworkTable {
            jump_offsets: vec![0, 4],
            ..NetworkTable::default()
        };
        resolve_jumps(&mut code, 12, Some(&table));
        assert_eq!(
            labels(&code),
            [None, None, Some("M002".into()), None, Some("M001".into())]
        );
        // A jump the table does not list numbers after the listed ones.
        let mut code = vec![
            jump(0, mn!("JC"), Jump::Relative { words: 5 }),
            jump(4, mn!("JU"), Jump::Relative { words: 1 }),
            nop(6),
            nop(8),
            nop(10),
        ];
        let table = NetworkTable {
            jump_offsets: vec![0],
            ..NetworkTable::default()
        };
        resolve_jumps(&mut code, 12, Some(&table));
        assert_eq!(
            labels(&code),
            [None, None, Some("M002".into()), None, Some("M001".into())]
        );
    }

    #[test]
    fn jump_past_the_end_lands_on_a_trailing_nop() {
        let mut code = vec![jump(0, mn!("JU"), Jump::Relative { words: 3 }), nop(4)];
        resolve_jumps(&mut code, 6, None);
        assert_eq!(code[0].jump(), Some(&Jump::Label(Label::generated(1))));
        assert_eq!(code[1].label, Some(Label::generated(1).into()));
    }

    #[test]
    fn target_outside_the_block_becomes_unknown() {
        // A backward jump before offset 0 has no target to label.
        let mut code = vec![nop(0), jump(2, mn!("JU"), Jump::Relative { words: -2 })];
        resolve_jumps(&mut code, 6, None);
        assert!(code[1].is_unknown());
        assert_eq!(code[1].bytes, [0; 4]);
        assert_eq!(labels(&code), [None, None]);
    }

    #[test]
    fn jump_destinations_must_be_instruction_starts() {
        let cases = [
            (
                "middle",
                vec![
                    jump(0, mn!("JU"), Jump::Relative { words: 3 }),
                    Instr::op(4, vec![1, 2, 3, 4], mn!("DTR"), None),
                ],
                8,
                false,
            ),
            (
                "past end",
                vec![jump(0, mn!("JU"), Jump::Relative { words: 4 }), nop(4)],
                6,
                false,
            ),
            (
                "terminal nop",
                vec![jump(0, mn!("JU"), Jump::Relative { words: 3 }), nop(4)],
                6,
                true,
            ),
            (
                "forward",
                vec![jump(0, mn!("JU"), Jump::Relative { words: 2 }), nop(4)],
                6,
                true,
            ),
            (
                "backward",
                vec![nop(0), jump(2, mn!("JU"), Jump::Relative { words: -1 })],
                6,
                true,
            ),
        ];
        for (name, mut code, code_len, valid) in cases {
            resolve_jumps(&mut code, code_len, None);
            assert_eq!(code.iter().any(Instr::is_unknown), !valid, "{name}");
            if valid {
                assert!(
                    code.iter().any(|instruction| instruction.label.is_some()),
                    "{name}"
                );
            }
        }
    }

    #[test]
    fn jump_list_blocks_number_ju_targets_first() {
        let mut code = vec![
            jump(0, mn!("JL"), Jump::Relative { words: 6 }),
            jump(4, mn!("JU"), Jump::Relative { words: 5 }),
            jump(8, mn!("JC"), Jump::Relative { words: 1 }),
            nop(10),
            nop(12),
            nop(14),
        ];
        resolve_jumps(&mut code, 16, None);
        assert_eq!(code[0].jump(), Some(&Jump::Label(Label::generated(2))));
        assert_eq!(code[1].jump(), Some(&Jump::Label(Label::generated(1))));
        assert_eq!(code[2].jump(), Some(&Jump::Label(Label::generated(3))));
        assert_eq!(
            labels(&code),
            [
                None,
                None,
                None,
                Some("M003".into()),
                Some("M002".into()),
                Some("M001".into())
            ]
        );
    }

    #[test]
    fn jump_list_target_named_twice_gets_one_label() {
        // The JU and JC land on the same NOP; it keeps the JU's number.
        let mut code = vec![
            jump(0, mn!("JL"), Jump::Relative { words: 6 }),
            jump(4, mn!("JU"), Jump::Relative { words: 3 }),
            jump(8, mn!("JC"), Jump::Relative { words: 1 }),
            nop(10),
            nop(12),
        ];
        resolve_jumps(&mut code, 14, None);
        assert_eq!(code[1].jump(), Some(&Jump::Label(Label::generated(1))));
        assert_eq!(code[2].jump(), Some(&Jump::Label(Label::generated(1))));
        assert_eq!(code[3].text(), "M001: NOP 0");
        assert_eq!(code[4].label, Some(Label::generated(2).into()));
    }

    #[test]
    fn relative_jumps_label_their_targets() {
        let cases: &[(&[u8], &[&str])] = &[
            (
                &[0xff, 0x98, 0x00, 0x03, 0x68, 0x06, 0x00, 0x00],
                &["JNB M001", "DTR", "M001: NOP 0"],
            ),
            (
                &[0xff, 0xf8, 0x00, 0x03, 0x68, 0x06, 0x00, 0x00],
                &["JC M001", "DTR", "M001: NOP 0"],
            ),
            (
                &[0x70, 0x0b, 0x00, 0x03, 0x68, 0x06, 0x00, 0x00],
                &["JU M001", "DTR", "M001: NOP 0"],
            ),
            (
                &[
                    0x70, 0x09, 0x00, 0x01, 0x70, 0x0b, 0x00, 0x03, 0x00, 0x00, 0x00, 0x00, 0x65,
                    0x00,
                ],
                &["JL M002", "JU M001", "M002: NOP 0", "M001: NOP 0"],
            ),
            (
                &[0xff, 0xb8, 0, 3, 0, 0, 0x65, 0],
                &["JCN M001", "M001: NOP 0"],
            ),
        ];
        for (bytes, expected) in cases {
            assert_eq!(
                lines(bytes, &Interface::default()),
                *expected,
                "{bytes:02x?}"
            );
        }
    }

    /// Rows are `(network table, stored label names, code, expected lines)`.
    type Case<'a> = (&'a [u8], &'a [&'a str], &'a [u8], &'a [&'a str]);

    #[test]
    fn stored_label_names_replace_generated_ones_only_when_they_cover_the_targets() {
        let cases: &[Case] = &[
            // One network of 8 bytes, one jump at byte 0 (word 0).
            (
                &[0x01, 0x00, 0x08, 0x00, 0x01, 0x00, 0x00, 0x00],
                &["GO_ON"],
                &[0x70, 0x0b, 0x00, 0x03, 0x68, 0x06, 0x00, 0x00],
                &["JU GO_ON", "DTR", "GO_ON: NOP 0"],
            ),
            // Jumps at bytes 0 and 4, both landing on the trailing NOP.
            (
                &[0x01, 0x00, 0x0a, 0x00, 0x02, 0x00, 0x00, 0x00, 0x02, 0x00],
                &["_1", "_1"],
                &[0xff, 0xb8, 0x00, 0x05, 0xff, 0xb8, 0x00, 0x03, 0x00, 0x00],
                &["JCN _1", "JCN _1", "_1: NOP 0"],
            ),
            // One name for two distinct targets: the stored names cannot be
            // trusted, so the generated ones stay.
            (
                &[0x01, 0x00, 0x0c, 0x00, 0x01, 0x00, 0x00, 0x00],
                &["_1"],
                &[
                    0xff, 0xb8, 0x00, 0x02, 0xff, 0xb8, 0x00, 0x02, 0x68, 0x06, 0x00, 0x00,
                ],
                &["JCN M001", "M001: JCN M002", "M002: DTR", "NOP 0"],
            ),
        ];
        for (table, names, code, expected) in cases {
            let table = NetworkTable::parse(table)
                .unwrap()
                .with_labels(names.iter().map(|name| (*name).to_owned()).collect());
            let decoded = crate::decode_with_network_table(
                code,
                &Interface::default(),
                &crate::Blocks::default(),
                Some(&table),
            );
            let actual: Vec<String> = decoded.iter().map(crate::decode::tests::line).collect();
            assert_eq!(actual, *expected, "{code:02x?}");
        }
    }

    #[test]
    fn generated_labels_are_detected_and_neutralized_in_definition_order() {
        let mut code = vec![
            jump(0, mn!("JU"), Jump::Label(Label::from("SECOND"))),
            jump(4, mn!("JC"), Jump::Label(Label::from("FIRST"))),
            nop(8),
            nop(10),
        ];
        code[2].label = Some(Label::from("FIRST").into());
        code[3].label = Some(Label::from("SECOND").into());
        assert!(!has_generated_labels(&code));
        neutralize_labels(&mut code);
        assert_eq!(
            labels(&code),
            [None, None, Some("M001".into()), Some("M002".into())]
        );
        assert_eq!(code[0].jump(), Some(&Jump::Label(Label::generated(2))));
        assert_eq!(code[1].jump(), Some(&Jump::Label(Label::generated(1))));
        assert!(has_generated_labels(&code));
    }
}
