//! Rewrites raw STL call frames (`UC FC n { P#L 2.0, ... };`) as parameterized
//! `CALL` statements for `--target tia`. Only frames whose callee interface,
//! formal count, and every actual width or declared variable are certain are
//! rewritten; the rest stay as decoded with a note saying why.

use super::Selection;
use crate::project::core::subblocks::code_subblock;
use sclbench_mc7::{
    Area, BlockKind, Call, CallForm, CallFormal, CallTarget, Constant, DataType, Instr, InstrKind,
    Interface, Mnemonic, Operand, ParamArea, ParamDescriptor, Section, Width,
};
use sclbench_s7p::BlockType;
use std::collections::{BTreeMap, BTreeSet};

/// Context shared across frame rewriting for one block.
struct CallCtx<'a> {
    caller: &'a Interface,
    staged: Option<&'a BTreeMap<u16, (u16, u8)>>,
    blocks: &'a [sclbench_s7p::Block],
    selection: &'a Selection<'a>,
}

/// Tracks 6-byte local DB pointers (`L W#16#0; T LW s; L DW#16#87xxxxxx; T LD s+2;`)
/// staged immediately before a raw `UC` frame inside the same basic block.
#[derive(Default)]
struct StagedPointers {
    last_word: Option<u16>,
    last_dword: Option<u32>,
    db_zero: BTreeSet<u16>,
    area_ptrs: BTreeMap<u16, u32>,
}

impl StagedPointers {
    fn reset(&mut self) {
        self.last_word = None;
        self.last_dword = None;
        self.db_zero.clear();
        self.area_ptrs.clear();
    }

    fn invalidate(&mut self, start: u16, len: u16) {
        let end = start.saturating_add(len);
        self.db_zero
            .retain(|&off| off.saturating_add(2) <= start || off >= end);
        self.area_ptrs
            .retain(|&off, _| off.saturating_add(4) <= start || off >= end);
    }

    fn observe(&mut self, instr: &Instr) {
        if instr.label.is_some() {
            self.reset();
        }
        match &instr.kind {
            InstrKind::Call(_) | InstrKind::BlockCall { .. } | InstrKind::Unknown => {
                self.reset();
            }
            InstrKind::Op { mnemonic, operand } => {
                // Any indirect write (address register or memory-indirect) may hit a staged slot.
                if is_write_mnemonic(*mnemonic)
                    && matches!(
                        operand,
                        Some(
                            Operand::RegisterIndirect { .. }
                                | Operand::MemoryIndirect { .. }
                                | Operand::InRegister { .. }
                        )
                    )
                {
                    self.reset();
                    return;
                }
                match (mnemonic, operand) {
                    (
                        Mnemonic::Ju
                        | Mnemonic::Jc
                        | Mnemonic::Jcn
                        | Mnemonic::Be
                        | Mnemonic::Bec
                        | Mnemonic::Beu,
                        _,
                    ) => {
                        self.reset();
                    }
                    (Mnemonic::L, Some(Operand::Const(Constant::Word(w)))) => {
                        self.last_word = Some(*w);
                        self.last_dword = None;
                    }
                    (Mnemonic::L, Some(Operand::Const(Constant::Int(i)))) => {
                        self.last_word = Some(*i as u16);
                        self.last_dword = None;
                    }
                    (Mnemonic::L, Some(Operand::Const(Constant::Dword(d)))) => {
                        self.last_dword = Some(*d);
                        self.last_word = None;
                    }
                    (
                        Mnemonic::T,
                        Some(Operand::Cell {
                            area: Area::L,
                            width: Width::Word,
                            offset,
                        }),
                    ) => {
                        self.invalidate(*offset, 2);
                        if self.last_word == Some(0) {
                            self.db_zero.insert(*offset);
                        }
                    }
                    (
                        Mnemonic::T,
                        Some(Operand::Cell {
                            area: Area::L,
                            width: Width::Dword,
                            offset,
                        }),
                    ) => {
                        self.invalidate(*offset, 4);
                        if let Some(bits) = self.last_dword
                            && (bits >> 24) == 0x87
                        {
                            self.area_ptrs.insert(*offset, bits & 0x00ff_ffff);
                        }
                    }
                    (
                        Mnemonic::T,
                        Some(Operand::Cell {
                            area: Area::L,
                            width: Width::Byte,
                            offset,
                        }),
                    ) => {
                        self.invalidate(*offset, 1);
                    }
                    (
                        _,
                        Some(Operand::Bit {
                            area: Area::L,
                            byte,
                            ..
                        }),
                    ) if is_write_mnemonic(*mnemonic) => {
                        self.invalidate(*byte, 1);
                    }
                    _ => {
                        self.last_word = None;
                        self.last_dword = None;
                    }
                }
            }
        }
    }

