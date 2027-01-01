//! Lifting MC7 compiled from S7-SCL back to SCL source. Acceptance is
//! recompilation: the lifted source, compiled with the block's options,
//! gives the same code, interface and local data. What the lifter does not
//! understand makes the block `Unsupported` with a reason; it never emits a
//! plausible guess and never falls back to GOTO, except to a label of
//! the source no statement template explains.
//!
//! Stages: machine instructions (`mc7::decode_machine`, whose operands
//! name no DB: `OPN DB 1830; L DBW 4` stays two instructions, and the
//! lowering qualifies the access) without the checks of compiler options
//! (`checks`) → typed steps
//! (`lower`, over the declarations in `frame`) → basic blocks (`cfg`) → symbolic execution of the
//! accumulators and the RLO across block edges, producing statements and
//! branch conditions (`exec`) → IF/ELSE regions (`structure`) → SCL AST
//! (`ast`) → text (`print`).

#[path = "core/access.rs"]
mod access;
#[path = "core/ast.rs"]
mod ast;
#[path = "stages/cfg.rs"]
mod cfg;
mod checks;
#[path = "core/compared.rs"]
mod compared;
#[path = "core/convert.rs"]
mod convert;
#[path = "core/date_time.rs"]
mod date_time;
#[path = "stages/declare.rs"]
mod declare;
#[path = "core/error.rs"]
mod error;
#[path = "stages/exec/mod.rs"]
mod exec;
mod frame;
#[path = "core/globals.rs"]
mod globals;
#[path = "core/invokes.rs"]
mod invokes;
mod lower;
#[path = "core/machine.rs"]
mod machine;
mod model;
#[path = "core/select.rs"]
mod select;
#[path = "core/shape.rs"]
mod shape;
mod structure;
#[path = "core/template.rs"]
mod template;
#[path = "core/tia.rs"]
mod tia;
#[path = "core/types.rs"]
mod types;

pub use access::{Absolute, ReadWrite};
pub use ast::{
    Arg, BinOp, Block, DeclType, Expr, Flow, Head, Invoke, Note, Options, Stmt, Subscripts, VarDecl,
};
pub use checks::{DebugEvidence, DebugSign, DebugVerdict, FoundSign};
pub use date_time::DateAndTime;
pub use declare::{PaddedView, padded_view};
pub use error::{Reason, Unsupported};
pub use invokes::{Placed, Use};
pub use machine::{Bits, Callees, DataMember, Program, Shift};
pub use model::{BlockModel, Report as ModelReport, Verdict as ModelVerdict};
pub use tia::{tia_address_for_symbol, tia_system_call_name};

use frame::BlockType;
use sclbench_mc7::{DecodedCode, Interface, Operand};

/// Lifts FC `number` from its machine instructions and interface;
/// `callees` gives the interface of each FC it calls and the FB of each
/// instance DB it uses.
pub fn lift_fc(
    number: u16,
    code: &DecodedCode,
    iface: &Interface,
    callees: Callees<'_>,
) -> Result<Block, Unsupported> {
    lift(BlockType::Fc, number, code, iface, callees)
}

/// Lifts FB `number`, whose formals and statics lie in its instance, like
/// [`lift_fc`].
pub fn lift_fb(
    number: u16,
    code: &DecodedCode,
    iface: &Interface,
    callees: Callees<'_>,
) -> Result<Block, Unsupported> {
    lift(BlockType::Fb, number, code, iface, callees)
}

/// The forward model's verdict on every basic block of FC `number`
/// ([`model`]); the lifter's text does not depend on it. The block must
/// lift: its options are the lifted block's.
pub fn model_fc(
    number: u16,
    code: &DecodedCode,
    iface: &Interface,
    callees: Callees<'_>,
) -> Result<ModelReport, Unsupported> {
    model_of(BlockType::Fc, number, code, iface, callees)
}

/// The same for FB `number`.
pub fn model_fb(
    number: u16,
    code: &DecodedCode,
    iface: &Interface,
    callees: Callees<'_>,
) -> Result<ModelReport, Unsupported> {
    model_of(BlockType::Fb, number, code, iface, callees)
}

