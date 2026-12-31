//! The AWL source of a code block, in the form STEP 7 imports: the heading
//! with the return type, the block texts and header fields, the complete
//! declaration sections, and the stored networks and statements.

mod declarations;
mod scratch;
mod tia_calls;

use super::Selection;
use crate::project::core::declarations::{RowKind, declaration_rows};
use crate::project::core::subblocks::{
    block_info, code_subblock, declaration_text_subblock, editor_record, holds_code, network_table,
};
use crate::project::db::db_source;
use crate::text::stored_text;
use sclbench_mc7::layout::{Field, Node, Shape, layout_text, parse_declarations_text};
use sclbench_mc7::{
    AddressRegister, Area, BlockKind, CallTarget, Constant, DataType, DeclaredType, IndirectTarget,
    Instr, InstrKind, Interface, ListingPart, LocalSlot, Mnemonic, NetworkTable, Operand,
    ReturnType, Section, TypeShape, UdtLayout, UdtTexts, Width, source_real,
};
use sclbench_s7p::{Block, BlockType, InstanceAccess, Language, SubblockKind};
use std::collections::BTreeMap;

/// A block's complete AWL source, with any TIA target notes.
pub(in crate::project) struct Source {
    pub(in crate::project) text: String,
    pub(in crate::project) notes: Vec<String>,
}

/// The complete AWL source of `b`, or why its source cannot be complete.
pub(in crate::project) fn source(b: &Block, selection: &Selection<'_>) -> Result<Source, String> {
    source_in(b, selection, false)
}

/// The complete AWL source of `b` for `--target tia`: spots TIA is known to
/// refuse are written as decoded and named in `notes`, not dropped.
pub(in crate::project) fn tia_source(
    b: &Block,
    selection: &Selection<'_>,
) -> Result<Source, String> {
    source_in(b, selection, true)
}

fn push_note(notes: &mut Vec<String>, text: impl Into<String>) {
    let text = text.into();
    if !notes.contains(&text) {
        notes.push(text);
    }
}

