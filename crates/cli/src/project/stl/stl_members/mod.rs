//! Which DB address each STL instruction touches, for the listing to
//! comment with the member there (`L DB15.DBW 6  // DB15.speed`). A pass
//! over the typed instructions: an access qualified with its DB, or a bare
//! one after an `OPN DB n` (`OPN DI n`) that still holds.

use sclbench_mc7::{
    Area, CallForm, DataType, DbAddress, IndirectTarget, Instr, InstrKind, Mnemonic, Operand, Width,
};

mod reaches;
pub(in crate::project) use reaches::{
    CallSite, Callee, Code, DbReach, DbRegister, Entry, InDb, db_reaches,
};

/// An absolute DB address an instruction or an actual reads or writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::project) struct Touched {
    pub address: DbAddress,
    /// The line already shows the member when the DB has a symbol
    /// (`"DB_X".s.w`, `sclbench_mc7::Operand::DbPath`).
    pub shown_when_symbolic: bool,
}

/// What one instruction touches: its operand, and each actual of a CALL
/// by the argument's index; for a `UC`/`CC`, the DB the DI register
/// holds at the call, the instance of an FB called so.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(in crate::project) struct Accesses {
    pub operand: Option<Touched>,
    pub args: Vec<(usize, Touched)>,
    pub di: Option<Holds>,
    /// A DB access whose byte is computed (`= DBX [AR1,P#0.0]`): the DB
    /// it is made in, as far as the registers show it.
    pub reach: Option<Reach>,
}

/// The DB a computed-address access (`DBX [AR1,P#0.0]`, `DIW [AR1,P#2.0]`)
/// is made in: the one the DB (DI) register holds there, or none known
/// (opened in a caller or before a network start, a formal, `OPN DB [LW 4]`).
/// The byte is not tracked: the register may hold any.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::project) enum Reach {
    Db(u16),
    Unknown,
}

/// What the DB or DI register holds, as far as the listing shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::project) enum Holds {
    /// `OPN DB 15`, `OPN DI 15`.
    Db(u16),
    /// `OPN #dbp`: the DB the caller passes for a BLOCK_DB formal.
    Formal(String),
}

impl Holds {
    fn number(&self) -> Option<u16> {
        match self {
            Holds::Db(number) => Some(*number),
            Holds::Formal(_) => None,
        }
    }
}

/// The DB and DI registers as far as the listing shows them.
#[derive(Debug, Clone, Default)]
struct Open {
    db: Option<Holds>,
    di: Option<Holds>,
}

/// One entry per instruction. A bare access is read through the `OPN`
/// before it only when nothing between them may have changed the register:
/// the register is forgotten at a network start (`starts`, byte offsets),
/// at a jump label and after an `OPN` of a block the listing does not
/// name. A call of any kind keeps them: the callee's own `OPN` is undone
/// when it returns (the registers are saved with the block stack). Evidence:
/// STEP 7's S7-SCL compiler, which writes `OPN DB n` once and reads the DB's
/// members bare after the calls that follow (synthetic holdout B, OB1:
/// `A DB16.DBX 48.0`, `UC FC ..`, `A DBX 48.1`), and the same for DI
/// (`LAR2 P#DBX 0.0; UC FB ..; A DIX 32.4` of the instance opened before).
/// A DI access with no `OPN DI n` before
/// it is the FB's own instance, which the decoder names already.
pub(in crate::project) fn db_accesses(instructions: &[Instr], starts: &[usize]) -> Vec<Accesses> {
    let mut open = Open::default();
    let mut found = Vec::with_capacity(instructions.len());
    for instr in instructions {
        if instr.label.is_some() || starts.binary_search(&instr.offset).is_ok() {
            open = Open::default();
        }
        let accesses = match &instr.kind {
            InstrKind::Op { mnemonic, operand } => {
                let touched = operand.as_ref().and_then(|operand| touched(operand, &open));
                let reach = operand.as_ref().and_then(|operand| reach(operand, &open));
                open = open.after(*mnemonic, operand.as_ref());
                Accesses {
                    operand: touched,
                    reach,
                    ..Accesses::default()
                }
            }
            InstrKind::Call(call) => {
                // the registers come back as they were when the callee ends
                // (see `db_accesses`): `open` stays
                // only a parameter list prints one line per actual
                let listed = call.form == CallForm::Parameters;
                let args = call.args.iter().enumerate().filter_map(|(index, arg)| {
                    let touched = qualified(&arg.actual).filter(|_| listed)?;
                    Some((index, touched))
                });
                Accesses {
                    args: args.collect(),
                    ..Accesses::default()
                }
            }
            InstrKind::BlockCall { .. } => Accesses {
                di: open.di.clone(),
                ..Accesses::default()
            },
            InstrKind::Unknown => {
                open = Open::default();
                Accesses::default()
            }
        };
        found.push(accesses);
    }
    found
}

