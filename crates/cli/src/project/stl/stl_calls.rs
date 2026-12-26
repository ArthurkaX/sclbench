//! The calls of a block in its caller's STL: a CALL with its actuals as
//! the decoder reads them, an absolute DB address with the member there;
//! a `UC`/`CC` with the instance the DI register and AR2 hold at the call,
//! and no actuals to read unless the block has no parameters or the code
//! before the call stores its inputs plainly (`stl_instance_inputs`). Read from
//! the typed instructions, never from the listing's text.

use super::super::{
    call_sites::{ActualsFrom, CallArg, CallSite, Callee, multi_instances},
    stl::Selection,
};
use super::{
    stl_instance_inputs::{Home, Input, instance_inputs},
    stl_members::{Accesses, Holds, db_accesses},
    stl_staging::{Actual, Flow, actuals_at},
};
use sclbench_mc7::{
    AddressRegister, Area, BlockKind, Call, CallTarget, DecodedCode, IndirectTarget, InstanceBlock,
    Instr, InstrKind, Interface, Mnemonic, Operand, ParamDescriptor, RegisterBase, RegisterFact,
    RegisterState, Section, unfolded_actuals,
};

/// One caller's STL read for the calls of one block.
pub(in crate::project) struct StlCaller<'a> {
    pub callee: Callee<'a>,
    /// The caller's interface.
    pub interface: &'a Interface,
    pub selection: &'a Selection<'a>,
}

/// The registers at a `UC`/`CC` that say which instance it runs.
#[derive(Debug, Clone)]
struct At {
    /// The DB the DI register holds, where the listing opened it.
    di: Option<Holds>,
    ar2: RegisterFact,
    /// No instruction of the caller changes its DI register: it holds
    /// the caller's own instance throughout.
    own: bool,
}

