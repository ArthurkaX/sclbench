//! Members of the STRUCTs a block holds by value (temporaries, FB formals
//! and statics): where each member lies and the name the declaration text
//! gives it. Oracle runs cat_ptrloc, cat_ptrloc2, cat_ptrloc3: an access to
//! a member prints `#decl.member` (nested `a.b.c`) when its width fits the
//! member's type, and keeps its address otherwise.
use super::*;
use crate::ordinal::Ordinal;

/// Where a member's byte is counted from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemberSpace {
    /// The block's temporary storage (`L`).
    Local,
    /// The instance data (`DI`, reached through AR2 in an FB).
    Instance,
    /// The inside of a composite formal reached through its pointer
    /// (`[AR1,P#n]` after `L P##formal`): bytes count from the formal's own
    /// start, and members of two formals overlap, so a query names its root
    /// ([`Interface::pointee_member_at`]).
    Pointee,
}

/// A member of a STRUCT a block holds by value (a temporary, an FB's
/// formal or static) or reaches through a formal's pointer, a nested
/// STRUCT among them, each element's members of an ARRAY OF STRUCT
/// (`s[1].a`); not the members of a multi-instance.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StructMember {
    /// The declaration it belongs to.
    pub root: String,
    /// Member indices from the root down: `[1, 0]` is the first member of
    /// the root's second.
    pub position: Vec<usize>,
    /// `s.inner.y`.
    pub path: String,
    /// Whether `path` is the declaration text's, not positional.
    pub named: bool,
    /// Where `byte` counts from.
    pub space: MemberSpace,
    pub byte: u16,
    pub bit: Option<u8>,
    pub ty: DataType,
}

impl Interface {
    /// The members of the STRUCTs the block holds by value or by a
    /// formal's pointer, in record order.
    pub fn struct_members(&self) -> Vec<StructMember> {
        self.members
            .iter()
            .filter(|slot| slot.of_instance.is_none())
            .filter_map(|slot| {
                Some(StructMember {
                    root: slot.root.clone(),
                    position: field_position(&slot.placeholder)?,
                    path: slot.path.clone(),
                    named: slot.named,
                    space: slot.space,
                    byte: slot.byte,
                    bit: slot.bit,
                    ty: slot.ty,
                })
            })
            .collect()
    }
}

/// `FIELD1.FIELD0` as `[1, 0]`. The indices of an ARRAY OF STRUCT's
/// elements are not part of it: `[1].FIELD0` and `[2].FIELD0` are both
/// `[0]`, the element STRUCT's first member. `None` for no member at all
/// (the array, its element).
pub(super) fn field_position(placeholder: &str) -> Option<Vec<usize>> {
    let position = placeholder
        .split('.')
        .map(|part| part.split_once('[').map_or(part, |(field, _)| field))
        .filter(|field| !field.is_empty())
        .map(|field| field.strip_prefix("FIELD")?.parse().ok())
        .collect::<Option<Vec<_>>>()?;
    (!position.is_empty()).then_some(position)
}

