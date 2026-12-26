//! The types the lifter gives values and operands: numbers, times, bit
//! strings, CHAR and BLOCK_DB, and the operations that choose among them.

use sclbench_mc7::{DataType, Width};

/// The numeric types the lifter lifts; INT is a word, DINT and REAL are
/// double words.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Num {
    Int,
    DInt,
    Real,
}

impl Num {
    pub(crate) fn of(ty: DataType) -> Option<Num> {
        match ty {
            DataType::Int => Some(Num::Int),
            DataType::DInt => Some(Num::DInt),
            DataType::Real => Some(Num::Real),
            _ => None,
        }
    }

    pub(crate) fn width(self) -> Width {
        match self {
            Num::Int => Width::Word,
            Num::DInt | Num::Real => Width::Dword,
        }
    }
}

/// The time and date types. TIME and TIME_OF_DAY are double words the
/// code computes and compares with the DINT operations, DATE and S5TIME
/// words, a DATE compared with `==I` (oracle lift82 FC 2820, 2821, lift83
/// FC 2837, 2838). SCL has no S5TIME literal and no operation on one, only
/// copies (lift84 FC 2853-2857).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Temporal {
    Time,
    TimeOfDay,
    Date,
    S5Time,
}

impl Temporal {
    pub(crate) fn of(ty: DataType) -> Option<Temporal> {
        match ty {
            DataType::Time => Some(Temporal::Time),
            DataType::TimeOfDay => Some(Temporal::TimeOfDay),
            DataType::Date => Some(Temporal::Date),
            DataType::S5Time => Some(Temporal::S5Time),
            _ => None,
        }
    }

    pub(crate) fn width(self) -> Width {
        match self {
            Temporal::Time | Temporal::TimeOfDay => Width::Dword,
            Temporal::Date | Temporal::S5Time => Width::Word,
        }
    }

    pub(crate) fn name(self) -> &'static str {
        match self {
            Temporal::Time => "TIME",
            Temporal::TimeOfDay => "TIME_OF_DAY",
            Temporal::Date => "DATE",
            Temporal::S5Time => "S5TIME",
        }
    }

    /// The number type whose comparison compares two of it (lift85 FC
    /// 2864, lift86 FC 2869, 2871); S5TIME has none.
    pub(crate) fn compared_as(self) -> Option<Num> {
        match self {
            Temporal::Time | Temporal::TimeOfDay => Some(Num::DInt),
            Temporal::Date => Some(Num::Int),
            Temporal::S5Time => None,
        }
    }
}

/// The bit strings BYTE, WORD and DWORD. The compiler computes them with
/// the word and double word operations (`AW`, `OD`, `INVI`) and compares
/// them with `==I` and `==D` (oracle lift29 FC 2182-2184).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bits {
    Byte,
    Word,
    DWord,
}

impl Bits {
    pub(crate) fn of(ty: DataType) -> Option<Bits> {
        match ty {
            DataType::Byte => Some(Bits::Byte),
            DataType::Word => Some(Bits::Word),
            DataType::DWord => Some(Bits::DWord),
            _ => None,
        }
    }

    /// The bit string a cell of `width` holds.
    pub(crate) fn of_width(width: Width) -> Option<Bits> {
        match width {
            Width::Byte => Some(Bits::Byte),
            Width::Word => Some(Bits::Word),
            Width::Dword => Some(Bits::DWord),
            Width::Bit => None,
        }
    }

    pub(crate) fn width(self) -> Width {
        match self {
            Bits::Byte => Width::Byte,
            Bits::Word => Width::Word,
            Bits::DWord => Width::Dword,
        }
    }

    /// The number type whose comparison compares the bit string.
    pub(crate) fn compared_as(self) -> Num {
        match self {
            Bits::Byte | Bits::Word => Num::Int,
            Bits::DWord => Num::DInt,
        }
    }

    /// The bits a BYTE or WORD holds; the limit of its shift templates.
    pub(crate) fn count(self) -> u32 {
        match self {
            Bits::Byte => 8,
            Bits::Word => 16,
            Bits::DWord => 32,
        }
    }

