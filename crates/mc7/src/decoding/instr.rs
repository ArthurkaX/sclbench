//! Typed instructions: the decoder's stages build and transform these values;
//! text exists only at the very end (`Display`, `Instr::text`).

use crate::{Mnemonic, datatype::DataType, literal::*};
use std::fmt;

pub use crate::datatype::Width;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Instr {
    pub offset: usize,
    pub bytes: Vec<u8>,
    /// Set by the label pass; the passes that fold instructions carry it over.
    pub label: Option<Labels>,
    pub kind: InstrKind,
}

/// The labels of one instruction, the outermost first. Never empty: an
/// instruction without a label has `None`. Rendered `outer: inner`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Labels(Vec<Label>);

impl Labels {
    /// Each label, the outermost first.
    pub fn names(&self) -> impl Iterator<Item = &Label> {
        self.0.iter()
    }

    /// A copy with each label replaced by `f`, in order.
    pub(crate) fn mapped(&self, f: impl FnMut(&Label) -> Label) -> Labels {
        Labels(self.0.iter().map(f).collect())
    }

    /// The labels of both, those of `outer` first.
    pub(crate) fn joined(outer: Option<Labels>, inner: Option<Labels>) -> Option<Labels> {
        match (outer, inner) {
            (Some(mut outer), Some(inner)) => {
                outer.0.extend(inner.0);
                Some(outer)
            }
            (outer, inner) => outer.or(inner),
        }
    }
}

impl From<Label> for Labels {
    fn from(label: Label) -> Self {
        Labels(vec![label])
    }
}

impl From<String> for Labels {
    fn from(label: String) -> Self {
        Label::Stored(label).into()
    }
}

impl From<&str> for Labels {
    fn from(label: &str) -> Self {
        Label::Stored(label.to_owned()).into()
    }
}

impl fmt::Display for Labels {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (index, label) in self.0.iter().enumerate() {
            if index > 0 {
                f.write_str(": ")?;
            }
            label.fmt(f)?;
        }
        Ok(())
    }
}

/// A jump label after the label pass. Generated labels are numbered there;
/// the text `M001` and stored source names are produced only in rendering.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Label {
    /// The `n`-th target in label order, rendered `M{n:03x}`.
    Generated(usize),
    /// A source label STEP 7 stored in the block's info subblock.
    Stored(String),
}

impl Label {
    /// A generated label for the one-based target number `number`.
    pub(crate) fn generated(number: usize) -> Label {
        Label::Generated(number)
    }
}

impl From<String> for Label {
    fn from(name: String) -> Self {
        Label::Stored(name)
    }
}

impl From<&str> for Label {
    fn from(name: &str) -> Self {
        Label::Stored(name.to_owned())
    }
}

