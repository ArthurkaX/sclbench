//! A CALL actual in the form it was written. `MD 12` and `P#M 12.0` for a
//! POINTER formal, `M 10.3` and `P#M 10.3 BOOL 1` for an ANY, compile to
//! the same parameter; the STL editor's record of the call (`editor.rs`)
//! says which one the author wrote, and STEP 7 shows that one (oracle
//! cat_call2 FC 530, 533-535). The record only chooses among readings of
//! the same place: an actual whose address it does not repeat stays.

use crate::{
    blocks::Blocks,
    db_values::DbMember,
    editor::{Callee, LocalSpace, WrittenActual, WrittenCall, WrittenLocal, WrittenParameter},
    frames::actuals::{any_constant_actual, outermost_db_member},
    instr::{Area, Call, CallTarget, Instr, InstrKind, Operand, Width},
    interface::{DataType, Interface, MemberSpace},
    network::NetworkTable,
};

/// Network by network, each decoded CALL takes the next record of the same
/// callee whose formals it lists; a call without one keeps its actuals.
/// `caller` and `blocks` read a member path the record keeps as an extent.
pub(crate) fn written_actuals(
    instructions: &mut [Instr],
    network_table: Option<&NetworkTable>,
    caller: &Interface,
    blocks: &Blocks,
) {
    let Some(table) = network_table else {
        return;
    };
    let networks = table.starts().into_iter().zip(&table.code_lengths);
    for ((start, length), written) in networks.zip(&table.written_calls) {
        let mut pending = written.as_slice();
        let calls = instructions
            .iter_mut()
            .filter(|instruction| (start..start + length).contains(&instruction.offset))
            .filter_map(|instruction| match &mut instruction.kind {
                InstrKind::Call(call) => Some(call),
                _ => None,
            });
        for call in calls {
            if let Some(index) = pending.iter().position(|record| same_call(call, record)) {
                rewrite(call, &pending[index], caller, blocks);
                pending = &pending[index + 1..];
            }
        }
    }
}

fn same_call(call: &Call, record: &WrittenCall) -> bool {
    let callee = match (&call.target, record.callee) {
        (CallTarget::Local(_), Callee::MultiInstance { .. }) => true,
        (
            CallTarget::Block { kind, number },
            Callee::Block {
                kind: written,
                number: written_number,
                instance: None,
            },
        ) => *kind == written && *number == written_number,
        (
            CallTarget::Instance { kind, number, db },
            Callee::Block {
                kind: written,
                number: written_number,
                instance: Some(written_db),
            },
        ) => *kind == written && *number == written_number && *db == written_db,
        _ => false,
    };
    callee
        && call.args.iter().all(|argument| {
            record
                .parameters
                .iter()
                .any(|parameter| parameter.formal.eq_ignore_ascii_case(&argument.formal))
        })
}

fn rewrite(call: &mut Call, record: &WrittenCall, caller: &Interface, blocks: &Blocks) {
    for argument in &mut call.args {
        let written = record
            .parameters
            .iter()
            .find(|parameter| parameter.formal.eq_ignore_ascii_case(&argument.formal));
        if let Some(parameter) = written
            && let Some(reading) = reading(&argument.actual, parameter, caller, blocks)
        {
            argument.actual = reading;
        }
    }
}

/// The record's reading of a decoded actual at the place it repeats. A
/// member path is read as an ANY of its extent would be, for a POINTER
/// formal too: its code keeps only the start, so `P#DB1280.DBX 4.0` is
/// `DB1280.s.arr[1]` or `DB1280.s.arr` by the recorded extent (oracle
/// cat_ptrpath FC 1298, 1299).
fn reading(
    decoded: &Operand,
    parameter: &WrittenParameter,
    caller: &Interface,
    blocks: &Blocks,
) -> Option<Operand> {
    if let Some(member) = local_reading(decoded, parameter, caller) {
        return Some(member);
    }
    match (parameter.actual.as_ref()?, parameter.formal_type) {
        (WrittenActual::Operand(written), _) => {
            if !same_place(decoded, written, parameter.declared)
                && !temporary_at(decoded, written, caller)
            {
                return None;
            }
            if let Some(reading) = db_constant_reading(written, blocks) {
                return Some(reading);
            }
            (!keeps_member(decoded, written)).then(|| written.clone())
        }
        (WrittenActual::MemberPath(any), DataType::Pointer | DataType::Any) => {
            same_place(decoded, any, None)
                .then(|| any_constant_actual(any, caller, blocks))
                .flatten()
        }
        // A composite formal's actual is the member of the formal's own
        // type, which the extent does not tell from a nested one of the
        // same size: `DB5.o.i`, not `DB5.o` (oracle cat_nest1 FC 707).
        (WrittenActual::MemberPath(_), _) => None,
    }
}

