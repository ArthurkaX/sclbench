use crate::{
    blocks::Blocks,
    composite::collapse_composite_access,
    flow::{RegisterFacts, register_facts},
    instr::*,
    interface::*,
    labels::{resolve_jumps, stored_labels},
    names::name_operands,
    network::*,
    opcode::*,
    written_actuals::written_actuals,
};
use std::collections::BTreeMap;

/// Decode safely: unknown and truncated encodings are preserved as Unknown.
pub fn decode(code: &[u8], iface: &Interface) -> Vec<Instr> {
    decode_with_calls(code, iface, &Blocks::default())
}

pub fn decode_with_calls(code: &[u8], iface: &Interface, blocks: &Blocks) -> Vec<Instr> {
    decode_with_network_table(code, iface, blocks, None)
}

/// Bytes → typed instructions → call frames → jump labels → composite-access
/// collapse → `OPN DB` fusion → written actuals → interface names. The names
/// come last: every pass before them matches addresses, never rendered names.
pub fn decode_with_network_table(
    code: &[u8],
    iface: &Interface,
    blocks: &Blocks,
    network_table: Option<&NetworkTable>,
) -> Vec<Instr> {
    decode_code(code, iface, blocks, network_table).instructions
}

/// The instructions of a code subblock together with the bytes no
/// instruction carries, so that every byte is accounted for
/// (`DecodedCode::coverage_faults`).
pub fn decode_code(
    code: &[u8],
    iface: &Interface,
    blocks: &Blocks,
    network_table: Option<&NetworkTable>,
) -> DecodedCode {
    let (mut decoded, body_len) = scan_code(code, iface, network_table);
    if let Some(body_len) = body_len {
        let (instructions, statement_spans) = passes(
            decoded.instructions,
            body_len,
            iface,
            blocks,
            network_table,
            &decoded.registers,
        );
        decoded.instructions = instructions;
        decoded.statement_spans = statement_spans;
    }
    decoded
}

/// The scanned instructions before any pass: what the machine executes, for
/// a consumer that reads the code rather than shows it (the lifter). Jumps
/// keep their encoded distance (`Instr::jump_target`), call frames stay
/// unfolded, operands stay addresses (`Operand::Local`, `ParameterRef`), no
/// labels or names are set. The one pass it takes is the far instance
/// access (`far_access`): its four or more instructions are one access to
/// the instance address past the reach of `[AR2,P#y]`. The coverage invariant holds
/// as for `decode_code`.
pub fn decode_machine(
    code: &[u8],
    iface: &Interface,
    network_table: Option<&NetworkTable>,
) -> DecodedCode {
    let mut decoded = decode_machine_raw(code, iface, network_table);
    let instructions = std::mem::take(&mut decoded.instructions);
    let (instructions, statement_spans) = crate::far_access::fold_far_accesses(
        instructions,
        iface,
        &decoded.registers,
        crate::far_access::Fold::Addressed,
        &[],
    );
    decoded.instructions = instructions;
    decoded.statement_spans = statement_spans;
    decoded
}

/// [`decode_machine`] with the far instance access left raw too: the
/// instructions exactly as scanned, with their local operands, for a
/// caller that reads the compiler's scratch cells rather than shows code.
pub fn decode_machine_raw(
    code: &[u8],
    iface: &Interface,
    network_table: Option<&NetworkTable>,
) -> DecodedCode {
    let (mut decoded, body_len) = scan_code(code, iface, network_table);
    if let Some(body_len) = body_len {
        decoded.labels = stored_labels(&decoded.instructions, body_len, network_table);
    }
    decoded
}

/// The scan with its hidden ranges and register facts, and the length of
/// the executable body the passes work on; `None` for an explicit `BE`,
/// which no pass touches.
fn scan_code(
    code: &[u8],
    iface: &Interface,
    network_table: Option<&NetworkTable>,
) -> (DecodedCode, Option<usize>) {
    let (body, trailing_be) = match strip_terminators(code, network_table) {
        Body::ExplicitBe => {
            let decoded = DecodedCode {
                instructions: vec![Instr::op(0, code.to_vec(), mn!("BE"), None)],
                hidden: Vec::new(),
                registers: RegisterFacts::default(),
                labels: BTreeMap::new(),
                statement_spans: vec![1],
            };
            return (decoded, None);
        }
        Body::Code { code, trailing_be } => (code, trailing_be),
    };
    let Scan {
        out: instructions,
        mut hidden,
        ..
    } = scan(body, trailing_be, iface);
    if body.len() < code.len() {
        hidden.push(HiddenBytes {
            offset: body.len(),
            len: code.len() - body.len(),
            kind: HiddenKind::EndMarker,
        });
    }
    let registers = register_facts(&instructions, body.len());
    let statement_spans = vec![1; instructions.len()];
    let decoded = DecodedCode {
        instructions,
        hidden,
        registers,
        labels: BTreeMap::new(),
        statement_spans,
    };
    (decoded, Some(body.len()))
}

/// Bytes of a code subblock that no instruction carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HiddenBytes {
    pub offset: usize,
    pub len: usize,
    pub kind: HiddenKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HiddenKind {
    /// The block-end word `BLD 2`/`BLD 8` after a call outside a frame,
    /// which STL shows as part of the call (`Scan::call_epilogue`).
    CallEpilogue,
    /// The `65 00` end markers after the code that no network owns
    /// (`strip_terminators`).
    EndMarker,
}

/// Bytes of the code that no instruction or hidden range carries, or that
/// two of them carry: either means a pass lost or duplicated bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CoverageFault {
    Gap { offset: usize, len: usize },
    Overlap { offset: usize, len: usize },
}