    /// If `slot` holds a staged 6-byte DB pointer (`W#16#0` at `LW slot` and
    /// `DW#16#87xxxxxx` at `LD slot+2`), returns the target local `(byte, bit)`.
    fn target_local(&self, slot: u16) -> Option<(u16, u8)> {
        if !self.db_zero.contains(&slot) {
            return None;
        }
        let bit_addr = *self.area_ptrs.get(&slot.checked_add(2)?)?;
        let byte = u16::try_from(bit_addr / 8).ok()?;
        let bit = (bit_addr % 8) as u8;
        Some((byte, bit))
    }
}

fn is_write_mnemonic(mnemonic: Mnemonic) -> bool {
    matches!(
        mnemonic,
        Mnemonic::T | Mnemonic::Assign | Mnemonic::S | Mnemonic::R
    )
}

/// Rewrites every certain raw call frame in `instructions` in place, appending
/// a reason note for each frame left untouched.
pub(super) fn rewrite_raw_frames(
    instructions: &mut [Instr],
    caller: &Interface,
    blocks: &[sclbench_s7p::Block],
    selection: &Selection<'_>,
    notes: &mut Vec<String>,
) {
    // Snapshot staged 6-byte DB pointers right before each BlockCall.
    let mut staged = StagedPointers::default();
    let mut staged_before: Vec<Option<BTreeMap<u16, (u16, u8)>>> = vec![None; instructions.len()];
    for (idx, instr) in instructions.iter().enumerate() {
        if instr.label.is_some() {
            staged.reset();
        }
        if matches!(instr.kind, InstrKind::BlockCall { .. }) {
            let mut map = BTreeMap::new();
            for &slot in &staged.db_zero {
                if let Some(target) = staged.target_local(slot) {
                    map.insert(slot, target);
                }
            }
            staged_before[idx] = Some(map);
        }
        staged.observe(instr);
    }

    for (idx, instr) in instructions.iter_mut().enumerate() {
        let InstrKind::BlockCall {
            conditional,
            block: Operand::Block { kind, number },
            parameters: Some(params),
        } = &instr.kind
        else {
            continue;
        };
        if params.is_empty() {
            continue;
        }
        let (conditional, kind, number) = (*conditional, *kind, *number);
        if conditional {
            super::push_note(
                notes,
                format!("call frame kept: conditional CC {kind} {number} cannot take parameters"),
            );
            continue;
        }
        let ctx = CallCtx {
            caller,
            staged: staged_before[idx].as_ref(),
            blocks,
            selection,
        };
        match try_rewrite(kind, number, params, &ctx) {
            Ok(call) => {
                instr.kind = InstrKind::Call(call);
            }
            Err(reason) => {
                super::push_note(notes, reason);
            }
        }
    }
}

/// Composite formals passed by a 6-byte DB pointer slot in the caller's `L`
/// area; only the staged pointer target counts, never a variable that happens
/// to lie at the slot itself.
fn is_pointer_slot_composite(ty: DataType) -> bool {
    matches!(
        ty,
        DataType::Array | DataType::Struct | DataType::String | DataType::DateAndTime
    )
}

/// Return type of the time-of-day interrupt SFCs omitted from the library text
/// table. Source: Siemens "System Software for S7-300/400 — System and Standard
/// Functions" reference manual: SFC 28 (`SET_TINT`), SFC 29 (`CAN_TINT`), and
/// SFC 30 (`ACT_TINT`) all return `RET_VAL : INT` as their last parameter.
fn sfc_missing_return_type(number: u16) -> Option<DataType> {
    matches!(number, 28..=30).then_some(DataType::Int)
}

