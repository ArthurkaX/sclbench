//! The compiler-scratch checks of an STL source.

use super::*;

/// The scratch role of a folded call frame.
#[derive(Clone, Copy, PartialEq, Eq)]
enum CallScratch {
    /// The first compiler scratch cell the frame allocated.
    Cell(u16),
    /// The frame has no local operand at all, so it takes no scratch.
    None,
    /// The role cannot be read from the bytes.
    Unknown,
}

/// A folded pass whose original scratch cell must start at the predicted base.
#[derive(Clone, Copy)]
enum FoldAnchor {
    Call(CallScratch),
    Far(u16),
    Tcparam(u16),
    FormalOpen(u16),
}

/// The predicted base of compiler-owned L cells (bytes) must equal the
/// first scratch cell the original block allocated in every folded call
/// frame, far access or timer/counter parameter access.  A literal L
/// operand left in the source that raises the base would move all those
/// cells.  Each fold's first cell is taken by its role in the original
/// bytes, never as the smallest local that is no actual.
pub(super) fn check_compiler_scratch(
    code: &[u8],
    iface: &Interface,
    table: Option<&NetworkTable>,
    decoded: &[Instr],
) -> Result<(), String> {
    let raw = sclbench_mc7::decode_machine_raw(code, iface, table);
    let raw_instructions = &raw.instructions;
    let mut spans: Vec<&[Instr]> = Vec::with_capacity(decoded.len());
    let mut cursor = 0usize;
    for instruction in decoded {
        let start = instruction.offset;
        let end = start.saturating_add(instruction.bytes.len());
        while cursor < raw_instructions.len() && raw_instructions[cursor].offset < start {
            cursor += 1;
        }
        let from = cursor;
        while cursor < raw_instructions.len() && raw_instructions[cursor].offset < end {
            cursor += 1;
        }
        spans.push(&raw_instructions[from..cursor]);
    }
    let mut anchors: Vec<Option<FoldAnchor>> = Vec::with_capacity(decoded.len());
    let mut needs_layout = false;
    for (instruction, span) in decoded.iter().zip(&spans) {
        let anchor = if instruction.bytes.is_empty() {
            None
        } else if matches!(instruction.kind, InstrKind::Call(_)) && is_folded_call(instruction) {
            match folded_call_scratch(span) {
                CallScratch::Cell(cell) => {
                    needs_layout = true;
                    Some(FoldAnchor::Call(CallScratch::Cell(cell)))
                }
                CallScratch::None => Some(FoldAnchor::Call(CallScratch::None)),
                CallScratch::Unknown => {
                    return Err(format!(
                        "compiler scratch of the folded call at {:#06x} cannot be determined",
                        instruction.offset
                    ));
                }
            }
        } else if let Some(cell) = far_access_scratch(span) {
            if !far_access_is_canonical(span) {
                return Err(format!(
                    "far access at {:#06x} was folded from a noncanonical +AR2 run",
                    instruction.offset
                ));
            }
            needs_layout = true;
            Some(FoldAnchor::Far(cell))
        } else if let Some(cell) = tcparam_scratch(span) {
            needs_layout = true;
            Some(FoldAnchor::Tcparam(cell))
        } else if let Some(cell) = formal_open_scratch(span) {
            needs_layout = true;
            Some(FoldAnchor::FormalOpen(cell))
        } else {
            None
        };
        anchors.push(anchor);
    }
    if !needs_layout {
        return Ok(());
    }
    let slots = iface.locals().ok_or_else(|| {
        "the compiler scratch layout cannot be determined: the temporary layout is unknown"
            .to_owned()
    })?;
    let mut base_bits = slots.iter().map(local_slot_end_bits).max().unwrap_or(0);
    for instruction in decoded {
        match &instruction.kind {
            InstrKind::Op {
                operand: Some(op), ..
            } => scan_direct_l_end(op, &mut base_bits),
            InstrKind::Call(call) => {
                for argument in &call.args {
                    scan_direct_l_end(&argument.actual, &mut base_bits);
                }
            }
            InstrKind::BlockCall { block, .. } => scan_direct_l_end(block, &mut base_bits),
            _ => {}
        }
    }
    let aligned = base_bits.saturating_add(7) & !7;
    for (instruction, anchor) in decoded.iter().zip(&anchors) {
        let Some(anchor) = anchor else {
            continue;
        };
        let (predicted, first) = match anchor {
            FoldAnchor::Call(CallScratch::Cell(first)) => {
                let InstrKind::Call(call) = &instruction.kind else {
                    continue;
                };
                let mut bits = aligned;
                for argument in &call.args {
                    if let Some(end) = actual_local_end_bits(&argument.actual, &slots) {
                        bits = bits.max(end);
                    }
                }
                (bits.saturating_add(7) / 8, *first)
            }
            FoldAnchor::Call(CallScratch::None) => continue,
            FoldAnchor::Far(first) | FoldAnchor::Tcparam(first) | FoldAnchor::FormalOpen(first) => {
                (aligned / 8, *first)
            }
            FoldAnchor::Call(CallScratch::Unknown) => continue,
        };
        if predicted != u32::from(first) {
            return Err(format!(
                "compiler scratch would start at L {predicted}, the block has L {first}"
            ));
        }
    }
    Ok(())
}

