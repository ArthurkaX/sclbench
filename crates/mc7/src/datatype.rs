//! The elementary codes of a declaration (data type, section, load width),
//! below both the instructions and the block interfaces that use them.

use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Width {
    Bit,
    Byte,
    Word,
    Dword,
}

impl fmt::Display for Width {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Width::Bit => "X",
            Width::Byte => "B",
            Width::Word => "W",
            Width::Dword => "D",
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DataType {
    Bool,
    Byte,
    Char,
    Word,
    Int,
    DWord,
    DInt,
    Real,
    Date,
    /// 10: STEP 7 declares it TIME_OF_DAY (oracle round7a, FC1075 `IN0`);
    /// code 13 is unused.
    TimeOfDay,
    Time,
    S5Time,
    DateAndTime,
    Array,
    Struct,
    /// 0x13: Berger fig. 25.1 lists it as STRING; DB layout reads a capacity byte for it.
    String,
    InOutPointer,
    Marker,
    FbInstance,
    PointerStruct,
    /// 0x14 and the parameter types after it: the codes of FB 630's own
    /// declarations (oracle run cat_call2), the same as an ANY pointer's.
    Pointer,
    Any,
    BlockFb,
    BlockFc,
    BlockDb,
    BlockSdb,
    Counter,
    Timer,
    Other(u8),
}

impl DataType {
    pub const fn from_code(value: u8) -> Self {
        match value {
            1 => Self::Bool,
            2 => Self::Byte,
            3 => Self::Char,
            4 => Self::Word,
            5 => Self::Int,
            6 => Self::DWord,
            7 => Self::DInt,
            8 => Self::Real,
            9 => Self::Date,
            10 => Self::TimeOfDay,
            11 => Self::Time,
            12 => Self::S5Time,
            14 => Self::DateAndTime,
            0x10 => Self::Array,
            0x11 => Self::Struct,
            0x13 => Self::String,
            0x14 => Self::Pointer,
            0x15 => Self::PointerStruct,
            0x16 => Self::Any,
            0x17 => Self::BlockFb,
            0x18 => Self::BlockFc,
            0x19 => Self::BlockDb,
            0x1a => Self::BlockSdb,
            0x1c => Self::Counter,
            0x1d => Self::Timer,
            0x1b => Self::FbInstance,
            0xfc => Self::InOutPointer,
            0xfe => Self::Marker,
            v => Self::Other(v),
        }
    }
    pub const fn code(self) -> u8 {
        match self {
            Self::Bool => 1,
            Self::Byte => 2,
            Self::Char => 3,
            Self::Word => 4,
            Self::Int => 5,
            Self::DWord => 6,
            Self::DInt => 7,
            Self::Real => 8,
            Self::Date => 9,
            Self::TimeOfDay => 10,
            Self::Time => 11,
            Self::S5Time => 12,
            Self::DateAndTime => 14,
            Self::Array => 0x10,
            Self::Struct => 0x11,
            Self::String => 0x13,
            Self::Pointer => 0x14,
            Self::PointerStruct => 0x15,
            Self::Any => 0x16,
            Self::BlockFb => 0x17,
            Self::BlockFc => 0x18,
            Self::BlockDb => 0x19,
            Self::BlockSdb => 0x1a,
            Self::Counter => 0x1c,
            Self::Timer => 0x1d,
            Self::FbInstance => 0x1b,
            Self::InOutPointer => 0xfc,
            Self::Marker => 0xfe,
            Self::Other(n) => n,
        }
    }
    pub(crate) const fn ssb_name(self) -> &'static str {
        match self {
            Self::Bool => "BOOL",
            Self::Byte => "BYTE",
            Self::Char => "CHAR",
            Self::Word => "WORD",
            Self::Int => "INT",
            Self::DWord => "DWORD",
            Self::DInt => "DINT",
            Self::Real => "REAL",
            Self::Date => "DATE",
            Self::TimeOfDay => "TIME_OF_DAY",
            Self::Time => "TIME",
            Self::S5Time => "S5TIME",
            Self::DateAndTime => "DATE_AND_TIME",
            Self::Any => "ANY",
            _ => "BYTE",
        }
    }
    pub const fn declaration_name(self) -> &'static str {
        match self {
            Self::PointerStruct | Self::Pointer => "POINTER",
            Self::BlockFb => "BLOCK_FB",
            Self::BlockFc => "BLOCK_FC",
            Self::BlockDb => "BLOCK_DB",
            Self::BlockSdb => "BLOCK_SDB",
            Self::Counter => "COUNTER",
            Self::Timer => "TIMER",
            _ => self.ssb_name(),
        }
    }
    /// A type no single load covers, held as a block of bytes: an ARRAY, a
    /// STRUCT, a STRING, a DATE_AND_TIME, a UDT.
    pub(crate) const fn is_composite(self) -> bool {
        matches!(
            self,
            Self::Array | Self::Struct | Self::String | Self::DateAndTime | Self::Other(_)
        )
    }
    /// The width an elementary value is loaded with (`L LB`/`LW`/`LD`);
    /// `None` for BOOL and the types no single load covers.
    pub const fn load_width(self) -> Option<Width> {
        Some(match self {
            Self::Byte | Self::Char => Width::Byte,
            Self::Word | Self::Int | Self::Date | Self::S5Time => Width::Word,
            Self::DWord | Self::DInt | Self::Real | Self::TimeOfDay | Self::Time => Width::Dword,
            _ => return None,
        })
    }
    /// Bytes a scalar value takes in a DB image. `None` for BOOL, which packs
    /// into bits, and STRING, whose width is its declared capacity: the DB
    /// layout gives both their own shape.
    pub(crate) const fn db_width(self) -> Option<usize> {
        Some(match self {
            Self::Bool | Self::String => return None,
            Self::Byte
            | Self::Char
            | Self::PointerStruct
            | Self::Other(_)
            | Self::Array
            | Self::Struct
            | Self::InOutPointer
            | Self::Marker
            | Self::FbInstance => 1,
            Self::Word
            | Self::Int
            | Self::Date
            | Self::S5Time
            | Self::BlockFb
            | Self::BlockFc
            | Self::BlockDb
            | Self::BlockSdb
            | Self::Counter
            | Self::Timer => 2,
            Self::Pointer => 6,
            Self::DWord | Self::DInt | Self::Real | Self::TimeOfDay | Self::Time => 4,
            Self::DateAndTime => 8,
            Self::Any => 10,
        })
    }
    pub(crate) const fn size_and_alignment(self) -> SizeAlignment {
        match self {
            Self::Byte | Self::Char | Self::Bool => SizeAlignment {
                size: 1,
                alignment: 1,
            },
            Self::Other(_) => SizeAlignment {
                size: 1,
                alignment: 1,
            },
            // S5TIME is a word (oracle run cat_call2: `t_s5` at L 18, `t_tm` at L 20).
            Self::Word
            | Self::Int
            | Self::Date
            | Self::S5Time
            | Self::BlockFb
            | Self::BlockFc
            | Self::BlockDb
            | Self::BlockSdb
            | Self::Counter
            | Self::Timer => SizeAlignment {
                size: 2,
                alignment: 2,
            },
            Self::DWord | Self::DInt | Self::Real | Self::TimeOfDay | Self::Time => SizeAlignment {
                size: 4,
                alignment: 2,
            },
            Self::DateAndTime => SizeAlignment {
                size: 8,
                alignment: 2,
            },
            Self::PointerStruct | Self::Pointer => SizeAlignment {
                size: 6,
                alignment: 2,
            },
            Self::Any => SizeAlignment {
                size: 10,
                alignment: 2,
            },
            Self::Array | Self::Struct | Self::String => SizeAlignment {
                size: 1,
                alignment: 1,
            },
            Self::InOutPointer | Self::Marker | Self::FbInstance => SizeAlignment {
                size: 1,
                alignment: 1,
            },
        }
    }
}

