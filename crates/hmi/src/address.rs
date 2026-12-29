//! Typed S7 addresses and data types: an area (DB with its number, M, I, Q,
//! PI, PQ, T, C or an unknown code), byte, bit, width in bits and element
//! count, and the data type of a datalink or an internal HMI tag. Display
//! prints the reference parser's text; unknown codes stay `Unknown`.

use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Area {
    DataBlock(u16),
    Timer,
    Memory,
    Counter,
    Input,
    Output,
    PeripheralInput,
    PeripheralOutput,
    Unknown(u16),
}

impl Area {
    /// Only the codes met in the 13 checked panels are named: 0 DB, 2 M,
    /// 4 I, 5 Q. Every other code stays `Unknown(code)`.
    pub fn from_code(code: u16, db_number: u16) -> Self {
        match code {
            0x00 => Self::DataBlock(db_number),
            0x02 => Self::Memory,
            0x04 => Self::Input,
            0x05 => Self::Output,
            other => Self::Unknown(other),
        }
    }

    fn prefix(&self) -> String {
        match self {
            Self::DataBlock(n) => format!("DB{n}"),
            Self::Timer => "T".into(),
            Self::Memory => "M".into(),
            Self::Counter => "C".into(),
            Self::Input => "I".into(),
            Self::Output => "Q".into(),
            Self::PeripheralInput => "PI".into(),
            Self::PeripheralOutput => "PQ".into(),
            Self::Unknown(code) => format!("Unknown(0x{code:02x})"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Address {
    pub area: Area,
    pub byte: u16,
    pub bit: u16,
    pub width_bits: u16,
    pub elements: u16,
    /// The datalink's sub_type byte: 0x07 forces bit addressing and 0x0e
    /// forces a byte address in the reference parser's display.
    pub sub_type: u8,
}

impl fmt::Display for Address {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match &self.area {
            Area::DataBlock(n) => {
                if self.sub_type == 0x07 || self.width_bits == 1 {
                    format!("DB{n}.DBX{}.{}", self.byte, self.bit)
                } else if self.sub_type == 0x0e || self.width_bits == 8 {
                    format!("DB{n}.DBB{}", self.byte)
                } else if self.width_bits == 16 {
                    format!("DB{n}.DBW{}", self.byte)
                } else if self.width_bits == 32 {
                    format!("DB{n}.DBD{}", self.byte)
                } else {
                    format!("DB{n}.DBB{}({}b)", self.byte, self.width_bits)
                }
            }
            Area::Memory
            | Area::Input
            | Area::Output
            | Area::PeripheralInput
            | Area::PeripheralOutput => {
                let pfx = self.area.prefix();
                match self.width_bits {
                    1 => format!("{pfx} {}.{}", self.byte, self.bit),
                    8 => format!("{pfx}B {}", self.byte),
                    16 => format!("{pfx}W {}", self.byte),
                    32 => format!("{pfx}D {}", self.byte),
                    _ => format!("{pfx} {}.{}", self.byte, self.bit),
                }
            }
            other => format!("{} {}.{}", other.prefix(), self.byte, self.bit),
        };
        write!(f, "{text}")?;
        if self.elements > 1 {
            write!(f, " [{}]", self.elements)?;
        }
        Ok(())
    }
}

/// The address of a tag: a PLC operand or the HMI's own internal memory.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum TagAddress {
    Plc(Address),
    Internal,
}

impl fmt::Display for TagAddress {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Plc(address) => write!(f, "{address}"),
            Self::Internal => write!(f, "<Internal HMI>"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum DataType {
    Bool,
    Byte,
    CharSInt,
    Int,
    Word,
    WordInt,
    DInt,
    DWord,
    Real,
    S5Time,
    StringChar {
        bytes: u16,
    },
    /// 64-bit date/time: sub_type 0x0d, vt_type 0x07, 64 bits, used at an
    /// 8-byte S7 DATE_AND_TIME address in the checked panels.
    DateTime,
    Unknown {
        sub_type: u8,
        vt_type: u16,
    },
}

impl DataType {
    pub fn from_fields(sub_type: u8, vt_type: u16, bit_len: u16) -> Self {
        match sub_type {
            0x07 => Self::Bool,
            0x01 if vt_type == 0x11 => Self::Byte,
            0x01 if vt_type == 0x10 => Self::CharSInt,
            0x02 if vt_type == 0x02 => Self::Int,
            0x03 if vt_type == 0x12 => Self::Word,
            0x03 if vt_type == 0x02 => Self::WordInt,
            0x04 if vt_type == 0x03 => Self::DInt,
            0x05 if vt_type == 0x13 => Self::DWord,
            0x06 if vt_type == 0x04 => Self::Real,
            0x08 if vt_type == 0x08 && bit_len >= 8 && bit_len.is_multiple_of(8) => {
                Self::StringChar { bytes: bit_len / 8 }
            }
            0x09 => Self::S5Time,
            0x0d if vt_type == 0x07 && bit_len == 64 => Self::DateTime,
            0x0e if vt_type == 0x08 && bit_len >= 8 && bit_len.is_multiple_of(8) => {
                Self::StringChar { bytes: bit_len / 8 }
            }
            _ => Self::Unknown { sub_type, vt_type },
        }
    }
}

impl fmt::Display for DataType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Bool => write!(f, "Bool"),
            Self::Byte => write!(f, "Byte"),
            Self::CharSInt => write!(f, "Char/SInt"),
            Self::Int => write!(f, "Int"),
            Self::Word => write!(f, "Word"),
            Self::WordInt => write!(f, "Word/Int"),
            Self::DInt => write!(f, "DInt"),
            Self::DWord => write!(f, "DWord"),
            Self::Real => write!(f, "Real"),
            Self::S5Time => write!(f, "S5Time"),
            Self::StringChar { bytes } => write!(f, "StringChar[{bytes}]"),
            Self::DateTime => write!(f, "DateTime"),
            Self::Unknown { sub_type, vt_type } => {
                write!(f, "Unknown(sub=0x{sub_type:02x}/vt=0x{vt_type:02x})")
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum InternalType {
    Int,
    DInt,
    Real,
    String,
    Bool,
    SIntChar,
    Byte,
    Word,
    DWord,
    Unknown(u16),
}

impl InternalType {
    pub fn from_vt(vt: u16) -> Self {
        match vt {
            0x02 => Self::Int,
            0x03 => Self::DInt,
            0x04 => Self::Real,
            0x08 => Self::String,
            0x0b => Self::Bool,
            0x10 => Self::SIntChar,
            0x11 => Self::Byte,
            0x12 => Self::Word,
            0x13 => Self::DWord,
            other => Self::Unknown(other),
        }
    }
}

impl fmt::Display for InternalType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Int => write!(f, "Int"),
            Self::DInt => write!(f, "DInt"),
            Self::Real => write!(f, "Real"),
            Self::String => write!(f, "String"),
            Self::Bool => write!(f, "Bool"),
            Self::SIntChar => write!(f, "SInt/Char"),
            Self::Byte => write!(f, "Byte"),
            Self::Word => write!(f, "Word"),
            Self::DWord => write!(f, "DWord"),
            Self::Unknown(code) => write!(f, "Internal(0x{code:02x})"),
        }
    }
}

/// The type text of a tag: a datalink's PLC type or the internal HMI type.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum TagType {
    Plc(DataType),
    Internal(InternalType),
}

impl fmt::Display for TagType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Plc(data_type) => write!(f, "{data_type}"),
            Self::Internal(internal) => write!(f, "{internal}"),
        }
    }
}
