//! The type a comparison compares its operands as, from their types alone.
//!
//! SCL compares two operands of one type; a conversion without code leaves
//! only the order the operands are loaded in, and a constant only its
//! literal. The resolution sees each operand as its type, which one the
//! code loads first, and whether a constant is a literal of a type.

use crate::convert::Convert;
use crate::types::{Bits, Compare, Num, Temporal, Ty};

/// An operand of the comparison, left or right in the source.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Side {
    Left,
    Right,
}

/// A comparison of `left` and `right` by the number operation `num`
/// (`==I` an INT one, `<D` a DINT one).
pub(crate) struct Compared<'a> {
    pub(crate) op: Compare,
    pub(crate) num: Num,
    pub(crate) left: Ty,
    pub(crate) right: Ty,
    /// Whether the code loads the left operand first: ids grow as the
    /// code runs.
    pub(crate) left_first: bool,
    /// Whether Scl_CreateDebugInfo marks the right operand the argument
    /// of a conversion without code (`TAK; TAK`, [`Step::Argument`]).
    ///
    /// [`Step::Argument`]: crate::machine::Step::Argument
    pub(crate) argument: bool,
    /// Whether the operand is the same code read as a value of the type,
    /// a constant its literal ([`Machine::retype`](crate::exec)).
    pub(crate) retypes: &'a dyn Fn(Side, Ty) -> bool,
    /// Whether the operand is itself a conversion of the source's own,
    /// which the code shows ([`Compared::both_converted`]).
    pub(crate) converted: &'a dyn Fn(Side) -> bool,
    /// Whether the operand is a constant ([`Compared::constant_first`]).
    pub(crate) constant: &'a dyn Fn(Side) -> bool,
}

