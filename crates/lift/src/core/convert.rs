//! The SCL conversion functions the code computes, and the ones it
//! applies without code where a value of one type goes for another.

use crate::error::Reason;
use crate::types::{Bits, Num, Temporal, Ty};
use sclbench_mc7::Width;

/// The SCL conversion functions the code computes. `ITD`, `DTR`, `RND`
/// and `TRUNC` are INT_TO_DINT, DINT_TO_REAL, ROUND and TRUNC (oracle lift5
/// FC 1807, 1813-1815); a mask narrows or widens a bit string (lift29 FC
/// 2187); the others have no instruction: the code uses the value where
/// the other type goes ([`Convert::implicit`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Convert {
    IntToDInt,
    DIntToInt,
    DIntToReal,
    /// `ITD; DTR` with no scratch cell between, which only the code
    /// compiled without `Scl_OptimizeObjectCode` tells from the two
    /// functions (oracle lift503 FC11670, FC11671).
    IntToReal,
    Round,
    Trunc,
    /// `RND` whose overflow check goes where the narrowing's does, under
    /// `Scl_SetOKFlag` (lift141b FC 3533); without the option it is
    /// `DINT_TO_INT(ROUND(r))`'s code.
    RealToInt,
    WordToInt,
    IntToWord,
    DWordToDInt,
    DIntToDWord,
    DWordToWord,
    DIntToWord,
    WordToByte,
    DWordToByte,
    IntToByte,
    DIntToByte,
    ByteToWord,
    ByteToDWord,
    WordToDWord,
    BoolToByte,
    BoolToWord,
    BoolToDWord,
    ByteToInt,
    ByteToDInt,
    WordToDInt,
    DWordToInt,
    IntToDWord,
    TimeToDInt,
    DIntToTime,
    TodToDInt,
    DIntToTod,
    DateToDInt,
    /// Where the template of a DATE difference names it
    /// ([`crate::template`]), and for the check of the WORD mask, the one
    /// DINT_TO_WORD has: unoptimized code stages the DINT first for
    /// DINT_TO_WORD only, `L #kx; T LD 2; L LD 2; PUSH; AD DW#16#FFFF0000`
    /// where DINT_TO_DATE is `L #kx; PUSH; AD DW#16#FFFF0000` (oracle
    /// cc1125a FC26577 against lift669b FC14331).
    DIntToDate,
    CharToInt,
    IntToChar,
    CharToByte,
    ByteToChar,
    WordToBlockDb,
    BlockDbToWord,
    /// `BTI`, `ITB`, `BTD`, `DTB`: WORD_BCD_TO_INT and BCD_TO_INT, INT_TO_BCD_WORD,
    /// DWORD_BCD_TO_DINT, DINT_TO_BCD_DWORD (oracle lift126 FC 3410, FC 3413).
    WordBcdToInt,
    IntToBcdWord,
    DWordBcdToDInt,
    DIntToBcdDWord,
    /// No instruction: `u := DWORD_TO_REAL(dbp.DD[i])` is `L DBD
    /// [AR1,P#0.0]; T #u` (oracle lift92 FC 2958), `DWORD_TO_REAL(d) *
    /// 2.5` `L #d; L 2.5; *R`, `TRUNC(DWORD_TO_REAL(d))` `L #d; TRUNC`
    /// (lift94 FC 3001, 3002); REAL_TO_DWORD `L #r; T #e` (FC 3005).
    DWordToReal,
    RealToDWord,
}

/// What a conversion takes, what it gives and its SCL name. The types are
/// the machine's: a widened BYTE (`AD DW#16#FF`) is what BYTE_TO_WORD takes,
/// a BOOL's 0 or 1 what BOOL_TO_WORD takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ConvertSpec {
    pub(crate) from: Ty,
    pub(crate) to: Ty,
    pub(crate) name: &'static str,
}

const INT: Ty = Ty::Num(Num::Int);
const DINT: Ty = Ty::Num(Num::DInt);
const REAL: Ty = Ty::Num(Num::Real);
const BYTE: Ty = Ty::Bits(Bits::Byte);
const WORD: Ty = Ty::Bits(Bits::Word);
const DWORD: Ty = Ty::Bits(Bits::DWord);
const WIDE_BYTE: Ty = Ty::Widened(Bits::Byte);
const WIDE_WORD: Ty = Ty::Widened(Bits::Word);
const FROM_BOOL: Ty = Ty::FromBool;
const TIME: Ty = Ty::Time(Temporal::Time);
const TOD: Ty = Ty::Time(Temporal::TimeOfDay);
const DATE: Ty = Ty::Time(Temporal::Date);
const CHAR: Ty = Ty::Char;
const BLOCK_DB: Ty = Ty::BlockDb;

