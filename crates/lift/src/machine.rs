//! The machine instructions the lifter admits, as typed steps over typed
//! cells. Anything else is `Unsupported`: the admitted set grows family by
//! family with probes, never by guessing.

use crate::frame::{Aggregate, Aggregates, AnySlot, Home, InstanceId, Memory};
use sclbench_mc7::{
    BlockKind, DataType, DbMember, InstanceBlock, Interface, Mnemonic, Section, TimerCounter,
    TypeShape, Width, mn,
};
use std::sync::Arc;

mod compared;
mod convert;
pub(crate) use compared::{Compared, Side};
pub(crate) use convert::{Convert, Masked};

/// The blocks of the program that a lifted block calls or instantiates.
pub trait Program {
    /// The interface of FC `n` or FB `n`; `None` when the program does not
    /// have it.
    fn interface(&self, kind: BlockKind, number: u16) -> Option<Interface>;
    /// The FB whose instance DB `db` is, as the DB's record names it
    /// (`sclbench_mc7::db_origin`); `None` for a global DB or one the
    /// program does not have.
    fn instance_fb(&self, db: u16) -> Option<u16>;
    /// The SFB whose instance DB `db` is (`DbOrigin::Sfb`), as a call of a
    /// system FB through a DB of the program's own (oracle mega11 FC 219:
    /// `SFB4.DB204(IN := go, PT := T#1S)`); `None` by default.
    fn instance_sfb(&self, _db: u16) -> Option<u16> {
        None
    }
    /// The scalar, STRUCT and ARRAY members of global DB `db` by the names
    /// its declaration gives them; `None` when the program has no
    /// declaration of it. Shared: every block reading the DB asks for
    /// the same members, which a program may build once.
    fn data_block(&self, db: u16) -> Option<std::sync::Arc<[DataMember]>>;
    /// The symbol the program names FC, FB or DB `number` by, unquoted;
    /// the lifted block shows it in place of `FB315` (`globals`).
    fn block_symbol(&self, _kind: BlockKind, _number: u16) -> Option<String> {
        None
    }
    /// The symbol the program names a direct address by, unquoted.
    fn address_symbol(&self, _address: sclbench_mc7::GlobalAddress) -> Option<String> {
        None
    }
    /// The type the program's symbol gives a direct address (`INT` for a
    /// memory word); `None` keeps the type of its width. Taken only for an
    /// address [`Program::address_symbol`] names and only of that width:
    /// SCL types an address by its symbol, an absolute `MW12` is a WORD
    /// however its value is written (oracle lift618: `50`, `INT_TO_WORD(50)`
    /// and `WORD#50` stored into it all compile to `L W#16#32`).
    fn address_type(&self, _address: sclbench_mc7::GlobalAddress) -> Option<DataType> {
        None
    }
}

/// A scalar, STRUCT or ARRAY member of a global DB: its path in the DB
/// (`total`, `s`, `s.x`, `a`, `a[1]`) and its address, a BOOL at its bit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataMember {
    pub path: String,
    pub byte: u16,
    pub bit: Option<u8>,
    pub ty: DataType,
    pub shape: TypeShape,
}

impl DataMember {
    /// The scalar, STRUCT, ARRAY and STRING members of a DB's members under their
    /// declared paths; a member whose address does not fit a word has
    /// none. A STRUCT is an actual a call passes by its address (oracle
    /// lift39 FC 2384, `FC2380(s := DB2383.st)`); an ARRAY's elements are
    /// members too (`a[1]`).
    pub fn of_db(members: Vec<DbMember>) -> Vec<DataMember> {
        members
            .into_iter()
            .filter_map(|member| {
                let shape = member.shape?;
                Some(DataMember {
                    byte: u16::try_from(member.byte).ok()?,
                    bit: (member.ty == DataType::Bool).then_some(member.bit),
                    ty: member.ty,
                    path: member.path,
                    shape,
                })
            })
            .collect()
    }
}

pub type Callees<'c> = &'c dyn Program;

/// The two registers that hold a DB.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum DbRegister {
    Db,
    Di,
}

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
    fn kept_by(ones: u32) -> Option<Bits> {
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

/// A numeric cell: a declared INT, DINT or REAL, an element of a
/// temporary ARRAY of them, or a word or double word of the compiler's
/// scratch area after the declared temporaries (spills, `T LW 2`, `T LD 2`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Cell {
    Var(usize),
    Element(Element),
    Scratch {
        offset: u16,
        width: Width,
    },
    Through(Through),
    Chunk(Chunk),
    Text(TextCell),
    /// An anonymous STRING[254] in the scratch area from this byte, which
    /// takes a call's STRING result for the call or copy that reads it
    /// (oracle lift208 FB 3818 `DB3819.s := FC20(..)`, FB 3821 `n :=
    /// FC21(S := FC2(..))`).
    ScratchText(u16),
}

/// Bytes of a STRING held by value: `STRING[n]` is n + 2 bytes, the
/// capacity, the current length and the characters (oracle lift192 FB
/// 3760: `s := 'abcde'` of a `STRING[12]` is `L W#16#C05; T DIW
/// [AR2,P#0.0]; L DW#16#61626364; T DID [AR2,P#2.0]; L B#16#65; T DIB
/// [AR2,P#6.0]`). Only a whole assignment is SCL; a part alone is none.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TextCell {
    pub(crate) owner: TextRef,
    pub(crate) part: TextPart,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TextRef {
    Var(usize),
    Element(Element),
}