/// The first scratch cell of a folded call by its role: the mandatory
/// prelude TAR2 of a multi-instance frame, the AR2 save of a formal-DB
/// frame (followed by the RLO bit and the staged instance word), or for
/// FC/SFC/FB/SFB the lowest cell its prelude or staging allocates.
fn folded_call_scratch(span: &[Instr]) -> CallScratch {
    let Some(opening) = span.first().and_then(|first| first.bytes.get(1)).copied() else {
        return CallScratch::Unknown;
    };
    if matches!(opening, 14 | 16) {
        let mut cells: Vec<u16> = Vec::new();
        if let Some(cell) = span.get(6).and_then(tar2_cell) {
            cells.push(cell);
        }
        if let Some(cell) = inout_transfer_scratch(span) {
            cells.push(cell);
        }
        return cells
            .into_iter()
            .min()
            .map_or(CallScratch::Unknown, CallScratch::Cell);
    }
    if !matches!(opening, 1 | 3 | 7 | 9) {
        return CallScratch::Unknown;
    }
    if matches!(opening, 3 | 9) && formal_db_call_shape(span) {
        return formal_db_call_scratch(span).map_or(CallScratch::Unknown, CallScratch::Cell);
    }
    let Some(call_at) = span
        .iter()
        .position(|instruction| matches!(instruction.kind, InstrKind::BlockCall { .. }))
    else {
        return CallScratch::Unknown;
    };
    if let Some(cell) = span[..call_at].iter().filter_map(local_scratch_cell).min() {
        return CallScratch::Cell(cell);
    }
    if span_has_local_operand(span) {
        CallScratch::Unknown
    } else {
        CallScratch::None
    }
}

/// The prelude shape of a formal-DB call: `= L <rlo>, CDB`, then either
/// `TAR2 LD <save>` before the far run or `L DBW [AR2,P#..]` directly.
fn formal_db_call_shape(span: &[Instr]) -> bool {
    let bit = |instruction: &Instr| {
        matches!(
            &instruction.kind,
            InstrKind::Op {
                mnemonic: Mnemonic::Assign,
                operand: Some(Operand::Bit { area: Area::L, .. }),
            }
        )
    };
    let cdb = |instruction: &Instr| {
        matches!(
            &instruction.kind,
            InstrKind::Op {
                mnemonic: Mnemonic::Cdb,
                operand: None,
            }
        )
    };
    let far = |instruction: &Instr| tar2_cell(instruction).is_some();
    let load = |instruction: &Instr| {
        matches!(
            &instruction.kind,
            InstrKind::Op {
                mnemonic: Mnemonic::L,
                operand: Some(Operand::RegisterIndirect {
                    area: Some(Area::Db),
                    width: Width::Word,
                    register: AddressRegister::Ar2,
                    ..
                }),
            }
        )
    };
    span.get(1).is_some_and(bit)
        && span.get(2).is_some_and(cdb)
        && span
            .get(3)
            .is_some_and(|instruction| far(instruction) || load(instruction))
}

/// The scratch cells a formal-DB FB/SFB frame allocates in order by role:
/// `LD <save>` four bytes, `L <rlo>` at the next byte, `LW <s>` at the word
/// right after it. The guard's anchor is the first cell, `save`.
fn formal_db_call_scratch(span: &[Instr]) -> Option<u16> {
    let rlo = match &span.get(1)?.kind {
        InstrKind::Op {
            mnemonic: Mnemonic::Assign,
            operand:
                Some(Operand::Bit {
                    area: Area::L,
                    byte,
                    bit: 0,
                }),
        } => *byte,
        _ => return None,
    };
    if !matches!(
        &span.get(2)?.kind,
        InstrKind::Op {
            mnemonic: Mnemonic::Cdb,
            operand: None,
        }
    ) {
        return None;
    }
    let mut at = 3usize;
    let mut far = None;
    if let Some(cell) = tar2_cell(span.get(at)?) {
        far = Some(cell);
        at += 1;
        let count = span
            .get(at..)?
            .iter()
            .take_while(|instruction| {
                matches!(
                    &instruction.kind,
                    InstrKind::Op {
                        mnemonic: Mnemonic::AddAr2,
                        operand: Some(Operand::Pointer {
                            area: None,
                            byte: 4090,
                            bit: 0,
                        }),
                    }
                )
            })
            .count();
        if count == 0 {
            return None;
        }
        at += count;
    }
    if !matches!(
        &span.get(at)?.kind,
        InstrKind::Op {
            mnemonic: Mnemonic::L,
            operand: Some(Operand::RegisterIndirect {
                area: Some(Area::Db),
                width: Width::Word,
                register: AddressRegister::Ar2,
                ..
            }),
        }
    ) {
        return None;
    }
    at += 1;
    if let Some(saved) = far {
        let InstrKind::Op {
            mnemonic: Mnemonic::Lar2,
            operand,
        } = &span.get(at)?.kind
        else {
            return None;
        };
        if local_dword_offset(operand.as_ref()) != Some(saved) {
            return None;
        }
        at += 1;
    }
    let word = match &span.get(at)?.kind {
        InstrKind::Op {
            mnemonic: Mnemonic::T,
            operand,
        } => local_word_offset(operand.as_ref())?,
        _ => return None,
    };
    at += 1;
    match &span.get(at)?.kind {
        InstrKind::Op {
            mnemonic: Mnemonic::Opn,
            operand:
                Some(Operand::MemoryIndirect {
                    target: IndirectTarget::Block(BlockKind::Di),
                    via,
                }),
        } if local_word_offset(Some(via)) == Some(word) => {}
        _ => return None,
    }
    at += 1;
    let save = tar2_cell(span.get(at)?)?;
    if far.is_some_and(|saved| saved != save)
        || save.checked_add(4)? != rlo
        || word != rlo.checked_add(1)?
    {
        return None;
    }
    Some(save)
}

