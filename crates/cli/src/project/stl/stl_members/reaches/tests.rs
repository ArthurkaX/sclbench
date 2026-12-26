use super::super::tests::{call, op, open, word};
use super::*;
use sclbench_mc7::{AddressRegister, Argument, CallForm, ParameterRef, ParameterSection};

/// A place reached as the tables write it: DB, bits, text.
type Reached = (InDb, Option<(usize, usize)>, String);

fn entry_of(instance: bool, block_dbs: &BTreeSet<String>) -> Entry<'_> {
    Entry {
        instance,
        block_dbs,
    }
}

/// The DB, bits and text of each place `instructions` reach a DB at, in
/// an FC without BLOCK_DB formals.
fn reaches(instructions: &[Instr]) -> Vec<Reached> {
    reaches_in(instructions, &entry_of(false, &BTreeSet::new()))
}

fn reaches_in(instructions: &[Instr], entry: &Entry<'_>) -> Vec<Reached> {
    let reach = |r: DbReach| (r.db, r.bits.map(|b| (b.start, b.end)), r.shown);
    let code = db_reaches(instructions, entry);
    code.reaches.into_iter().map(reach).collect()
}

fn bits(db: InDb, bits: (usize, usize), shown: &str) -> Reached {
    (db, Some(bits), shown.to_owned())
}

fn not_known(db: InDb, shown: &str) -> Reached {
    (db, None, shown.to_owned())
}

const DB: InDb = InDb::AtEntry(DbRegister::Db);
const DI: InDb = InDb::AtEntry(DbRegister::Di);

fn labelled(mut instr: Instr, label: &str) -> Instr {
    instr.label = Some(label.into());
    instr
}

fn targeted(mut instr: Instr, target: CallTarget) -> Instr {
    if let InstrKind::Call(call) = &mut instr.kind {
        call.target = target;
    }
    instr
}

fn jump(offset: usize, mnemonic: Mnemonic, label: &str) -> Instr {
    op(
        offset,
        mnemonic,
        Some(Operand::Jump(Jump::Label(label.into()))),
    )
}

fn qualified_bit(db: u16, byte: u16, bit: u8) -> Operand {
    Operand::Qualified {
        db,
        inner: Box::new(Operand::Bit {
            area: Area::Db,
            byte,
            bit,
        }),
    }
}

/// An OB calling `FB 203, DB 220` with outputs of the DB as actuals and
/// reading another with a bare `L DBW` (holdout D's OB1, anonymous): the
/// call through the instance DB is no reach, the actuals and the word
/// are, at their bits; the frame leaves the instance open in DB, and in DI
/// the one there before or an actual's DB.
#[test]
fn a_copy_reaches_the_bits_it_names() {
    use Mnemonic::{A, L, Opn};
    let instance = targeted(
        call(4, qualified_bit(220, 2, 0)),
        CallTarget::Instance {
            kind: BlockKind::Fb,
            number: 203,
            db: 220,
        },
    );
    let instructions = [
        op(0, A, Some(qualified_bit(220, 2, 1))),
        op(2, Opn, open(BlockKind::Db, 220)),
        instance,
        op(6, L, word(Area::Db, 4)), // a new network: DB 220 still open
        // no OPN DI: the OB's entry's, or the actual's DB the frame's
        // copy-back may have left there
        op(8, L, word(Area::Di, 4)),
    ];
    let want = [
        bits(InDb::Number(220), (17, 18), "DB220.DBX 2.1"),
        bits(InDb::Number(220), (16, 17), "DB220.DBX 2.0"),
        bits(InDb::Number(220), (32, 48), "DB220.DBW 4"),
        bits(InDb::Number(220), (32, 48), "DB220.DBW 4"),
        bits(DI, (32, 48), "DIW 4"),
    ];
    assert_eq!(reaches(&instructions), want);
}