#[derive(Clone)]
pub struct DecodedCode {
    pub instructions: Vec<Instr>,
    /// For each instruction, the stored statement lines it replaces: more
    /// than one for a handwritten folded far access whose raw statements
    /// each count.
    pub statement_spans: Vec<usize>,
    pub hidden: Vec<HiddenBytes>,
    /// The address registers before each scanned instruction, by offset;
    /// a folded instruction starts at the offset of its first word.
    pub registers: RegisterFacts,
    /// The label names STEP 7 stored for the jump targets, by target
    /// offset; set by `decode_machine`, whose jumps keep their distances.
    pub labels: BTreeMap<usize, String>,
}

impl DecodedCode {
    /// Where the instructions and hidden ranges fail to tile `0..code_len`
    /// exactly once.
    pub fn coverage_faults(&self, code_len: usize) -> Vec<CoverageFault> {
        let mut spans: Vec<(usize, usize)> = self
            .instructions
            .iter()
            .map(|i| (i.offset, i.bytes.len()))
            .chain(self.hidden.iter().map(|h| (h.offset, h.len)))
            .filter(|&(_, len)| len > 0)
            .collect();
        spans.sort_unstable();
        let mut faults = Vec::new();
        let mut covered = 0;
        for (offset, len) in spans {
            let end = offset.saturating_add(len);
            if offset > covered {
                faults.push(CoverageFault::Gap {
                    offset: covered,
                    len: offset - covered,
                });
            } else if offset < covered {
                faults.push(CoverageFault::Overlap {
                    offset,
                    len: end.min(covered) - offset,
                });
            }
            covered = covered.max(end);
        }
        if covered < code_len {
            faults.push(CoverageFault::Gap {
                offset: covered,
                len: code_len - covered,
            });
        } else if covered > code_len {
            faults.push(CoverageFault::Overlap {
                offset: code_len,
                len: covered - code_len,
            });
        }
        faults
    }
}

/// The passes over the scanned instructions, names last.
fn passes(
    instructions: Vec<Instr>,
    code_len: usize,
    iface: &Interface,
    blocks: &Blocks,
    network_table: Option<&NetworkTable>,
    registers: &RegisterFacts,
) -> (Vec<Instr>, Vec<usize>) {
    let landings = crate::frames::Landings::of(&instructions);
    let written = crate::frames::written::WrittenFormals::of(network_table, &instructions);
    let instructions = crate::frames::fc::fold_fc_frames(
        instructions,
        iface,
        blocks,
        &written,
        &landings,
        registers,
    );
    let mut instructions =
        crate::frames::fb::fold_fb_frames(instructions, iface, blocks, &written, &landings);
    crate::frames::unfolded_frame_words(&mut instructions);
    resolve_jumps(&mut instructions, code_len, network_table);
    let instructions = crate::tcparam::fold(instructions, iface);
    let instructions = collapse_composite_access(instructions, iface);
    let mut instructions = crate::open_db::fuse_open_db(instructions, network_table);
    written_actuals(&mut instructions, network_table, iface, blocks);
    let network_starts = network_table.map(NetworkTable::starts).unwrap_or_default();
    let (instructions, far_spans) = crate::far_access::fold_far_accesses(
        instructions,
        iface,
        registers,
        crate::far_access::Fold::Named,
        &network_starts,
    );
    let far_map: BTreeMap<(usize, usize), usize> = instructions
        .iter()
        .zip(far_spans)
        .filter_map(|(instruction, span)| {
            (span > 1).then_some(((instruction.offset, instruction.bytes.len()), span))
        })
        .collect();
    let mut instructions =
        crate::open_formal::fold_formal_opens(instructions, iface, &network_starts);
    let statement_spans = instructions
        .iter()
        .map(|instruction| {
            far_map
                .get(&(instruction.offset, instruction.bytes.len()))
                .copied()
                .unwrap_or(1)
        })
        .collect();
    name_operands(&mut instructions, iface);
    crate::db_paths::resolve_db_paths(&mut instructions, blocks);
    (instructions, statement_spans)
}

/// The executable part of an MC5CODE subblock.
enum Body<'a> {
    /// A sole `65 00` that ADDINFO assigns to a network: an explicit BE.
    ExplicitBe,
    /// `trailing_be`: the last two bytes are a `BE` that belongs to the code.
    Code { code: &'a [u8], trailing_be: bool },
}

/// MC5CODE terminates with the big-endian end marker 0x6500, which is not
/// executable code unless ADDINFO assigns those bytes to a network.
fn strip_terminators<'a>(code: &'a [u8], network_table: Option<&NetworkTable>) -> Body<'a> {
    let network_bytes = network_table.map(|table| table.code_lengths.iter().sum::<usize>());
    if code == [0x65, 0x00] && network_bytes == Some(2) {
        return Body::ExplicitBe;
    }
    let repeated_terminal_marker = code.ends_with(&[0x65, 0x00, 0x65, 0x00])
        && network_bytes.is_some_and(|length| length.saturating_add(2) == code.len());
    let trailing_be = repeated_terminal_marker
        || (code.ends_with(&[0x65, 0x00]) && network_bytes == Some(code.len()));
    let mut code = code;
    if repeated_terminal_marker {
        code = &code[..code.len() - 2];
    } else if !trailing_be {
        while let Some(without_marker) = code.strip_suffix(&[0x65, 0x00]) {
            code = without_marker;
        }
    }
    Body::Code { code, trailing_be }
}

fn scan<'a>(code: &'a [u8], trailing_be: bool, iface: &'a Interface) -> Scan<'a> {
    let mut scan = Scan {
        code,
        iface,
        out: Vec::new(),
        hidden: Vec::new(),
    };
    let mut p = 0;
    while p < code.len() {
        if trailing_be && p + 2 == code.len() {
            scan.out
                .push(Instr::op(p, vec![0x65, 0x00], mn!("BE"), None));
            break;
        }
        p += scan.step(p);
    }
    scan
}

/// Decoder state across one code subblock: the instructions so far and the
/// data block the code last opened, which direct DB accesses refer to.
struct Scan<'a> {
    code: &'a [u8],
    iface: &'a Interface,
    out: Vec<Instr>,
    hidden: Vec<HiddenBytes>,
}