impl StlCaller<'_> {
    /// Every call of the block in `decoded`, in code order; `starts` are
    /// the network starts, where the listing forgets the open DBs.
    pub fn sites(&self, decoded: &DecodedCode, starts: &[usize]) -> Vec<CallSite> {
        let target = self.callee.target;
        let accesses = db_accesses(&decoded.instructions, starts);
        let own = keeps_own_instance(&decoded.instructions);
        let staging = Staging {
            decoded,
            starts,
            accesses: &accesses,
        };
        decoded
            .instructions
            .iter()
            .zip(&accesses)
            .enumerate()
            .filter_map(|(index, (i, accesses))| match &i.kind {
                InstrKind::Call(call) => self.macro_site(call, accesses),
                InstrKind::BlockCall {
                    block: Operand::Block { kind, number },
                    parameters,
                    ..
                } if target.is(*kind, *number) => {
                    let ar2 = match decoded.registers.before(i.offset) {
                        Some(RegisterState::Reachable(registers)) => registers.ar2,
                        _ => RegisterFact::Unknown,
                    };
                    let at = At {
                        di: accesses.di.clone(),
                        ar2,
                        own,
                    };
                    Some(self.unrolled_site(&at, parameters.as_deref(), &staging.at(index)))
                }
                _ => None,
            })
            .collect()
    }

    /// A CALL macro of the block, with its actuals as the STL shows them.
    fn macro_site(&self, call: &Call, accesses: &Accesses) -> Option<CallSite> {
        let target = self.callee.target;
        let instance = match &call.target {
            CallTarget::Block { kind, number } => target.is(*kind, *number).then_some(None)?,
            CallTarget::Instance { kind, number, db } => {
                target.is(*kind, *number).then(|| Some(format!("DB{db}")))?
            }
            CallTarget::Formal { kind, number, name } => target
                .is(*kind, *number)
                .then(|| Some(format!("#{name}")))?,
            CallTarget::Local(name) => {
                let name = name.trim_start_matches('#');
                multi_instances(target, self.interface)
                    .contains(&name)
                    .then(|| Some(format!("#{name}")))?
            }
        };
        let args = call
            .args
            .iter()
            .enumerate()
            .map(|(index, a)| CallArg {
                formal: a.formal.clone(),
                actual: a.actual.to_string(),
                member: accesses
                    .args
                    .iter()
                    .find(|(at, _)| *at == index)
                    .and_then(|(_, touched)| self.selection.member_comment(touched)),
            })
            .collect();
        Some(CallSite::new(instance, Some(args), ActualsFrom::Stl))
    }

    /// A `UC`/`CC` of the block: complete when the block has no
    /// parameters; with the parameter list the SCL compiler writes, each
    /// absolute actual read (`?` for a value staged in the caller's
    /// locals); its actuals unread otherwise.
    fn unrolled_site(
        &self,
        at: &At,
        list: Option<&[ParamDescriptor]>,
        staging: &StagedCall<'_>,
    ) -> CallSite {
        let runs = match self.callee.target.kind {
            BlockKind::Fb => runs_with(at),
            _ => None,
        };
        let formal = match &runs {
            Some(Instance::Formal(formal)) => Some(formal.clone()),
            _ => None,
        };
        let inputs = runs.as_ref().and_then(|runs| self.home(runs, at));
        let inputs = inputs.map(|home| staging.instance_inputs(self.callee.interface, &home));
        let instance = runs.and_then(|runs| self.instance(runs));
        let mut site = CallSite {
            instance_formal: formal,
            ..self.actuals(instance, list, staging)
        };
        if site.args.is_none()
            && let Some(inputs) = inputs.filter(|i| !i.is_empty())
        {
            site.args = Some(
                inputs
                    .into_iter()
                    .map(|i| self.input_arg(i, staging))
                    .collect(),
            );
        }
        site
    }

    /// Where the instance lies, for the stores before the call to find it
    /// by; none when the registers do not say.
    fn home(&self, runs: &Instance, at: &At) -> Option<Home> {
        match runs {
            Instance::Db(db) => Some(Home::Db { db: *db, base: 0 }),
            Instance::Inside { db, byte } => Some(Home::Db {
                db: *db,
                base: u16::try_from(*byte).ok()?,
            }),
            Instance::Own => {
                let RegisterFact::Known { bits, .. } = at.ar2 else {
                    return None;
                };
                let base = u16::try_from(bits / 8).ok()?;
                match multi_instances(self.callee.target, self.interface).as_slice() {
                    [only] => Some(Home::Member {
                        name: (*only).to_owned(),
                        base,
                    }),
                    _ => None,
                }
            }
            Instance::Formal(_) => None,
        }
    }

    /// An input the code before the call sets, as an actual.
    fn input_arg(&self, input: Input, staging: &StagedCall<'_>) -> CallArg {
        let member = input
            .at
            .and_then(|at| staging.accesses.get(at)?.operand.as_ref())
            .and_then(|touched| self.selection.member_comment(touched));
        CallArg {
            formal: input.formal,
            actual: input.actual,
            member,
        }
    }

    /// A `UC`/`CC` site's actuals: none when the block has no
    /// parameters, the ones of its parameter list, or unread.
    fn actuals(
        &self,
        instance: Option<String>,
        list: Option<&[ParamDescriptor]>,
        staging: &StagedCall<'_>,
    ) -> CallSite {
        let Some(interface) = self.callee.interface else {
            return CallSite::new(instance, None, ActualsFrom::Unrolled);
        };
        if !has_parameters(interface) {
            return CallSite::new(instance, Some(Vec::new()), ActualsFrom::Stl);
        }
        let formals = interface.call_formals();
        match list.and_then(|list| unfolded_actuals(list, &formals)) {
            Some(actuals) => {
                let staged = list
                    .map(|list| staging.read(self.interface, list, &formals))
                    .unwrap_or_default();
                let args = formals
                    .iter()
                    .zip(actuals)
                    .enumerate()
                    .map(|(index, (formal, actual))| {
                        let read = actual.is_none().then(|| staged.get(index)).flatten();
                        CallArg {
                            formal: formal.name.clone(),
                            actual: match (&actual, read.and_then(Option::as_ref)) {
                                (Some(a), _) => a.to_string(),
                                (None, Some(read)) => staging.shown(read),
                                (None, None) => "?".to_owned(),
                            },
                            member: read
                                .and_then(Option::as_ref)
                                .and_then(|r| r.at)
                                .and_then(|at| staging.accesses.get(at)?.operand.as_ref())
                                .and_then(|touched| self.selection.member_comment(touched)),
                        }
                    })
                    .collect();
                CallSite::new(instance, Some(args), ActualsFrom::Stl)
            }
            None => CallSite::new(instance, None, ActualsFrom::Unrolled),
        }
    }

    /// The instance an FB called by `UC`/`CC` runs with, by name.
    fn instance(&self, runs: Instance) -> Option<String> {
        match runs {
            Instance::Db(db) => Some(format!("DB{db}")),
            Instance::Inside { db, byte } => {
                let layout = self.selection.db_layout(db)?;
                let block = InstanceBlock {
                    kind: BlockKind::Fb,
                    number: self.callee.target.number,
                };
                let member = layout.instance_at(byte, block)?;
                Some(layout.display(&member.shown))
            }
            Instance::Own => match multi_instances(self.callee.target, self.interface).as_slice() {
                [only] => Some(format!("#{only}")),
                _ => None,
            },
            Instance::Formal(formal) => Some(format!("#{formal}")),
        }
    }
}