/// What the code does not show is kept, the DB when it does: an address
/// a register points at, an area-crossing pointer, a pointer to a DB
/// variable, a DB passed whole, an instruction not decoded; an ANY of ten
/// bytes spans them; a label no jump names keeps the DB open before it.
#[test]
fn what_the_code_does_not_show_is_kept_not_known() {
    use Mnemonic::{L, Opn};
    let indirect = |area| Operand::RegisterIndirect {
        area,
        width: Width::Word,
        register: AddressRegister::Ar1,
        byte: 0,
        bit: 0,
    };
    let to = |db| {
        Operand::PointerTo(Box::new(Operand::Qualified {
            db,
            inner: Box::new(Operand::Bit {
                area: Area::Db,
                byte: 4,
                bit: 0,
            }),
        }))
    };
    let any = Operand::Any {
        pointer: Box::new(to(15)),
        ty: DataType::Byte,
        count: 10,
    };
    let unknown = Instr {
        offset: 12,
        bytes: Vec::new(),
        label: None,
        kind: InstrKind::Unknown,
    };
    let instructions = [
        op(0, Opn, open(BlockKind::Db, 15)),
        op(2, L, Some(indirect(Some(Area::Db)))),
        op(4, L, Some(indirect(None))),
        call(6, to(16)),
        call(
            8,
            Operand::Block {
                kind: BlockKind::Db,
                number: 17,
            },
        ),
        call(9, any),
        labelled(op(10, L, word(Area::Db, 8)), "M001"),
    ];
    let want = [
        not_known(InDb::Number(15), "DBW [AR1,P#0.0]"),
        not_known(InDb::NotKnown, "W [AR1,P#0.0]"),
        not_known(InDb::Number(16), "P#DB16.DBX 4.0"),
        not_known(InDb::Number(17), "DB 17"),
        bits(InDb::Number(15), (32, 112), "P#DB15.DBX 4.0 BYTE 10"),
        bits(InDb::Number(15), (64, 80), "DB15.DBW 8"),
    ];
    assert_eq!(reaches(&instructions), want);
    let want = [not_known(InDb::NotKnown, "an instruction not decoded")];
    assert_eq!(reaches(&[unknown]), want);
}

/// A bare access with no `OPN` before it reads the DB the block was
/// entered with (an STL FC its caller opened a DB for), in DI too, for an
/// FB what `UC FB 5` after `OPN DI 220` enters it with; one after `OPN` of a BLOCK_DB
/// formal reads what a caller passes (`OPN #dbp` of an FC, `OPN DB
/// [#dbp]` of an FB); `OPN DB [LW 4]` opens a DB the code does not show.
#[test]
fn a_bare_access_reads_the_db_its_caller_left_open_or_passed() {
    use Mnemonic::{L, Opn};
    let formal = |name: &str| Some(Operand::Symbol(name.to_owned()));
    let through = |kind, via: Operand| {
        Some(Operand::MemoryIndirect {
            target: IndirectTarget::Block(kind),
            via: Box::new(via),
        })
    };
    let lw4 = Operand::Cell {
        area: Area::L,
        width: Width::Word,
        offset: 4,
    };
    let slot = Some(Operand::Parameter(ParameterRef::FcSlot {
        slot: 1,
        section: ParameterSection::Io,
    }));
    let block_dbs = BTreeSet::from(["dbp".to_owned()]);
    let instructions = [
        op(0, L, word(Area::Db, 18)),
        op(2, L, word(Area::Di, 2)),
        op(4, Opn, formal("dbp")),
        op(6, L, word(Area::Db, 2)),
        op(
            8,
            Opn,
            through(BlockKind::Db, Operand::Symbol("dbp".into())),
        ),
        op(10, L, word(Area::Db, 4)),
        op(12, Opn, through(BlockKind::Db, lw4)),
        op(14, L, word(Area::Db, 6)),
        op(16, Opn, slot),
        op(18, L, word(Area::Db, 8)),
    ];
    let formal = InDb::Formal("dbp".into());
    let fc = [
        bits(DB, (144, 160), "DBW 18"),
        bits(DI, (16, 32), "DIW 2"),
        bits(formal.clone(), (16, 32), "DBW 2"),
        bits(formal.clone(), (32, 48), "DBW 4"),
        bits(InDb::NotKnown, (48, 64), "DBW 6"),
        bits(InDb::Formal("IO1".into()), (64, 80), "DBW 8"),
    ];
    assert_eq!(reaches_in(&instructions, &entry_of(false, &block_dbs)), fc);
    // an FB's absolute DIW reads what came in as an FC's does
    assert_eq!(reaches_in(&instructions, &entry_of(true, &block_dbs)), fc);
    // a word cell no BLOCK_DB formal: a number the code computes
    let none = BTreeSet::new();
    let fb = reaches_in(&instructions, &entry_of(true, &none));
    assert_eq!(fb[2].0, formal);
    assert_eq!(fb[3].0, InDb::NotKnown);
}

