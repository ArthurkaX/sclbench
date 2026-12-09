//! Actual operands read from the cells a call frame staged: POINTER, ANY
//! and composite actuals (an FC caller stages them in its locals, an FB
//! caller writes them into the callee's instance), actuals passed by
//! number, and staged constants in the formal's notation.
use crate::{
    blocks::Blocks,
    db_values::DbMember,
    instr::*,
    interface::{CallFormal, DataType, InstanceAccess, Interface, MemberSpace, Temp},
};

/// A DATE_AND_TIME, STRING, ARRAY or STRUCT formal gets a POINTER to the
/// actual (oracle run cat_call2, FC 505 → FC 115 `x : DATE_AND_TIME`): the
/// caller's temporary is `db 0, P#V n.0`, a DB member `DB3.dtm` the one
/// member of that type starting at the address (FC 505, FC 507-509). A
/// STRUCT and its first STRUCT member start together; the one that holds
/// what the formal holds is the actual (oracle run cat_nest1, FC 700-710:
/// `DB5.arr[2]` for a UDT 110 formal, `DB5.arr[2].inner` for its UDT 100,
/// `DB5.o` and `DB5.o.i` by the STRUCT the formal declares).
fn composite_actual(
    formal: &CallFormal,
    db: u16,
    address: Address,
    caller: &Interface,
    blocks: &Blocks,
) -> Option<Operand> {
    match address {
        Address::Area {
            area: ParamArea::V,
            byte,
            bit: 0,
        } if db == 0 => {
            let temp = caller.temp_at(byte, 0)?;
            Some(Operand::Symbol(temp.name.to_owned()))
        }
        // A member starts at the address and fits the formal: its path. No
        // member there (the address lies inside an array, or the DB keeps no
        // declaration and only its top-level positional members, `STAT4`):
        // STEP 7's generated source of uploaded blocks writes the pointer
        // that was staged, `P#DB7.DBX 288.0` (an array element, upload
        // evidence `P#DB9.DBX 6.0`, not `DB9.STAT0[1]`).
        Address::Area {
            area: ParamArea::Db,
            byte,
            bit: 0,
        } if db != 0 => {
            let at = |member: &DbMember| member.byte == usize::from(byte) && member.ty == formal.ty;
            let members = blocks.composite_members(db);
            db_member(members, db, at)
                .or_else(|| {
                    let shape = formal.shape.as_ref()?;
                    db_member(members, db, |member| {
                        at(member) && member.shape.as_ref() == Some(shape)
                    })
                })
                .or_else(|| Some(staged_pointer(db, byte)))
        }
        _ => None,
    }
}

fn staged_pointer(db: u16, byte: u16) -> Operand {
    Operand::PointerTo(Box::new(Operand::Qualified {
        db,
        inner: Box::new(Operand::Bit {
            area: Area::Db,
            byte,
            bit: 0,
        }),
    }))
}

/// The one member of DB `db` that `matches`; none when no member or more
/// than one does (a STRUCT and its first STRUCT member start together).
/// Like [`db_member`], but a STRUCT and the members nested in it that start
/// and end with it are one place, which STEP 7 names by the outermost:
/// `DB891.s.m` of `s : STRUCT m : STRUCT p : BOOL` reads `DB891.s` (oracle
/// cat_esc2, FC 891).
pub(crate) fn outermost_db_member(
    blocks: &Blocks,
    db: u16,
    matches: impl Fn(&DbMember) -> bool,
) -> Option<Operand> {
    let found: Vec<_> = blocks
        .data_block(db)
        .iter()
        .filter(|member| matches(member))
        .collect();
    let outer = found.iter().min_by_key(|member| member.path.len())?;
    let inside = |member: &&&DbMember| {
        member
            .path
            .strip_prefix(outer.path.as_str())
            .is_some_and(|rest| rest.starts_with('.'))
    };
    (found.iter().filter(inside).count() + 1 == found.len())
        .then(|| member_operand(db, outer))
        .flatten()
}