impl fmt::Display for Label {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Label::Generated(number) => write!(f, "M{number:03x}"),
            Label::Stored(name) => f.write_str(name),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstrKind {
    Op {
        mnemonic: Mnemonic,
        operand: Option<Operand>,
    },
    Call(Call),
    /// `UC`/`CC` of any block. `parameters` is the list that follows an FC
    /// or SFC call (`70 0B 00 nn` + descriptors, families.md 7), `None` when
    /// no list follows (FB calls, or bytes that are not a list). A non-empty
    /// list belongs to a call frame, or stands alone after an SCL call; one
    /// no frame takes and the STL editor cannot show becomes `Unknown`
    /// (`frames::unfolded_frame_words`).
    BlockCall {
        conditional: bool,
        block: Operand,
        parameters: Option<Vec<ParamDescriptor>>,
    },
    /// Bytes no rule recognised; rendered from `Instr::bytes`.
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Operand {
    /// A local cell before the names pass (`names.rs`) gives it its declared
    /// name or leaves the raw cell, as the STL editor shows an undeclared one.
    Local {
        width: Width,
        offset: u16,
    },
    /// A local the opcode group only accepts when the interface names it
    /// (`TAR1 #x`, `LAR1 P##x`): named by declaration, without a width check.
    LocalName {
        offset: u16,
    },
    /// A formal or static of the block, named by the names pass.
    Parameter(ParameterRef),
    Bit {
        area: Area,
        byte: u16,
        bit: u8,
    },
    /// `LW 4`, `LD 8`: a directly addressed cell.
    Cell {
        area: Area,
        width: Width,
        offset: u16,
    },
    Qualified {
        db: u16,
        inner: Box<Operand>,
    },
    Block {
        kind: BlockKind,
        number: u16,
    },
    /// `W [AR1,P#0.0]`, `DBX [AR2,P#1.3]`, `LW [AR1,P#4.0]`.
    RegisterIndirect {
        area: Option<Area>,
        width: Width,
        register: AddressRegister,
        byte: u16,
        bit: u8,
    },
    /// `DI #dbp`: a BLOCK_DB formal opened in the DI register (see
    /// `opcode::formals`); `OPN #dbp` opens it in the DB register.
    InRegister {
        kind: BlockKind,
        inner: Box<Operand>,
    },
    /// `DB [LW 4]`: the block number comes from a memory cell.
    MemoryIndirect {
        target: IndirectTarget,
        via: Box<Operand>,
    },
    /// `P#1.3`, `P#M 5.3`, `P#DBX 300.7`: a 32-bit area pointer constant
    /// (no area for an area-internal pointer).
    Pointer {
        area: Option<Area>,
        byte: u32,
        bit: u8,
    },
    /// `T 5`, `C 256`.
    TimerCounter {
        kind: TimerCounter,
        number: u16,
    },
    /// `AR2` in `LAR1 AR2`.
    AddressRegister(AddressRegister),
    /// `STW`, `DBNO`, `DILG`: a register read or written as a whole.
    Register(Register),
    /// `OS`, `==0`, `BR`: a status-word condition as a bit operand.
    Status(Status),
    /// `#name`, `#TEMP3`: a declared name, rendered with its `#`.
    Symbol(String),
    /// A member of a composite formal reached by its pointer (`#io_x.state.b0`,
    /// `#io_a[1].w`): the formal's declared name and the rest of the member
    /// path, which starts with `.` or `[`. Kept apart and joined only when
    /// rendered.
    Composite {
        root: String,
        suffix: String,
    },
    /// `DB3.dtm`, `DB3.arr[2]`: a member of a DB by its declared path, and
    /// where it starts, for a written actual to name the same place.
    DbMember {
        db: u16,
        path: String,
        bit_address: u32,
    },
    /// `DB3.DBW 14` where the declared member `s.arr[2].w` of the DB
    /// starts and is loaded with that width (`db_paths`). It shows as
    /// `"DB_X".s.arr[2].w` when the DB has a global symbol, as STEP 7 shows
    /// it, and as its address otherwise.
    DbPath {
        path: String,
        address: DbAddress,
    },
    /// `P##name`.
    PointerTo(Box<Operand>),
    /// `P#M 10.0 BYTE 4`: an ANY actual as an area pointer, element type and
    /// count.
    Any {
        pointer: Box<Operand>,
        ty: DataType,
        count: u16,
    },
    Const(Constant),
    Jump(Jump),
}

impl Operand {
    /// A cell in L at `offset`: a local for the names pass to name.
    pub(crate) fn local(width: Width, offset: u16) -> Operand {
        Operand::Local { width, offset }
    }
}

/// Where a formal or static lives; the names pass turns it into its name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParameterRef {
    /// FC formal by its two-byte parameter slot (0 is the first); without a
    /// declaration the positional name is `section` + slot.
    FcSlot {
        slot: usize,
        section: ParameterSection,
    },
    /// The n-th formal of `call_formals` (`L P##formal`).
    CallFormal { index: usize },
}

/// Prefix of a positional FC formal name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParameterSection {
    In,
    Out,
    Io,
    /// A BLOCK_DB formal loaded by its number (`FB CA`), written
    /// `L P##formal`; its positional name is an `IO` one.
    BlockDbNumber,
}

