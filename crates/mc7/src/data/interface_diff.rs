use super::interface::Interface;

/// Whether an interface record declares nothing: no bytes, or a record whose decoded
/// declarations are empty (STEP 7 writes 8 bytes for a failed online interface).
pub fn interface_is_empty(bytes: &[u8]) -> bool {
    if bytes.is_empty() {
        return true;
    }
    Interface::try_from_ssbpart(bytes).is_some_and(|interface| interface.declarations().is_empty())
}

#[derive(Debug, PartialEq, Eq)]
pub enum InterfaceDiff {
    None,
    /// A difference no source can give.
    Excused(&'static str),
    Differs,
}

/// How the interface records (SSBPART) of two code blocks differ.
/// Two differences carry no runtime meaning:
/// - `SSBPART-pad`: when the 7-byte header's `7 + list_len + val_len` is odd,
///   STEP 7 appends 1 uninitialized alignment byte (`len == end + 1`); either
///   side may hold any filler byte.
/// - `SSBPART-number`: bytes 1-2 hold the block's own number (LE) on one side
///   and `00 00` on the other.
pub fn interface_note(number: u32, o: &[u8], n: &[u8]) -> InterfaceDiff {
    if o == n {
        return InterfaceDiff::None;
    }
    if o.len() != n.len() || o.len() < 7 || o[0] != n[0] || !matches!(o[0], 1 | 5) {
        return InterfaceDiff::Differs;
    }
    let end = |b: &[u8]| {
        7usize
            + usize::from(u16::from_le_bytes([b[3], b[4]]))
            + usize::from(u16::from_le_bytes([b[5], b[6]]))
    };
    let (end_o, end_n) = (end(o), end(n));
    if end_o != end_n || end_o > o.len() {
        return InterfaceDiff::Differs;
    }
    let own = u16::try_from(number).map(u16::to_le_bytes).ok();
    let number_diff = o[1..3] != n[1..3];
    if number_diff
        && !own.is_some_and(|own| {
            (o[1..3] == own && n[1..3] == [0, 0]) || (o[1..3] == [0, 0] && n[1..3] == own)
        })
    {
        return InterfaceDiff::Differs;
    }
    if o[3..end_o] != n[3..end_o] {
        return InterfaceDiff::Differs;
    }
    let pad_diff = o[end_o..] != n[end_o..];
    if pad_diff && !(end_o % 2 == 1 && o.len() == end_o + 1) {
        return InterfaceDiff::Differs;
    }
    match (number_diff, pad_diff) {
        (true, true) => InterfaceDiff::Excused("SSBPART-number, SSBPART-pad"),
        (true, false) => InterfaceDiff::Excused("SSBPART-number"),
        (false, true) => InterfaceDiff::Excused("SSBPART-pad"),
        (false, false) => InterfaceDiff::None,
    }
}

#[cfg(test)]
mod tests {
    use super::{InterfaceDiff, interface_note};

    fn iface(ty: u8, number: u16, payload: &[u8], pads: &[u8]) -> Vec<u8> {
        let mut b = vec![ty];
        b.extend_from_slice(&number.to_le_bytes());
        b.extend_from_slice(&(payload.len() as u16).to_le_bytes());
        b.extend_from_slice(&0u16.to_le_bytes());
        b.extend_from_slice(payload);
        b.extend_from_slice(pads);
        b
    }

    #[test]
    fn equal_bytes_and_excused_pad_are_the_same_interface() {
        let clean = iface(1, 0, &[2, 5], &[0]);
        assert_eq!(interface_note(7, &clean, &clean), InterfaceDiff::None);
        let other_pad = iface(1, 0, &[2, 5], &[0x3b]);
        assert_eq!(
            interface_note(7, &clean, &other_pad),
            InterfaceDiff::Excused("SSBPART-pad")
        );
        assert_eq!(
            interface_note(7, &other_pad, &clean),
            InterfaceDiff::Excused("SSBPART-pad")
        );
    }

    #[test]
    fn the_blocks_own_number_in_bytes_1_to_2_is_excused() {
        let clean = iface(1, 0, &[2, 5], &[0]);
        let own = iface(1, 7, &[2, 5], &[0]);
        assert_eq!(
            interface_note(7, &clean, &own),
            InterfaceDiff::Excused("SSBPART-number")
        );
        assert_eq!(
            interface_note(7, &own, &clean),
            InterfaceDiff::Excused("SSBPART-number")
        );
        let own_pad = iface(1, 7, &[2, 5], &[0x3b]);
        let clean_pad = iface(1, 0, &[2, 5], &[0x20]);
        assert_eq!(
            interface_note(7, &own_pad, &clean_pad),
            InterfaceDiff::Excused("SSBPART-number, SSBPART-pad")
        );
        let other_number = iface(1, 8, &[2, 5], &[0]);
        assert_eq!(
            interface_note(7, &clean, &other_number),
            InterfaceDiff::Differs
        );
    }

    #[test]
    fn a_different_type_or_payload_or_shape_differs() {
        let clean = iface(1, 0, &[2, 5], &[0]);
        for other in [
            iface(5, 0, &[2, 5], &[0]),
            iface(1, 0, &[2, 6], &[0]),
            iface(1, 0, &[2, 5], &[0, 0]),
            vec![1, 0, 0],
        ] {
            assert_eq!(interface_note(7, &clean, &other), InterfaceDiff::Differs);
        }
    }
}
