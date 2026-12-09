//! The members of the elements of ARRAYs OF STRUCT as arrays of their own,
//! one dimension per subscript on the way: `recs[k].val`, `tabs[k].arr[i]`,
//! `sx.rr[i].aa`. A pointer to one is the sum of each variable subscript
//! less its lower bound times its dimension's step, plus the member's
//! offset from the declaration holding it (oracle lift42 FC 2428, lift45
//! FB 2450; lift47 FC 2480: `tabs[k].arr[i]` of 10-byte elements at byte 2
//! is `(ITD(k) - 1) * 80 + 32` plus `(ITD(i) - 1) * 16`).
//!
//! The steps come from the members as the interface or the DB lays them
//! out: the distance from the first element to the next along each
//! dimension. A dimension of one index has none, and its subscript is its
//! lower bound.

use super::layout::{
    Content, Group, element_offset, element_path, member_names, nested, row_major, subscripts,
};
use crate::{
    machine::Kind,
    shape::{array_leaf, extent, member_shape},
};
use sclbench_mc7::{Bounds, TypeShape};
use std::collections::BTreeMap;
use std::sync::Arc;

/// A scalar member as the interface or the DB names it, `tabs[2].arr[3]`,
/// at its bit address.
pub(super) struct Leaf {
    pub(super) path: String,
    pub(super) bit: u32,
    pub(super) content: Content,
    /// The member indices from the declaration root, which name the type
    /// of the member without relying on its rendered path.
    pub(super) position: Vec<usize>,
}

/// The elements of an ARRAY of scalars starting at `base`, which the
/// interface lays out as one member, `tabs[1].arr`; none for one whose
/// addresses do not fit.
pub(super) fn elements(
    path: &str,
    base: u32,
    kind: Kind,
    dims: &[Bounds],
    position: &[usize],
) -> Vec<Leaf> {
    let factors = row_major(dims, kind.bits());
    let count: u32 = dims.iter().map(|dim| extent(*dim)).product();
    (0..count)
        .map(|item| {
            let offset = element_offset(dims, &factors, item)?;
            Some(Leaf {
                path: element_path(path, &subscripts(dims, item)),
                bit: base.checked_add(offset)?,
                content: Content::Scalar(kind),
                position: position.to_vec(),
            })
        })
        .collect::<Option<Vec<_>>>()
        .unwrap_or_default()
}

/// One member of every element, seen as an array.
pub(super) struct Projection {
    /// The path up to the first subscript, `tabs`.
    pub(super) name: String,
    /// The bit address of the first element.
    pub(super) base: u32,
    pub(super) element: Content,
    pub(super) dims: Vec<Bounds>,
    pub(super) factors: Vec<u32>,
    pub(super) groups: Vec<Group>,
    /// The declared shape of the STRUCT at each member-path prefix; see
    /// [`ArrayLayout::member_shapes`](super::layout::ArrayLayout).
    pub(super) member_shapes: Vec<Option<Arc<TypeShape>>>,
}

/// A path split at its subscripts: `tabs[2].arr[3]` is the literals
/// `tabs`, `.arr`, `` around the groups `[2]`, `[3]`.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Template {
    literals: Vec<String>,
    ranks: Vec<usize>,
}

impl Template {
    fn split(path: &str) -> Option<(Template, Vec<i32>)> {
        let mut template = Template {
            literals: Vec::new(),
            ranks: Vec::new(),
        };
        let mut subscripts = Vec::new();
        let mut rest = path;
        while let Some(open) = rest.find('[') {
            let close = open + rest[open..].find(']')?;
            template.literals.push(rest[..open].to_owned());
            let group = rest[open + 1..close]
                .split(',')
                .map(|subscript| subscript.trim().parse().ok())
                .collect::<Option<Vec<i32>>>()?;
            template.ranks.push(group.len());
            subscripts.extend(group);
            rest = &rest[close + 1..];
        }
        template.literals.push(rest.to_owned());
        Some((template, subscripts))
    }

    /// Whether the path goes through an element of an ARRAY OF STRUCT:
    /// a member follows a subscript. An ARRAY of scalars, in a STRUCT or
    /// not, is laid out by its declaration.
    fn through_struct(&self) -> bool {
        self.literals[1..].iter().any(|literal| !literal.is_empty())
    }
}

/// A leaf of a template by its subscripts.
type Entry<'l> = (Vec<i32>, &'l Leaf);