impl Scan<'_> {
    /// Decodes or skips the bytes at `p`; returns how many it consumed.
    fn step(&mut self, p: usize) -> usize {
        let window = &self.code[p..];
        if let Some(len) = self.call_epilogue(window) {
            self.hidden.push(HiddenBytes {
                offset: p,
                len,
                kind: HiddenKind::CallEpilogue,
            });
            return len;
        }
        if let Some(width) = self.stl_frame(p) {
            return width;
        }
        if let Some((instruction, width)) = self.call_at(p) {
            self.out.push(instruction);
            return width;
        }
        let instruction = self.decode_one(p, self.out.last());
        let width = instruction.bytes.len();
        self.out.push(instruction);
        width
    }

    fn decode_one(&self, p: usize, previous: Option<&Instr>) -> Instr {
        self.with_parameter_list(decode_rule(self.code, p, self.iface, previous))
    }

    /// An STL call frame at `p`, from its opening `BLD` through the closing
    /// one (FC 1/2, SFC 7/8, FB 3/4, SFB 9/10, multi-instance 14/15 and
    /// 16/17), is decoded by the opcode groups with the words only a frame
    /// stages, for the frame passes to fold (`frames::fc`, `frames::fb`).
    fn stl_frame(&mut self, p: usize) -> Option<usize> {
        let closing = match self.code.get(p..)? {
            [0x10, 0x01, ..] => 0x02,
            [0x10, 0x07, ..] => 0x08,
            [0x10, 0x03, ..] => 0x04,
            [0x10, 0x09, ..] => 0x0a,
            [0x10, 0x0e, ..] => 0x0f,
            [0x10, 0x10, ..] => 0x11,
            _ => return None,
        };
        let frame = self.frame_until(p, closing)?;
        let width = frame
            .iter()
            .map(|instruction| instruction.bytes.len())
            .sum();
        self.out.extend(frame);
        Some(width)
    }

    /// The frame's instructions from `p` through `BLD closing`; none when
    /// the code ends first or another frame opens.
    fn frame_until(&self, p: usize, closing: u8) -> Option<Vec<Instr>> {
        let mut frame = vec![self.frame_instruction(p, self.out.last())];
        let mut q = p + frame[0].bytes.len();
        while q < self.code.len() {
            let instruction = self.frame_instruction(q, frame.last());
            let bytes = instruction.bytes.as_slice();
            if bytes.is_empty() || matches!(bytes, [0x10, 0x01 | 0x03 | 0x09 | 0x0e | 0x10]) {
                return None;
            }
            q += bytes.len();
            let closes = bytes == [0x10, closing];
            frame.push(instruction);
            if closes {
                return Some(frame);
            }
        }
        None
    }

    /// An instruction inside a call frame, where the words only a frame
    /// stages are read too.
    fn frame_instruction(&self, q: usize, previous: Option<&Instr>) -> Instr {
        match frame_word(self.code, q) {
            Some(decoded) => {
                let bytes = self.code[q..q + decoded.width].to_vec();
                Instr::op(q, bytes, decoded.mnemonic, decoded.operand)
            }
            None => self.decode_one(q, previous),
        }
    }

    /// The block-end word after a call (`10 02`, `10 08`) belongs to the
    /// call before it.
    fn call_epilogue(&self, window: &[u8]) -> Option<usize> {
        let last = self.out.last()?;
        (matches!(window, [0x10, 0x02 | 0x08, ..])
            && (matches!(last.kind, InstrKind::Call(_))
                || matches!(last.mnemonic(), Some(mn!("UC") | mn!("CC")))))
        .then_some(2)
    }

    /// The parameter list that follows a `UC`/`CC` of an FC or SFC joins the
    /// call (families.md 7); a list that does not decode stays to the groups.
    fn with_parameter_list(&self, mut call: Instr) -> Instr {
        let end = call.offset + call.bytes.len();
        let InstrKind::BlockCall {
            block, parameters, ..
        } = &mut call.kind
        else {
            return call;
        };
        let takes_list = matches!(
            block,
            Operand::Block {
                kind: BlockKind::Fc | BlockKind::Sfc,
                ..
            } | Operand::MemoryIndirect {
                target: IndirectTarget::Block(BlockKind::Fc),
                ..
            }
        );
        if takes_list && let Some((list, length)) = parameter_list(&self.code[end..]) {
            *parameters = Some(list);
            call.bytes.extend_from_slice(&self.code[end..end + length]);
        }
        call
    }

    /// A dynamic indirect call or inline `CALL` frame at `p`.
    fn call_at(&self, p: usize) -> Option<(Instr, usize)> {
        let code = self.code;
        if let [
            0xfb,
            operation @ (0x60 | 0x61),
            hi,
            lo,
            0x70,
            0x0b,
            0x00,
            0x02,
            ..,
        ] = &code[p..]
        {
            let operand = Operand::MemoryIndirect {
                target: IndirectTarget::Block(BlockKind::Fc),
                via: Box::new(Operand::local(Width::Word, u16::from_be_bytes([*hi, *lo]))),
            };
            let bytes = code[p..p + 8].to_vec();
            let call = Instr::block_call(p, bytes, *operation == 0x61, operand, Some(Vec::new()));
            return Some((call, 8));
        }
        inline_call(code, p)
    }
}