/// A leaf of a STRUCT: a member that is not itself a STRUCT. An ARRAY member
/// is one leaf whatever it holds, so no width fits it.
#[derive(Debug, Clone)]
pub(crate) struct MemberSlot {
    pub(crate) space: MemberSpace,
    /// The top-level declaration the member belongs to.
    pub(crate) root: String,
    pub(crate) byte: u16,
    /// The bit of a BOOL member.
    pub(crate) bit: Option<u8>,
    pub(crate) ty: DataType,
    /// Size of this member for ANY count matching.
    pub(crate) size: u16,
    /// 0 = a declaration, 1 = its member, and so on.
    pub(crate) depth: usize,
    pub(crate) array: Option<ArrayShape>,
    /// Positional declaration-tree key relative to `root`.
    pub(crate) placeholder: String,
    /// `root.FIELD1.FIELD0` from the interface record; the declaration
    /// text's names once `named`.
    pub(crate) path: String,
    /// Whether `path` is STEP 7's own text: the positional path is what an
    /// upload prints, so it is `false` only when a declaration text renamed
    /// the root and has no name for this member.
    pub(crate) named: bool,
    /// For a member of a multi-instance static: the instantiated block and
    /// the index of the member among its entries.
    pub(crate) of_instance: Option<InstanceMember>,
    /// Whether `path` is the one the STL editor record holds for this
    /// member ([`Interface::apply_editor_members`]): STEP 7's own text,
    /// which no other source renames.
    pub(crate) recorded: bool,
    /// The whole member type with nested block numbers; `None` if unavailable.
    pub(crate) tree: Option<TypeTree>,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct InstanceMember {
    pub(crate) block: InstanceBlock,
    pub(crate) index: usize,
    /// How many entries the instantiated block's record has.
    pub(crate) count: usize,
}

/// Where the positional numbers of a declaration's members start: every
/// entry takes the next number, the members of a STRUCT after the STRUCT
/// itself (`#TEMP3.TEMP4`, `#STAT3.STAT8`, `#IO2.IO6` in an uploaded FB). The
/// prefix is the one of the declaration the members belong to; the members of
/// a multi-instance are numbered from 0 with the prefix of their own section
/// (see [`Ordinal`]).
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Numbering {
    pub(crate) prefix: &'static str,
    /// The number of the first member.
    pub(crate) next: usize,
}

/// The leaves of a record found so far and the numbers they were given.
struct Walk {
    leaves: Vec<Leaf>,
    prefix: &'static str,
    ordinal: Ordinal,
}

impl Walk {
    fn new(numbering: Numbering) -> Self {
        Self {
            leaves: Vec::new(),
            prefix: numbering.prefix,
            ordinal: Ordinal::starting_at(numbering.next),
        }
    }

    /// The positional path of `member` under `path` and its absolute number;
    /// the counter moves past every entry the member holds.
    fn member_path(&mut self, path: &str, member: &SsbEntry) -> (String, usize) {
        let name = format!("{}{}", self.prefix, self.ordinal.shown());
        let number = self.ordinal.advance(member.ordinal_weight());
        (join_member_path(path, &name), number)
    }
}

/// A composite formal's member as the parts its name is rendered from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PointeeName {
    pub(crate) root: String,
    /// The rest of the member path after `root`, starting with `.` or `[`.
    pub(crate) suffix: String,
}

/// What a member lookup found, independent of its name: a declaration (by
/// its range), a member slot, or an element of either. The name is rendered
/// from it last ([`Interface::member_name`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MemberRef {
    pub(crate) target: MemberTarget,
    /// The indices of an array element, outermost first; `None` for the
    /// declaration or member itself.
    pub(crate) element: Option<Vec<i16>>,
}

/// The outcome of a member lookup: no candidate fits, one does, or several
/// at the same depth do (no name is printed then).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Resolution {
    Missing,
    Found(MemberRef),
    Ambiguous,
}

/// A declaration, STRUCT member or array element that starts at the
/// address [`Interface::member_at`] asks for.
struct Candidate {
    /// 0 = a declaration, 1 = its member, and so on.
    depth: usize,
    reference: MemberRef,
    name: String,
    ty: DataType,
    size: u16,
    /// What an ARRAY holds.
    holds: Option<DataType>,
    /// Whether declaration text puts this path through a UDT.
    udt_path: Option<bool>,
    tree: Option<TypeTree>,
}

impl Candidate {
    /// An element of the array (or a character of the STRING) `base`
    /// declared at `depth`.
    fn element(target: MemberTarget, base: &str, depth: usize, element: Element) -> Self {
        Candidate {
            depth: depth + element.depth,
            name: element_path(base, &element.indices),
            reference: MemberRef {
                target,
                element: Some(element.indices),
            },
            ty: element.ty,
            size: element.size,
            holds: None,
            udt_path: None,
            tree: Some(TypeTree::Scalar(element.ty)),
        }
    }
}

