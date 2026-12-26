//! Actual operands read from the cells a call frame staged: POINTER, ANY
//! and composite actuals (an FC caller stages them in its locals, an FB
//! caller writes them into the callee's instance), actuals passed by
//! number, and staged constants in the formal's notation.
use crate::{
    blocks::Blocks,
    db_values::DbMember,
    instr::*,
    interface::{
        CallFormal, DataType, InstanceAccess, Interface, MemberSpace, Temp, TypeShape, TypeTree,
    },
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
    tree: Option<&TypeTree>,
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
        // evidence `P#DB9.DBX 6.0`, not `DB9.STAT0[1]`). A source to compile
        // names the member at any depth (`Blocks::for_sources`).
        Address::Area {
            area: ParamArea::Db,
            byte,
            bit: 0,
        } if db != 0 => {
            let members: Vec<&DbMember> = blocks
                .composite_members(db)
                .filter(|member| member.byte == usize::from(byte) && member.ty == formal.ty)
                .collect();
            if members.is_empty() {
                return Some(staged_pointer(db, byte));
            }
            let tree = tree.filter(|tree| tree.available())?;
            let mut found = members
                .iter()
                .copied()
                .filter(|member| member.tree.as_ref() == Some(tree));
            match (found.next(), found.next()) {
                (Some(member), None) => member_operand(db, member),
                _ => None,
            }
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
    let member = outermost_db_member_entry(blocks, db, matches)?;
    member_operand(db, member)
}

fn outermost_db_member_entry(
    blocks: &Blocks,
    db: u16,
    matches: impl Fn(&DbMember) -> bool,
) -> Option<&DbMember> {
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
    (found.iter().filter(inside).count() + 1 == found.len()).then_some(*outer)
}

fn member_operand(db: u16, member: &DbMember) -> Option<Operand> {
    Some(Operand::DbMember {
        db,
        path: member.path.clone(),
        bit_address: u32::try_from(member.byte).ok()? * 8 + u32::from(member.bit),
    })
}

fn db_member<'a>(
    members: impl Iterator<Item = &'a DbMember>,
    db: u16,
    matches: impl Fn(&DbMember) -> bool,
) -> Option<Operand> {
    let mut found = members.filter(|member| matches(member));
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
                count: any_count(cell(2)?)?,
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
    tree: Option<&TypeTree>,
    system_table: bool,
    cell: impl Fn(u16) -> Option<&'a Operand>,
    caller: &Interface,
    blocks: &Blocks,
) -> Option<Operand> {
    let db = staged_db(cell(0)?)?;
    let address = Address::staged(cell(2)?)?;
    match db {
        StagedDb::Number(db) => composite_actual(formal, tree, db, address, caller, blocks),
        StagedDb::Instance => {
            let byte = address.instance_byte(caller.instance_access)?;
            // A formal known only from the built-in table has no proven
            // shape; keep the table's type rule rather than a type tree.
            if system_table && tree.is_none() && formal.shape.is_none() {
                return caller
                    .member_at(MemberSpace::Instance, byte, 0, |member| {
                        member.ty == formal.ty
                    })
                    .map(Operand::Symbol);
            }
            let tree = tree.filter(|tree| tree.available())?;
            caller
                .member_by_tree(MemberSpace::Instance, byte, 0, tree)
                .map(Operand::Symbol)
        }
    }
}

fn number(value: &Operand) -> Option<u16> {
    match value {
        Operand::Const(Constant::Int(number)) => u16::try_from(*number).ok(),
        _ => None,
    }
}

