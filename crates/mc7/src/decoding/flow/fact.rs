//! One address register's value as far as the facts know it.

use crate::instr::*;
use std::fmt;

/// What a known register value is relative to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegisterBase {
    /// The value the register had when the block was entered (an FB's AR2:
    /// its instance's start in DI, the multi-instance offset included).
    Entry(AddressRegister),
    /// A pointer constant loaded by `LAR1`/`LAR2 P#..`, with its area.
    Pointer(Option<Area>),
    /// The area pointer the block's instance holds at this byte (the
    /// pointer of an IN_OUT STRUCT, ARRAY or STRING: its DB number at the
    /// formal's start, this double word two bytes after it), loaded with
    /// `L DID [AR2,P#byte.0]` while AR2 is at its entry value moved by whole
    /// bytes, and taken into AR1 by the `LAR1` right after it: the S7-SCL
    /// compiler reaches such a formal's members so (`L DIW [AR2,P#34.0]`,
    /// `OPN DB [LW 30]`, `L DID [AR2,P#36.0]`, `LAR1`, `T D [AR1,P#16.0]`,
    /// synthetic holdout D, FB205).
    InstancePointer(u16),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegisterFact {
    Unknown,
    /// `base` moved by `bits` (byte * 8 + bit).
    Known {
        base: RegisterBase,
        bits: u32,
    },
}

/// The 24-bit byte address and 3-bit bit number of an area pointer.
const POINTER_BITS: u32 = 0x7_ffff;
/// `+AR1`/`+AR2 P#..` adds at most P#4095.7; a larger word would be negative.
const LARGEST_ADDITION: u32 = 0x7fff;

impl RegisterFact {
    pub(super) fn join(self, other: RegisterFact) -> RegisterFact {
        if self == other {
            self
        } else {
            RegisterFact::Unknown
        }
    }

    pub(super) fn pointer(area: Option<Area>, byte: u32, bit: u8) -> RegisterFact {
        match byte.checked_mul(8).map(|bits| bits + u32::from(bit)) {
            Some(bits) if bits <= POINTER_BITS => RegisterFact::Known {
                base: RegisterBase::Pointer(area),
                bits,
            },
            _ => RegisterFact::Unknown,
        }
    }

    /// `+AR P#byte.bit`: only an area-internal pointer moves the register.
    pub(super) fn plus(self, operand: Option<&Operand>) -> RegisterFact {
        let (
            RegisterFact::Known { base, bits },
            Some(&Operand::Pointer {
                area: None,
                byte,
                bit,
            }),
        ) = (self, operand)
        else {
            return RegisterFact::Unknown;
        };
        let added = byte.saturating_mul(8).saturating_add(u32::from(bit));
        match bits.checked_add(added) {
            Some(bits) if added <= LARGEST_ADDITION && bits <= POINTER_BITS => {
                RegisterFact::Known { base, bits }
            }
            _ => RegisterFact::Unknown,
        }
    }

    pub(super) fn load(operand: Option<&Operand>) -> RegisterFact {
        match operand {
            Some(&Operand::Pointer { area, byte, bit }) => RegisterFact::pointer(area, byte, bit),
            _ => RegisterFact::Unknown,
        }
    }
}

impl fmt::Display for RegisterFact {
    /// `AR2+P#2.0` relative to the entry value, `P#DIX 1.0` for a pointer,
    /// `[DID 36]+P#4.0` past the pointer the instance holds at 36, `?` when
    /// unknown.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (base, bits) = match *self {
            RegisterFact::Unknown => return f.write_str("?"),
            RegisterFact::Known { base, bits } => (base, bits),
        };
        let pointer = |area| Operand::Pointer {
            area,
            byte: bits / 8,
            bit: (bits % 8) as u8,
        };
        match base {
            RegisterBase::Entry(register) => write!(f, "{register}+{}", pointer(None)),
            RegisterBase::Pointer(area) => write!(f, "{}", pointer(area)),
            RegisterBase::InstancePointer(byte) => write!(f, "[DID {byte}]+{}", pointer(None)),
        }
    }
}