/// One member as the walk over a record finds it.
struct Leaf {
    of_instance: Option<InstanceMember>,
    tree: Option<TypeTree>,
    byte: u16,
    bit: Option<u8>,
    ty: DataType,
    size: u16,
    depth: usize,
    array: Option<ArrayShape>,
    path: String,
    placeholder: String,
}

impl Leaf {
    fn into_slot(self, space: MemberSpace, root: &str) -> MemberSlot {
        MemberSlot {
            space,
            root: root.to_owned(),
            byte: self.byte,
            bit: self.bit,
            ty: self.ty,
            size: self.size,
            depth: self.depth,
            array: self.array,
            path: self.path,
            placeholder: self.placeholder,
            named: true,
            of_instance: self.of_instance,
            recorded: false,
            tree: self.tree,
        }
    }
}

impl Interface {
    /// The entries of the record an instance holds: all but the temporaries
    /// (an instance of a block with nine IN, OUT, IN_OUT and STAT
    /// declarations has nine members).
    pub(crate) fn instance_declarations(&self) -> impl Iterator<Item = &Declaration> {
        self.declarations
            .iter()
            .filter(|declaration| declaration.section != Section::Temp)
    }

    /// The name of the unique outermost declaration, member or array element
    /// of `space` that starts at `byte`/`bit` and `fits` (an access width, a
    /// call actual's type or extent): oracle cat_fbv4 FB 1261/1262, cat_aos,
    /// cat_ar2w FB 1428.
    pub(crate) fn member_at(
        &self,
        space: MemberSpace,
        byte: u16,
        bit: u8,
        fits: impl Fn(&Temp) -> bool,
    ) -> Option<String> {
        self.member_in(space, None, byte, bit, fits)
    }

    /// The unique member of `space` starting at `byte`/`bit` whose whole type
    /// tree equals `tree`; any none or tie names nothing. Members at the
    /// same address are all considered, not only the outermost.
    pub(crate) fn member_by_tree(
        &self,
        space: MemberSpace,
        byte: u16,
        bit: u8,
        tree: &TypeTree,
    ) -> Option<String> {
        tree.available().then_some(())?;
        let mut candidates = self.range_candidates(space, byte, bit);
        candidates.extend(self.slot_candidates(space, None, byte, bit));
        // A candidate whose declared type is unknown makes the address
        // ambiguous, even when another candidate has the wanted tree.
        if candidates
            .iter()
            .any(|candidate| !candidate.tree.as_ref().is_some_and(TypeTree::available))
        {
            return None;
        }
        let mut matching = candidates
            .into_iter()
            .filter(|candidate| candidate.tree.as_ref() == Some(tree));
        match (matching.next(), matching.next()) {
            (Some(only), None) => self.member_name(&only.reference),
            _ => None,
        }
    }

    /// The member of the composite formal `root` that starts at `byte`/`bit`
    /// of what its pointer addresses. The formal itself is no candidate:
    /// `[AR1,P#0.0]` names its first member. The formal's name is compared
    /// without case, as the symbol of `L P##formal` is.
    pub(crate) fn pointee_member_at(
        &self,
        root: &str,
        byte: u16,
        bit: u8,
        fits: impl Fn(&Temp) -> bool,
    ) -> Option<String> {
        self.member_in(MemberSpace::Pointee, Some(root), byte, bit, fits)
    }

    /// The member of the composite formal `root` at `byte`/`bit`, as the
    /// formal's declared name and the rest of the member path after it
    /// (starting with `.` or `[`). The access pass keeps the two apart and
    /// joins them only when rendered.
    pub(crate) fn pointee_member_parts(
        &self,
        root: &str,
        byte: u16,
        bit: u8,
        fits: impl Fn(&Temp) -> bool,
    ) -> Option<PointeeName> {
        let Resolution::Found(reference) =
            self.resolve_member(MemberSpace::Pointee, Some(root), byte, bit, fits)
        else {
            return None;
        };
        let MemberTarget::Slot(index) = reference.target else {
            return None;
        };
        let slot = self.members.get(index)?;
        let path = match &reference.element {
            Some(indices) => element_path(&slot.path, indices),
            None => slot.path.clone(),
        };
        let suffix = path.strip_prefix(&slot.root)?.to_owned();
        Some(PointeeName {
            root: slot.root.clone(),
            suffix,
        })
    }