impl TextRef {
    /// The declared variable a store through this STRING writes: itself or
    /// its enclosing array.
    pub(crate) fn var(self) -> usize {
        match self {
            TextRef::Var(var) => var,
            TextRef::Element(element) => element.array,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TextPart {
    /// The capacity and the length as one word.
    Header,
    /// The capacity alone, which the code sets before a copy into the
    /// STRING (lift191 FC 3756).
    Max,
    Len,
    /// The first double word: the header and the first two characters (a
    /// STRING of any capacity; the fourth byte of a `STRING[1]` is padding),
    /// which STRING_TO_CHAR and CHAR_TO_STRING read and write whole (oracle
    /// lstr1204).
    Head,
    /// Length byte and following characters (oracle lift371/lift373).
    Payload {
        width: Width,
    },
    /// Characters from the `first`th, counted from 1, a byte or a double
    /// word of them.
    Chars {
        first: u8,
        width: Width,
    },
}

/// `to := from` of two STRINGs one of which the code reaches through a
/// pointer, copied by the compiler's loop (lower/text.rs), and the scratch
/// bytes the loop's counters and pointers take.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TextMove {
    pub(crate) from: TextFrom,
    pub(crate) to: TextEnd,
    pub(crate) scratch: std::ops::Range<u16>,
    /// The scratch double word the copy spills ACCU1 to, as it holds the
    /// index offset of an [`Indexed`] end when the copy is entered
    /// (optimized code, oracle lsta1204 `FC34070`: `TAK; T LD 18; TAK`).
    pub(crate) index_in_accu: Option<u16>,
}

/// The STRING an element of an ARRAY OF STRING at a variable index, which
/// the compiler's copy reaches through a pointer it computes again from the
/// offset in bits held in a scratch double word: a formal's, added to the
/// formal's own pointer (`L D [AR1,P#2.0]; L LD 2; +D; LAR1`, oracle
/// lsta1204 `FC34069`, `pk := arr[i]`), or a global DB's, where the offset
/// is the absolute address in the DB (`LAR1 LD 2; OPN DB 34000; T DBB
/// [AR1,P#0.0]`, `FC34009`, `DB34000.names[i] := msg`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Indexed {
    pub(crate) within: Within,
    /// The scratch double word holding the offset.
    pub(crate) index: u16,
    /// The capacity the code stores into the element when it is a constant
    /// (a target that is held by value its own).
    pub(crate) capacity: Option<u8>,
}

/// What the offset of an [`Indexed`] STRING is counted in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Within {
    /// The ARRAY formal of an FC, by its variable.
    Formal(usize),
    /// A global DB, by its number.
    Db(u16),
}

/// The target of a STRING copy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TextEnd {
    Ref(TextRef),
    Indexed(Indexed),
}

/// What a STRING copy reads: a STRING, or a constant the code built in
/// scratch from a byte, as it builds one into a STRING (oracle lift191 FB
/// 3759, `io := 'k'`: `L W#16#101; T LW 2; L B#16#6B; T LB 4`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TextFrom {
    Ref(TextRef),
    Scratch(u16),
    Indexed(Indexed),
}

/// What a pointer staged for a call points at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Pointed {
    /// A variable, the formal's type telling which.
    Vars(Aggregates),
    /// A STRING constant the code built in scratch at a byte, an anonymous
    /// STRING as long as the constant (oracle lift198 FB 3783, `r := s =
    /// 'ab'` passes `L W#16#202; T LW 8; ..` by `L DW#16#87000040`).
    Scratch(u16),
}

impl Pointed {
    /// The variables the pointer may name.
    pub(crate) fn vars(self) -> impl Iterator<Item = usize> {
        match self {
            Pointed::Vars(aggregates) => Some(aggregates),
            Pointed::Scratch(_) => None,
        }
        .into_iter()
        .flat_map(Aggregates::vars)
    }
}

/// A word or double word of a whole the code copies chunk by chunk: a
/// STRUCT, a DATE_AND_TIME or an element of an ARRAY OF STRUCT, which no
/// scalar declared there names. `t := a` of a DATE_AND_TIME in an FB is
/// `L DID [AR2,P#0.0]; T LD 0; L DID [AR2,P#4.0]; T LD 4` (oracle lift157
/// FB 3630); `rec6 := tab6[i]` of a 6-byte STRUCT `L DBD [AR1,P#0.0]; T
/// DBD 2; L DBW [AR1,P#4.0]; T DBW 6` (lift176 FC 3707). Only a whole
/// copy is SCL; a chunk alone is no value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Chunk {
    pub(crate) home: Home,
    pub(crate) at: ChunkAt,
    pub(crate) width: Width,
    /// The absolute address in a DB opened by number, which the code
    /// reads or writes when no copy takes the chunk (lowering's
    /// `or_absolute`).
    pub(crate) absolute: Option<Through>,
}

/// Where a chunk lies in its home.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ChunkAt {
    Direct(u16),
    /// `[AR1,P#n]`: the displacement is the address of the declaration
    /// holding the ARRAY OF STRUCT plus the chunk's offset in the element
    /// (lift174 FB 3701 `DID [AR1,P#12.0]`, `DID [AR1,P#16.0]`).
    Pointer(u16),
}

/// An address in the DB a register holds when the code opened it by a
/// value: a BLOCK_DB formal or WORD_TO_BLOCK_DB of a word (oracle lift91,
/// lift92). `dbp.DW[2]` is `OPN #dbp; L DBW 2`, `dbp.DX[1, 3]` `A DBX
/// 1.3`; a variable subscript is the bit address in AR1, `dbp.DW[i]` `L
/// #i; ITD; L L#8; *D; OPN #dbp; LAR1; L DBW [AR1,P#0.0]` (FC 2934).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Through {
    pub(crate) space: Space,
    pub(crate) width: Width,
    pub(crate) byte: u16,
    pub(crate) bit: u8,
    /// Relative to the pointer in AR1: `byte.bit` is the displacement.
    pub(crate) indexed: bool,
}