/// An ANY count is a WORD, so `L -31536` stages 34000.
fn any_count(value: &Operand) -> Option<u16> {
    match value {
        Operand::Const(Constant::Int(number)) => Some(*number as u16),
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
    Area {
        area: ParamArea,
        byte: u16,
        bit: u8,
    },
    /// The bit address of an area-less pointer constant (`P#17.7`); a
    /// BLOCK_FB ANY uses it as the block number.
    Bits(u32),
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
            Operand::Pointer {
                area: None,
                byte,
                bit,
            } => {
                let bits = byte.checked_mul(8)?.checked_add(u32::from(bit))?;
                return Some(Address::Bits(bits));
            }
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
    db_member(blocks.data_block(db).iter(), db, |member| {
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
        (Address::Bits(bits), 0x17, 1, 0) => {
            return Some(Operand::Block {
                kind: BlockKind::Fb,
                number: u16::try_from(bits).ok()?,
            });
        }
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
        let fits = |member: &Temp| {
            any_names(
                ty,
                count,
                member.ty,
                member.element,
                usize::from(member.size),
                member.udt_path,
                false,
            )
        };
        if let Some(name) = caller.member_at(MemberSpace::Local, byte, bit, fits) {
            return Some(Operand::Symbol(name));
        }
    }
    // A composite DB member reads by its path like a temporary (`DB3.arr`
    // for BYTE 20, oracle cat_call2 FC 531); an elementary one has no run.
    if area == ParamArea::Db
        && db != 0
        && bit == 0
        && let Some(member) = outermost_db_member_entry(blocks, db, |member| {
            member.ty.is_composite()
                && member.byte == usize::from(byte)
                && any_names(
                    ty,
                    count,
                    member.ty,
                    shape_element(member.shape.as_ref()),
                    member.size,
                    member.udt_path,
                    true,
                )
        })
    {
        return member_operand(db, member);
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
    let fits = |member: &Temp| {
        any_names(
            ty,
            any.count,
            member.ty,
            member.element,
            usize::from(member.size),
            member.udt_path,
            true,
        )
    };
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
/// cat_call2, FC 530: `#t_i` INT 1, `#t_arr` BYTE 20, `#t_st` BYTE 6). An
/// ARRAY OF CHAR stages CHAR times its size (a rebuilt upload: a head of
/// `10 02` read as the array's name compiled to `10 03`).
fn any_names(
    ty: DataType,
    count: u16,
    declared: DataType,
    element: Option<DataType>,
    size: usize,
    udt_path: Option<bool>,
    instance: bool,
) -> bool {
    if !declared.is_composite() {
        return declared == ty && count == 1;
    }
    let chars = declared == DataType::Array && element == Some(DataType::Char);
    if chars {
        if usize::from(count) != size {
            return false;
        }
        return match (ty, udt_path) {
            (DataType::Char, Some(true)) => false,
            (DataType::Char, _) => true,
            (DataType::Byte, Some(true)) if instance => true,
            _ => false,
        };
    }
    ty == DataType::Byte && usize::from(count) == size
}

/// What an ARRAY shape holds, when that is an elementary type.
fn shape_element(shape: Option<&TypeShape>) -> Option<DataType> {
    match shape? {
        TypeShape::Array { element, .. } => match element.as_ref() {
            TypeShape::Scalar(ty) => Some(*ty),
            _ => None,
        },
        _ => None,
    }
}

pub(crate) fn scalar_width(ty: DataType) -> Option<Width> {
    match ty {
        DataType::Bool => Some(Width::Bit),
        DataType::BlockFb
        | DataType::BlockFc
        | DataType::BlockDb
        | DataType::BlockSdb
        | DataType::Counter
        | DataType::Timer => Some(Width::Word),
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
    if let Some(numbered) = numbered_actual(ty, raw as u16) {
        return numbered;
    }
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
    use crate::instr::{Argument, Call, CallForm, CallTarget};
    use crate::interface::{ArrayShape, Bounds, CallFormal, FormalSpec, MemberSlot, Section};
    use std::collections::BTreeMap;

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
            tree: None,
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

    /// A system block formal known only from the built-in table keeps the
    /// table's type rule: SFC 51's SZL_HEADER is a STRUCT there but has no
    /// proven shape, so a matching caller instance member still names it.
    #[test]
    fn a_system_table_composite_formal_matches_by_the_table_type() {
        let callee = Interface::system_signature(true, 51, usize::MAX).unwrap();
        let formal = callee
            .call_formals()
            .into_iter()
            .find(|formal| formal.ty == DataType::Struct)
            .unwrap();
        assert!(formal.shape.is_none());
        assert!(callee.formal_type_tree(&formal).is_none());
        let caller = Interface {
            instance_access: Some(InstanceAccess::Ar2Relative),
            members: vec![MemberSlot {
                space: MemberSpace::Instance,
                root: "hdr".into(),
                byte: 22,
                bit: None,
                ty: DataType::Struct,
                size: 4,
                depth: 1,
                array: None,
                placeholder: String::new(),
                path: "s.hdr".into(),
                named: true,
                of_instance: None,
                recorded: false,
                tree: None,
            }],
            ..Interface::default()
        };
        let dino = Operand::Register(Register::Dino);
        let pointer = Operand::Pointer {
            area: Some(Area::Di),
            byte: 22,
            bit: 0,
        };
        let cell = |offset| match offset {
            0 => Some(&dino),
            2 => Some(&pointer),
            _ => None,
        };
        assert_eq!(
            composite_pointer(
                &formal,
                callee.formal_type_tree(&formal).as_ref(),
                callee.system_table,
                cell,
                &caller,
                &Blocks::default(),
            ),
            Some(Operand::Symbol("s.hdr".into()))
        );
    }

    /// A DATE_AND_TIME inside a STRUCT of a DB without declaration text:
    /// STEP 7's text keeps the staged pointer, a source to compile names the
    /// member; where none has the type the pointer stays, and the call is
    /// reported.
    #[test]
    fn a_source_names_a_composite_actual_below_the_top_level() {
        // STRUCT { STRUCT { DATE_AND_TIME } }
        let ssb = crate::test_support::hex("05 01 00 09 00 00 00 11 04 01 11 04 01 0e 04");
        let contents = crate::db_values::db_contents(&ssb, &[0; 8]);
        let callee = Interface::from_formals(
            [FormalSpec {
                name: "i_dt".into(),
                section: Section::In,
                ty: DataType::DateAndTime,
            }]
            .into_iter(),
        );
        let mut blocks = Blocks::from([(BlockKind::Fc, 5, callee)]);
        blocks.insert_data_block(98, crate::blocks::DbMembers::positional(contents));
        let sources = blocks.for_sources();
        let formal = CallFormal {
            name: "i_dt".into(),
            section: Section::In,
            ty: DataType::DateAndTime,
            shape: Some(TypeShape::Scalar(DataType::DateAndTime)),
        };
        let tree = TypeTree::from_shape(formal.shape.as_ref().unwrap());
        let caller = Interface::default();
        let actual = |byte, blocks: &Blocks| {
            let address = Address::Area {
                area: ParamArea::Db,
                byte,
                bit: 0,
            };
            composite_actual(&formal, Some(&tree), 98, address, &caller, blocks).unwrap()
        };
        let reported = |actual| {
            let call = Call {
                target: CallTarget::Block {
                    kind: BlockKind::Fc,
                    number: 5,
                },
                args: vec![Argument {
                    formal: "i_dt".into(),
                    actual,
                }],
                form: CallForm::Parameters,
            };
            sources.unnamed_composite(&call, &caller)
        };
        assert_eq!(actual(0, &blocks), staged_pointer(98, 0));
        assert_eq!(actual(0, &sources).to_string(), "DB98.STAT0.STAT1");
        assert_eq!(reported(actual(0, &sources)), None);
        assert_eq!(actual(2, &sources), staged_pointer(98, 2));
        assert_eq!(
            reported(actual(2, &sources)).as_deref(),
            Some("i_dt := P#DB98.DBX 2.0")
        );
    }

    /// One array static at DIB 4 as the ANY `(element, count)` stages it.
    #[test]
    fn an_array_static_is_named_for_the_head_its_name_compiles_to() {
        let named = |holds: DataType, head: DataType, count: u16| {
            let mut caller = Interface {
                instance_access: Some(InstanceAccess::Ar2Relative),
                ..Interface::default()
            };
            caller.members.push(MemberSlot {
                space: MemberSpace::Instance,
                root: "s".into(),
                byte: 4,
                bit: None,
                ty: DataType::Array,
                size: 10,
                depth: 1,
                array: Some(ArrayShape {
                    dims: vec![Bounds {
                        lower: 1,
                        upper: 10,
                    }],
                    element: holds,
                    element_size: 1,
                    header: 0,
                    element_shape: None,
                }),
                placeholder: String::new(),
                path: "s.arr".into(),
                named: true,
                of_instance: None,
                recorded: false,
                tree: None,
            });
            let any = StagedAny {
                element: head.code(),
                count,
                db: StagedDb::Instance,
                address: Address::Area {
                    area: ParamArea::Di,
                    byte: 4,
                    bit: 0,
                },
            };
            instance_any(&any, &caller)
        };
        let arr = Some(Operand::Symbol("s.arr".into()));
        assert_eq!(named(DataType::Byte, DataType::Byte, 10), arr);
        assert_eq!(named(DataType::Char, DataType::Char, 10), arr);
        assert_eq!(named(DataType::Char, DataType::Byte, 10), None);
        assert_eq!(named(DataType::Byte, DataType::Char, 10), None);
        assert_eq!(named(DataType::Char, DataType::Char, 9), None);
    }

    /// An ARRAY OF CHAR is named with a BYTE head only when declaration
    /// text shows its path through a UDT and it is an instance member; a
    /// CHAR head is refused on that path, and no text keeps the old rule.
    #[test]
    fn a_char_array_inside_a_udt_is_named_only_with_text_evidence() {
        let named = |head: DataType, count: u16, byte: u16, udt_path: Option<bool>| {
            let mut caller = Interface {
                instance_access: Some(InstanceAccess::Ar2Relative),
                ..Interface::default()
            };
            caller.members.push(MemberSlot {
                space: MemberSpace::Instance,
                root: "s_msg".into(),
                byte: 4,
                bit: None,
                ty: DataType::Array,
                size: 10,
                depth: 1,
                array: Some(ArrayShape {
                    dims: vec![Bounds {
                        lower: 1,
                        upper: 10,
                    }],
                    element: DataType::Char,
                    element_size: 1,
                    header: 0,
                    element_shape: None,
                }),
                placeholder: "FIELD0".into(),
                path: "s_msg.body".into(),
                named: true,
                of_instance: None,
                recorded: false,
                tree: None,
            });
            if let Some(crossed) = udt_path {
                caller.text_udts.insert(
                    "s_msg".into(),
                    BTreeMap::from([(String::new(), crossed), ("FIELD0".into(), crossed)]),
                );
            }
            let any = StagedAny {
                element: head.code(),
                count,
                db: StagedDb::Instance,
                address: Address::Area {
                    area: ParamArea::Di,
                    byte,
                    bit: 0,
                },
            };
            instance_any(&any, &caller)
        };
        let arr = Some(Operand::Symbol("s_msg.body".into()));
        assert_eq!(named(DataType::Byte, 10, 4, Some(true)), arr);
        assert_eq!(named(DataType::Char, 10, 4, Some(true)), None);
        assert_eq!(named(DataType::Byte, 10, 4, Some(false)), None);
        assert_eq!(named(DataType::Char, 10, 4, Some(false)), arr);
        assert_eq!(named(DataType::Byte, 10, 4, None), None);
        assert_eq!(named(DataType::Char, 10, 4, None), arr);
        // A wrong count or an address in the middle of the array is not named.
        assert_eq!(named(DataType::Byte, 9, 4, Some(true)), None);
        assert_eq!(named(DataType::Char, 9, 4, None), None);
        assert_eq!(named(DataType::Byte, 10, 5, Some(true)), None);
    }

    /// A DB whose declaration text says its CHAR array lies inside a UDT
    /// names it for a BYTE head, and keeps the CHAR pointer for a CHAR head.
    #[test]
    fn a_db_udt_origin_char_array_is_named_only_for_byte() {
        let mut contents = crate::db_values::fixtures::cat_nest2_db6();
        for member in &mut contents.members {
            member.udt_path = Some(true);
        }
        let ch = contents
            .members
            .iter()
            .find(|member| member.path == "ch")
            .expect("ch member");
        let (byte, size) = (ch.byte as u16, ch.size as u16);
        let mut blocks = Blocks::default();
        blocks.insert_data_block(6, crate::blocks::DbMembers::Declared(contents.members));
        let staged = |head: DataType| StagedAny {
            element: head.code(),
            count: size,
            db: StagedDb::Number(6),
            address: Address::Area {
                area: ParamArea::Db,
                byte,
                bit: 0,
            },
        };
        assert_eq!(
            any_actual(&staged(DataType::Byte), &Interface::default(), &blocks),
            Some(Operand::DbMember {
                db: 6,
                path: "ch".into(),
                bit_address: u32::from(byte) * 8,
            })
        );
        assert_eq!(
            any_actual(&staged(DataType::Char), &Interface::default(), &blocks),
            Some(Operand::Any {
                pointer: Box::new(Operand::PointerTo(Box::new(Operand::Qualified {
                    db: 6,
                    inner: Box::new(Operand::Bit {
                        area: Area::Db,
                        byte,
                        bit: 0,
                    }),
                }))),
                ty: DataType::Char,
                count: size,
            })
        );
    }

    #[test]
    fn a_block_fb_any_uses_an_area_less_pointer_as_the_block_number() {
        let address = Address::staged(&Operand::Pointer {
            area: None,
            byte: 17,
            bit: 7,
        })
        .expect("an area-less pointer stages as its bit address");
        assert_eq!(address, Address::Bits(143));
        let any = StagedAny {
            element: 0x17,
            count: 1,
            db: StagedDb::Number(0),
            address,
        };
        assert_eq!(
            any_actual(&any, &Interface::default(), &Blocks::default()),
            Some(Operand::Block {
                kind: BlockKind::Fb,
                number: 143,
            })
        );
        let wrong_count = StagedAny { count: 2, ..any };
        assert_eq!(
            any_actual(&wrong_count, &Interface::default(), &Blocks::default()),
            None
        );
    }

    #[test]
    fn an_any_count_is_a_word_and_a_negative_db_number_is_refused() {
        let actual = |count_value: i16, db_value: i16| {
            let head = Operand::Const(Constant::AnyHead(2));
            let count = Operand::Const(Constant::Int(count_value));
            let db = Operand::Const(Constant::Int(db_value));
            let pointer = Operand::Pointer {
                area: Some(Area::M),
                byte: 1,
                bit: 0,
            };
            let cell = |offset| match offset {
                0 => Some(&head),
                2 => Some(&count),
                4 => Some(&db),
                6 => Some(&pointer),
                _ => None,
            };
            pointer_or_any(
                DataType::Any,
                cell,
                &Interface::default(),
                &Blocks::default(),
            )
        };
        assert_eq!(
            actual(-31536, 0).map(|actual| actual.to_string()),
            Some("P#M 1.0 BYTE 34000".to_owned())
        );
        assert_eq!(actual(1, -2), None);
        assert_eq!(staged_db(&Operand::Const(Constant::Int(-2))), None);
    }
}