    fn member_in(
        &self,
        space: MemberSpace,
        root: Option<&str>,
        byte: u16,
        bit: u8,
        fits: impl Fn(&Temp) -> bool,
    ) -> Option<String> {
        match self.resolve_member(space, root, byte, bit, fits) {
            Resolution::Found(reference) => self.member_name(&reference),
            Resolution::Missing | Resolution::Ambiguous => None,
        }
    }

    /// The unique outermost candidate of `space` (under `root`, for a
    /// pointee) that starts at `byte`/`bit` and `fits`.
    pub(crate) fn resolve_member(
        &self,
        space: MemberSpace,
        root: Option<&str>,
        byte: u16,
        bit: u8,
        fits: impl Fn(&Temp) -> bool,
    ) -> Resolution {
        let mut candidates = self.range_candidates(space, byte, bit);
        candidates.extend(self.slot_candidates(space, root, byte, bit));
        candidates.retain(|candidate| {
            fits(&Temp {
                name: &candidate.name,
                ty: candidate.ty,
                size: candidate.size,
                element: candidate.holds,
                udt_path: candidate.udt_path,
            })
        });
        let Some(depth) = candidates.iter().map(|candidate| candidate.depth).min() else {
            return Resolution::Missing;
        };
        candidates.retain(|candidate| candidate.depth == depth);
        match candidates.as_mut_slice() {
            [only] => Resolution::Found(only.reference.clone()),
            _ => Resolution::Ambiguous,
        }
    }

    /// The name STEP 7 prints for `reference`: the declaration's or member's
    /// name, an element's with its indices.
    pub(crate) fn member_name(&self, reference: &MemberRef) -> Option<String> {
        let base = match reference.target {
            MemberTarget::Local(index) => &self.local_ranges.get(index)?.name,
            MemberTarget::Formal(index) => &self.fb_formal_ranges.get(index)?.name,
            MemberTarget::Static(index) => &self.fb_static_ranges.get(index)?.name,
            MemberTarget::Slot(index) => &self.members.get(index)?.path,
        };
        Some(match &reference.element {
            Some(indices) => element_path(base, indices),
            None => base.clone(),
        })
    }

    fn range_candidates(&self, space: MemberSpace, byte: u16, bit: u8) -> Vec<Candidate> {
        let ranges: Vec<_> = match space {
            MemberSpace::Local => self
                .local_ranges
                .iter()
                .enumerate()
                .map(|(index, range)| (range.start, MemberTarget::Local(index), range))
                .collect(),
            MemberSpace::Instance => self.instance_ranges_by_target().collect(),
            MemberSpace::Pointee => return Vec::new(),
        };
        let mut candidates = Vec::new();
        for (start, target, range) in ranges {
            if start == byte && range.bit.unwrap_or(0) == bit {
                let tree = self.type_trees.get(&range.name).cloned().or_else(|| {
                    self.declarations
                        .iter()
                        .find(|d| d.name == range.name)
                        .and_then(|d| d.shape.as_ref())
                        .map(TypeTree::from_shape)
                });
                candidates.push(Candidate {
                    depth: 0,
                    reference: MemberRef {
                        target,
                        element: None,
                    },
                    name: range.name.clone(),
                    ty: range.ty,
                    size: range.end - range.start,
                    holds: range.element(),
                    udt_path: self.range_udt_path(&range.name),
                    tree: tree.or_else(|| TypeTree::scalar(range.ty)),
                });
            }
            let offset = match space {
                MemberSpace::Local => Some(byte),
                MemberSpace::Instance => byte
                    .checked_sub(start)
                    .map(|relative| relative + range.start),
                MemberSpace::Pointee => None,
            };
            if let Some(offset) = offset {
                candidates.extend(
                    range
                        .elements(offset, bit)
                        .into_iter()
                        .map(|element| Candidate::element(target, &range.name, 0, element)),
                );
            }
        }
        candidates
    }