/// What an absolute access addresses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Space {
    /// The DB a register holds when the code opened it by a value.
    Register(DbRegister),
    /// A DB the code opened by number: `DB3040.DW[i]` is `L #i; ITD; L
    /// L#8; *D; LAR1; OPN DB 3040; L DBW [AR1,P#0.0]` (oracle lift96 FC
    /// 3030), the second DB of a statement in DI (FC 3037).
    Db(u16),
    /// An area addressed by the address alone: `PIW[i]` is `L #i; ITD; L
    /// L#8; *D; LAR1; L PIW [AR1,P#0.0]`, `MX[i, 3]` adds `L#3` (oracle
    /// lift100 FC 3090, 3092).
    Memory(Memory),
}

/// An element of the temporary ARRAY `array` (oracle lift12). A constant
/// subscript is a direct address (`a[3] := m` of `ARRAY[1..5] OF INT` at
/// L 0 is `T LW 4`); any other is the address in AR1, with the array's base
/// as the displacement (`T LW [AR1,P#2.0]` for an array at L 2, FC 1986).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Element {
    pub(crate) array: usize,
    pub(crate) at: At,
    /// The absolute address in a DB opened by number, when the pointer
    /// fits no ARRAY of the DB there: `DB3041.DW[i]` beside `w : ARRAY OF
    /// WORD` at its start (oracle lift96 FC 3037).
    pub(crate) absolute: Option<Through>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum At {
    /// The element by its number in memory order.
    Item(u32),
    /// The element the pointer in AR1 addresses.
    Pointer,
    /// The element at the bit address a value computes, the pointer of an
    /// ANY built to it (exec/any.rs); the value is execution's.
    Value(usize),
    /// The element a pointer relative to its declaration addresses: what
    /// AR1 held at a byte store through `[AR1,P#root]`, which adds the
    /// array's offset in the declaration to the element's step (the
    /// STRING member of an element, `line[k].caption`, oracle lstc1204b
    /// FC36941, mega11 FB307).
    Offset(usize),
    /// A STRUCT of the element at the bit address a value computes, an
    /// ANY of its bytes built to it: the whole element, `DB3837.arr[k]` of
    /// an ARRAY OF STRUCT as `L DW#16#10020004` (oracle lift213 FC 3839),
    /// or a STRUCT member of it, `DB3894.feeds[i].st` (lift226 FC 3895).
    /// The array is the projection of the STRUCT's first member, whose
    /// path after the subscripts keeps `kept` names.
    Struct { address: usize, kept: usize },
    /// A STRUCT of element `item` of an ARRAY OF STRUCT, an ANY built to
    /// it from constants: the whole element, `DB3847.keys[2]` as `L
    /// DW#16#10020002; ..; L DW#16#84000010` (oracle lift215 FC 3849), or
    /// a STRUCT member of it, `DB3894.feeds[3].st` (lift226 FC 3898); as
    /// `Struct`.
    StructItem { item: u32, kept: usize },
    /// An ARRAY member of the element at the bit address a value computes,
    /// an ANY of its elements built to it, `rec[k].body` (oracle lift271
    /// FB 4051). The array is the projection of the member's elements;
    /// the name drops their subscripts, at the first element.
    Row { address: usize },
    /// A contiguous trailing slice of a multidimensional ARRAY (lift379 FC9430).
    Slice { address: usize, rank: usize },
    /// An ARRAY member of element `item`'s, an ANY built to it from
    /// constants, `rec[2].body` (lift271 FB 4053); as `Row`.
    RowItem { item: u32 },
    /// A trailing slice starting at element `item`, an ANY built to it
    /// from constants, `DB9833.grid[2]` (oracle lift389 FC9836); as
    /// `Slice`.
    SliceItem { item: u32, rank: usize },
}

/// The area byte of an ANY's pointer the code ORs into a computed bit
/// address: DB, a DB's or the instance's, or V, the caller's L as the
/// callee sees it (oracle lift213).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PointerArea {
    Db,
    Local,
    Memory(Memory),
}

/// The DB-number word physically written by a folded staged address.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StagedDbNumber {
    Constant(u16),
    Instance,
}

/// The area-pointer double word physically written by a folded staged address.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StagedAddress {
    Constant(u32),
    InstanceOffset(u16),
}

impl PointerArea {
    /// The area of a constant ORed into a bit address: the area byte
    /// alone, the address bits clear.
    pub(crate) fn of(constant: u32) -> Option<Self> {
        match constant {
            0x8400_0000 => Some(PointerArea::Db),
            0x8700_0000 => Some(PointerArea::Local),
            // ANY area bytes of absolute actuals (oracle lift400); SCL
            // rejects peripheral actuals there, so P has no evidence.
            0x8100_0000 => Some(PointerArea::Memory(Memory::I)),
            0x8200_0000 => Some(PointerArea::Memory(Memory::Q)),
            0x8300_0000 => Some(PointerArea::Memory(Memory::M)),
            _ => None,
        }
    }
}

/// A constant operand of `L`: `L 3`, `L L#3`, `L 2.500000e+00`, `L
/// W#16#FF`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Literal {
    Int(i16),
    DInt(i32),
    /// IEEE single bits.
    Real(u32),
    Bits {
        bits: Bits,
        value: u32,
    },
    /// `L T#1S500MS`, milliseconds (oracle lift82 FC 2820).
    Time(i32),
    /// `L TOD#8:0:0.000`, milliseconds since midnight (lift83 FC 2837).
    TimeOfDay(u32),
    /// `L D#2020-2-29`, days since 1990 (lift83 FC 2838).
    Date(u16),
    /// A CHAR, which the code loads as its byte: `c := 'A'` is `L
    /// B#16#41` (lift82 FC 2826); the use retypes the byte.
    Char(u8),
    /// A DB as a BLOCK_DB, which the code loads as its number: `inst(dbp
    /// := DB2940)` is `L W#16#B7C; T DIW [AR2,P#8.0]` (oracle lift92 FB
    /// 2966).
    Db(u16),
    /// `L S5T#10S`, the raw S5TIME word, which SCL writes as the TIME
    /// literal `T#10S` (oracle lift249 FB 3986).
    S5Time(u16),
}