/// A local cell a frame prelude or staging allocates before its call: the
/// AR2 save, the saved RLO bit, or a staged local store.
fn local_scratch_cell(instruction: &Instr) -> Option<u16> {
    if let Some(cell) = tar2_cell(instruction) {
        return Some(cell);
    }
    let InstrKind::Op { mnemonic, operand } = &instruction.kind else {
        return None;
    };
    match (mnemonic, operand.as_ref()?) {
        (
            Mnemonic::T,
            Operand::Local { offset, .. }
            | Operand::Cell {
                area: Area::L,
                offset,
                ..
            },
        ) => Some(*offset),
        (
            Mnemonic::Assign,
            Operand::Bit {
                area: Area::L,
                byte,
                ..
            },
        ) => Some(*byte),
        _ => None,
    }
}

fn span_has_local_operand(span: &[Instr]) -> bool {
    span.iter().any(|instruction| match &instruction.kind {
        InstrKind::Op {
            operand: Some(operand),
            ..
        } => operand_has_local(operand),
        InstrKind::Call(call) => call
            .args
            .iter()
            .any(|argument| operand_has_local(&argument.actual)),
        InstrKind::BlockCall { block, .. } => operand_has_local(block),
        _ => false,
    })
}

fn operand_has_local(operand: &Operand) -> bool {
    if direct_l_span(operand).is_some() {
        return true;
    }
    match operand {
        Operand::Qualified { inner, .. }
        | Operand::InRegister { inner, .. }
        | Operand::MemoryIndirect { via: inner, .. } => operand_has_local(inner),
        _ => false,
    }
}

/// The timer/counter input sequence the tcparam fold replaced: its first
/// scratch cell is `T LD t1`.
fn tcparam_scratch(span: &[Instr]) -> Option<u16> {
    let base = open_sequence_base(span)?;
    let base8 = base.checked_add(8)?;
    let target = matches!(
        &span[7].kind,
        InstrKind::Op {
            operand: Some(Operand::MemoryIndirect {
                target: IndirectTarget::TimerCounter(_),
                via,
            }),
            ..
        } if **via
            == Operand::Local {
                width: Width::Word,
                offset: base8,
            }
    );
    target.then_some(base)
}

/// The eight-instruction `T LD; TAK; ...; OPN/op [LW t3]` scratch prefix:
/// t1 at base, t2 at base+4, t3 at base+8, with the instance word read into
/// t3. The final op decides which statement it is.
fn open_sequence_base(span: &[Instr]) -> Option<u16> {
    let [s0, s1, s2, s3, s4, s5, s6, _] = span else {
        return None;
    };
    let base = local_at(s0, Mnemonic::T, Width::Dword)?;
    let base4 = base.checked_add(4)?;
    let base8 = base.checked_add(8)?;
    let tak = matches!(
        &s1.kind,
        InstrKind::Op {
            mnemonic: Mnemonic::Tak,
            operand: None,
        }
    );
    let load_formal = matches!(
        &s3.kind,
        InstrKind::Op {
            mnemonic: Mnemonic::L,
            operand: Some(Operand::RegisterIndirect {
                area: Some(Area::Di),
                width: Width::Word,
                register: AddressRegister::Ar2,
                bit: 0,
                ..
            }),
        }
    );
    let right_cells = local_at(s2, Mnemonic::T, Width::Dword) == Some(base4)
        && local_at(s4, Mnemonic::T, Width::Word) == Some(base8)
        && local_at(s5, Mnemonic::L, Width::Dword) == Some(base4)
        && local_at(s6, Mnemonic::L, Width::Dword) == Some(base);
    (tak && load_formal && right_cells).then_some(base)
}