    /// The mask of all its bits.
    pub(crate) fn ones(self) -> u32 {
        u32::MAX >> (32 - self.count())
    }

    /// The SCL function that tests its lowest bit.
    pub(crate) fn to_bool(self) -> &'static str {
        match self {
            Bits::Byte => "BYTE_TO_BOOL",
            Bits::Word => "WORD_TO_BOOL",
            Bits::DWord => "DWORD_TO_BOOL",
        }
    }

    /// The bit string a mask of `ones` low bits keeps (`AW W#16#FF` keeps
    /// a BYTE).
    pub(crate) fn kept_by(ones: u32) -> Option<Bits> {
        match ones {
            0xFF => Some(Bits::Byte),
            0xFFFF => Some(Bits::Word),
            _ => None,
        }
    }
}

/// The type of a value in an accumulator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Ty {
    Num(Num),
    Bits(Bits),
    /// A BYTE or WORD the compiler cleared above its width with a mask of
    /// its own width, for a wider bit string: BYTE_TO_WORD(b) is `L #b; AD
    /// DW#16#FF`, WORD_TO_DWORD(w) `L #w; AD DW#16#FFFF` (oracle lift29 FC
    /// 2187). The use picks the conversion.
    Widened(Bits),
    /// NOT of a BYTE before the mask that clears the word above it: `L #b;
    /// INVI; AW W#16#FF` (FC 2183).
    Inverted,
    /// A BOOL as the word 0 or 1: BOOL_TO_BYTE, BOOL_TO_WORD and
    /// BOOL_TO_DWORD all load `W#16#0` or `W#16#1` (oracle lift30 FC 2207).
    /// The use picks the function.
    FromBool,
    Time(Temporal),
    /// A CHAR, a byte compared with `<I` (oracle lift85 FC 2875).
    Char,
    /// A BLOCK_DB, the DB's number in a word: an FB loads its formal
    /// with `L DIW [AR2,P#0.0]` to open it (oracle lift91 FB 2941).
    BlockDb,
}

impl Ty {
    /// The width of a cell that holds the value.
    pub(crate) fn width(self) -> Option<Width> {
        match self {
            Ty::Num(num) => Some(num.width()),
            Ty::Bits(bits) => Some(bits.width()),
            Ty::Time(time) => Some(time.width()),
            Ty::Char => Some(Width::Byte),
            Ty::FromBool | Ty::BlockDb => Some(Width::Word),
            Ty::Widened(_) | Ty::Inverted => None,
        }
    }

    /// The width of the scratch cell a value of the type spills to: a
    /// widened bit string is a double word, though SCL has not yet chosen
    /// its type (oracle lift125h FC 3406, `L #w; AD DW#16#FFFF; T LD 8`).
    pub(crate) fn scratch_width(self) -> Option<Width> {
        match self {
            Ty::Widened(_) => Some(Width::Dword),
            ty => ty.width(),
        }
    }

    /// The number type whose comparison compares two values of a time
    /// type or two CHARs; `None` for the other types.
    /// The types [`Ty::ordered_as`] gives a number for.
    pub(crate) const ORDERED: [Ty; 4] = [
        Ty::Char,
        Ty::Time(Temporal::Date),
        Ty::Time(Temporal::Time),
        Ty::Time(Temporal::TimeOfDay),
    ];

    pub(crate) fn ordered_as(self) -> Option<Num> {
        match self {
            Ty::Time(time) => time.compared_as(),
            Ty::Char => Some(Num::Int),
            _ => None,
        }
    }