impl Convert {
    pub(crate) fn spec(self) -> ConvertSpec {
        let (from, to, name) = match self {
            Convert::IntToDInt => (INT, DINT, "INT_TO_DINT"),
            Convert::DIntToInt => (DINT, INT, "DINT_TO_INT"),
            Convert::DIntToReal => (DINT, REAL, "DINT_TO_REAL"),
            Convert::IntToReal => (INT, REAL, "INT_TO_REAL"),
            Convert::Round => (REAL, DINT, "ROUND"),
            Convert::Trunc => (REAL, DINT, "TRUNC"),
            Convert::RealToInt => (REAL, INT, "REAL_TO_INT"),
            Convert::WordToInt => (WORD, INT, "WORD_TO_INT"),
            Convert::IntToWord => (INT, WORD, "INT_TO_WORD"),
            Convert::DWordToDInt => (DWORD, DINT, "DWORD_TO_DINT"),
            Convert::DIntToDWord => (DINT, DWORD, "DINT_TO_DWORD"),
            Convert::DWordToWord => (DWORD, WORD, "DWORD_TO_WORD"),
            Convert::DIntToWord => (DINT, WORD, "DINT_TO_WORD"),
            Convert::WordToByte => (WORD, BYTE, "WORD_TO_BYTE"),
            Convert::DWordToByte => (DWORD, BYTE, "DWORD_TO_BYTE"),
            Convert::IntToByte => (INT, BYTE, "INT_TO_BYTE"),
            Convert::DIntToByte => (DINT, BYTE, "DINT_TO_BYTE"),
            Convert::ByteToWord => (WIDE_BYTE, WORD, "BYTE_TO_WORD"),
            Convert::ByteToDWord => (WIDE_BYTE, DWORD, "BYTE_TO_DWORD"),
            Convert::WordToDWord => (WIDE_WORD, DWORD, "WORD_TO_DWORD"),
            Convert::BoolToByte => (FROM_BOOL, BYTE, "BOOL_TO_BYTE"),
            Convert::BoolToWord => (FROM_BOOL, WORD, "BOOL_TO_WORD"),
            Convert::BoolToDWord => (FROM_BOOL, DWORD, "BOOL_TO_DWORD"),
            Convert::ByteToInt => (WIDE_BYTE, INT, "BYTE_TO_INT"),
            Convert::ByteToDInt => (WIDE_BYTE, DINT, "BYTE_TO_DINT"),
            Convert::WordToDInt => (WIDE_WORD, DINT, "WORD_TO_DINT"),
            Convert::DWordToInt => (DWORD, INT, "DWORD_TO_INT"),
            Convert::IntToDWord => (INT, DWORD, "INT_TO_DWORD"),
            Convert::TimeToDInt => (TIME, DINT, "TIME_TO_DINT"),
            Convert::DIntToTime => (DINT, TIME, "DINT_TO_TIME"),
            Convert::TodToDInt => (TOD, DINT, "TOD_TO_DINT"),
            Convert::DIntToTod => (DINT, TOD, "DINT_TO_TOD"),
            Convert::DateToDInt => (DATE, DINT, "DATE_TO_DINT"),
            Convert::DIntToDate => (DINT, DATE, "DINT_TO_DATE"),
            Convert::CharToInt => (CHAR, INT, "CHAR_TO_INT"),
            Convert::IntToChar => (INT, CHAR, "INT_TO_CHAR"),
            Convert::CharToByte => (CHAR, BYTE, "CHAR_TO_BYTE"),
            Convert::ByteToChar => (WIDE_BYTE, CHAR, "BYTE_TO_CHAR"),
            Convert::WordToBlockDb => (WORD, BLOCK_DB, "WORD_TO_BLOCK_DB"),
            Convert::BlockDbToWord => (BLOCK_DB, WORD, "BLOCK_DB_TO_WORD"),
            Convert::WordBcdToInt => (WORD, INT, "WORD_BCD_TO_INT"),
            Convert::IntToBcdWord => (INT, WORD, "INT_TO_BCD_WORD"),
            Convert::DWordBcdToDInt => (DWORD, DINT, "DWORD_BCD_TO_DINT"),
            Convert::DIntToBcdDWord => (DINT, DWORD, "DINT_TO_BCD_DWORD"),
            Convert::DWordToReal => (DWORD, REAL, "DWORD_TO_REAL"),
            Convert::RealToDWord => (REAL, DWORD, "REAL_TO_DWORD"),
        };
        ConvertSpec { from, to, name }
    }