fn model_of(
    block: BlockType,
    number: u16,
    code: &DecodedCode,
    iface: &Interface,
    callees: Callees<'_>,
) -> Result<ModelReport, Unsupported> {
    let options = lift(block, number, code, iface, callees)?.options;
    let stripped = checks::strip(code, iface);
    let facts = lower::code_facts(&stripped.code);
    let name = match block {
        BlockType::Fc => format!("FC{number}"),
        BlockType::Fb => format!("FB{number}"),
    };
    let frame = frame::Frame::of(iface, block, &name, callees, &facts)?;
    let steps = lower::steps(
        &stripped.code,
        &frame,
        callees,
        &stripped.hints,
        stripped.options.unoptimized,
    )?;
    let blocks = cfg::blocks(&steps)?;
    let options_run = with_bcd_checks(stripped.options, &steps);
    let executed = exec::run(&blocks, &frame, options_run, stripped.debug.steps())?;
    Ok(model::report(&blocks, &executed, &frame, options))
}

/// A timer or counter call's BCD check of its value is code of
/// `Scl_SetOKFlag` alone (oracle ltim1204), which the checks of the
/// conversions do not see.
fn with_bcd_checks(mut options: ast::Options, steps: &[machine::Located]) -> ast::Options {
    if steps
        .iter()
        .any(|located| matches!(located.step, machine::Step::BcdCheck { .. }))
    {
        options.ok_flag = true;
    }
    options
}

/// What the code of an FC or FB tells of `Scl_CreateDebugInfo`: the
/// verdict the lifter starts from and the signs it rests on. The lifter
/// may still drop an [`DebugVerdict::Indexed`] option when the arrays do
/// not confirm it; the lifted block's options say what it kept. `iface`
/// is the block's own: its declared TEMPs tell which local store is a
/// stage of a call's actual (`DebugSign::UnpassedStage`).
pub fn debug_evidence(code: &DecodedCode, iface: &Interface) -> DebugEvidence {
    checks::strip(code, iface).debug.evidence()
}

fn lift(
    block: BlockType,
    number: u16,
    code: &DecodedCode,
    iface: &Interface,
    callees: Callees<'_>,
) -> Result<Block, Unsupported> {
    let first = lift_stripped(
        block,
        number,
        code,
        iface,
        callees,
        checks::strip(code, iface),
        false,
    );
    // A byte of a STRING read outside a copy is the byte of an AT view the
    // interface does not show (frame/textview.rs): lifted again with them.
    match first {
        Err(ref refused) if matches!(refused.reason, Reason::Text | Reason::StringLength) => {
            lift_stripped(
                block,
                number,
                code,
                iface,
                callees,
                checks::strip(code, iface),
                true,
            )
            .or(first)
        }
        first => first,
    }
}

/// Lifts the block from its code without the options' checks, `stripped`:
/// the tests take a rule's word out of it to see what the lifter does then.
fn lift_stripped(
    block: BlockType,
    number: u16,
    code: &DecodedCode,
    iface: &Interface,
    callees: Callees<'_>,
    stripped: checks::Stripped<'_>,
    text_views: bool,
) -> Result<Block, Unsupported> {
    let all = &code.instructions;
    let code = &stripped.code;
    let facts = lower::code_facts(code);
    let name = match block {
        BlockType::Fc => format!("FC{number}"),
        BlockType::Fb => format!("FB{number}"),
    };
    let mut frame = frame::Frame::of(iface, block, &name, callees, &facts)?;
    if text_views {
        frame.add_text_views();
    }
    let steps = lower::steps(
        code,
        &frame,
        callees,
        &stripped.hints,
        stripped.options.unoptimized,
    )?;
    let blocks = cfg::blocks(&steps)?;
    let mut options = with_bcd_checks(stripped.options, &steps);
    let folded = stripped.debug.steps();
    let mut executed = exec::run(&blocks, &frame, options, folded)?;
    if !folded.is_empty() && executed.folded {
        options.debug_info = false;
        executed = exec::run(&blocks, &frame, options, &[])?;
    }
    let labels = structure::user_labels(
        code.labels
            .iter()
            .map(|(offset, name)| (*offset, name.as_str())),
    );
    let numbers = structure::compiler_labels(
        code.labels
            .iter()
            .map(|(offset, name)| (*offset, name.as_str())),
    );
    let parsed_debug = options.debug_info;
    let mut debug_signs = Vec::new();
    let read = Read {
        code,
        all,
        frame: &frame,
        labels: &labels,
        numbers: &numbers,
        unnamed: code.labels.is_empty(),
        fc: block == BlockType::Fc,
    };
    let mut block = read.statements(&executed, &name, &mut options, &mut debug_signs)?;
    signs_after_the_body(&mut block, &read, &mut options, &mut debug_signs);
    if options.debug_info && !parsed_debug {
        // A sign read after the parse above can change a statement itself,
        // not only a template. A difference of a variable with itself is one
        // conversion with the option and the same bytes as two conversions
        // without it, `L #ta; L #ta; -D` (oracle lift695 FC15447, FC15449,
        // and DINT_TO_TIME in lift691 FC15184, FC15186); with the option the
        // two-conversion spelling is the one `TAK; TAK` names, `L #ta; L
        // #ta; TAK; TAK; -D` (lift695 FC15451, lift691 FC15180, both
        // debug=y), and without it that spelling is the bare `-D` again. The
        // statements above were read without the option, and the pragma then
        // says `y` over text that is the very DIFF this replaces (the pairwise
        // fuzzer, seed 385's FC20442). So the code is executed and parsed
        // again with the option, and a block that does not parse or check that
        // way is refused: a lifted block is lost, a wrong one keeps the
        // pragma's word for code it does not explain.
        let again = exec::run(&blocks, &frame, options, &[])?;
        // The declarations come from the same run as the body: reading with
        // the option can pick another STRUCT view than the first pass did.
        block = read.statements(&again, &name, &mut options, &mut debug_signs)?;
    }
    checks::every_check_indexed(
        &block,
        &stripped.checked,
        |array| {
            frame
                .arrays_named(array)
                .map(|layout| {
                    layout
                        .dims
                        .iter()
                        .map(|bounds| (i32::from(bounds.lower), i32::from(bounds.upper)))
                        .collect()
                })
                .collect()
        },
        |bounds| frame.declares_bounds(bounds),
    )?;
    block.options = options;
    block.debug_signs = debug_signs;
    globals::Symbols::of(&frame, callees).apply(&mut block);
    Ok(block)
}

