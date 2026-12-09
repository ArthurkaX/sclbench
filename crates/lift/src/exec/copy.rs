//! Whole copies: `x := y` of a STRUCT, an element of an ARRAY OF STRUCT
//! or a DATE_AND_TIME is a double word move per four bytes at the same
//! offsets of both, a word move for the last two (frame/chunk.rs). A
//! DATE_AND_TIME's two halves: `t := a` in an FB is `L DID [AR2,P#0.0];
//! T LD 0; L DID [AR2,P#4.0]; T LD 4` (oracle lift157 FB 3630); a literal
//! is two constants (FC 3631). An element by a variable subscript keeps its
//! pointer in AR1 for every move and saves it between them, `TAK; T LD 6;
//! TAK` (lift176 FC 3707); a store into one loads the value before the
//! pointer, `L DBW 8; TAK; LAR1; TAK; T DBW [AR1,P#0.0]`.
//!
//! A move may also be a statement of its own, a member copied into a
//! member: it is emitted as one, and the run of them that ends the whole
//! becomes the copy of the whole, which the compiler compiles alike.

use super::{Machine, Uses, Value, ValueId, array::Subscript, scratch::bytes, state::State};
use crate::{
    ast::{Expr, Stmt, Subscripts},
    date_time::DateAndTime,
    error::Reason,
    frame::{Home, Part, Shape, StructView, ViewLayout, ViewShape, Whole, WholeOf},
    machine::{Bits, Cell, Chunk, ChunkAt, Literal, Space, TextCell, TextPart, TextRef, Ty},
};
use sclbench_mc7::Width;

/// Where a word or double word the code moves lies: at an address, or at
/// a displacement from the pointer in AR1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Spot {
    home: Home,
    at: SpotAt,
    width: Width,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SpotAt {
    Direct(u16),
    Pointer { pointer: ValueId, displacement: u16 },
}

impl Spot {
    /// The bytes from `start` to this spot, in the same home by the same
    /// pointer.
    fn after(self, start: Spot) -> Option<u16> {
        if self.home != start.home {
            return None;
        }
        match (self.at, start.at) {
            (SpotAt::Direct(byte), SpotAt::Direct(first)) => byte.checked_sub(first),
            (
                SpotAt::Pointer {
                    pointer,
                    displacement,
                },
                SpotAt::Pointer {
                    pointer: first_pointer,
                    displacement: first,
                },
            ) if pointer == first_pointer => displacement.checked_sub(first),
            _ => None,
        }
    }
}

/// A value loaded from a spot, while nothing was stored since.
#[derive(Debug, Clone, Copy)]
pub(super) struct Piece {
    spot: Spot,
    stamp: u32,
}

/// The moves of a whole copy so far.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct PendingCopy {
    source: Origin,
    target: Spot,
    moved_bytes: u16,
    /// The statements before the copy.
    first_stmt: usize,
    /// The statements the moves made, each a member copied.
    emitted: usize,
    /// Every move so far was one of those statements, which stand when
    /// no whole is filled.
    as_statements: bool,
    /// The wholes the moves may copy, the smallest first.
    pairs: Vec<Pair>,
    /// The code's address sum told the STRUCT's own copy (`Told::Whole`).
    whole_told: bool,
}

impl PendingCopy {
    /// After the first move, a statement of its own or not.
    fn new(
        source: Origin,
        target: Spot,
        first_stmt: usize,
        emitted: bool,
        pairs: Vec<Pair>,
        whole_told: bool,
    ) -> Self {
        PendingCopy {
            source,
            target,
            moved_bytes: bytes(target.width),
            first_stmt,
            emitted: usize::from(emitted),
            as_statements: emitted,
            pairs,
            whole_told,
        }
    }

    /// Takes the move from `source` into `target` when it is the next of
    /// the copy: the next bytes of both, from where the first move read and
    /// wrote, with no statement in between, and some whole still fits.
    fn try_continue(&mut self, source: &Origin, target: Spot, stmts: usize) -> bool {
        let moved = self.moved_bytes;
        let next = target.after(self.target) == Some(moved)
            && stmts == self.first_stmt + self.emitted
            && match (&self.source, source) {
                (Origin::Spot(first), Origin::Spot(spot)) => {
                    spot.after(*first) == Some(moved) && spot.width == target.width
                }
                (Origin::Literal(dwords), Origin::Literal(more)) => {
                    more.len() == 1 && usize::from(moved) == dwords.len() * 4
                }
                _ => false,
            };
        let fits = |pair: &Pair| pair.takes_next(moved, target.width);
        if !next || !self.pairs.iter().any(fits) {
            return false;
        }
        self.pairs.retain(fits);
        if let (Origin::Literal(dwords), Origin::Literal(more)) = (&mut self.source, source) {
            dwords.extend(more);
        }
        true
    }