    fn slot_candidates(
        &self,
        space: MemberSpace,
        root: Option<&str>,
        byte: u16,
        bit: u8,
    ) -> Vec<Candidate> {
        let mut candidates = Vec::new();
        for (index, slot) in self.members.iter().enumerate().filter(|(_, slot)| {
            slot.named
                && slot.space == space
                && root.is_none_or(|root| slot.root.eq_ignore_ascii_case(root))
        }) {
            let target = MemberTarget::Slot(index);
            if slot.byte == byte && bit == slot.bit.unwrap_or(0) {
                candidates.push(Candidate {
                    depth: slot.depth,
                    reference: MemberRef {
                        target,
                        element: None,
                    },
                    name: slot.path.clone(),
                    ty: slot.ty,
                    size: slot.size,
                    holds: slot.array.as_ref().map(|array| array.element),
                    udt_path: self.slot_udt_path(&slot.root, &slot.placeholder),
                    tree: slot.tree.clone().or_else(|| TypeTree::scalar(slot.ty)),
                });
            }
            if let (Some(array), Some(relative)) = (&slot.array, byte.checked_sub(slot.byte)) {
                candidates.extend(
                    array
                        .elements(relative, bit)
                        .into_iter()
                        .filter(|element| element.ty != DataType::Struct)
                        .map(|element| Candidate::element(target, &slot.path, slot.depth, element)),
                );
            }
        }
        candidates
    }

    /// Records the members of a STRUCT, or the elements of an ARRAY OF
    /// STRUCT, declared at byte `base` of `space`. The declaration itself is
    /// a candidate through its range already, so a top-level array's own
    /// leaf (empty placeholder) is not a slot.
    pub(crate) fn add_members(
        &mut self,
        space: MemberSpace,
        entry: &SsbEntry,
        name: &str,
        base: u16,
        numbering: Numbering,
    ) {
        if !holds_members(entry) {
            return;
        }
        let mut walk = Walk::new(numbering);
        let depth = usize::from(entry.ty != DataType::Array);
        collect_leaves(entry, base, name, "", depth, &mut walk);
        self.members.extend(
            walk.leaves
                .into_iter()
                .filter(|leaf| !(entry.ty == DataType::Array && leaf.placeholder.is_empty()))
                .map(|leaf| leaf.into_slot(space, name)),
        );
    }

    /// Records the members of a composite formal as its pointer reaches
    /// them: bytes count from the formal's own start. Unlike a by-value
    /// declaration no range stands for the formal, so an ARRAY of scalars
    /// keeps its leaf for the element candidates (and no width fits it).
    pub(crate) fn add_pointee_members(
        &mut self,
        entry: &SsbEntry,
        name: &str,
        numbering: Numbering,
    ) {
        let mut walk = Walk::new(numbering);
        if holds_members(entry) {
            let depth = usize::from(entry.ty != DataType::Array);
            collect_leaves(entry, 0, name, "", depth, &mut walk);
        } else if entry.ty == DataType::Array {
            push_value_leaves(entry, 0, ssb_layout(entry).size, name, "", 0, &mut walk);
        }
        self.members.extend(
            walk.leaves
                .into_iter()
                .map(|leaf| leaf.into_slot(MemberSpace::Pointee, name)),
        );
    }

    /// Applies names by positional paths from the declaration tree. A missing
    /// path remains positional, even when other members in that root match.
    pub(crate) fn name_members(
        &mut self,
        replacements: &BTreeMap<String, String>,
        tree_names: &BTreeMap<String, BTreeMap<String, String>>,
    ) {
        for slot in &mut self.members {
            let declared = replacements.get(&slot.root).unwrap_or(&slot.root).clone();
            let name = tree_names
                .get(&declared)
                .and_then(|names| names.get(&slot.placeholder));
            let renamed = declared != slot.root;
            // A pointee root is looked up by the symbol of `L P##formal`;
            // an instance member is named under the root's declared name.
            slot.root.clone_from(&declared);
            if let Some(name) = name {
                slot.path.clone_from(name);
                slot.named = true;
            } else if slot.space == MemberSpace::Pointee && slot.placeholder.is_empty() {
                // The formal's own leaf, an ARRAY of scalars: the text has
                // no member tree for it, but its elements need the name.
                slot.path = declared;
                slot.named = true;
            } else if renamed {
                // The positional path starts with a name the text replaced.
                slot.named = false;
            }
        }
    }
}

