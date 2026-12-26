use crate::ops::import_build::stamps::{stamp_damage, stamp_other, stamp_same};
use crate::s7p_read::CodeFacts;

fn facts(code: &[u8], interface: usize) -> CodeFacts {
    CodeFacts {
        code: code.to_vec(),
        local_data: 0,
        interface: vec![0; interface],
        code_stamp: vec![1],
        interface_stamp: vec![2],
    }
}

fn iface(number: u16, pad: u8) -> Vec<u8> {
    vec![
        1,
        (number & 0xff) as u8,
        (number >> 8) as u8,
        2,
        0,
        0,
        0,
        2,
        5,
        pad,
    ]
}

#[test]
fn stamp_damage_reads_code_local_data_and_interface_size() {
    let before = facts(&[1, 2, 3, 4], 20);
    let same = facts(&[1, 2, 3, 4], 20);
    assert_eq!(stamp_damage("FB2", &before, Some(&same)), None);
    let empty = facts(&[], 20);
    assert_eq!(
        stamp_damage("FB2", &before, Some(&empty)).as_deref(),
        Some("wrote another block (code 4->0)")
    );
    let other = facts(&[1, 2, 3, 5], 20);
    assert_eq!(
        stamp_damage("FB2", &before, Some(&other)).as_deref(),
        Some("wrote another block (code 4->4)")
    );
    let longer = facts(&[1, 2, 3, 4, 5], 20);
    assert_eq!(
        stamp_damage("FB2", &before, Some(&longer)).as_deref(),
        Some("wrote another block (code 4->5)")
    );
    let mut local = facts(&[1, 2, 3, 4], 20);
    local.local_data = 4;
    assert_eq!(
        stamp_damage("FB2", &before, Some(&local)).as_deref(),
        Some("wrote another block (local_data 0->4)")
    );
    let interface = facts(&[1, 2, 3, 4], 8);
    assert_eq!(
        stamp_damage("FB2", &before, Some(&interface)).as_deref(),
        Some("wrote another block (interface 20->8)")
    );
    assert_eq!(
        stamp_damage("FB2", &before, None).as_deref(),
        Some("wrote another block (code 4->0)")
    );
    let same_size = facts(&[1, 2, 3, 4], 20);
    assert_eq!(stamp_damage("FB2", &before, Some(&same_size)), None);
}

#[test]
fn an_excused_interface_difference_is_the_same_block() {
    let mut was = facts(&[1, 2, 3, 4], 10);
    was.interface = iface(0, 0);
    let mut own = was.clone();
    own.interface = iface(2, 0x3b);
    assert!(stamp_same("FB2", &was, &own));
    assert_eq!(stamp_other("FB2", &was, Some(&own)), None);
    assert_eq!(stamp_damage("FB2", &was, Some(&own)), None);
}

#[test]
fn a_same_size_different_interface_type_is_damage() {
    let mut was = facts(&[1, 2, 3, 4], 10);
    was.interface = iface(0, 0);
    let mut now = was.clone();
    now.interface[0] = 5;
    assert!(!stamp_same("FB2", &was, &now));
    assert_eq!(
        stamp_other("FB2", &was, Some(&now)).as_deref(),
        Some("interface bytes")
    );
    assert_eq!(
        stamp_damage("FB2", &was, Some(&now)).as_deref(),
        Some("wrote another block (interface bytes)")
    );
}