    pub(crate) fn from(self) -> Ty {
        self.spec().from
    }

    pub(crate) fn to(self) -> Ty {
        self.spec().to
    }

    /// The SCL function.
    pub(crate) fn function(self) -> &'static str {
        self.spec().name
    }

    /// Every conversion.
    pub(crate) const ALL: [Convert; 46] = [
        Convert::IntToDInt,
        Convert::DIntToInt,
        Convert::DIntToReal,
        Convert::IntToReal,
        Convert::Round,
        Convert::Trunc,
        Convert::RealToInt,
        Convert::WordToInt,
        Convert::IntToWord,
        Convert::DWordToDInt,
        Convert::DIntToDWord,
        Convert::DWordToWord,
        Convert::DIntToWord,
        Convert::WordToByte,
        Convert::DWordToByte,
        Convert::IntToByte,
        Convert::DIntToByte,
        Convert::ByteToWord,
        Convert::ByteToDWord,
        Convert::WordToDWord,
        Convert::BoolToByte,
        Convert::BoolToWord,
        Convert::BoolToDWord,
        Convert::ByteToInt,
        Convert::ByteToDInt,
        Convert::WordToDInt,
        Convert::DWordToInt,
        Convert::IntToDWord,
        Convert::TimeToDInt,
        Convert::DIntToTime,
        Convert::TodToDInt,
        Convert::DIntToTod,
        Convert::DateToDInt,
        Convert::DIntToDate,
        Convert::CharToInt,
        Convert::IntToChar,
        Convert::CharToByte,
        Convert::ByteToChar,
        Convert::WordToBlockDb,
        Convert::BlockDbToWord,
        Convert::WordBcdToInt,
        Convert::IntToBcdWord,
        Convert::DWordBcdToDInt,
        Convert::DIntToBcdDWord,
        Convert::DWordToReal,
        Convert::RealToDWord,
    ];

    /// Whether the code computes nothing for the conversion: the value
    /// goes for the other type as it is ([`Convert::implicit`]). An
    /// instruction (`ITD`, `DTR`, `RND`, `TRUNC`, `BTI` ..) or a mask
    /// makes the others.
    pub(crate) fn codeless(self) -> bool {
        match self {
            Convert::DIntToInt
            | Convert::WordToInt
            | Convert::IntToWord
            | Convert::DWordToDInt
            | Convert::DIntToDWord
            | Convert::DWordToWord
            | Convert::DIntToWord
            | Convert::ByteToWord
            | Convert::ByteToDWord
            | Convert::WordToDWord
            | Convert::BoolToByte
            | Convert::BoolToWord
            | Convert::BoolToDWord
            | Convert::ByteToInt
            | Convert::ByteToDInt
            | Convert::WordToDInt
            | Convert::DWordToInt
            | Convert::TimeToDInt
            | Convert::DIntToTime
            | Convert::TodToDInt
            | Convert::DIntToTod
            | Convert::DateToDInt
            | Convert::CharToInt
            | Convert::CharToByte
            | Convert::ByteToChar
            | Convert::WordToBlockDb
            | Convert::BlockDbToWord
            | Convert::DWordToReal
            | Convert::RealToDWord => true,
            Convert::IntToDInt
            | Convert::DIntToReal
            | Convert::IntToReal
            | Convert::Round
            | Convert::Trunc
            | Convert::RealToInt
            | Convert::WordToByte
            | Convert::DWordToByte
            | Convert::IntToByte
            | Convert::DIntToByte
            | Convert::IntToDWord
            | Convert::IntToChar
            // No instruction, but no implicit one either: under
            // Scl_SetOKFlag it checks the range with DINT_TO_WORD's mask.
            | Convert::DIntToDate
            | Convert::WordBcdToInt
            | Convert::IntToBcdWord
            | Convert::DWordBcdToDInt
            | Convert::DIntToBcdDWord => false,
        }
    }

    /// How a value of type `from` takes the place of one of type `to`
    /// without an instruction there: as it is; by a conversion that has
    /// none, DINT_TO_INT (oracle lift5 FC 1808 `L a; T q` stores a DINT
    /// into an INT; lift14 FB 1717 `T #i4; L #d1; +I` adds one) or one
    /// between a bit string and the number of its width or a narrower bit
    /// string (lift29 FC 2186: `L #w; T #ri` is WORD_TO_INT, FC 2187 `L #d;
    /// T #rw` DWORD_TO_WORD), DINT_TO_WORD (lift38 FC 2363: `L #d; T
    /// #RET_VAL`), DWORD_TO_INT (lift58 FC 2586: `L #d; T #RET_VAL`); by
    /// the widening its mask made before, into a bit string or a number
    /// (lift58 FC 2580-2584: BYTE_TO_INT and BYTE_TO_DINT are `L #b; AD
    /// DW#16#FF`, WORD_TO_DINT `L #w; AD DW#16#FFFF`); or a
    /// BOOL's 0 or 1 by the BOOL_TO function of the bit string (lift30 FC
    /// 2207). The time types and CHAR are the numbers and bit strings
    /// they hold: TIME_TO_DINT and DINT_TO_TIME (lift82 FC 2822),
    /// TOD_TO_DINT and DINT_TO_TOD (lift86 FC 2868), DATE_TO_DINT (FC
    /// 2870), CHAR_TO_INT and CHAR_TO_BYTE (lift85 FC 2872, 2874), and
    /// BYTE_TO_CHAR is a widening's (FC 2874 `L #b; AD DW#16#FF`). Any
    /// other pair is not code SCL writes.
    pub(crate) fn implicit(from: Ty, to: Ty) -> Result<Option<Convert>, Reason> {
        if from == to {
            return Ok(None);
        }
        Convert::ALL
            .into_iter()
            .find(|convert| convert.codeless() && convert.from() == from && convert.to() == to)
            .map(Some)
            .ok_or(Reason::Mixed)
    }

    /// Two conversions without code in a row, where SCL has no one function
    /// from `from` to `to`, through a DINT, an INT or a CHAR: a TIME into an
    /// INT is `DINT_TO_INT(TIME_TO_DINT(t))`, `L #t; T #k`, and into a WORD
    /// `DINT_TO_WORD(TIME_TO_DINT(t))`; a CHAR into a WORD is
    /// `INT_TO_WORD(CHAR_TO_INT(c))`, `L #c; T #w`; a widened BYTE into a
    /// BYTE `CHAR_TO_BYTE(BYTE_TO_CHAR(b))`, `L #b; AD DW#16#FF; T #c`
    /// (the pairwise fuzzer, seeds 63 to 66: FB20236, FB20238, FC20197,
    /// FB20111). Or through the bit string a number goes for without code,
    /// as the numbers and bit strings of one width are each other's: a
    /// BOOL into an INT is `WORD_TO_INT(BOOL_TO_WORD(a))`, the BOOL
    /// template stored with `T #ri` (oracle lift30 FC 2209), and a DINT
    /// into a REAL `DWORD_TO_REAL(DINT_TO_DWORD(m))`, `L #m; T #u` (lift94
    /// FC 3009). The numbers come first: a WORD or DWORD is the way only
    /// where no number is.
    pub(crate) fn composed(from: Ty, to: Ty) -> Option<[Convert; 2]> {
        if Convert::implicit(from, to).is_ok() {
            return None;
        }
        [DINT, INT, CHAR, WORD, DWORD].into_iter().find_map(|via| {
            match (Convert::implicit(from, via), Convert::implicit(via, to)) {
                (Ok(Some(first)), Ok(Some(second))) => Some([first, second]),
                _ => None,
            }
        })
    }

    /// What a mask of `ones` low bits by an operation of `width` (`AW
    /// W#16#FF`, `AD DW#16#FFFF`) makes of a value of type `of` (oracle
    /// lift29 FC 2183, 2187; INT_TO_BYTE `AW W#16#FF` and DINT_TO_BYTE `AD
    /// DW#16#FF` of a number, lift38 FC 2360, 2362); `None` for a mask no
    /// probe shows.
    pub(crate) fn masked(of: Ty, width: Width, ones: u32) -> Option<Masked> {
        let kept = Bits::kept_by(ones)?;
        match (of, width, kept) {
            // A BOOL loaded as 0 or 1 is BOOL_TO_WORD, and a WORD widened
            // over four bytes is what a DINT takes without code, so the
            // mask over the template is that conversion widened in turn —
            // `on := WORD_TO_DINT(BOOL_TO_WORD(xv))` is `A #xv; JC ..; L
            // W#16#0/1; ..; SAVE; AD DW#16#FFFF; T #on` (oracle pr1123u
            // FC23663). Its `Scl_OptimizeObjectCode:='n'` twin FC23683
            // stages the template in a word first and the same two bytes
            // mask the WORD it read, which the arm below already widens.
            (Ty::FromBool, Width::Dword, Bits::Word) => Some(Masked::Rewidened {
                convert: Convert::BoolToWord,
                bits: Bits::Word,
            }),
            // A BLOCK_DB's number reads as a word (`L #xdb` is its number),
            // so the same mask over it is BLOCK_DB_TO_WORD widened
            // (oracle pr1123u FC23661, FC23681).
            (Ty::BlockDb, Width::Dword, Bits::Word) => Some(Masked::Rewidened {
                convert: Convert::BlockDbToWord,
                bits: Bits::Word,
            }),
            (Ty::Bits(Bits::Word), Width::Word, Bits::Byte) => {
                Some(Masked::Convert(Convert::WordToByte))
            }
            (Ty::Bits(Bits::DWord), Width::Dword, Bits::Byte) => {
                Some(Masked::Convert(Convert::DWordToByte))
            }
            (Ty::Num(Num::Int), Width::Word, Bits::Byte) => {
                Some(Masked::Convert(Convert::IntToByte))
            }
            (Ty::Num(Num::DInt), Width::Dword, Bits::Byte) => {
                Some(Masked::Convert(Convert::DIntToByte))
            }
            // INT_TO_DWORD clears the sign's extension (lift58 FC 2585).
            (Ty::Num(Num::Int), Width::Dword, Bits::Word) => {
                Some(Masked::Convert(Convert::IntToDWord))
            }
            (Ty::Inverted, Width::Word, Bits::Byte) => Some(Masked::Retyped(Ty::Bits(Bits::Byte))),
            // A widened BYTE masked to a WORD is BYTE_TO_WORD, widened in
            // turn: `WORD_TO_DINT(BYTE_TO_WORD(b AND 16#F))` is `AW; AD
            // DW#16#FF; AD DW#16#FFFF` (oracle lift186 FC 3743).
            (Ty::Widened(Bits::Byte), Width::Dword, Bits::Word) => Some(Masked::Rewidened {
                convert: Convert::ByteToWord,
                bits: Bits::Word,
            }),
            // DWORD_TO_WORD of a DWORD widened back, `WORD_TO_DWORD(
            // DWORD_TO_WORD(f(..)))` is `L LD 6; AD DW#16#FFFF` (oracle
            // lift248 FC 3984).
            (Ty::Bits(Bits::DWord), Width::Dword, Bits::Word) => Some(Masked::Rewidened {
                convert: Convert::DWordToWord,
                bits: Bits::Word,
            }),
            (Ty::Bits(bits), Width::Dword, kept) if bits == kept && bits != Bits::DWord => {
                Some(Masked::Retyped(Ty::Widened(bits)))
            }
            _ => None,
        }
    }
}

