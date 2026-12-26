//! The signs, what each tells and the reading that weighs them.
//!
//! Part of [`super`], which weighs every sign this finds.

use sclbench_mc7::{Interface, Width};

pub use crate::ast::DebugSign;

/// The code a reading looks at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Code {
    Optimized,
    Unoptimized,
    /// The code without the checks, read again ([`Reading::or_stripped`]).
    Stripped,
    /// The same of unoptimized code, which tells no more than the other
    /// stripped reading (and not the BR test: FC37578-FC37580 of lblk1204h
    /// compiled without the option and without debug have it).
    StrippedUnoptimized,
}

impl Code {
    /// Whether `sign` tells in this code: a staged actual the call is not
    /// passed only without optimisation (the optimized code without the
    /// option has it, lift229 FC3906 among 28 oracle blocks), and a kept
    /// zero not where the checks are taken out.
    pub(super) fn tells(self, sign: DebugSign) -> bool {
        match sign {
            DebugSign::UnpassedStage => self == Code::Unoptimized,
            DebugSign::ClearedBranchTest => {
                !matches!(self, Code::Unoptimized | Code::StrippedUnoptimized)
            }
            DebugSign::KeptZero | DebugSign::KeptIdentity => {
                !matches!(self, Code::Stripped | Code::StrippedUnoptimized)
            }
            // the unoptimized code keeps a zero bound and a step of 1 of
            // an index, `ITD; L L#0; +D; L L#1; *D` (ZeroBound, StepOne)
            _ => true,
        }
    }
}

/// A sign at the offset of the first instruction of its first occurrence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FoundSign {
    pub sign: DebugSign,
    pub offset: usize,
}

/// What the signs tell of the option, as the lifter starts from it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DebugVerdict {
    Shown,
    Absent,
    /// No sign either way: the lifted source leaves the option out, as
    /// for `Absent`.
    Unknown,
    /// Only by lower bounds below zero ([`DebugSign::NegativeBound`]): the
    /// lifter confirms them by the arrays they index.
    Indexed,
}

/// The verdict on `Scl_CreateDebugInfo` and the signs it rests on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DebugEvidence {
    pub verdict: DebugVerdict,
    pub signs: Vec<FoundSign>,
}

/// What the code tells of `Scl_CreateDebugInfo`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum DebugInfo {
    Absent,
    Shown,
    Unknown,
    /// Only by lower bounds below zero added to indexes scaled by `steps`:
    /// shown unless each scales a dimension of a multi-dimensional array.
    Indexed {
        steps: Vec<i32>,
    },
}

impl DebugInfo {
    /// Whether the lifted source says the option.
    pub(crate) fn told(&self) -> bool {
        matches!(self, DebugInfo::Shown | DebugInfo::Indexed { .. })
    }
}

/// The signs a code shows and what they tell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Reading {
    pub(crate) info: DebugInfo,
    pub(crate) signs: Vec<FoundSign>,
}

impl Reading {
    /// The steps of the indexes the option rests on alone.
    pub(crate) fn steps(&self) -> &[i32] {
        match &self.info {
            DebugInfo::Indexed { steps } => steps,
            _ => &[],
        }
    }

    /// This reading, or, where it does not tell the option, the reading
    /// of the code without the checks: they come between a subscript's
    /// widening and its bound, `L #i; ITD; <bounds check>; L L#-1; +D; L
    /// L#16; *D` (oracle lift492 FC11416) or `+D; JO c; ..; L L#16; *D`
    /// (lift489 FB11323), and the scaled bound shows the option only
    /// without them. The signs are those of both.
    pub(crate) fn or_stripped(self, stripped: Reading) -> Reading {
        let mut signs = self.signs;
        for found in stripped.signs {
            if !signs.iter().any(|known| known.sign == found.sign) {
                signs.push(found);
            }
        }
        let info = match (self.info, stripped.info) {
            (told, _) if told.told() => told,
            (DebugInfo::Absent, DebugInfo::Unknown) => DebugInfo::Absent,
            (_, info) => info,
        };
        Reading { info, signs }
    }

    pub(crate) fn evidence(&self) -> DebugEvidence {
        let verdict = match self.info {
            DebugInfo::Absent => DebugVerdict::Absent,
            DebugInfo::Shown => DebugVerdict::Shown,
            DebugInfo::Unknown => DebugVerdict::Unknown,
            DebugInfo::Indexed { .. } => DebugVerdict::Indexed,
        };
        DebugEvidence {
            verdict,
            signs: self.signs.clone(),
        }
    }
}

/// The block's declared TEMPs, by the bytes each occupies in L: what tells
/// a statement's store into a TEMP, `T #tmpti17`, from a staging cell
/// past them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Temps {
    pub(super) bytes: std::collections::BTreeSet<u16>,
}

impl Temps {
    /// The TEMPs of `iface`, or nothing where its record gave no layout: a
    /// block without them knows no TEMP, so no store is one.
    pub(crate) fn of(iface: &Interface) -> Temps {
        let bytes = iface
            .locals()
            .into_iter()
            .flatten()
            .flat_map(|slot| slot.byte..slot.end.max(slot.byte.saturating_add(1)))
            .collect();
        Temps { bytes }
    }

    /// Whether a store of `width` at `offset` writes a declared TEMP. A
    /// cell wider than the TEMP there (`T LD 14` over a TIME) still names
    /// it, and every byte of the store is the declaration's, so a cell
    /// running across two TEMPs names neither. A BOOL is a `Bit` operand
    /// with a bit number, which [`local_offset`] does not give, so a bit
    /// width is never a declared cell here.
    pub(super) fn holds(&self, offset: u16, width: Width) -> bool {
        let size = match width {
            Width::Bit => return false,
            Width::Byte => 1,
            Width::Word => 2,
            Width::Dword => 4,
        };
        (offset..offset.saturating_add(size)).all(|byte| self.bytes.contains(&byte))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::checks::debug::test_support::*;

    use sclbench_mc7::{Interface, Width};

    /// The TEMPs a block declares are the bytes its record lays them out
    /// in: a store there is the statement's own, and a store past them a
    /// staging cell. FC20545's record places `tmpti17` in L 14..18, `kidx`
    /// in L 20..22 and `tmpinres` in L 26..28, and its OK flag and spills
    /// follow from L 28.
    #[test]
    fn the_record_lays_out_the_declared_temps() {
        let temps = Temps::of(&Interface::from_ssbpart(&FC20545_SSB));
        for (byte, width, declared) in [
            (14, Width::Dword, true),  // tmpti17 : TIME
            (20, Width::Word, true),   // kidx : INT
            (26, Width::Word, true),   // tmpinres : INT
            (16, Width::Dword, false), // across three TEMPs
            (28, Width::Word, false),  // the OK flag past them
            (14, Width::Bit, false),   // no BOOL packs L 14.0
        ] {
            assert_eq!(temps.holds(byte, width), declared, "L {byte} {width:?}");
        }
        // a record that gave no layout declares nothing, so no store is a
        // TEMP: the sign then reads the code alone
        assert!(!Temps::of(&Interface::default()).holds(14, Width::Dword));
    }
}
