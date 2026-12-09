//! The formals of an SFC that neither the project nor the library table
//! holds, read from the CALL statements the STL editor recorded in the
//! caller (`editor.rs`): the record lists each written call's formals in
//! order, with a section byte and the interface's type code. STEP 7 shows
//! such a call with these names (oracle probe s1: generated source of
//! know-how protected F-blocks, unprotected on a copy).
//!
//! The section byte is 1 for an input, 2 for an output (RET_VAL included)
//! and 3 for an in/out parameter: on every written call of four corpus
//! projects whose callee interface is known, the byte equals the callee's
//! section except in a few records of two projects (a callee changed after
//! the call was written). Any other code gives no formals.
//!
//! A record names the frame it was written for by the 1-based statement of
//! the frame's opening `BLD` inside its network (`Binding`). Corpus check of
//! four projects (two uploads, two offline projects, 5413 records, all of
//! kind `0x42`, none `0x40`): counting `OPN DB` fused with its access as one
//! statement, the statement is the opening `BLD` of a frame in 2190 of 2230
//! FC records, 83 of 83 FB, and 185 of 185 multi-instance records, and in
//! 100 of 186 SFC records, each time with the callee the frame calls; the
//! rest of the SFC records point past the network or one statement after
//! the `BLD` (a second record of SFC 46 beside the call of SFC 65097).
//! So a record is used for a frame only when its statement is that frame's
//! opening `BLD` and its callee is the frame's; every other frame takes the
//! formals every record of the SFC in the block agrees on, as before.
//!
//! An FC or FB missing from the project is read the same way (oracle probe
//! s1fc: callees deleted on a copy, STEP 7 prints the caller's text as with
//! them present); a multi-instance record names its FB after the type byte.

use crate::{
    editor::{Binding, Callee, InterfaceStamp, WrittenCall},
    instr::{BlockKind, Instr},
    interface::{CallFormal, Interface, Section},
    network::NetworkTable,
    open_db::fuse_open_db,
};
use std::collections::BTreeMap;

/// The formals of the written calls of one block, by callee.
#[derive(Debug, Default)]
pub(crate) struct WrittenFormals {
    /// Per callee, what every written call of it agrees on; a callee whose
    /// records differ has none.
    agreed: BTreeMap<(BlockKind, u16), Option<Read>>,
    /// Per code offset of a frame's opening `BLD`, the callee and what the
    /// record written for that statement holds.
    bound: BTreeMap<usize, (BlockKind, u16, Read)>,
}

/// What a written call records of its callee: the formals and the
/// interface stamp they were written under.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Read {
    stamp: Option<InterfaceStamp>,
    formals: Vec<CallFormal>,
}

impl Read {
    /// What two records of one callee agree on: the formals when they are
    /// equal (the stamp too, else it is unknown), nothing otherwise.
    fn agree(first: Option<Self>, second: Option<Self>) -> Option<Self> {
        let (mut first, second) = (first?, second?);
        if first.formals != second.formals {
            return None;
        }
        if first.stamp != second.stamp {
            first.stamp = None;
        }
        Some(first)
    }
}

impl WrittenFormals {
    /// `instructions` are the scanned ones, before any frame folds.
    pub(crate) fn of(table: Option<&NetworkTable>, instructions: &[Instr]) -> Self {
        let mut formals = Self::default();
        let Some(table) = table else {
            return formals;
        };
        for call in table.written_calls.iter().flatten() {
            if let Some((kind, number, read)) = callee_formals(call) {
                let entry = formals
                    .agreed
                    .entry((kind, number))
                    .or_insert_with(|| read.clone());
                *entry = Read::agree(entry.take(), read);
            }
        }
        formals.bind(table, instructions);
        formals
    }

    /// Statements are counted as the editor shows them: an `OPN DB` fused
    /// with the access after it is one.
    fn bind(&mut self, table: &NetworkTable, instructions: &[Instr]) {
        if !table.written_calls.iter().flatten().any(is_bound) {
            return;
        }
        let statements = fuse_open_db(instructions.to_vec(), Some(table));
        let networks = table.starts().into_iter().zip(&table.code_lengths);
        for ((start, length), calls) in networks.zip(&table.written_calls) {
            let network = statements
                .iter()
                .filter(|instruction| {
                    (start..start.saturating_add(*length)).contains(&instruction.offset)
                })
                .collect::<Vec<_>>();
            for call in calls {
                if let (Binding::Statement(statement), Some((kind, number, Some(read)))) =
                    (call.binding, callee_formals(call))
                    && let Some(opening) = network.get(usize::from(statement).wrapping_sub(1))
                    && super::bld(opening).is_some_and(|bld| opens(kind, bld))
                {
                    self.bound.insert(opening.offset, (kind, number, read));
                }
            }
        }
    }