/// The S5 timer functions, by the instruction that starts them: `SP`,
/// `SE`, `SD`, `SS`, `SF` (oracle lift249, lift253).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TimerKind {
    Pulse,
    Extended,
    OnDelay,
    Retentive,
    OffDelay,
}

impl TimerKind {
    pub(crate) fn of(mnemonic: Mnemonic) -> Option<TimerKind> {
        Some(match mnemonic {
            mn!("SP") => TimerKind::Pulse,
            mn!("SE") => TimerKind::Extended,
            mn!("SD") => TimerKind::OnDelay,
            mn!("SS") => TimerKind::Retentive,
            mn!("SF") => TimerKind::OffDelay,
            _ => return None,
        })
    }

    pub(crate) fn name(self) -> &'static str {
        match self {
            TimerKind::Pulse => "S_PULSE",
            TimerKind::Extended => "S_PEXT",
            TimerKind::OnDelay => "S_ODT",
            TimerKind::Retentive => "S_ODTS",
            TimerKind::OffDelay => "S_OFFDT",
        }
    }
}

/// What an instruction of a timer or counter addresses: an absolute `T 10`
/// or `C 10`, or a formal of type TIMER or COUNTER, `SD #IN0` (oracle
/// megaupl2 FC107, FC220).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum TcTarget {
    Absolute {
        kind: TimerCounter,
        number: u16,
    },
    /// The variable of the formal.
    Formal(usize),
    /// `SD T [LW 6]`: the number is a value the code spilled to the scratch
    /// word at this byte, `T_NO := idx` of an INT (oracle mega11 FC 224:
    /// `L #idx; T LW 6; ..; SD T [LW 6]`).
    Spilled(u16),
}

/// The S5 counter functions, by the instructions that make them: `CU`
/// (S_CU), `CD` (S_CD), `CU` then `CD` (S_CUD), each then `S` and `R`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CounterKind {
    Up,
    Down,
    UpDown,
}

impl CounterKind {
    pub(crate) fn name(self) -> &'static str {
        match self {
            CounterKind::Up => "S_CU",
            CounterKind::Down => "S_CD",
            CounterKind::UpDown => "S_CUD",
        }
    }
}

/// The milliseconds of an S5TIME word: bits 13..12 the time base (10 ms,
/// 100 ms, 1 s, 10 s), bits 11..0 three BCD digits.
pub(crate) fn s5time_millis(word: u16) -> i32 {
    let digits = (0..3).fold(0, |value, digit| {
        value * 10 + i32::from((word >> (8 - 4 * digit)) & 0xF)
    });
    let base = [10, 100, 1000, 10_000][usize::from((word >> 12) & 3)];
    digits * base
}

impl Literal {
    pub(crate) fn ty(self) -> Ty {
        match self {
            Literal::Int(_) => Ty::Num(Num::Int),
            Literal::DInt(_) => Ty::Num(Num::DInt),
            Literal::Real(_) => Ty::Num(Num::Real),
            Literal::Bits { bits, .. } => Ty::Bits(bits),
            Literal::Time(_) => Ty::Time(Temporal::Time),
            Literal::TimeOfDay(_) => Ty::Time(Temporal::TimeOfDay),
            Literal::Date(_) => Ty::Time(Temporal::Date),
            Literal::Char(_) => Ty::Char,
            Literal::Db(_) => Ty::BlockDb,
            Literal::S5Time(_) => Ty::Time(Temporal::S5Time),
        }
    }

    /// The literal as one of type `to` with the same bits: a BYTE
    /// constant where a CHAR goes is that CHAR.
    pub(crate) fn retyped(self, to: Ty) -> Option<Literal> {
        match (self, to) {
            (
                Literal::Bits {
                    bits: Bits::Byte,
                    value,
                },
                Ty::Char,
            ) => u8::try_from(value).ok().map(Literal::Char),
            (
                Literal::Bits {
                    bits: Bits::Word,
                    value,
                },
                Ty::BlockDb,
            ) => u16::try_from(value).ok().map(Literal::Db),
            _ => None,
        }
    }
}

/// A bit: a declared BOOL, an element of a temporary ARRAY OF BOOL, or a
/// scratch bit (the ENO bit `L n.1`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum BitCell {
    Var(usize),
    Element(Element),
    Through(Through),
    Scratch { byte: u16, bit: u8 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Arith {
    Add,
    Sub,
    Mul,
    Div,
    Mod,
}

/// A function of a REAL that is one instruction, named as in SCL (oracle
/// lift146 FC 3582, 3583, 3584: `L #a; SQRT`). SQR is `*R` of the value by
/// itself ([`Step::Square`]), EXPD and LOG are EXP and LN with the
/// constant LN 10, and `**` is `EXP(LN(a) * b)`; those print from the
/// values they make ([`crate::exec`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MathFn {
    Sqrt,
    Exp,
    Ln,
    Sin,
    Cos,
    Tan,
    Asin,
    Acos,
    Atan,
    /// SQR, no instruction of its own: `*R` of a value by itself
    /// ([`Step::Square`]).
    Sqr,
    /// ABS of a REAL with an EN (`ABS(EN := b, IN := r)`): only that form
    /// is a `Value::Math`, the plain one is `Value::Abs`.
    Abs,
}

impl MathFn {
    /// The SCL function, which is also the instruction's mnemonic.
    pub(crate) fn name(self) -> &'static str {
        match self {
            MathFn::Sqrt => "SQRT",
            MathFn::Exp => "EXP",
            MathFn::Ln => "LN",
            MathFn::Sin => "SIN",
            MathFn::Cos => "COS",
            MathFn::Tan => "TAN",
            MathFn::Asin => "ASIN",
            MathFn::Acos => "ACOS",
            MathFn::Atan => "ATAN",
            MathFn::Sqr => "SQR",
            MathFn::Abs => "ABS",
        }
    }

    /// The function an instruction computes; the `SQR` instruction is not
    /// one SCL emits for it.
    pub(crate) fn of_mnemonic(mnemonic: Mnemonic) -> Option<MathFn> {
        Some(match mnemonic {
            mn!("SQRT") => MathFn::Sqrt,
            mn!("EXP") => MathFn::Exp,
            mn!("LN") => MathFn::Ln,
            mn!("SIN") => MathFn::Sin,
            mn!("COS") => MathFn::Cos,
            mn!("TAN") => MathFn::Tan,
            mn!("ASIN") => MathFn::Asin,
            mn!("ACOS") => MathFn::Acos,
            mn!("ATAN") => MathFn::Atan,
            _ => return None,
        })
    }
}