impl ParameterSection {
    pub(crate) fn prefix(self) -> &'static str {
        match self {
            ParameterSection::In => "IN",
            ParameterSection::Out => "OUT",
            ParameterSection::Io | ParameterSection::BlockDbNumber => "IO",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Jump {
    /// Word distance from the jump's own offset, as encoded.
    Relative {
        words: i32,
    },
    Label(Label),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Call {
    pub target: CallTarget,
    pub args: Vec<Argument>,
    pub form: CallForm,
}

/// How a call frame is written. A parameter list is printed even when it is
/// empty: an SCL FC frame whose only descriptor is the return slot renders
/// as `FC n (\n)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CallForm {
    Bare,
    /// The `SFC 46 ;` form.
    Terminated,
    Parameters,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CallTarget {
    /// `FC 3`, `SFC 20`.
    Block { kind: BlockKind, number: u16 },
    /// `FB 5 , DB 7`, `SFB 4 , DB 2`.
    Instance {
        kind: BlockKind,
        number: u16,
        db: u16,
    },
    /// `FB 5 , #dbp`, `SFB 53 , #dbp`: a `BLOCK_DB` formal of the caller.
    Formal {
        kind: BlockKind,
        number: u16,
        name: String,
    },
    /// `#STAT0`: a multi-instance in the caller's static data.
    Local(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Argument {
    pub formal: String,
    pub actual: Operand,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Area {
    I,
    Q,
    M,
    L,
    Db,
    Di,
    /// Peripheral inputs (`PIB`, `PIW`, `PID`): the load side of area 0.
    Pi,
    /// Peripheral outputs (`PQB`…): the transfer side of area 0.
    Pq,
    /// The peripheral area of a pointer constant (`P#P 1.0`, area byte 80).
    P,
}

/// Area byte of a parameter descriptor pointer (oracle runs cat_call*).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParamArea {
    P,
    I,
    Q,
    M,
    Db,
    Di,
    L,
    /// `87`: the caller's local data, where staged actuals live.
    V,
}

impl ParamArea {
    pub fn from_code(code: u8) -> Option<Self> {
        Some(match code {
            0x80 => ParamArea::P,
            0x81 => ParamArea::I,
            0x82 => ParamArea::Q,
            0x83 => ParamArea::M,
            0x84 => ParamArea::Db,
            0x85 => ParamArea::Di,
            0x86 => ParamArea::L,
            0x87 => ParamArea::V,
            _ => return None,
        })
    }
}

/// One four-byte entry of a call's parameter list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParamDescriptor {
    /// Area byte and a 24-bit bit address.
    Pointer { area: ParamArea, bit_address: u32 },
    /// `nn nn 00 00`: a block, timer or counter number; which one depends on
    /// the callee's formal. A bare list shows it as an area-less pointer.
    Number(u16),
}

impl ParamDescriptor {
    /// The entry's text in the list after a `UC`/`CC` that no frame folds,
    /// a pointer in the generated source's notation. A V pointer (the
    /// caller's local data, where the SCL compiler stages actuals) reads
    /// `P#L`: SCL FB 998 (sclview1), `87 00 00 10` is `P#L 2.0`, in the STL
    /// editor and in the generated source; AWL `P#L 2.0` compiles to it too.
    /// The other areas and the area-less pointer, whose bit address is the
    /// number's (`00 9D 00 00` is `P#19.5`, `7F FF 00 00` `P#4095.7`), come
    /// from probe ucl1 (FC 1693, 1696-1698). The L area (86) has no evidence.
    pub(crate) fn text(&self) -> Option<String> {
        let at = |bit_address: u32| format!("{}.{}", bit_address / 8, bit_address % 8);
        match *self {
            ParamDescriptor::Pointer { area, bit_address } => {
                let prefix = match area {
                    ParamArea::P => "P ",
                    ParamArea::I => "I ",
                    ParamArea::Q => "Q ",
                    ParamArea::M => "M ",
                    ParamArea::Db => "DBX ",
                    ParamArea::Di => "DIX ",
                    ParamArea::V => "L ",
                    ParamArea::L => return None,
                };
                Some(format!("P#{prefix}{}", at(bit_address)))
            }
            ParamDescriptor::Number(number) => Some(format!("P#{}", at(u32::from(number)))),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum TimerCounter {
    Timer,
    Counter,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Register {
    Stw,
    Dbno,
    Dino,
    Dblg,
    Dilg,
}

/// The status-word conditions of the `FF cccc oooo` page (families.md 8).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Os,
    Ov,
    Positive,
    Negative,
    Unordered,
    NotZero,
    Zero,
    NotNegative,
    NotPositive,
    Br,
}

/// An absolute DB address, `DB3.DBW 2` or `DB3.DBX 0.1`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DbAddress {
    pub db: u16,
    pub width: Width,
    pub byte: u16,
    pub bit: u8,
}

impl DbAddress {
    /// The operand that spells the address.
    pub fn operand(self) -> Operand {
        let inner = match self.width {
            Width::Bit => Operand::Bit {
                area: Area::Db,
                byte: self.byte,
                bit: self.bit,
            },
            width => Operand::Cell {
                area: Area::Db,
                width,
                offset: self.byte,
            },
        };
        Operand::Qualified {
            db: self.db,
            inner: Box::new(inner),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AddressRegister {
    Ar1,
    Ar2,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum BlockKind {
    Db,
    Di,
    Fc,
    Fb,
    Sfc,
    Sfb,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IndirectTarget {
    Block(BlockKind),
    /// `I [MD 2]`, `MW [LD 4]`, `DBX [DID 8]`: an address whose bit pointer
    /// is in the memory cell.
    Area(Area, Width),
    TimerCounter(TimerCounter),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Constant {
    /// `TRUE`, `FALSE`: a BOOL actual staged by `SET`/`CLR`.
    Bool(bool),
    Int(i16),
    /// `L#5`.
    Dint(i32),
    /// `B#16#FF`.
    Byte(u8),
    /// `W#16#FF`.
    Word(u16),
    /// `DW#16#FF`.
    Dword(u32),
    /// `2#101`.
    Binary(u32),
    /// `B#(1, 2)`.
    Bytes2([u8; 2]),
    /// `B#(1, 2, 3, 4)`.
    Bytes4([u8; 4]),
    /// `'AB'`: right-aligned, leading zero bytes are padding.
    Char([u8; 4]),
    /// `C#999`, the BCD value.
    Counter(u16),
    /// `S5T#1M40S`, the raw S5TIME word.
    S5Time(u16),
    /// `T#1M5S`, milliseconds.
    Time(i32),
    /// `D#2000-1-1`, days since 1990.
    Date(u16),
    /// `TOD#12:0:0.000`, milliseconds since midnight.
    TimeOfDay(u32),
    /// `1.500000e+00`, IEEE single bits.
    Real(u32),
    /// `30 00 10 tt`: the head of a staged ANY actual, tt its element type.
    /// Only a call frame loads it; STL has no literal for it.
    AnyHead(u8),
    /// `38 04 87|1D|1C …`: an area pointer only a call frame loads.
    FramePointer(FramePointer),
}

/// The area pointers of a call frame's staging that STL has no literal for
/// (oracle cat_call2, ANY and POINTER actuals).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FramePointer {
    /// `87`: the caller's local data as the callee sees it.
    V { byte: u32, bit: u8 },
    /// `1D 00 nn nn`.
    Timer(u16),
    /// `1C 00 nn nn`.
    Counter(u16),
}

impl FramePointer {
    fn raw(self) -> u32 {
        match self {
            FramePointer::V { byte, bit } => 0x8700_0000 | byte << 3 | u32::from(bit),
            FramePointer::Timer(number) => 0x1d00_0000 | u32::from(number),
            FramePointer::Counter(number) => 0x1c00_0000 | u32::from(number),
        }
    }
}

impl Constant {
    /// The bits the constant loads into the accumulator; `None` for a BOOL.
    pub(crate) fn raw(&self) -> Option<u32> {
        Some(match *self {
            Constant::Bool(_) => return None,
            Constant::Int(value) => u32::from(value as u16),
            Constant::Dint(value) | Constant::Time(value) => value as u32,
            Constant::Byte(value) => u32::from(value),
            Constant::Word(value)
            | Constant::Counter(value)
            | Constant::S5Time(value)
            | Constant::Date(value) => u32::from(value),
            Constant::Dword(value)
            | Constant::Binary(value)
            | Constant::TimeOfDay(value)
            | Constant::Real(value) => value,
            Constant::Bytes2(bytes) => u32::from(u16::from_be_bytes(bytes)),
            Constant::Bytes4(bytes) | Constant::Char(bytes) => u32::from_be_bytes(bytes),
            Constant::AnyHead(ty) => 0x1000 | u32::from(ty),
            Constant::FramePointer(pointer) => pointer.raw(),
        })
    }
}

impl Instr {
    pub(crate) fn op(
        offset: usize,
        bytes: Vec<u8>,
        mnemonic: Mnemonic,
        operand: Option<Operand>,
    ) -> Self {
        Instr {
            offset,
            bytes,
            label: None,
            kind: InstrKind::Op { mnemonic, operand },
        }
    }

    pub(crate) fn call(offset: usize, bytes: Vec<u8>, call: Call) -> Self {
        Instr {
            offset,
            bytes,
            label: None,
            kind: InstrKind::Call(call),
        }
    }

    pub(crate) fn block_call(
        offset: usize,
        bytes: Vec<u8>,
        conditional: bool,
        block: Operand,
        parameters: Option<Vec<ParamDescriptor>>,
    ) -> Self {
        Instr {
            offset,
            bytes,
            label: None,
            kind: InstrKind::BlockCall {
                conditional,
                block,
                parameters,
            },
        }
    }

    pub fn is_unknown(&self) -> bool {
        matches!(self.kind, InstrKind::Unknown)
    }

    /// The mnemonic as rendered: "CALL" for a call, "Unknown" for bytes no
    /// rule recognised. Without the label.
    pub fn mnemonic_text(&self) -> &'static str {
        match &self.kind {
            InstrKind::Op { mnemonic, .. } => mnemonic.text(),
            InstrKind::Call(_) => "CALL",
            InstrKind::BlockCall { conditional, .. } => call_mnemonic(*conditional).text(),
            InstrKind::Unknown => "Unknown",
        }
    }

    pub fn operand_text(&self) -> Option<String> {
        match &self.kind {
            InstrKind::Op { operand, .. } => operand.as_ref().map(Operand::to_string),
            InstrKind::Call(call) => Some(call.to_string()),
            InstrKind::BlockCall { block, .. } => Some(block.to_string()),
            InstrKind::Unknown => Some(self.unknown_text()),
        }
    }

    /// The operand of an operation, or the block of a `UC`/`CC`.
    pub fn operand(&self) -> Option<&Operand> {
        match &self.kind {
            InstrKind::Op { operand, .. } => operand.as_ref(),
            InstrKind::BlockCall { block, .. } => Some(block),
            _ => None,
        }
    }

    pub fn jump(&self) -> Option<&Jump> {
        match self.operand()? {
            Operand::Jump(jump) => Some(jump),
            _ => None,
        }
    }

    /// The byte offset a relative jump encodes, unchecked: whether an
    /// instruction starts there is the caller's question (`labels::Resolve`
    /// also maps the end of the code to a trailing `NOP 0`).
    pub fn jump_target(&self) -> Option<i64> {
        match self.jump()? {
            Jump::Relative { words } => Some(self.offset as i64 + 2 * i64::from(*words)),
            Jump::Label(_) => None,
        }
    }

    /// The `mnemonic` of an operation, `None` for a call or unknown bytes.
    pub fn mnemonic(&self) -> Option<Mnemonic> {
        match self.kind {
            InstrKind::Op { mnemonic, .. } => Some(mnemonic),
            InstrKind::BlockCall { conditional, .. } => Some(call_mnemonic(conditional)),
            _ => None,
        }
    }

    pub(crate) fn unknown_text(&self) -> String {
        format!("Unknown{{{:02X?}}}", self.bytes)
    }
}

pub(crate) fn call_mnemonic(conditional: bool) -> Mnemonic {
    if conditional { mn!("CC") } else { mn!("UC") }
}

impl fmt::Display for Area {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Area::I => "I",
            Area::Q => "Q",
            Area::M => "M",
            Area::L => "L",
            Area::Db => "DB",
            Area::Di => "DI",
            Area::Pi => "PI",
            Area::Pq => "PQ",
            Area::P => "P",
        })
    }
}

impl fmt::Display for TimerCounter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            TimerCounter::Timer => "T",
            TimerCounter::Counter => "C",
        })
    }
}

impl fmt::Display for Register {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Register::Stw => "STW",
            Register::Dbno => "DBNO",
            Register::Dino => "DINO",
            Register::Dblg => "DBLG",
            Register::Dilg => "DILG",
        })
    }
}