    /// The type of `left op right` when both are of the time types, by
    /// SCL's rules for them: TIME plus or minus TIME (oracle lift82 FC
    /// 2820, lift85 FC 2862), TIME times or by a DINT, which an INT becomes
    /// with `ITD` (FC 2860, 2861), TIME_OF_DAY minus TIME_OF_DAY (lift86 FC
    /// 2867). Every other pair computes on DINTs, by TIME_TO_DINT and the
    /// like. TIME_OF_DAY plus TIME wraps at midnight with code of its own
    /// (lift86 FC 2866).
    pub(crate) fn time_arith(op: Arith, num: Num, left: Ty, right: Ty) -> Option<Ty> {
        use Temporal::{Time as T, TimeOfDay as Tod};
        let time = Ty::Time(T);
        match (op, num, left, right) {
            (Arith::Add | Arith::Sub, Num::DInt, Ty::Time(T), Ty::Time(T))
            | (Arith::Mul | Arith::Div, Num::DInt, Ty::Time(T), Ty::Num(Num::DInt))
            | (Arith::Sub, Num::DInt, Ty::Time(Tod), Ty::Time(Tod)) => Some(time),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Arith {
    Add,
    Sub,
    Mul,
    Div,
    Mod,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Compare {
    Eq,
    Ne,
    Gt,
    Lt,
    Ge,
    Le,
}

/// The shift and rotate functions of bit strings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shift {
    Shl,
    Shr,
    Rol,
    Ror,
}

impl Shift {
    pub(crate) fn function(self) -> &'static str {
        match self {
            Shift::Shl => "SHL",
            Shift::Shr => "SHR",
            Shift::Rol => "ROL",
            Shift::Ror => "ROR",
        }
    }
}

/// What a shift's count is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShiftCount {
    Const(u8),
    /// The INT in ACCU2, which stays there: `L #k; L #dw; SLD; T #r2;
    /// TAK` loads `k` again for the next shift (oracle lift186 FB 3745).
    Accu2,
    /// The INT in ACCU2, which a template's code moves about: what it
    /// leaves there depends on its branch.
    Consumed,
}

/// What a formal holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Num(Num),
    Bits(Bits),
    Bool,
    Time(Temporal),
    Char,
    BlockDb,
}

impl Kind {
    pub(crate) fn of(ty: DataType) -> Option<Kind> {
        match ty {
            DataType::Bool => Some(Kind::Bool),
            DataType::Char => Some(Kind::Char),
            DataType::BlockDb => Some(Kind::BlockDb),
            _ => Num::of(ty)
                .map(Kind::Num)
                .or_else(|| Bits::of(ty).map(Kind::Bits))
                .or_else(|| Temporal::of(ty).map(Kind::Time)),
        }
    }

    pub(crate) fn name(self) -> &'static str {
        match self {
            Kind::Bool => "BOOL",
            Kind::Num(Num::Int) => "INT",
            Kind::Num(Num::DInt) => "DINT",
            Kind::Num(Num::Real) => "REAL",
            Kind::Bits(Bits::Byte) => "BYTE",
            Kind::Bits(Bits::Word) => "WORD",
            Kind::Bits(Bits::DWord) => "DWORD",
            Kind::Time(time) => time.name(),
            Kind::Char => "CHAR",
            Kind::BlockDb => "BLOCK_DB",
        }
    }

    /// The type of the value a cell of this kind holds; `None` for a BOOL,
    /// which is a bit.
    pub(crate) fn value(self) -> Option<Ty> {
        match self {
            Kind::Num(num) => Some(Ty::Num(num)),
            Kind::Bits(bits) => Some(Ty::Bits(bits)),
            Kind::Time(time) => Some(Ty::Time(time)),
            Kind::Char => Some(Ty::Char),
            Kind::BlockDb => Some(Ty::BlockDb),
            Kind::Bool => None,
        }
    }

    /// The bits one value takes: BOOL elements are packed bits.
    pub(crate) fn bits(self) -> u32 {
        match self.value().and_then(Ty::width) {
            None | Some(Width::Bit) => 1,
            Some(Width::Byte) => 8,
            Some(Width::Word) => 16,
            Some(Width::Dword) => 32,
        }
    }

    pub(crate) fn fits(self, width: Width) -> bool {
        match self.value() {
            None => width == Width::Bit,
            Some(ty) => ty.width() == Some(width),
        }
    }
}