fn try_rewrite(
    kind: BlockKind,
    number: u16,
    params: &[ParamDescriptor],
    ctx: &CallCtx<'_>,
) -> Result<Call, String> {
    let callee = callee_interface(kind, number, ctx.blocks, ctx.selection)?;
    let mut formals = callee.call_formals();
    if kind == BlockKind::Sfc
        && params.len() == formals.len() + 1
        && formals.iter().all(|f| f.section == Section::In)
        && let Some(ret_ty) = sfc_missing_return_type(number)
    {
        formals.push(CallFormal {
            name: "RET_VAL".to_owned(),
            section: Section::Return,
            ty: ret_ty,
            shape: None,
        });
    }
    if formals.len() != params.len() {
        return Err(format!(
            "call frame kept: {kind} {number} has {} formals, frame has {} pointers",
            formals.len(),
            params.len()
        ));
    }
    let mut args = Vec::with_capacity(formals.len());
    for (formal, param) in formals.iter().zip(params.iter()) {
        let actual = actual_for_formal(kind, number, formal, param, ctx)?;
        let formal_name = match kind {
            BlockKind::Sfc => tia_sfc_param(number, &formal.name).to_owned(),
            _ => formal.name.clone(),
        };
        args.push(sclbench_mc7::Argument {
            formal: formal_name,
            actual,
        });
    }
    Ok(Call {
        target: CallTarget::Block { kind, number },
        args,
        form: CallForm::Parameters,
    })
}

fn callee_interface(
    kind: BlockKind,
    number: u16,
    blocks: &[sclbench_s7p::Block],
    selection: &Selection<'_>,
) -> Result<Interface, String> {
    match kind {
        BlockKind::Fc | BlockKind::Fb => {
            let block_type = match kind {
                BlockKind::Fc => BlockType::Fc,
                _ => BlockType::Fb,
            };
            let block = blocks
                .iter()
                .find(|b| b.kind == block_type && b.number == u32::from(number))
                .ok_or_else(|| format!("call frame kept: callee {kind} {number} not in program"))?;
            let code = code_subblock(block).ok_or_else(|| {
                format!("call frame kept: callee {kind} {number} has no code subblock")
            })?;
            Ok(selection.interface(block, code))
        }
        BlockKind::Sfc => Interface::system_function(number)
            .or_else(|| Interface::library_function(number))
            .ok_or_else(|| format!("call frame kept: SFC {number} not in system table")),
        BlockKind::Sfb => Interface::system_signature(false, number, usize::MAX)
            .ok_or_else(|| format!("call frame kept: SFB {number} not in system table")),
        _ => Err(format!(
            "call frame kept: unsupported callee {kind} {number}"
        )),
    }
}

/// TIA parameter names proven for STL/SCL system function calls; all other
/// formals keep the name decoded from the system table.
fn tia_sfc_param(number: u16, name: &str) -> &str {
    match (number, name.to_ascii_uppercase().as_str()) {
        (1, "CDT") => "OUT",
        (51, "SSL_ID") => "SZL_ID",
        (51, "SSL_HEADER") => "SZL_HEADER",
        _ => name,
    }
}