impl fmt::Display for Status {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Status::Os => "OS",
            Status::Ov => "OV",
            Status::Positive => ">0",
            Status::Negative => "<0",
            Status::Unordered => "UO",
            Status::NotZero => "<>0",
            Status::Zero => "==0",
            Status::NotNegative => ">=0",
            Status::NotPositive => "<=0",
            Status::Br => "BR",
        })
    }
}

impl fmt::Display for AddressRegister {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            AddressRegister::Ar1 => "AR1",
            AddressRegister::Ar2 => "AR2",
        })
    }
}

impl fmt::Display for BlockKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            BlockKind::Db => "DB",
            BlockKind::Di => "DI",
            BlockKind::Fc => "FC",
            BlockKind::Fb => "FB",
            BlockKind::Sfc => "SFC",
            BlockKind::Sfb => "SFB",
        })
    }
}

impl fmt::Display for IndirectTarget {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            IndirectTarget::Block(kind) => kind.fmt(f),
            IndirectTarget::Area(area, width) => f.write_str(&area_prefix(*area, *width)),
            IndirectTarget::TimerCounter(kind) => kind.fmt(f),
        }
    }
}

impl Constant {
    /// The constant's text; `source_reals` picks the literal of a source a
    /// build writes ([`source_real`]) instead of STEP 7's listing text.
    fn write_text(&self, out: &mut impl fmt::Write, source_reals: bool) -> fmt::Result {
        match self {
            Constant::Bool(true) => out.write_str("TRUE"),
            Constant::Bool(false) => out.write_str("FALSE"),
            Constant::Int(value) => write!(out, "{value}"),
            Constant::Dint(value) => write!(out, "L#{value}"),
            Constant::Byte(value) => write!(out, "B#16#{value:X}"),
            Constant::Word(value) => write!(out, "W#16#{value:X}"),
            Constant::Dword(value) => write!(out, "DW#16#{value:X}"),
            Constant::Binary(value) => write!(out, "2#{value:b}"),
            Constant::Bytes2([a, b]) => write!(out, "B#({a}, {b})"),
            Constant::Bytes4([a, b, c, d]) => write!(out, "B#({a}, {b}, {c}, {d})"),
            Constant::Char(bytes) => {
                out.write_str("'")?;
                for byte in bytes.iter().skip_while(|byte| **byte == 0) {
                    out.write_str(&step7_char(*byte))?;
                }
                out.write_str("'")
            }
            Constant::Counter(value) => write!(out, "C#{value}"),
            Constant::S5Time(word) => write!(out, "S5T#{}", duration_units(s5time_millis(*word))),
            Constant::Time(millis) => out.write_str(&format_time(*millis)),
            Constant::Date(days) => out.write_str(&format_date(*days)),
            Constant::TimeOfDay(millis) => out.write_str(&format_tod(*millis)),
            Constant::Real(bits) => {
                let value = f32::from_bits(*bits);
                let text = match source_reals {
                    true => source_real(value).unwrap_or_else(|| real_constant(value)),
                    false => real_constant(value),
                };
                out.write_str(&text)
            }
            // Never shown: a frame that is not folded turns them into
            // `Unknown` (`frames::fc`).
            Constant::AnyHead(ty) => write!(out, "W#16#10{ty:02X}"),
            Constant::FramePointer(pointer) => write!(out, "DW#16#{:08X}", pointer.raw()),
        }
    }
}