/// An inline `CALL FC n`/`CALL SFC n` frame without parameters.
fn inline_call(code: &[u8], p: usize) -> Option<(Instr, usize)> {
    let window = code.get(p..)?;
    if window.len() < 14
        || window[2..4] != [0x41, 0x60]
        || !matches!(window[0..2], [0x10, 0x01] | [0x10, 0x07])
    {
        return None;
    }
    let (kind, number, width) = if window.len() >= 16
        && window[0..2] == [0x10, 0x07]
        && window[6..8] == [0xfb, 0x74]
        && window[10..16] == [0x70, 0x0b, 0x00, 0x02, 0x10, 0x08]
    {
        (
            BlockKind::Sfc,
            u16::from_be_bytes([window[8], window[9]]),
            16,
        )
    } else if window[0..2] == [0x10, 0x01]
        && window[6] == 0x3d
        && window[8..14] == [0x70, 0x0b, 0x00, 0x02, 0x10, 0x02]
    {
        (BlockKind::Fc, u16::from(window[7]), 14)
    } else if window.len() >= 16
        && window[0..2] == [0x10, 0x01]
        && window[6..8] == [0xfb, 0x70]
        && window[10..16] == [0x70, 0x0b, 0x00, 0x02, 0x10, 0x02]
    {
        (
            BlockKind::Fc,
            u16::from_be_bytes([window[8], window[9]]),
            16,
        )
    } else {
        return None;
    };
    let call = Call {
        target: CallTarget::Block { kind, number },
        args: Vec::new(),
        form: CallForm::Bare,
    };
    Some((Instr::call(p, window[..width].to_vec(), call), width))
}

/// The parameter list at the start of `window`: `70 0B 00 nn` (a `JU` over
/// the list; `nn` = 2 is the empty list) and `(nn - 2) * 2` bytes of four-byte
/// descriptors (oracle runs cat_tcb1/2, cat_call*). `None` when the bytes are
/// not such a list: odd `nn`, a descriptor that is neither an area pointer
/// nor a number, or a list past the end of the code.
fn parameter_list(window: &[u8]) -> Option<(Vec<ParamDescriptor>, usize)> {
    let [0x70, 0x0b, 0x00, words, ..] = *window else {
        return None;
    };
    if words < 2 || words % 2 != 0 {
        return None;
    }
    let length = usize::from(words) * 2;
    let descriptors = window.get(4..length)?;
    let list = descriptors
        .as_chunks::<4>()
        .0
        .iter()
        .map(|chunk| match *chunk {
            // `nn nn 00 00` (oracle probe num1: DB 300 → 01 2C 00 00, FC 4660 →
            // 12 34 00 00). A number from 0x8000 whose high byte is an area
            // code has the bytes of a pointer and reads as one.
            [hi, lo, 0x00, 0x00] if ParamArea::from_code(hi).is_none() => {
                Some(ParamDescriptor::Number(u16::from_be_bytes([hi, lo])))
            }
            [code, a, b, c] => Some(ParamDescriptor::Pointer {
                area: ParamArea::from_code(code)?,
                bit_address: u32::from_be_bytes([0, a, b, c]),
            }),
        })
        .collect::<Option<Vec<_>>>()?;
    Some((list, length))
}

/// One instruction by the opcode rules; `Unknown` of the length its first
/// byte(s) fix when no rule recognises them. `previous` is the instruction
/// scanned before it, whose operand a `repeats_operand` rule shows.
fn decode_rule(code: &[u8], p: usize, iface: &Interface, previous: Option<&Instr>) -> Instr {
    let decoded = rule(code, p, iface).and_then(|decoded| with_repeated_operand(decoded, previous));
    let width = decoded
        .as_ref()
        .map_or_else(|| length(&code[p..]), |decoded| decoded.width);
    let end = (p + width).min(code.len());
    let bytes = code[p..end].to_vec();
    match decoded {
        Some(Decoded {
            mnemonic: mnemonic @ (mn!("UC") | mn!("CC")),
            operand: Some(block),
            ..
        }) => Instr::block_call(p, bytes, mnemonic == mn!("CC"), block, None),
        Some(decoded) => Instr::op(p, bytes, decoded.mnemonic, decoded.operand),
        None => Instr {
            offset: p,
            bytes,
            label: None,
            kind: InstrKind::Unknown,
        },
    }
}

