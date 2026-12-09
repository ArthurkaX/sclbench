//! The declared member a register-indirect access reaches, where the
//! address registers say where: for the listing's comments, never for the
//! instruction text, which stays as STEP 7 prints it (`L DIW [AR2,P#34.0]`,
//! `T D [AR1,P#16.0]`). The S7-SCL compiler reaches an FB's IN_OUT STRUCT
//! through the pointer its instance keeps, and the STL editor names none of
//! those accesses (synthetic holdout D, FB205).

use crate::{
    datatype::fits_width,
    flow::{RegisterBase, RegisterFact, RegisterState},
    instr::{AddressRegister, Area, Operand, Width},
    interface::{DataType, InstanceAccess, Interface, MemberSpace, Section},
};
use std::fmt;

/// What an access through an address register reaches.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reached {
    /// A declaration, member or element by the name STEP 7 gives it
    /// (`IO12.IO17`, `STAT26[3].STAT28`, `TEMP35`).
    Member(String),
    /// A part of the 6-byte pointer an FB's instance keeps for an IN_OUT
    /// STRUCT, ARRAY or STRING (oracle cat_call_io2, FB 1110): its DB number
    /// (a word at the formal's start) or its area pointer (the double word
    /// after it).
    Pointer { formal: String, part: PointerPart },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PointerPart {
    DbNumber,
    AreaPointer,
}

impl fmt::Display for Reached {
    /// `#IO12.IO17`; `DB number of #IO12`, `area pointer of #IO12`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Reached::Member(name) => write!(f, "#{name}"),
            Reached::Pointer { formal, part } => {
                let part = match part {
                    PointerPart::DbNumber => "DB number",
                    PointerPart::AreaPointer => "area pointer",
                };
                write!(f, "{part} of #{formal}")
            }
        }
    }
}

impl Interface {
    /// What `operand` reaches when it addresses through AR1 or AR2 and
    /// `registers` (the state before its instruction) say where:
    ///
    /// - an FB's AR2 at its entry value, moved by known bits: its own
    ///   instance (STEP 7's multi-instance convention), a DI access;
    /// - a pointer constant in the register (`LAR1 P#DIX 40.0`, as STEP 7
    ///   compiles `LAR1 P##x`): DI or L by the pointer's area, or by the
    ///   access's own area;
    /// - the area pointer of an IN_OUT composite the instance holds, taken
    ///   into AR1 (`L DID [AR2,P#36.0]`, `LAR1`): that formal's member, for
    ///   an access that takes the pointer's area (`D [AR1,P#16.0]`).
    ///
    /// `None` where the registers are not known, or where no declared
    /// member starts at that bit with a type the access width fits.
    pub fn reached(&self, operand: &Operand, registers: RegisterState) -> Option<Reached> {
        let &Operand::RegisterIndirect {
            area,
            width,
            register,
            byte,
            bit,
        } = operand
        else {
            return None;
        };
        let RegisterState::Reachable(registers) = registers else {
            return None;
        };
        let fact = match register {
            AddressRegister::Ar1 => registers.ar1,
            AddressRegister::Ar2 => registers.ar2,
        };
        let RegisterFact::Known { base, bits } = fact else {
            return None;
        };
        let at = bits.checked_add(u32::from(byte) * 8 + u32::from(bit))?;
        let (byte, bit) = (u16::try_from(at / 8).ok()?, (at % 8) as u8);
        match (base, area) {
            (RegisterBase::Entry(AddressRegister::Ar2), Some(Area::Di))
                if self.instance_access == Some(InstanceAccess::Ar2Relative) =>
            {
                self.instance_reached(width, byte, bit)
            }
            (RegisterBase::Pointer(Some(Area::Di)), None)
            | (RegisterBase::Pointer(_), Some(Area::Di))
                if self.instance_access.is_some() =>
            {
                self.instance_reached(width, byte, bit)
            }
            (RegisterBase::Pointer(Some(Area::L)), None)
            | (RegisterBase::Pointer(_), Some(Area::L)) => self
                .member_at(MemberSpace::Local, byte, bit, |member| {
                    fits_width(member.ty, width)
                })
                .map(Reached::Member),
            (RegisterBase::InstancePointer(pointer), None)
                if self.instance_access == Some(InstanceAccess::Ar2Relative) =>
            {
                let formal = self.in_out_pointer(pointer.checked_sub(2)?)?;
                self.pointee_member_at(formal, byte, bit, |member| fits_width(member.ty, width))
                    .map(Reached::Member)
            }
            _ => None,
        }
    }