    /// Counts a move after the first.
    fn moved(&mut self, width: Width, emitted: bool) {
        if emitted {
            self.emitted += 1;
        } else {
            self.as_statements = false;
        }
        self.moved_bytes += bytes(width);
    }

    /// A single move that is a statement of its own stays that statement:
    /// a STRUCT of one member written whole compiles with more local data
    /// than the member's copy (oracle lift51c FB 2521, `hist[1].v :=
    /// hist[0].v`).
    fn keeps_single_statement(&self) -> bool {
        !self.whole_told && self.as_statements && self.moved_bytes == bytes(self.target.width)
    }

    /// The whole the moves have filled.
    fn filled(&self) -> Option<&Pair> {
        if self.keeps_single_statement() {
            return None;
        }
        self.pairs
            .iter()
            .find(|pair| pair.bytes == self.moved_bytes)
    }

    /// After the copy of the filled whole replaced the moves' statements:
    /// still open for a larger whole at the same place, a STRUCT starting
    /// with a STRUCT, with that copy as its one statement.
    fn reopened(self) -> Option<Self> {
        self.pairs
            .iter()
            .any(|larger| larger.bytes > self.moved_bytes)
            .then_some(PendingCopy {
                emitted: 1,
                as_statements: true,
                ..self
            })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Origin {
    Spot(Spot),
    /// The double words of a DATE_AND_TIME literal.
    Literal(Vec<u32>),
}

/// A whole the moves copy into another of its type; no source for a
/// literal.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Pair {
    source: Option<Side>,
    target: Side,
    bytes: u16,
}

impl Pair {
    /// Whether a first move of `width` may start a whole of `bytes`.
    fn starts(bytes: u16, width: Width) -> bool {
        Pair::fits(bytes, 0, width)
    }

    /// Whether a move of `width` after `moved` bytes stays in the whole: a
    /// double word anywhere, a word only as its last two bytes or before
    /// the odd last byte of a BOOL or BYTE array, which a byte move ends
    /// (oracle lift415b FB9962: `L LW 2; T DIW [AR2,P#4.0]; L LB 4; T DIB
    /// [AR2,P#6.0]`).
    fn takes_next(&self, moved: u16, width: Width) -> bool {
        Pair::fits(self.bytes, moved, width)
    }

    fn fits(bytes: u16, moved: u16, width: Width) -> bool {
        let left = bytes.saturating_sub(moved);
        match width {
            Width::Dword => left >= 4,
            Width::Word => left == 2 || left == 3,
            Width::Byte => left == 1,
            Width::Bit => false,
        }
    }
}

/// A whole and the subscripts of its element: constants by its address,
/// or from the pointer.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Side {
    whole: Whole,
    subscripts: Vec<Subscript>,
}