/// The standard functions that choose between values by comparing them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Extreme {
    Max,
    Min,
    Limit,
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

/// The bit operation of `A`, `O`, `X` and their bracket forms.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Logic {
    And,
    Or,
    Xor,
}

/// Which conversion without code a copy of the OK flag inside an
/// expression stands for ([`Step::Codeless`]): each such conversion copies
/// the flag once, right after its argument.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CodelessCopy {
    /// One of two operands each copied once, the left before the right's
    /// code and the right before the spilled left's reload: both are
    /// converted to a type the operation takes, a DINT to TIME, `L #kx;
    /// SAVE; L #ky; TAK; T LD 2; TAK; L L#1000; *D; ..; CLR; A L 0.1; SAVE;
    /// L LD 2; TAK; <D` for `DINT_TO_TIME(kx) < DINT_TO_TIME(ky * 1000)`
    /// (oracle cc1125a FC26143, FC26178), an INT to WORD for `<>I`
    /// (FC26201).
    Beside,
    /// The first of two copies right after a value: the conversion there,
    /// to the bit string of its width.
    There,
    /// The second of them: the conversion back to the type before, `L
    /// #kx; SAVE; SAVE; L #ky; TAK; T LD 2; TAK; ..; -D` for
    /// `TIME_TO_DINT(DINT_TO_TIME(kx)) - ky * 1000` (oracle cc1125a
    /// FC26135), and after a TIME_OF_DAY range check TOD_TO_DINT (FC26114,
    /// FC26134).
    Back,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Step {
    Set,
    Clr,
    Save,
    End,
    LoadConst(Literal),
    Load(Cell),
    Transfer(Cell),
    Swap,
    /// `PUSH`: ACCU1 copied into ACCU2; `ti + ti` is `L #ti; PUSH; +D`
    /// (oracle lift82 FB 2829).
    Push,
    /// TIME_OF_DAY plus or minus a TIME, wrapped into the day (template
    /// [`crate::template`]).
    DayArith(Arith),
    /// DATE minus DATE, a TIME: the days between them times the
    /// milliseconds of one (template [`crate::template`]).
    DateSub,
    Arith {
        op: Arith,
        ty: Num,
    },
    Compare {
        op: Compare,
        ty: Num,
    },
    /// `NEGI`, `NEGD`, `NEGR`.
    Negate(Num),
    /// ABS: the instruction for a REAL; for an INT or a DINT a template
    /// that leaves ACCU2 unknown ([`crate::template`]).
    Abs(Num),
    /// MAX, MIN or LIMIT of the values in ACCU2 and ACCU1, the function
    /// the compiler writes inline ([`crate::select`]). `low` are the
    /// steps of the second operand, which unoptimized code stages the first
    /// operand before and so computes inside the function; `high` those of
    /// LIMIT's upper bound, loaded after the lower is compared.
    Extreme {
        kind: Extreme,
        num: Num,
        low: Vec<Step>,
        high: Vec<Step>,
    },
    /// SEL on the RLO: the steps of IN0 and of IN1 ([`crate::select`]).
    Select {
        zero: Vec<Step>,
        one: Vec<Step>,
    },
    /// SQRT, EXP, LN and the trigonometric functions of the REAL in ACCU1.
    Math(MathFn),
    /// SQR: a `*R` of a value by itself the OK flag's copy follows, as it
    /// follows a function; the product `a * a` copies nothing (oracle
    /// lift146 FC 3587). Without the option the two are the same code and
    /// lift as the product.
    Square,
    /// No code: the 0 just loaded is the element of the one INT or DINT
    /// array with these bounds that the pointer in ACCU2 addresses, times
    /// 0, an element the compiler folded away
    /// ([`crate::checks::FlagHint::FoldedElement`]).
    FoldedElement(crate::checks::FoldedElement),
    /// No code: the folded constant just loaded is written before the
    /// operand of the commutative operation it is loaded after
    /// ([`crate::checks::FlagHint::Folded`]).
    WrittenFirst,
    /// No code: the copy of the flag before a STRING[1] constant the code
    /// builds is CHAR_TO_STRING's, so the constant is that function's
    /// result, not a literal ([`FlagHint::Folded`]).
    CharToString,
    /// No code: Scl_CreateDebugInfo's `TAK; TAK` after a variable that
    /// is the argument of a conversion without code, loaded after the
    /// composite other operand: `(zw AND yw) = INT_TO_WORD(xi)` is `L #zw;
    /// L #yw; AW; L #xi; TAK; TAK; ==I`, without the option `L #xi; ==I`
    /// like `WORD_TO_INT(zw AND yw) = xi` (the family matrix, mx1118b
    /// FC22012 and INT_TO_WORD, WORD_TO_INT, DINT_TO_DWORD, DWORD_TO_DINT,
    /// DINT_TO_TIME, CHAR_TO_INT alike). The variable counts as loaded
    /// first, as a function's argument is ([`crate::exec`]).
    Argument,
    /// `AW`, `OW`, `XOW`, `AD`, `OD`, `XOD` of ACCU2 and ACCU1.
    BitLogic {
        op: Logic,
        width: Width,
    },
    /// `AW W#16#FF`, `AD DW#16#FFFF`: ACCU1 and a constant of low ones,
    /// which the compiler writes to narrow or widen a bit string.
    Mask {
        width: Width,
        ones: u32,
    },
    /// `OD DW#16#84000000`, `OD DW#16#87000000`: the area of the pointer
    /// of an ANY the code builds to an element it indexes, ORed into the
    /// element's bit offset (oracle lift213 FC 3839, FC 3840).
    AreaPointer(PointerArea),
    /// `OD DW#16#10000` that is no area pointer: CHAR_TO_STRING sets the
    /// length 1 (oracle lstr1204).
    OrMask(u32),
    /// `L DINO`: the number of the FB's instance DB, the DB of an ANY to
    /// an element of the instance (lift213 FB 3841).
    InstanceDbNumber,
    /// `+ L#n`: a DINT constant added to ACCU1, ACCU2 untouched; the
    /// compiler adds an array's offset in the instance after the
    /// instance's address this way, `TAR2; +D; ..; L LD 12; + L#32`
    /// (lift213 FB 3841).
    AddImmediateDInt(i32),
    /// `INVI`, `INVD`.
    Invert(Width),
    /// SHL, SHR, ROL or ROR of a bit string of `bits` in ACCU1 by `count`,
    /// or by the INT in ACCU2: `SLD 8`, `L #n; L #d; RRD` of a DWORD
    /// (oracle lift30 FC 2202), the template of a BYTE or WORD
    /// ([`crate::template`]); `SLW`, `SRW` and the double word shifts as
    /// they stand.
    Shift {
        shift: Shift,
        bits: Bits,
        count: ShiftCount,
    },
    /// `TAR1`: only inside a template.
    TakeAr1,
    /// `A <>0`: only inside a template.
    AndNotZero,
    /// BOOL_TO_BYTE, BOOL_TO_WORD or BOOL_TO_DWORD of the RLO, which the
    /// compiler writes as `JC t; L W#16#0; JU e; t: L W#16#1; e:` (oracle
    /// lift30 FC 2207).
    FromBool,
    /// BYTE_TO_BOOL, WORD_TO_BOOL or DWORD_TO_BOOL of ACCU1 into a new RLO
    /// chain, which the compiler writes as `SRW 1; CLR; A <>0` (FC 2208).
    ToBool,
    /// The validity check of the BCD value a timer or counter call takes
    /// in ACCU1 (TV, PV) under `Scl_SetOKFlag`: each digit is at most 9, a
    /// timer's time base at most 3, and the flag cell `flag` is cleared
    /// when one is not (`LAR1; AD DW#16#F; L DW#16#9; >D; JC i; L DW#16#4;
    /// TAR1; SRD; ..; JU e; i: CLR; = L 0.1; e: TAR1`, oracle ltim1204).
    /// The value stays in ACCU1.
    BcdCheck {
        timebase: bool,
        flag: usize,
    },
    Convert(Convert),
    /// The value in ACCU1 narrowed to `ty` by the conversion from its own
    /// type, which the check before shows ([`crate::checks::FlagHint::Worded`]).
    Narrow(Ty),
    /// A conversion without code of an arithmetic's result into `to`, the
    /// type its use takes, which the arithmetic's own type does not tell:
    /// `+D` adds TIMEs too. A value of that type already goes through
    /// `otherwise` ([`crate::checks::FlagHint::Recast`]).
    Recast {
        to: Ty,
        otherwise: Option<Convert>,
    },
    /// A conversion without code that a copy of the OK flag alone tells,
    /// chosen by the type of the value in ACCU1
    /// ([`crate::checks::FlagHint::Codeless`]).
    Codeless(CodelessCopy),
    /// ABS of a constant SCL folded: the copy of the OK flag it leaves is
    /// all the code keeps of it, with no instruction of its own and no
    /// template (unlike [`Step::Abs`]); stands for a folded function the
    /// code does not name ([`crate::lower`]'s unfold_constants).
    FoldedAbs(Num),
    /// A conversion SCL makes without a function where a value goes for a
    /// wider type: computed as the conversion, written as its operand
    /// ([`crate::checks::Stripped::widenings`]).
    Widen(Convert),
    Assign(BitCell),
    /// `SD T 10`: starts timer `target` as `kind`, S the RLO and TV the
    /// value in ACCU1 (oracle lift249 FB 3986).
    TimerStart {
        kind: TimerKind,
        target: TcTarget,
    },
    /// `CU C 10` or `CD C 10`: the count input, the RLO (megaupl2 FB72).
    CounterInput {
        up: bool,
        target: TcTarget,
    },
    /// `S C 10`: the counter's S the RLO and PV the value in ACCU1.
    CounterSet(TcTarget),
    /// `R T 10` or `R C 10`: the reset, R the RLO; it completes the call.
    TimerReset(TcTarget),
    /// `LC T 10`, the function's result in BCD, or `L T 10`, its BI (a
    /// counter's CV).
    TimerLoad {
        target: TcTarget,
        bcd: bool,
    },
    /// `A T 10`: the timer's or counter's Q, as a first check.
    TimerBit {
        op: Logic,
        negate: bool,
        target: TcTarget,
    },
    /// `A`, `AN`, `O`, `ON`, `X`, `XN` on a bit.
    Logic {
        op: Logic,
        negate: bool,
        cell: BitCell,
    },
    Not,
    /// The operand-less `O`: AND before OR.
    OrTerm,
    /// `A(`, `AN(`, `O(`, `ON(`, `X(`, `XN(`.
    Open {
        op: Logic,
        negate: bool,
    },
    Close,
    Jump {
        when: When,
        target: usize,
    },
    /// `UC FC n` with its parameter list, or the call of an instance.
    Call(Box<CallSite>),
    /// `UC FB n` or `UC SFB n`, which lowering folds with the `+AR2` around
    /// it into the call of a multi-instance (an SFB's too: `tm : SFB 4` is
    /// `+AR2 P#8.0; UC SFB 4; +AR2 P#8184.0`, oracle lift155 FB 3620), or
    /// with the `CDB` around it into the call of an instance DB. `di` is
    /// the DB an FC's DI register holds by the code, when it shows one.
    CallInstance {
        block: InstanceBlock,
        di: Option<u16>,
    },
    /// `LAR2 P#DBX 0.0`: AR2 at the start of an instance DB, before its
    /// call.
    InstanceDbBase,
    /// `OPN DB n` or `OPN DI n`: the DB of the accesses after it through
    /// that register, which lowering qualifies, and with `OPN DB` of a call
    /// of an instance DB. The compiler writes it before the first access of
    /// a basic block (`OPN DB 1830; T DBW 0`, oracle lift20 FB 1832), or on
    /// its own before the call of an instance DB without arguments (FB
    /// 1833). It changes nothing the lifter tracks.
    OpenDb {
        register: DbRegister,
        number: u16,
    },
    /// `OPN #dbp`, `OPN DI #dbp` or `OPN DB [LW 2]`: the DB the value in
    /// the cell names, a BLOCK_DB or a WORD, for [`Through`] accesses.
    OpenVia {
        register: DbRegister,
        cell: Cell,
    },
    /// `CDB`, with the DB the DB register holds before it, when the code
    /// shows it.
    SwapDb {
        db: Option<u16>,
    },
    /// `+AR2 P#byte.bit`: AR2 moves by that many bits, modulo 2^16.
    ShiftAr2(u16),
    /// `TAR2; + L#bits; LAR2`: AR2 moves by more bits than `+AR2` adds,
    /// to a multi-instance past P#4095.7 before its call (oracle
    /// lift271 FB 4052).
    MoveAr2(u32),
    /// `LAR1` (from ACCU1) or `LAR1 LD n` (from a spill): the pointer of
    /// an array element (oracle lift12 FC 1971, 1973).
    LoadAr1 {
        spill: Option<u16>,
    },
    /// `TAR1 LD n`: the pointer of an array element in AR1 spilled to a
    /// scratch double word (lift104h FC 3151).
    StoreAr1(u16),
    /// `TAR2`, or `TAR1` while AR1 points at a pointer formal's actual: an
    /// address the pointer of an ARRAY element adds.
    Base(PointerBase),
    /// `TAR2 LD n` before an FB's call, `LAR2 LD n` after it: the callee
    /// may change AR2. Lowering folds the pair into the call.
    SaveAr2(u16),
    RestoreAr2(u16),
    /// The prologue of an access to a STRUCT formal of an FC: AR1 and the
    /// DB register at its actual, the DB number kept in the scratch word
    /// at `scratch` (oracle lift39 FC 2380, `L P##s; LAR1; L W
    /// [AR1,P#0.0]; T LW 2; OPN DB [LW 2]; L D [AR1,P#2.0]; LAR1`).
    /// Lowering resolves the accesses through AR1 after it; it leaves the
    /// accumulators unknown, or with `keeps` ACCU1 as it was, which the
    /// compiler keeps with a TAK after each load (FC 2387).
    BindFormal {
        scratch: u16,
        keeps: bool,
    },
    /// A bare `LAR1` while ACCU1 still holds the area pointer the
    /// prologue loaded and the DB register the actual's DB: AR1 back at
    /// the formal's actual, between the element accesses of
    /// `s.b <> DB3120.arr[i].x` (oracle lift103 FC 3140, `L D
    /// [AR1,P#2.0]; LAR1; A [AR1,P#4.0]; LAR1 LD 2; .. O; LAR1; AN
    /// [AR1,P#4.0]`). Lowering resolves the accesses after it, as after
    /// the prologue.
    RebindFormal,
    /// The actual of a call's STRUCT formal: the six-byte pointer to
    /// STRUCT `actual` staged at scratch word `scratch`, the DB number and
    /// the area pointer, with nothing left in the accumulators (oracle
    /// lift39 FC 2382, 2384, FB 2385; [`crate::lower`]).
    StagePointer {
        scratch: u16,
        actual: Option<Pointed>,
        pointer: Option<Place>,
        db_number: StagedDbNumber,
        address: StagedAddress,
    },
    /// The pointer to `actual` stored into the instance a call runs with,
    /// for the IN_OUT STRUCT or ARRAY whose pointer is `pointer` there.
    PassReference {
        pointer: usize,
        actual: usize,
    },
    /// A part of the ANY or of the pointer to a STRUCT the code builds at
    /// run time in the formal `var` of an instance it calls, the value in
    /// ACCU1 stored at `byte` of it: an element by a variable subscript,
    /// `u(src := rec[k].body, slot := slots[k])` (oracle lift271 FB 4051).
    BuildReference {
        var: usize,
        byte: u16,
        built: Built,
    },
    /// The ten bytes of an ANY moved to a variable of type ANY or to the
    /// scratch area a call passes (oracle lift131, lift133; lower/any.rs).
    AnyMove {
        from: AnyFrom,
        to: AnySlot,
    },
    TextMove(TextMove),
}