    /// The instance member at `byte.bit` the width fits, or the part of an
    /// IN_OUT composite's pointer it reads whole. A BLOCK_DB formal read as
    /// a word is named too: the decoder leaves that access raw, as STEP 7
    /// does (oracle lift92, FB 2941).
    fn instance_reached(&self, width: Width, byte: u16, bit: u8) -> Option<Reached> {
        let fits = |member: &crate::interface::Temp<'_>| {
            fits_width(member.ty, width) || (member.ty == DataType::BlockDb && width == Width::Word)
        };
        if let Some(name) = self.member_at(MemberSpace::Instance, byte, bit, fits) {
            return Some(Reached::Member(name));
        }
        let (start, part) = match (width, bit) {
            (Width::Word, 0) => (byte, PointerPart::DbNumber),
            (Width::Dword, 0) => (byte.checked_sub(2)?, PointerPart::AreaPointer),
            _ => return None,
        };
        let formal = self.in_out_pointer(start)?;
        Some(Reached::Pointer {
            formal: formal.to_owned(),
            part,
        })
    }

    /// The IN_OUT STRUCT, ARRAY, STRING or DATE_AND_TIME whose pointer the
    /// instance keeps from `start` (`layout::add_formal_layout`).
    fn in_out_pointer(&self, start: u16) -> Option<&str> {
        let (_, range) = self
            .instance_ranges()
            .find(|(at, range)| *at == start && range.bit.is_none())?;
        self.declarations
            .iter()
            .any(|d| d.name == range.name && d.section == Section::InOut && d.ty.is_composite())
            .then_some(range.name.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Blocks, decode_code, test_support::hex};

    /// A synthetic FB in the record layout of holdout D's FB205: `IN0 :
    /// INT` at DI 0, `IO1 : STRUCT (REAL, DINT, INT)` whose pointer the
    /// instance keeps at 2 (DB number) and 4 (area pointer), `STAT5 :
    /// ARRAY [0..1] OF STRUCT (REAL, REAL)` at 8, `STAT8 : REAL` at 24 and
    /// `TEMP9 : REAL`, `TEMP10 : DINT` at L 0 and 4.
    const SSB: &str = "01 00 00 1f 00 00 00 05 01 11 03 03 08 03 07 03 05 03 \
                       10 04 01 00 00 01 00 11 04 02 08 04 08 04 08 04 08 05 07 05";

    fn fb() -> Interface {
        let mut iface = Interface::from_ssbpart(&hex(SSB));
        iface.instance_access = Some(InstanceAccess::Ar2Relative);
        iface
    }

    /// Each instruction's text and what it reaches, `-` for nothing.
    fn comments(code: &str, iface: &Interface) -> Vec<(String, String)> {
        let decoded = decode_code(&hex(code), iface, &Blocks::default(), None);
        decoded
            .instructions
            .iter()
            .map(|i| {
                let reached = i
                    .operand()
                    .zip(decoded.registers.before(i.offset))
                    .and_then(|(operand, registers)| iface.reached(operand, registers))
                    .map_or("-".to_owned(), |reached| reached.to_string());
                (i.text(), reached)
            })
            .collect()
    }

    /// The bytes S7-SCL writes for a member of an FB's IN_OUT STRUCT
    /// (holdout D, FB205: `be 5a 01 10 7e 66 00 1e 70 02 fb 68 00 1e be 5b
    /// 01 20 fe 04 70 02 fb 07 00 80`), here at the pointer of `IO1`.
    #[test]
    fn an_in_out_struct_member_is_reached_through_the_pointer_its_instance_keeps() {
        let rows: [(&str, &[(&str, &str)]); 4] = [
            (
                "be 5a 00 10 7e 66 00 1e 70 02 fb 68 00 1e be 5b 00 20 fe 04 70 02 fb 07 00 20",
                &[
                    ("L DIW [AR2,P#2.0]", "DB number of #IO1"),
                    ("T LW 30", "-"),
                    ("TAK", "-"),
                    ("OPN DB [LW 30]", "-"),
                    ("L DID [AR2,P#4.0]", "area pointer of #IO1"),
                    ("LAR1", "-"),
                    ("TAK", "-"),
                    ("T D [AR1,P#4.0]", "#IO1.IO3"),
                ],
            ),
            // the first member at P#0.0; a width no member there has
            (
                "be 5b 00 20 fe 04 fb 06 00 00 fb 06 00 40",
                &[
                    ("L DID [AR2,P#4.0]", "area pointer of #IO1"),
                    ("LAR1", "-"),
                    ("T W [AR1,P#0.0]", "-"),
                    ("T W [AR1,P#8.0]", "#IO1.IO4"),
                ],
            ),
            // something between the load and LAR1: AR1 is not the pointer
            (
                "be 5b 00 20 70 02 fe 04 fb 07 00 20",
                &[
                    ("L DID [AR2,P#4.0]", "area pointer of #IO1"),
                    ("TAK", "-"),
                    ("LAR1", "-"),
                    ("T D [AR1,P#4.0]", "-"),
                ],
            ),
            // a double word that is no IN_OUT pointer: a static's
            (
                "be 5b 00 c0 fe 04 fb 07 00 20",
                &[("L #STAT8", "-"), ("LAR1", "-"), ("T D [AR1,P#4.0]", "-")],
            ),
        ];
        let iface = fb();
        for (code, expected) in rows {
            let expected: Vec<_> = expected
                .iter()
                .map(|(text, reached)| (text.to_string(), reached.to_string()))
                .collect();
            assert_eq!(comments(code, &iface), expected, "{code}");
        }
    }

    /// AR2 moved by `+AR2`, and pointer constants in AR1: the instance
    /// by the pointer's area or the access's own, L for a temporary.
    #[test]
    fn a_moved_ar2_and_a_pointer_constant_reach_by_their_offset() {
        let rows: [(&str, &[(&str, &str)]); 3] = [
            (
                "fe 0a 00 40 be 5b 00 20",
                &[
                    ("+AR2 P#8.0", "-"),
                    ("L DID [AR2,P#4.0]", "#STAT5[0].STAT7"),
                ],
            ),
            (
                "fe 03 85 00 00 40 fb 07 00 20 fe 03 00 00 00 80 fb 07 00 20",
                &[
                    ("LAR1 P##STAT5", "-"),
                    ("T D [AR1,P#4.0]", "#STAT5[0].STAT7"),
                    ("LAR1 P#16.0", "-"),
                    ("T D [AR1,P#4.0]", "-"),
                ],
            ),
            (
                "fe 03 86 00 00 00 fb 06 00 20 fe 03 86 00 00 00 fb 07 00 20",
                &[
                    ("LAR1 P##TEMP9", "-"),
                    ("T W [AR1,P#4.0]", "-"),
                    ("LAR1 P##TEMP9", "-"),
                    ("T D [AR1,P#4.0]", "#TEMP10"),
                ],
            ),
        ];
        let iface = fb();
        for (code, expected) in rows {
            let expected: Vec<_> = expected
                .iter()
                .map(|(text, reached)| (text.to_string(), reached.to_string()))
                .collect();
            assert_eq!(comments(code, &iface), expected, "{code}");
        }
    }

    /// An FC has no instance: a DI access through AR2 reaches nothing
    /// known, nor does AR1 after a load from DI.
    #[test]
    fn a_block_without_an_instance_reaches_nothing_through_ar2() {
        let mut iface = fb();
        iface.instance_access = None;
        let reached = comments("be 5a 00 10 be 5b 00 20 fe 04 fb 07 00 20", &iface);
        assert!(reached.iter().all(|(_, r)| r == "-"), "{reached:?}");
    }
}
