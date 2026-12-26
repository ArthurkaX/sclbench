//! STRING_TO_CHAR and CHAR_TO_STRING: the compiler reads and writes the
//! first double word of a STRING, `[capacity][length][char 1][char 2]` (the
//! fourth byte of a `STRING[1]` is padding), whatever its capacity (oracle
//! lstr1204: lengths 1, 2, 10 and 254, temporaries, statics, outputs and DB
//! members, the in/out of an FC, with and without the options).
//!
//! `c := STRING_TO_CHAR(s)` is `L <s as DWORD>; SRW 8; AW W#16#FF; T #c`:
//! the first character is the low byte of the high word, which the shift
//! brings down. CHAR_TO_STRING `s := CHAR_TO_STRING(c)` is `L #c; SLW 8; L
//! <s as DWORD>; AD DW#16#FF0000FF; OD DW#16#10000; OD; T <s as DWORD>`: the
//! character moves to the first character's place, the length becomes 1,
//! the capacity stays. Where the STRING is a call's argument or a DB's
//! member, the compiler builds it as an anonymous `STRING[1]` in the
//! scratch area, whose header `L W#16#100; T LW n` it stores first (lstr1204
//! FB 26281, megaupl2-compiled mega11 FC88). The stages stand as values of
//! their own: only the whole sequence is SCL.

use super::*;
use crate::exec::state::Vars;
use crate::machine::{Shift, Ty};

/// The part of the sequence a value is the result of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::exec) enum TextStage {
    /// The first double word shifted right by a byte: the character is in
    /// the low byte (`of` the loaded double word).
    Byte,
    /// STRING_TO_CHAR (`of` the loaded double word).
    ToChar,
    /// A CHAR moved to the first character's place (`of` the CHAR).
    CharPlaced,
    /// The double word of a STRING with the length and the first character
    /// cleared (`of` the double word).
    Cleared,
    /// The same with the length set to 1.
    Measured,
    /// CHAR_TO_STRING (`of` the CHAR, `with` the double word it replaced).
    FromChar,
    /// The header of an anonymous `STRING[1]` in the scratch area, read as
    /// a double word: capacity 1, length 0 (`of` the header's constant).
    Fresh,
    /// The first double word of a call's STRING result held in scratch
    /// (`of` the call's value): `MID`, `LEFT` and the other functions
    /// leave an anonymous `STRING[254]` there, which STRING_TO_CHAR reads
    /// (oracle lsta1204).
    Result,
}

/// The mask that keeps the capacity and the fourth byte.
const KEEP_CAPACITY: u32 = 0xFF00_00FF;
/// The length 1: the second byte of the double word.
const LENGTH_ONE: u32 = 0x0001_0000;
/// The header of a `STRING[1]` of length 0.
const EMPTY_HEADER: u32 = 0x0100;