fn member_operand(db: u16, member: &DbMember) -> Option<Operand> {
    Some(Operand::DbMember {
        db,
        path: member.path.clone(),
        bit_address: u32::try_from(member.byte).ok()? * 8 + u32::from(member.bit),
    })
}

fn db_member(
    members: &[DbMember],
    db: u16,
    matches: impl Fn(&DbMember) -> bool,
) -> Option<Operand> {
    let mut found = members.iter().filter(|member| matches(member));
    match (found.next(), found.next()) {
        (Some(member), None) => member_operand(db, member),
        _ => None,
    }
}

/// A block, timer or counter passed by its number (`nn nn 00 00`); the
/// formal's type says which (oracle runs cat_call2, FC 536-540, and probe
/// num1). No run has a BLOCK_SDB actual, so it stays unread.
pub(crate) fn numbered_actual(ty: DataType, number: u16) -> Option<Operand> {
    let block = |kind| Some(Operand::Block { kind, number });
    let timer_counter = |kind| Some(Operand::TimerCounter { kind, number });
    match ty {
        DataType::BlockDb => block(BlockKind::Db),
        DataType::BlockFc => block(BlockKind::Fc),
        DataType::BlockFb => block(BlockKind::Fb),
        DataType::Timer => timer_counter(TimerCounter::Timer),
        DataType::Counter => timer_counter(TimerCounter::Counter),
        _ => None,
    }
}

/// A POINTER or ANY actual from its cells, by their offset from its first
/// byte: POINTER the DB number and the area pointer (6 bytes), ANY the head,
/// count, DB number and area pointer (10 bytes; STL manual, ANY format). An
/// FC caller stages them in its locals, an FB caller writes them into the
/// callee's instance.
pub(crate) fn pointer_or_any<'a>(
    ty: DataType,
    cell: impl Fn(u16) -> Option<&'a Operand>,
    caller: &Interface,
    blocks: &Blocks,
) -> Option<Operand> {
    let number = |offset| number(cell(offset)?);
    let db = |offset| staged_db(cell(offset)?);
    let address = |offset| Address::staged(cell(offset)?);
    match ty {
        DataType::Pointer => match db(0)? {
            StagedDb::Number(db) => pointer_actual(db, address(2)?, caller, blocks),
            StagedDb::Instance => instance_member(address(2)?, caller, |_| true),
        },
        DataType::Any => {
            let Some(Operand::Const(Constant::AnyHead(element))) = cell(0) else {
                return None;
            };
            let any = StagedAny {
                element: *element,
                count: number(2)?,
                db: db(4)?,
                address: address(6)?,
            };
            any_actual(&any, caller, blocks)
        }
        _ => None,
    }
}

/// A composite actual from its POINTER cells, by their offset from the first
/// byte: the DB number and the area pointer. An FC stages the actual of a
/// composite formal like that, and an FB keeps a composite IN_OUT in its
/// instance as the same 6-byte POINTER (oracle run cat_call_io2, FC 1130 and
/// FC 1131 calling FB 1110), so one reading serves both.
pub(crate) fn composite_pointer<'a>(
    formal: &CallFormal,
    cell: impl Fn(u16) -> Option<&'a Operand>,
    caller: &Interface,
    blocks: &Blocks,
) -> Option<Operand> {
    let db = staged_db(cell(0)?)?;
    let address = Address::staged(cell(2)?)?;
    match db {
        StagedDb::Number(db) => composite_actual(formal, db, address, caller, blocks),
        StagedDb::Instance => instance_member(address, caller, |member| member.ty == formal.ty),
    }
}

fn number(value: &Operand) -> Option<u16> {
    match value {
        Operand::Const(Constant::Int(number)) => u16::try_from(*number).ok(),
        _ => None,
    }
}

/// The DB number cell of a staged POINTER, ANY or composite actual.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StagedDb {
    Number(u16),
    /// The caller's own instance DB, which an FB stages from `DINO`.
    Instance,
}

