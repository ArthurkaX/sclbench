//! The moves of ANY parameters (oracle lift131, lift133, lift134): the
//! compiler builds an ANY to an actual from constants, `L
//! DW#16#1005000A; T LD 16; L W#16#D84; T LW 20; L DW#16#84000000; T LD
//! 22` for `src := DB3460.arr` (lift131 FC 3463), an FB's static with the
//! instance's DB and AR2 moved to it, `L DINO; T LW 6; TAR2; + L#0; T LD
//! 8` (FB 3469), and copies one in three moves, `L LD 0; T LD 12; L LD
//! 4; T LD 16; L LW 8; T LW 20` (FC 3464), from an FC's ANY formal through
//! its parameter pointer, `L P##src; LAR1; L D [AR1,P#0.0]; T LD 2; ..`
//! (FC 3467), from an FB's own in its instance, `L DID [AR2,P#0.0]; ..`
//! (FB 3466).

use crate::frame::{AnyHeader, AnyPart, AnySlot, BlockType, Frame, Home};
use crate::machine::{AnyFrom, Cell, Place, PointerArea};
use sclbench_mc7::{
    AddressRegister, BlockKind, Constant, Instr, InstrKind, Operand, ParameterRef, Register, Width,
    mn,
};

/// The moves of one ANY, as one step.
pub(super) struct AnyMove {
    /// How many instructions it takes.
    pub(super) len: usize,
    pub(super) from: AnyFrom,
    pub(super) to: AnySlot,
}