/// The caller's code around its calls, for the staging of their actuals.
struct Staging<'a> {
    decoded: &'a DecodedCode,
    starts: &'a [usize],
    accesses: &'a [Accesses],
}

impl<'a> Staging<'a> {
    fn at(&self, index: usize) -> StagedCall<'a> {
        StagedCall {
            decoded: self.decoded,
            starts: self.starts,
            accesses: self.accesses,
            index,
        }
    }
}

/// One `UC`/`CC` of the caller in its code.
struct StagedCall<'a> {
    decoded: &'a DecodedCode,
    starts: &'a [usize],
    accesses: &'a [Accesses],
    index: usize,
}

impl StagedCall<'_> {
    /// A staged actual as text: a bare DB or DI access (`DBX 0.5`) with the
    /// DB the listing has open, as the call line has no `OPN` around it;
    /// `?` when no `OPN` shows which DB it is.
    fn shown(&self, read: &Actual) -> String {
        let bare = read.at.is_some_and(|at| {
            matches!(
                self.decoded.instructions.get(at).map(|i| &i.kind),
                Some(InstrKind::Op {
                    operand: Some(
                        Operand::Cell {
                            area: Area::Db | Area::Di,
                            ..
                        } | Operand::Bit {
                            area: Area::Db | Area::Di,
                            ..
                        }
                    ),
                    ..
                })
            )
        });
        if !bare {
            return read.text.clone();
        }
        read.at
            .and_then(|at| self.accesses.get(at)?.operand)
            .map_or_else(|| "?".to_owned(), |t| t.address.operand().to_string())
    }

    /// The inputs of the FB the code stores into its instance before the
    /// call; none without the callee's interface.
    fn instance_inputs(&self, callee: Option<&Interface>, home: &Home) -> Vec<Input> {
        let Some(callee) = callee else {
            return Vec::new();
        };
        let flow = Flow {
            decoded: &self.decoded.instructions,
            starts: self.starts,
        };
        instance_inputs(&flow, self.accesses, self.index, callee, home)
    }

    /// The actuals the staging gives for the call's list.
    fn read(
        &self,
        caller: &Interface,
        list: &[ParamDescriptor],
        formals: &[sclbench_mc7::CallFormal],
    ) -> Vec<Option<Actual>> {
        actuals_at(
            &self.decoded.instructions,
            self.starts,
            self.index,
            caller,
            list,
            formals,
        )
    }
}

/// Where the instance of an FB called by `UC`/`CC` lies.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Instance {
    /// A whole DB: AR2 points at the start of the DB in DI.
    Db(u16),
    /// A multi-instance at `byte` of the DB in DI.
    Inside { db: u16, byte: usize },
    /// A static of the caller's own instance: AR2 moved from its entry
    /// value, DI never changed.
    Own,
    /// The whole DB the caller's BLOCK_DB formal passes: AR2 points at its
    /// start, the formal opened in DI (`OPN #dbp`, `CDB`).
    Formal(String),
}

/// The instance the registers at a `UC`/`CC` give, when they give one.
fn runs_with(at: &At) -> Option<Instance> {
    let RegisterFact::Known { base, bits } = at.ar2 else {
        return None;
    };
    if bits % 8 != 0 {
        return None;
    }
    let byte = usize::try_from(bits / 8).ok()?;
    match (base, &at.di) {
        (RegisterBase::Pointer(_), Some(Holds::Db(db))) if byte == 0 => Some(Instance::Db(*db)),
        (RegisterBase::Pointer(_), Some(Holds::Db(db))) => Some(Instance::Inside { db: *db, byte }),
        (RegisterBase::Pointer(_), Some(Holds::Formal(formal))) if byte == 0 => {
            Some(Instance::Formal(formal.clone()))
        }
        (RegisterBase::Entry(AddressRegister::Ar2), None) if at.own => Some(Instance::Own),
        _ => None,
    }
}