impl fmt::Display for Constant {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.write_text(f, false)
    }
}

/// Area and width as one prefix: `LW`, `DBX`, `DIB`. A bit in I, Q, M or L
/// has no width letter (`I [AR1,P#0.1]`), a bit in a data block does
/// (`DBX [AR1,P#0.1]`).
fn area_prefix(area: Area, width: Width) -> String {
    match (area, width) {
        (Area::I | Area::Q | Area::M | Area::L | Area::P, Width::Bit) => area.to_string(),
        _ => format!("{area}{width}"),
    }
}

/// Whether a DB member path starts with a name STEP 7 would read as an
/// address, which it prints with a `#`: an address mnemonic of a bit, byte,
/// word or double word of I/Q/M/L, a timer or counter, or a byte, word or
/// double word of DB or DI, with or without digits (`DB1.#a`, `DB872.#m1`,
/// `DB880.#MW`, `DB860.#dbw`). A bit of DB or DI (`dbx1`), a peripheral
/// address (`pew`), a register (`dbno`, `ar1`) and a component below the
/// first (`DB891.s.m` compiles as written) stay as they are (oracle runs
/// cat_esc1 and cat_esc2, FC 801-893 without `#` and FC 901-993 with it).
pub(crate) fn reads_as_address(path: &str) -> bool {
    const ADDRESSES: [&str; 33] = [
        "a", "ab", "aw", "ad", "e", "eb", "ew", "ed", "i", "ib", "iw", "id", "q", "qb", "qw", "qd",
        "m", "mb", "mw", "md", "l", "lb", "lw", "ld", "t", "z", "c", "dbb", "dbw", "dbd", "dib",
        "diw", "did",
    ];
    let first = path.split(['.', '[']).next().unwrap_or_default();
    let name = first.trim_end_matches(|c: char| c.is_ascii_digit());
    ADDRESSES
        .iter()
        .any(|address| address.eq_ignore_ascii_case(name))
}