fn local_at(instruction: &Instr, mnemonic: Mnemonic, width: Width) -> Option<u16> {
    let InstrKind::Op {
        mnemonic: found,
        operand: Some(operand),
    } = &instruction.kind
    else {
        return None;
    };
    (*found == mnemonic)
        .then(|| local_width_offset(Some(operand), width))
        .flatten()
}

fn local_width_offset(operand: Option<&Operand>, width: Width) -> Option<u16> {
    match operand? {
        Operand::Local {
            width: found,
            offset,
        }
        | Operand::Cell {
            area: Area::L,
            width: found,
            offset,
        } if *found == width => Some(*offset),
        _ => None,
    }
}

/// The scratch anchor of the folded `OPN #formal` expansion: its first cell
/// is t1, the first local double word of the eight-instruction sequence.
fn formal_open_scratch(span: &[Instr]) -> Option<u16> {
    let base = open_sequence_base(span)?;
    let base8 = base.checked_add(8)?;
    let target = matches!(
        &span[7].kind,
        InstrKind::Op {
            mnemonic: Mnemonic::Opn,
            operand: Some(Operand::MemoryIndirect {
                target: IndirectTarget::Block(BlockKind::Db),
                via,
            }),
        } if local_word_offset(Some(via)) == Some(base8)
    );
    target.then_some(base)
}

fn local_slot_end_bits(slot: &LocalSlot) -> u32 {
    match slot.bit {
        Some(bit) => u32::from(slot.byte) * 8 + u32::from(bit) + 1,
        None => u32::from(slot.end) * 8,
    }
}

fn width_bytes(width: Width) -> u16 {
    match width {
        Width::Bit | Width::Byte => 1,
        Width::Word => 2,
        Width::Dword => 4,
    }
}

fn width_bits(width: Width) -> u32 {
    match width {
        Width::Bit => 1,
        Width::Byte => 8,
        Width::Word => 16,
        Width::Dword => 32,
    }
}

fn direct_l_span(operand: &Operand) -> Option<(u16, u16)> {
    match operand {
        Operand::Local { width, offset } => {
            Some((*offset, offset.checked_add(width_bytes(*width))?))
        }
        Operand::LocalName { offset } => Some((*offset, offset.checked_add(1)?)),
        Operand::Cell {
            area: Area::L,
            width,
            offset,
        } => Some((*offset, offset.checked_add(width_bytes(*width))?)),
        Operand::Bit {
            area: Area::L,
            byte,
            ..
        } => Some((*byte, byte.checked_add(1)?)),
        _ => None,
    }
}

fn scan_direct_l_end(operand: &Operand, end: &mut u32) {
    if let Some((_, finish)) = direct_l_span(operand) {
        *end = (*end).max(u32::from(finish) * 8);
        return;
    }
    match operand {
        Operand::Qualified { inner, .. }
        | Operand::InRegister { inner, .. }
        | Operand::MemoryIndirect { via: inner, .. } => scan_direct_l_end(inner, end),
        _ => {}
    }
}

fn actual_local_end_bits(operand: &Operand, slots: &[LocalSlot]) -> Option<u32> {
    match operand {
        Operand::Local { width, offset } => Some(u32::from(*offset) * 8 + width_bits(*width)),
        Operand::LocalName { offset } => Some(u32::from(*offset) * 8 + 1),
        Operand::Cell {
            area: Area::L,
            width,
            offset,
        } => Some(u32::from(*offset) * 8 + width_bits(*width)),
        Operand::Bit {
            area: Area::L,
            byte,
            bit,
        } => Some(u32::from(*byte) * 8 + u32::from(*bit) + 1),
        Operand::Symbol(name) | Operand::Composite { root: name, .. } => {
            let name = name.strip_prefix('#').unwrap_or(name);
            let root = name.split(['.', '[']).next()?;
            let slot = slots.iter().find(|slot| slot.name == root)?;
            Some(local_slot_end_bits(slot))
        }
        Operand::Qualified { inner, .. } | Operand::InRegister { inner, .. } => {
            actual_local_end_bits(inner, slots)
        }
        _ => None,
    }
}

fn is_folded_call(instruction: &Instr) -> bool {
    matches!(
        instruction.bytes.as_slice(),
        [0x10, 1 | 3 | 7 | 9 | 14 | 16, ..]
    )
}

fn local_dword_offset(operand: Option<&Operand>) -> Option<u16> {
    match operand? {
        Operand::Local {
            width: Width::Dword,
            offset,
        }
        | Operand::Cell {
            area: Area::L,
            width: Width::Dword,
            offset,
        } => Some(*offset),
        _ => None,
    }
}