/// Whether a block declares parameters: inputs, outputs, in/outs or an
/// FC's result (a VOID function declares none).
fn has_parameters(interface: &Interface) -> bool {
    interface.declarations().iter().any(|d| {
        matches!(
            d.section,
            Section::In | Section::Out | Section::InOut | Section::Return
        )
    })
}

/// Whether no instruction may change the DI register: no `OPN` other
/// than of a DB, no `CDB`, no bytes the decoder does not read.
fn keeps_own_instance(instructions: &[Instr]) -> bool {
    !instructions.iter().any(|i| match &i.kind {
        InstrKind::Op {
            mnemonic: Mnemonic::Cdb,
            ..
        }
        | InstrKind::Unknown => true,
        InstrKind::Op {
            mnemonic: Mnemonic::Opn,
            operand,
        } => !matches!(
            operand,
            Some(
                Operand::Block {
                    kind: BlockKind::Db,
                    ..
                } | Operand::MemoryIndirect {
                    target: IndirectTarget::Block(BlockKind::Db),
                    ..
                } | Operand::Symbol(_)
                    | Operand::Composite { .. }
            )
        ),
        _ => false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_registers_at_a_block_call_give_its_instance() {
        let pointer = |bits| RegisterFact::Known {
            base: RegisterBase::Pointer(Some(Area::Db)),
            bits,
        };
        let entry = |bits| RegisterFact::Known {
            base: RegisterBase::Entry(AddressRegister::Ar2),
            bits,
        };
        let at = |di: Option<u16>, ar2, own| At {
            di: di.map(Holds::Db),
            ar2,
            own,
        };
        let formal = |bits| At {
            di: Some(Holds::Formal("dbp".into())),
            ar2: pointer(bits),
            own: false,
        };
        // (registers, instance): LAR2 P#DBX 0.0 after OPN DI 15; P#DBX 6.0;
        // +AR2 P#6.0 in a caller that keeps its DI; one that does not;
        // AR2 unknown; a bit address; OPN #dbp, CDB, LAR2 P#DBX 0.0; and
        // P#DBX 6.0, a place in a DB no listing names
        let cases = [
            (formal(0), Some(Instance::Formal("dbp".into()))),
            (formal(48), None),
            (at(Some(15), pointer(0), false), Some(Instance::Db(15))),
            (
                at(Some(15), pointer(48), false),
                Some(Instance::Inside { db: 15, byte: 6 }),
            ),
            (at(None, entry(48), true), Some(Instance::Own)),
            (at(None, entry(48), false), None),
            (at(Some(15), RegisterFact::Unknown, false), None),
            (at(Some(15), pointer(3), false), None),
            (at(None, pointer(0), true), None),
        ];
        for (at, want) in cases {
            assert_eq!(runs_with(&at), want, "{at:?}");
        }
    }

    #[test]
    fn only_an_open_db_keeps_the_own_instance() {
        let op = |mnemonic, operand| Instr {
            offset: 0,
            bytes: Vec::new(),
            label: None,
            kind: InstrKind::Op { mnemonic, operand },
        };
        let block = |kind, number| Some(Operand::Block { kind, number });
        let cases = [
            (op(Mnemonic::Opn, block(BlockKind::Db, 15)), true),
            (op(Mnemonic::Opn, block(BlockKind::Di, 15)), false),
            (op(Mnemonic::Opn, Some(Operand::Symbol("dbp".into()))), true),
            (
                op(
                    Mnemonic::Opn,
                    Some(Operand::MemoryIndirect {
                        target: IndirectTarget::Block(BlockKind::Db),
                        via: Box::new(Operand::Cell {
                            area: Area::L,
                            width: sclbench_mc7::Width::Word,
                            offset: 4,
                        }),
                    }),
                ),
                true,
            ),
            (
                op(
                    Mnemonic::Opn,
                    Some(Operand::InRegister {
                        kind: BlockKind::Di,
                        inner: Box::new(Operand::Symbol("dbp".into())),
                    }),
                ),
                false,
            ),
            (op(Mnemonic::Cdb, None), false),
            (
                Instr {
                    kind: InstrKind::Unknown,
                    ..op(Mnemonic::Cdb, None)
                },
                false,
            ),
        ];
        for (instr, want) in cases {
            assert_eq!(
                keeps_own_instance(std::slice::from_ref(&instr)),
                want,
                "{:?}",
                instr.kind
            );
        }
    }
}