/// The space between an address prefix and its offset. STEP 7 drops it when
/// a three-letter prefix meets a five-digit offset (`DBW10000`, `DIX65535.0`,
/// `PIW10000`, also after `DB7.`) and keeps it for shorter prefixes
/// (`MW 10000`); oracle texts and the corpus show no other form.
pub(crate) fn address_gap(prefix: &str, offset: impl Into<u32>) -> &'static str {
    let offset = offset.into();
    if prefix.len() >= 3 && offset >= 10_000 {
        ""
    } else {
        " "
    }
}

impl Operand {
    /// The operand's text; `source_reals` reaches a REAL constant nested
    /// anywhere in it and picks the literal of a source a build writes.
    pub(crate) fn write_text(&self, out: &mut impl fmt::Write, source_reals: bool) -> fmt::Result {
        match self {
            // Unnamed leftovers of the names pass print their raw address,
            // so a missed one is visible.
            Operand::Local { width, offset, .. } => Operand::Cell {
                area: Area::L,
                width: *width,
                offset: *offset,
            }
            .write_text(out, source_reals),
            Operand::LocalName { offset } => write!(out, "L {offset}.0"),
            Operand::Parameter(ParameterRef::FcSlot { slot, section }) => {
                let pointer = if *section == ParameterSection::BlockDbNumber {
                    "P#"
                } else {
                    ""
                };
                write!(out, "{pointer}#{}{slot}", section.prefix())
            }
            Operand::Parameter(ParameterRef::CallFormal { index }) => write!(out, "#IN{index}"),
            Operand::Bit { area, byte, bit } => {
                let prefix = area_prefix(*area, Width::Bit);
                write!(out, "{prefix}{}{byte}.{bit}", address_gap(&prefix, *byte))
            }
            Operand::Qualified { db, inner } => {
                write!(out, "DB{db}.")?;
                inner.write_text(out, source_reals)
            }
            Operand::Block { kind, number } => write!(out, "{kind} {number}"),
            Operand::Cell {
                area,
                width,
                offset,
            } => {
                let prefix = area_prefix(*area, *width);
                write!(out, "{prefix}{}{offset}", address_gap(&prefix, *offset))
            }
            Operand::RegisterIndirect {
                area,
                width,
                register,
                byte,
                bit,
            } => fmt_register_indirect(out, *area, *width, *register, *byte, *bit),
            Operand::MemoryIndirect { target, via } => {
                write!(out, "{target} [")?;
                via.write_text(out, source_reals)?;
                out.write_str("]")
            }
            // STEP 7 prints `FB D9` of a BLOCK_DB formal as `OPN #dbp`, no DI
            // (oracle lift92 unlinked, FC 2964); the lifter still sees the DI.
            Operand::InRegister { inner, .. }
                if matches!(
                    **inner,
                    Operand::Parameter(_) | Operand::Symbol(_) | Operand::PointerTo(_)
                ) =>
            {
                inner.write_text(out, source_reals)
            }
            Operand::InRegister { kind, inner } => {
                write!(out, "{kind} ")?;
                inner.write_text(out, source_reals)
            }
            Operand::Pointer { area, byte, bit } => match area {
                None => write!(out, "P#{byte}.{bit}"),
                Some(area) => {
                    let prefix = area_prefix(*area, Width::Bit);
                    write!(out, "P#{prefix}{}{byte}.{bit}", address_gap(&prefix, *byte))
                }
            },
            Operand::TimerCounter { kind, number } => write!(out, "{kind} {number}"),
            Operand::AddressRegister(register) => write!(out, "{register}"),
            Operand::Register(register) => write!(out, "{register}"),
            Operand::Status(status) => write!(out, "{status}"),
            Operand::Symbol(name) => write!(out, "#{name}"),
            Operand::Composite { root, suffix } => write!(out, "#{root}{suffix}"),
            Operand::DbMember { db, path, .. } => {
                let escape = if reads_as_address(path) { "#" } else { "" };
                write!(out, "DB{db}.{escape}{path}")
            }
            Operand::DbPath { address, .. } => address.operand().write_text(out, source_reals),
            Operand::PointerTo(inner) => {
                out.write_str("P#")?;
                inner.write_text(out, source_reals)
            }
            Operand::Any { pointer, ty, count } => {
                pointer.write_text(out, source_reals)?;
                write!(out, " {} {count}", ty.ssb_name())
            }
            Operand::Const(constant) => constant.write_text(out, source_reals),
            Operand::Jump(jump) => write!(out, "{jump}"),
        }
    }
}

impl fmt::Display for Operand {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.write_text(f, false)
    }
}

fn fmt_register_indirect(
    out: &mut impl fmt::Write,
    area: Option<Area>,
    width: Width,
    register: AddressRegister,
    byte: u16,
    bit: u8,
) -> fmt::Result {
    match (area, width) {
        (Some(area), _) => write!(out, "{} ", area_prefix(area, width))?,
        (None, Width::Bit) => {}
        (None, _) => write!(out, "{width} ")?,
    }
    write!(out, "[{register},P#{byte}.{bit}]")
}

impl fmt::Display for Jump {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            // The encoded word as STEP 7 shows an unresolved distance:
            // unsigned, so a backward jump of one word reads `+65535`.
            Jump::Relative { words } => write!(f, "+{}", *words as u16),
            Jump::Label(label) => label.fmt(f),
        }
    }
}

