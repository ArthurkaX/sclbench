//! The control flow between scanned instructions, by index.

use crate::{instr::*, labels::Resolve};
use std::collections::BTreeMap;

/// The instructions each instruction can pass control to.
pub(super) struct Cfg {
    successors: Vec<Vec<usize>>,
}

impl Cfg {
    pub(super) fn of(instructions: &[Instr], code_len: usize) -> Cfg {
        let resolve = Resolve::new(instructions, code_len);
        let index_of = instructions
            .iter()
            .enumerate()
            .map(|(index, instruction)| (instruction.offset, index))
            .collect::<BTreeMap<_, _>>();
        let successors = instructions
            .iter()
            .enumerate()
            .map(|(index, instruction)| {
                let target = resolve
                    .target(instruction)
                    .and_then(|offset| index_of.get(&offset).copied());
                let next = (index + 1 < instructions.len()).then_some(index + 1);
                successors(instruction, target, next, &index_of)
            })
            .collect();
        Cfg { successors }
    }

    pub(super) fn successors(&self, index: usize) -> &[usize] {
        &self.successors[index]
    }
}

/// `target` is where the instruction's jump lands, `None` for no jump or a
/// jump that lands on no instruction (the label pass makes it Unknown).
fn successors(
    instruction: &Instr,
    target: Option<usize>,
    next: Option<usize>,
    index_of: &BTreeMap<usize, usize>,
) -> Vec<usize> {
    match instruction.mnemonic() {
        Some(mn!("BE") | mn!("BEU")) => Vec::new(),
        Some(mn!("JU")) => target.into_iter().collect(),
        Some(mn!("JL")) => jump_list(instruction, index_of)
            .into_iter()
            .chain(target)
            .collect(),
        _ if instruction.jump().is_some() => target.into_iter().chain(next).collect(),
        _ => next.into_iter().collect(),
    }
}

/// The `JU` entries right after a `JL`: its distance counts its own two
/// words and two per entry (`opcode::jumps::list`).
fn jump_list(instruction: &Instr, index_of: &BTreeMap<usize, usize>) -> Vec<usize> {
    let Some(Jump::Relative { words }) = instruction.jump() else {
        return Vec::new();
    };
    let entries = usize::try_from((words - 2) / 2).unwrap_or(0);
    (0..entries)
        .filter_map(|entry| index_of.get(&(instruction.offset + 4 + 4 * entry)).copied())
        .collect()
}