fn actual_for_formal(
    kind: BlockKind,
    number: u16,
    formal: &CallFormal,
    param: &ParamDescriptor,
    ctx: &CallCtx<'_>,
) -> Result<Operand, String> {
    match *param {
        ParamDescriptor::Number(n) => {
            if formal.ty == DataType::BlockDb {
                Ok(Operand::Block {
                    kind: BlockKind::Db,
                    number: n,
                })
            } else {
                Err(format!(
                    "call frame kept: {kind} {number} formal {} ({}) got number {n}",
                    formal.name,
                    formal.ty.declaration_name()
                ))
            }
        }
        ParamDescriptor::Pointer { area, bit_address } => {
            let byte_u32 = bit_address / 8;
            let bit = (bit_address % 8) as u8;
            let byte = u16::try_from(byte_u32).map_err(|_| {
                format!(
                    "call frame kept: {kind} {number} formal {} address {byte_u32}.{bit} out of range",
                    formal.name
                )
            })?;

            // Composite formals (STRING, DATE_AND_TIME, STRUCT, ARRAY) receive
            // a 6-byte DB pointer slot: only the staged pointer target counts,
            // never a variable that happens to lie at the slot itself.
            if is_pointer_slot_composite(formal.ty) {
                if area == ParamArea::V
                    && let Some((tb, tbit)) = ctx.staged.and_then(|m| m.get(&byte)).copied()
                    && let Some(name) = declared_temp_at(ctx.caller, tb, tbit, formal.ty)
                {
                    return Ok(Operand::Symbol(name));
                }
                return Err(format!(
                    "call frame kept: {kind} {number} formal {} ({}) has no staged pointer found at P#{}",
                    formal.name,
                    type_label(formal.ty),
                    pointer_label(area, byte, bit)
                ));
            }

            // POINTER formals stay raw (not decoded from a bare slot pointer).
            if matches!(formal.ty, DataType::Pointer | DataType::PointerStruct) {
                return Err(format!(
                    "call frame kept: {kind} {number} formal {} (POINTER) cannot be rewritten from P#{}",
                    formal.name,
                    pointer_label(area, byte, bit)
                ));
            }

            // Elementary types and ANY: a declared temp in L at the exact address and type.
            if area == ParamArea::V
                && let Some(name) = declared_temp_at(ctx.caller, byte, bit, formal.ty)
            {
                return Ok(Operand::Symbol(name));
            }

            if matches!(
                formal.ty,
                DataType::Any
                    | DataType::InOutPointer
                    | DataType::Marker
                    | DataType::FbInstance
                    | DataType::Other(_)
            ) {
                return Err(format!(
                    "call frame kept: {kind} {number} formal {} ({}) has no declared variable at P#{}",
                    formal.name,
                    type_label(formal.ty),
                    pointer_label(area, byte, bit)
                ));
            }

            let op_area = match area {
                ParamArea::V => Area::L,
                ParamArea::M => Area::M,
                ParamArea::I => Area::I,
                ParamArea::Q => Area::Q,
                ParamArea::Db => Area::Db,
                ParamArea::Di => Area::Di,
                ParamArea::P | ParamArea::L => {
                    return Err(format!(
                        "call frame kept: {kind} {number} formal {} uses unsupported area P#{}",
                        formal.name,
                        pointer_label(area, byte, bit)
                    ));
                }
            };

            if formal.ty == DataType::Bool {
                return Ok(Operand::Bit {
                    area: op_area,
                    byte,
                    bit,
                });
            }

            let Some(width) = formal.ty.load_width() else {
                return Err(format!(
                    "call frame kept: {kind} {number} formal {} has unsupported type {}",
                    formal.name,
                    formal.ty.declaration_name()
                ));
            };

            if bit != 0 {
                return Err(format!(
                    "call frame kept: {kind} {number} formal {} ({}) pointer P#{} is not byte-aligned",
                    formal.name,
                    formal.ty.declaration_name(),
                    pointer_label(area, byte, bit)
                ));
            }

            Ok(Operand::Cell {
                area: op_area,
                width,
                offset: byte,
            })
        }
    }
}

fn declared_temp_at(caller: &Interface, byte: u16, bit: u8, ty: DataType) -> Option<String> {
    let locals = caller.locals()?;
    locals
        .into_iter()
        .find(|slot| {
            slot.byte == byte
                && slot.ty == ty
                && if ty == DataType::Bool {
                    slot.bit.unwrap_or(0) == bit
                } else {
                    bit == 0 && slot.bit.unwrap_or(0) == 0
                }
        })
        .map(|slot| slot.name)
}

fn type_label(ty: DataType) -> &'static str {
    match ty {
        DataType::Array => "ARRAY",
        DataType::Struct => "STRUCT",
        DataType::String => "STRING",
        DataType::DateAndTime => "DATE_AND_TIME",
        DataType::InOutPointer => "IN_OUT POINTER",
        DataType::Marker => "MARKER",
        DataType::FbInstance => "FB INSTANCE",
        DataType::Other(_) => "UNKNOWN",
        _ => ty.declaration_name(),
    }
}