/// The DBs each call enters its callee with: a bare `UC` the open ones;
/// an FC's frame the open DB and the DBs of its actuals, which it leaves
/// open; an FB's the caller's DI in DB and its instance in DI, leaving the
/// instance open in DB; a multi-instance's the caller's own instance in
/// both. A BLOCK_DB actual and a formal passed on are passed; an indirect
/// call enters a block the code does not show; at a label the open DB is
/// the one there before or at the jump to it.
#[test]
fn calls_enter_the_callee_with_the_dbs_their_frames_leave_open() {
    use Mnemonic::Opn;
    let uc = |offset, block| Instr {
        offset,
        bytes: Vec::new(),
        label: None,
        kind: InstrKind::BlockCall {
            conditional: false,
            block,
            parameters: None,
        },
    };
    let fc5 = Operand::Block {
        kind: BlockKind::Fc,
        number: 5,
    };
    let mw2 = Operand::MemoryIndirect {
        target: IndirectTarget::Block(BlockKind::Fc),
        via: Box::new(Operand::Cell {
            area: Area::M,
            width: Width::Word,
            offset: 2,
        }),
    };
    let passing = Instr {
        offset: 14,
        bytes: Vec::new(),
        label: None,
        kind: InstrKind::Call(Call {
            target: CallTarget::Block {
                kind: BlockKind::Fc,
                number: 9,
            },
            args: vec![
                Argument {
                    formal: "a".into(),
                    actual: Operand::Block {
                        kind: BlockKind::Db,
                        number: 40,
                    },
                },
                Argument {
                    formal: "b".into(),
                    actual: Operand::Symbol("dbp".into()),
                },
            ],
            form: CallForm::Parameters,
        }),
    };
    let instance = CallTarget::Instance {
        kind: BlockKind::Fb,
        number: 3,
        db: 9,
    };
    let instructions = [
        op(0, Opn, open(BlockKind::Db, 220)),
        uc(2, fc5.clone()),
        jump(3, Mnemonic::Jc, "M1"),
        call(4, qualified_bit(30, 0, 0)),
        targeted(
            call(6, Operand::Const(sclbench_mc7::Constant::Int(1))),
            instance,
        ),
        targeted(
            call(8, Operand::Const(sclbench_mc7::Constant::Int(1))),
            CallTarget::Local("inner".into()),
        ),
        uc(10, mw2),
        labelled(uc(12, fc5), "M1"),
        passing,
    ];
    let block_dbs = BTreeSet::from(["dbp".to_owned()]);
    let code = db_reaches(&instructions, &entry_of(true, &block_dbs));
    let set = |dbs: &[InDb]| dbs.iter().cloned().collect::<BTreeSet<_>>();
    let n = InDb::Number;
    let fc = |name: &str| Callee::Block(name.to_owned());
    let want = [
        (fc("FC5"), set(&[n(220)]), set(&[DI]), set(&[])),
        (fc("FC7"), set(&[n(30), n(220)]), set(&[DI]), set(&[])),
        (fc("FB3"), set(&[DI]), set(&[n(9)]), set(&[])),
        (Callee::Multi, set(&[DI]), set(&[DI]), set(&[])),
        (Callee::Indirect, set(&[DI]), set(&[DI]), set(&[])),
        (fc("FC5"), set(&[n(220), DI]), set(&[DI]), set(&[])),
        (
            fc("FC9"),
            set(&[n(220), DI]),
            set(&[DI]),
            set(&[n(40), InDb::Formal("dbp".into())]),
        ),
    ];
    let got: Vec<_> = (code.calls.into_iter())
        .map(|c| (c.callee, c.db, c.di, c.passed))
        .collect();
    assert_eq!(got, want);
}

/// The registers follow the jumps: at a label they hold what they hold at
/// each jump there and before it, unless the way ends there (`JU`); a loop
/// after `OPN DB [LW 4]` reads only that DB, code no way reaches reads
/// none; a jump to no label adds the entry's and one not known at every
/// label.
#[test]
fn the_registers_follow_the_jumps() {
    use Mnemonic::{Jc, Ju, L, Loop, Opn};
    let lw4 = Some(Operand::MemoryIndirect {
        target: IndirectTarget::Block(BlockKind::Db),
        via: Box::new(Operand::Cell {
            area: Area::L,
            width: Width::Word,
            offset: 4,
        }),
    });
    let instructions = [
        op(0, Opn, open(BlockKind::Db, 15)),
        jump(2, Jc, "M1"),
        op(4, Opn, lw4),
        labelled(op(6, L, word(Area::Db, 0)), "M2"),
        jump(8, Loop, "M2"),
        labelled(op(10, L, word(Area::Db, 2)), "M1"),
        jump(12, Ju, "M3"),
        op(14, L, word(Area::Db, 4)),
        labelled(op(16, L, word(Area::Db, 6)), "M3"),
    ];
    let want = [
        bits(InDb::NotKnown, (0, 16), "DBW 0"),
        bits(InDb::Number(15), (16, 32), "DB15.DBW 2"),
        bits(InDb::NotKnown, (16, 32), "DBW 2"),
        bits(InDb::Number(15), (48, 64), "DB15.DBW 6"),
        bits(InDb::NotKnown, (48, 64), "DBW 6"),
    ];
    assert_eq!(reaches(&instructions), want);
    let relative = op(0, Jc, Some(Operand::Jump(Jump::Relative { words: 2 })));
    let instructions = [relative, labelled(op(2, L, word(Area::Db, 0)), "M1")];
    let want = [
        bits(DB, (0, 16), "DBW 0"),
        bits(InDb::NotKnown, (0, 16), "DBW 0"),
    ];
    assert_eq!(reaches(&instructions), want);
}