/// A STRUCT, or an ARRAY whose element is a STRUCT: what has named members.
fn holds_members(entry: &SsbEntry) -> bool {
    match entry.ty {
        DataType::Struct | DataType::PointerStruct | DataType::FbInstance => {
            !entry.members.is_empty()
        }
        DataType::Array => entry
            .element
            .as_deref()
            .is_some_and(|element| element.ty == DataType::Struct),
        _ => false,
    }
}

/// The leaves of a STRUCT in declaration order, where
/// [`super::layout::struct_layout`] places them.
/// An ARRAY OF STRUCT expands per element (cat_aos).
fn collect_leaves(
    entry: &SsbEntry,
    base: u16,
    path: &str,
    placeholder: &str,
    depth: usize,
    walk: &mut Walk,
) {
    if entry.ty == DataType::Array && holds_members(entry) {
        collect_array_struct_leaves(entry, base, path, placeholder, depth, walk);
        return;
    }
    let outer_prefix = walk.prefix;
    let outer_base = entry
        .instance_block
        .is_some()
        .then(|| walk.ordinal.enter_instance());
    let layout = super::layout::struct_layout(entry);
    for (index, (member, field)) in entry.members.iter().zip(&layout.fields).enumerate() {
        if outer_base.is_some() {
            walk.prefix = member.section.positional_prefix().unwrap_or(outer_prefix);
        }
        let field_placeholder = join_member_path(placeholder, &format!("FIELD{index}"));
        let (field_path, number) = walk.member_path(path, member);
        let first_leaf = walk.leaves.len();
        let start = base.saturating_add(field.byte);
        push_member_leaves(
            entry,
            member,
            field.bit,
            field.size,
            start,
            number,
            &field_path,
            &field_placeholder,
            depth,
            first_leaf,
            walk,
        );
        if let Some(leaf) = walk.leaves.get_mut(first_leaf) {
            leaf.of_instance = entry.instance_block.map(|block| InstanceMember {
                block,
                index,
                count: entry.members.len(),
            });
        }
    }
    walk.prefix = outer_prefix;
    if let Some(outer) = outer_base {
        walk.ordinal.leave_instance(outer);
    }
}

#[allow(clippy::too_many_arguments)]
fn push_member_leaves(
    entry: &SsbEntry,
    member: &SsbEntry,
    field_bit: Option<u8>,
    field_size: u16,
    start: u16,
    number: usize,
    field_path: &str,
    field_placeholder: &str,
    depth: usize,
    first_leaf: usize,
    walk: &mut Walk,
) {
    if let Some(bit) = field_bit {
        walk.leaves.push(Leaf {
            of_instance: None,
            tree: Some(TypeTree::Scalar(DataType::Bool)),
            byte: start,
            bit: Some(bit),
            ty: DataType::Bool,
            size: 0,
            depth,
            array: None,
            path: field_path.to_owned(),
            placeholder: field_placeholder.to_owned(),
        });
    } else if holds_members(member)
        && !(entry.instance_block.is_some() && super::layout::is_pointer_formal(member))
    {
        if matches!(
            member.ty,
            DataType::Struct | DataType::PointerStruct | DataType::FbInstance
        ) {
            walk.leaves.push(Leaf {
                of_instance: None,
                tree: TypeTree::of_entry(member),
                byte: start,
                bit: None,
                ty: member.ty,
                size: field_size,
                depth,
                array: None,
                path: field_path.to_owned(),
                placeholder: field_placeholder.to_owned(),
            });
        }
        let after = walk.ordinal.replace(number + 1);
        collect_leaves(
            member,
            start,
            field_path,
            field_placeholder,
            depth + 1,
            walk,
        );
        walk.ordinal.replace(after);
    } else {
        push_value_leaves(
            member,
            start,
            field_size,
            field_path,
            field_placeholder,
            depth,
            walk,
        );
        if entry.instance_block.is_some()
            && super::layout::is_pointer_formal(member)
            && let Some(leaf) = walk.leaves.get_mut(first_leaf)
        {
            leaf.array = None;
        }
    }
}