/// What a block's code, its lifted blocks and its labels say, the same for
/// every run of the execution.
struct Read<'r> {
    code: &'r DecodedCode,
    /// The code before the checks were stripped.
    all: &'r [sclbench_mc7::Instr],
    frame: &'r frame::Frame<'r>,
    labels: &'r std::collections::BTreeMap<usize, String>,
    numbers: &'r std::collections::BTreeMap<usize, u16>,
    /// The code keeps no label names (an upload).
    unnamed: bool,
    fc: bool,
}

impl Read<'_> {
    /// The block of one run of the execution `executed`, its statements
    /// read, its declarations from the same run and its labels written.
    fn statements(
        &self,
        executed: &exec::Executed,
        name: &str,
        options: &mut Options,
        signs: &mut Vec<DebugSign>,
    ) -> Result<Block, Unsupported> {
        let (body, jumps) = parse_body(
            executed,
            self.labels,
            self.numbers,
            self.unnamed,
            options,
            signs,
        )?;
        // A body whose templates jump otherwise than the code would compile
        // to other code: refused, not lifted wrong (debt plan step 5, stage
        // 2).
        if let Some(detail) = jumps {
            return Err(Unsupported::block(Reason::Jumps { detail }));
        }
        let mut block = self.frame.block(name.to_owned(), body, &executed.views)?;
        block.labels = structure::goto_labels(&block.body);
        Ok(block)
    }
}

/// The signs that show `Scl_CreateDebugInfo` from the lifted block, and
/// from the code, where the statements alone do not tell it.
fn signs_after_the_body(
    block: &mut Block,
    read: &Read<'_>,
    options: &mut Options,
    debug_signs: &mut Vec<DebugSign>,
) {
    let (code, all, frame) = (read.code, read.all, read.frame);
    if !options.debug_info && ast::self_operation(block) {
        options.debug_info = true;
        debug_signs.push(DebugSign::SelfOperation);
    }
    if !options.debug_info && ast::member_identity(block, |name| frame.instance_member(name)) {
        options.debug_info = true;
        debug_signs.push(DebugSign::KeptIdentity);
    }
    if !options.debug_info && !options.unoptimized && ast::compared_true(block) {
        options.debug_info = true;
        debug_signs.push(DebugSign::ComparedTrue);
    }
    if !options.debug_info && !options.unoptimized && kept_reload(code, all, frame) {
        options.debug_info = true;
        debug_signs.push(DebugSign::KeptReload);
    }
    signs_from_the_code(read, options, debug_signs);
}