impl Machine<'_> {
    /// A STRING element part can also be a word of a whole-array copy
    /// (lift374 FC8940): it is a chunk only while that copy is open.
    pub(super) fn in_copy(&self, state: &State, cell: Cell) -> Cell {
        match cell {
            Cell::Text(text) if state.copy.is_some() => {
                self.text_chunk(text).map_or(cell, Cell::Chunk)
            }
            _ => cell,
        }
    }

    /// The double word over a STRING's header moved into another's, `L
    /// DBD 70; T DBD 60` first in a STRUCT copied whole: a STRING
    /// assignment moves its payload from byte 1, never the header's double
    /// word, so these are chunks of the STRUCT's copy (oracle lstc1204b
    /// FC36930, `s1 := s2` with `tag` first).
    fn head_pair(&mut self, state: &State, cell: Cell, value: ValueId) -> (Cell, ValueId) {
        let (Cell::Text(target), Value::Text(source)) = (cell, &self.nodes[value].value) else {
            return (cell, value);
        };
        if target.part != TextPart::Head || source.cell.part != TextPart::Head {
            return (cell, value);
        }
        let source = source.cell;
        match (self.text_chunk(target), self.text_chunk(source)) {
            (Some(to), Some(from)) => {
                let moved = self.load_chunk(state, from);
                self.note_piece(state, Cell::Chunk(from), moved);
                (Cell::Chunk(to), moved)
            }
            _ => (cell, value),
        }
    }

    fn text_chunk(&self, text: TextCell) -> Option<Chunk> {
        let (home, at) = match text.owner {
            TextRef::Element(element) => self.frame.element_spot(element)?,
            // A STRING member of a STRUCT the copy moves whole (oracle
            // mega11 FC204: the double words over `tag` of `u1 := u2`).
            TextRef::Var(var) => {
                let (home, byte) = self.frame.text_spot(var)?;
                (home, ChunkAt::Direct(byte))
            }
        };
        let (offset, width) = match text.part {
            TextPart::Header => (0, Width::Word),
            TextPart::Head => (0, Width::Dword),
            TextPart::Payload { width } => (1, width),
            TextPart::Chars { first, width } => (u16::from(first) + 1, width),
            TextPart::Max | TextPart::Len => return None,
        };
        let at = match at {
            ChunkAt::Direct(byte) => ChunkAt::Direct(byte.checked_add(offset)?),
            ChunkAt::Pointer(byte) => ChunkAt::Pointer(byte.checked_add(offset)?),
        };
        Some(Chunk {
            home,
            at,
            width,
            absolute: None,
        })
    }

    /// Notes where a loaded value lies, for a copy it may start or continue.
    pub(super) fn note_piece(&mut self, state: &State, cell: Cell, value: ValueId) {
        if let Some(spot) = self.cell_spot(state, cell) {
            let stamp = self.next_version;
            self.pieces.insert(value, Piece { spot, stamp });
        }
    }

    /// `L` of a chunk: the absolute address the lowering knew, else a
    /// value only a whole copy reads.
    pub(super) fn load_chunk(&mut self, state: &State, chunk: Chunk) -> ValueId {
        if let Some(through) = chunk.absolute
            && let Ok(value) = self.load_through(state, through)
        {
            return value;
        }
        let ty = Bits::of_width(chunk.width).map_or(Ty::Bits(Bits::DWord), Ty::Bits);
        self.value(Value::Chunk(chunk), ty)
    }

    /// `L` of an element by a pointer no element of its arrays fits: an
    /// element of an ARRAY OF STRUCT the pointer addresses whole, read as
    /// a chunk of it (`L DBD [AR1,P#0.0]` of `tab[i]`, oracle lift176 FC
    /// 3707).
    pub(super) fn whole_element(&mut self, state: &State, cell: Cell) -> Option<ValueId> {
        let Cell::Element(element) = cell else {
            return None;
        };
        let (home, ChunkAt::Pointer(displacement)) = self.frame.element_spot(element)? else {
            return None;
        };
        let width = self
            .frame
            .array(element.array)?
            .kind()?
            .value()?
            .scratch_width()?;
        let pointer = self.copy_pointer(state, state.ar1?);
        let spot = Spot {
            home,
            at: SpotAt::Pointer {
                pointer,
                displacement,
            },
            width,
        };
        // Or a chunk of an element of an ARRAY OF STRUCT view over the
        // variable the pointer's displacement names, which the copy tells
        // (oracle lift407 FB9998: DID into the view over a DWORD array).
        if self.sides(spot).is_empty() && self.frame.struct_view_base(home, displacement).is_none()
        {
            return None;
        }
        let chunk = Chunk {
            home,
            at: ChunkAt::Pointer(displacement),
            width,
            absolute: None,
        };
        Some(self.load_chunk(state, chunk))
    }

    /// `T`: a move of a whole copy, a statement, or a spill.
    pub(super) fn transfer_cell(
        &mut self,
        state: &mut State,
        cell: Cell,
        value: ValueId,
        stmts: &mut Vec<Stmt>,
    ) -> Result<(), Reason> {
        if let Cell::Scratch { offset, width } = cell {
            return self.spill(state, offset, width, value);
        }
        let cell = self.in_copy(state, cell);
        let cell = self.element_as_text(state, cell).unwrap_or(cell);

        let (cell, value) = self.head_pair(state, cell, value);
        if let Cell::Text(text) = cell {
            return self.transfer_text(state, text, value, stmts);
        }
        let target = self.cell_spot(state, cell);
        let source = self.moved(value);
        if let (Some(target), Some(source)) = (target, &source)
            && let Some(copy) = state
                .copy
                .take_if(|copy| copy.try_continue(source, target, stmts.len()))
        {
            return self.move_more(state, copy, cell, value, target, stmts);
        }
        self.end_copy(state)?;
        self.start_copy(state, cell, value, source.zip(target), stmts)
    }

    /// The first move of a copy, or a statement alone.
    fn start_copy(
        &mut self,
        state: &mut State,
        cell: Cell,
        value: ValueId,
        spots: Option<(Origin, Spot)>,
        stmts: &mut Vec<Stmt>,
    ) -> Result<(), Reason> {
        let pairs = spots
            .as_ref()
            .map(|(source, target)| self.pairs(source, *target))
            .unwrap_or_default();
        let first_stmt = stmts.len();
        let emitted = self.scalar(cell, value)
            && match self.transfer_scalar(state, cell, value, stmts) {
                Ok(()) if stmts.len() == first_stmt + 1 => true,
                Ok(()) => return Ok(()),
                Err(reason) if pairs.is_empty() || stmts.len() != first_stmt => {
                    return Err(reason);
                }
                Err(_) => false,
            };
        // Unoptimized code with debug info tells a STRUCT of one member
        // copied whole from its member's copy by the order of the last
        // address sum: the whole copy adds the zero offset with the
        // variable part first (`L LD 2; L L#0; +D`), the member's copy with
        // the constant first (oracle lreal1204m FC38717 against FC38718,
        // and FC38725 against FC38726; lreal1204 FC38551, FC38569).
        let mut whole_told = false;
        if emitted
            && self.unoptimized
            && self.debug_info
            && self.holds_one_member(&pairs, target_width(&spots))
        {
            match self.address_sum_order(state) {
                Some(Told::Whole) => whole_told = true,
                Some(Told::Member) => {}
                None => return Err(Reason::SingleMember),
            }
        }
        let clash = if pairs.is_empty() {
            self.names_differ(spots.as_ref())
        } else {
            None
        };
        let clashed = clash.is_some();
        if emitted && clashed {
            self.renamed = clash;
        }
        if !emitted && pairs.is_empty() && (clashed || self.within_renamed(spots.as_ref())) {
            return Err(Reason::StructNames);
        }
        let Some((source, target)) = spots.filter(|_| !pairs.is_empty()) else {
            return if emitted { Ok(()) } else { Err(Reason::Mixed) };
        };
        let copy = PendingCopy::new(source, target, first_stmt, emitted, pairs, whole_told);
        self.complete(state, copy, stmts)
    }

    /// The next move of `copy`, which the state no longer holds.
    fn move_more(
        &mut self,
        state: &mut State,
        mut copy: PendingCopy,
        cell: Cell,
        value: ValueId,
        target: Spot,
        stmts: &mut Vec<Stmt>,
    ) -> Result<(), Reason> {
        let before = stmts.len();
        let emitted = copy.as_statements
            && self.scalar(cell, value)
            && matches!(
                self.transfer_scalar(state, cell, value, stmts),
                Ok(()) if stmts.len() == before + 1
            );
        copy.moved(target.width, emitted);
        self.complete(state, copy, stmts)
    }

    /// The copy of the whole the moves have filled, in place of the
    /// members' statements; it stays open for a larger whole at the same
    /// place, a STRUCT starting with a STRUCT.
    fn complete(
        &mut self,
        state: &mut State,
        copy: PendingCopy,
        stmts: &mut Vec<Stmt>,
    ) -> Result<(), Reason> {
        let Some(pair) = copy.filled().cloned() else {
            state.copy = Some(copy);
            return Ok(());
        };
        stmts.truncate(copy.first_stmt);
        state.instance_args.retain(|arg| arg.stmt < copy.first_stmt);
        let mut uses = Uses::new();
        for side in pair.source.iter().chain([&pair.target]) {
            self.declare_view(&side.whole);
        }
        let target = self.side_expr(state, &pair.target, &mut uses)?;
        let value = match (&pair.source, &copy.source) {
            (Some(side), _) => self.side_expr(state, side, &mut uses)?,
            (None, Origin::Literal(dwords)) => match dwords[..] {
                [high, low] => {
                    Expr::DateAndTime(DateAndTime::of_dwords(high, low).ok_or(Reason::Mixed)?)
                }
                _ => return Err(Reason::Mixed),
            },
            (None, Origin::Spot(_)) => return Err(Reason::Mixed),
        };
        self.push(state, Stmt::Assign { target, value }, uses, stmts)?;
        for var in self.frame.whole_vars(&pair.target.whole.of) {
            self.store(state, var);
        }
        if let WholeOf::Var(var) = pair.target.whole.of {
            let source = match pair.source.as_ref().map(|side| &side.whole.of) {
                Some(&WholeOf::Var(source)) => Some(source),
                _ => None,
            };
            self.instance_arg(state, var, source, stmts.len() - 1);
        }
        state.copy = copy.reopened();
        Ok(())
    }

    /// Declares the view a whole of a copy lies in, once per variable,
    /// layout and shape: `<base>_view` or `<base>_overlay`, numbered past a
    /// name taken.
    fn declare_view(&mut self, whole: &Whole) {
        let WholeOf::View { base, layout } = whole.of else {
            return;
        };
        self.view_name(base, layout, ViewShape::Whole(whole.shape.clone()));
    }

    /// The name of the view over `base` of `layout` and `shape`, declared
    /// on its first use.
    pub(super) fn view_name(
        &mut self,
        base: usize,
        layout: ViewLayout,
        shape: ViewShape,
    ) -> String {
        if let Some(view) = self.struct_view(base, layout, &shape) {
            return view.name.clone();
        }
        let kind = match layout {
            ViewLayout::Elements { .. } | ViewLayout::Indexed { padding: 0, .. } => "view",
            ViewLayout::Padded { .. } | ViewLayout::Indexed { .. } => "overlay",
        };
        let stem = format!("{}_{kind}", self.frame.name(base));
        let taken = |name: &str| {
            self.frame.has_name(name)
                || self
                    .views
                    .iter()
                    .any(|view| view.name.eq_ignore_ascii_case(name))
        };
        let name = (0..)
            .map(|n| match n {
                0 => stem.clone(),
                n => format!("{stem}{n}"),
            })
            .find(|name| !taken(name))
            .unwrap_or(stem);
        self.views.push(StructView {
            base,
            layout,
            shape,
            name: name.clone(),
        });
        name
    }

    /// The declared view over `base` a whole of `layout` and `shape` lies in.
    fn struct_view(
        &self,
        base: usize,
        layout: ViewLayout,
        shape: &ViewShape,
    ) -> Option<&StructView> {
        self.views
            .iter()
            .find(|view| view.base == base && view.layout.same_view(layout) && view.shape == *shape)
    }

    /// A statement or block edge ends the copy in progress, which must
    /// have been statements of its own.
    pub(super) fn end_copy(&self, state: &mut State) -> Result<(), Reason> {
        if state.text.is_some() || state.text_setup.is_some() || state.payload.is_some() {
            return Err(Reason::Text);
        }
        match state.copy.take() {
            Some(copy) if !copy.as_statements => Err(Reason::Mixed),
            _ => Ok(()),
        }
    }

    /// Which operand of the AR1 sum is the constant: the right one is the
    /// whole copy's order, the left one the member's.
    fn address_sum_order(&self, state: &State) -> Option<Told> {
        let Value::Arith { left, right, .. } = &self.nodes[state.ar1?].value else {
            return None;
        };
        let constant = |id: &ValueId| matches!(self.nodes[*id].value, Value::Const(_));
        match (constant(left), constant(right)) {
            (false, true) => Some(Told::Whole),
            (true, false) => Some(Told::Member),
            _ => None,
        }
    }

    /// Whether a pair is a STRUCT of exactly the `width` moved: one member.
    fn holds_one_member(&self, pairs: &[Pair], width: Option<Width>) -> bool {
        width.is_some_and(|width| {
            pairs.iter().any(|pair| {
                pair.bytes == bytes(width) && matches!(pair.target.whole.shape, Shape::Struct(_))
            })
        })
    }

    /// The bytes of a whole STRUCT of the target that a whole STRUCT of
    /// the source lies alike, which only their member names tell apart.
    fn names_differ(&self, spots: Option<&(Origin, Spot)>) -> Option<(Home, std::ops::Range<u16>)> {
        let (Origin::Spot(source), target) = spots? else {
            return None;
        };
        let SpotAt::Direct(start) = target.at else {
            return None;
        };
        if source.width != target.width {
            return None;
        }
        let sources = self.sides(*source);
        self.sides(*target).iter().find_map(|side| {
            let alike = matches!(side.whole.shape, Shape::Struct(_))
                && sources.iter().any(|source| {
                    source.whole.bytes == side.whole.bytes
                        && source.whole.shape != side.whole.shape
                        && source.whole.shape.same_layout(&side.whole.shape)
                });
            alike.then(|| (target.home, start..start + side.whole.bytes))
        })
    }

    /// Whether the target of a move that starts no copy lies inside the
    /// STRUCT an earlier move of this block stored by other names.
    fn within_renamed(&self, spots: Option<&(Origin, Spot)>) -> bool {
        let Some((_, target)) = spots else {
            return false;
        };
        let SpotAt::Direct(byte) = target.at else {
            return false;
        };
        self.renamed
            .as_ref()
            .is_some_and(|(home, span)| *home == target.home && span.contains(&byte))
    }

    /// The pairs of wholes a first move from `source` into `target` may
    /// start, each of one type, the smallest first; two of one size are
    /// ambiguous.
    fn pairs(&self, source: &Origin, target: Spot) -> Vec<Pair> {
        let targets = self.sides(target);
        let mut pairs = match source {
            Origin::Spot(source) if source.width == target.width => {
                let sources = self.sides(*source);
                let alike = |source: &Side, target: &Side| {
                    source.whole.bytes == target.whole.bytes
                        && source.whole.shape == target.whole.shape
                };
                let pairs = targets
                    .iter()
                    .flat_map(|target| {
                        sources
                            .iter()
                            .filter(|source| alike(source, target))
                            .map(|source| Pair {
                                source: Some(source.clone()),
                                target: target.clone(),
                                bytes: target.whole.bytes,
                            })
                    })
                    .collect::<Vec<_>>();
                if pairs.is_empty() {
                    self.viewed_pairs(*source, target, &sources, &targets)
                } else {
                    pairs
                }
            }
            Origin::Literal(_) if target.width == Width::Dword => targets
                .into_iter()
                .filter(|target| target.whole.shape == Shape::DateAndTime)
                .map(|target| Pair {
                    source: None,
                    bytes: target.whole.bytes,
                    target,
                })
                .collect(),
            Origin::Spot(_) | Origin::Literal(_) => Vec::new(),
        };
        // A STRUCT holding one ARRAY is both a STRUCT and that ARRAY of
        // one size: the STRUCT's pair is the copy (probe FC3699).
        let structs = pairs
            .iter()
            .filter(|pair| matches!(pair.target.whole.shape, Shape::Struct(_)))
            .map(|pair| pair.bytes)
            .collect::<Vec<_>>();
        pairs.retain(|pair| {
            !matches!(pair.target.whole.shape, Shape::Array(_)) || !structs.contains(&pair.bytes)
        });
        let sizes = pairs.iter().map(|pair| pair.bytes).collect::<Vec<_>>();
        pairs.retain(|pair| {
            Pair::starts(pair.bytes, target.width)
                && sizes.iter().filter(|&&bytes| bytes == pair.bytes).count() == 1
        });
        pairs.sort_by_key(|pair| pair.bytes);
        pairs
    }

    /// The pairs a copy makes with an `ARRAY OF STRUCT` AT view over the
    /// variable one side lies in, shaped like the STRUCT on the other:
    /// `dst := vw[1]` is `L LW 4; T DIW [AR2,P#16.0]` out of a DWORD at
    /// L 2.0 (oracle lift403e FB9961), and the other way round.
    fn viewed_pairs(
        &self,
        source: Spot,
        target: Spot,
        sources: &[Side],
        targets: &[Side],
    ) -> Vec<Pair> {
        let into_view = sources.iter().filter_map(|source| {
            Some(Pair {
                target: self.view_side(target, source.whole.bytes, &source.whole.shape)?,
                source: Some(source.clone()),
                bytes: source.whole.bytes,
            })
        });
        let out_of_view = targets.iter().filter_map(|target| {
            Some(Pair {
                source: Some(self.view_side(source, target.whole.bytes, &target.whole.shape)?),
                target: target.clone(),
                bytes: target.whole.bytes,
            })
        });
        let pairs = into_view.chain(out_of_view).collect::<Vec<_>>();
        if pairs.is_empty() {
            return self.view_to_view(source, target).into_iter().collect();
        }
        pairs
    }

    /// The pair of two views by variable subscripts whose pointers step by
    /// one element size: neither side declares the type, the lifter's
    /// STRUCT of the moves serves both (oracle lift407 FB9997: `L LD
    /// [AR1,P#0.0]; TAR1 LD 34; LAR1 LD 26; T DID [AR1,P#4.0]`).
    fn view_to_view(&self, source: Spot, target: Spot) -> Option<Pair> {
        let step = |spot: Spot| match spot.at {
            SpotAt::Pointer { pointer, .. } => match self.sum(pointer)?.terms[..] {
                [(_, factor)] => u16::try_from(factor / 8).ok().filter(|_| factor % 16 == 0),
                _ => None,
            },
            SpotAt::Direct(_) => None,
        };
        let bytes = step(source)?;
        if step(target)? != bytes {
            return None;
        }
        let shape = Shape::of_moves(bytes)?;
        Some(Pair {
            source: Some(self.view_side(source, bytes, &shape)?),
            target: self.view_side(target, bytes, &shape)?,
            bytes,
        })
    }

    /// The whole of a view over the variable `spot` lies in, shaped like
    /// `shape`: an element of an ARRAY OF STRUCT view when the variable
    /// holds whole elements from its start up to it, else the `value` of a
    /// STRUCT view padded to its even offset (oracle lift404 FB9980).
    fn view_side(&self, spot: Spot, bytes: u16, shape: &Shape) -> Option<Side> {
        let byte = match spot.at {
            SpotAt::Direct(byte) => byte,
            SpotAt::Pointer {
                pointer,
                displacement,
            } => return self.indexed_view_side(spot.home, pointer, displacement, bytes, shape),
        };
        let structured = matches!(*shape, Shape::Struct(_));
        if !(structured || matches!(*shape, Shape::Array(_))) || bytes == 0 {
            return None;
        }
        let base = self.frame.struct_view_base(spot.home, byte)?;
        if base.offset + bytes > base.bytes {
            return None;
        }
        let layout = match base.offset.is_multiple_of(bytes) && structured {
            true => ViewLayout::Elements {
                index: base.offset / bytes,
                count: base.bytes / bytes,
            },
            false if base.offset.is_multiple_of(2) => ViewLayout::Padded {
                padding: base.offset,
            },
            false => return None,
        };
        Some(Side {
            whole: Whole {
                of: WholeOf::View {
                    base: base.var,
                    layout,
                },
                bytes,
                shape: shape.clone(),
            },
            subscripts: Vec::new(),
        })
    }

    /// The element of an `ARRAY OF STRUCT` view by a variable subscript a
    /// pointer addresses, of `shape`: the displacement is the
    /// address of the variable the view covers, the pointer the subscript
    /// less the lower bound times the element's size plus the padding
    /// (oracle lift407 FB9995-FB9998, ViewLayout::Indexed).
    fn indexed_view_side(
        &self,
        home: Home,
        pointer: ValueId,
        displacement: u16,
        bytes: u16,
        shape: &Shape,
    ) -> Option<Side> {
        if !matches!(*shape, Shape::Struct(_)) || bytes == 0 {
            return None;
        }
        let sum = self.sum(pointer)?;
        let size = i64::from(bytes) * 8;
        let [(value, factor)] = sum.terms[..] else {
            return None;
        };
        if factor != size || !sum.based_in(home) {
            return None;
        }
        let lower = self.lower_bound(pointer);
        let base = self.frame.struct_view_base(home, displacement)?;
        let into = sum.constant + lower * size;
        if into % 8 != 0 {
            return None;
        }
        let padding = u16::try_from(into / 8 + i64::from(base.offset))
            .ok()
            .filter(|padding| padding % 2 == 0)?;
        let count = base.bytes.checked_sub(padding)? / bytes;
        if count == 0 {
            return None;
        }
        Some(Side {
            whole: Whole {
                of: WholeOf::View {
                    base: base.var,
                    layout: ViewLayout::Indexed {
                        padding,
                        lower: i16::try_from(lower).ok()?,
                        count,
                    },
                },
                bytes,
                shape: shape.clone(),
            },
            subscripts: vec![Subscript::Value(value)],
        })
    }

    /// The wholes starting at a spot, with their subscripts.
    fn sides(&self, spot: Spot) -> Vec<Side> {
        match spot.at {
            SpotAt::Direct(byte) => self
                .frame
                .wholes_at(spot.home, byte)
                .into_iter()
                .map(|whole| {
                    let subscripts = match &whole.of {
                        WholeOf::Item { subscripts, .. } => {
                            subscripts.iter().copied().map(Subscript::Const).collect()
                        }
                        WholeOf::Var(_) | WholeOf::Pointed(_) | WholeOf::View { .. } => Vec::new(),
                    };
                    Side { whole, subscripts }
                })
                .collect(),
            SpotAt::Pointer {
                pointer,
                displacement,
            } => {
                let Some(sum) = self.sum(pointer) else {
                    return Vec::new();
                };
                self.frame
                    .pointed(spot.home, displacement)
                    .into_iter()
                    .filter_map(|whole| {
                        let WholeOf::Pointed(record) = &whole.of else {
                            return None;
                        };
                        let subscripts = sum.subscripts_of(
                            record.home,
                            record.offset(),
                            &record.dims,
                            &record.factors,
                        )?;
                        Some(Side { whole, subscripts })
                    })
                    .collect()
            }
        }
    }

    fn side_expr(&self, state: &State, side: &Side, uses: &mut Uses) -> Result<Expr, Reason> {
        let record = match &side.whole.of {
            WholeOf::Var(var) => return Ok(Expr::Var(self.frame.name(*var).to_owned())),
            WholeOf::View { base, layout } => {
                let view = self
                    .struct_view(*base, *layout, &ViewShape::Whole(side.whole.shape.clone()))
                    .ok_or(Reason::Mixed)?;
                return Ok(match *layout {
                    ViewLayout::Elements { count: 1, .. } => Expr::Var(view.name.clone()),
                    ViewLayout::Elements { index, .. } => Expr::Index {
                        array: view.name.clone(),
                        groups: vec![Subscripts {
                            subscripts: vec![Expr::Int(i32::from(index))],
                            member: String::new(),
                        }],
                    },
                    ViewLayout::Padded { .. } => Expr::Var(format!("{}.value", view.name)),
                    ViewLayout::Indexed { padding, .. } => Expr::Index {
                        array: match padding {
                            0 => view.name.clone(),
                            _ => format!("{}.value", view.name),
                        },
                        groups: vec![Subscripts {
                            subscripts: self.side_subscripts(state, side, uses)?,
                            member: String::new(),
                        }],
                    },
                });
            }
            WholeOf::Item { record, .. } | WholeOf::Pointed(record) => record,
        };
        let subscripts = self.side_subscripts(state, side, uses)?;
        let member = match &record.part {
            Part::Element => String::new(),
            Part::DateAndTime(member) | Part::Array(member) | Part::Struct(member) => {
                member.clone()
            }
        };
        Ok(Expr::Index {
            array: self.frame.name(record.var).to_owned(),
            groups: record.groups(subscripts, member),
        })
    }

    fn side_subscripts(
        &self,
        state: &State,
        side: &Side,
        uses: &mut Uses,
    ) -> Result<Vec<Expr>, Reason> {
        side.subscripts
            .iter()
            .map(|subscript| match *subscript {
                Subscript::Const(constant) => Ok(Expr::Int(constant)),
                Subscript::Value(value) => self.subscript(&state.vars, value, uses),
            })
            .collect()
    }

    /// What a move stores: a value read from a spot, or a double word
    /// constant.
    fn moved(&self, value: ValueId) -> Option<Origin> {
        if let Value::Const(Literal::Bits {
            bits: Bits::DWord,
            value,
        }) = self.nodes[value].value
        {
            return Some(Origin::Literal(vec![value]));
        }
        let piece = self.pieces.get(&value)?;
        (piece.stamp == self.next_version).then_some(Origin::Spot(piece.spot))
    }

    /// Where a cell lies, when it is a word or double word at a known place.
    fn cell_spot(&self, state: &State, cell: Cell) -> Option<Spot> {
        let (home, at, width) = match cell {
            Cell::Var(var) => {
                let (home, byte) = self.frame.spot_of(var)?;
                let width = self.frame.value_ty(var)?.scratch_width()?;
                (home, ChunkAt::Direct(byte), width)
            }
            Cell::Element(element) => {
                let (home, at) = self.frame.element_spot(element)?;
                let width = self
                    .frame
                    .array(element.array)?
                    .kind()?
                    .value()?
                    .scratch_width()?;
                (home, at, width)
            }
            Cell::Through(through) => {
                let Space::Db(db) = through.space else {
                    return None;
                };
                if through.bit != 0 {
                    return None;
                }
                let at = match through.indexed {
                    false => ChunkAt::Direct(through.byte),
                    true => ChunkAt::Pointer(through.byte),
                };
                (Home::Db(db), at, through.width)
            }
            Cell::Chunk(chunk) => (chunk.home, chunk.at, chunk.width),
            Cell::Scratch { .. } | Cell::Text(_) | Cell::ScratchText(_) => return None,
        };
        if !matches!(width, Width::Byte | Width::Word | Width::Dword) {
            return None;
        }
        let at = match at {
            ChunkAt::Direct(byte) => SpotAt::Direct(byte),
            ChunkAt::Pointer(displacement) => SpotAt::Pointer {
                pointer: self.copy_pointer(state, state.ar1?),
                displacement,
            },
        };
        Some(Spot { home, at, width })
    }

    /// The open copy's pointer when `pointer` adds up to the same: a copy
    /// through a pointer formal loads the formal's address again for each
    /// move (`L P##arr; LAR1; L D [AR1,P#2.0]; ..` per half of a
    /// DATE_AND_TIME element, oracle lift389 FC 9831).
    fn copy_pointer(&self, state: &State, pointer: ValueId) -> ValueId {
        let Some(copy) = state.copy.as_ref() else {
            return pointer;
        };
        let source = match copy.source {
            Origin::Spot(spot) => Some(spot.at),
            Origin::Literal(_) => None,
        };
        let same = |first: ValueId| {
            first == pointer
                || self
                    .sum(first)
                    .zip(self.sum(pointer))
                    .is_some_and(|(a, b)| a.same_as(b))
        };
        [Some(copy.target.at), source]
            .into_iter()
            .flatten()
            .find_map(|at| match at {
                SpotAt::Pointer { pointer: first, .. } if same(first) => Some(first),
                _ => None,
            })
            .unwrap_or(pointer)
    }

    /// Whether a move is a statement of its own: into a variable, an
    /// element or an absolute address, of a value SCL can name.
    fn scalar(&self, cell: Cell, value: ValueId) -> bool {
        let named = !matches!(self.nodes[value].value, Value::Chunk(_));
        named
            && match cell {
                Cell::Var(_) | Cell::Element(_) | Cell::Through(_) => true,
                Cell::Chunk(chunk) => chunk.absolute.is_some(),
                Cell::Scratch { .. } | Cell::Text(_) | Cell::ScratchText(_) => false,
            }
    }

    fn transfer_scalar(
        &mut self,
        state: &mut State,
        cell: Cell,
        value: ValueId,
        stmts: &mut Vec<Stmt>,
    ) -> Result<(), Reason> {
        match cell {
            Cell::Var(var) => self.transfer(state, var, value, stmts),
            Cell::Element(element) => self.store_element(state, element, value, stmts),
            Cell::Scratch { offset, width } => self.spill(state, offset, width, value),
            Cell::Through(through)
            | Cell::Chunk(Chunk {
                absolute: Some(through),
                ..
            }) => self.store_through(state, through, value, stmts),
            Cell::Chunk(_) => Err(Reason::Mixed),
            Cell::Text(_) | Cell::ScratchText(_) => Err(Reason::Text),
        }
    }
}

fn target_width(spots: &Option<(Origin, Spot)>) -> Option<Width> {
    spots.as_ref().map(|(_, target)| target.width)
}

/// What the order of an address sum says about a one-member STRUCT's copy.
enum Told {
    Whole,
    Member,
}