/// An instruction of an ANY's moves.
#[derive(Debug, Clone, Copy)]
enum Token<'i> {
    /// `L DW#16#..`: the header or the area pointer.
    Dword(u32),
    /// `L W#16#..`: the DB number.
    Word(u16),
    /// `L DINO`.
    InstanceDb,
    /// `TAR2`.
    InstanceAddress,
    /// `+ L#n`.
    Plus(i32),
    /// `L P##s`: the formal by its place among the formals.
    Pointer(usize),
    Lar1,
    /// `OPN DB n`: a store into a DB by its number, `T DB3478.DBD 0`, is
    /// the open and the store (lift133 FC 3479).
    OpenDb,
    Load(&'i Operand),
    Store(&'i Operand),
    Other,
}

impl<'i> Token<'i> {
    fn of(instruction: &'i Instr) -> Self {
        let InstrKind::Op { mnemonic, operand } = &instruction.kind else {
            return Token::Other;
        };
        match (*mnemonic, operand.as_ref()) {
            (mn!("L"), Some(Operand::Const(Constant::Dword(value)))) => Token::Dword(*value),
            (mn!("L"), Some(Operand::Const(Constant::Word(value)))) => Token::Word(*value),
            (mn!("L"), Some(Operand::Register(Register::Dino))) => Token::InstanceDb,
            (mn!("L"), Some(Operand::PointerTo(formal))) => match **formal {
                Operand::Parameter(ParameterRef::CallFormal { index }) => Token::Pointer(index),
                _ => Token::Other,
            },
            (mn!("L"), Some(operand)) => Token::Load(operand),
            (mn!("T"), Some(operand)) => Token::Store(operand),
            (mn!("+"), Some(Operand::Const(Constant::Dint(value)))) => Token::Plus(*value),
            (
                mn!("OPN"),
                Some(Operand::Block {
                    kind: BlockKind::Db,
                    ..
                }),
            ) => Token::OpenDb,
            (mn!("TAR2"), None) => Token::InstanceAddress,
            (mn!("LAR1"), None) => Token::Lar1,
            _ => Token::Other,
        }
    }
}

/// Where a built ANY points: a DB number and an area pointer, or the
/// FB's instance at AR2 moved by bits.
enum Pointed {
    Area {
        number: u16,
        pointer: u32,
    },
    Instance {
        bits: i32,
    },
    /// `L W#16#0; ..; L P##s`: an FC's formal by its place among the
    /// formals (lift229 FC 3907).
    Formal {
        index: usize,
    },
    /// `L DIW [AR2,P#n]; T LW; L DID [AR2,P#n+2]; T LD`: the pointer slot
    /// of an FB's ARRAY or STRUCT IN_OUT copied whole, by the window's
    /// tokens of its two loads (lblk1204b FB 32115).
    InOut {
        word: usize,
        dword: usize,
    },
}

/// The moves of an ANY found in the window: how many tokens they take,
/// what the ANY names and where it goes.
struct MoveMatch {
    tokens: usize,
    from: AnyFrom,
    to: AnySlot,
}

/// The three parts of an ANY, each by the byte of the ANY it moves and
/// its width: a built one's header, DB number and area pointer, a copied
/// one's two double words and a word.
const BUILT: [(u16, Width); 3] = [(0, Width::Dword), (4, Width::Word), (6, Width::Dword)];
const COPIED: [(u16, Width); 3] = [(0, Width::Dword), (4, Width::Dword), (8, Width::Word)];

impl AnyMove {
    /// The moves of an ANY starting `instructions`, whose operands
    /// `qualify` resolves by their place in the window.
    pub(super) fn of(
        instructions: &[Instr],
        qualify: impl Fn(usize, &Operand) -> Option<Operand>,
        frame: &Frame<'_>,
    ) -> Option<Self> {
        let (places, window): (Vec<_>, Vec<_>) = instructions
            .iter()
            .take(20)
            .map(Token::of)
            .enumerate()
            .filter(|(_, token)| !matches!(token, Token::OpenDb))
            .unzip();
        let qualify = |token: usize, operand: &Operand| qualify(places[token], operand);
        let found = AnyMove::built(&window, &qualify, frame)
            .or_else(|| AnyMove::copied(&window, &qualify, frame))?;
        Some(AnyMove {
            len: places[found.tokens - 1] + 1,
            from: found.from,
            to: found.to,
        })
    }

    /// The DB a built ANY names, whatever it is stored to: the frame
    /// declares its members before lowering resolves the ANY (lift133 FC
    /// 3479 builds one in an instance DB, `T DB3478.DBD 0; T DBW 4`).
    pub(super) fn db(instructions: &[Instr]) -> Option<u16> {
        let window = instructions
            .iter()
            .take(8)
            .map(Token::of)
            .filter(|token| !matches!(token, Token::OpenDb))
            .take(6)
            .collect::<Vec<_>>();
        match *window {
            [
                Token::Dword(header),
                Token::Store(_),
                Token::Word(number),
                Token::Store(_),
                Token::Dword(pointer),
                Token::Store(_),
            ] => {
                AnyHeader::of(header)?;
                match area_home(number, pointer)? {
                    Home::Db(number) => Some(number),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    /// The DB an ANY built at run time names: its number stored before
    /// the area pointer is marked a DB's, `L W#16#EFD; T LW 6; L LD 12;
    /// OD DW#16#84000000` (oracle lift213 FC 3839); the header may come
    /// between them.
    pub(super) fn indexed_db(instructions: &[Instr]) -> Option<u16> {
        let [first, second, rest @ ..] = instructions else {
            return None;
        };
        let (Token::Word(number), Token::Store(_)) = (Token::of(first), Token::of(second)) else {
            return None;
        };
        let marks = |instruction: &Instr| {
            matches!(&instruction.kind, InstrKind::Op {
                mnemonic: mn!("OD"),
                operand: Some(Operand::Const(Constant::Dword(pointer))),
            } if PointerArea::of(*pointer) == Some(PointerArea::Db))
        };
        (number != 0 && rest.iter().take(6).any(marks)).then_some(number)
    }

    /// An ANY built from constants. With Scl_CreateDebugInfo the compiler
    /// loads an element by a constant subscript before it builds the ANY
    /// to it, `L DB3901.DBW 2; L DW#16#10050001; ..` for `DB3901.one[0]`,
    /// where the whole `one : ARRAY[0..0] OF INT` has no load (oracle
    /// lift228h FC 3903): the load names the element.
    fn built(
        window: &[Token<'_>],
        qualify: &impl Fn(usize, &Operand) -> Option<Operand>,
        frame: &Frame<'_>,
    ) -> Option<MoveMatch> {
        if let [Token::Load(loaded), ..] = *window
            && let Some(found) = Self::constants(window, Some(loaded), qualify, frame)
        {
            return Some(found);
        }
        Self::constants(window, None, qualify, frame)
    }

    /// The moves of an ANY built from constants, after the load of the
    /// element it names when `loaded` is that load's operand.
    fn constants(
        window: &[Token<'_>],
        loaded: Option<&Operand>,
        qualify: &impl Fn(usize, &Operand) -> Option<Operand>,
        frame: &Frame<'_>,
    ) -> Option<MoveMatch> {
        let skip = usize::from(loaded.is_some());
        let (len, header, pointed, stores) = constant_build(window.get(skip..)?)?;
        let header = AnyHeader::of(header)?;
        let place = match (&pointed, loaded) {
            (&Pointed::Formal { index }, None) => frame.any_formal(header, index)?,
            (&Pointed::InOut { word, dword }, None) => {
                let (Token::Load(w), Token::Load(d)) = (window[word + skip], window[dword + skip])
                else {
                    return None;
                };
                let word = qualify(word + skip, w)?;
                let dword = qualify(dword + skip, d)?;
                frame.any_in_out(header, &word, &dword)?
            }
            (Pointed::InOut { .. }, Some(_)) => return None,
            (Pointed::Formal { .. }, Some(_)) => return None,
            (_, Some(loaded)) => {
                let (home, bit) = pointed.at(frame)?;
                frame.any_loaded_element(header, home, bit, &qualify(0, loaded)?)?
            }
            (_, None) => {
                let (home, bit) = pointed.at(frame)?;
                frame.any_actual(header, home, bit)?
            }
        };
        let stores = stores.map(|(at, operand)| (at + skip, operand));
        Some(MoveMatch {
            tokens: len + skip,
            from: AnyFrom::Place(place),
            to: slot(stores, BUILT, qualify, frame)?,
        })
    }

    /// An ANY copied in three moves, from the variable or scratch bytes
    /// holding one or from an FC's ANY formal.
    fn copied(
        window: &[Token<'_>],
        qualify: &impl Fn(usize, &Operand) -> Option<Operand>,
        frame: &Frame<'_>,
    ) -> Option<MoveMatch> {
        let mut at = 0;
        let mut formals = Vec::new();
        let mut loads = Vec::new();
        let mut stores = Vec::new();
        for _ in COPIED {
            if let [Token::Pointer(index), Token::Lar1, ..] = window[at..] {
                formals.push(index);
                at += 2;
            }
            let [Token::Load(load), Token::Store(store), ..] = window[at..] else {
                return None;
            };
            loads.push((at, load));
            stores.push((at + 1, store));
            at += 2;
        }
        let from = match formals.as_slice() {
            [] => match slot(loads.try_into().ok()?, COPIED, qualify, frame)? {
                AnySlot::Var(var) => AnyFrom::Place(Place::Cell(Cell::Var(var))),
                AnySlot::Scratch(byte) => AnyFrom::Scratch(byte),
            },
            &[index, second, third] if index == second && index == third => {
                through_pointer(&loads)?;
                AnyFrom::Place(Place::Cell(Cell::Var(any_formal(index, frame)?)))
            }
            _ => return None,
        };
        Some(MoveMatch {
            tokens: at,
            from,
            to: slot(stores.try_into().ok()?, COPIED, qualify, frame)?,
        })
    }
}

impl Pointed {
    /// The home and bit address it points at: area V is the caller's
    /// temporaries, which the callee reaches through it, area DB a DB's.
    fn at(&self, frame: &Frame<'_>) -> Option<(Home, u32)> {
        match *self {
            Pointed::Area { number, pointer } => {
                Some((area_home(number, pointer)?, pointer & 0x00FF_FFFF))
            }
            Pointed::Instance { bits } if frame.block == BlockType::Fb => {
                Some((Home::Instance, u32::try_from(bits).ok()?))
            }
            Pointed::Instance { .. } | Pointed::Formal { .. } | Pointed::InOut { .. } => None,
        }
    }
}

/// The home of an area pointer with DB `number`.
fn area_home(number: u16, pointer: u32) -> Option<Home> {
    const V: u32 = 0x87;
    const DB: u32 = 0x84;
    match (number, pointer >> 24) {
        (0, V) => Some(Home::Local),
        (number, DB) if number != 0 => Some(Home::Db(number)),
        _ => None,
    }
}

/// The ANY that three moves read or write, by their operands at their
/// places in the window.
fn slot(
    operands: [(usize, &Operand); 3],
    parts: [(u16, Width); 3],
    qualify: &impl Fn(usize, &Operand) -> Option<Operand>,
    frame: &Frame<'_>,
) -> Option<AnySlot> {
    let qualified = operands
        .iter()
        .map(|&(at, operand)| qualify(at, operand))
        .collect::<Option<Vec<_>>>()?;
    let parts = qualified
        .iter()
        .zip(parts)
        .map(|(operand, (byte, width))| AnyPart {
            operand,
            byte,
            width,
        })
        .collect::<Vec<_>>();
    frame.any_slot(&parts)
}

/// Whether the loads read the ANY AR1 points at, `L D [AR1,P#0.0]; ..; L
/// W [AR1,P#8.0]`.
fn through_pointer(loads: &[(usize, &Operand)]) -> Option<()> {
    let read = loads
        .iter()
        .zip(COPIED)
        .all(|(&(_, operand), (byte, width))| {
            *operand
                == Operand::RegisterIndirect {
                    area: None,
                    width,
                    register: AddressRegister::Ar1,
                    byte,
                    bit: 0,
                }
        });
    read.then_some(())
}

/// The FC's ANY formal at `index` among its formals.
fn any_formal(index: usize, frame: &Frame<'_>) -> Option<usize> {
    let var = frame.formal_at(index)?;
    (frame.block == BlockType::Fc && frame.is_any(var)).then_some(var)
}

/// The moves that build an ANY from constants: their number, the header's
/// double word, the place the area pointer names, and the store of each of
/// the header's parts at its token.
type ConstantBuild<'o> = (usize, u32, Pointed, [(usize, &'o Operand); 3]);

fn constant_build<'o>(window: &[Token<'o>]) -> Option<ConstantBuild<'o>> {
    use Token::{Dword, InstanceAddress, InstanceDb, Load, Plus, Pointer, Store, Word};
    match *window {
        [
            Dword(header),
            Store(first),
            Word(number),
            Store(second),
            Dword(pointer),
            Store(third),
            ..,
        ] => Some((
            6,
            header,
            Pointed::Area { number, pointer },
            [(1, first), (3, second), (5, third)],
        )),
        [
            Dword(header),
            Store(first),
            Word(0),
            Store(second),
            Pointer(index),
            Store(third),
            ..,
        ] => Some((
            6,
            header,
            Pointed::Formal { index },
            [(1, first), (3, second), (5, third)],
        )),
        [
            Dword(header),
            Store(first),
            InstanceDb,
            Store(second),
            InstanceAddress,
            Plus(bits),
            Store(third),
            ..,
        ] => Some((
            7,
            header,
            Pointed::Instance { bits },
            [(1, first), (3, second), (6, third)],
        )),
        [
            Dword(header),
            Store(first),
            Load(_),
            Store(second),
            Load(_),
            Store(third),
            ..,
        ] => Some((
            6,
            header,
            Pointed::InOut { word: 2, dword: 4 },
            [(1, first), (3, second), (5, third)],
        )),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frame::Memory;

    /// The DB number and area pointer of a built ANY (lift131 FC 3463,
    /// lift133 FC 3479): area V with no DB is the caller's L, area DB
    /// needs a number; any other pairing is no ANY the compiler builds.
    #[test]
    fn homes() {
        let cases: &[(u16, u32, Option<Home>)] = &[
            (0, 0x8700_0000, Some(Home::Local)),
            (0xD84, 0x8400_0000, Some(Home::Db(0xD84))),
            (0xD8E, 0x8400_0280, Some(Home::Db(0xD8E))),
            (0, 0x8400_0000, None),
            (0xD84, 0x8700_0000, None),
            (0, 0x8300_0000, None),
        ];
        for &(number, pointer, expected) in cases {
            let home = area_home(number, pointer);
            assert_eq!(home, expected, "{number} {pointer:#010X}");
        }
    }

    /// The area ORed into a computed bit address, `OD DW#16#84000000` for
    /// a DB element (oracle lift213 FC 3839) and `OD DW#16#87000000` for
    /// one in the caller's L (FC 3840), and absolute I/Q/M actuals (lift400).
    /// A constant with address bits is a whole pointer, no area mask.
    #[test]
    fn area_pointers() {
        let cases: &[(u32, Option<PointerArea>)] = &[
            (0x8400_0000, Some(PointerArea::Db)),
            (0x8700_0000, Some(PointerArea::Local)),
            (0x8100_0000, Some(PointerArea::Memory(Memory::I))),
            (0x8200_0000, Some(PointerArea::Memory(Memory::Q))),
            (0x8300_0000, Some(PointerArea::Memory(Memory::M))),
            (0x8000_0000, None),
            (0x8400_0040, None),
        ];
        for &(constant, expected) in cases {
            assert_eq!(PointerArea::of(constant), expected, "{constant:#010X}");
        }
    }
}