impl Open {
    /// The registers after an operation on `operand`.
    fn after(self, mnemonic: Mnemonic, operand: Option<&Operand>) -> Open {
        use sclbench_mc7::BlockKind;
        match (mnemonic, operand) {
            (Mnemonic::Opn, Some(Operand::Block { kind, number })) => match kind {
                BlockKind::Db => Open {
                    db: Some(Holds::Db(*number)),
                    ..self
                },
                BlockKind::Di => Open {
                    di: Some(Holds::Db(*number)),
                    ..self
                },
                _ => Open::default(),
            },
            // `OPN #dbp`, `OPN DI #dbp`: only a BLOCK_DB formal opens so
            (Mnemonic::Opn, Some(Operand::Symbol(formal))) => Open {
                db: Some(Holds::Formal(formal.clone())),
                ..self
            },
            (Mnemonic::Opn, Some(Operand::Composite { root, suffix })) => Open {
                db: Some(Holds::Formal(format!("{root}{suffix}"))),
                ..self
            },
            (Mnemonic::Opn, Some(Operand::InRegister { kind, inner })) => {
                match (kind, inner.as_ref()) {
                    (BlockKind::Di, Operand::Symbol(formal)) => Open {
                        di: Some(Holds::Formal(formal.clone())),
                        ..self
                    },
                    (BlockKind::Di, Operand::Composite { root, suffix }) => Open {
                        di: Some(Holds::Formal(format!("{root}{suffix}"))),
                        ..self
                    },
                    (BlockKind::Di, _) => Open { di: None, ..self },
                    (BlockKind::Db, _) => Open { db: None, ..self },
                    _ => Open::default(),
                }
            }
            // `OPN DB [LW 4]` / `OPN DI [LW 4]`: clears only the register it opens
            (
                Mnemonic::Opn,
                Some(Operand::MemoryIndirect {
                    target: IndirectTarget::Block(kind),
                    ..
                }),
            ) => match kind {
                BlockKind::Db => Open { db: None, ..self },
                BlockKind::Di => Open { di: None, ..self },
                _ => Open::default(),
            },
            // any other `OPN`: a block the listing does not name
            (Mnemonic::Opn, _) => Open::default(),
            (Mnemonic::Cdb, _) => Open {
                db: self.di,
                di: self.db,
            },
            // the access line of a fused `OPN DB n` leaves DB n open
            (_, Some(operand)) => match qualified(operand) {
                Some(touched) => Open {
                    db: Some(Holds::Db(touched.address.db)),
                    ..self
                },
                None => self,
            },
            (_, None) => self,
        }
    }
}

/// The DB a computed-address DB or DI access (register-indirect or
/// memory-indirect) is made in; `Reach::Unknown` when the DB register
/// holds no known number (a network start, an indirect `OPN`). A DI access
/// with no `OPN DI` before it is the FB's own instance (S7-SCL indexes an
/// array of the instance so), which the instance counts see (`AR2`) or not
/// (`AR1`: other code's business here): not a global DB, so `None`.
fn reach(operand: &Operand, open: &Open) -> Option<Reach> {
    let area = match operand {
        Operand::RegisterIndirect { area, .. } => (*area)?,
        Operand::MemoryIndirect {
            target: IndirectTarget::Area(area, _),
            ..
        } => *area,
        _ => return None,
    };
    let holds = match area {
        Area::Db => open.db.as_ref(),
        Area::Di => Some(open.di.as_ref()?),
        _ => return None,
    };
    Some(
        holds
            .and_then(Holds::number)
            .map_or(Reach::Unknown, Reach::Db),
    )
}

/// The DB address of `operand`, bare ones through the open registers.
fn touched(operand: &Operand, open: &Open) -> Option<Touched> {
    if let Some(touched) = qualified(operand) {
        return Some(touched);
    }
    let (db, cell) = match (direct(operand, Area::Db), direct(operand, Area::Di)) {
        (Some(cell), _) => (open.db.as_ref()?.number()?, cell),
        (_, Some(cell)) => (open.di.as_ref()?.number()?, cell),
        _ => return None,
    };
    Some(Touched {
        address: cell.of(db),
        shown_when_symbolic: false,
    })
}