pub(crate) fn fits_width(ty: DataType, width: Width) -> bool {
    match width {
        Width::Bit => ty == DataType::Bool,
        // A BLOCK_DB member of an FB read or written as a word stays raw,
        // `L DIW [AR2,P#0.0]`, also inside a multi-instance (oracle lift92
        // unlinked, FB 2941, 2966, 2968).
        Width::Word if ty == DataType::BlockDb => false,
        width => ty.load_width() == Some(width),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SizeAlignment {
    pub size: u16,
    pub alignment: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    In,
    Out,
    InOut,
    Stat,
    Temp,
    Return,
    Other(u8),
}

impl Section {
    pub const fn from_code(n: u8) -> Self {
        match n {
            1 => Self::In,
            2 => Self::Out,
            3 => Self::InOut,
            4 => Self::Stat,
            5 => Self::Temp,
            6 => Self::Return,
            v => Self::Other(v),
        }
    }
    /// A parameter of the block: an FC's return value takes a parameter
    /// slot of its own in the order of the interface record, like the SFC
    /// signatures that list `RET_VAL` among the outputs.
    pub const fn is_formal(self) -> bool {
        matches!(self, Self::In | Self::Out | Self::InOut | Self::Return)
    }
    pub const fn code(self) -> u8 {
        match self {
            Self::In => 1,
            Self::Out => 2,
            Self::InOut => 3,
            Self::Stat => 4,
            Self::Temp => 5,
            Self::Return => 6,
            Self::Other(n) => n,
        }
    }
    pub const fn heading(self) -> Option<&'static str> {
        match self {
            Self::In => Some("VAR_INPUT"),
            Self::Out => Some("VAR_OUTPUT"),
            Self::InOut => Some("VAR_IN_OUT"),
            Self::Stat => Some("VAR"),
            Self::Temp => Some("VAR_TEMP"),
            _ => None,
        }
    }
    pub const fn positional_prefix(self) -> Option<&'static str> {
        match self {
            Self::In => Some("IN"),
            Self::Out => Some("OUT"),
            Self::InOut => Some("IO"),
            Self::Stat => Some("STAT"),
            Self::Temp => Some("TEMP"),
            _ => None,
        }
    }
    /// The name a declaration gets when no declaration text names it: the
    /// section prefix and its position, or `RET_VAL`, which STEP 7 prints
    /// for an FC's return value whatever the block.
    pub fn positional_name(self, ordinal: usize) -> Option<String> {
        match self {
            Self::Return => Some("RET_VAL".to_owned()),
            _ => Some(format!("{}{ordinal}", self.positional_prefix()?)),
        }
    }
}