/// What a formal a run-time reference is built in holds: an ANY, its
/// header, DB number and area pointer at bytes 0, 4 and 6, or the pointer
/// to an IN_OUT STRUCT of `bytes`, its DB number and area pointer at
/// bytes 0 and 2.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Built {
    Any,
    Struct { bytes: u16, shape: Arc<TypeShape> },
}

/// What an ANY moved names: a place the compiler built it to, or the ANY
/// staged at a scratch byte before.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AnyFrom {
    Place(Place),
    Scratch(u16),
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

/// Where a call's actual lives, by the pointer in its list: the S7-SCL
/// compiler passes a temporary by its own address and stages everything
/// else in its scratch area, an input copied in before the call, an output
/// copied out after it (oracle lift10).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Place {
    Cell(Cell),
    Bit(BitCell),
    /// A scalar expression materialized in the local scratch area and
    /// named through an ANY pointer (oracle lift279 FC4087).
    ScratchValue {
        offset: u16,
        kind: Kind,
    },
}

impl Place {
    /// The variable holding the place: the variable, or the array of an
    /// element.
    pub(crate) fn holder(self) -> Option<usize> {
        match self {
            Place::Cell(Cell::Var(var)) | Place::Bit(BitCell::Var(var)) => Some(var),
            Place::Cell(Cell::Element(element)) | Place::Bit(BitCell::Element(element)) => {
                Some(element.array)
            }
            _ => None,
        }
    }
}