/// An access that names its DB: `DB15.DBW 6`, or one the decoder named
/// by its path.
fn qualified(operand: &Operand) -> Option<Touched> {
    match operand {
        Operand::Qualified { db, inner } => Some(Touched {
            address: direct(inner, Area::Db)?.of(*db),
            shown_when_symbolic: false,
        }),
        Operand::DbPath { address, .. } => Some(Touched {
            address: *address,
            shown_when_symbolic: true,
        }),
        Operand::Any {
            pointer,
            ty,
            count: 1,
        } => any_element(pointer, *ty),
        _ => None,
    }
}

/// The one element an ANY actual points at in a DB (`P#DB15.DBX 4.0 BYTE
/// 1`), read as a load of its type would; longer ones span members.
fn any_element(pointer: &Operand, ty: DataType) -> Option<Touched> {
    let Operand::PointerTo(inner) = pointer else {
        return None;
    };
    let Operand::Qualified { db, inner } = inner.as_ref() else {
        return None;
    };
    let cell = direct(inner, Area::Db)?;
    let width = match ty {
        DataType::Bool => Width::Bit,
        ty if cell.bit == 0 => ty.load_width()?,
        _ => return None,
    };
    Some(Touched {
        address: Cell { width, ..cell }.of(*db),
        shown_when_symbolic: false,
    })
}

/// A direct access to `area` without its DB.
#[derive(Debug, Clone, Copy)]
struct Cell {
    width: Width,
    byte: u16,
    bit: u8,
}

impl Cell {
    fn of(self, db: u16) -> DbAddress {
        DbAddress {
            db,
            width: self.width,
            byte: self.byte,
            bit: self.bit,
        }
    }
}