fn source_in(b: &Block, selection: &Selection<'_>, tia: bool) -> Result<Source, String> {
    let mut notes = Vec::new();
    if !matches!(b.kind, BlockType::Fc | BlockType::Fb | BlockType::Ob) {
        return Err(format!("{} is not an FC, FB or OB", b.kind));
    }
    let kind = SubblockKind::code_of(b.kind)
        .ok_or_else(|| format!("{} has no code subblock kind", b.kind))?;
    let code = b
        .subblocks
        .iter()
        .find(|s| s.kind == kind)
        .ok_or_else(|| "the block has no code subblock".to_owned())?;
    if code.language != Language::Stl && !tia {
        return Err(format!(
            "language {:?} is not written as an STL source",
            code.language
        ));
    }
    if !holds_code(b) {
        return Err("the block holds no code".into());
    }
    if code.attributes & 0x40 != 0 && crate::project::core::blocks::siemens_author(b) {
        // A protected Siemens block is taken from TIA's library, never
        // written from decoded code (not even as a note with code).
        return Err(format!(
            "KNOW_HOW_PROTECT: the source cannot be shown (author {})",
            crate::project::core::blocks::field(&b.author)
        ));
    }
    if code.attributes & 0x02 != 0 && !tia {
        return Err("STANDARD: its source cannot be written".into());
    }
    let unknown_attributes = code.attributes & !(0x01 | 0x02 | 0x04 | 0x40);
    if unknown_attributes != 0 {
        let why = format!("unsupported block attributes 0x{unknown_attributes:x}");
        if !tia {
            return Err(why);
        }
        push_note(&mut notes, why);
    }
    let declaration = declaration_text_subblock(b);
    let mut interface = selection.interface(b, code);
    if let Err(why) = check_comm_attribute(code.attributes, &interface, selection.blocks) {
        if !tia {
            return Err(why);
        }
        push_note(&mut notes, why);
    }
    let values_ok = interface.initial_values().is_some();
    if !values_ok {
        let why = "the initial values of the declaration record did not decode";
        if !tia {
            return Err(why.into());
        }
        push_note(&mut notes, why);
    }
    let declaration_lines = match declaration {
        Some(declaration) if values_ok => {
            let raw_declarations = stored_text(&declaration.code);
            match declarations::check_declarations(&interface, &raw_declarations) {
                Ok(()) => declaration_source(b, &mut interface, &raw_declarations, selection),
                Err(why) if tia => {
                    push_note(&mut notes, why);
                    source_lines(&interface.var_sections())
                }
                Err(why) => return Err(why),
            }
        }
        Some(_) => source_lines(&interface.var_sections()),
        None => {
            if code.interface.is_empty() {
                return Err(
                    "the block has no declarations: no declaration text or interface record".into(),
                );
            }
            match values_ok {
                true => source_lines(&interface.var_sections_with_initial_values()),
                false => source_lines(&interface.var_sections()),
            }
        }
    };

    if b.kind == BlockType::Ob
        && let Err(why) = declarations::check_ob_declarations(
            &interface,
            &declaration_lines,
            selection.udt_texts(),
        )
    {
        if !tia {
            return Err(why);
        }
        push_note(&mut notes, why);
    }

    let heading = match block_heading(b.kind, b.number, &interface, selection, tia) {
        Ok(heading) => heading,
        Err(why) if tia => {
            push_note(&mut notes, why);
            match b.kind {
                BlockType::Ob => format!("ORGANIZATION_BLOCK OB{}", b.number),
                BlockType::Fb => format!("FUNCTION_BLOCK FB{}", b.number),
                BlockType::Fc => format!("FUNCTION FC{} : VOID", b.number),
                _ => return Err(format!("{} is not an FC, FB or OB", b.kind)),
            }
        }
        Err(why) => return Err(why),
    };
    let info = block_info(b);
    let title_comment = match info {
        Some(info) => super::block_heading(&info),
        None => "TITLE =".to_owned(),
    };

    let mut properties = db_source::header_fields(b);
    properties.retain(|line| {
        !line
            .strip_prefix("VERSION : ")
            .is_some_and(|value| value.trim().is_empty())
    });
    match code.instance_access {
        Some(InstanceAccess::Absolute) => properties.push("CODE_VERSION1".to_owned()),
        Some(InstanceAccess::Ar2Relative) => {}
        None if b.kind == BlockType::Ob => {}
        None if tia => push_note(
            &mut notes,
            "the instance access record is missing or unknown",
        ),
        None => return Err("the instance access record is missing or unknown".into()),
    }

    let table = network_table(b, code);
    let editor_symbols = editor_record(b)
        .map(|record| record.symbols)
        .unwrap_or_default();
    let symbols = selection.symbols_with(&editor_symbols);
    let known = selection.source_known();
    let mut global = symbols.global();
    for (db, byte, bit, ty, count, name) in known.db_any_names() {
        global.name_db_any(db, byte, bit, ty, count, name);
    }
    let mut decoded = sclbench_mc7::decode_code(&code.code, &interface, known, table.as_ref());
    if let Some(actual) = decoded.instructions.iter().find_map(|i| match &i.kind {
        InstrKind::Call(call) => known.unnamed_composite(call, &interface),
        _ => None,
    }) {
        let why = format!(
            "no member of the DB is known at the address a composite parameter gets: {actual}"
        );
        if !tia {
            return Err(why);
        }
        push_note(&mut notes, why);
    }
    if let Some(unknown) = decoded.instructions.iter().find(|i| i.is_unknown()) {
        let why = format!("unknown instruction at offset {:#06x}", unknown.offset);
        if !tia {
            return Err(why);
        }
        push_note(&mut notes, why);
    }
    if !decoded.coverage_faults(code.code.len()).is_empty() {
        let why = "the code bytes do not tile the code subblock";
        if !tia {
            return Err(why.into());
        }
        push_note(&mut notes, why);
    }
    if !decoded.instructions.is_empty() {
        match table.as_ref() {
            None => {
                let why = "the network table is missing";
                if !tia {
                    return Err(why.into());
                }
                push_note(&mut notes, why);
            }
            Some(table) if table.starts().first() != Some(&0) => {
                let why = "the network table does not start its first network at offset 0";
                if !tia {
                    return Err(why.into());
                }
                push_note(&mut notes, why);
            }
            Some(_) => {}
        }
    }
    if let Some(offset) = raw_call_frame(&decoded.instructions) {
        let why = format!("unfolded CALL frame ({{...}} in pointers) at {offset:#06x}");
        if !tia {
            return Err(format!("CALL frame at {offset:#06x} is not folded"));
        }
        push_note(&mut notes, why);
    }
    if let Some((offset, actual)) = ar2_call_actual(&decoded.instructions) {
        let why = format!("CALL at {offset:#06x} prints an AR2 address as an actual: {actual}");
        if !tia {
            return Err(why);
        }
        push_note(&mut notes, why);
    }
    if let Err(why) = scratch::check_compiler_scratch(
        &code.code,
        &interface,
        table.as_ref(),
        &decoded.instructions,
    ) {
        if !tia {
            return Err(why);
        }
        push_note(&mut notes, why);
    }
    if let Some((offset, bits)) = unwritable_real(&decoded.instructions) {
        let why = format!(
            "REAL constant {bits:08X} at offset {offset:#06x} has no source literal that gives its bits"
        );
        if !tia {
            return Err(why);
        }
        push_note(&mut notes, why);
    }
    if tia {
        tia_calls::rewrite_raw_frames(
            &mut decoded.instructions,
            &interface,
            selection.blocks,
            selection,
            &mut notes,
        );
        note_tia_constructs(b, &interface, &decoded.instructions, &mut notes);
    }
    let spans = decoded.statement_spans;
    let lines = sclbench_mc7::listing_for_source_with_spans(
        decoded.instructions,
        &spans,
        table.as_ref(),
        Some(&global),
    );

    let mut out = Vec::new();
    out.extend(heading.split('\n').map(str::to_owned));
    out.extend(title_comment.split('\n').map(str::to_owned));
    let has_properties = !properties.is_empty();
    out.extend(properties);
    if has_properties {
        out.push(String::new());
    }
    out.extend(declaration_lines);
    out.push("BEGIN".to_owned());
    for line in lines {
        if line.offset.is_none() {
            out.extend(line.text.split('\n').map(str::to_owned));
            continue;
        }
        let part = line.part.unwrap_or(ListingPart { index: 0, count: 1 });
        let mut text = line.text;
        if part.index + 1 == part.count && !text.trim_end().ends_with(';') {
            text.push(';');
        }
        if !line.comments.is_empty() {
            text.push_str("  //");
            text.push_str(&line.comments.join("; "));
        }
        out.push(text);
    }
    out.push(
        match b.kind {
            BlockType::Fc => "END_FUNCTION",
            BlockType::Fb => "END_FUNCTION_BLOCK",
            BlockType::Ob => "END_ORGANIZATION_BLOCK",
            _ => return Err(format!("{} is not an FC, FB or OB", b.kind)),
        }
        .to_owned(),
    );
    let mut text = out.join("\n");
    text.push('\n');
    Ok(Source { text, notes })
}

