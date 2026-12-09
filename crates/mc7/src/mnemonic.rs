//! STL operations as a closed set: the decoder builds them, the passes and the
//! lifter match on them, and only rendering turns one into its text. `mn!`
//! names one by its STL text and fails to compile for a text that is not one,
//! in expressions and in patterns alike: `mn!(">=D")`, `Some(mn!("L") | mn!("T"))`.

use std::fmt;

/// One table gives the enum, its text and `mn!`, so the three cannot drift
/// apart. `$d` is a `$` passed in, the way a macro writes a nested macro.
macro_rules! mnemonics {
    ($d:tt $($variant:ident = $text:tt,)*) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub enum Mnemonic {
            $($variant,)*
        }

        impl Mnemonic {
            pub const ALL: &[Mnemonic] = &[$(Mnemonic::$variant,)*];

            /// The text STEP 7 shows.
            pub const fn text(self) -> &'static str {
                match self {
                    $(Mnemonic::$variant => $text,)*
                }
            }

            pub fn parse(text: &str) -> Option<Mnemonic> {
                match text {
                    $($text => Some(Mnemonic::$variant),)*
                    _ => None,
                }
            }
        }

        /// The operation `Mnemonic` of an STL text, checked at compile time.
        #[macro_export]
        macro_rules! mn {
            $(($text) => { $d crate::Mnemonic::$variant };)*
        }
    };
}

mnemonics! {$
    // Bit logic.
    A = "A", An = "AN", O = "O", On = "ON", X = "X", Xn = "XN",
    AOpen = "A(", AnOpen = "AN(", OOpen = "O(", OnOpen = "ON(", XOpen = "X(", XnOpen = "XN(",
    Close = ")", Assign = "=", R = "R", S = "S", Not = "NOT", Set = "SET", Clr = "CLR",
    Save = "SAVE", EdgeN = "FN", EdgeP = "FP",
    // Comparison.
    GtI = ">I", LtI = "<I", NeI = "<>I", EqI = "==I", GeI = ">=I", LeI = "<=I",
    GtD = ">D", LtD = "<D", NeD = "<>D", EqD = "==D", GeD = ">=D", LeD = "<=D",
    GtR = ">R", LtR = "<R", NeR = "<>R", EqR = "==R", GeR = ">=R", LeR = "<=R",
    // Conversion.
    Bti = "BTI", Itb = "ITB", Btd = "BTD", Itd = "ITD", Dtb = "DTB", Dtr = "DTR",
    Invi = "INVI", Invd = "INVD", Negi = "NEGI", Negd = "NEGD", Negr = "NEGR",
    Caw = "CAW", Cad = "CAD", Rnd = "RND", RndPlus = "RND+", RndMinus = "RND-", Trunc = "TRUNC",
    // Timers and counters (`R`, `S`, `L` and `FR` are shared).
    Sp = "SP", Se = "SE", Sd = "SD", Ss = "SS", Sf = "SF", Fr = "FR", Cu = "CU", Cd = "CD",
    Lc = "LC",
    // Data blocks.
    Opn = "OPN", Cdb = "CDB",
    // Jumps.
    Ju = "JU", Jl = "JL", Jc = "JC", Jcn = "JCN", Jcb = "JCB", Jnb = "JNB", Jbi = "JBI",
    Jnbi = "JNBI", Jo = "JO", Jos = "JOS", Jz = "JZ", Jn = "JN", Jp = "JP", Jm = "JM",
    Jpz = "JPZ", Jmz = "JMZ", Juo = "JUO", Loop = "LOOP",
    // Arithmetic.
    AddI = "+I", SubI = "-I", MulI = "*I", DivI = "/I",
    AddD = "+D", SubD = "-D", MulD = "*D", DivD = "/D", Mod = "MOD", Add = "+",
    AddR = "+R", SubR = "-R", MulR = "*R", DivR = "/R",
    Abs = "ABS", Sqr = "SQR", Sqrt = "SQRT", Exp = "EXP", Ln = "LN",
    Sin = "SIN", Cos = "COS", Tan = "TAN", Asin = "ASIN", Acos = "ACOS", Atan = "ATAN",
    // Load, transfer and the address registers.
    L = "L", T = "T", Lar1 = "LAR1", Lar2 = "LAR2", Tar1 = "TAR1", Tar2 = "TAR2", Car = "CAR",
    AddAr1 = "+AR1", AddAr2 = "+AR2",
    // Program control.
    Be = "BE", Bec = "BEC", Beu = "BEU", Uc = "UC", Cc = "CC",
    McrOpen = "MCR(", McrClose = ")MCR", Mcra = "MCRA", Mcrd = "MCRD",
    // Shifts and rotations.
    Ssi = "SSI", Ssd = "SSD", Slw = "SLW", Srw = "SRW", Sld = "SLD", Srd = "SRD",
    Rld = "RLD", Rrd = "RRD", Rlda = "RLDA", Rrda = "RRDA",
    // Word logic.
    Aw = "AW", Ow = "OW", Xow = "XOW", Ad = "AD", Od = "OD", Xod = "XOD",
    // Accumulators.
    Tak = "TAK", Push = "PUSH", Pop = "POP", Ent = "ENT", Leave = "LEAVE",
    Inc = "INC", Dec = "DEC", Bld = "BLD", Nop = "NOP", Nop0 = "NOP 0", Nop1 = "NOP 1",
}

impl fmt::Display for Mnemonic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.text())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_text_names_its_own_mnemonic() {
        for &mnemonic in Mnemonic::ALL {
            assert_eq!(Mnemonic::parse(mnemonic.text()), Some(mnemonic));
        }
        assert_eq!(Mnemonic::parse("CALL"), None);
    }

    #[test]
    fn mn_works_in_expressions_and_patterns() {
        assert_eq!(mn!(">=D"), Mnemonic::GeD);
        assert!(matches!(Some(mn!("T")), Some(mn!("L") | mn!("T"))));
        assert_eq!(mn!("RND+").to_string(), "RND+");
    }
}