/// The signs the code's instructions show without the option: the `TAK`s
/// of a conversion the option holds, and a bit it reloads, which the
/// block's statements do not show.
fn signs_from_the_code(read: &Read<'_>, options: &mut Options, debug_signs: &mut Vec<DebugSign>) {
    let (code, frame, fc) = (read.code, read.frame, read.fc);
    if !options.debug_info {
        // The value the option carried in ACCU2 is one the compiler holds
        // after the store. That is what `held_after_store` says for a variable
        // of the block's own or of an FB, but it says no for an FC's output and
        // in/out: an FC reaches those through the parameter's pointer, and the
        // anchor it cites (lift78 FC2782, `T #io; L #io`) reloads one **by
        // name**. A `TAK` is not a reload by name: it takes the value out of
        // ACCU2, so an FC's formal is held for this sign as an FB's is, `T
        // #kv; L #kyc; DTR; TAK; +R` for `kv := kx; kr := kx +
        // DINT_TO_REAL(kyc)` (oracle lift802 FC18609 against FC18610);
        // `T #kv; L #ky; TAK; ==D` for a comparison (lift802 FC19157).
        // A **global DB** cell is not, which is what the lift499/fz1119n519
        // shape shows: `T DB20000.DBW 2; L #inby20; TAK; ==I` reads a POINTER's
        // header with the option off, so the store's target must be a variable
        // of the frame, an FC's formal included.
        let held = |operand: &Operand| match frame.cell(operand) {
            Some(machine::Cell::Var(var)) => frame.held_after_store(var) || frame.fc_formal(var),
            _ => false,
        };
        let ty = |operand: &Operand| match frame.cell(operand) {
            Some(machine::Cell::Var(var)) => Some(frame.ty(var)),
            _ => None,
        };
        if !options.unoptimized {
            for (sign, found) in [
                (
                    DebugSign::TakenForCommutative,
                    checks::taken_for_commutative(&code.instructions, held, ty).is_some(),
                ),
                (
                    DebugSign::TakenForComparison,
                    checks::taken_for_a_comparison(&code.instructions, held, ty).is_some(),
                ),
            ] {
                if found {
                    options.debug_info = true;
                    debug_signs.push(sign);
                }
            }
        }
    }
    if !options.debug_info
        && !options.unoptimized
        && checks::reloaded_bit(
            &code.instructions,
            // an FC's TEMP assigned from any bit (lift677 FC14689)
            |operand| {
                fc || matches!(frame.bit_cell(operand), Some(machine::BitCell::Var(var)) if frame.own_var(var))
            },
            |operand| matches!(frame.bit_cell(operand), Some(machine::BitCell::Var(var)) if frame.rereads_with_debug(var)),
        )
    {
        options.debug_info = true;
        debug_signs.push(DebugSign::ReloadedBit);
    }
}

/// The statements of `executed`, read with `options` as they stand, and the
/// detail of a jump no template explains (`None` once `Scl_CreateDebugInfo`
/// accounts for it, which sets the option here and pushes the sign).
fn parse_body(
    executed: &exec::Executed,
    labels: &std::collections::BTreeMap<usize, String>,
    numbers: &std::collections::BTreeMap<usize, u16>,
    unnamed: bool,
    options: &mut Options,
    signs: &mut Vec<DebugSign>,
) -> Result<(Vec<Stmt>, Option<String>), Unsupported> {
    let body = match structure::body(&executed.lifted, labels, numbers, options.debug_info) {
        Ok(body) if structure::fits(&body, &executed.lifted, options.debug_info) => body,
        // An upload keeps no label names, so a GOTO of the source is not
        // told from the compiler's jumps by its label (a real upload's FB,
        // lifted with `GOTO A000` from its offline copy). Only blocks
        // refused so far are parsed again, so no lifted one changes.
        other if unnamed => {
            match structure::body_without_labels(&executed.lifted, numbers, options.debug_info) {
                Some(body) => body,
                None => other?,
            }
        }
        other => other?,
    };
    let mut jumps = structure::check(&body, &executed.lifted, options.debug_info);
    // `Scl_CreateDebugInfo` leaves jumps unthreaded that the loads it
    // keeps need not show: jumps only the option explains are its sign
    // (DebugSign::UnthreadedJumps), kept on the block for the report.
    if jumps.is_some()
        && !options.debug_info
        && structure::check(&body, &executed.lifted, true).is_none()
    {
        options.debug_info = true;
        jumps = None;
        signs.push(DebugSign::UnthreadedJumps);
    }
    Ok((body, jumps))
}

/// Whether optimized code loads a variable again that ACCU1 still holds
/// ([`DebugSign::KeptReload`]).
fn kept_reload(code: &DecodedCode, all: &[sclbench_mc7::Instr], frame: &frame::Frame<'_>) -> bool {
    let var = |operand: &Operand| match frame.cell(operand) {
        Some(machine::Cell::Var(var)) => Some(var),
        _ => None,
    };
    checks::kept_reload(
        &code.instructions,
        all,
        |operand| var(operand).is_some_and(|var| frame.held_after_store(var)),
        |operand| var(operand).is_some_and(|var| frame.held_after_load(var)),
    )
}

#[cfg(test)]
mod tests;