/// The templates among `leaves` that go through an ARRAY OF STRUCT, each
/// laid out as one array. A template whose members do not fill a box of
/// subscripts, or do not lie at a linear address in them, is none.
pub(super) fn projections(leaves: &[Leaf], shape_at: ShapeAt<'_>) -> Vec<Projection> {
    // In the order of their first leaves, found by an index: a DB has
    // thousands of leaves.
    let mut templates: Vec<(Template, Vec<Entry<'_>>)> = Vec::new();
    let mut index = BTreeMap::<Template, usize>::new();
    for leaf in leaves {
        let Some((template, subscripts)) = Template::split(&leaf.path) else {
            continue;
        };
        if !template.through_struct() {
            continue;
        }
        match index.get(&template) {
            Some(&at) => templates[at].1.push((subscripts, leaf)),
            None => {
                index.insert(template.clone(), templates.len());
                templates.push((template, vec![(subscripts, leaf)]));
            }
        }
    }
    templates
        .into_iter()
        .filter_map(|(template, entries)| project(template, &entries, shape_at))
        .collect()
}

/// The array a template's leaves form: one leaf at each subscript of a
/// box, the same type throughout, each at the first's address plus its
/// steps, and the steps nested so that an address names one element.
fn project(template: Template, entries: &[Entry<'_>], shape_at: ShapeAt<'_>) -> Option<Projection> {
    let (first, leaf) = entries.first()?;
    let element = leaf.content;
    let rank = first.len();
    let bits = entries
        .iter()
        .map(|(subscripts, leaf)| (subscripts.as_slice(), leaf.bit))
        .collect::<BTreeMap<_, _>>();
    let dims = box_dims(entries, rank)?;
    let count = dims
        .iter()
        .try_fold(1u32, |count, dim| count.checked_mul(extent(*dim)))?;
    let complete = usize::try_from(count).is_ok_and(|count| count == bits.len());
    if !complete || bits.len() != entries.len() || entries.iter().any(|(_, l)| l.content != element)
    {
        return None;
    }
    let (base, factors) = box_steps(&bits, &dims)?;
    let linear = bits.iter().all(|(subscripts, &bit)| {
        let offset = subscripts.iter().zip(&dims).zip(&factors).try_fold(
            base,
            |offset, ((subscript, dim), factor)| {
                let step = u32::try_from(subscript - i32::from(dim.lower)).ok()?;
                offset.checked_add(step.checked_mul(*factor)?)
            },
        );
        offset == Some(bit)
    });
    if !linear || !nested(&dims, &factors, element.bits()) {
        return None;
    }
    let groups = template
        .ranks
        .iter()
        .zip(&template.literals[1..])
        .map(|(&rank, member)| Group {
            rank,
            member: member.clone(),
        })
        .collect::<Vec<_>>();
    let member_shapes = match member_names(&groups) {
        Some(names) => (0..names.len())
            .map(|kept| shape_at(leaf, names.len() - kept))
            .collect(),
        None => Vec::new(),
    };
    Some(Projection {
        name: template.literals[0].clone(),
        base,
        element,
        dims,
        factors,
        groups,
        member_shapes,
    })
}

/// The bounds of the box a template's leaves fill, one per subscript.
fn box_dims(entries: &[Entry<'_>], rank: usize) -> Option<Vec<Bounds>> {
    (0..rank)
        .map(|dim| {
            let indices = entries.iter().map(|(subscripts, _)| subscripts[dim]);
            Some(Bounds {
                lower: i16::try_from(indices.clone().min()?).ok()?,
                upper: i16::try_from(indices.max()?).ok()?,
            })
        })
        .collect()
}

/// The first element's bit address and the bits one step of each dimension
/// moves: 0 for a dimension of one index, whose step nothing shows.
fn box_steps(bits: &BTreeMap<&[i32], u32>, dims: &[Bounds]) -> Option<(u32, Vec<u32>)> {
    let lower = dims
        .iter()
        .map(|dim| i32::from(dim.lower))
        .collect::<Vec<_>>();
    let base = *bits.get(lower.as_slice())?;
    let factors = (0..dims.len())
        .map(|dim| {
            if extent(dims[dim]) == 1 {
                return Some(0);
            }
            // A dimension of several indices moves: two elements at one
            // address would leave `locate` naming the first (sol t872).
            let mut next = lower.clone();
            next[dim] += 1;
            bits.get(next.as_slice())?
                .checked_sub(base)
                .filter(|&factor| factor > 0)
        })
        .collect::<Option<Vec<u32>>>()?;
    Some((base, factors))
}

/// The declared STRUCT a leaf's path names with its last `up` member
/// names dropped, `sx.rr[2]` of `sx.rr[2].st.x` for 2: the element of a
/// projection, then each STRUCT on the way to its member. The home that
/// lists the leaves knows their declarations; the rendered path of a place
/// never stands in for its type.
pub(super) type ShapeAt<'s> = &'s dyn Fn(&Leaf, usize) -> Option<Arc<TypeShape>>;

/// The STRUCT at a leaf's member position with its last `up` indices
/// dropped, under the declaration `root`; an ARRAY OF STRUCT there is its
/// element's.
pub(super) fn positional(root: &TypeShape, leaf: &Leaf, up: usize) -> Option<Arc<TypeShape>> {
    let kept = leaf.position.len().checked_sub(up)?;
    let shape = array_leaf(member_shape(root, &leaf.position[..kept])?);
    matches!(shape, TypeShape::Struct(_)).then(|| Arc::new(shape.clone()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use sclbench_mc7::DataType;

    fn leaf(path: &str, bit: u32) -> Leaf {
        Leaf {
            path: path.to_owned(),
            bit,
            content: Content::Scalar(Kind::of(DataType::Int).expect("INT is a scalar")),
            position: Vec::new(),
        }
    }

    /// `tabs : ARRAY[1..3] OF STRUCT nn : INT; arr : ARRAY[1..4] OF INT;
    /// END_STRUCT` at byte 2 (oracle lift47 DB 2480): 10-byte elements.
    #[test]
    fn nested_array_in_elements() {
        let mut leaves = Vec::new();
        for k in 0..3 {
            leaves.push(leaf(&format!("tabs[{}].nn", k + 1), 16 + k * 80));
            for i in 0..4 {
                let path = format!("tabs[{}].arr[{}]", k + 1, i + 1);
                leaves.push(leaf(&path, 32 + k * 80 + i * 16));
            }
        }
        leaves.push(leaf("zs[0]", 256));
        let found = projections(&leaves, &|_, _| None);
        let shapes = found
            .iter()
            .map(|p| (p.name.as_str(), p.base, p.factors.clone(), p.groups.len()))
            .collect::<Vec<_>>();
        assert_eq!(
            shapes,
            [("tabs", 16, vec![80], 1), ("tabs", 32, vec![80, 16], 2)]
        );
        assert_eq!(found[1].groups[0].member, ".arr");
        assert_eq!(found[1].groups[1].member, "");
    }

    /// A coordinate listed twice does not stand in for a missing one (sol
    /// t871: (0,0), (1,0), (0,1), (0,0)).
    #[test]
    fn duplicate_leaf_is_none() {
        let leaves = [
            leaf("st[0].a[0]", 0),
            leaf("st[1].a[0]", 32),
            leaf("st[0].a[1]", 16),
            leaf("st[0].a[0]", 0),
        ];
        assert!(projections(&leaves, &|_, _| None).is_empty());
    }

    /// Steps that do not nest leave an address naming no element whole:
    /// steps 48 and 32 over 2 x 3 INTs put [0, 2] at 64, where the outer
    /// step leaves 16 bits over (sol t871).
    #[test]
    fn overlapping_steps_are_none() {
        let mut leaves = Vec::new();
        for k in 0..2 {
            for i in 0..3 {
                leaves.push(leaf(&format!("st[{k}].a[{i}]"), k * 48 + i * 32));
            }
        }
        assert!(projections(&leaves, &|_, _| None).is_empty());
    }

    /// Elements at one address are no array: `st[0].x` and `st[1].x` both
    /// at bit 0 would leave every pointer naming `st[0].x` (sol t872).
    #[test]
    fn coincident_elements_are_none() {
        let leaves = [leaf("st[0].x", 0), leaf("st[1].x", 0)];
        assert!(projections(&leaves, &|_, _| None).is_empty());
    }

    /// `sx : STRUCT rr : ARRAY[1..3] OF STRUCT st : STRUCT a, b : INT;
    /// END_STRUCT; END_STRUCT; END_STRUCT` (oracle lift387 FC9810, FC9812):
    /// the projection `sx.rr` of `st.a` types the element and `st` by the
    /// leaves' member positions, which tell the two 4-byte places apart.
    #[test]
    fn nested_projection_types_its_prefixes() {
        let int = TypeShape::Scalar(DataType::Int);
        let pair = TypeShape::Struct(vec![int.clone(), int]);
        let element = TypeShape::Struct(vec![pair.clone()]);
        let root = TypeShape::Struct(vec![TypeShape::Array {
            bounds: vec![Bounds { lower: 1, upper: 3 }],
            element: Box::new(element.clone()),
        }]);
        let mut leaves = Vec::new();
        for k in 0..3 {
            for (m, bit, name) in [(0, 0, "a"), (1, 16, "b")] {
                let mut leaf = leaf(&format!("sx.rr[{}].st.{name}", k + 1), k * 64 + bit);
                leaf.position = vec![0, 0, m];
                leaves.push(leaf);
            }
        }
        let shape_at = |leaf: &Leaf, up| positional(&root, leaf, up);
        let found = projections(&leaves, &shape_at);
        let first = found.iter().find(|p| p.groups[0].member == ".st.a");
        let shapes = first.map(|p| p.member_shapes.clone());
        assert_eq!(
            shapes,
            Some(vec![Some(Arc::new(element)), Some(Arc::new(pair))])
        );
    }

    /// Members missing from one element leave no box to lay out.
    #[test]
    fn incomplete_template_is_none() {
        let leaves = [leaf("st[1].a", 0), leaf("st[3].a", 64)];
        assert!(projections(&leaves, &|_, _| None).is_empty());
    }
}