fn staged_db(value: &Operand) -> Option<StagedDb> {
    match value {
        Operand::Register(Register::Dino) => Some(StagedDb::Instance),
        value => number(value).map(StagedDb::Number),
    }
}

/// The FB caller's formal or static whose address it staged with its own
/// instance DB, when the member that starts there `fits` the formal (oracle
/// cat_call_p3, FB 950-964: `p := #s_i`, `d := #i_dt`, `x := #s_arr`).
fn instance_member(
    address: Address,
    caller: &Interface,
    fits: impl Fn(&Temp) -> bool,
) -> Option<Operand> {
    let byte = address.instance_byte(caller.instance_access)?;
    caller
        .member_at(MemberSpace::Instance, byte, 0, fits)
        .map(Operand::Symbol)
}

/// Where a staged area pointer points: an area and bit address, or a timer
/// or counter (ANY only).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Address {
    Area { area: ParamArea, byte: u16, bit: u8 },
    Timer(u16),
    Counter(u16),
}

impl Address {
    /// The byte of the caller's own instance a whole member there starts at.
    fn instance_byte(self, access: Option<InstanceAccess>) -> Option<u16> {
        match self {
            Address::Area {
                area: ParamArea::Db,
                byte,
                bit: 0,
            } if matches!(access, Some(InstanceAccess::Absolute)) => Some(byte),
            Address::Area {
                area: ParamArea::Di,
                byte,
                bit: 0,
            } if matches!(access, Some(InstanceAccess::Ar2Relative)) => Some(byte),
            _ => None,
        }
    }

    fn staged(value: &Operand) -> Option<Self> {
        let (area, byte, bit) = match *value {
            Operand::Pointer {
                area: Some(area),
                byte,
                bit,
            } => (param_area(area)?, byte, bit),
            Operand::Const(Constant::FramePointer(pointer)) => match pointer {
                FramePointer::V { byte, bit } => (ParamArea::V, byte, bit),
                FramePointer::Timer(number) => return Some(Address::Timer(number)),
                FramePointer::Counter(number) => return Some(Address::Counter(number)),
            },
            _ => return None,
        };
        let byte = u16::try_from(byte).ok()?;
        Some(Address::Area { area, byte, bit })
    }
}

fn param_area(area: Area) -> Option<ParamArea> {
    Some(match area {
        Area::P => ParamArea::P,
        Area::I => ParamArea::I,
        Area::Q => ParamArea::Q,
        Area::M => ParamArea::M,
        Area::Db => ParamArea::Db,
        Area::Di => ParamArea::Di,
        Area::L => ParamArea::L,
        Area::Pi | Area::Pq => return None,
    })
}

/// A bit address as STL writes it: the DB number qualifies a DB address
/// and must be 0 elsewhere; the caller's locals as the callee sees them (V)
/// are the caller's `L`. `None` for an area STL has no address of here.
fn located(area: ParamArea, db: u16, inner: impl FnOnce(Area) -> Operand) -> Option<Operand> {
    let area = match (area, db) {
        (ParamArea::Db, 0) => Area::Db,
        (ParamArea::Db, db) => {
            return Some(Operand::Qualified {
                db,
                inner: Box::new(inner(Area::Db)),
            });
        }
        (_, 1..) => return None,
        (ParamArea::I, _) => Area::I,
        (ParamArea::Q, _) => Area::Q,
        (ParamArea::M, _) => Area::M,
        (ParamArea::Di, _) => Area::Di,
        (ParamArea::P, _) => Area::P,
        (ParamArea::V, _) => Area::L,
        (ParamArea::L, _) => return None,
    };
    Some(inner(area))
}