fn pointer_label(area: ParamArea, byte: u16, bit: u8) -> String {
    let prefix = match area {
        ParamArea::P => "P ",
        ParamArea::I => "I ",
        ParamArea::Q => "Q ",
        ParamArea::M => "M ",
        ParamArea::Db => "DBX ",
        ParamArea::Di => "DIX ",
        ParamArea::V | ParamArea::L => "L ",
    };
    format!("{prefix}{byte}.{bit}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use sclbench_mc7::{AddressRegister, CallForm};
    use sclbench_s7p::{Block, Language, Subblock, SubblockKind};

    fn make_block(kind: BlockType, number: u32, ssbpart: Vec<u8>) -> Block {
        let code_kind = SubblockKind::code_of(kind).unwrap();
        Block {
            problems: Vec::new(),
            id: String::new(),
            kind,
            number,
            language: Language::Stl,
            family: Vec::new(),
            name: Vec::new(),
            author: Vec::new(),
            version: Vec::new(),
            subblocks: vec![Subblock {
                kind: code_kind,
                language: Language::Stl,
                password: 0,
                attributes: 0,
                lengths: [0, ssbpart.len(), 0],
                local_data_length: 0,
                code: Vec::new(),
                interface: ssbpart,
                extra: Vec::new(),
                timestamp1: Vec::new(),
                timestamp2: Vec::new(),
                author: Vec::new(),
                family: Vec::new(),
                name: Vec::new(),
                version: Vec::new(),
                instance_access: None,
            }],
        }
    }

    fn block_call(
        conditional: bool,
        kind: BlockKind,
        number: u16,
        params: Vec<ParamDescriptor>,
        label: Option<&str>,
    ) -> Instr {
        Instr {
            offset: 0,
            bytes: Vec::new(),
            label: label.map(Into::into),
            kind: InstrKind::BlockCall {
                conditional,
                block: Operand::Block { kind, number },
                parameters: Some(params),
            },
        }
    }

    fn op(mnemonic: Mnemonic, operand: Operand) -> Instr {
        Instr {
            offset: 0,
            bytes: Vec::new(),
            label: None,
            kind: InstrKind::Op {
                mnemonic,
                operand: Some(operand),
            },
        }
    }

    fn stage_l_ptr(slot: u16, target_byte: u32) -> [Instr; 4] {
        [
            op(Mnemonic::L, Operand::Const(Constant::Word(0))),
            op(
                Mnemonic::T,
                Operand::Cell {
                    area: Area::L,
                    width: Width::Word,
                    offset: slot,
                },
            ),
            op(
                Mnemonic::L,
                Operand::Const(Constant::Dword(0x8700_0000 | (target_byte * 8))),
            ),
            op(
                Mnemonic::T,
                Operand::Cell {
                    area: Area::L,
                    width: Width::Dword,
                    offset: slot + 2,
                },
            ),
        ]
    }

    fn ptr(area: ParamArea, byte: u32, bit: u32) -> ParamDescriptor {
        ParamDescriptor::Pointer {
            area,
            bit_address: byte * 8 + bit,
        }
    }

    #[test]
    fn rewrites_every_width_area_temp_and_preserves_jump_label() {
        let fc10 = make_block(
            BlockType::Fc,
            10,
            vec![1, 0, 0, 10, 0, 0, 0, 1, 1, 2, 1, 4, 1, 6, 1, 8, 1],
        );
        let blocks = [fc10];
        let udts = std::collections::BTreeMap::new();
        let symbols = crate::symbols::SymbolTable::default();
        let names = crate::project::names::Names::default();
        let selection = Selection::new(&blocks, &udts, &symbols, &names);
        let caller = Interface::from_ssbpart(&[1, 0, 0, 4, 0, 0, 0, 1, 5, 4, 5]);
        let mut instrs = vec![block_call(
            false,
            BlockKind::Fc,
            10,
            vec![
                ptr(ParamArea::V, 0, 0),
                ptr(ParamArea::M, 4, 0),
                ptr(ParamArea::V, 2, 0),
                ptr(ParamArea::Db, 8, 0),
                ptr(ParamArea::Di, 12, 0),
            ],
            Some("M001"),
        )];
        let mut notes = Vec::new();
        rewrite_raw_frames(&mut instrs, &caller, &blocks, &selection, &mut notes);
        assert!(notes.is_empty(), "{notes:?}");
        assert_eq!(
            instrs[0].label.as_ref().map(ToString::to_string).as_deref(),
            Some("M001")
        );
        let InstrKind::Call(call) = &instrs[0].kind else {
            panic!("expected rewritten CALL, got {:?}", instrs[0].kind);
        };
        assert_eq!(call.form, CallForm::Parameters);
        let actuals: Vec<String> = call.args.iter().map(|a| a.actual.to_string()).collect();
        assert_eq!(actuals, ["#TEMP0", "MB 4", "#TEMP1", "DBD 8", "DID 12"]);

        let mut instrs2 = vec![block_call(
            false,
            BlockKind::Fc,
            10,
            vec![
                ptr(ParamArea::I, 1, 3),
                ptr(ParamArea::Q, 2, 0),
                ptr(ParamArea::V, 6, 0),
                ptr(ParamArea::V, 8, 0),
                ptr(ParamArea::M, 16, 0),
            ],
            None,
        )];
        rewrite_raw_frames(
            &mut instrs2,
            &Interface::default(),
            &blocks,
            &selection,
            &mut notes,
        );
        assert!(notes.is_empty(), "{notes:?}");
        let InstrKind::Call(call) = &instrs2[0].kind else {
            panic!("expected rewritten CALL, got {:?}", instrs2[0].kind);
        };
        let actuals: Vec<String> = call.args.iter().map(|a| a.actual.to_string()).collect();
        assert_eq!(actuals, ["I 1.3", "QB 2", "LW 6", "LD 8", "MD 16"]);
    }

    #[test]
    fn resolves_staged_db_pointer_to_declared_composite_temp() {
        let fc6 = make_block(BlockType::Fc, 6, vec![1, 0, 0, 4, 0, 0, 0, 14, 1, 5, 6]);
        let blocks = [fc6];
        let udts = std::collections::BTreeMap::new();
        let symbols = crate::symbols::SymbolTable::default();
        let names = crate::project::names::Names::default();
        let selection = Selection::new(&blocks, &udts, &symbols, &names);
        let caller = Interface::from_ssbpart(&[1, 0, 0, 4, 0, 0, 0, 14, 5, 5, 5]);
        let mut instrs = stage_l_ptr(28, 0).to_vec();
        instrs.push(block_call(
            false,
            BlockKind::Fc,
            6,
            vec![ptr(ParamArea::V, 28, 0), ptr(ParamArea::V, 8, 0)],
            None,
        ));
        let mut notes = Vec::new();
        rewrite_raw_frames(&mut instrs, &caller, &blocks, &selection, &mut notes);
        assert!(notes.is_empty(), "{notes:?}");
        let InstrKind::Call(call) = &instrs[4].kind else {
            panic!("expected rewritten CALL, got {:?}", instrs[4].kind);
        };
        assert_eq!(call.args[0].actual.to_string(), "#TEMP0");
        assert_eq!(call.args[1].actual.to_string(), "#TEMP1");
    }

    #[test]
    fn composite_without_staged_pointer_stays_raw_even_if_temp_lies_at_slot() {
        let fc12 = make_block(BlockType::Fc, 12, vec![1, 0, 0, 2, 0, 0, 0, 14, 1]);
        let blocks = [fc12];
        let udts = std::collections::BTreeMap::new();
        let symbols = crate::symbols::SymbolTable::default();
        let names = crate::project::names::Names::default();
        let selection = Selection::new(&blocks, &udts, &symbols, &names);
        // Caller has DATE_AND_TIME at L 0.0, but NO staged 6-byte pointer.
        let caller = Interface::from_ssbpart(&[1, 0, 0, 2, 0, 0, 0, 14, 5]);
        let mut instrs = vec![block_call(
            false,
            BlockKind::Fc,
            12,
            vec![ptr(ParamArea::V, 0, 0)],
            None,
        )];
        let mut notes = Vec::new();
        rewrite_raw_frames(&mut instrs, &caller, &blocks, &selection, &mut notes);
        assert!(matches!(instrs[0].kind, InstrKind::BlockCall { .. }));
        assert!(
            notes
                .iter()
                .any(|n| n.contains("no staged pointer found at P#L 0.0")),
            "{notes:?}"
        );
    }

    #[test]
    fn indirect_write_resets_staged_pointer() {
        let fc12 = make_block(BlockType::Fc, 12, vec![1, 0, 0, 2, 0, 0, 0, 14, 1]);
        let blocks = [fc12];
        let udts = std::collections::BTreeMap::new();
        let symbols = crate::symbols::SymbolTable::default();
        let names = crate::project::names::Names::default();
        let selection = Selection::new(&blocks, &udts, &symbols, &names);
        let caller = Interface::from_ssbpart(&[1, 0, 0, 2, 0, 0, 0, 14, 5]);
        let mut instrs = stage_l_ptr(28, 0).to_vec();
        // Indirect write through AR1 may overwrite L 28..33: must reset.
        instrs.push(op(
            Mnemonic::T,
            Operand::RegisterIndirect {
                area: None,
                width: Width::Dword,
                register: AddressRegister::Ar1,
                byte: 0,
                bit: 0,
            },
        ));
        instrs.push(block_call(
            false,
            BlockKind::Fc,
            12,
            vec![ptr(ParamArea::V, 28, 0)],
            None,
        ));
        let mut notes = Vec::new();
        rewrite_raw_frames(&mut instrs, &caller, &blocks, &selection, &mut notes);
        assert!(matches!(instrs[5].kind, InstrKind::BlockCall { .. }));
        assert!(
            notes
                .iter()
                .any(|n| n.contains("no staged pointer found at P#L 28.0")),
            "{notes:?}"
        );
    }

    #[test]
    fn keeps_frame_on_mismatch_missing_callee_conditional_pointer_and_any() {
        let fc11 = make_block(BlockType::Fc, 11, vec![1, 0, 0, 4, 0, 0, 0, 5, 1, 0x16, 1]);
        let fc13 = make_block(BlockType::Fc, 13, vec![1, 0, 0, 2, 0, 0, 0, 0x14, 1]);
        let blocks = [fc11, fc13];
        let udts = std::collections::BTreeMap::new();
        let symbols = crate::symbols::SymbolTable::default();
        let names = crate::project::names::Names::default();
        let selection = Selection::new(&blocks, &udts, &symbols, &names);

        let cases = [
            (
                "count mismatch",
                block_call(
                    false,
                    BlockKind::Fc,
                    11,
                    vec![ptr(ParamArea::V, 0, 0)],
                    None,
                ),
                "has 2 formals, frame has 1 pointers",
            ),
            (
                "missing callee",
                block_call(
                    false,
                    BlockKind::Fc,
                    99,
                    vec![ptr(ParamArea::V, 0, 0)],
                    None,
                ),
                "callee FC 99 not in program",
            ),
            (
                "conditional CC",
                block_call(
                    true,
                    BlockKind::Fc,
                    11,
                    vec![ptr(ParamArea::V, 0, 0), ptr(ParamArea::V, 2, 0)],
                    None,
                ),
                "conditional CC FC 11",
            ),
            (
                "ANY without declared temp",
                block_call(
                    false,
                    BlockKind::Fc,
                    11,
                    vec![ptr(ParamArea::V, 0, 0), ptr(ParamArea::V, 2, 0)],
                    None,
                ),
                "ANY) has no declared variable",
            ),
            (
                "POINTER formal kept",
                block_call(
                    false,
                    BlockKind::Fc,
                    13,
                    vec![ptr(ParamArea::V, 0, 0)],
                    None,
                ),
                "(POINTER) cannot be rewritten",
            ),
        ];

        for (label, instr, expect) in cases {
            let mut instrs = vec![instr];
            let mut notes = Vec::new();
            rewrite_raw_frames(
                &mut instrs,
                &Interface::default(),
                &blocks,
                &selection,
                &mut notes,
            );
            assert!(
                matches!(instrs[0].kind, InstrKind::BlockCall { .. }),
                "{label}: frame should stay BlockCall"
            );
            assert!(
                notes.iter().any(|n| n.contains(expect)),
                "{label}: expected note containing {expect:?}, got {notes:?}"
            );
        }
    }

    #[test]
    fn rewrites_sfc1_using_staged_pointer_and_tia_names() {
        let blocks = [];
        let udts = std::collections::BTreeMap::new();
        let symbols = crate::symbols::SymbolTable::default();
        let names = crate::project::names::Names::default();
        let selection = Selection::new(&blocks, &udts, &symbols, &names);
        // Caller: TEMP0 INT at 0..2, TEMP1 DATE_AND_TIME at 2..10.
        let caller = Interface::from_ssbpart(&[1, 0, 0, 4, 0, 0, 0, 5, 5, 14, 5]);
        let mut instrs = stage_l_ptr(28, 2).to_vec();
        instrs.push(block_call(
            false,
            BlockKind::Sfc,
            1,
            vec![ptr(ParamArea::V, 0, 0), ptr(ParamArea::V, 28, 0)],
            None,
        ));
        let mut notes = Vec::new();
        rewrite_raw_frames(&mut instrs, &caller, &blocks, &selection, &mut notes);
        assert!(notes.is_empty(), "{notes:?}");
        let InstrKind::Call(call) = &instrs[4].kind else {
            panic!("expected rewritten SFC CALL, got {:?}", instrs[4].kind);
        };
        assert_eq!(call.args[0].formal, "RET_VAL");
        assert_eq!(call.args[1].formal, "OUT");
        assert_eq!(call.args[0].actual.to_string(), "#TEMP0");
        assert_eq!(call.args[1].actual.to_string(), "#TEMP1");
    }
}
