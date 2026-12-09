//! The shapes of declared types the lifter knows: ARRAYs of scalars,
//! STRUCTs and ARRAYs OF STRUCT, and the dimensions of an ARRAY.

use crate::machine::Kind;
use sclbench_mc7::{Bounds, Declaration, TypeShape};

/// The indices of a dimension; the declaration check keeps it positive.
pub(crate) fn extent(dim: Bounds) -> u32 {
    u32::try_from(i32::from(dim.upper) - i32::from(dim.lower) + 1).unwrap_or(0)
}

/// A STRUCT, not an ARRAY of them.
pub(crate) fn is_struct(declaration: &Declaration) -> bool {
    declaration
        .shape
        .as_ref()
        .and_then(struct_fields)
        .is_some_and(|(array, _)| array.is_none())
}

/// The members of a STRUCT and the dimensions of an ARRAY OF STRUCT.
pub(crate) fn struct_fields(shape: &TypeShape) -> Option<(Option<Vec<Bounds>>, &[TypeShape])> {
    match shape {
        TypeShape::Struct(fields) => Some((None, fields)),
        TypeShape::Array { bounds, element } => {
            let mut dims = bounds.clone();
            let mut element = &**element;
            while let TypeShape::Array {
                bounds,
                element: inner,
            } = element
            {
                dims.extend(bounds);
                element = inner;
            }
            match element {
                TypeShape::Struct(fields) if positive(&dims) => Some((Some(dims), fields)),
                _ => None,
            }
        }
        _ => None,
    }
}

/// The dimensions and capacity of an ARRAY whose leaf is STRING.
pub(crate) fn string_array(shape: &TypeShape) -> Option<(Vec<Bounds>, u8)> {
    let TypeShape::Array { bounds, element } = shape else {
        return None;
    };
    let mut dims = bounds.clone();
    let mut leaf = &**element;
    while let TypeShape::Array { bounds, element } = leaf {
        dims.extend(bounds);
        leaf = element;
    }
    match leaf {
        TypeShape::String { capacity } if positive(&dims) => Some((dims, *capacity)),
        _ => None,
    }
}

/// Dimensions of an ARRAY OF DATE_AND_TIME (oracle lift378 FC9324).
pub(crate) fn datetime_array(shape: &TypeShape) -> Option<Vec<Bounds>> {
    let mut dims = Vec::new();
    let mut current = shape;
    while let TypeShape::Array { bounds, element } = current {
        dims.extend(bounds);
        current = element;
    }
    (matches!(
        current,
        TypeShape::Scalar(sclbench_mc7::DataType::DateAndTime)
    ) && positive(&dims))
    .then_some(dims)
}

/// The element type and dimensions of an ARRAY shape of a lifted scalar.
pub(crate) fn array_of(shape: &TypeShape) -> Option<(Kind, &[Bounds])> {
    let TypeShape::Array { bounds, element } = shape else {
        return None;
    };
    let TypeShape::Scalar(ty) = **element else {
        return None;
    };
    let element = Kind::of(ty)?;
    positive(bounds).then_some((element, bounds))
}

/// Whether an ARRAY has dimensions, each with an index.
pub(crate) fn positive(bounds: &[Bounds]) -> bool {
    !bounds.is_empty() && bounds.iter().all(|dim| dim.lower <= dim.upper)
}

/// The type one element of an ARRAY holds: the leaf of its nested ARRAYs.
pub(crate) fn array_leaf(mut shape: &TypeShape) -> &TypeShape {
    while let TypeShape::Array { element, .. } = shape {
        shape = element;
    }
    shape
}

/// The shape of the STRUCT member at `position` under `shape`: the indices
/// of an ARRAY OF STRUCT's elements are not part of a position.
pub(crate) fn member_shape<'s>(shape: &'s TypeShape, position: &[usize]) -> Option<&'s TypeShape> {
    position
        .iter()
        .try_fold(shape, |shape, &index| struct_fields(shape)?.1.get(index))
}