/// Typed constructs TIA is known to refuse or whose TIA spelling this slice
/// cannot write: a system function or block call, and `#RET_VAL` in an FC
/// whose interface has no result.
fn note_tia_constructs(
    b: &Block,
    interface: &Interface,
    instructions: &[Instr],
    notes: &mut Vec<String>,
) {
    let void_fc = b.kind == BlockType::Fc && interface.return_type().is_none();
    for instruction in instructions {
        match &instruction.kind {
            InstrKind::Call(call) => {
                let target = match call.target {
                    CallTarget::Block { kind, number }
                    | CallTarget::Instance { kind, number, .. }
                    | CallTarget::Formal { kind, number, .. } => Some((kind, number)),
                    CallTarget::Local(_) => None,
                };
                if let Some((kind, number)) = target
                    && matches!(kind, BlockKind::Sfc | BlockKind::Sfb)
                {
                    let prefix = match kind {
                        BlockKind::Sfb => "SFB",
                        _ => "SFC",
                    };
                    push_note(notes, format!("system function call: {prefix} {number}"));
                }
                if void_fc {
                    for arg in &call.args {
                        note_ret_val(&arg.actual, notes);
                    }
                }
            }
            InstrKind::BlockCall {
                block, parameters, ..
            } => {
                if parameters.as_ref().is_some_and(|list| !list.is_empty()) {
                    push_note(notes, "call frame ({...} in pointers)");
                }
                match block {
                    Operand::Block { kind, number }
                        if matches!(kind, BlockKind::Sfc | BlockKind::Sfb) =>
                    {
                        let prefix = match kind {
                            BlockKind::Sfb => "SFB",
                            _ => "SFC",
                        };
                        push_note(notes, format!("system function call: {prefix} {number}"));
                    }
                    _ => {}
                }
                if void_fc {
                    note_ret_val(block, notes);
                }
            }
            InstrKind::Op { operand, .. } => {
                if let Some(operand) = operand
                    && void_fc
                {
                    note_ret_val(operand, notes);
                }
            }
            InstrKind::Unknown => {}
        }
    }
}