/// The leaf of a member that has no members of its own; the elements of an
/// ARRAY are named by [`ArrayShape`] from the leaf.
fn push_value_leaves(
    member: &SsbEntry,
    start: u16,
    size: u16,
    path: &str,
    placeholder: &str,
    depth: usize,
    walk: &mut Walk,
) {
    walk.leaves.push(Leaf {
        of_instance: None,
        tree: TypeTree::of_entry(member),
        byte: start,
        bit: None,
        ty: member.ty,
        size,
        depth,
        array: array_shape(member),
        path: path.to_owned(),
        placeholder: placeholder.to_owned(),
    });
}

fn collect_array_struct_leaves(
    entry: &SsbEntry,
    base: u16,
    path: &str,
    placeholder: &str,
    depth: usize,
    walk: &mut Walk,
) {
    let (Some(shape), Some(element), Some(count)) = (
        array_shape(entry),
        entry.element.as_deref(),
        entry.array_len,
    ) else {
        return;
    };
    let extents = shape
        .dims
        .iter()
        .map(|bounds| bounds.extent())
        .collect::<Vec<_>>();
    let factors = extents
        .iter()
        .enumerate()
        .map(|(dimension, _)| {
            extents[dimension + 1..]
                .iter()
                .fold(u32::from(shape.element_size), |factor, extent| {
                    factor * extent
                })
        })
        .collect::<Vec<_>>();
    walk.leaves.push(Leaf {
        of_instance: None,
        tree: TypeTree::of_entry(entry),
        byte: base,
        bit: None,
        ty: DataType::Array,
        size: u16::try_from(u32::from(shape.element_size) * count).unwrap_or(u16::MAX),
        depth,
        array: Some(shape.clone()),
        path: path.to_owned(),
        placeholder: placeholder.to_owned(),
    });
    let first = walk.ordinal.next();
    for index in 0..count {
        walk.ordinal.replace(first);
        let mut rest = index;
        let mut coordinates = Vec::with_capacity(extents.len());
        let mut offset = 0u32;
        for (dimension, bounds) in shape.dims.iter().enumerate() {
            let factor = factors[dimension];
            let coordinate = rest / (factor / u32::from(shape.element_size));
            rest %= factor / u32::from(shape.element_size);
            coordinates.push((i32::from(bounds.lower) + coordinate as i32).to_string());
            offset += coordinate * factor;
        }
        let element_byte = base.saturating_add(u16::try_from(offset).unwrap_or(u16::MAX));
        let suffix = format!("[{}]", coordinates.join(", "));
        let element_path = join_member_path(path, &suffix);
        let element_placeholder = join_member_path(placeholder, &suffix);
        walk.leaves.push(Leaf {
            of_instance: None,
            tree: TypeTree::of_entry(element),
            byte: element_byte,
            bit: None,
            ty: DataType::Struct,
            size: shape.element_size,
            depth: depth + 1,
            array: None,
            path: element_path.clone(),
            placeholder: element_placeholder.clone(),
        });
        collect_leaves(
            element,
            element_byte,
            &element_path,
            &element_placeholder,
            depth + 2,
            walk,
        );
    }
}

pub(crate) fn join_member_path(parent: &str, child: &str) -> String {
    if parent.is_empty() {
        child.to_owned()
    } else if child.starts_with('[') {
        format!("{parent}{child}")
    } else {
        format!("{parent}.{child}")
    }
}

#[cfg(test)]
mod tests;