    /// The formals for the frame opened at `opening` that calls block
    /// `number` of `kind`: its own record's, else the block-wide agreement.
    pub(crate) fn of_block(
        &self,
        opening: usize,
        kind: BlockKind,
        number: u16,
    ) -> Option<Vec<CallFormal>> {
        self.read_of(opening, kind, number).map(|read| read.formals)
    }

    fn read_of(&self, opening: usize, kind: BlockKind, number: u16) -> Option<Read> {
        match self.bound.get(&opening) {
            Some((bound_kind, bound, read)) if (*bound_kind, *bound) == (kind, number) => {
                Some(read.clone())
            }
            _ => self.agreed.get(&(kind, number))?.clone(),
        }
    }

    /// The record's formals when they, not the callee's current `interface`,
    /// are what STEP 7 prints: the callee's interface stamp differs from the
    /// one the record was written under and the two interfaces are not
    /// compatible (oracle probes s1fci/s1fcj: callee recompiled after its
    /// callers). An equal stamp, a compatible interface, or a stamp unknown
    /// on either side leaves the callee's interface (the caller then checks
    /// that it fits the frame).
    pub(crate) fn record_wins(
        &self,
        opening: usize,
        kind: BlockKind,
        number: u16,
        interface: &Interface,
    ) -> Option<Vec<CallFormal>> {
        let read = self.read_of(opening, kind, number)?;
        let (current, written) = (interface.stamp?, read.stamp?);
        (current != written && !compatible(&interface.call_formals(), &read.formals))
            .then_some(read.formals)
    }
}

/// The `BLD` a frame calling `kind` opens with: an FC 1, an SFC 7, an FB
/// 3 (own instance DB) or 14 (multi-instance).
fn opens(kind: BlockKind, bld: i16) -> bool {
    match kind {
        BlockKind::Fc => bld == 1,
        BlockKind::Sfc => bld == 7,
        BlockKind::Fb => matches!(bld, 3 | 14),
        _ => false,
    }
}

fn is_bound(call: &WrittenCall) -> bool {
    matches!(call.binding, Binding::Statement(_)) && callee_formals(call).is_some()
}

/// The block a written call names and its formals, `None` inside when a
/// section is not one a callee has. Oracle probe s1fc: a deleted FC or FB
/// is written from its record as an SFC is (the record does not depend on
/// the callee's kind).
fn callee_formals(call: &WrittenCall) -> Option<(BlockKind, u16, Option<Read>)> {
    let (kind, number) = match call.callee {
        Callee::Block {
            kind: kind @ (BlockKind::Sfc | BlockKind::Fc | BlockKind::Fb),
            number,
            ..
        } => (kind, number),
        Callee::MultiInstance { number } => (BlockKind::Fb, number),
        Callee::Block { .. } => return None,
    };
    let formals = formals_of(call).map(|formals| Read {
        stamp: call.stamp,
        formals,
    });
    Some((kind, number, formals))
}

/// Whether a callee changed after its caller was written still has the
/// formals the caller passes: the same count of each section, and formal by
/// formal the same section, name (case-sensitive) and type code; a composite
/// type is never compatible (STEP 7 compares ARRAY, STRUCT and instance types
/// as different even when identical; a STRING's length is not in the record).
fn compatible(current: &[CallFormal], written: &[CallFormal]) -> bool {
    !current.is_empty()
        && current.len() == written.len()
        && current.iter().zip(written).all(|(now, then)| {
            now.section == then.section
                && now.name == then.name
                && now.ty == then.ty
                && !now.ty.is_composite()
        })
}