/// A mask's meaning: a narrowing conversion, the same expression as
/// another type (a BYTE or WORD widened, a BYTE's NOT cleared), or a
/// widening conversion of a widened value, widened in turn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Masked {
    Convert(Convert),
    Retyped(Ty),
    Rewidened { convert: Convert, bits: Bits },
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two conversions without code go through a number where one does,
    /// through a bit string of a number's width where none does (oracle
    /// lift30 FC 2209, lift94 FC 3009; seed 63's FB20236 for the TIME).
    #[test]
    fn composed_goes_through_a_number_before_a_bit_string() {
        let cases: &[(Ty, Ty, Option<[Convert; 2]>)] = &[
            (TIME, INT, Some([Convert::TimeToDInt, Convert::DIntToInt])),
            (CHAR, WORD, Some([Convert::CharToInt, Convert::IntToWord])),
            (
                FROM_BOOL,
                INT,
                Some([Convert::BoolToWord, Convert::WordToInt]),
            ),
            (
                DINT,
                REAL,
                Some([Convert::DIntToDWord, Convert::DWordToReal]),
            ),
            (
                REAL,
                DINT,
                Some([Convert::RealToDWord, Convert::DWordToDInt]),
            ),
            (DINT, INT, None),
            (INT, REAL, None),
        ];
        for &(from, to, expected) in cases {
            assert_eq!(Convert::composed(from, to), expected, "{from:?} -> {to:?}");
        }
    }

    /// A conversion without code is the one way between its two types,
    /// so `implicit` finds it from them; one with code is never implicit.
    #[test]
    fn implicit_is_the_codeless_conversion_of_its_types() {
        for convert in Convert::ALL {
            let found = Convert::implicit(convert.from(), convert.to());
            if convert.codeless() {
                assert_eq!(found, Ok(Some(convert)), "{convert:?}");
            } else {
                assert_ne!(found, Ok(Some(convert)), "{convert:?}");
            }
        }
    }
}