fn note_ret_val(operand: &Operand, notes: &mut Vec<String>) {
    if operand_uses_ret_val(operand) {
        push_note(notes, "VOID function writes RET_VAL (operand Void)");
    }
}

fn operand_uses_ret_val(operand: &Operand) -> bool {
    match operand {
        Operand::Symbol(name) => name.eq_ignore_ascii_case("RET_VAL"),
        Operand::Composite { root, .. } => root.eq_ignore_ascii_case("RET_VAL"),
        Operand::Qualified { inner, .. }
        | Operand::InRegister { inner, .. }
        | Operand::PointerTo(inner) => operand_uses_ret_val(inner),
        Operand::MemoryIndirect { via, .. } => operand_uses_ret_val(via),
        Operand::Any { pointer, .. } => operand_uses_ret_val(pointer),
        _ => false,
    }
}

/// A REAL constant whose bits no literal STEP 7 accepts gives: the block is
/// copied instead of writing another opcode (`DW#16#...` is not evidence of
/// the same instruction).
fn unwritable_real(instructions: &[Instr]) -> Option<(usize, u32)> {
    fn find(operand: &Operand) -> Option<u32> {
        match operand {
            Operand::Const(Constant::Real(bits))
                if source_real(f32::from_bits(*bits)).is_none() =>
            {
                Some(*bits)
            }
            Operand::Qualified { inner, .. }
            | Operand::InRegister { inner, .. }
            | Operand::PointerTo(inner) => find(inner),
            Operand::MemoryIndirect { via, .. } => find(via),
            Operand::Any { pointer, .. } => find(pointer),
            _ => None,
        }
    }
    instructions.iter().find_map(|instruction| {
        let bits = match &instruction.kind {
            InstrKind::Op {
                operand: Some(operand),
                ..
            } => find(operand),
            InstrKind::Call(call) => call.args.iter().find_map(|arg| find(&arg.actual)),
            InstrKind::BlockCall { block, .. } => find(block),
            _ => None,
        }?;
        Some((instruction.offset, bits))
    })
}

/// The opening `BLD` of a CALL frame some pass could not fold to `CALL`.
fn raw_call_frame(instructions: &[Instr]) -> Option<usize> {
    instructions
        .iter()
        .find_map(|instruction| match &instruction.kind {
            InstrKind::Op {
                mnemonic: Mnemonic::Bld,
                operand: Some(Operand::Const(Constant::Int(number))),
            } if matches!(*number, 1 | 3 | 7 | 9 | 14 | 16) => Some(instruction.offset),
            _ => None,
        })
}