/// One formal of the callee and how the call passes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Param {
    pub(crate) formal: String,
    pub(crate) section: Section,
    pub(crate) pass: Pass,
}

/// How a call passes a formal: a value of a lifted type in its cell, or
/// a STRUCT or ARRAY by the pointer staged at a scratch word, which the
/// callee reads and writes through (oracle lift39 FC 2382, `UC FC 2380
/// {P#L 10.0}`; lift128 FC 3435, `L W#16#D6A; T LW 28; L
/// DW#16#84000000; T LD 30; UC FC 3430 {P#L 28.0, ..}`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Pass {
    Value {
        kind: Kind,
        place: Place,
    },
    /// The formal shape distinguishes coincident aggregate places (lift376).
    Reference {
        scratch: u16,
        aggregate: Aggregate,
        shape: Option<Arc<TypeShape>>,
    },
    /// A BLOCK_DB actual by its number: `dbp := DB2940` is `P#367.4`, the
    /// number 2940 in the list (oracle lift91 FC 2939).
    Db(u16),
    /// A TIMER or COUNTER actual by its number, the same way: `pTmr := T59`
    /// is `P#7.3` (mega upload FC280, `UC FC 217 {.., P#7.3, P#4.2, ..}`).
    Object {
        prefix: &'static str,
        number: u16,
    },
    /// An ANY formal's actual by the ANY staged at a scratch byte, which
    /// the list points to whatever the formal's section (oracle lift131
    /// FC 3463, `UC FC 3461 {P#L 16.0}`).
    Any {
        scratch: u16,
    },
    /// A POINTER formal receives the address staged for its actual.
    Pointer {
        scratch: u16,
    },
}