/// A POINTER or ANY actual in the caller's own memory: the record's type
/// picks among the members that start at its address (`#s_s.a` and `#s_s`
/// compile alike, oracle cat_fbv5 FB 1375, cat_fbv6 FB 1391/FC 1394). The
/// decoded actual must be that address, raw or named by a member starting
/// there; the record never names a value the code does not point at.
fn local_reading(
    decoded: &Operand,
    parameter: &WrittenParameter,
    caller: &Interface,
) -> Option<Operand> {
    let local = parameter.local?;
    if !matches!(parameter.formal_type, DataType::Pointer | DataType::Any) {
        return None;
    }
    let space = match local.space {
        LocalSpace::Temp => MemberSpace::Local,
        LocalSpace::Instance => MemberSpace::Instance,
    };
    let (byte, bit) = (local.bit_address / 8, (local.bit_address % 8) as u8);
    let agrees = match decoded {
        Operand::Symbol(name) => caller
            .member_at(space, byte, bit, |member| member.name == name)
            .is_some(),
        decoded => local_place(decoded, local),
    };
    if !agrees {
        return None;
    }
    caller
        .member_at(space, byte, bit, |member| member.ty == local.ty)
        .map(Operand::Symbol)
}

fn local_place(decoded: &Operand, local: WrittenLocal) -> bool {
    let expected_area = match local.space {
        LocalSpace::Temp => Area::L,
        LocalSpace::Instance => Area::Di,
    };
    place(decoded).is_some_and(|place| {
        place.area == expected_area
            && place.db == 0
            && place.bit_address == u32::from(local.bit_address)
    })
}

/// A temporary the frames pass named in place of a pointer constant to its
/// address: `P#L 2.0 INT 1` and `#t_i` compile alike, and STEP 7 shows the
/// constant the author wrote (probe ptr1 FC 711).
fn temporary_at(decoded: &Operand, written: &Operand, caller: &Interface) -> bool {
    let Operand::Symbol(name) = decoded else {
        return false;
    };
    if !matches!(written, Operand::PointerTo(_) | Operand::Any { .. }) {
        return false;
    }
    let Some(place) = place(written).filter(|place| place.area == Area::L && place.db == 0) else {
        return false;
    };
    let Ok(byte) = u16::try_from(place.bit_address / 8) else {
        return false;
    };
    let bit = (place.bit_address % 8) as u8;
    caller
        .member_at(MemberSpace::Local, byte, bit, |member| member.name == name)
        .is_some()
}