/// The `T LW t` cell of the in/out member transfer in a multi-instance
/// frame (`L DBW [AR2,off]; T LW t; OPN DI [LW t]; ...`): a compiler
/// scratch word allocated after the frame prelude.
fn inout_transfer_scratch(span: &[Instr]) -> Option<u16> {
    span.windows(3).find_map(|window| {
        let [load, store, open] = window else {
            return None;
        };
        let InstrKind::Op {
            mnemonic: Mnemonic::L,
            operand:
                Some(Operand::RegisterIndirect {
                    area: Some(Area::Db),
                    width: Width::Word,
                    register: AddressRegister::Ar2,
                    bit: 0,
                    ..
                }),
        } = &load.kind
        else {
            return None;
        };
        let InstrKind::Op {
            mnemonic: Mnemonic::T,
            operand: Some(store),
        } = &store.kind
        else {
            return None;
        };
        let temp = local_word_offset(Some(store))?;
        let InstrKind::Op {
            mnemonic: Mnemonic::Opn,
            operand:
                Some(Operand::MemoryIndirect {
                    target: IndirectTarget::Block(BlockKind::Di),
                    via,
                }),
        } = &open.kind
        else {
            return None;
        };
        (local_word_offset(Some(via)) == Some(temp)).then_some(temp)
    })
}

fn local_word_offset(operand: Option<&Operand>) -> Option<u16> {
    match operand? {
        Operand::Local {
            width: Width::Word,
            offset,
        }
        | Operand::Cell {
            area: Area::L,
            width: Width::Word,
            offset,
        } => Some(*offset),
        _ => None,
    }
}

fn tar2_cell(instruction: &Instr) -> Option<u16> {
    match &instruction.kind {
        InstrKind::Op {
            mnemonic: Mnemonic::Tar2,
            operand,
        } => local_dword_offset(operand.as_ref()),
        _ => None,
    }
}

fn far_access_scratch(span: &[Instr]) -> Option<u16> {
    if span.len() < 4 {
        return None;
    }
    let first = tar2_cell(span.first()?)?;
    let last = span.last()?;
    match &last.kind {
        InstrKind::Op {
            mnemonic: Mnemonic::Lar2,
            operand,
        } if local_dword_offset(operand.as_ref()) == Some(first) => Some(first),
        _ => None,
    }
}