/// A `repeats_operand` rule takes the bit address of the instruction before
/// it, the only operand STEP 7's text shows it with (`bits::flagged_nop`);
/// after anything else, or first in the code, it stays unknown.
fn with_repeated_operand(mut decoded: Decoded, previous: Option<&Instr>) -> Option<Decoded> {
    if !decoded.repeats_operand {
        return Some(decoded);
    }
    let bit = match previous.map(|instruction| &instruction.kind) {
        Some(InstrKind::Op {
            operand: Some(bit @ Operand::Bit { .. }),
            ..
        }) => bit.clone(),
        // `NOP 9157` after `L 9157` (oracle probe s1q6); other loads and
        // constants have no evidence.
        Some(InstrKind::Op {
            mnemonic: mn!("L"),
            operand: Some(int @ Operand::Const(Constant::Int(_))),
            ..
        }) => int.clone(),
        _ => return None,
    };
    decoded.operand = Some(bit);
    Some(decoded)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// What `decode` makes of `code`, one `[label: ]mnemonic[ operand]` per
    /// instruction.
    pub(crate) fn lines(code: &[u8], iface: &Interface) -> Vec<String> {
        decode(code, iface).iter().map(line).collect()
    }

    pub(crate) fn line(instruction: &Instr) -> String {
        let label = instruction
            .label
            .as_ref()
            .map_or_else(String::new, |label| format!("{label}: "));
        match instruction.operand_text() {
            Some(operand) => format!("{label}{} {operand}", instruction.mnemonic_text()),
            None => format!("{label}{}", instruction.mnemonic_text()),
        }
    }

    #[test]
    fn decodes_safe_subset_and_preserves_unknown() {
        let v = decode(&[0x20, 9, 0x68, 0x5c, 0xfe, 0x00], &Interface::default());
        assert_eq!(v[0].operand_text().as_deref(), Some("DB 9"));
        assert_eq!(v[1].mnemonic_text(), "RND");
        assert_eq!(v[2].mnemonic_text(), "Unknown");
        assert_eq!(v[2].bytes, vec![0xfe, 0x00]);
    }

    #[test]
    fn unknown_takes_the_whole_fixed_length_instruction() {
        // `79 93` (g=1, ooo=3) has no operation; `BE 00` no width. The next
        // instruction still starts at offset 4.
        for bytes in [
            [0x79, 0x93, 0x00, 0x40, 0x68, 0x1d],
            [0xbe, 0x00, 0x00, 0x40, 0x68, 0x1d],
        ] {
            let decoded = decode(&bytes, &Interface::default());
            assert_eq!(decoded.len(), 2, "{bytes:02x?}");
            assert!(decoded[0].is_unknown());
            assert_eq!(decoded[0].bytes.len(), 4);
            assert_eq!(decoded[1].mnemonic_text(), "SET");
        }
    }

    /// Every byte of the code is carried by one instruction or one hidden
    /// range: the `BLD 2` after a `UC` and the end markers no network owns.
    #[test]
    fn hidden_bytes_complete_the_coverage() {
        let epilogue = HiddenBytes {
            offset: 8,
            len: 2,
            kind: HiddenKind::CallEpilogue,
        };
        let markers = HiddenBytes {
            offset: 2,
            len: 4,
            kind: HiddenKind::EndMarker,
        };
        let cases: &[(&[u8], &[HiddenBytes])] = &[
            (
                &[0xfb, 0x70, 0x01, 0x36, 0x70, 0x0b, 0x00, 0x02, 0x10, 0x02],
                &[epilogue],
            ),
            (&[0x68, 0x5c, 0x65, 0x00, 0x65, 0x00], &[markers]),
            (&[0x68, 0x5c], &[]),
        ];
        for (code, hidden) in cases {
            let decoded = decode_code(code, &Interface::default(), &Blocks::default(), None);
            assert_eq!(decoded.hidden, *hidden, "{code:02x?}");
            assert_eq!(decoded.coverage_faults(code.len()), [], "{code:02x?}");
        }
    }

    /// The machine view keeps the encoded jump distance and sets no label,
    /// where the listing names the target (oracle lift3 FC 1730: `r := 0;
    /// IF a > 3 THEN r := 3; END_IF`, S0 options).
    #[test]
    fn machine_view_keeps_jump_distances_without_labels() {
        let code = [
            0x68, 0x1d, 0x68, 0x2c, 0x41, 0x61, 0x00, 0x00, 0x30, 0x03, 0x00, 0x00, 0xfb, 0xc6,
            0x00, 0x04, 0xfb, 0xc2, 0x00, 0x02, 0x30, 0x03, 0x00, 0x03, 0x21, 0x20, 0xff, 0xb8,
            0x00, 0x04, 0xfb, 0xc6, 0x00, 0x04, 0x68, 0x1c, 0x00, 0x61, 0x00, 0x00, 0x68, 0x2c,
            0x65, 0x00,
        ];
        let iface = Interface::default();
        let machine = decode_machine(&code, &iface, None);
        assert_eq!(machine.coverage_faults(code.len()), []);
        assert!(machine.instructions.iter().all(|i| i.label.is_none()));
        let jcn = &machine.instructions[8];
        assert_eq!(jcn.mnemonic(), Some(mn!("JCN")));
        assert_eq!(jcn.jump(), Some(&Jump::Relative { words: 4 }));
        assert_eq!(jcn.jump_target(), Some(0x22));
        assert_eq!(machine.instructions[10].offset, 0x22);
        let listing = decode_code(&code, &iface, &Blocks::default(), None);
        assert_eq!(
            listing.instructions[10].label,
            Some(Label::generated(1).into())
        );
    }

    #[test]
    fn coverage_faults_name_gaps_and_overlaps() {
        let decoded = |spans: &[(usize, usize)]| DecodedCode {
            instructions: spans
                .iter()
                .map(|&(offset, len)| Instr::op(offset, vec![0; len], mn!("NOP"), None))
                .collect(),
            statement_spans: Vec::new(),
            hidden: Vec::new(),
            registers: RegisterFacts::default(),
            labels: BTreeMap::new(),
        };
        /// Instruction spans (offset, length) over a code of 6 bytes.
        type Spans = &'static [(usize, usize)];
        let cases: &[(Spans, &[CoverageFault])] = &[
            (&[(0, 2), (2, 4)], &[]),
            (
                &[(0, 2), (4, 2)],
                &[CoverageFault::Gap { offset: 2, len: 2 }],
            ),
            (
                &[(0, 4), (2, 4)],
                &[CoverageFault::Overlap { offset: 2, len: 2 }],
            ),
            (&[(0, 2)], &[CoverageFault::Gap { offset: 2, len: 4 }]),
            (&[(0, 8)], &[CoverageFault::Overlap { offset: 6, len: 2 }]),
        ];
        for (spans, faults) in cases {
            assert_eq!(decoded(spans).coverage_faults(6), *faults, "{spans:?}");
        }
    }

    #[test]
    fn ignores_repeated_mc5_end_markers() {
        let v = decode(&[0x68, 0x5c, 0x65, 0x00, 0x65, 0x00], &Interface::default());
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].mnemonic_text(), "RND");
    }

    #[test]
    fn a_bare_fc_selector_is_uc_not_call() {
        // STEP 7 prints CALL only for the BLD frame (families.md 7).
        let decoded = decode(&[0xfb, 0x70, 0x03, 0xd6], &Interface::default());
        assert_eq!(decoded.len(), 1);
        assert_eq!(decoded[0].mnemonic_text(), "UC");
        assert_eq!(decoded[0].operand_text().as_deref(), Some("FC 982"));
    }

    #[test]
    fn an_fc_call_with_an_empty_parameter_list_stays_uc() {
        // Oracle cat_call4 FC 502: STL's `UC FC 310` with its `JU +2`, the
        // callee known; only a list with parameters is SCL's direct call.
        let callees = Blocks::from([(BlockKind::Fc, 310, Interface::default())]);
        let bytes = [0xfb, 0x70, 0x01, 0x36, 0x70, 0x0b, 0x00, 0x02];
        let decoded =
            crate::test_support::decode_every_prefix(&bytes, &Interface::default(), &callees);
        assert_eq!(decoded.len(), 1);
        assert_eq!(decoded[0].text(), "UC FC 310");
    }

    #[test]
    fn a_bare_fb_selector_is_uc() {
        let decoded = decode(&[0xfb, 0x72, 0x03, 0xb8], &Interface::default());
        assert_eq!(decoded.len(), 1);
        assert_eq!(decoded[0].mnemonic_text(), "UC");
        assert_eq!(decoded[0].operand_text().as_deref(), Some("FB 952"));
    }

    #[test]
    fn network_table_parses_lengths_and_starts() {
        let table = NetworkTable::parse(&[0x01, 0x00, 0x02, 0x00, 0x00, 0x00]).unwrap();
        assert_eq!(table.code_lengths, [2]);
        assert_eq!(table.starts(), [0]);
        assert!(NetworkTable::parse(&[0x00]).is_none());
    }

    /// Rows are `(network table, code, expected lines)`: an empty block has
    /// no `BE`, an explicit one keeps exactly one, and a network that ends
    /// before the `BE` does not show it.
    #[test]
    fn network_table_distinguishes_empty_block_from_explicit_be() {
        let body = [0x68, 0x1c, 0x00, 0x60, 0x00, 0x00, 0x68, 0x2c, 0x65, 0x00];
        let cases: &[(&[u8], &[u8], &[&str])] = &[
            (
                &[0x01, 0x00, 0x02, 0x00, 0x00, 0x00],
                &[0x65, 0x00],
                &["BE"],
            ),
            (
                &[0x01, 0x00, 0x02, 0x00, 0x00, 0x00],
                &[0x65, 0x00, 0x65, 0x00],
                &["BE"],
            ),
            (&[0x01, 0x00, 0x00, 0x00, 0x00, 0x00], &[0x65, 0x00], &[]),
            (
                &[0x01, 0x00, 0x0a, 0x00, 0x00, 0x00],
                &body,
                &["CLR", "A L 0.0", "SAVE", "BE"],
            ),
            (
                &[0x01, 0x00, 0x08, 0x00, 0x00, 0x00],
                &body,
                &["CLR", "A L 0.0", "SAVE"],
            ),
        ];
        for (table, code, expected) in cases {
            let table = NetworkTable::parse(table).unwrap();
            let decoded = decode_with_network_table(
                code,
                &Interface::default(),
                &Blocks::default(),
                Some(&table),
            );
            let actual: Vec<String> = decoded.iter().map(line).collect();
            assert_eq!(actual, *expected, "{code:02x?}");
        }
    }

    #[test]
    fn decodes_observed_short_block_calls() {
        let samples = [
            ([0x3d, 0x01], "UC", "FC 1"),
            ([0x1d, 0x01], "CC", "FC 1"),
            ([0x75, 0x01], "UC", "FB 1"),
            ([0x55, 0x01], "CC", "FB 1"),
        ];
        for (bytes, mnemonic, operand) in samples {
            let decoded = decode(&bytes, &Interface::default());
            assert_eq!(decoded[0].mnemonic_text(), mnemonic);
            assert_eq!(decoded[0].operand_text().as_deref(), Some(operand));
        }
        let decoded = decode(&[0xfb, 0x76, 0, 0], &Interface::default());
        assert_eq!(decoded[0].mnemonic_text(), "UC");
        assert_eq!(decoded[0].operand_text().as_deref(), Some("SFB 0"));
        let direct = decode(
            &[0x3d, 0x01, 0x70, 0x0b, 0x00, 0x02, 0x65, 0x00],
            &Interface::default(),
        );
        assert_eq!(direct.len(), 1);
        assert_eq!(direct[0].operand_text().as_deref(), Some("FC 1"));
    }

    #[test]
    fn only_fc_calls_take_the_jump_over_their_parameters() {
        // Oracles cat_tcb1/cat_tcb2: every UC/CC FC and UC SFC is followed by
        // `JU +2`, which STEP 7 does not print; UC/CC FB has no such jump.
        let ju = [0x70, 0x0b, 0x00, 0x02];
        let cases: &[(&[u8], &str, usize)] = &[
            (&[0xfb, 0x70, 0x01, 0x00], "UC FC 256", 1),
            (&[0xfb, 0x71, 0x01, 0x00], "CC FC 256", 1),
            (&[0xfb, 0x74, 0x00, 0x2e], "UC SFC 46", 1),
            (&[0xfb, 0x30, 0x00, 0x02], "UC FC [MW 2]", 1),
            (&[0x1d, 0x01], "CC FC 1", 1),
            (&[0x75, 0x01], "UC FB 1", 2),
            (&[0xfb, 0x72, 0x01, 0x00], "UC FB 256", 2),
        ];
        for (call, text, count) in cases {
            let decoded = decode(&[*call, &ju[..]].concat(), &Interface::default());
            let first = format!(
                "{} {}",
                decoded[0].mnemonic_text(),
                decoded[0].operand_text().unwrap_or_default()
            );
            assert_eq!(
                (first.as_str(), decoded.len()),
                (*text, *count),
                "{call:02X?}"
            );
        }
    }

    #[test]
    fn a_flagged_nop_shows_the_bit_before_it() {
        // STEP 7's text of oracle runs pr1123t FC23504, lift653 FC1651 and
        // pr1123p FC23639 (their tails, `65 00` stripped).
        let cases: &[(&[u8], &[&str])] = &[
            (
                &[
                    0x00, 0x10, 0x7e, 0x62, 0x00, 0x1c, 0xfb, 0xc6, 0x00, 0x04, 0x7e, 0x62, 0x00,
                    0x1a, 0x00, 0x61, 0x00, 0x0e, 0x68, 0x2c, 0x65, 0x00,
                ],
                &[
                    "A I 32354.0",
                    "NOP I 32354.0",
                    "NOP 0",
                    "L LW 26",
                    "A L 14.1",
                    "SAVE",
                ],
            ),
            (
                &[
                    0x00, 0x20, 0x7e, 0x62, 0x00, 0x1c, 0xfb, 0xc6, 0x00, 0x0a, 0x68, 0x1c, 0x00,
                    0x61, 0x00, 0x14, 0x68, 0x2c, 0x65, 0x00,
                ],
                &[
                    "A Q 32354.0",
                    "NOP Q 32354.0",
                    "NOP 0",
                    "CLR",
                    "A L 20.1",
                    "SAVE",
                ],
            ),
            (
                &[
                    0x00, 0x50, 0x87, 0x00, 0x00, 0x80, 0x7e, 0x62, 0x00, 0x10, 0xfb, 0xc6, 0x00,
                    0x04, 0x00, 0x61, 0x00, 0x08, 0x65, 0x00,
                ],
                &[
                    "A DIX34560.0",
                    "AN P 32354.0",
                    "A I 64454.0",
                    "NOP 0",
                    "A L 8.1",
                ],
            ),
            // After a load of an integer constant (oracle probe s1q6, FC9157).
            (
                &[0x30, 0x03, 0x23, 0xc5, 0x00, 0x1c, 0x00, 0x0a, 0x65, 0x00],
                &["L 9157", "NOP 9157"],
            ),
            // No bit before it: no evidence of what STEP 7 shows.
            (
                &[0x68, 0x1c, 0x00, 0x1c, 0xfb, 0xc6, 0x65, 0x00],
                &["CLR", "Unknown Unknown{[00, 1C, FB, C6]}"],
            ),
        ];
        for (code, expected) in cases {
            assert_eq!(lines(code, &Interface::default()), *expected, "{code:02X?}");
        }
    }

    #[test]
    fn never_emits_a_bit_number_above_seven() {
        // A 4-byte bit operation whose low nibble is not a bit number belongs
        // to another instruction: the decoder must fall back to Unknown
        // rather than print `I 0.12`. The first byte fixes the length, so the
        // Unknown spans all four bytes.
        let decoded = decode(&[0x00, 0x1c, 0x00, 0x01], &Interface::default());
        assert_eq!(decoded[0].mnemonic_text(), "Unknown", "{decoded:?}");
        assert_eq!(decoded[0].bytes, vec![0x00, 0x1c, 0x00, 0x01]);
    }

    #[test]
    fn decodes_observed_timer_indirect_dynamic_calls_and_input_bits() {
        let timer = decode(&[0xbf, 0x66, 0, 2], &Interface::default());
        assert_eq!(timer[0].mnemonic_text(), "L");
        assert_eq!(timer[0].operand_text().as_deref(), Some("T [LW 2]"));

        for (operation, mnemonic) in [(0x60, "UC"), (0x61, "CC")] {
            let decoded = decode(
                &[0xfb, operation, 0, 2, 0x70, 0x0b, 0, 2],
                &Interface::default(),
            );
            assert_eq!(decoded.len(), 1);
            assert_eq!(decoded[0].mnemonic_text(), mnemonic);
            assert_eq!(decoded[0].operand_text().as_deref(), Some("FC [LW 2]"));
        }

        let input = decode(&[0x51, 0x61, 0, 4], &Interface::default());
        assert_eq!(input[0].mnemonic_text(), "A");
        assert_eq!(input[0].operand_text().as_deref(), Some("I [LD 4]"));
    }

    /// Accepted rows are `(bytes, decoded text, list)`: the scan makes the
    /// whole input one call carrying the list; without a frame, a non-empty
    /// list the STL editor cannot show decodes as one `Unknown`. Rejected rows leave the call bare and
    /// the bytes after it to the groups. Lists are from the oracle runs
    /// cat_call* (calls.tsv) and cat_tcb1/2 (families.md 7).
    #[test]
    fn parameter_lists_join_the_call_or_are_left_alone() {
        use ParamArea as A;
        use ParamDescriptor::{Number, Pointer};
        let ptr = |area, bit_address| Pointer { area, bit_address };
        let accepted: &[(&[u8], &str, Vec<ParamDescriptor>)] = &[
            (&[0x3d, 0x67, 0x70, 0x0b, 0, 2], "UC FC 103", vec![]),
            (&[0xfb, 0x74, 0, 46, 0x70, 0x0b, 0, 2], "UC SFC 46", vec![]),
            (
                &[0xfb, 0x61, 0, 8, 0x70, 0x0b, 0, 2],
                "CC FC [LW 8]",
                vec![],
            ),
            (
                // SCL FB 998 (sclview1) calls FC 997 so; the STL editor shows
                // the V pointers as `P#L`.
                &[
                    0xfb, 0x70, 0x03, 0xe5, 0x70, 0x0b, 0, 0x0a, 0x87, 0, 0, 0x10, 0x87, 0, 0,
                    0x20, 0x87, 0, 0, 0x30, 0x87, 0, 0, 0x60,
                ],
                "UC FC 997 {\nP#L 2.0,\nP#L 4.0,\nP#L 6.0,\nP#L 12.0}",
                vec![
                    ptr(A::V, 0x10),
                    ptr(A::V, 0x20),
                    ptr(A::V, 0x30),
                    ptr(A::V, 0x60),
                ],
            ),
            (
                // No evidence shows a memory-indirect call with a list.
                &[0xfb, 0x61, 0, 8, 0x70, 0x0b, 0, 4, 0x87, 0, 2, 0x98],
                "Unknown{[FB, 61, 00, 08, 70, 0B, 00, 04, 87, 00, 02, 98]}",
                vec![ptr(A::V, 0x298)],
            ),
            // Probe ucl1: AWL `UC FC 1694 {P#M 1.0}` (FC 1693) and the
            // lists of FC 1696-1698, each as the generated source writes it.
            (
                &[0xfb, 0x70, 0x06, 0x9e, 0x70, 0x0b, 0, 4, 0x83, 0, 0, 0x08],
                "UC FC 1694 {\nP#M 1.0}",
                vec![ptr(A::M, 0x08)],
            ),
            (
                &[
                    0xfb, 0x70, 0x06, 0x9e, 0x70, 0x0b, 0, 0x0a, 0x81, 0, 0, 0x08, 0x82, 0, 0,
                    0x17, 0x84, 0, 0, 0x20, 0x85, 0, 0, 0x31,
                ],
                "UC FC 1694 {\nP#I 1.0,\nP#Q 2.7,\nP#DBX 4.0,\nP#DIX 6.1}",
                vec![
                    ptr(A::I, 0x08),
                    ptr(A::Q, 0x17),
                    ptr(A::Db, 0x20),
                    ptr(A::Di, 0x31),
                ],
            ),
            (
                &[
                    0xfb, 0x70, 0x06, 0x9e, 0x70, 0x0b, 0, 8, 0x80, 0, 8, 0, 0, 0, 0, 0, 0x7f,
                    0xff, 0, 0,
                ],
                "UC FC 1694 {\nP#P 256.0,\nP#0.0,\nP#4095.7}",
                vec![ptr(A::P, 0x800), Number(0), Number(0x7fff)],
            ),
            (
                &[
                    0xfb, 0x70, 0x06, 0x9e, 0x70, 0x0b, 0, 6, 0x83, 0, 0x01, 0x2a, 0, 0x9d, 0, 0,
                ],
                "UC FC 1694 {\nP#M 37.2,\nP#19.5}",
                vec![ptr(A::M, 0x12a), Number(0x9d)],
            ),
            // The L area (86) has no evidence.
            (
                &[0x3d, 0x67, 0x70, 0x0b, 0, 4, 0x86, 0, 0, 0x20],
                "Unknown{[3D, 67, 70, 0B, 00, 04, 86, 00, 00, 20]}",
                vec![ptr(A::L, 0x20)],
            ),
        ];
        let iface = Interface::default();
        for (bytes, text, parameters) in accepted {
            let scanned = scan(bytes, false, &iface).out;
            assert_eq!(scanned.len(), 1, "{bytes:02X?}");
            assert_eq!(scanned[0].bytes, *bytes);
            match &scanned[0].kind {
                InstrKind::BlockCall {
                    parameters: Some(got),
                    ..
                } => assert_eq!(got, parameters),
                other => panic!("{bytes:02X?}: {other:?}"),
            }
            let decoded = decode(bytes, &iface);
            assert_eq!(decoded.len(), 1, "{bytes:02X?}");
            assert_eq!(decoded[0].is_unknown(), text.starts_with("Unknown"));
            assert_eq!(decoded[0].text(), *text);
        }

        // Rejected lists leave the call bare; the JU and what follows decode
        // as they always did.
        let rejected: &[(&[u8], &str)] = &[
            (&[0x3d, 0x67, 0x70, 0x0b, 0, 3, 0x87, 0, 2, 0x98], "odd nn"),
            (&[0x3d, 0x67, 0x70, 0x0b, 0, 4, 0x88, 0, 2, 0x98], "area 88"),
            (
                &[0x3d, 0x67, 0x70, 0x0b, 0, 4, 0, 0, 5, 1],
                "number, byte 3 != 0",
            ),
            (
                &[0x3d, 0x67, 0x70, 0x0b, 0, 6, 0x87, 0, 2, 0x98],
                "past the end",
            ),
            (&[0x3d, 0x67, 0x70, 0x0b, 0, 0], "nn = 0"),
            (
                &[0x75, 0x01, 0x70, 0x0b, 0, 4, 0x87, 0, 2, 0x98],
                "FB has no list",
            ),
        ];
        for (bytes, why) in rejected {
            let decoded = decode(bytes, &Interface::default());
            assert!(decoded.len() > 1, "{why}: {decoded:?}");
            assert_eq!(decoded[0].bytes.len(), 2, "{why}");
            assert!(
                matches!(
                    &decoded[0].kind,
                    InstrKind::BlockCall {
                        parameters: None,
                        ..
                    }
                ),
                "{why}"
            );
        }
    }

    #[test]
    fn multi_instance_sfb_frame_reads_its_staged_any_head() {
        let bytes = [0x10, 0x10, 0x30, 0x00, 0x10, 0x02, 0x10, 0x11];
        let texts: Vec<String> = scan(&bytes, false, &Interface::default())
            .out
            .iter()
            .map(|instruction| instruction.text())
            .collect();
        assert_eq!(texts, ["BLD 16", "L W#16#1002", "BLD 17"]);
    }

    #[test]
    fn frame_internal_sfc20_keeps_its_v_pointer_list_when_no_frame_folds() {
        let bytes = [
            0x10, 0x03, 0x41, 0x60, 0, 4, 0xfb, 0x7c, 0xfb, 0x79, 4, 0x61, 0xfe, 0x6f, 0, 0, 0x10,
            0x0b, 0xfb, 0x74, 0, 0x14, 0x70, 0x0b, 0, 8, 0x87, 0, 0, 0x38, 0x87, 0, 0, 0x28, 0x87,
            0, 0, 0x88, 0xfb, 0x7c, 0x10, 4,
        ];
        let scanned = scan(&bytes, false, &Interface::default()).out;
        let call = scanned
            .iter()
            .find(|instruction| instruction.mnemonic_text() == "UC")
            .expect("SFC 20 call inside BLD 3");
        assert!(
            scanned
                .iter()
                .any(|instruction| instruction.text() == "BLD 11")
        );
        assert!(matches!(
            &call.kind,
            InstrKind::BlockCall {
                block: Operand::Block {
                    kind: BlockKind::Sfc,
                    number: 20
                },
                parameters: Some(parameters),
                ..
            } if parameters.len() == 3
        ));
        let call_offset = call.offset;
        let mut unfolded = scanned;
        crate::frames::unfolded_frame_words(&mut unfolded);
        let call = unfolded
            .iter()
            .find(|instruction| instruction.offset == call_offset)
            .expect("unfolded SFC 20 call");
        assert_eq!(call.text(), "UC SFC 20 {\nP#L 7.0,\nP#L 5.0,\nP#L 17.0}");
    }
}