fn direct(operand: &Operand, area: Area) -> Option<Cell> {
    match *operand {
        Operand::Bit { area: a, byte, bit } if a == area => Some(Cell {
            width: Width::Bit,
            byte,
            bit,
        }),
        Operand::Cell {
            area: a,
            width,
            offset,
        } if a == area => Some(Cell {
            width,
            byte: offset,
            bit: 0,
        }),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sclbench_mc7::{AddressRegister, Argument, BlockKind, Call, CallTarget};

    pub(in crate::project) fn op(
        offset: usize,
        mnemonic: Mnemonic,
        operand: Option<Operand>,
    ) -> Instr {
        Instr {
            offset,
            bytes: Vec::new(),
            label: None,
            kind: InstrKind::Op { mnemonic, operand },
        }
    }

    pub(in crate::project) fn open(kind: BlockKind, number: u16) -> Option<Operand> {
        Some(Operand::Block { kind, number })
    }

    pub(in crate::project) fn cell(area: Area, width: Width, offset: u16) -> Operand {
        Operand::Cell {
            area,
            width,
            offset,
        }
    }

    pub(in crate::project) fn word(area: Area, offset: u16) -> Option<Operand> {
        Some(cell(area, Width::Word, offset))
    }

    pub(in crate::project) fn call(offset: usize, actual: Operand) -> Instr {
        let call = Call {
            target: CallTarget::Block {
                kind: BlockKind::Fc,
                number: 7,
            },
            args: vec![
                Argument {
                    formal: "IN0".into(),
                    actual: Operand::Bit {
                        area: Area::M,
                        byte: 12,
                        bit: 0,
                    },
                },
                Argument {
                    formal: "IN1".into(),
                    actual,
                },
            ],
            form: CallForm::Parameters,
        };
        Instr {
            offset,
            bytes: Vec::new(),
            label: None,
            kind: InstrKind::Call(call),
        }
    }

    /// The DB and byte each instruction is read at, `None` where not.
    fn read(instructions: &[Instr], starts: &[usize]) -> Vec<Option<(u16, u16)>> {
        db_accesses(instructions, starts)
            .iter()
            .map(|a| a.operand.map(|t| (t.address.db, t.address.byte)))
            .collect()
    }

    #[test]
    fn a_bare_access_is_read_through_the_open_before_it() {
        use Mnemonic::{Cdb, L, Opn, T};
        let qualified = Operand::Qualified {
            db: 20,
            inner: Box::new(cell(Area::Db, Width::Word, 2)),
        };
        let mut labelled = op(14, L, word(Area::Db, 8));
        labelled.label = Some("M001".into());
        let instructions = [
            op(0, Opn, open(BlockKind::Db, 15)),
            op(2, L, word(Area::Db, 6)),
            op(4, T, word(Area::Di, 4)), // no OPN DI: the FB's own instance
            op(6, Opn, open(BlockKind::Di, 16)),
            op(8, T, word(Area::Di, 4)),
            op(10, Cdb, None),
            op(12, L, word(Area::Db, 4)), // DB 16 after the swap
            labelled,
            op(16, L, Some(qualified)),
            op(18, L, word(Area::Db, 10)), // DB 20 stays open
            op(20, L, word(Area::Db, 12)), // a new network
        ];
        let want = [
            None,
            Some((15, 6)),
            None,
            None,
            Some((16, 4)),
            None,
            Some((16, 4)),
            None,
            Some((20, 2)),
            Some((20, 10)),
            None,
        ];
        assert_eq!(read(&instructions, &[0, 20]), want);
    }

    #[test]
    fn an_unnamed_open_forgets_the_registers_a_call_keeps_them() {
        use Mnemonic::{L, Opn};
        let indirect = Operand::MemoryIndirect {
            target: sclbench_mc7::IndirectTarget::Block(BlockKind::Db),
            via: Box::new(cell(Area::L, Width::Word, 0)),
        };
        let qualified = Operand::Qualified {
            db: 15,
            inner: Box::new(Operand::Bit {
                area: Area::Db,
                byte: 2,
                bit: 3,
            }),
        };
        let instructions = [
            op(0, Opn, open(BlockKind::Db, 15)),
            call(2, qualified.clone()),
            op(4, L, word(Area::Db, 6)),
            op(6, Opn, open(BlockKind::Db, 15)),
            op(8, Opn, Some(indirect)),
            op(10, L, word(Area::Db, 6)),
        ];
        let want = [None, None, Some((15, 6)), None, None, None];
        assert_eq!(read(&instructions, &[]), want);
        let accesses = db_accesses(&instructions, &[]);
        let address = DbAddress {
            db: 15,
            width: Width::Bit,
            byte: 2,
            bit: 3,
        };
        let touched = Touched {
            address,
            shown_when_symbolic: false,
        };
        assert_eq!(accesses[1].args, [(1, touched)]);
    }

    #[test]
    fn a_block_call_knows_the_instance_in_di() {
        use Mnemonic::Opn;
        let uc = |offset| Instr {
            offset,
            bytes: Vec::new(),
            label: None,
            kind: InstrKind::BlockCall {
                conditional: false,
                block: Operand::Block {
                    kind: BlockKind::Fb,
                    number: 10,
                },
                parameters: None,
            },
        };
        let instructions = [
            uc(0), // the caller's own instance: no OPN DI before
            op(2, Opn, open(BlockKind::Di, 15)),
            uc(4),
            uc(6), // the callee's own OPN DI is undone at its end
        ];
        let di: Vec<_> = db_accesses(&instructions, &[])
            .iter()
            .map(|a| a.di.clone())
            .collect();
        assert_eq!(di, [None, None, Some(Holds::Db(15)), Some(Holds::Db(15))]);
    }

    /// `OPN #dbp`, `CDB`: the call runs with the DB the formal passes;
    /// an access through it names no DB.
    #[test]
    fn a_formal_opened_and_swapped_is_the_call_s_di() {
        use Mnemonic::{Cdb, L, Opn};
        let uc = |offset| Instr {
            offset,
            bytes: Vec::new(),
            label: None,
            kind: InstrKind::BlockCall {
                conditional: false,
                block: Operand::Block {
                    kind: BlockKind::Fb,
                    number: 10,
                },
                parameters: None,
            },
        };
        let instructions = [
            op(0, Opn, Some(Operand::Symbol("dbp".into()))),
            op(2, Cdb, None),
            op(4, L, Some(cell(Area::Di, Width::Word, 0))),
            uc(6),
        ];
        let got = db_accesses(&instructions, &[]);
        assert_eq!(got[2].operand, None);
        assert_eq!(got[3].di, Some(Holds::Formal("dbp".into())));
    }

    /// After `OPN #formal` a bare DB access names no db member and an
    /// indirect DB access reaches an unknown DB, as after `OPN DB [LW 4]`.
    #[test]
    fn a_formal_open_names_no_more_than_an_indirect_open() {
        use Mnemonic::{Assign, L, Opn};
        let indirect = |area| {
            Some(Operand::RegisterIndirect {
                area,
                width: Width::Bit,
                register: AddressRegister::Ar1,
                byte: 0,
                bit: 0,
            })
        };
        let opens = [
            Operand::Symbol("dbp".into()),
            Operand::MemoryIndirect {
                target: IndirectTarget::Block(BlockKind::Db),
                via: Box::new(Operand::Cell {
                    area: Area::L,
                    width: Width::Word,
                    offset: 4,
                }),
            },
        ];
        for open in opens {
            let instructions = [
                op(0, Opn, Some(open)),
                op(2, L, word(Area::Db, 6)),
                op(4, Assign, indirect(Some(Area::Db))),
            ];
            let got = db_accesses(&instructions, &[]);
            assert_eq!(got[0].operand, None);
            assert_eq!(got[1].operand, None);
            assert_eq!(got[2].reach, Some(Reach::Unknown));
        }
    }

    #[test]
    fn an_any_of_one_element_touches_it() {
        let any = |ty, count, bit| Operand::Any {
            pointer: Box::new(Operand::PointerTo(Box::new(Operand::Qualified {
                db: 15,
                inner: Box::new(Operand::Bit {
                    area: Area::Db,
                    byte: 4,
                    bit,
                }),
            }))),
            ty,
            count,
        };
        let cases = [
            (any(DataType::Byte, 1, 0), Some((Width::Byte, 0))),
            (any(DataType::Int, 1, 0), Some((Width::Word, 0))),
            (any(DataType::Bool, 1, 3), Some((Width::Bit, 3))),
            (any(DataType::Byte, 4, 0), None),
            (any(DataType::Byte, 1, 3), None),
        ];
        for (actual, want) in cases {
            let instructions = [call(0, actual.clone())];
            let accesses = db_accesses(&instructions, &[]);
            let got = accesses[0]
                .args
                .iter()
                .find(|(index, _)| *index == 1)
                .map(|(_, t)| (t.address.width, t.address.bit));
            assert_eq!(got, want, "{actual}");
            if let Some((_, touched)) = accesses[0].args.iter().find(|(i, _)| *i == 1) {
                assert_eq!((touched.address.db, touched.address.byte), (15, 4));
            }
        }
    }

    fn indirect(area: Option<Area>, register: AddressRegister) -> Option<Operand> {
        Some(Operand::RegisterIndirect {
            area,
            width: Width::Bit,
            register,
            byte: 0,
            bit: 0,
        })
    }

    /// `OPN DB 2; = DBX [AR1,P#0.0]` reaches DB 2 at a byte not known; a
    /// network start or a DB the listing does not name makes it unknown; a
    /// DI access with no `OPN DI` is the FB's own instance (none); `MemoryIndirect` (`DBW [MD 4]`) reaches the open
    /// DB too; `OPN DB [LW 4]` clears only DB and leaves DI open.
    #[test]
    fn a_computed_address_reaches_the_open_db() {
        use Mnemonic::{Assign, L, Opn};
        let db = Some(Area::Db);
        let mem_indirect = |target| {
            Some(Operand::MemoryIndirect {
                target,
                via: Box::new(Operand::Cell {
                    area: Area::L,
                    width: Width::Word,
                    offset: 4,
                }),
            })
        };
        let instructions = [
            op(0, Opn, open(BlockKind::Db, 2)),
            op(2, Assign, indirect(db, AddressRegister::Ar1)),
            op(4, Assign, indirect(Some(Area::Di), AddressRegister::Ar1)),
            op(6, Opn, open(BlockKind::Di, 9)),
            op(8, Assign, indirect(Some(Area::Di), AddressRegister::Ar1)),
            op(
                10,
                L,
                mem_indirect(IndirectTarget::Area(Area::Db, Width::Word)),
            ),
            op(12, Opn, mem_indirect(IndirectTarget::Block(BlockKind::Db))),
            op(14, Assign, indirect(Some(Area::Di), AddressRegister::Ar1)),
            op(
                16,
                L,
                mem_indirect(IndirectTarget::Area(Area::Db, Width::Word)),
            ),
            op(18, Assign, indirect(Some(Area::L), AddressRegister::Ar1)),
            op(20, Assign, indirect(None, AddressRegister::Ar1)),
            op(30, Assign, indirect(db, AddressRegister::Ar1)),
            op(32, Assign, word(Area::Db, 4)),
        ];
        let got = db_accesses(&instructions, &[30])
            .iter()
            .map(|a| a.reach)
            .collect::<Vec<_>>();
        let want = [
            None,
            Some(Reach::Db(2)),
            None,
            None,
            Some(Reach::Db(9)),
            Some(Reach::Db(2)),
            None,
            Some(Reach::Db(9)),
            Some(Reach::Unknown),
            None,
            None,
            Some(Reach::Unknown),
            None,
        ];
        assert_eq!(got, want);
    }
}
