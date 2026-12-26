//! Choosing among coincident places by declared type: a typed formal takes
//! the one place of exactly its shape, an ANY any place of its size.

use super::{Aggregate, Aggregates, Frame, layout::bit_address};
use sclbench_mc7::TypeShape;

/// What a typed reference accepts: an ANY has no type and takes any place
/// of the right size; a typed formal takes exactly its shape, and a formal
/// without a shape only a place whose type is unknown too.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Wanted<'a> {
    Any,
    Shape(Option<&'a TypeShape>),
}

impl Wanted<'_> {
    pub(crate) fn matches(self, shape: Option<&TypeShape>) -> bool {
        match self {
            Wanted::Any => true,
            Wanted::Shape(formal) => formal == shape,
        }
    }
}

/// The one candidate whose shape the reference wants (oracles lift376
/// FC9128 and lift382).
fn select_shape<'a, T>(
    candidates: impl Iterator<Item = (T, Option<&'a TypeShape>)>,
    wanted: Wanted<'a>,
) -> Option<T> {
    let mut matching = candidates.filter(|(_, shape)| wanted.matches(*shape));
    let (first, _) = matching.next()?;
    matching.next().is_none().then_some(first)
}

impl Frame<'_> {
    /// Select a coincident declared aggregate by its stored type (oracle
    /// lift382 FC9704, FC9705). A STRUCT takes only an aggregate slot; an
    /// ARRAY also a whole-array layout, whose declared type it carries.
    pub(crate) fn typed_aggregate(
        &self,
        actual: Aggregates,
        kind: Aggregate,
        wanted: Wanted<'_>,
    ) -> Option<usize> {
        let (home, byte) = actual.origin()?;
        let space = self.space(home)?;
        let held = space
            .aggregates
            .iter()
            .filter(|held| held.slot.byte == byte && held.kind == kind)
            .map(|held| (held.slot.var, held.shape.as_deref()));
        let whole = (kind == Aggregate::Array)
            .then(|| {
                space.arrays.iter().filter(move |array| {
                    array.base == bit_address(byte, 0)
                        && matches!(array.groups.as_slice(), [group] if group.member.is_empty())
                })
            })
            .into_iter()
            .flatten()
            .map(|array| (array.var, array.array_shape.as_deref()));
        select_shape(held.chain(whole), wanted)
    }
}

#[cfg(test)]
mod shape_selection_tests {
    use super::*;
    use sclbench_mc7::DataType;

    #[test]
    fn unique_structural_match_or_refuse() {
        let inner = TypeShape::Struct(vec![TypeShape::Scalar(DataType::Int)]);
        let outer = TypeShape::Struct(vec![inner.clone()]);
        let other = TypeShape::Struct(vec![TypeShape::Scalar(DataType::Word)]);
        let cases = [
            (
                vec![(0, Some(&outer)), (1, Some(&inner))],
                Wanted::Shape(Some(&inner)),
                Some(1),
            ),
            (
                vec![(0, Some(&outer)), (1, Some(&inner))],
                Wanted::Shape(Some(&outer)),
                Some(0),
            ),
            (
                vec![(0, Some(&outer)), (1, Some(&inner))],
                Wanted::Shape(Some(&other)),
                None,
            ),
            (
                vec![(0, Some(&inner)), (1, Some(&inner))],
                Wanted::Shape(Some(&inner)),
                None,
            ),
            (
                vec![(0, Some(&outer)), (1, Some(&inner))],
                Wanted::Shape(None),
                None,
            ),
            (vec![(0, None)], Wanted::Shape(None), Some(0)),
            (vec![(0, Some(&inner))], Wanted::Shape(None), None),
            (vec![(0, None)], Wanted::Shape(Some(&inner)), None),
            (
                vec![(0, Some(&outer)), (1, Some(&inner))],
                Wanted::Any,
                None,
            ),
            (vec![(0, None)], Wanted::Any, Some(0)),
        ];
        for (candidates, wanted, expected) in cases {
            assert_eq!(select_shape(candidates.into_iter(), wanted), expected);
        }
    }
}