/// A pointer or ANY constant into a DB with declared members, as STEP 7
/// shows it (probe ptrdb1 FC 1697, 1698; ptr1 FC 703, 711): the composite
/// member that starts there by its name, for an ANY only when its extent
/// is the member's size (`P#DB1.DBX 14.0 INT 1` is `DB1.s` of a 2-byte
/// STRUCT); else the elementary member or array element that starts there
/// by its address (`DB1.DBX 5.0` for a POINTER, `DB1.DBB 5` for an ANY of
/// exactly its size); else the constant as written. `None` when the DB's
/// members are unknown.
fn db_constant_reading(written: &Operand, blocks: &Blocks) -> Option<Operand> {
    let (pointer, extent) = match written {
        Operand::PointerTo(_) => (written, None),
        Operand::Any { pointer, ty, count } => (pointer.as_ref(), Some((*ty, *count))),
        _ => return None,
    };
    let Operand::PointerTo(target) = pointer else {
        return None;
    };
    let Operand::Qualified { db, inner } = target.as_ref() else {
        return None;
    };
    let Operand::Bit {
        area: Area::Db,
        byte,
        bit,
    } = **inner
    else {
        return None;
    };
    let members = blocks.data_block(*db);
    if members.is_empty() {
        return None;
    }
    let bytes = extent.and_then(|(ty, count)| extent_bytes(ty, count));
    let starts = |member: &DbMember| member.byte == usize::from(byte) && member.bit == bit;
    let named = outermost_db_member(blocks, *db, |member| {
        member.ty.is_composite()
            && starts(member)
            && extent.is_none_or(|_| bytes == Some(member.size))
    });
    if let Some(named) = named {
        return Some(named);
    }
    let elementary = members.iter().find(|member| {
        !member.ty.is_composite()
            && starts(member)
            && match extent {
                None => true,
                Some((DataType::Bool, 1)) => member.ty == DataType::Bool,
                Some(_) => member.ty != DataType::Bool && bytes == Some(member.size),
            }
    });
    let address = match (elementary, extent) {
        (None, _) => None,
        (Some(_), None | Some((DataType::Bool, 1))) => Some(Operand::Bit {
            area: Area::Db,
            byte,
            bit,
        }),
        (Some(member), Some(_)) => {
            let width = match member.size {
                1 => Width::Byte,
                2 => Width::Word,
                4 => Width::Dword,
                _ => return Some(written.clone()),
            };
            Some(Operand::Cell {
                area: Area::Db,
                width,
                offset: byte,
            })
        }
    };
    Some(address.map_or_else(
        || written.clone(),
        |address| Operand::Qualified {
            db: *db,
            inner: Box::new(address),
        },
    ))
}

/// Whole bytes an ANY of `count` elements of `ty` covers; `None` for BOOL
/// and the types with no fixed size.
fn extent_bytes(ty: DataType, count: u16) -> Option<usize> {
    if ty.is_composite() {
        return None;
    }
    Some(ty.db_width()? * usize::from(count))
}

/// STEP 7 shows a pointer constant to where a DB member starts as the
/// member (cat_call2 FC 533-535, `P#DB1.DBX 0.0` reads `DB1.#a`), but an
/// address written as one as written (cat_call_fbany FC 776, `DB6.DBX 2.0`
/// for a POINTER). Only for a DB whose members `db_constant_reading` does
/// not know.
fn keeps_member(decoded: &Operand, written: &Operand) -> bool {
    matches!(decoded, Operand::DbMember { .. })
        && matches!(written, Operand::PointerTo(_) | Operand::Any { .. })
}

/// Where an actual points and, for a cell or an ANY, how much it covers;
/// a pointer constant covers nothing in particular.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Place {
    db: u16,
    area: Area,
    bit_address: u32,
    extent: Option<(DataType, u16)>,
}

fn place(operand: &Operand) -> Option<Place> {
    let at = |area: Area, byte: u16, bit: u8, ty| Place {
        db: 0,
        area: match area {
            Area::Pi | Area::Pq => Area::P,
            area => area,
        },
        bit_address: u32::from(byte) * 8 + u32::from(bit),
        extent: Some((ty, 1)),
    };
    match operand {
        Operand::Bit { area, byte, bit } => Some(at(*area, *byte, *bit, DataType::Bool)),
        Operand::Cell {
            area,
            width,
            offset,
        } => {
            let ty = match width {
                Width::Bit => return None,
                Width::Byte => DataType::Byte,
                Width::Word => DataType::Word,
                Width::Dword => DataType::DWord,
            };
            Some(at(*area, *offset, 0, ty))
        }
        Operand::Qualified { db, inner } => place(inner)
            .filter(|place| place.db == 0)
            .map(|place| Place { db: *db, ..place }),
        Operand::Pointer {
            area: Some(area),
            byte,
            bit,
        } => Some(Place {
            db: 0,
            area: *area,
            bit_address: byte * 8 + u32::from(*bit),
            extent: None,
        }),
        Operand::DbMember {
            db, bit_address, ..
        } => Some(Place {
            db: *db,
            area: Area::Db,
            bit_address: *bit_address,
            extent: None,
        }),
        Operand::PointerTo(inner) => place(inner).map(|place| Place {
            extent: None,
            ..place
        }),
        Operand::Any { pointer, ty, count } => place(pointer).map(|place| Place {
            extent: Some((*ty, *count)),
            ..place
        }),
        _ => None,
    }
}