/// The block a call runs: a function, or an FB or SFB with one of the frame's
/// instances.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Callee {
    Fc(Function),
    /// An FB's or SFB's instance, which knows its block.
    Instance(InstanceId),
}

/// An address the pointer of an ARRAY element adds to the element's
/// offset: the FB's instance (`TAR2`, oracle lift14 FB 1710), or the
/// actual of pointer formal `var` (`TAR1` after the formal's prologue,
/// lift128 FC 3430, `TAR1; L LD 2; +D; LAR1`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum PointerBase {
    Instance,
    Formal(usize),
}

/// A function a block calls: an FC, or a system function the code calls
/// the same way, `UC SFC 24 {P#L 4.0, ..}` with RET_VAL the first output
/// in the list (oracle lift122 FC 3380).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Function {
    pub(crate) kind: FunctionKind,
    pub(crate) number: u16,
}

/// The blocks a block calls as functions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FunctionKind {
    Fc,
    Sfc,
}

impl FunctionKind {
    pub(crate) fn of(kind: BlockKind) -> Option<FunctionKind> {
        match kind {
            BlockKind::Fc => Some(FunctionKind::Fc),
            BlockKind::Sfc => Some(FunctionKind::Sfc),
            _ => None,
        }
    }

    pub(crate) fn block_kind(self) -> BlockKind {
        match self {
            FunctionKind::Fc => BlockKind::Fc,
            FunctionKind::Sfc => BlockKind::Sfc,
        }
    }
}

impl Function {
    /// The name SCL calls it by, `FC12`, `SFC24`.
    pub(crate) fn name(self) -> String {
        let prefix = match self.kind {
            FunctionKind::Fc => "FC",
            FunctionKind::Sfc => "SFC",
        };
        format!("{prefix}{}", self.number)
    }
}

/// A call, its formals in the callee's slot order, which is the order of
/// the list. A multi-instance's call has no list: the code stores its
/// inputs into the instance before the call and reads its outputs there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CallSite {
    pub(crate) callee: Callee,
    pub(crate) params: Vec<Param>,
    /// A conversion SCL compiles to this FC, which the copy of the OK flag
    /// after its result tells ([`crate::checks::FlagHint::ConversionCall`]).
    pub(crate) converts: bool,
}

/// A formal of the call: an argument by its index among the arguments, or
/// the result, which is no argument.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Formal {
    Arg(usize),
    Result,
}

impl CallSite {
    /// Every formal in slot order, which is the callee's record order: the
    /// result is its first output (oracle lift15h FC 2021: IN x, RET_VAL,
    /// OUT neg, IN_OUT acc).
    pub(crate) fn formals(&self) -> impl Iterator<Item = (Formal, &Param)> {
        let mut args = 0;
        self.params.iter().map(move |param| {
            let formal = match param.section {
                Section::Return => Formal::Result,
                _ => {
                    args += 1;
                    Formal::Arg(args - 1)
                }
            };
            (formal, param)
        })
    }

    /// The formals the call writes: outputs, in/outs and the result. The
    /// single account of a call's writes, for the state after it and for
    /// what a loop around it forgets.
    pub(crate) fn writes(&self) -> impl Iterator<Item = (Formal, &Param)> {
        self.formals()
            .filter(|(_, param)| param.section != Section::In)
    }
}

/// When a jump is taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum When {
    /// `JU`.
    Always,
    /// `JC`: the RLO is TRUE (CASE tests, oracle lift8).
    Set,
    /// `JCN`: the RLO is FALSE.
    Clear,
    /// `JM`: the result is negative; only within a template.
    Minus,
}

#[derive(Debug, Clone)]
pub(crate) struct Located {
    pub(crate) offset: usize,
    pub(crate) step: Step,
}