/// The bytes a STRUCT of `shape` takes, laid out as STEP 7 lays out a
/// DB: a BOOL at the next bit, a BYTE or CHAR at the next byte, anything
/// wider, a STRING, a STRUCT and an ARRAY at the next word, a STRUCT and
/// an ARRAY rounded up to whole words. `None` for a shape it does not
/// know. A formal's STRUCT passed by its pointer is the actual's size
/// (oracle lift232 FC 3921: `ex` of a DINT, a BOOL and an INT, 8 bytes).
pub(crate) fn struct_bytes(shape: &TypeShape) -> Option<u16> {
    match shape {
        TypeShape::Struct(_) => u16::try_from(shape_bits(shape)? / 8).ok(),
        _ => None,
    }
}

fn shape_bits(shape: &TypeShape) -> Option<u32> {
    let words = |bits: u32| bits.div_ceil(16) * 16;
    Some(match shape {
        TypeShape::Scalar(sclbench_mc7::DataType::DateAndTime) => 64,
        TypeShape::Scalar(ty) => Kind::of(*ty)?.bits(),
        TypeShape::String { capacity } => (u32::from(*capacity) + 2) * 8,
        TypeShape::Struct(members) => {
            let mut end = 0;
            for member in members {
                let bits = shape_bits(member)?;
                end = align(end, member, bits) + bits;
            }
            words(end)
        }
        TypeShape::Array { bounds, element } => {
            let count = bounds.iter().map(|&dim| extent(dim)).product::<u32>();
            let bits = shape_bits(element)?;
            let step = if bits <= 8 { bits } else { words(bits) };
            words(count * step)
        }
    })
}

/// Where a member of `bits` starts at or after bit `end`.
fn align(end: u32, member: &TypeShape, bits: u32) -> u32 {
    match (member, bits) {
        (TypeShape::Scalar(_), 1) => end,
        (TypeShape::Scalar(_), 8) => end.div_ceil(8) * 8,
        _ => end.div_ceil(16) * 16,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn struct_arrays_keep_every_dimension_in_row_major_declaration_order() {
        let field = TypeShape::Struct(vec![TypeShape::Scalar(sclbench_mc7::DataType::Int)]);
        let cases = [
            (vec![Bounds { lower: 1, upper: 4 }], vec![(1, 4)]),
            (
                vec![
                    Bounds { lower: 1, upper: 4 },
                    Bounds {
                        lower: -2,
                        upper: 2,
                    },
                ],
                vec![(1, 4), (-2, 2)],
            ),
            (
                vec![Bounds { lower: 1, upper: 2 }],
                vec![(1, 2), (0, 3), (-1, 1)],
            ),
        ];
        for (outer, expected) in cases {
            let mut shape = field.clone();
            for &(lower, upper) in expected.iter().skip(outer.len()).rev() {
                shape = TypeShape::Array {
                    bounds: vec![Bounds { lower, upper }],
                    element: Box::new(shape),
                };
            }
            shape = TypeShape::Array {
                bounds: outer,
                element: Box::new(shape),
            };
            let (dims, fields) = struct_fields(&shape).expect("array of struct shape");
            assert_eq!(
                dims.unwrap()
                    .iter()
                    .map(|d| (d.lower, d.upper))
                    .collect::<Vec<_>>(),
                expected
            );
            assert_eq!(fields.len(), 1);
        }
    }

    #[test]
    fn string_arrays_keep_the_two_header_bytes_in_each_element_stride() {
        for (capacity, expected) in [(1u8, 32u32), (8, 80), (254, 2048)] {
            let shape = TypeShape::Array {
                bounds: vec![Bounds { lower: 1, upper: 3 }],
                element: Box::new(TypeShape::String { capacity }),
            };
            assert_eq!(
                string_array(&shape),
                Some((vec![Bounds { lower: 1, upper: 3 }], capacity))
            );
            assert_eq!(shape_bits(&shape), Some((expected * 3).div_ceil(16) * 16));
        }
    }
}
