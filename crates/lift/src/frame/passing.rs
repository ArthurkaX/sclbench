//! How a block receives a formal: in a cell of its own, or by a six-byte
//! pointer to its actual, the DB number and the area pointer (oracle
//! lift39 FC 2380, a STRUCT formal of an FC; lift128 FC 3430, an ARRAY
//! one; FB 3433, an FB's STRUCT and ARRAY IN_OUT, the pointer in the
//! instance). Which of these the lifter lifts is a question apart.

use super::{BlockType, Frame};
use crate::{machine::Place, shape::is_struct};
use sclbench_mc7::{DataType, Declaration, Operand, Section, Width};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Passing {
    /// A scalar the code reaches by its slot, or a STRUCT or ARRAY laid
    /// out in L or the instance.
    Cell,
    /// A pointer to the actual of a STRUCT or ARRAY.
    DbPointer,
}

impl Passing {
    pub(crate) fn of(block: BlockType, declaration: &Declaration) -> Passing {
        // A DATE_AND_TIME too (oracle lift157 FC 3628, lift159 FB 3637),
        // and a STRING (lift189 FC 3751, lift191 FB 3759).
        let aggregate = matches!(
            declaration.ty,
            DataType::Array | DataType::DateAndTime | DataType::String
        ) || is_struct(declaration);
        match (block, declaration.section) {
            (BlockType::Fc, Section::In | Section::Out | Section::InOut) if aggregate => {
                Passing::DbPointer
            }
            // A STRING result too, the pointer to the variable the call is
            // assigned to (oracle lift206 FB 3805, `sr := FC2(..)` passes
            // `P#L 14.0` holding DINO and `TAR2; + L#160`).
            // A DATE_AND_TIME result likewise (megaupl2 FC 254:
            // `res_dt := AD_DT_TM(..)` passes `P#L 28.0` holding the
            // pointer to the temp `L 8.0`, the same frame as an input DT's).
            (BlockType::Fc, Section::Return)
                if matches!(declaration.ty, DataType::String | DataType::DateAndTime) =>
            {
                Passing::DbPointer
            }
            (BlockType::Fb, Section::InOut) if aggregate => Passing::DbPointer,
            _ => Passing::Cell,
        }
    }
}

/// What a callee may write through an actual it is given by address,
/// whatever the formal's section: a STRUCT or ARRAY by its pointer, or
/// what an ANY names.
#[derive(Debug, Clone, Copy)]
pub(crate) enum ActualWrite {
    Aggregate(usize),
    Any(Place),
}

impl Frame<'_> {
    /// The variables a callee may write through `actual`: the aggregate,
    /// or the variable or array an ANY names, and their members; through
    /// a variable of type ANY, which names whatever it was given, any
    /// variable (SFC 20 writes its DSTBLK).
    pub(crate) fn written_by(&self, actual: ActualWrite) -> Vec<usize> {
        let var = match actual {
            ActualWrite::Aggregate(var) => var,
            ActualWrite::Any(named) => match named.holder() {
                Some(var) => var,
                None => return Vec::new(),
            },
        };
        if self.is_any(var) {
            (0..self.vars.len()).collect()
        } else {
            self.with_members(var).collect()
        }
    }
}

/// A part of an ANY or of an IN_OUT STRUCT's pointer the code builds at
/// run time in a formal of an instance it calls: the formal, and the
/// byte of the part in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ReferencePart {
    pub(crate) var: usize,
    pub(crate) byte: u16,
}

/// The parts of a built ANY, by byte and width: the header, the DB number
/// and the area pointer (lower/any.rs).
const ANY_PARTS: [(u16, Width); 3] = [(0, Width::Dword), (4, Width::Word), (6, Width::Dword)];
/// The parts of a pointer: the DB number and the area pointer.
const POINTER_PARTS: [(u16, Width); 2] = [(0, Width::Word), (2, Width::Dword)];

impl Frame<'_> {
    /// The part of a called instance's input or in/out ANY, or of its
    /// IN_OUT STRUCT's pointer, that a store to `operand` writes: the
    /// compiler stores an element by a variable subscript part by part,
    /// `L DW#16#10020040; T DID [AR2,P#18.0]; ..; L DINO; T DIW
    /// [AR2,P#22.0]; L LD 12; + L#96; OD DW#16#84000000; T DID
    /// [AR2,P#24.0]` (oracle lift271 FB 4051).
    pub(crate) fn reference_part(&self, operand: &Operand) -> Option<ReferencePart> {
        let at = Frame::located(operand).filter(|at| at.bit == 0)?;
        let space = self.space(at.home)?;
        let called = |var: usize| {
            self.instance_of(var).is_some()
                && matches!(self.section(var), Section::In | Section::InOut)
        };
        let any = ANY_PARTS.iter().find_map(|&(byte, width)| {
            let var = space.var_at(at.byte.checked_sub(byte)?, None)?;
            (width == at.width && self.is_any(var) && called(var))
                .then_some(ReferencePart { var, byte })
        });
        any.or_else(|| {
            POINTER_PARTS.iter().find_map(|&(byte, width)| {
                let start = at.byte.checked_sub(byte)?;
                let slot = space.pointers.iter().find(|slot| slot.byte == start)?;
                (width == at.width && called(slot.var)).then_some(ReferencePart {
                    var: slot.var,
                    byte,
                })
            })
        })
    }
}