impl Machine<'_> {
    fn text_head(&self, value: ValueId) -> Option<TextCell> {
        match &self.nodes[value].value {
            Value::Text(loaded) if loaded.cell.part == TextPart::Head => Some(loaded.cell),
            _ => None,
        }
    }

    fn stage_of(&self, value: ValueId) -> Option<(TextStage, ValueId, Option<ValueId>)> {
        match self.nodes[value].value {
            Value::TextStage { stage, of, with } => Some((stage, of, with)),
            _ => None,
        }
    }

    fn stage(&mut self, stage: TextStage, of: ValueId, with: Option<ValueId>, ty: Ty) -> ValueId {
        self.value(Value::TextStage { stage, of, with }, ty)
    }

    /// A double word loaded from scratch where the code stored the header
    /// of an anonymous `STRING[1]`.
    pub(in crate::exec) fn fresh_head(&mut self, state: &State, offset: u16) -> Option<ValueId> {
        let spill = *state.scratch.get(&offset)?;
        let header = match self.nodes[spill.value].value {
            Value::Const(Literal::Bits {
                bits: Bits::Word,
                value,
            }) if spill.width == Width::Word => value,
            _ => return None,
        };
        (header == EMPTY_HEADER)
            .then(|| self.stage(TextStage::Fresh, spill.value, None, Ty::Bits(Bits::DWord)))
    }

    /// A double word loaded from scratch where a call left its STRING
    /// result.
    pub(in crate::exec) fn result_head(&mut self, state: &State, offset: u16) -> Option<ValueId> {
        let &call = state.texts.get(&offset)?;
        let of = self.value(Value::Call(call), Ty::Bits(Bits::DWord));
        Some(self.stage(TextStage::Result, of, None, Ty::Bits(Bits::DWord)))
    }

    /// `SRW 8` of the first double word, `SLW 8` of a CHAR.
    pub(in crate::exec) fn text_shift(
        &mut self,
        state: &mut State,
        shift: Shift,
        count: u8,
    ) -> Option<()> {
        let mut of = state.accu1?;
        // The next statement's `SRW 8` finds the double word just stored in
        // ACCU1: it reads the STRING back.
        if let Some((held, cell)) = state.head_stored
            && held == of
            && (shift, count) == (Shift::Shr, 8)
        {
            of = self.value(
                Value::Text(LoadedText::of(cell, state)),
                Ty::Bits(Bits::DWord),
            );
        }
        let (stage, ty) = match (shift, count) {
            (Shift::Shr, 8)
                if self.text_head(of).is_some()
                    || matches!(self.stage_of(of), Some((TextStage::Result, ..))) =>
            {
                (TextStage::Byte, Ty::Bits(Bits::Word))
            }
            (Shift::Shl, 8) if self.nodes[of].ty == Ty::Char => {
                (TextStage::CharPlaced, Ty::Bits(Bits::Word))
            }
            _ => return None,
        };
        state.accu1 = Some(self.stage(stage, of, None, ty));
        Some(())
    }

    /// `AW W#16#FF` of the shifted double word, `AD DW#16#FF0000FF` of the
    /// double word itself.
    pub(in crate::exec) fn text_mask(
        &mut self,
        state: &mut State,
        width: Width,
        ones: u32,
    ) -> Option<()> {
        let accu = state.accu1?;
        let (stage, of, ty) = match (self.stage_of(accu), width, ones) {
            (Some((TextStage::Byte, of, _)), Width::Word, 0xFF) => {
                (TextStage::ToChar, of, Ty::Char)
            }
            (Some((TextStage::Fresh, ..)), Width::Dword, KEEP_CAPACITY) => {
                (TextStage::Cleared, accu, Ty::Bits(Bits::DWord))
            }
            (None, Width::Dword, KEEP_CAPACITY) if self.text_head(accu).is_some() => {
                (TextStage::Cleared, accu, Ty::Bits(Bits::DWord))
            }
            _ => return None,
        };
        state.accu1 = Some(self.stage(stage, of, None, ty));
        Some(())
    }

    /// `OD DW#16#10000`: the length 1 into the cleared double word.
    pub(in crate::exec) fn or_mask_step(
        &mut self,
        state: &mut State,
        ones: u32,
    ) -> Result<(), Reason> {
        let accu = state.accu1.ok_or(Reason::UnknownState)?;
        match self.stage_of(accu) {
            Some((TextStage::Cleared, of, _)) if ones == LENGTH_ONE => {
                state.accu1 =
                    Some(self.stage(TextStage::Measured, of, None, Ty::Bits(Bits::DWord)));
                Ok(())
            }
            _ => Err(Reason::Mixed),
        }
    }

    /// `OD` of the placed CHAR and the double word with the length set.
    pub(in crate::exec) fn text_join(&mut self, state: &mut State) -> Option<()> {
        let (TextStage::CharPlaced, character, _) = self.stage_of(state.accu2?)? else {
            return None;
        };
        let (TextStage::Measured, replaced, _) = self.stage_of(state.accu1?)? else {
            return None;
        };
        state.accu1 = Some(self.stage(
            TextStage::FromChar,
            character,
            Some(replaced),
            Ty::Bits(Bits::DWord),
        ));
        Some(())
    }

    /// `T` of CHAR_TO_STRING's double word into the STRING's first double
    /// word: `s := CHAR_TO_STRING(c)`, where the double word it kept the
    /// capacity of was the STRING's own.
    pub(in crate::exec) fn transfer_head(
        &mut self,
        state: &mut State,
        text: TextCell,
        value: ValueId,
        stmts: &mut Vec<Stmt>,
    ) -> Result<(), Reason> {
        let Some((TextStage::FromChar, character, Some(replaced))) = self.stage_of(value) else {
            return Err(Reason::Text);
        };
        let owner = self.resolve_text_owner(state, text.owner)?;
        if self.text_head(replaced).map(|head| head.owner) != Some(text.owner) {
            return Err(Reason::Text);
        }
        let mut uses = Uses::new();
        let stmt = Stmt::Assign {
            target: self.text_expr(state, owner, &mut uses)?,
            value: Expr::Call {
                name: "CHAR_TO_STRING",
                args: vec![self.expr(&state.vars, character, &mut uses)?],
            },
        };
        self.push(state, stmt, uses, stmts)?;
        self.store(state, owner.var());
        state.head_stored = Some((value, TextCell { owner, ..text }));
        Ok(())
    }

    /// The anonymous STRING a CHAR_TO_STRING built in scratch at `byte`, as
    /// the expression the call or copy that reads it takes, and the bytes
    /// it spends.
    pub(in crate::exec) fn scratch_char(
        &self,
        state: &State,
        byte: u16,
        uses: &mut Uses,
    ) -> Option<(Expr, std::ops::Range<u32>)> {
        let spill = state.scratch.get(&byte)?;
        let (TextStage::FromChar, character, Some(replaced)) = self.stage_of(spill.value)? else {
            return None;
        };
        let (TextStage::Fresh, ..) = self.stage_of(replaced)? else {
            return None;
        };
        let expr = self.expr(&state.vars, character, uses).ok()?;
        let call = Expr::Call {
            name: "CHAR_TO_STRING",
            args: vec![expr],
        };
        Some((call, span(byte, CHAR_STRING_BYTES)))
    }

    /// The expression of a stage that is a function: `STRING_TO_CHAR(s)`.
    pub(in crate::exec) fn stage_expr(
        &self,
        vars: &Vars,
        stage: TextStage,
        of: ValueId,
        uses: &mut Uses,
    ) -> Result<Expr, Reason> {
        if let (TextStage::ToChar, Some((TextStage::Result, call, _))) = (stage, self.stage_of(of))
        {
            return Ok(Expr::Call {
                name: "STRING_TO_CHAR",
                args: vec![self.expr(vars, call, uses)?],
            });
        }
        match (stage, &self.nodes[of].value) {
            (TextStage::ToChar, Value::Text(loaded)) if loaded.current_in(vars) => {
                let TextRef::Var(var) = loaded.cell.owner else {
                    return Err(Reason::Text);
                };
                Ok(Expr::Call {
                    name: "STRING_TO_CHAR",
                    args: vec![Expr::Var(self.frame.name(var).to_owned())],
                })
            }
            (TextStage::ToChar, _) => Err(Reason::StaleValue),
            _ => Err(Reason::Text),
        }
    }
}

/// The bytes of an anonymous `STRING[1]`: three, padded to a word.
const CHAR_STRING_BYTES: u16 = 4;