fn formals_of(call: &WrittenCall) -> Option<Vec<CallFormal>> {
    call.parameters
        .iter()
        .map(|parameter| {
            matches!(
                parameter.section,
                Section::In | Section::Out | Section::InOut
            )
            .then(|| CallFormal {
                name: parameter.formal.clone(),
                section: parameter.section,
                ty: parameter.formal_type,
                shape: None,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Blocks,
        decode::decode_with_network_table,
        editor::{Binding, WrittenParameter},
        instr::Instr,
        interface::{DataType, Interface, LocalRange},
        test_support::hex,
    };

    /// A frame to an SFC no table lists, with the parameters of oracle probe
    /// s1 (generated source of know-how protected F-blocks unprotected on a
    /// copy): the caller's record names them, STEP 7 shows
    /// `SEND := TRUE, EVENTN := .., INFO1 := #a, INFO2 := #b, RET_VAL := #r`.
    const FRAME: &str = concat!(
        "10 07 41 60 00 0C 68 1D 41 61 00 0C 30 03 A1 01 7E 66 00 0D ",
        "30 00 10 05 7E 66 00 0F 30 03 00 01 7E 66 00 11 30 03 00 00 7E 66 00 13 ",
        "38 04 87 00 00 10 7E 67 00 15 30 00 10 05 7E 66 00 19 30 03 00 01 ",
        "7E 66 00 1B 30 03 00 00 7E 66 00 1D 38 04 87 00 00 20 7E 67 00 1F ",
        "FB 74 FE 42 70 0B 00 0C 87 00 00 61 87 00 00 68 87 00 00 78 87 00 00 C8 ",
        "87 00 00 00 10 08",
    );

    fn parameter(name: &str, section: Section, formal_type: DataType) -> WrittenParameter {
        WrittenParameter {
            formal: name.into(),
            section,
            formal_type,
            actual: None,
            declared: None,
            local: None,
        }
    }

    fn call(number: u16, parameters: Vec<WrittenParameter>) -> WrittenCall {
        bound_call(Binding::Next, number, parameters)
    }

    fn bound_call(binding: Binding, number: u16, parameters: Vec<WrittenParameter>) -> WrittenCall {
        WrittenCall {
            stamp: None,
            binding,
            callee: Callee::Block {
                kind: BlockKind::Sfc,
                number,
                instance: None,
            },
            parameters,
        }
    }

    fn five() -> Vec<WrittenParameter> {
        vec![
            parameter("SEND", Section::In, DataType::Bool),
            parameter("EVENTN", Section::In, DataType::Word),
            parameter("INFO1", Section::In, DataType::Any),
            parameter("INFO2", Section::In, DataType::Any),
            parameter("RET_VAL", Section::Out, DataType::Int),
        ]
    }

    fn decoded(calls: Vec<WrittenCall>) -> Vec<String> {
        decoded_frames(1, calls)
    }

    /// `frames` copies of the frame in one network.
    fn decoded_frames(frames: usize, calls: Vec<WrittenCall>) -> Vec<String> {
        let bytes = hex(FRAME).repeat(frames);
        let table = NetworkTable {
            code_lengths: vec![bytes.len()],
            written_calls: vec![calls],
            ..NetworkTable::default()
        };
        let caller = Interface {
            local_names: [(0, "t_ret".into())].into(),
            type_names: [("t_ret".into(), "INT".into())].into(),
            local_ranges: [("t_ret", 0), ("t_a", 2), ("t_b", 4)]
                .into_iter()
                .map(|(name, start)| LocalRange {
                    bit: None,
                    start,
                    end: start + 2,
                    name: name.into(),
                    ty: DataType::Int,
                    array: None,
                })
                .collect(),
            ..Interface::default()
        };
        decode_with_network_table(&bytes, &caller, &Blocks::default(), Some(&table))
            .iter()
            .map(Instr::text)
            .collect()
    }

    #[test]
    fn written_calls_give_the_formals_of_a_missing_sfc() {
        let folded = decoded(vec![call(65090, five()), call(65090, five())]);
        assert_eq!(folded.len(), 1, "{folded:?}");
        assert!(folded[0].starts_with("CALL SFC65090 ("), "{folded:?}");
        assert!(folded[0].contains("EVENTN := W#16#A101"), "{folded:?}");
        assert!(folded[0].contains("RET_VAL :="), "{folded:?}");
    }

    /// Statements of one copy of the frame, as scanned.
    fn statements() -> u16 {
        let bytes = hex(FRAME);
        let table = NetworkTable {
            code_lengths: vec![bytes.len()],
            ..NetworkTable::default()
        };
        let scanned = crate::decode_machine(&bytes, &Interface::default(), Some(&table));
        u16::try_from(scanned.instructions.len()).unwrap()
    }

    fn sent(text: &str) -> bool {
        text.contains("SEND :=")
    }

    #[test]
    fn each_frame_takes_the_record_written_for_its_statement() {
        let mut other = five();
        other[0].formal = "SENDX".into();
        let second = statements() + 1;
        let calls = vec![
            bound_call(Binding::Statement(1), 65090, five()),
            bound_call(Binding::Statement(second), 65090, other),
        ];
        let folded = decoded_frames(2, calls);
        assert_eq!(folded.len(), 2, "{folded:?}");
        assert!(
            sent(&folded[0]) && !folded[0].contains("SENDX"),
            "{folded:?}"
        );
        assert!(folded[1].contains("SENDX :="), "{folded:?}");
    }

    #[test]
    fn a_record_whose_statement_or_callee_is_not_the_frames_is_not_used() {
        let mut other = five();
        other[0].formal = "SENDX".into();
        let cases = [
            // one statement after the opening BLD
            vec![
                bound_call(Binding::Statement(2), 65090, five()),
                bound_call(Binding::Statement(2), 65090, other.clone()),
            ],
            // the opening BLD, another SFC's record
            vec![
                bound_call(Binding::Statement(1), 65091, five()),
                call(65090, other.clone()),
                call(65090, five()),
            ],
        ];
        for calls in cases {
            assert!(decoded(calls).len() > 1);
        }
    }

    #[test]
    fn records_that_differ_or_have_an_unknown_section_give_none() {
        let mut other_name = five();
        other_name[0].formal = "SENDX".into();
        let mut unknown = five();
        unknown[1].section = Section::Other(9);
        let cases = [
            vec![call(65090, five()), call(65090, other_name)],
            vec![call(65090, unknown)],
            vec![call(65091, five())],
            vec![],
        ];
        for calls in cases {
            assert!(decoded(calls).len() > 1);
        }
    }

    /// A frame to a block the project does not hold, folded from the
    /// caller's record alone (oracle probe s1fc: callees deleted on a copy,
    /// STEP 7 prints the same CALL as with them; frames of oracle runs
    /// cat_call_b1 FC 103 and cat_call3 FB 200).
    #[test]
    fn written_calls_give_the_formals_of_a_missing_fc_or_fb() {
        let fc = "10 01 41 60 00 52 30 03 00 05 7E 66 00 53 3D 67 70 0B 00 04 87 00 02 98 10 02";
        let fb = "10 03 41 60 00 56 FB 7C FB 79 00 C8 FE 6F 00 52 30 03 00 05 7E 56 00 00 \
                  FE 0B 84 00 00 00 75 C8 FE 6B 00 52 FB 7C 10 04";
        let rows = [
            (fc, BlockKind::Fc, 103, "CALL FC 103 ( | x := 5)"),
            (fb, BlockKind::Fb, 200, "CALL FB 200 , DB 200 ( | x := 5)"),
        ];
        for (bytes, kind, number, expected) in rows {
            let record = |kind| WrittenCall {
                stamp: None,
                binding: Binding::Next,
                callee: Callee::Block {
                    kind,
                    number,
                    instance: None,
                },
                parameters: vec![parameter("x", Section::In, DataType::Int)],
            };
            let bytes = hex(bytes);
            let table = NetworkTable {
                code_lengths: vec![bytes.len()],
                written_calls: vec![vec![record(kind)]],
                ..NetworkTable::default()
            };
            let text: Vec<_> = decode_with_network_table(
                &bytes,
                &Interface::default(),
                &Blocks::default(),
                Some(&table),
            )
            .iter()
            .map(|i| i.text().replace('\n', " | "))
            .collect();
            assert_eq!(text, [expected]);
        }
    }

    /// A multi-instance call's record names the FB, so it gives the same
    /// formals as a call with an instance DB.
    #[test]
    fn a_multi_instance_record_gives_the_formals_of_its_fb() {
        let table = NetworkTable {
            written_calls: vec![vec![WrittenCall {
                stamp: None,
                binding: Binding::Next,
                callee: Callee::MultiInstance { number: 9202 },
                parameters: five(),
            }]],
            ..NetworkTable::default()
        };
        let formals = WrittenFormals::of(Some(&table), &[]);
        assert_eq!(formals.of_block(0, BlockKind::Fb, 9202).unwrap().len(), 5);
        assert!(formals.of_block(0, BlockKind::Fc, 9202).is_none());
    }

    /// The project's FC has a formal more than the frame passes (oracle
    /// probe s1fci `add`): the caller's record gives the CALL; a callee that
    /// fits keeps its own names.
    #[test]
    fn a_callee_that_no_longer_fits_the_frame_is_read_from_the_record() {
        let bytes =
            hex("10 01 41 60 00 52 30 03 00 05 7E 66 00 53 3D 67 70 0B 00 04 87 00 02 98 10 02");
        let declaration = |name: &str| crate::interface::Declaration {
            name: name.into(),
            section: Section::In,
            ty: DataType::Int,
            shape: None,
        };
        let table = NetworkTable {
            code_lengths: vec![bytes.len()],
            written_calls: vec![vec![call_to(BlockKind::Fc, 103, "x")]],
            ..NetworkTable::default()
        };
        let rows = [
            (vec!["x", "y"], "CALL FC 103 ( | x := 5)"),
            (vec!["z"], "CALL FC 103 ( | z := 5)"),
        ];
        for (names, expected) in rows {
            let callee = Interface {
                declarations: names.into_iter().map(declaration).collect(),
                ..Interface::default()
            };
            let blocks = Blocks::from([(BlockKind::Fc, 103, callee)]);
            let text: Vec<_> =
                decode_with_network_table(&bytes, &Interface::default(), &blocks, Some(&table))
                    .iter()
                    .map(|i| i.text().replace('\n', " | "))
                    .collect();
            assert_eq!(text, [expected]);
        }
    }

    fn call_to(kind: BlockKind, number: u16, formal: &str) -> WrittenCall {
        WrittenCall {
            stamp: None,
            binding: Binding::Next,
            callee: Callee::Block {
                kind,
                number,
                instance: None,
            },
            parameters: vec![parameter(formal, Section::In, DataType::Int)],
        }
    }

    fn formal(name: &str, section: Section, ty: DataType) -> CallFormal {
        CallFormal {
            name: name.into(),
            section,
            ty,
            shape: None,
        }
    }

    /// The decision between a callee's interface and a caller's record, one
    /// row per case of oracle probes s1fci/s1fcj (callee recompiled after its
    /// callers): the record's stamp, the callee's, the record's formals and
    /// the callee's formals; the result is whether the record wins.
    #[test]
    fn the_stamp_chooses_between_the_record_and_the_callee() {
        use DataType::{DInt, DWord, Int};
        let a = InterfaceStamp::from_bytes(&[0, 0x8b, 0x74, 0x98, 0x3d, 0x3e]);
        let b = InterfaceStamp::from_bytes(&[0, 0xb9, 0xec, 0xc6, 0x3d, 0x3e]);
        let pair = |first: DataType, second: &str| {
            vec![
                formal("n", Section::In, Int),
                formal(second, Section::In, first),
            ]
        };
        let rows = [
            // (record stamp, callee stamp, record formals, callee formals, record wins)
            (a, a, pair(DInt, "d"), pair(DWord, "d"), false), // equal stamp: callee
            (a, b, pair(DInt, "d"), pair(DWord, "d"), true),  // typ: type changed
            (a, b, pair(DInt, "d"), pair(DInt, "e"), true),   // renamed and changed stamp
            (a, b, pair(DInt, "d"), pair(DInt, "d"), false),  // changed but compatible
            (
                a,
                b,
                pair(DInt, "d"),
                vec![formal("n", Section::In, Int)],
                true,
            ), // add
            (a, None, pair(DInt, "d"), pair(DWord, "d"), false), // no stamp known
            (None, b, pair(DInt, "d"), pair(DWord, "d"), false),
            (
                a,
                b,
                vec![formal("s", Section::In, DataType::Array)],
                vec![formal("s", Section::In, DataType::Array)],
                true, // an ARRAY is never compatible
            ),
        ];
        for (index, (written, current, record, callee, wins)) in rows.into_iter().enumerate() {
            let mut formals = WrittenFormals::default();
            formals.agreed.insert(
                (BlockKind::Fc, 9),
                Some(Read {
                    stamp: written,
                    formals: record.clone(),
                }),
            );
            let interface = Interface {
                stamp: current,
                ..Interface::from_formals(callee.into_iter().map(|formal| {
                    crate::interface::FormalSpec {
                        name: formal.name,
                        section: formal.section,
                        ty: formal.ty,
                    }
                }))
            };
            let chosen = formals.record_wins(0, BlockKind::Fc, 9, &interface);
            assert_eq!(chosen.is_some(), wins, "row {index}");
            if wins {
                assert_eq!(chosen, Some(record), "row {index}");
            }
        }
    }

    /// Records of one callee written under different stamps agree on the
    /// formals but leave the stamp unknown.
    #[test]
    fn records_under_different_stamps_leave_the_stamp_unknown() {
        let record = |bytes: [u8; 6]| {
            Some(Read {
                stamp: InterfaceStamp::from_bytes(&bytes),
                formals: vec![formal("n", Section::In, DataType::Int)],
            })
        };
        let same = Read::agree(record([0, 1, 2, 3, 4, 5]), record([0, 1, 2, 3, 4, 5]));
        assert_eq!(same, record([0, 1, 2, 3, 4, 5]));
        let mixed = Read::agree(record([0, 1, 2, 3, 4, 5]), record([0, 9, 2, 3, 4, 5]));
        assert_eq!(mixed.map(|read| read.stamp), Some(None));
    }
}
