//! Basic blocks of the steps, in code order, with validated jump targets.
//! A backward jump is admitted as a loop's back edge: the compiler lays a
//! loop out as one contiguous span from its header to its last back edge
//! (lift-notes: FOR, WHILE and REPEAT, oracle lift2 FC 1710, 1711, 1713),
//! entered only through the header and nested whole in any outer loop.

use crate::{
    error::{Reason, Unsupported},
    machine::{Located, Step, When},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    ops::Range,
};

pub(crate) struct Block {
    /// Indices into the steps.
    pub(crate) steps: Range<usize>,
    pub(crate) exit: Exit,
    /// Blocks that pass control here, in code order.
    pub(crate) preds: Vec<usize>,
    /// For a loop header, the last block that jumps back to it.
    pub(crate) latch: Option<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Exit {
    /// Into the next block.
    Fall,
    Goto(usize),
    /// `JCN` (`on` FALSE) or `JC` (`on` TRUE): to `target` when the RLO
    /// is `on`, else into the next block.
    Branch {
        target: usize,
        on: bool,
    },
    /// `BE`, or the end of the code.
    End,
}

pub(crate) struct Blocks<'s> {
    pub(crate) steps: &'s [Located],
    pub(crate) blocks: Vec<Block>,
}

impl Blocks<'_> {
    pub(crate) fn offset(&self, block: usize) -> usize {
        self.steps[self.blocks[block].steps.start].offset
    }
}

pub(crate) fn blocks(steps: &[Located]) -> Result<Blocks<'_>, Unsupported> {
    // A jump lands on the first of the steps one instruction became: the
    // TIME_TO_DINT a load's copy of the OK flag stands for follows the load
    // at its offset, `A7d9: L #t; CLR; A L 24.1; SAVE` for a CASE's `ELSE i
    // := DINT_TO_INT(TIME_TO_DINT(t))` (the pairwise fuzzer, seed 78's
    // FC20152).
    let index_of = steps
        .iter()
        .enumerate()
        .rev()
        .map(|(index, located)| (located.offset, index))
        .collect::<BTreeMap<_, _>>();
    let mut leaders = vec![0];
    let mut targets = BTreeSet::new();
    for (index, located) in steps.iter().enumerate() {
        match located.step {
            Step::Jump { target, .. } => {
                let &target = index_of
                    .get(&target)
                    .ok_or(Unsupported::at(located.offset, Reason::JumpTarget))?;
                leaders.extend([target, index + 1]);
                targets.insert(target);
            }
            Step::End => leaders.push(index + 1),
            _ => {}
        }
    }
    // The `JU` of an IF folded to FALSE, over code no jump reaches, is a
    // block of its own: the statements before it end where the IF before
    // ends, whose THEN's `JU` the compiler threads past it, `JU A7d0; ..;
    // JU A7d2; A7d0: L 0; T #iq; JU A7d2; L 2.000000e+00; ..; A7d2:` for
    // `IF FALSE THEN .. ELSE iq := 0; END_IF; IF FALSE THEN .. ELSE ..`
    // (oracle lift649b FC1495, FC1496, FC1498; the pairwise fuzzer found
    // it, seed 29's FC20046). A `JCN` right after it is such code too: a
    // dead ELSIF whose condition an FB's static just given it leaves in
    // the RLO, `A #ib; = #sb; ..; JU A7d1; JCN A7d2` (oracle lift744
    // FB16770-FB16777; the pairwise fuzzer, seed 861's FB20261); a `JU`
    // right after it is the dead `JU` after a RETURN.
    let folded = (0..steps.len().saturating_sub(1))
        .filter(|&index| {
            matches!(
                steps[index].step,
                Step::Jump {
                    when: When::Always,
                    ..
                }
            ) && !matches!(
                steps[index + 1].step,
                Step::Jump {
                    when: When::Always,
                    ..
                }
            ) && !targets.contains(&(index + 1))
        })
        .collect::<Vec<_>>();
    leaders.extend(folded);
    leaders.retain(|&leader| leader < steps.len());
    leaders.sort_unstable();
    leaders.dedup();
    let block_of = |step: usize| leaders.binary_search(&step).ok();
    let mut blocks = Vec::new();
    for (number, &start) in leaders.iter().enumerate() {
        let end = leaders.get(number + 1).copied().unwrap_or(steps.len());
        let last = &steps[end - 1];
        let exit = match last.step {
            Step::End => Exit::End,
            Step::Jump { target, when } => {
                // Every target was made a leader above.
                let target = index_of
                    .get(&target)
                    .and_then(|&index| block_of(index))
                    .ok_or(Unsupported::at(last.offset, Reason::JumpTarget))?;
                match when {
                    When::Always => Exit::Goto(target),
                    _ if end == steps.len() => {
                        return Err(Unsupported::at(last.offset, Reason::Structure));
                    }
                    When::Set => Exit::Branch { target, on: true },
                    When::Clear => Exit::Branch { target, on: false },
                    // A JM outside a template.
                    When::Minus => {
                        return Err(Unsupported::at(
                            last.offset,
                            Reason::Instruction { text: "JM".into() },
                        ));
                    }
                }
            }
            _ if end == steps.len() => Exit::End,
            _ => Exit::Fall,
        };
        blocks.push(Block {
            steps: start..end,
            exit,
            preds: Vec::new(),
            latch: None,
        });
    }
    for number in 0..blocks.len() {
        let successors = match blocks[number].exit {
            Exit::Fall => vec![number + 1],
            Exit::Goto(target) => vec![target],
            Exit::Branch { target, .. } => vec![number + 1, target],
            Exit::End => Vec::new(),
        };
        for successor in successors {
            blocks[successor].preds.push(number);
            if successor <= number {
                blocks[successor].latch = Some(number);
            }
        }
    }
    let blocks = Blocks { steps, blocks };
    blocks.check_loops()?;
    Ok(blocks)
}

impl Blocks<'_> {
    /// Every block inside a loop is reached only from inside it, so a jump
    /// into a loop or out of it backwards is refused.
    fn check_loops(&self) -> Result<(), Unsupported> {
        for (header, block) in self.blocks.iter().enumerate() {
            let Some(latch) = block.latch else { continue };
            for inner in header + 1..=latch {
                if self.blocks[inner]
                    .preds
                    .iter()
                    .any(|&pred| pred < header || pred > latch)
                {
                    return Err(Unsupported::at(self.offset(inner), Reason::LoopEntry));
                }
            }
        }
        Ok(())
    }
}
