//! `T` into a variable: the statement it makes, the conversion its type
//! takes, and what ACCU1 still holds afterwards — the value stored, which
//! the next operation of that type reuses ([`Machine::transfer`]). A bit
//! string constant into a global DB's number is written to the DB's
//! absolute word ([`Machine::absolute_literal`]).

use super::{
    Composed, Machine, State, Syntax, Uses, Value, ValueId, call::Destination,
    recover::literal_expr,
};
use crate::{
    ast::{Expr, Stmt},
    error::Reason,
    machine::{Convert, Temporal, Ty},
};

impl Machine<'_> {
    /// `T` into a variable, of a value its type takes
    /// ([`Convert::implicit`]).
    pub(super) fn transfer(
        &mut self,
        state: &mut State,
        var: usize,
        value: ValueId,
        stmts: &mut Vec<Stmt>,
    ) -> Result<(), Reason> {
        let target = self.frame.value_ty(var).ok_or(Reason::Mixed)?;
        if let Value::Out { call, arg } = self.nodes[value].value
            && self.holder(&state.vars.holders, value).is_none()
        {
            if self.nodes[value].ty != target {
                return Err(Reason::Mixed);
            }
            self.copy_out(state, call, arg, Destination::Var(var), stmts)?;
            // ACCU1 still holds the output, now as `var` (oracle lift15h
            // FB 1736: `L LW 4; T #keep; +I` adds `keep`).
            state.vars.holders.insert(var, value);
            return Ok(());
        }
        self.stored.insert(value);
        let mut uses = Uses::new();
        let source = self.source(state, value);
        // A narrowing without code leaves the whole value in ACCU1: `L
        // #d; T #n` of `n := DINT_TO_INT(d)` holds the DINT, so a `TAK`
        // that brings it back stores the whole, and a DWORD target takes
        // it as `DINT_TO_DWORD(d)` — `tmpdw13 := DINT_TO_DWORD(tmpdires)`
        // two statements after `tmpinres := DINT_TO_INT(tmpdires)` is `L
        // #tmpdires; T #tmpinres; ..; TAK; T #tmpdw13` without
        // Scl_CreateDebugInfo (oracle lift755 FB17872, FB17874) and `L
        // #tmpdires; T #tmpinres; ..; L #tmpdires; T #tmpdw13` with it
        // (FB17871, FB17873). `held_whole` is the same test a word logic
        // makes of a stored narrowing ([`Machine::held_whole`]).
        let value = self.held_whole(value, target);
        let stmt = match self.absolute_literal(var, value, target) {
            Some(stmt) => stmt,
            None => {
                let expr = self.converted(state, value, target, &mut uses)?;
                self.assign(var, expr)
            }
        };
        self.push(state, stmt, uses, stmts)?;
        self.store(state, var);
        self.instance_arg(state, var, source, stmts.len() - 1);
        self.kept_after_store(state, var, value, target);
        Ok(())
    }

    /// What ACCU1 still holds after the store of `value` into `var`, which
    /// the next operation reuses: the value itself, the same bits read as
    /// the target's type, or a codeless conversion the code made of it —
    /// one conversion where the value's type and the target's are numbers,
    /// bit strings or TIMEs, the pair a mask and the use make otherwise.
    fn kept_after_store(&mut self, state: &mut State, var: usize, value: ValueId, target: Ty) {
        if self.nodes[value].ty == target {
            state.vars.holders.insert(var, value);
        } else if self.nodes[value].ty == Ty::BlockDb
            && target == Ty::Bits(crate::machine::Bits::Word)
        {
            // `L #dbp; T #w; T LW 8; ..; OPN DB [LW 8]` opens `w` (mega
            // upload FC156): ACCU1 and the scratch cell staged from it hold
            // the BLOCK_DB's number as `w`, which a DB opened from the cell
            // names ([`Machine::open_via`]).
            state.vars.holders.insert(var, value);
        } else if let Some(stored) = self.same_bits(value, target) {
            let stored = self.value(stored, target);
            state.accu1 = Some(stored);
            state.vars.holders.insert(var, stored);
        } else if (matches!(
            self.nodes[value].ty,
            Ty::Num(_) | Ty::Bits(_) | Ty::Widened(_) | Ty::Time(Temporal::Time)
        ) || matches!(
            self.nodes[value].ty,
            Ty::Time(Temporal::TimeOfDay | Temporal::Date)
        ) || self.converted_char(value)
            || self.nodes[value].ty == Ty::Char && matches!(target, Ty::Num(_) | Ty::Bits(_)))
            && matches!(
                target,
                Ty::Num(_)
                    | Ty::Bits(_)
                    | Ty::Time(Temporal::Time | Temporal::TimeOfDay | Temporal::Date)
            )
            && let Ok(Some(convert)) = Convert::implicit(self.nodes[value].ty, target)
            && self.frame.held_after_store(var)
        {
            // The conversion is no code: ACCU1 holds the value stored,
            // which the next operation of its type reuses, `n :=
            // DINT_TO_INT(d); b := n >= 0` is `L #d; T #n; L 0; >=I`
            // (oracle lift440, lift433 FC10183), `w := INT_TO_WORD(n); w
            // := w` is `L #n; T #w; T #w` (lift441 FC10316). A CHAR is
            // still used as one, `b := CHAR_TO_BYTE(c); IF c = d` is `L
            // #c; T #b; L #d; ==I` (lift88h FB 2894). A widened BYTE is
            // stored with its mask done, `t := BYTE_TO_WORD(..); IF NOT b
            // THEN t := .. OR t` keeps ACCU1 for `t` across the condition
            // (oracle lift472 FC10913). A CHAR variable stored as an INT
            // is that INT, `n := CHAR_TO_INT(DB.c); FB(a := n)` is `L
            // DBB 19; T #n; SAVE; T #inst.a` (the pairwise fuzzer, seed
            // 132's FB20542), and stored as a BYTE it is that BYTE, its
            // CHAR_TO_BYTE no code either: `tmpby11 := CHAR_TO_BYTE(inch20);
            // tmpby11 := WORD_TO_BYTE(inwo17) OR (tmpby11 OR tmpby11)` is
            // `L #inch20; T #tmpby11; L #inwo17; AW W#16#FF; OW; T #tmpby11`,
            // the OR's `tmpby11` served from ACCU1 (the pairwise fuzzer,
            // seed 1271's FC21544; the statement lift88h FB 2894 was about,
            // `b := CHAR_TO_BYTE(c); IF c = d`, loads `#c` again because its
            // use of `c` is a new load, not the value stored). DINT_TO_TIME
            // and TIME_TO_DINT likewise, as are the TIME_OF_DAY and DATE ones
            // (mega upload FC148: `tdv := DINT_TO_TOD(ABS(d)); sec :=
            // TOD_TO_DINT(tdv) / 1000` is `..; M001: T #TEMP8; L L#1000; /D`,
            // the ABS not repeated), `t :=
            // DINT_TO_TIME(a / b); m := u - t` is `/D; T #t; L #u; TAK; -D`
            // (lift692 FC15230, FC15238, FC15242; seed 161's FC20443).
            let stored = Value::Convert {
                convert,
                of: value,
                syntax: Syntax::Held,
            };
            let stored = self.value(stored, target);
            state.accu1 = Some(stored);
            state.vars.holders.insert(var, stored);
        } else if self.frame.held_after_store(var)
            && let Some(Composed { start, converts }) = self.composed(value, target)
        {
            // Two conversions without code in a row are no code either, so
            // ACCU1 holds the variable stored here too: `outin13 :=
            // DINT_TO_INT(TIME_TO_DINT(t))` is `L #t; T #outin13` and the
            // call staged at `T LW 28` passes `outin13` as its IN_OUT
            // (oracle lift734 FC16530-FC16537; the pairwise fuzzer, seed 399's
            // FB20328). A mask is the INT_TO_CHAR of the use that names a
            // CHAR, so `t := CHAR_TO_INT(INT_TO_CHAR(i))` keeps `t` for the
            // `ITD` after it rather than masking `i` again (oracle lift742
            // FC16725-FC16726; seed 865's FC20417).
            let mut stored = match start {
                Some(start) => self.value(start, Ty::Char),
                None => value,
            };
            for convert in converts {
                stored = self.value(
                    Value::Convert {
                        convert,
                        of: stored,
                        syntax: Syntax::Held,
                    },
                    convert.to(),
                );
            }
            state.accu1 = Some(stored);
            state.vars.holders.insert(var, stored);
        }
    }

    /// A bit string constant stored into a number of a global DB, written
    /// to the DB's absolute word: SCL folds `WORD_TO_INT(W#16#1)` to `L 1`,
    /// and only `DB1.DW[2] := W#16#1`, `:= 16#1` or `:= 1` load `L W#16#1;
    /// T DBW 2` with an INT declared there (oracle lift609 FC13847-FC13854).
    pub(super) fn absolute_literal(&self, var: usize, value: ValueId, target: Ty) -> Option<Stmt> {
        let (Value::Const(literal), Ty::Bits(bits), Ty::Num(_)) =
            (&self.nodes[value].value, self.nodes[value].ty, target)
        else {
            return None;
        };
        let width = bits.width();
        if target.width() != Some(width) {
            return None;
        }
        let (db, byte) = self.frame.data_byte(var)?;
        Some(Stmt::Assign {
            target: Expr::Through {
                db: Box::new(Expr::Var(format!("DB{db}"))),
                width,
                subscripts: vec![Expr::Int(i32::from(byte))],
            },
            value: literal_expr(*literal),
        })
    }

    pub(super) fn assign(&self, var: usize, value: Expr) -> Stmt {
        Stmt::Assign {
            target: Expr::Var(self.frame.name(var).to_owned()),
            value,
        }
    }
}