/// A POINTER actual. The compiler stages `P#M 10.0` and `MD 12` alike, and
/// no subblock keeps which one the source wrote (oracle probe ptr1, FC 700),
/// so the reading is one that compiles to the same bytes: a temporary by
/// its name, a pointer constant otherwise.
fn pointer_actual(
    db: u16,
    address: Address,
    caller: &Interface,
    blocks: &Blocks,
) -> Option<Operand> {
    let Address::Area { area, byte, bit } = address else {
        return None;
    };
    if let Some(member) = member_start(blocks, db, area, byte, bit) {
        return Some(member);
    }
    let temp = (db == 0)
        .then(|| caller.member_at(MemberSpace::Local, byte, bit, |_| true))
        .flatten();
    match (area, temp) {
        // `#t` stages its own address in V, `P##t` the caller's L.
        (ParamArea::V, Some(temp)) => Some(Operand::Symbol(temp)),
        (ParamArea::V, None) => None,
        (ParamArea::L, Some(temp)) => Some(Operand::PointerTo(Box::new(Operand::Symbol(temp)))),
        (ParamArea::L, None) if db == 0 => Some(Operand::PointerTo(Box::new(Operand::Bit {
            area: Area::L,
            byte,
            bit,
        }))),
        _ => located(area, db, |area| Operand::Bit { area, byte, bit })
            .map(|bit| Operand::PointerTo(Box::new(bit))),
    }
}

/// A pointer to where a member of a global DB starts reads as that member
/// (oracle cat_call2, FC 533-535, `P#DB1.DBX 0.0` with `a` at 0.0 shows
/// `DB1.#a`; `P#DB1.DBX 2.3` inside `a` stays a constant; cat_call_fbany
/// FC 773, `DB6.g`). Only members of the DB's own STRUCT have evidence.
fn member_start(blocks: &Blocks, db: u16, area: ParamArea, byte: u16, bit: u8) -> Option<Operand> {
    if area != ParamArea::Db || db == 0 {
        return None;
    }
    db_member(blocks.data_block(db), db, |member| {
        member.top_level() && member.byte == usize::from(byte) && member.bit == bit
    })
}

/// The staged cells of an ANY actual.
struct StagedAny {
    element: u8,
    count: u16,
    db: StagedDb,
    address: Address,
}

impl StagedAny {
    /// The ANY constant `P#DBn.DBX b.i TYPE count` as if it was staged.
    fn constant(any: &Operand) -> Option<Self> {
        let Operand::Any { pointer, ty, count } = any else {
            return None;
        };
        let Operand::PointerTo(target) = pointer.as_ref() else {
            return None;
        };
        let (db, target) = match target.as_ref() {
            Operand::Qualified { db, inner } => (*db, inner.as_ref()),
            target => (0, target),
        };
        let Operand::Bit { area, byte, bit } = *target else {
            return None;
        };
        Some(StagedAny {
            element: ty.code(),
            count: *count,
            db: StagedDb::Number(db),
            address: Address::Area {
                area: param_area(area)?,
                byte,
                bit,
            },
        })
    }
}

/// An ANY constant read as the staged ANY of the same extent would be. The
/// STL editor records a POINTER actual written as a composite DB member's
/// path by that extent alone, and STEP 7 shows it like the same path passed
/// to an ANY (oracle cat_ptrpath FC 1296 and FC 1316: `DB1280.s.arr[2].c`
/// for BYTE 4 at DBX 16.0). What no member covers reads short when the
/// extent is one element (`DB1.DBB 4`, `short_any`): the record is the only
/// place the short form is known to have been written.
pub(crate) fn any_constant_actual(
    any: &Operand,
    caller: &Interface,
    blocks: &Blocks,
) -> Option<Operand> {
    let staged = StagedAny::constant(any)?;
    let named = any_actual(&staged, caller, blocks)?;
    match named {
        Operand::Any { .. } => Some(short_any(&staged).unwrap_or(named)),
        named => Some(named),
    }
}