/// A cell written by a name covers one element of the name's type.
/// A pointer constant has one peripheral area (80) for both directions,
/// which the record tells apart (`PIB 256`, `PQB 256`).
fn same_place(decoded: &Operand, written: &Operand, declared: Option<DataType>) -> bool {
    let written = place(written).map(|place| match (place.extent, declared) {
        (Some((_, 1)), Some(ty)) => Place {
            extent: Some((ty, 1)),
            ..place
        },
        _ => place,
    });
    match (place(decoded), written) {
        (Some(decoded), Some(written)) => {
            decoded.db == written.db
                && decoded.area == written.area
                && decoded.bit_address == written.bit_address
                && match (decoded.extent, written.extent) {
                    (Some(decoded), Some(written)) => decoded == written,
                    _ => true,
                }
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        blocks::DbMembers,
        db_values::fixtures::{cat_ptrpath_db1280, cat_ptrpath2_db1286, ptrdb1_db1695},
        instr::{Argument, BlockKind, CallForm},
        interface::Section,
    };

    fn bit(area: Area, byte: u16, bit: u8) -> Operand {
        Operand::Bit { area, byte, bit }
    }

    fn cell(area: Area, width: Width, offset: u16) -> Operand {
        Operand::Cell {
            area,
            width,
            offset,
        }
    }

    fn pointer_to(operand: Operand) -> Operand {
        Operand::PointerTo(Box::new(operand))
    }

    fn any(operand: Operand, ty: DataType, count: u16) -> Operand {
        Operand::Any {
            pointer: Box::new(pointer_to(operand)),
            ty,
            count,
        }
    }

    fn qualified(db: u16, operand: Operand) -> Operand {
        Operand::Qualified {
            db,
            inner: Box::new(operand),
        }
    }

    fn local_interface(space: MemberSpace, base: u16) -> Interface {
        use crate::interface::{LocalRange, Section, SsbEntry};
        let entry = |ty, label: &str, members| SsbEntry {
            ty,
            section: Section::Temp,
            label: label.to_owned(),
            array_len: None,
            capacity: None,
            element_type: None,
            array_bounds: Vec::new(),
            element: None,
            members,
            instance_block: None,
        };
        let record = entry(DataType::Struct, "", vec![entry(DataType::Int, "", vec![])]);
        let mut interface = Interface::default();
        let range = LocalRange {
            bit: None,
            start: base,
            end: base + 2,
            name: "s_s".into(),
            ty: DataType::Struct,
            array: None,
        };
        match space {
            MemberSpace::Local => interface.local_ranges.push(range),
            MemberSpace::Instance => {
                interface.instance_access = Some(crate::interface::InstanceAccess::Absolute);
                interface.fb_formal_ranges.push(range);
            }
            MemberSpace::Pointee => unreachable!("a pointee has no range"),
        }
        interface.add_members(space, &record, "s_s", base, Default::default());
        interface.name_members(
            &std::collections::BTreeMap::new(),
            &std::collections::BTreeMap::from([(
                "s_s".to_owned(),
                [("FIELD0".to_owned(), "s_s.a".to_owned())].into(),
            )]),
        );
        interface
    }

    fn rewrite_local(decoded: Operand, local: WrittenLocal, caller: &Interface) -> String {
        let call = Call {
            target: CallTarget::Block {
                kind: BlockKind::Fc,
                number: 12,
            },
            args: vec![Argument {
                formal: "P".into(),
                actual: decoded,
            }],
            form: CallForm::Parameters,
        };
        let mut instructions = vec![Instr {
            offset: 4,
            bytes: Vec::new(),
            label: None,
            kind: InstrKind::Call(call),
        }];
        let table = NetworkTable {
            code_lengths: vec![20],
            written_calls: vec![vec![WrittenCall {
                stamp: None,
                binding: crate::editor::Binding::Next,
                callee: Callee::Block {
                    kind: BlockKind::Fc,
                    number: 12,
                    instance: None,
                },
                parameters: vec![WrittenParameter {
                    formal: "p".into(),
                    section: Section::In,
                    formal_type: DataType::Pointer,
                    actual: None,
                    declared: None,
                    local: Some(local),
                }],
            }]],
            ..NetworkTable::default()
        };
        written_actuals(&mut instructions, Some(&table), caller, &Blocks::default());
        match &instructions[0].kind {
            InstrKind::Call(call) => call.args[0].actual.to_string(),
            other => panic!("not a call: {other:?}"),
        }
    }

    #[test]
    fn local_record_type_selects_same_address_member_and_requires_address_match() {
        let instance = local_interface(MemberSpace::Instance, 8);
        let local = WrittenLocal {
            space: LocalSpace::Instance,
            bit_address: 8 * 8,
            ty: DataType::Int,
        };
        assert_eq!(
            rewrite_local(
                Operand::Pointer {
                    area: Some(Area::Di),
                    byte: 8,
                    bit: 0
                },
                local,
                &instance
            ),
            "#s_s.a"
        );
        assert_eq!(
            rewrite_local(Operand::Symbol("s_s".into()), local, &instance),
            "#s_s.a"
        );

        let outer = WrittenLocal {
            ty: DataType::Struct,
            ..local
        };
        assert_eq!(
            rewrite_local(Operand::Symbol("s_s".into()), outer, &instance),
            "#s_s"
        );
        let mismatch = WrittenLocal {
            bit_address: 9 * 8,
            ..local
        };
        assert_eq!(
            rewrite_local(Operand::Symbol("s_s".into()), mismatch, &instance),
            "#s_s"
        );
        assert_eq!(
            rewrite_local(
                Operand::Pointer {
                    area: Some(Area::Di),
                    byte: 8,
                    bit: 0
                },
                mismatch,
                &instance
            ),
            "P#DIX 8.0"
        );
    }

    /// A temporary named by the frames pass gives way to the pointer
    /// constant written at its address (probe ptr1 FC 711, `P#L 2.0 INT 1`
    /// for `#t_i`); one elsewhere, or a written name, does not.
    #[test]
    fn a_constant_written_at_a_temporary_replaces_its_name() {
        let caller = local_interface(MemberSpace::Local, 2);
        let parameter = |written| WrittenParameter {
            formal: "p".into(),
            section: Section::In,
            formal_type: DataType::Any,
            actual: Some(WrittenActual::Operand(written)),
            declared: None,
            local: None,
        };
        let symbol = Operand::Symbol("s_s".into());
        let rows = [
            (
                any(bit(Area::L, 2, 0), DataType::Int, 1),
                Some("P#L 2.0 INT 1"),
            ),
            (any(bit(Area::L, 4, 0), DataType::Int, 1), None),
            (any(bit(Area::M, 2, 0), DataType::Int, 1), None),
            (cell(Area::L, Width::Word, 2), None),
        ];
        for (written, expected) in rows {
            let reading = reading(&symbol, &parameter(written), &caller, &Blocks::default());
            assert_eq!(reading.map(|r| r.to_string()).as_deref(), expected);
        }
    }

    /// One FC 12 call with formal `P` of `formal_type` in a one-network
    /// block of 20 bytes, decoded with `decoded` and recorded with `written`
    /// of `declared`.
    fn rewritten(
        decoded: Operand,
        formal_type: DataType,
        written: Option<WrittenActual>,
        declared: Option<DataType>,
        callee: Callee,
        blocks: &Blocks,
    ) -> String {
        let call = Call {
            target: CallTarget::Block {
                kind: BlockKind::Fc,
                number: 12,
            },
            args: vec![Argument {
                formal: "P".to_string(),
                actual: decoded,
            }],
            form: CallForm::Parameters,
        };
        let mut instructions = vec![Instr {
            offset: 4,
            bytes: Vec::new(),
            label: None,
            kind: InstrKind::Call(call),
        }];
        let table = NetworkTable {
            code_lengths: vec![20],
            written_calls: vec![vec![WrittenCall {
                stamp: None,
                binding: crate::editor::Binding::Next,
                callee,
                parameters: vec![WrittenParameter {
                    formal: "p".to_string(),
                    section: Section::In,
                    formal_type,
                    actual: written,
                    declared,
                    local: None,
                }],
            }]],
            ..NetworkTable::default()
        };
        written_actuals(
            &mut instructions,
            Some(&table),
            &Interface::default(),
            blocks,
        );
        match &instructions[0].kind {
            InstrKind::Call(call) => call.args[0].actual.to_string(),
            other => panic!("not a call: {other:?}"),
        }
    }

    #[test]
    fn the_written_form_replaces_an_actual_at_the_same_place() {
        use Area::{Db, M};
        let fc12 = Callee::Block {
            kind: BlockKind::Fc,
            number: 12,
            instance: None,
        };
        let fc13 = Callee::Block {
            kind: BlockKind::Fc,
            number: 13,
            instance: None,
        };
        let db = |db| move |operand| qualified(db, operand);
        let (db1, db6, db7) = (db(1), db(6), db(7));
        let member = |path: &str, bit_address| Operand::DbMember {
            db: 6,
            path: path.into(),
            bit_address,
        };
        let rows = [
            // POINTER formal written as a cell (oracle cat_call2 FC 533).
            (
                pointer_to(bit(M, 12, 0)),
                Some(cell(M, Width::Dword, 12)),
                None,
                fc12,
                "MD 12",
            ),
            // ANY formal written as a one-element pointer (FC 530).
            (
                bit(M, 10, 3),
                Some(any(bit(M, 10, 3), DataType::Bool, 1)),
                None,
                fc12,
                "P#M 10.3 BOOL 1",
            ),
            (
                pointer_to(db1(bit(Db, 2, 3))),
                Some(db1(bit(Db, 2, 3))),
                None,
                fc12,
                "DB1.DBX 2.3",
            ),
            // ANY formal written as an INT member, recorded as its word
            // (oracle cat_nest3 FC 734).
            (
                any(db7(bit(Db, 20, 0)), DataType::Int, 1),
                Some(db7(cell(Db, Width::Word, 20))),
                Some(DataType::Int),
                fc12,
                "DB7.DBW 20",
            ),
            (
                any(db7(bit(Db, 20, 0)), DataType::Int, 1),
                Some(db7(cell(Db, Width::Word, 20))),
                None,
                fc12,
                "P#DB7.DBX 20.0 INT 1",
            ),
            // The pointer constant has one peripheral area, the record the
            // direction (oracle cat_call2 FC 530 `PIB 256`).
            (
                any(bit(Area::P, 256, 0), DataType::Byte, 1),
                Some(cell(Area::Pi, Width::Byte, 256)),
                None,
                fc12,
                "PIB 256",
            ),
            (
                any(bit(Area::P, 256, 0), DataType::Word, 1),
                Some(cell(Area::Pq, Width::Word, 256)),
                None,
                fc12,
                "PQW 256",
            ),
            (
                any(bit(Area::P, 256, 0), DataType::Byte, 1),
                Some(cell(Area::Pi, Width::Byte, 260)),
                None,
                fc12,
                "P#P 256.0 BYTE 1",
            ),
            // A POINTER to where `g` starts in DB 6, written as an address
            // and as a constant (oracle cat_call_fbany FC 776, 773).
            (
                member("g", 16),
                Some(db6(bit(Db, 2, 0))),
                None,
                fc12,
                "DB6.DBX 2.0",
            ),
            (
                member("g", 16),
                Some(pointer_to(db6(bit(Db, 2, 0)))),
                None,
                fc12,
                "DB6.g",
            ),
            (
                member("g", 16),
                Some(db6(bit(Db, 2, 1))),
                None,
                fc12,
                "DB6.g",
            ),
            // A different place, extent, callee or no reading: the decoded
            // actual stays.
            (
                pointer_to(bit(M, 12, 0)),
                Some(cell(M, Width::Dword, 16)),
                None,
                fc12,
                "P#M 12.0",
            ),
            (
                bit(M, 10, 3),
                Some(any(bit(M, 10, 3), DataType::Byte, 1)),
                None,
                fc12,
                "M 10.3",
            ),
            (
                pointer_to(bit(M, 12, 0)),
                Some(cell(M, Width::Dword, 12)),
                None,
                fc13,
                "P#M 12.0",
            ),
            (pointer_to(bit(M, 12, 0)), None, None, fc12, "P#M 12.0"),
        ];
        // The formal's type does not choose among written operands.
        for (decoded, written, declared, callee, expected) in rows {
            let written = written.map(WrittenActual::Operand);
            let blocks = Blocks::default();
            let actual = rewritten(decoded, DataType::Any, written, declared, callee, &blocks);
            assert_eq!(actual, expected);
        }
    }

    /// A pointer or ANY constant into a declared DB reads as the composite
    /// member it covers, else the elementary member or element it starts
    /// as an address, else as written (probe ptrdb1 FC 1697 for POINTER,
    /// FC 1698 for ANY; STEP 7's text).
    #[test]
    fn a_db_constant_reads_as_the_member_it_starts() {
        let fc12 = Callee::Block {
            kind: BlockKind::Fc,
            number: 12,
            instance: None,
        };
        let mut blocks = Blocks::default();
        blocks.insert_data_block(1695, DbMembers::Declared(ptrdb1_db1695().members));
        let at = |byte, bit_number| qualified(1695, bit(Area::Db, byte, bit_number));
        let pointer = |byte, bit_number| pointer_to(at(byte, bit_number));
        let any_at = |byte, bit_number, ty, count| any(at(byte, bit_number), ty, count);
        let member = |path: &str, byte: u32| Operand::DbMember {
            db: 1695,
            path: path.into(),
            bit_address: byte * 8,
        };
        use DataType::{Bool, Byte, Int, Word};
        let rows = [
            // POINTER: a member's start, as decoded by its path or not.
            (
                DataType::Pointer,
                member("b0", 0),
                pointer(0, 0),
                "DB1695.DBX 0.0",
            ),
            (
                DataType::Pointer,
                pointer(5, 0),
                pointer(5, 0),
                "DB1695.DBX 5.0",
            ),
            (
                DataType::Pointer,
                member("x", 12),
                pointer(12, 0),
                "DB1695.DBX 12.0",
            ),
            (
                DataType::Pointer,
                pointer(12, 1),
                pointer(12, 1),
                "DB1695.DBX 12.1",
            ),
            (
                DataType::Pointer,
                member("arr", 4),
                pointer(4, 0),
                "DB1695.arr",
            ),
            (
                DataType::Pointer,
                member("s", 14),
                pointer(14, 0),
                "DB1695.s",
            ),
            // No member starts at 3.0, 13.0 (a gap) or 5.3.
            (
                DataType::Pointer,
                pointer(3, 0),
                pointer(3, 0),
                "P#DB1695.DBX 3.0",
            ),
            (
                DataType::Pointer,
                pointer(13, 0),
                pointer(13, 0),
                "P#DB1695.DBX 13.0",
            ),
            (
                DataType::Pointer,
                pointer(5, 3),
                pointer(5, 3),
                "P#DB1695.DBX 5.3",
            ),
            // ANY: the extent decides.
            (
                DataType::Any,
                any_at(0, 0, Byte, 1),
                any_at(0, 0, Byte, 1),
                "DB1695.DBB 0",
            ),
            (
                DataType::Any,
                any_at(2, 0, Int, 1),
                any_at(2, 0, Int, 1),
                "DB1695.DBW 2",
            ),
            (
                DataType::Any,
                any_at(2, 0, Byte, 2),
                any_at(2, 0, Byte, 2),
                "DB1695.DBW 2",
            ),
            (
                DataType::Any,
                any_at(4, 0, Byte, 1),
                any_at(4, 0, Byte, 1),
                "DB1695.DBB 4",
            ),
            (
                DataType::Any,
                member("arr", 4),
                any_at(4, 0, Byte, 4),
                "DB1695.arr",
            ),
            (
                DataType::Any,
                any_at(10, 0, Word, 1),
                any_at(10, 0, Word, 1),
                "DB1695.DBW 10",
            ),
            (
                DataType::Any,
                any_at(12, 1, Bool, 1),
                any_at(12, 1, Bool, 1),
                "DB1695.DBX 12.1",
            ),
            (
                DataType::Any,
                any_at(14, 0, Int, 1),
                any_at(14, 0, Int, 1),
                "DB1695.s",
            ),
            (
                DataType::Any,
                any_at(5, 0, Word, 1),
                any_at(5, 0, Word, 1),
                "P#DB1695.DBX 5.0 WORD 1",
            ),
            (
                DataType::Any,
                any_at(3, 0, Byte, 1),
                any_at(3, 0, Byte, 1),
                "P#DB1695.DBX 3.0 BYTE 1",
            ),
        ];
        for (formal_type, decoded, written, expected) in rows {
            let written = Some(WrittenActual::Operand(written));
            let actual = rewritten(decoded, formal_type, written, None, fc12, &blocks);
            assert_eq!(actual, expected);
        }
    }

    /// A composite member written by its path is recorded as the ANY of its
    /// extent and reads like that ANY: the member it names, else the
    /// elementary address (oracle cat_ptrpath FC 1296, 1298-1300 and FC
    /// 1318 for the ANY formal, cat_ptrpath2 FC 1333-1334; STEP 7's text).
    #[test]
    fn a_member_path_reads_as_the_member_its_extent_names() {
        let fc12 = Callee::Block {
            kind: BlockKind::Fc,
            number: 12,
            instance: None,
        };
        let mut blocks = Blocks::default();
        blocks.insert_data_block(1280, DbMembers::Declared(cat_ptrpath_db1280().members));
        blocks.insert_data_block(1286, DbMembers::Declared(cat_ptrpath2_db1286().members));
        let at = |db, byte| qualified(db, bit(Area::Db, byte, 0));
        let path =
            |db, byte, count| WrittenActual::MemberPath(any(at(db, byte), DataType::Byte, count));
        let member = |path: &str, byte: u32| Operand::DbMember {
            db: 1280,
            path: path.into(),
            bit_address: byte * 8,
        };
        use DataType::{Any, Pointer, Struct};
        let rows = [
            (
                Pointer,
                pointer_to(at(1280, 16)),
                path(1280, 16, 4),
                "DB1280.s.arr[2].c",
            ),
            (
                Pointer,
                pointer_to(at(1280, 4)),
                path(1280, 4, 8),
                "DB1280.s.arr[1]",
            ),
            (
                Pointer,
                pointer_to(at(1280, 4)),
                path(1280, 4, 16),
                "DB1280.s.arr",
            ),
            (Pointer, member("s", 2), path(1280, 2, 18), "DB1280.s"),
            (
                Pointer,
                pointer_to(at(1286, 8)),
                path(1286, 8, 2),
                "DB1286.st.arr[1].c",
            ),
            (
                Pointer,
                pointer_to(at(1286, 4)),
                path(1286, 4, 6),
                "DB1286.st.arr[1]",
            ),
            // The ANY formal's actual, already the member, stays.
            (
                Any,
                member("s.arr[1]", 4),
                path(1280, 4, 8),
                "DB1280.s.arr[1]",
            ),
            // One byte no composite covers is the byte (`s.y`).
            (
                Pointer,
                pointer_to(at(1280, 3)),
                path(1280, 3, 1),
                "DB1280.DBB 3",
            ),
            // An ANY formal decodes to the pointer form: the short address
            // is the record's, for one element only.
            (
                Any,
                any(at(1280, 3), DataType::Byte, 1),
                path(1280, 3, 1),
                "DB1280.DBB 3",
            ),
            (
                Any,
                any(at(1280, 3), DataType::Byte, 2),
                path(1280, 3, 2),
                "P#DB1280.DBX 3.0 BYTE 2",
            ),
            // Another place: the decoded actual stays.
            (
                Pointer,
                pointer_to(at(1280, 12)),
                path(1280, 4, 8),
                "P#DB1280.DBX 12.0",
            ),
            // A composite formal keeps the member of its own type, though
            // `s.arr[1]` has the extent of BYTE 8 (cf. cat_nest1 FC 707).
            (
                Struct,
                member("s.arr[1].b0", 4),
                path(1280, 4, 8),
                "DB1280.s.arr[1].b0",
            ),
        ];
        for (formal_type, decoded, written, expected) in rows {
            let actual = rewritten(decoded, formal_type, Some(written), None, fc12, &blocks);
            assert_eq!(actual, expected);
        }
    }
}