/// A CALL actual still printed as `[AR2,P#..]` (an offset in the caller's
/// instance no name or shifted address resolved).
fn ar2_call_actual(instructions: &[Instr]) -> Option<(usize, String)> {
    instructions
        .iter()
        .find_map(|instruction| match &instruction.kind {
            InstrKind::Call(call) => call
                .args
                .iter()
                .find(|argument| argument.actual.to_string().contains("[AR2,P#"))
                .map(|argument| (instruction.offset, argument.actual.to_string())),
            _ => None,
        })
}

/// SUBBLK attribute bit 0x04 (`COMM_BLOCK`) is set by the compiler itself
/// on an FB declaring SFB 12 or SFB 13 as a multi-instance, and on its
/// instance DB. An STL source has no keyword for it, so the bit must match
/// a direct SFB 12/13 declaration and no held multi-instance FB may have it
/// when the bit is clear: a compile would otherwise change it.
fn check_comm_attribute(
    attributes: u32,
    interface: &Interface,
    blocks: &[Block],
) -> Result<(), String> {
    let mut direct_sfb = None;
    let mut held_fb = None;
    for (index, _) in interface.declarations().iter().enumerate() {
        let declared = interface
            .declared_type(index)
            .map(|ty| DeclaredType::parse(&ty));
        let block = interface.multi_instance_of(index).map(|multi| multi.block);
        let sfb = block
            .filter(|block| block.kind == BlockKind::Sfb)
            .map(|block| block.number)
            .or(match declared {
                Some(DeclaredType::Sfb(number)) => Some(number),
                _ => None,
            });
        if matches!(sfb, Some(12 | 13)) {
            direct_sfb = sfb;
        }
        let fb = block
            .filter(|block| block.kind == BlockKind::Fb)
            .map(|block| block.number)
            .or(match declared {
                Some(DeclaredType::Fb(number)) => Some(number),
                _ => None,
            });
        if let Some(number) = fb
            && blocks.iter().any(|b| {
                b.kind == BlockType::Fb
                    && b.number == u32::from(number)
                    && code_subblock(b).is_some_and(|code| code.attributes & 0x04 != 0)
            })
        {
            held_fb = Some(number);
        }
    }
    match (attributes & 0x04 != 0, direct_sfb, held_fb) {
        (true, None, _) => {
            Err("attribute 0x04 is set but the block declares no SFB 12 or SFB 13 directly".into())
        }
        (false, Some(number), _) => Err(format!(
            "attribute 0x04 is clear but the block declares SFB {number} directly"
        )),
        (false, None, Some(number)) => Err(format!(
            "attribute 0x04 is clear but its multi-instance FB {number} has attribute 0x04"
        )),
        _ => Ok(()),
    }
}

/// The heading line: block type, number and, for an FC, its result type.
fn block_heading(
    kind: BlockType,
    number: u32,
    interface: &Interface,
    selection: &Selection<'_>,
    tia: bool,
) -> Result<String, String> {
    let gap = if tia { "" } else { " " };
    match kind {
        BlockType::Ob => Ok(format!("ORGANIZATION_BLOCK OB{gap}{number}")),
        BlockType::Fb => Ok(format!("FUNCTION_BLOCK FB{gap}{number}")),
        BlockType::Fc => {
            let Some(result) = interface.return_type() else {
                return Ok(format!("FUNCTION FC{gap}{number} : VOID"));
            };
            let return_type = match result {
                ReturnType::Named(ty) => ty,
                ReturnType::Struct(shape) => {
                    let shape = shape.ok_or_else(|| {
                        "the FC result is a STRUCT with no layout in the record".to_owned()
                    })?;
                    let udts = selection.udt_texts();
                    let texts = UdtTexts {
                        texts: udts,
                        symbol: &|_: &str| None,
                    };
                    let candidates: Vec<(u16, UdtLayout)> = (udts.keys())
                        .filter_map(|&n| Some((n, UdtLayout::of(n, &texts)?)))
                        .filter(|(_, layout)| layout.shape == shape)
                        .collect();
                    match candidates.as_slice() {
                        [(udt, first), rest @ ..]
                            if rest.iter().all(|(_, layout)| layout.names == first.names) =>
                        {
                            format!("UDT {udt}")
                        }
                        _ => {
                            return Err(
                                "the FC result is a STRUCT whose UDT is not known".to_owned()
                            );
                        }
                    }
                }
            };
            Ok(format!("FUNCTION FC{gap}{number} : {return_type}"))
        }
        _ => Err(format!("{kind} is not an FC or FB")),
    }
}