/// An ANY actual. Like POINTER, the source's form is not kept (`MW 10` and
/// `P#M 10.0 WORD 1` stage alike), so the reading is one that compiles to
/// the same bytes: a temporary whose type the head repeats by its name, a
/// composite DB member, a timer or counter, else `P#… TYPE n`. The short
/// elementary form comes from the editor record only (`short_any`).
fn any_actual(any: &StagedAny, caller: &Interface, blocks: &Blocks) -> Option<Operand> {
    let StagedAny {
        element,
        count,
        db,
        address,
    } = *any;
    let db = match db {
        StagedDb::Number(db) => db,
        StagedDb::Instance => return instance_any(any, caller),
    };
    let (area, byte, bit) = match (address, element, count, db) {
        (Address::Timer(number), 0x1d, 1, 0) => {
            return Some(Operand::TimerCounter {
                kind: TimerCounter::Timer,
                number,
            });
        }
        (Address::Counter(number), 0x1c, 1, 0) => {
            return Some(Operand::TimerCounter {
                kind: TimerCounter::Counter,
                number,
            });
        }
        (Address::Area { area, byte, bit }, ..) => (area, byte, bit),
        _ => return None,
    };
    let ty = any_element(element)?;
    if area == ParamArea::V && db == 0 {
        let fits = |member: &Temp| any_names(ty, count, member.ty, usize::from(member.size));
        if let Some(name) = caller.member_at(MemberSpace::Local, byte, bit, fits) {
            return Some(Operand::Symbol(name));
        }
    }
    // A composite DB member reads by its path like a temporary (`DB3.arr`
    // for BYTE 20, oracle cat_call2 FC 531); an elementary one has no run.
    if area == ParamArea::Db
        && db != 0
        && bit == 0
        && let Some(member) = outermost_db_member(blocks, db, |member| {
            member.ty.is_composite()
                && member.byte == usize::from(byte)
                && any_names(ty, count, member.ty, member.size)
        })
    {
        return Some(member);
    }
    let pointer = located(area, db, |area| Operand::Bit { area, byte, bit })?;
    Some(Operand::Any {
        pointer: Box::new(Operand::PointerTo(Box::new(pointer))),
        ty,
        count,
    })
}

/// The short elementary form of a one-element ANY at an absolute address:
/// `DB1.DBB 4`, `PIB 256`, `M 10.3`. STEP 7 prints it only when the author
/// wrote it so, which the STL editor's record says; a block without the
/// record prints the pointer (`P#DB1.DBX 4.0 BYTE 1`, evidence: the upload
/// of a project whose blocks keep no declaration text, where no ANY actual
/// reads short, against its offline twin, which has the record and does).
fn short_any(any: &StagedAny) -> Option<Operand> {
    let StagedAny {
        element,
        count,
        db,
        address: Address::Area { area, byte, bit },
    } = *any
    else {
        return None;
    };
    let StagedDb::Number(db) = db else {
        return None;
    };
    let width = match (any_element(element)?, count) {
        (DataType::Bool, 1) => Width::Bit,
        (DataType::Byte, 1) => Width::Byte,
        (DataType::Word, 1) => Width::Word,
        (DataType::DWord, 1) => Width::Dword,
        _ => return None,
    };
    // Only temporaries have evidence in V (`#t_i`, probe ptr1); `LW 2` as an
    // ANY actual is not known to stage area 87, so V keeps the pointer form.
    match (width, area) {
        (_, ParamArea::V) | (Width::Bit, ParamArea::P) => None,
        (Width::Bit, _) => located(area, db, |area| Operand::Bit { area, byte, bit }),
        _ if bit != 0 => None,
        (width, ParamArea::P) if db == 0 => Some(Operand::Cell {
            area: Area::Pi,
            width,
            offset: byte,
        }),
        (width, _) => located(area, db, |area| Operand::Cell {
            area,
            width,
            offset: byte,
        }),
    }
}

/// An FB's own formal or static as an ANY actual: named like a temporary,
/// or one element of an array of the element the head repeats (oracle
/// cat_call_p3, FB 952-954, 961, 964: `#s_arr` BYTE 20, `#s_arr[2]` BYTE 1,
/// `#s_i` INT 1, `#i_dt` BYTE 8).
fn instance_any(any: &StagedAny, caller: &Interface) -> Option<Operand> {
    let ty = any_element(any.element)?;
    let fits = |member: &Temp| any_names(ty, any.count, member.ty, usize::from(member.size));
    let byte = any.address.instance_byte(caller.instance_access)?;
    caller
        .member_at(MemberSpace::Instance, byte, 0, fits)
        .map(Operand::Symbol)
}

