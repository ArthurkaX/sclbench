//! STRING payload moves through formal pointers, oracle lift371/lift373.
use super::*;
use crate::exec::state::Key;
use crate::machine::Ty;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::exec) struct LoadedText {
    pub(in crate::exec) cell: TextCell,
    version: u32,
    global: u32,
}

impl LoadedText {
    pub(in crate::exec) fn of(cell: TextCell, state: &State) -> Self {
        LoadedText {
            cell,
            version: state.vars.version(Key::Var(cell.owner.var())),
            global: state.vars.version(Key::Global),
        }
    }

    pub(in crate::exec) fn current_in(&self, vars: &crate::exec::state::Vars) -> bool {
        vars.version(Key::Var(self.cell.owner.var())) == self.version
            && vars.version(Key::Global) == self.global
    }

    pub(in crate::exec) fn current(&self, state: &State) -> bool {
        state.vars.version(Key::Var(self.cell.owner.var())) == self.version
            && state.vars.version(Key::Global) == self.global
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PayloadCopy {
    source: TextRef,
    target: TextRef,
    next: u16,
    end: u16,
}

fn span(part: TextPart) -> Option<(u16, Width)> {
    match part {
        TextPart::Len => Some((1, Width::Byte)),
        TextPart::Payload { width } => Some((1, width)),
        TextPart::Chars { first, width } => Some((u16::from(first) + 1, width)),
        _ => None,
    }
}

fn next_width(remaining: u16) -> Width {
    match remaining {
        4.. => Width::Dword,
        2.. => Width::Word,
        _ => Width::Byte,
    }
}

impl PayloadCopy {
    fn take(&mut self, source: TextCell, target: TextCell) -> Result<bool, Reason> {
        let (offset, width) = span(source.part).ok_or(Reason::Text)?;
        if self.source != source.owner
            || self.target != target.owner
            || span(target.part) != Some((offset, width))
            || offset != self.next
            || width != next_width(self.end - self.next)
        {
            return Err(Reason::Text);
        }
        self.next += crate::exec::scratch::bytes(width);
        Ok(self.next == self.end)
    }
}

impl Machine<'_> {
    pub(in crate::exec) fn load_text(
        &mut self,
        state: &State,
        mut text: TextCell,
    ) -> Result<ValueId, Reason> {
        let width = match text.part {
            TextPart::Head => Width::Dword,
            part => span(part).ok_or(Reason::Text)?.1,
        };
        text.owner = self.resolve_text_owner(state, text.owner)?;
        let bits = match width {
            Width::Byte => Bits::Byte,
            Width::Word => Bits::Word,
            Width::Dword => Bits::DWord,
            Width::Bit => return Err(Reason::Text),
        };
        let loaded = LoadedText {
            cell: text,
            version: state.vars.version(Key::Var(text.owner.var())),
            global: state.vars.version(Key::Global),
        };
        Ok(self.value(Value::Text(loaded), Ty::Bits(bits)))
    }

    /// `now` as `first`, when both are elements of one array at pointers
    /// that add up to the same address: the code computes the pointer again
    /// before each move of a copy (lsta1204 `t := arr[i]`), each time as a
    /// value of its own.
    fn same_element(&self, first: TextRef, now: TextRef) -> TextRef {
        let (TextRef::Element(a), TextRef::Element(b)) = (first, now) else {
            return now;
        };
        let (At::Value(pa) | At::Offset(pa), At::Value(pb) | At::Offset(pb)) = (a.at, b.at) else {
            return now;
        };
        match (self.sum(pa), self.sum(pb)) {
            (Some(sa), Some(sb)) if a.array == b.array => {
                if sa.same_as(sb) {
                    first
                } else {
                    now
                }
            }
            _ => now,
        }
    }

    pub(in crate::exec::text) fn transfer_payload(
        &mut self,
        state: &mut State,
        mut source: TextCell,
        mut target: TextCell,
        stmts: &mut Vec<Stmt>,
    ) -> Result<(), Reason> {
        target.owner = self.resolve_text_owner(state, target.owner)?;
        if let Some(copy) = &state.payload {
            source.owner = self.same_element(copy.source, source.owner);
            target.owner = self.same_element(copy.target, target.owner);
        }
        if state.payload.is_none() {
            self.end_copy(state)?;
            let capacity = |owner| self.frame.text_owner_capacity(owner).ok_or(Reason::Text);
            let end = u16::from(capacity(source.owner)?.min(capacity(target.owner)?)) + 2;
            if source.owner == target.owner {
                return Err(Reason::Text);
            }
            state.payload = Some(PayloadCopy {
                source: source.owner,
                target: target.owner,
                next: 1,
                end,
            });
        }
        let copy = state.payload.as_mut().ok_or(Reason::Text)?;
        if !copy.take(source, target)? {
            return Ok(());
        }
        state.payload = None;
        let mut uses = Uses::new();
        let stmt = Stmt::Assign {
            target: self.text_expr(state, target.owner, &mut uses)?,
            value: self.text_expr(state, source.owner, &mut uses)?,
        };
        self.push(state, stmt, uses, stmts)?;
        self.store(state, target.owner.var());
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cell(owner: usize, offset: u16, width: Width) -> TextCell {
        TextCell {
            owner: TextRef::Var(owner),
            part: if offset == 1 {
                TextPart::Payload { width }
            } else {
                TextPart::Chars {
                    first: (offset - 1) as u8,
                    width,
                }
            },
        }
    }

    #[test]
    fn oracle_payload_widths() {
        use Width::{Byte as B, Dword as D, Word as W};
        // lift371 FC8920/FC8922; lift373 FC8930–FC8935 use the same spans.
        for (source, target, widths) in [
            (1, 1, vec![W]),
            (2, 2, vec![W, B]),
            (3, 3, vec![D]),
            (4, 4, vec![D, B]),
            (5, 5, vec![D, W]),
            (6, 6, vec![D, W, B]),
            (8, 8, vec![D, D, B]),
            (3, 8, vec![D]),
            (8, 3, vec![D]),
        ] {
            let mut copy = PayloadCopy {
                source: TextRef::Var(0),
                target: TextRef::Var(1),
                next: 1,
                end: source.min(target) + 2,
            };
            for (i, width) in widths.iter().enumerate() {
                let offset = copy.next;
                assert_eq!(
                    copy.take(cell(0, offset, *width), cell(1, offset, *width)),
                    Ok(i + 1 == widths.len())
                );
            }
        }
    }

    #[test]
    fn refuses_partial_reordered_and_overlapping_moves() {
        for (source, target, width) in [
            (2, 2, Width::Dword),
            (1, 2, Width::Dword),
            (1, 1, Width::Word),
            (5, 5, Width::Dword),
        ] {
            let mut copy = PayloadCopy {
                source: TextRef::Var(0),
                target: TextRef::Var(1),
                next: 1,
                end: 10,
            };
            assert_eq!(
                copy.take(cell(0, source, width), cell(1, target, width)),
                Err(Reason::Text)
            );
        }
        let mut copy = PayloadCopy {
            source: TextRef::Var(0),
            target: TextRef::Var(1),
            next: 1,
            end: 10,
        };
        assert_eq!(
            copy.take(cell(0, 1, Width::Dword), cell(1, 1, Width::Dword)),
            Ok(false)
        );
        assert_eq!(
            copy.take(cell(0, 1, Width::Dword), cell(1, 1, Width::Dword)),
            Err(Reason::Text)
        );
    }
}