/// A named far access is only the one-statement source when every step of
/// its run is `+AR2 P#4090.0`; any other step is a literal listing fold the
/// STL compiler would write differently.
fn far_access_is_canonical(span: &[Instr]) -> bool {
    if span.len() < 4 {
        return false;
    }
    span[1..span.len() - 2].iter().all(|instruction| {
        matches!(
            &instruction.kind,
            InstrKind::Op {
                mnemonic: Mnemonic::AddAr2,
                operand: Some(Operand::Pointer {
                    area: None,
                    byte: 4090,
                    bit: 0,
                }),
            }
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use sclbench_mc7::Blocks;

    fn bytes(text: &str) -> Vec<u8> {
        text.split_whitespace()
            .map(|byte| u8::from_str_radix(byte, 16).unwrap())
            .collect()
    }

    fn temp_caller() -> Interface {
        let mut iface = Interface::from_ssbpart(&[
            0x01, 0x00, 0x00, 0x10, 0x00, 0x00, 0x00, 0x05, 0x01, 0x05, 0x01, 0x05, 0x02, 0x01,
            0x02, 0x05, 0x05, 0x01, 0x05, 0x01, 0x05, 0x05, 0x05, 0x00,
        ]);
        iface.apply_declaration_text(
            "VAR_INPUT\na : INT;\nb : INT;\nEND_VAR\nVAR_OUTPUT\nres : INT;\nx : BOOL;\n\
             END_VAR\nVAR_TEMP\nv1 : INT;\ng1 : BOOL;\ng2 : BOOL;\nv2 : INT;\nEND_VAR\n",
        );
        iface
    }

    fn scratch_guard(code: &str) -> Result<(), String> {
        let callee = Interface::from_ssbpart(&[1, 0, 0, 2, 0, 0, 0, 4, 2]);
        let callees = Blocks::from([(BlockKind::Fc, 220, callee)]);
        let caller = temp_caller();
        let bytes = bytes(code);
        let decoded = sclbench_mc7::decode_code(&bytes, &caller, &callees, None);
        check_compiler_scratch(&bytes, &caller, None, &decoded.instructions)
    }

    /// The guard refuses a base the folded source would move, allows a
    /// literal that stays within the declared temporaries, and shames the
    /// moved base by expected and original numbers.
    #[test]
    fn the_scratch_guard_compares_the_predicted_base_with_the_original() {
        let frame = |tail: &str| {
            format!(
                "10 01 41 60 00 56 FE 6F 00 06 \
                 3D DC 70 0B 00 04 87 00 00 C0 \
                 FE 6B 00 06 7E 62 00 18 FE 0A 7F D0 BE 5E 00 40 FE 6B 00 06 10 02 {tail}"
            )
        };
        assert_eq!(scratch_guard(&frame("")), Ok(()));
        assert_eq!(scratch_guard(&frame("7E 62 00 04")), Ok(()));
        assert_eq!(
            scratch_guard(&frame("7E 62 00 08")),
            Err("compiler scratch would start at L 10, the block has L 6".into())
        );
    }

    fn scratch_guard_with(code: &str, caller: &Interface, callees: &Blocks) -> Result<(), String> {
        let bytes = bytes(code);
        let decoded = sclbench_mc7::decode_code(&bytes, caller, callees, None);
        check_compiler_scratch(&bytes, caller, None, &decoded.instructions)
    }

    fn word_fc() -> Blocks {
        // One FC formal IN : WORD.
        let callee = Interface::from_ssbpart(&[1, 0, 0, 2, 0, 0, 0, 4, 1]);
        Blocks::from([(BlockKind::Fc, 220, callee)])
    }

    /// A member at L 4100.0 in an FB instance, with the timer formals the
    /// tcparam fold expects and three temporary INTs ending at L 6.
    fn far_member_interface() -> Interface {
        let mut iface = Interface::from_ssbpart(&[
            1, 0, 0, 11, 0, 0, 0, // header, 11 bytes of entries
            0x10, 1, 1, 0, 0, 3, 0x10, 2, 1, // IN0 ARRAY [0..4099] OF BYTE
            1, 1, // IN1 : BOOL at byte 4100
        ]);
        iface.instance_access = Some(sclbench_mc7::InstanceAccess::Ar2Relative);
        iface
    }

    fn tcparam_interface() -> Interface {
        let mut iface = Interface::from_ssbpart(&[
            1, 0, 0, 18, 0, 0, 0, // header, 18 bytes of entries
            1, 1, // IN0 : BOOL
            0x1d, 1, // IN1 : TIMER at instance byte 2
            0x1c, 1, // IN2 : COUNTER at instance byte 4
            0x0c, 1, // IN3 : S5TIME
            4, 1, // IN4 : WORD
            4, 2, // OUT0 : WORD
            5, 5, 5, 5, 5, 5, // three TEMP INTs, ending at L 6
        ]);
        iface.instance_access = Some(sclbench_mc7::InstanceAccess::Ar2Relative);
        iface
    }

    /// The listing keeps a named far access folded even when its raw step is
    /// not P#4090.0; the STL source refuses it with the noncanonical reason.
    /// A canonical run still passes the source guard.
    #[test]
    fn a_noncanonical_far_access_is_refused_as_source() {
        let iface = far_member_interface();
        let callees = Blocks::default();
        let guard = |step: &str| {
            let code = format!("FE 6F 00 00 {step} FE 6B 00 00");
            let bytes = bytes(&code);
            let decoded = sclbench_mc7::decode_code(&bytes, &iface, &callees, None);
            assert_eq!(decoded.instructions.len(), 1, "{code}");
            let text = decoded.instructions[0].text();
            assert!(text.starts_with("= #"), "{text}");
            assert!(!text.contains("+AR2"), "{text}");
            check_compiler_scratch(&bytes, &iface, None, &decoded.instructions)
        };
        assert_eq!(guard("FE 0A 7F D0 79 DA 00 50"), Ok(()));
        for step in ["FE 0A 7F C8 79 DA 00 58", "FE 0A 7F FF 79 DA 00 21"] {
            assert_eq!(
                guard(step),
                Err("far access at 0x0000 was folded from a noncanonical +AR2 run".into()),
                "{step}"
            );
        }
    }

    /// The scratch of a folded timer/counter parameter access is its
    /// `T LD t1`; a literal L past the temporaries moves the predicted base
    /// and refuses the block.
    #[test]
    fn tcparam_folds_check_their_first_scratch_cell() {
        let caller = tcparam_interface();
        let callees = Blocks::default();
        let sequence = "7E 67 00 06 70 02 7E 67 00 0A BE 5A 00 10 \
                        7E 66 00 0E 7E 63 00 0A 7E 63 00 06 BF 60 00 0E";
        let bytes = bytes(sequence);
        let decoded = sclbench_mc7::decode_code(&bytes, &caller, &callees, None);
        assert_eq!(decoded.instructions.len(), 1);
        assert_eq!(decoded.instructions[0].text(), "A #IN1");
        assert_eq!(scratch_guard_with(sequence, &caller, &callees), Ok(()));
        assert_eq!(
            scratch_guard_with(&format!("{sequence} 7E 62 00 08"), &caller, &callees),
            Err("compiler scratch would start at L 10, the block has L 6".into())
        );
    }

    fn formal_open_interface() -> Interface {
        let mut iface = Interface::from_ssbpart(&[
            1, 0, 0, 0x0c, 0, 0, 0, // 12 bytes: two words, BLOCK_DB, three TEMP INTs
            5, 1, 4, 1, 0x19, 1, 5, 5, 5, 5, 5, 5,
        ]);
        iface.instance_access = Some(sclbench_mc7::InstanceAccess::Ar2Relative);
        iface
    }

    fn formal_open_sequence(base: u16, off: u16) -> String {
        let word = |value: u16| format!("{:02X} {:02X}", value >> 8, value & 0xff);
        let base4 = base + 4;
        let base8 = base + 8;
        let off = off * 8;
        format!(
            "7E 67 {} 70 02 7E 67 {} BE 5A {} 7E 66 {} 7E 63 {} 7E 63 {} FB 68 {}",
            word(base),
            word(base4),
            word(off),
            word(base8),
            word(base4),
            word(base),
            word(base8)
        )
    }

    /// The folded `OPN #formal` expansion anchors the guard on its first
    /// scratch cell t1, by role, and compares it with the predicted base.
    #[test]
    fn formal_open_folds_check_their_first_scratch_cell() {
        let caller = formal_open_interface();
        let callees = Blocks::default();
        let sequence = formal_open_sequence(6, 4);
        let encoded = bytes(&sequence);
        let decoded = sclbench_mc7::decode_code(&encoded, &caller, &callees, None);
        assert_eq!(decoded.instructions.len(), 1);
        assert!(decoded.instructions[0].text().starts_with("OPN #"));
        let raw = sclbench_mc7::decode_machine_raw(&encoded, &caller, None);
        assert_eq!(formal_open_scratch(&raw.instructions), Some(6));
        assert_eq!(scratch_guard_with(&sequence, &caller, &callees), Ok(()));
        assert_eq!(
            scratch_guard_with(&format!("{sequence} 7E 62 00 14"), &caller, &callees),
            Err("compiler scratch would start at L 22, the block has L 6".into())
        );
        let wrong_anchor = formal_open_sequence(8, 4);
        assert_eq!(
            scratch_guard_with(&wrong_anchor, &caller, &callees),
            Err("compiler scratch would start at L 6, the block has L 8".into())
        );
        let wrong_target = bytes(&sequence.replace("FB 68 00 0E", "FB 69 00 0E"));
        let raw = sclbench_mc7::decode_machine_raw(&wrong_target, &caller, None);
        assert_eq!(formal_open_scratch(&raw.instructions), None);
    }

    /// A raw LW inside a declared temporary's field or array element is an
    /// actual, not compiler scratch: it must not become the first scratch
    /// cell and cause a false refusal.
    #[test]
    fn raw_locals_inside_composite_actuals_are_not_scratch() {
        let callees = word_fc();
        let mut fields = Interface::from_ssbpart(&[
            1, 0, 0, 7, 0, 0, 0, // header, 7 bytes
            0x11, 5, 2, // TEMP0 : STRUCT
            5, 5, // a : INT at byte 0
            4, 5, // w : WORD at byte 2
        ]);
        fields.apply_declaration_text(
            "VAR_TEMP\n buf : STRUCT\n  a : INT;\n  w : WORD;\n END_STRUCT;\nEND_VAR\n",
        );
        let field_frame = "10 01 41 60 00 08 FE 6F 00 04 \
                           7E 62 00 02 7E 66 00 09 \
                           3D DC 70 0B 00 04 87 00 00 48 \
                           FE 6B 00 04 10 02";
        let decoded = sclbench_mc7::decode_code(&bytes(field_frame), &fields, &callees, None);
        assert!(decoded.instructions[0].text().contains("#buf.w"));
        assert_eq!(scratch_guard_with(field_frame, &fields, &callees), Ok(()));

        let mut array = Interface::from_ssbpart(&[
            1, 0, 0, 9, 0, 0, 0, // header, 9 bytes
            0x10, 5, 1, 1, 0, 3, 0, 5, 5, // TEMP0 : ARRAY [1..3] OF INT
        ]);
        array.apply_declaration_text("VAR_TEMP\n a : ARRAY [1..3] OF INT;\nEND_VAR\n");
        let array_frame = "10 01 41 60 00 0A FE 6F 00 06 \
                           7E 62 00 02 7E 66 00 0B \
                           3D DC 70 0B 00 04 87 00 00 58 \
                           FE 6B 00 06 10 02";
        let decoded = sclbench_mc7::decode_code(&bytes(array_frame), &array, &callees, None);
        assert!(decoded.instructions[0].text().contains("#a[2]"));
        assert_eq!(scratch_guard_with(array_frame, &array, &callees), Ok(()));
    }

    /// A folded call with a local operand but no scratch role refuses with
    /// the unknown-layout reason instead of being skipped.
    #[test]
    fn an_unknown_call_scratch_refuses() {
        let callee = Interface::from_ssbpart(&[1, 0, 0, 2, 0, 0, 0, 4, 2]);
        let callees = Blocks::from([(BlockKind::Fc, 220, callee)]);
        let caller = temp_caller();
        let frame = "10 01 3D DC 70 0B 00 04 87 00 00 C0 \
                     7E 62 00 18 BE 5E 00 00 10 02";
        let decoded = sclbench_mc7::decode_code(&bytes(frame), &caller, &callees, None);
        assert_eq!(decoded.instructions.len(), 1);
        assert!(decoded.instructions[0].text().starts_with("CALL FC 220"));
        assert_eq!(
            scratch_guard_with(frame, &caller, &callees),
            Err("compiler scratch of the folded call at 0x0000 cannot be determined".into())
        );
    }

    /// A folded call with no local operand takes no scratch and is skipped.
    #[test]
    fn a_scratch_free_call_is_proven() {
        let callees = Blocks::default();
        let code = "10 01 3D DC 70 0B 00 02 10 02";
        assert_eq!(
            scratch_guard_with(code, &Interface::default(), &callees),
            Ok(())
        );
    }
    /// The new in/out member transfer's word scratch cell is read from its
    /// role, not as the smallest local operand.
    #[test]
    fn the_in_out_transfer_scratch_cell_is_found_by_its_role() {
        let transfer = bytes(
            "BE 4A 00 00 7E 66 00 3D FB 69 00 3D BE 4B 00 10 FE 04 FB 7C \
             FB 10 00 01 FB 7C FB 69 00 3A 79 DA 01 40",
        );
        let raw = sclbench_mc7::decode_machine_raw(&transfer, &Interface::default(), None);
        assert_eq!(inout_transfer_scratch(&raw.instructions), Some(0x3D));
        let other = bytes(
            "BE 4A 00 00 7E 66 00 3D FB 69 00 3F BE 4B 00 10 FE 04 FB 7C \
             FB 10 00 01 FB 7C FB 69 00 3A 79 DA 01 40",
        );
        let raw = sclbench_mc7::decode_machine_raw(&other, &Interface::default(), None);
        assert_eq!(inout_transfer_scratch(&raw.instructions), None);
    }
    /// A formal-DB frame's scratch cells are its AR2 save, RLO bit and word
    /// staging in that allocation order: save at base, rlo at base+4.0,
    /// word at base+5.
    #[test]
    fn the_formal_db_call_scratch_cells_are_found_by_role() {
        let frame =
            bytes("10 09 41 60 00 46 FB 7C BE 4A 00 40 7E 66 00 47 FB 69 00 47 FE 6F 00 42");
        let raw = sclbench_mc7::decode_machine_raw(&frame, &Interface::default(), None);
        assert_eq!(formal_db_call_scratch(&raw.instructions), Some(66));
        assert!(formal_db_call_shape(&raw.instructions));
        let wrong_order =
            bytes("10 09 41 60 00 46 FB 7C BE 4A 00 40 7E 66 00 47 FB 69 00 47 FE 6F 00 40");
        let raw = sclbench_mc7::decode_machine_raw(&wrong_order, &Interface::default(), None);
        assert_eq!(formal_db_call_scratch(&raw.instructions), None);
        let wrong_word =
            bytes("10 09 41 60 00 46 FB 7C BE 4A 00 40 7E 66 00 48 FB 69 00 47 FE 6F 00 42");
        let raw = sclbench_mc7::decode_machine_raw(&wrong_word, &Interface::default(), None);
        assert_eq!(formal_db_call_scratch(&raw.instructions), None);
    }

    /// A formal-DB call frame's scratch starts at its saved AR2 cell;
    /// its RLO bit and staged instance word follow the allocation order.
    #[test]
    fn a_formal_db_call_frame_checks_its_scratch_by_role() {
        let mut record = vec![1, 0, 0, 76, 0, 0, 0];
        for _ in 0..4 {
            record.extend([0x05, 0x01]);
        }
        record.extend([0x19, 0x01]);
        for _ in 0..33 {
            record.extend([0x05, 0x05]);
        }
        let mut caller = Interface::from_ssbpart(&record);
        caller.instance_access = Some(sclbench_mc7::InstanceAccess::Ar2Relative);
        let callee = Interface::from_ssbpart(&[1, 0, 0, 2, 0, 0, 0, 5, 1]);
        let callees = Blocks::from([(BlockKind::Fb, 200, callee)]);
        let frame = "10 03 41 60 00 46 FB 7C BE 4A 00 40 7E 66 00 47 \
                     FB 69 00 47 FE 6F 00 42 30 03 00 05 7E 56 00 00 \
                     FE 0B 84 00 00 00 75 C8 FE 6B 00 42 FB 7C 10 04";
        let code = bytes(frame);
        let decoded = sclbench_mc7::decode_code(&code, &caller, &callees, None);
        assert_eq!(decoded.instructions.len(), 1);
        assert_eq!(
            decoded.instructions[0].text(),
            "CALL FB 200 , #IN4 (\nIN0 := 5)"
        );
        assert_eq!(
            check_compiler_scratch(&code, &caller, None, &decoded.instructions),
            Ok(())
        );
        // RLO not right after the saved AR2 refuses the fold, so the
        // frame stays a raw BLD 3 and the guard has no anchor to read.
        let bad = bytes(
            "10 03 41 60 00 48 FB 7C BE 4A 00 40 7E 66 00 47 \
             FB 69 00 47 FE 6F 00 42 30 03 00 05 7E 56 00 00 \
             FE 0B 84 00 00 00 75 C8 FE 6B 00 42 FB 7C 10 04",
        );
        let decoded = sclbench_mc7::decode_code(&bad, &caller, &callees, None);
        assert_eq!(raw_call_frame(&decoded.instructions), Some(0));
    }
}