/// A jump list's entries are reached from the `JL` with what it leaves
/// open: `OPN DB 220; JL M9; JU M1; JU M2; M9: BEU; M1: L DBW 0; BEU;
/// M2: L DBW 14` reads DB220 at both labels (an entry after the first
/// follows a `JU`, but the `JL` jumps there, not the `JU` before it).
#[test]
fn a_jump_list_reaches_each_entry_with_the_registers_at_the_jl() {
    use Mnemonic::{Beu, Jl, Ju, L, Opn};
    let instructions = [
        op(0, Opn, open(BlockKind::Db, 220)),
        jump(2, Jl, "M9"),
        jump(4, Ju, "M1"),
        jump(6, Ju, "M2"),
        labelled(op(8, Beu, None), "M9"),
        labelled(op(10, L, word(Area::Db, 0)), "M1"),
        op(12, Beu, None),
        labelled(op(14, L, word(Area::Db, 14)), "M2"),
    ];
    let want = [
        bits(InDb::Number(220), (0, 16), "DB220.DBW 0"),
        bits(InDb::Number(220), (112, 128), "DB220.DBW 14"),
    ];
    assert_eq!(reaches(&instructions), want);
}
/// An instruction not decoded may be a jump to anywhere: a call it may
/// come before enters its callee with a DB not known too, here one at a
/// label before it (`OPN DB 15; M1: UC FC 5; ??; OPN DB 16; JU M1`).
#[test]
fn an_instruction_not_decoded_may_jump_anywhere() {
    use Mnemonic::{Ju, Opn};
    let uc = Instr {
        offset: 2,
        bytes: Vec::new(),
        label: Some("M1".into()),
        kind: InstrKind::BlockCall {
            conditional: false,
            block: Operand::Block {
                kind: BlockKind::Fc,
                number: 5,
            },
            parameters: None,
        },
    };
    let unknown = Instr {
        offset: 4,
        bytes: Vec::new(),
        label: None,
        kind: InstrKind::Unknown,
    };
    let instructions = [
        op(0, Opn, open(BlockKind::Db, 15)),
        uc,
        unknown,
        op(6, Opn, open(BlockKind::Db, 16)),
        jump(8, Ju, "M1"),
    ];
    let code = db_reaches(&instructions, &entry_of(false, &BTreeSet::new()));
    assert!(code.calls[0].db.contains(&InDb::Number(16)));
    assert!(code.calls[0].db.contains(&InDb::NotKnown));
}

/// A multi-instance's frame ends with its copy-back and `CDB` (`mc7`
/// frames/fb.rs, oracle cat_call_b14), as an FB's with its instance DB
/// does: the DB an actual opens in DB is in DI after it. An FB calling
/// `#inner` with `DB220.DBW 14` then reads `DIW [AR2,P#4.0]` of DB220.
#[test]
fn a_multi_instance_frame_leaves_its_actuals_db_in_di() {
    use Mnemonic::L;
    let word = |db, byte| Operand::Qualified {
        db,
        inner: Box::new(Operand::Cell {
            area: Area::Db,
            width: Width::Word,
            offset: byte,
        }),
    };
    let ar2 = Operand::RegisterIndirect {
        area: Some(Area::Di),
        width: Width::Word,
        register: AddressRegister::Ar2,
        byte: 4,
        bit: 0,
    };
    let instructions = [
        targeted(call(0, word(220, 14)), CallTarget::Local("inner".into())),
        op(2, L, Some(ar2)),
    ];
    let got = reaches_in(&instructions, &entry_of(true, &BTreeSet::new()));
    assert!(
        got.contains(&not_known(InDb::Number(220), "DIW [AR2,P#4.0]")),
        "{got:?}"
    );
}

/// An FB reaches the DB its DI register held at entry as any block does:
/// its own instance through `CALL FB 5, DB 5`, which the build finds does
/// not move while the FB is copied, but a global DB after its caller's
/// `OPN DI 220; UC FB 5`, the STL form of a call without the macro.
#[test]
fn an_fb_reaches_the_di_it_was_entered_with() {
    let instructions = [op(0, Mnemonic::L, word(Area::Di, 4))];
    let got = reaches_in(&instructions, &entry_of(true, &BTreeSet::new()));
    assert_eq!(got, [bits(DI, (32, 48), "DIW 4")]);
}