/// The declaration sections with initial values and stored comments. When
/// no layer renames the block and the stored text names the interface's
/// declarations, the stored text itself is kept; otherwise the interface
/// renders them (with the stored comments placed back by section order).
fn declaration_source(
    b: &Block,
    interface: &mut Interface,
    raw: &str,
    selection: &Selection<'_>,
) -> Vec<String> {
    let raw_lines = source_lines(raw);
    let raw_rows = declaration_rows(raw);
    let raw_names: Vec<&str> = raw_rows
        .iter()
        .filter(|row| row.depth == 1)
        .map(|row| row.name.as_str())
        .collect();
    let interface_names: Vec<&str> = interface
        .declarations()
        .iter()
        .filter(|d| d.section != Section::Return)
        .map(|d| d.name.as_str())
        .collect();
    let block_key = format!("{}{}", b.kind, b.number);
    let same_names = raw_names == interface_names;
    if same_names && !selection.block_has_names(&block_key) {
        return raw_lines;
    }
    let raw_comments = comments_by_section(&raw_rows);
    let mut used: BTreeMap<u8, usize> = BTreeMap::new();
    let targets: Vec<(usize, u8)> = interface
        .declarations()
        .iter()
        .enumerate()
        .filter(|(_, declaration)| declaration.section != Section::Return)
        .map(|(index, declaration)| (index, declaration.section.code()))
        .collect();
    for (index, section) in targets {
        let cursor = used.entry(section).or_default();
        let raw = section_name(section)
            .and_then(|name| raw_comments.get(name))
            .and_then(|comments| comments.get(*cursor));
        *cursor += 1;
        if let Some(comment) = raw.filter(|comment| !comment.is_empty()) {
            interface.comment_declaration(index, comment);
        }
    }
    let text = interface.var_sections_with_initial_values();
    source_lines(&text)
}

fn section_name(section: u8) -> Option<&'static str> {
    match Section::from_code(section) {
        Section::In => Some("VAR_INPUT"),
        Section::Out => Some("VAR_OUTPUT"),
        Section::InOut => Some("VAR_IN_OUT"),
        Section::Stat => Some("VAR"),
        Section::Temp => Some("VAR_TEMP"),
        _ => None,
    }
}

fn comments_by_section(
    rows: &[crate::project::core::declarations::DeclRow],
) -> BTreeMap<String, Vec<String>> {
    let mut comments: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut current: Option<String> = None;
    for row in rows {
        if row.depth == 0 && row.kind == RowKind::Section {
            current = Some(row.name.clone());
        } else if row.depth == 1
            && let Some(section) = &current
        {
            comments
                .entry(section.clone())
                .or_default()
                .push(row.comment.clone());
        }
    }
    comments
}