impl Compared<'_> {
    /// The type both operands compare as. Two bit strings compare as they
    /// are, by `==I` up to a WORD and `==D` for a DWORD (oracle lift29 FC
    /// 2184 `w = v`, `b <> c`, `d = e`); any other operand as the number
    /// of the comparison: a DINT as DINT_TO_INT, as `+I` adds one (lift8
    /// FC 1904 `L #d; L 1; TAK; ==I`), a WORD as WORD_TO_INT (lift29 FC
    /// 2190).
    pub(crate) fn ty(&self) -> Ty {
        if let Some(ty) = self.both_converted().or_else(|| self.real_bits()) {
            return ty;
        }
        match (self.left, self.right) {
            (Ty::Bits(bits), other)
                if other == Ty::Bits(bits) && self.equality() && bits.compared_as() == self.num =>
            {
                Ty::Bits(bits)
            }
            _ => self
                .converted_first()
                .or_else(|| self.ordered())
                .unwrap_or(Ty::Num(self.num)),
        }
    }

    fn equality(&self) -> bool {
        matches!(self.op, Compare::Eq | Compare::Ne)
    }

    /// The type two operands of one type compare as when the right one
    /// is a conversion's argument: both are converted by one function
    /// without code, as SCL compares one type, `INT_TO_WORD(x) =
    /// INT_TO_WORD(y)` is `L #x; L #y; TAK; TAK; ==I`, `DINT_TO_TIME(x) <
    /// DINT_TO_TIME(y)` `L #x; L #y; TAK; TAK; <D`, `CHAR_TO_INT(x) <
    /// CHAR_TO_INT(y)` `.. <I` (the family matrix, mx1118b FC22014,
    /// FC22020, FC22044, FC22074, FC22092, FC22122, FC22128, FC22188,
    /// FC22206, FC22212). Which function the code does not tell; the
    /// first type the comparison takes stands for all of them.
    ///
    /// A right operand that is itself a conversion of the source's own is
    /// no such argument: that conversion's code stands between it and the
    /// `TAK; TAK`, so `INT_TO_DINT(x) = INT_TO_DINT(y)` is `L #x; ITD; L
    /// #y; ITD; TAK; TAK; ==D` and the two DINTs compare as they are
    /// (lift800 FC18933 `kv = INT_TO_DINT(kyc)`; mx1118b FC22356). A left
    /// one is: after it a variable alone is the argument, `L #i; ITD; L #d;
    /// TAK; TAK; <D` for `DINT_TO_TOD(INT_TO_DINT(i)) < DINT_TO_TOD(d)`,
    /// `L #r; RND; L #d; TAK; TAK; >D` for `DINT_TO_TOD(ROUND(r)) >
    /// DINT_TO_TOD(d)`, where `INT_TO_DINT(i) < d` has no `TAK`s (the
    /// pairwise fuzzer, fz1125s1601 FC21395, FC21477, FC21375 against their
    /// recompile).
    fn both_converted(&self) -> Option<Ty> {
        const TARGETS: [Ty; 6] = [
            Ty::Num(Num::Int),
            Ty::Num(Num::DInt),
            Ty::Bits(Bits::Word),
            Ty::Bits(Bits::DWord),
            Ty::Time(Temporal::Time),
            Ty::Bits(Bits::Byte),
        ];
        if !self.argument || self.left != self.right || (self.converted)(Side::Right) {
            return None;
        }
        TARGETS.into_iter().find(|&to| {
            matches!(Convert::implicit(self.left, to), Ok(Some(_)))
                && self.compared(to) == Some(self.num)
        })
    }

    /// A REAL in an equality by a DINT operation: SCL compares a REAL
    /// with `==R` only, so `==D` and `<>D` compare its bits, the DWORD
    /// REAL_TO_DWORD makes without code, and the other operand's DWORD
    /// too: `REAL_TO_DWORD(ra) <> REAL_TO_DWORD(rb)` is `L #ra; L #rb;
    /// <>D` (the pairwise fuzzer, fz1126s1641 FC20009, FC20156; computed
    /// operands FB20012, FC20015; widened ones FC20108).
    fn real_bits(&self) -> Option<Ty> {
        const REAL: Ty = Ty::Num(Num::Real);
        const DWORD: Ty = Ty::Bits(Bits::DWord);
        let bits = |ty: Ty| Convert::implicit(ty, DWORD).is_ok();
        (self.equality()
            && self.num == Num::DInt
            && (self.left == REAL || self.right == REAL)
            && bits(self.left)
            && bits(self.right))
        .then_some(DWORD)
    }

    /// The number operation `to` compares by.
    fn compared(&self, to: Ty) -> Option<Num> {
        match to {
            Ty::Num(to) => Some(to),
            Ty::Bits(bits) if self.equality() => Some(bits.compared_as()),
            to => to.ordered_as(),
        }
    }

    fn of(&self, side: Side) -> Ty {
        match side {
            Side::Left => self.left,
            Side::Right => self.right,
        }
    }

    /// The bit string an equality of a bit string and a number of its
    /// width compares as, when the number was loaded first. SCL evaluates
    /// a function operand before the other one, so the conversion is on
    /// the operand loaded first: `w <> INT_TO_WORD(n)` is `L #n; L #w;
    /// TAK; <>I` (oracle lift430 FC10129), where `WORD_TO_INT(w) <> n`
    /// loads `w` first. A narrower bit string loaded first is widened
    /// likewise: `w = BYTE_TO_WORD(INT_TO_BYTE(n))` is `L #n; AW
    /// W#16#FF; AD DW#16#FF; L #w; TAK; ==I` (lift459 FC10562), and a
    /// CHAR is a BYTE: `b <> CHAR_TO_BYTE(c)` is `L #c; L #b; TAK; <>I`
    /// (the pairwise fuzzer, seed 63's FC20027).
    ///
    /// Any conversion without code goes the same way, to the type of the
    /// operand loaded later: `w = DINT_TO_WORD(d)` is `L #d; L #w; TAK;
    /// ==I` and `DINT_TO_WORD(d) = w` the same without `TAK`, `w =
    /// DWORD_TO_WORD(v)` `L #v; L #w; TAK; ==I`, `d < TIME_TO_DINT(t)` `L
    /// #t; L #d; TAK; <D` and `TIME_TO_DINT(t) = d` `L #t; L #d; ==D`, while
    /// `t = DINT_TO_TIME(d)` loads `d` first (oracle lift679 FC14870-FC14881,
    /// FC14886-FC14889, FC14892; the pairwise fuzzer, seed 83's FB20025,
    /// seed 85's FC20086 and FB20107). A constant takes the other type
    /// instead ([`Compared::ordered`]).
    fn converted_first(&self) -> Option<Ty> {
        let (first, later) = match self.left_first {
            true => (Side::Left, Side::Right),
            false => (Side::Right, Side::Left),
        };
        let (of, to) = (self.of(first), self.of(later));
        if (self.constant)(first) && !(self.retypes)(first, to) {
            return self.constant_first(of, to);
        }
        if of != to
            && self.compared(to) == Some(self.num)
            && matches!(Convert::implicit(of, to), Ok(Some(_)))
            && !(self.retypes)(first, to)
            && !(self.retypes)(later, of)
        {
            return Some(to);
        }
        if !self.equality() {
            return None;
        }
        let num = self.num;
        match (of, to) {
            (Ty::Num(of), Ty::Bits(bits)) if of == num && bits.compared_as() == num => {
                Some(Ty::Bits(bits))
            }
            (Ty::Bits(Bits::Byte) | Ty::Widened(Bits::Byte), Ty::Bits(bits))
                if bits != Bits::Byte && bits.compared_as() == num =>
            {
                Some(Ty::Bits(bits))
            }
            // a constant is the CHAR of its bits instead ([`Compared::retypes`]),
            // but for a CHAR SCL loads it first: one on the left loaded
            // later is a folded CHAR_TO_BYTE, `CHAR_TO_BYTE('a') =
            // CHAR_TO_BYTE(c)` is `L #c; L B#16#61; TAK; ==I` (the family
            // matrix, mx1118b FC22187)
            (Ty::Char, Ty::Bits(bits @ Bits::Byte))
                if bits.compared_as() == num
                    && (later == Side::Left || !(self.retypes)(later, Ty::Char)) =>
            {
                Some(Ty::Bits(bits))
            }
            // A BYTE before a CHAR has no conversion without code to CHAR,
            // BYTE_TO_CHAR masks (`AD DW#16#FF`), so the CHAR is the
            // converted one, after a composite BYTE evaluated first:
            // `(zb OR yb) = CHAR_TO_BYTE(xc)` is `L #zb; L #yb; OW; L #xc;
            // ==I` (the family matrix, mx1118b FC22185).
            (Ty::Bits(bits @ Bits::Byte), Ty::Char)
                if bits.compared_as() == num && !(self.retypes)(first, Ty::Char) =>
            {
                Some(Ty::Bits(bits))
            }
            _ => None,
        }
    }

    /// The type a comparison compares as when the operand loaded first is
    /// a constant of type `of`: that is no conversion's argument, as SCL
    /// folds a constant's conversion into a literal of the type it
    /// converts to (`WORD_TO_INT(W#16#F0) <> n` is `L 240; L #n; <>I`,
    /// `WORD_TO_INT(W#16#12) = BYTE_TO_INT(b)` `L #b; AD DW#16#FF; L 18;
    /// TAK; ==I`: lift808 FC25321's earlier lifted text compiled again). The
    /// constant is first where the statement before left it in ACCU1, and
    /// the other operand is converted to its type: `flag := INT_TO_WORD(n)
    /// = W#16#F0; flag := W#16#F0 <> INT_TO_WORD(n)` is `L #n; L W#16#F0;
    /// ==I; ..; L #n; <>I`, and `W#16#12 = BYTE_TO_WORD(b)` after one
    /// loading `W#16#12` is `L #b; AD DW#16#FF; ==I` (oracle lift808
    /// FC25321). Loaded fresh such a constant comes after the conversion,
    /// `L #d; L DW#16#F0F00F; TAK; ==D` for `DW#16#00F0F00F =
    /// DINT_TO_DWORD(d)` (pr1124h FC24701).
    fn constant_first(&self, of: Ty, to: Ty) -> Option<Ty> {
        let converts = matches!(Convert::implicit(to, of), Ok(Some(_)))
            || matches!(
                (to, of),
                (Ty::Bits(Bits::Byte) | Ty::Widened(Bits::Byte), Ty::Bits(bits)) if bits != Bits::Byte
            );
        (converts && self.compared(of) == Some(self.num)).then_some(of)
    }

    /// The time type or CHAR two operands compare as, when the
    /// comparison is of that type's number and both are of it or, as a
    /// constant, take it (oracle lift85 FC 2864 `ta < tb` is `<D`, FC 2875
    /// `ca >= 'a'` is `L B#16#61; >=I`, lift86 FC 2869 `da < dc` `<I`).
    fn ordered(&self) -> Option<Ty> {
        let takes = |side: Side, ty: Ty| {
            let of = self.of(side);
            of == ty || (self.retypes)(side, ty) || Convert::implicit(of, ty).is_ok()
        };
        // A type neither operand has only when neither is a number:
        // `BYTE_TO_CHAR(b) = 'x'` is `L #b; AD DW#16#FF; L B#16#78; ==I`
        // (held-out lift88h FB 2894).
        let others = match (self.left, self.right) {
            (Ty::Num(_), _) | (_, Ty::Num(_)) => &[][..],
            _ => &Ty::ORDERED[..],
        };
        [self.left, self.right]
            .into_iter()
            .chain(others.iter().copied())
            .find(|&ty| {
                ty.ordered_as() == Some(self.num) && takes(Side::Left, ty) && takes(Side::Right, ty)
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::Temporal;

    const INT: Ty = Ty::Num(Num::Int);
    const DINT: Ty = Ty::Num(Num::DInt);
    const WORD: Ty = Ty::Bits(Bits::Word);
    const BYTE: Ty = Ty::Bits(Bits::Byte);
    const DWORD: Ty = Ty::Bits(Bits::DWord);
    const TIME: Ty = Ty::Time(Temporal::Time);
    const DATE: Ty = Ty::Time(Temporal::Date);
    const REAL: Ty = Ty::Num(Num::Real);

    /// A comparison, its operands' types, which is loaded first and which
    /// is a constant, and the type it compares as.
    struct Row {
        op: Compare,
        num: Num,
        left: Ty,
        right: Ty,
        left_first: bool,
        argument: bool,
        converted: &'static [Side],
        constant: Option<Side>,
        held: bool,
        ty: Ty,
        oracle: &'static str,
    }

    const fn row(
        op: Compare,
        num: Num,
        (left, right): (Ty, Ty),
        left_first: bool,
        ty: Ty,
        oracle: &'static str,
    ) -> Row {
        Row {
            op,
            num,
            left,
            right,
            left_first,
            argument: false,
            converted: &[],
            constant: None,
            held: false,
            ty,
            oracle,
        }
    }

    /// The table: one comparison per case, named by the oracle run it
    /// comes from.
    fn rows() -> Vec<Row> {
        use Compare::{Eq, Lt, Ne};
        vec![
            row(
                Eq,
                Num::Int,
                (WORD, WORD),
                true,
                WORD,
                "lift29 FC 2184 w = v",
            ),
            row(
                Eq,
                Num::DInt,
                (DWORD, DWORD),
                true,
                DWORD,
                "lift29 FC 2184 d = e",
            ),
            row(
                Eq,
                Num::Int,
                (DINT, INT),
                true,
                INT,
                "lift8 FC 1904 DINT as DINT_TO_INT",
            ),
            row(
                Ne,
                Num::Int,
                (WORD, INT),
                false,
                WORD,
                "lift430 FC10129 w <> INT_TO_WORD(n)",
            ),
            row(
                Ne,
                Num::Int,
                (WORD, INT),
                true,
                INT,
                "lift430 FC10129 WORD_TO_INT(w) <> n",
            ),
            // A constant the statement before left in ACCU1 is loaded
            // first and is no conversion's argument.
            Row {
                constant: Some(Side::Left),
                ..row(
                    Ne,
                    Num::Int,
                    (WORD, INT),
                    true,
                    WORD,
                    "lift808 FC25321 W#16#F0 <> INT_TO_WORD(count_in)",
                )
            },
            Row {
                constant: Some(Side::Left),
                ..row(
                    Eq,
                    Num::Int,
                    (WORD, Ty::Widened(Bits::Byte)),
                    true,
                    WORD,
                    "lift808 FC25321 W#16#12 = BYTE_TO_WORD(byte_in)",
                )
            },
            // One kept there across statements is its literal's type even
            // where the literal retypes, as SCL takes it from ACCU1 only as
            // that.
            Row {
                constant: Some(Side::Left),
                held: true,
                ..row(
                    Ne,
                    Num::Int,
                    (BYTE, Ty::Char),
                    true,
                    BYTE,
                    "seed 1603 FC20120 B#16#12 <> CHAR_TO_BYTE(inch3)",
                )
            },
            Row {
                constant: Some(Side::Right),
                held: true,
                ..row(
                    Eq,
                    Num::Int,
                    (Ty::Char, BYTE),
                    true,
                    BYTE,
                    "seed 1611 FC20434 CHAR_TO_BYTE(rec.mchar) = B#16#7E",
                )
            },
            row(
                Eq,
                Num::Int,
                (WORD, DINT),
                false,
                WORD,
                "lift679 w = DINT_TO_WORD(d)",
            ),
            row(
                Eq,
                Num::Int,
                (DINT, WORD),
                true,
                WORD,
                "lift679 DINT_TO_WORD(d) = w",
            ),
            row(
                Lt,
                Num::DInt,
                (DINT, TIME),
                false,
                DINT,
                "lift679 d < TIME_TO_DINT(t)",
            ),
            row(
                Eq,
                Num::DInt,
                (TIME, DINT),
                true,
                DINT,
                "lift679 TIME_TO_DINT(t) = d",
            ),
            row(
                Eq,
                Num::DInt,
                (TIME, DINT),
                false,
                TIME,
                "lift679 t = DINT_TO_TIME(d)",
            ),
            row(
                Ne,
                Num::Int,
                (BYTE, Ty::Char),
                false,
                BYTE,
                "seed 63 FC20027 b <> CHAR_TO_BYTE(c)",
            ),
            row(
                Eq,
                Num::Int,
                (BYTE, Ty::Char),
                true,
                BYTE,
                "mx1118b FC22185 (zb OR yb) = CHAR_TO_BYTE(xc)",
            ),
            row(
                Lt,
                Num::DInt,
                (TIME, TIME),
                true,
                TIME,
                "lift85 FC 2864 ta < tb",
            ),
            // A REAL under a DINT equality is its bits, the other operand's
            // DWORD beside it.
            row(
                Ne,
                Num::DInt,
                (REAL, REAL),
                true,
                DWORD,
                "fz1126s1641 FC20009 REAL_TO_DWORD(inre16) <> REAL_TO_DWORD(tmpre13)",
            ),
            row(
                Eq,
                Num::DInt,
                (REAL, DINT),
                true,
                DWORD,
                "tod1126a FC27139, FC27313 REAL_TO_DWORD(kr) = DINT_TO_DWORD(kx)",
            ),
            row(
                Lt,
                Num::Int,
                (DATE, DATE),
                true,
                DATE,
                "lift86 FC 2869 da < dc",
            ),
            Row {
                constant: Some(Side::Right),
                ..row(
                    Lt,
                    Num::Int,
                    (Ty::Char, BYTE),
                    true,
                    Ty::Char,
                    "lift85 FC 2875 ca >= 'a'",
                )
            },
            Row {
                constant: Some(Side::Left),
                ..row(
                    Eq,
                    Num::Int,
                    (BYTE, Ty::Char),
                    false,
                    BYTE,
                    "mx1118b FC22187 CHAR_TO_BYTE('a') = CHAR_TO_BYTE(c)",
                )
            },
            Row {
                argument: true,
                ..row(
                    Eq,
                    Num::Int,
                    (INT, INT),
                    false,
                    WORD,
                    "mx1118b FC22014 INT_TO_WORD(x) = INT_TO_WORD(y)",
                )
            },
            Row {
                argument: true,
                ..row(
                    Lt,
                    Num::DInt,
                    (DINT, DINT),
                    false,
                    TIME,
                    "mx1118b FC22128 DINT_TO_TIME(x) < DINT_TO_TIME(y)",
                )
            },
            Row {
                argument: true,
                ..row(
                    Lt,
                    Num::Int,
                    (Ty::Char, Ty::Char),
                    false,
                    INT,
                    "mx1118b FC22212 CHAR_TO_INT(x) < CHAR_TO_INT(y)",
                )
            },
            // An operand the source converts itself shows that conversion
            // before the `TAK; TAK`, so the two are no function's arguments
            // and compare as they are: `INT_TO_DINT(x) = INT_TO_DINT(y)` is
            // `L #x; ITD; L #y; ITD; TAK; TAK; ==D` (mx1118b FC22356).
            Row {
                argument: true,
                converted: &[Side::Left, Side::Right],
                ..row(
                    Eq,
                    Num::DInt,
                    (DINT, DINT),
                    true,
                    DINT,
                    "mx1118b FC22356 INT_TO_DINT(xint) = INT_TO_DINT(yint)",
                )
            },
            Row {
                argument: true,
                converted: &[Side::Right],
                ..row(
                    Eq,
                    Num::DInt,
                    (DINT, DINT),
                    false,
                    DINT,
                    "lift800 FC18933 kv = INT_TO_DINT(kyc)",
                )
            },
            // A left operand converted by its own code, a variable alone
            // after it: `L #i; ITD; L #d; TAK; TAK; <D`.
            Row {
                argument: true,
                converted: &[Side::Left],
                ..row(
                    Lt,
                    Num::DInt,
                    (DINT, DINT),
                    true,
                    TIME,
                    "fz1125s1601 FC21395 DINT_TO_TOD(INT_TO_DINT(i)) < DINT_TO_TOD(d)",
                )
            },
        ]
    }

    #[test]
    fn comparisons_compare_as() {
        for row in rows() {
            // a constant retypes as Literal::retyped does: a BYTE to a
            // CHAR, a WORD to a BLOCK_DB; one kept in ACCU1 across
            // statements to nothing
            let retypes = |side: Side, ty: Ty| {
                Some(side) == row.constant && !row.held && matches!(ty, Ty::Char | Ty::BlockDb)
            };
            let converted = |side: Side| row.converted.contains(&side);
            let constant = |side: Side| Some(side) == row.constant;
            let compared = Compared {
                op: row.op,
                num: row.num,
                left: row.left,
                right: row.right,
                left_first: row.left_first,
                argument: row.argument,
                retypes: &retypes,
                converted: &converted,
                constant: &constant,
            };
            assert_eq!(compared.ty(), row.ty, "{}", row.oracle);
        }
    }
}