impl fmt::Display for CallTarget {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CallTarget::Block { kind, number } => write!(f, "{kind} {number}"),
            CallTarget::Instance { kind, number, db } => write!(f, "{kind} {number} , DB {db}"),
            CallTarget::Formal { kind, number, name } => {
                write!(f, "{kind} {number} , #{name}")
            }
            CallTarget::Local(name) => write!(f, "#{name}"),
        }
    }
}

impl fmt::Display for Argument {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} := {}", self.formal, self.actual)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn displays_enums() {
        let areas = [
            (Area::I, "I"),
            (Area::Q, "Q"),
            (Area::M, "M"),
            (Area::L, "L"),
            (Area::Db, "DB"),
            (Area::Di, "DI"),
        ];
        for (area, text) in areas {
            assert_eq!(area.to_string(), text);
        }
        let widths = [
            (Width::Bit, "X"),
            (Width::Byte, "B"),
            (Width::Word, "W"),
            (Width::Dword, "D"),
        ];
        for (width, text) in widths {
            assert_eq!(width.to_string(), text);
        }
        assert_eq!(AddressRegister::Ar1.to_string(), "AR1");
        assert_eq!(AddressRegister::Ar2.to_string(), "AR2");
        let kinds = [
            (BlockKind::Db, "DB"),
            (BlockKind::Fc, "FC"),
            (BlockKind::Fb, "FB"),
            (BlockKind::Sfc, "SFC"),
            (BlockKind::Sfb, "SFB"),
        ];
        for (kind, text) in kinds {
            assert_eq!(kind.to_string(), text);
        }
        assert_eq!(IndirectTarget::Block(BlockKind::Db).to_string(), "DB");
        assert_eq!(Constant::Int(-5).to_string(), "-5");
    }

    #[test]
    fn displays_operands() {
        let local_word = Operand::Cell {
            area: Area::L,
            width: Width::Word,
            offset: 4,
        };
        let indirect = |area, width, register, byte, bit| Operand::RegisterIndirect {
            area,
            width,
            register,
            byte,
            bit,
        };
        let cases = [
            (local_word.clone(), "LW 4"),
            (
                Operand::Cell {
                    area: Area::L,
                    width: Width::Dword,
                    offset: 12,
                },
                "LD 12",
            ),
            (
                indirect(None, Width::Bit, AddressRegister::Ar1, 0, 3),
                "[AR1,P#0.3]",
            ),
            (
                indirect(None, Width::Word, AddressRegister::Ar1, 0, 0),
                "W [AR1,P#0.0]",
            ),
            (
                indirect(Some(Area::Db), Width::Bit, AddressRegister::Ar2, 1, 3),
                "DBX [AR2,P#1.3]",
            ),
            (
                indirect(Some(Area::Di), Width::Byte, AddressRegister::Ar1, 2, 0),
                "DIB [AR1,P#2.0]",
            ),
            (
                indirect(Some(Area::I), Width::Bit, AddressRegister::Ar1, 0, 1),
                "I [AR1,P#0.1]",
            ),
            (
                indirect(Some(Area::L), Width::Dword, AddressRegister::Ar2, 8, 0),
                "LD [AR2,P#8.0]",
            ),
            (
                Operand::MemoryIndirect {
                    target: IndirectTarget::Block(BlockKind::Db),
                    via: Box::new(local_word),
                },
                "DB [LW 4]",
            ),
            (Operand::Symbol("TEMP3".into()), "#TEMP3"),
            (
                Operand::PointerTo(Box::new(Operand::Symbol("IN0".into()))),
                "P##IN0",
            ),
            (Operand::Const(Constant::Int(5)), "5"),
            (Operand::Jump(Jump::Relative { words: 3 }), "+3"),
            (Operand::Jump(Jump::Relative { words: -1 }), "+65535"),
            (
                Operand::Jump(Jump::Label(Label::Stored("M001".into()))),
                "M001",
            ),
            // Three-letter prefix and five-digit offset: no space.
            (
                Operand::Cell {
                    area: Area::Db,
                    width: Width::Word,
                    offset: 10_000,
                },
                "DBW10000",
            ),
            (
                Operand::Cell {
                    area: Area::Db,
                    width: Width::Word,
                    offset: 9_999,
                },
                "DBW 9999",
            ),
            (
                Operand::Cell {
                    area: Area::M,
                    width: Width::Word,
                    offset: 10_000,
                },
                "MW 10000",
            ),
            (
                Operand::Bit {
                    area: Area::Db,
                    byte: 65_535,
                    bit: 7,
                },
                "DBX65535.7",
            ),
            (
                Operand::Bit {
                    area: Area::Di,
                    byte: 200,
                    bit: 0,
                },
                "DIX 200.0",
            ),
            (
                Operand::Qualified {
                    db: 7,
                    inner: Box::new(Operand::Cell {
                        area: Area::Db,
                        width: Width::Word,
                        offset: 32_767,
                    }),
                },
                "DB7.DBW32767",
            ),
        ];
        for (operand, text) in cases {
            assert_eq!(operand.to_string(), text, "{operand:?}");
        }
    }

    #[test]
    fn displays_calls() {
        let argument = |formal: &str, actual: Operand| Argument {
            formal: formal.into(),
            actual,
        };
        let cases = [
            (
                Call {
                    target: CallTarget::Block {
                        kind: BlockKind::Fc,
                        number: 3,
                    },
                    args: vec![],
                    form: CallForm::Bare,
                },
                "FC 3",
            ),
            (
                Call {
                    target: CallTarget::Block {
                        kind: BlockKind::Sfc,
                        number: 46,
                    },
                    args: vec![],
                    form: CallForm::Terminated,
                },
                "SFC 46 ;",
            ),
            (
                Call {
                    target: CallTarget::Block {
                        kind: BlockKind::Sfc,
                        number: 20,
                    },
                    args: vec![
                        argument(
                            "SRCBLK",
                            Operand::Any {
                                pointer: Box::new(Operand::Pointer {
                                    area: Some(Area::M),
                                    byte: 0,
                                    bit: 0,
                                }),
                                ty: DataType::Byte,
                                count: 4,
                            },
                        ),
                        argument(
                            "RET_VAL",
                            Operand::Cell {
                                area: Area::M,
                                width: Width::Word,
                                offset: 4,
                            },
                        ),
                    ],
                    form: CallForm::Parameters,
                },
                "SFC   20 (\nSRCBLK := P#M 0.0 BYTE 4,\nRET_VAL := MW 4)",
            ),
            (
                Call {
                    target: CallTarget::Instance {
                        kind: BlockKind::Fb,
                        number: 5,
                        db: 7,
                    },
                    args: vec![],
                    form: CallForm::Bare,
                },
                "FB 5 , DB 7",
            ),
            (
                Call {
                    target: CallTarget::Local("STAT0".into()),
                    args: vec![argument("IN0", Operand::Const(Constant::Int(1)))],
                    form: CallForm::Parameters,
                },
                "#STAT0 (\nIN0 := 1)",
            ),
            (
                Call {
                    target: CallTarget::Block {
                        kind: BlockKind::Fc,
                        number: 9,
                    },
                    args: vec![],
                    form: CallForm::Parameters,
                },
                "FC 9 (\n)",
            ),
        ];
        for (call, text) in cases {
            assert_eq!(call.to_string(), text);
        }
    }

    #[test]
    fn renders_instruction_text() {
        let mut jump = Instr::op(
            0,
            vec![0x70, 0x0b, 0, 2],
            mn!("JU"),
            Some(Operand::Jump(Jump::Label(Label::Stored("M001".into())))),
        );
        assert_eq!(jump.text(), "JU M001");
        jump.label = Some("M002".into());
        assert_eq!(jump.text(), "M002: JU M001");
        assert_eq!(jump.mnemonic_text(), "JU");
        assert_eq!(jump.operand_text().as_deref(), Some("M001"));
        jump.label = Labels::joined(Some("M003".into()), jump.label.take());
        assert_eq!(jump.text(), "M003: M002: JU M001");
        assert_eq!(Labels::joined(None, jump.label.clone()), jump.label);
        assert_eq!(Labels::joined(jump.label.clone(), None), jump.label);

        let mut unknown = Instr {
            offset: 4,
            bytes: vec![0xab, 0xcd],
            label: None,
            kind: InstrKind::Unknown,
        };
        assert!(unknown.is_unknown());
        assert_eq!(unknown.text(), "Unknown{[AB, CD]}");
        unknown.label = Some("M001".into());
        assert_eq!(unknown.text(), "M001: Unknown Unknown{[AB, CD]}");
        assert_eq!(unknown.mnemonic_text(), "Unknown");

        let call = Instr::call(
            8,
            vec![0x10, 0x01],
            Call {
                target: CallTarget::Block {
                    kind: BlockKind::Fc,
                    number: 1,
                },
                args: vec![],
                form: CallForm::Bare,
            },
        );
        assert_eq!(call.text(), "CALL FC 1");
        assert_eq!(call.mnemonic_text(), "CALL");
        assert!(!call.is_unknown());
        assert_eq!(
            Instr::op(0, vec![0x68, 0x1d], mn!("SET"), None).text(),
            "SET"
        );
    }

    /// Oracle runs cat_esc1 and cat_esc2: one DB per member name, called as
    /// `x := DBn.name` and `x := DBn.#name`.
    #[test]
    fn db_member_names_that_read_as_addresses_take_a_hash() {
        let rows = [
            ("a", "DB1.#a"),
            ("mw1", "DB1.#mw1"),
            ("MW", "DB1.#MW"),
            ("Mw", "DB1.#Mw"),
            ("t1", "DB1.#t1"),
            ("z1", "DB1.#z1"),
            ("dbb1", "DB1.#dbb1"),
            ("dbw", "DB1.#dbw"),
            ("did", "DB1.#did"),
            ("ab1.p", "DB1.#ab1.p"),
            ("dbx1", "DB1.dbx1"),
            ("dix", "DB1.dix"),
            ("x", "DB1.x"),
            ("pew", "DB1.pew"),
            ("dbno", "DB1.dbno"),
            ("ar1", "DB1.ar1"),
            ("sta", "DB1.sta"),
            ("g", "DB1.g"),
            ("s.m", "DB1.s.m"),
            ("arr[2]", "DB1.arr[2]"),
        ];
        for (path, text) in rows {
            let member = Operand::DbMember {
                db: 1,
                path: path.into(),
                bit_address: 0,
            };
            assert_eq!(member.to_string(), text, "{path}");
        }
    }
}