fn source_lines(text: &str) -> Vec<String> {
    let mut lines: Vec<String> = text
        .lines()
        .map(|line| line.trim_end_matches('\r').to_owned())
        .collect();
    while lines.first().is_some_and(|line| line.trim().is_empty()) {
        lines.remove(0);
    }
    while lines.last().is_some_and(|line| line.trim().is_empty()) {
        lines.pop();
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use sclbench_mc7::{BlockKind, Blocks};

    fn bytes(text: &str) -> Vec<u8> {
        text.split_whitespace()
            .map(|byte| u8::from_str_radix(byte, 16).unwrap())
            .collect()
    }

    /// A raw call frame that was not folded is found at its opening offset.
    #[test]
    fn a_raw_call_frame_is_found() {
        let decoded = sclbench_mc7::decode_code(
            &bytes("68 1D 10 0E"),
            &Interface::default(),
            &Blocks::default(),
            None,
        );
        assert_eq!(raw_call_frame(&decoded.instructions), Some(2));
    }
    /// A CALL actual printed as an AR2 address is found with its offset.
    #[test]
    fn an_ar2_call_actual_is_found() {
        let mut callee = Interface::from_ssbpart(&[1, 0, 0, 2, 0, 0, 0, 4, 2]);
        callee.apply_declaration_text("VAR_OUTPUT\r\n  x : WORD;\r\nEND_VAR\r\n");
        let callees = Blocks::from([(BlockKind::Fc, 220, callee)]);
        let code = bytes(
            "10 01 41 60 00 56 FE 6F 00 14 \
             3D DC 70 0B 00 04 87 00 00 C0 \
             FE 6B 00 14 7E 62 00 18 FE 0A 7F D0 BE 5E 00 40 FE 6B 00 14 10 02",
        );
        let decoded = sclbench_mc7::decode_code(&code, &Interface::default(), &callees, None);
        let (offset, actual) = ar2_call_actual(&decoded.instructions).expect("an AR2 actual");
        assert_eq!(offset, 0);
        assert!(actual.contains("[AR2,P#"), "{actual}");
    }

    #[test]
    fn unwritable_real_constants_are_found_in_instructions_and_call_actuals() {
        use sclbench_mc7::Interface;
        let decoded = |bits: u32| {
            let mut code = vec![0x38, 0x01];
            code.extend_from_slice(&bits.to_be_bytes());
            sclbench_mc7::decode_code(&code, &Interface::default(), &Blocks::default(), None)
        };
        assert_eq!(unwritable_real(&decoded(0x4013_5d8e).instructions), None);
        assert_eq!(
            unwritable_real(&decoded(0x7fc0_0000).instructions),
            Some((0, 0x7fc0_0000))
        );
        assert_eq!(
            unwritable_real(&decoded(0x0000_0001).instructions),
            Some((0, 0x0000_0001))
        );
        let call = Instr {
            offset: 4,
            bytes: Vec::new(),
            label: None,
            kind: InstrKind::Call(sclbench_mc7::Call {
                target: sclbench_mc7::CallTarget::Block {
                    kind: BlockKind::Fc,
                    number: 21,
                },
                args: vec![sclbench_mc7::Argument {
                    formal: "r".to_owned(),
                    actual: Operand::Const(Constant::Real(0x7f80_0000)),
                }],
                form: sclbench_mc7::CallForm::Parameters,
            }),
        };
        assert_eq!(unwritable_real(&[call]), Some((4, 0x7f80_0000)));
    }

    #[test]
    fn tia_notes_system_calls_and_unfolded_call_frames() {
        let block = Block {
            problems: Vec::new(),
            id: String::new(),
            kind: BlockType::Fc,
            number: 1,
            language: Language::Stl,
            family: Vec::new(),
            name: Vec::new(),
            author: Vec::new(),
            version: Vec::new(),
            subblocks: Vec::new(),
        };
        let system = Instr {
            offset: 0,
            bytes: Vec::new(),
            label: None,
            kind: InstrKind::Call(sclbench_mc7::Call {
                target: sclbench_mc7::CallTarget::Block {
                    kind: BlockKind::Sfc,
                    number: 20,
                },
                args: Vec::new(),
                form: sclbench_mc7::CallForm::Bare,
            }),
        };
        let frame = Instr {
            offset: 2,
            bytes: Vec::new(),
            label: None,
            kind: InstrKind::BlockCall {
                conditional: false,
                block: Operand::Block {
                    kind: BlockKind::Fc,
                    number: 5,
                },
                parameters: Some(vec![sclbench_mc7::ParamDescriptor::Pointer {
                    area: sclbench_mc7::ParamArea::L,
                    bit_address: 0,
                }]),
            },
        };
        let mut notes = Vec::new();
        note_tia_constructs(&block, &Interface::default(), &[system, frame], &mut notes);
        assert!(
            notes.contains(&"system function call: SFC 20".to_owned()),
            "{notes:?}"
        );
        assert!(
            notes.contains(&"call frame ({...} in pointers)".to_owned()),
            "{notes:?}"
        );
    }
}
