//! The labels the compiler stores with a block: the source's own, renamed
//! A000, A001, ... in declaration order, and the compiler's from A7d0.

/// The labels of the source by the offset of the instruction they name.
/// The compiler numbers its own labels from A7d0 and renames the labels
/// of the source A000, A001, ... in their declaration order (oracle
/// lift398 FB9921: `skipit` is `A000`, lift394 FB9880).
pub(crate) fn user_labels<'a>(
    labelled: impl Iterator<Item = (usize, &'a str)>,
) -> std::collections::BTreeMap<usize, String> {
    label_names(labelled)
        .filter(|(_, name)| label_number(name).is_some_and(|number| number < FIRST_OWN))
        .map(|(offset, name)| (offset, name.to_owned()))
        .collect()
}

/// The compiler's own labels from A7d0 by offset, by their number: the
/// order the compiler took them in (`super::numbered`).
pub(crate) fn compiler_labels<'a>(
    labelled: impl Iterator<Item = (usize, &'a str)>,
) -> std::collections::BTreeMap<usize, u16> {
    label_names(labelled)
        .filter_map(|(offset, name)| Some((offset, label_number(name)?)))
        .filter(|&(_, number)| number >= FIRST_OWN)
        .collect()
}

/// The first number of the compiler's own labels, A7d0.
pub(super) const FIRST_OWN: u16 = 0x7d0;

fn label_names<'a>(
    labelled: impl Iterator<Item = (usize, &'a str)>,
) -> impl Iterator<Item = (usize, &'a str)> {
    labelled.flat_map(|(offset, text)| text.split(": ").map(move |name| (offset, name)))
}

/// The number of a label `Annn`, three hex digits.
fn label_number(name: &str) -> Option<u16> {
    name.strip_prefix('A')
        .filter(|digits| {
            digits.len() == 3
                && digits
                    .bytes()
                    .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
        })
        .and_then(|digits| u16::from_str_radix(digits, 16).ok())
}