/// The element types an ANY head names that this reading writes back
/// (STL manual, ANY format); the others are not read yet.
fn any_element(code: u8) -> Option<DataType> {
    let ty = DataType::from_code(code);
    matches!(
        ty,
        DataType::Bool
            | DataType::Byte
            | DataType::Char
            | DataType::Word
            | DataType::Int
            | DataType::DWord
            | DataType::DInt
            | DataType::Real
    )
    .then_some(ty)
}

/// A declared temporary or DB member as an ANY actual stages its own type
/// with count 1, or BYTE times its size for a composite one (oracle
/// cat_call2, FC 530: `#t_i` INT 1, `#t_arr` BYTE 20, `#t_st` BYTE 6).
fn any_names(ty: DataType, count: u16, declared: DataType, size: usize) -> bool {
    match (declared.is_composite(), ty) {
        (false, _) => declared == ty && count == 1,
        (true, DataType::Byte) => usize::from(count) == size,
        (true, _) => false,
    }
}

pub(crate) fn scalar_width(ty: DataType) -> Option<Width> {
    match ty {
        DataType::Bool => Some(Width::Bit),
        ty => ty.load_width(),
    }
}

/// A staged constant in the formal's notation: the compiler loads `INT`,
/// `WORD`, `S5TIME` and `DATE` constants alike, and `DINT`, `DWORD`, `REAL`,
/// `TIME` and `TIME_OF_DAY` alike (catalog/calls.md 1.3, 2).
pub(crate) fn typed(value: Operand, ty: DataType) -> Operand {
    let Operand::Const(constant) = &value else {
        return value;
    };
    let Some(raw) = constant.raw() else {
        return value;
    };
    Operand::Const(match ty {
        DataType::Byte => Constant::Byte(raw as u8),
        DataType::Char => Constant::Char((raw & 0xff).to_be_bytes()),
        DataType::Word => Constant::Word(raw as u16),
        DataType::Int => Constant::Int(raw as u16 as i16),
        DataType::S5Time => Constant::S5Time(raw as u16),
        DataType::Date => Constant::Date(raw as u16),
        DataType::DWord => Constant::Dword(raw),
        DataType::DInt => Constant::Dint(raw as i32),
        DataType::Real => Constant::Real(raw),
        DataType::Time => Constant::Time(raw as i32),
        DataType::TimeOfDay => Constant::TimeOfDay(raw),
        _ => return value,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::interface::MemberSlot;

    #[test]
    fn absolute_instance_pointers_use_db_and_find_struct_member_names() {
        let mut caller = Interface {
            instance_access: Some(InstanceAccess::Absolute),
            ..Interface::default()
        };
        caller.members.push(MemberSlot {
            space: MemberSpace::Instance,
            root: "s_s".into(),
            byte: 22,
            bit: None,
            ty: DataType::DateAndTime,
            size: 8,
            depth: 1,
            array: None,
            placeholder: String::new(),
            path: "s_s.t".into(),
            named: true,
            of_instance: None,
            recorded: false,
        });
        let dbx = Address::Area {
            area: ParamArea::Db,
            byte: 22,
            bit: 0,
        };
        assert_eq!(dbx.instance_byte(caller.instance_access), Some(22));
        assert_eq!(
            instance_member(dbx, &caller, |member| member.ty == DataType::DateAndTime),
            Some(Operand::Symbol("s_s.t".into()))
        );
        caller.instance_access = Some(InstanceAccess::Ar2Relative);
        assert_eq!(dbx.instance_byte(caller.instance_access), None);
        assert_eq!(instance_member(dbx, &caller, |_| true), None);
        let di = Address::Area {
            area: ParamArea::Di,
            byte: 22,
            bit: 0,
        };
        assert_eq!(di.instance_byte(caller.instance_access), Some(22));
    }
}
