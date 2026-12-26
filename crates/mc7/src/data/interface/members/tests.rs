use super::*;
use crate::instr::Width;
use crate::{BlockKind, Blocks};

/// A lookup returns which declaration it found, apart from the name:
/// a temporary by its range, an element with its indices, nothing at
/// an address inside a value.
#[test]
fn a_lookup_finds_the_declaration_and_renders_its_name_last() {
    let mut interface = Interface::from_ssbpart(&[
        0x01, 0x00, 0x00, 0x08, 0x00, 0x00, 0x00, 0x05, 0x01, 0x05, 0x01, 0x05, 0x05, 0x05, 0x05,
        0x4e,
    ]);
    interface.apply_declaration_text(
        "VAR_INPUT\r\n speed : INT;\r\n limit : INT;\r\nEND_VAR\r\nVAR_TEMP\r\n scratch : INT;\r\n result : INT;\r\nEND_VAR",
    );
    let any = |_: &Temp| true;
    let cases = [
        (
            2,
            Resolution::Found(MemberRef {
                target: MemberTarget::Local(1),
                element: None,
            }),
            Some("result"),
        ),
        (
            0,
            Resolution::Found(MemberRef {
                target: MemberTarget::Local(0),
                element: None,
            }),
            Some("scratch"),
        ),
        (1, Resolution::Missing, None),
    ];
    for (byte, expected, name) in cases {
        let found = interface.resolve_member(MemberSpace::Local, None, byte, 0, any);
        assert_eq!(found, expected, "L {byte}");
        let rendered = match &found {
            Resolution::Found(reference) => interface.member_name(reference),
            _ => None,
        };
        assert_eq!(rendered.as_deref(), name, "L {byte}");
    }
}

/// The numbers of the oldest tests: `FIELD0`, `FIELD1` by position.
const FIELDS: Numbering = Numbering {
    prefix: "FIELD",
    next: 0,
};

fn entry(ty: DataType, members: Vec<SsbEntry>) -> SsbEntry {
    SsbEntry {
        ty,
        section: Section::Temp,
        label: String::new(),
        array_len: None,
        capacity: None,
        element_type: None,
        array_bounds: Vec::new(),
        element: None,
        members,
        instance_block: None,
    }
}

/// Oracle cat_ptrloc2, FC 1222: `t_s : STRUCT b0, b1 : BOOL; w : WORD;
/// d : DWORD` at L 2, then `t_a`.
fn temp_struct() -> Interface {
    let record = entry(
        DataType::Struct,
        vec![
            entry(DataType::Bool, vec![]),
            entry(DataType::Bool, vec![]),
            entry(DataType::Word, vec![]),
            entry(DataType::DWord, vec![]),
        ],
    );
    let mut iface = Interface::default();
    iface.add_members(MemberSpace::Local, &record, "TEMP1", 2, FIELDS);
    iface
}

#[test]
fn members_are_numbered_through_nested_structs_and_array_elements() {
    // STRUCT { a; inner : STRUCT { x; y }; arr : ARRAY OF STRUCT { p; q }; b }
    // numbered from the root's own number 3: a 4, inner 5, x 6, y 7, arr 8,
    // the element members 9 and 10 (the same in every element), b 11.
    let mut array = entry(DataType::Array, vec![]);
    array.array_bounds = vec![Bounds { lower: 0, upper: 1 }];
    array.array_len = Some(2);
    array.element_type = Some(DataType::Struct);
    array.element = Some(Box::new(entry(
        DataType::Struct,
        vec![entry(DataType::Word, vec![]), entry(DataType::Word, vec![])],
    )));
    let record = entry(
        DataType::Struct,
        vec![
            entry(DataType::Word, vec![]),
            entry(
                DataType::Struct,
                vec![entry(DataType::Word, vec![]), entry(DataType::Word, vec![])],
            ),
            array,
            entry(DataType::Word, vec![]),
        ],
    );
    let mut iface = Interface::default();
    let numbering = Numbering {
        prefix: "STAT",
        next: 4,
    };
    iface.add_members(MemberSpace::Instance, &record, "STAT3", 0, numbering);
    let paths = iface
        .members
        .iter()
        .map(|slot| slot.path.as_str())
        .collect::<Vec<_>>();
    assert_eq!(
        paths,
        [
            "STAT3.STAT4",
            "STAT3.STAT5",
            "STAT3.STAT5.STAT6",
            "STAT3.STAT5.STAT7",
            "STAT3.STAT8",
            "STAT3.STAT8[0]",
            "STAT3.STAT8[0].STAT9",
            "STAT3.STAT8[0].STAT10",
            "STAT3.STAT8[1]",
            "STAT3.STAT8[1].STAT9",
            "STAT3.STAT8[1].STAT10",
            "STAT3.STAT11",
        ]
    );
    assert_eq!(record.ordinal_weight(), 9);
}

#[test]
fn multidimensional_array_struct_members_use_row_major_element_offsets() {
    let mut array = entry(DataType::Array, vec![]);
    array.array_bounds = vec![Bounds { lower: 1, upper: 2 }, Bounds { lower: 3, upper: 5 }];
    array.array_len = Some(6);
    array.element_type = Some(DataType::Struct);
    array.element = Some(Box::new(entry(
        DataType::Struct,
        vec![entry(DataType::Word, vec![])],
    )));
    let mut interface = Interface::default();
    interface.add_members(MemberSpace::Local, &array, "TEMP0", 4, FIELDS);
    let elements = interface
        .members
        .iter()
        .filter(|member| member.path.contains('[') && !member.path.contains("]."))
        .map(|member| (member.path.clone(), member.byte))
        .collect::<Vec<_>>();
    assert_eq!(
        elements,
        [
            ("TEMP0[1, 3]".to_owned(), 4),
            ("TEMP0[1, 4]".to_owned(), 6),
            ("TEMP0[1, 5]".to_owned(), 8),
            ("TEMP0[2, 3]".to_owned(), 10),
            ("TEMP0[2, 4]".to_owned(), 12),
            ("TEMP0[2, 5]".to_owned(), 14),
        ]
    );
}

/// An FB with a multi-instance of FB 400 (BOOL IN, INT OUT, INT OUT) at
/// `STAT0` and an INT static after it.
fn caller_with_instance() -> Interface {
    let mut caller = Interface::from_ssbpart(&[
        1, 0, 0, 14, 0, 0, 0, 0x15, 0x90, 1, 0x11, 4, 3, 1, 1, 5, 2, 5, 2, 5, 4,
    ]);
    caller.instance_access = Some(InstanceAccess::Ar2Relative);
    caller
}

/// The BOOL at bit 0, the INTs at byte 2 and 4 of the instance, and the
/// static INT after it at byte 6.
fn instance_lines(caller: &Interface) -> Vec<String> {
    crate::decode::tests::lines(
        &[
            0x79, 0x58, 0, 0, 0xbe, 0x5a, 0, 0x10, 0xbe, 0x5a, 0, 0x20, 0xbe, 0x5a, 0, 0x30,
        ],
        caller,
    )
}

/// STEP 7 numbers the members of a multi-instance from 0, each with the
/// prefix of its own section, while the next static goes on after all of
/// them.
const POSITIONAL: [&str; 4] = ["A #STAT0.IN0", "L #STAT0.OUT1", "L #STAT0.OUT2", "L #STAT4"];

fn callee_with_names(text: &str) -> Interface {
    let mut callee = Interface::from_ssbpart(&[1, 0, 0, 6, 0, 0, 0, 1, 1, 5, 2, 5, 2]);
    callee.apply_declaration_text(text);
    callee
}

#[test]
fn a_multi_instance_is_named_by_the_block_it_instantiates() {
    let callee = callee_with_names(
        "VAR_INPUT\n go : BOOL;\nEND_VAR\nVAR_OUTPUT\n res : INT;\n alt : INT;\nEND_VAR",
    );
    let callees = Blocks::from([(BlockKind::Fb, 400, callee)]);
    let mut caller = caller_with_instance();
    // Without the callee the members keep the positional names.
    assert_eq!(instance_lines(&caller), POSITIONAL);
    crate::name_instances(&mut caller, &callees);
    assert_eq!(
        instance_lines(&caller),
        ["A #STAT0.go", "L #STAT0.res", "L #STAT0.alt", "L #STAT4"]
    );
}

#[test]
fn a_multi_instance_of_a_block_without_names_keeps_positional_ones() {
    let callee = callee_with_names("");
    let mut caller = caller_with_instance();
    crate::name_instances(&mut caller, &Blocks::from([(BlockKind::Fb, 400, callee)]));
    assert_eq!(instance_lines(&caller), POSITIONAL);
}

/// An uploaded callee has no names of its own; those a name layer gives it
/// are the ones its written source declares.
#[test]
fn a_multi_instance_takes_the_names_a_layer_gave_its_block() {
    let mut callee = callee_with_names("");
    callee.rename_declaration(1, "res");
    let mut caller = caller_with_instance();
    crate::name_instances(&mut caller, &Blocks::from([(BlockKind::Fb, 400, callee)]));
    let mut want = POSITIONAL.map(str::to_owned);
    want[1] = "L #STAT0.res".into();
    assert_eq!(instance_lines(&caller), want);
}

#[test]
fn a_callee_with_another_entry_count_names_nothing() {
    let mut callee = Interface::from_ssbpart(&[1, 0, 0, 2, 0, 0, 0, 1, 1]);
    callee.apply_declaration_text("VAR_INPUT\n go : BOOL;\nEND_VAR");
    let mut caller = caller_with_instance();
    crate::name_instances(&mut caller, &Blocks::from([(BlockKind::Fb, 400, callee)]));
    assert_eq!(instance_lines(&caller), POSITIONAL);
}

#[test]
fn members_lie_where_the_oracle_puts_them() {
    let iface = temp_struct();
    let lie = iface
        .members
        .iter()
        .map(|slot| (slot.byte, slot.bit, slot.path.as_str()))
        .collect::<Vec<_>>();
    assert_eq!(
        lie,
        [
            (2, Some(0), "TEMP1.FIELD0"),
            (2, Some(1), "TEMP1.FIELD1"),
            (4, None, "TEMP1.FIELD2"),
            (6, None, "TEMP1.FIELD3"),
        ]
    );
}

#[test]
fn bool_arrays_in_structs_keep_the_field_path_in_both_spaces() {
    let mut bits = entry(DataType::Array, vec![]);
    bits.array_bounds = vec![Bounds {
        lower: 1,
        upper: 10,
    }];
    bits.array_len = Some(10);
    bits.element_type = Some(DataType::Bool);
    bits.element = Some(Box::new(entry(DataType::Bool, vec![])));
    let record = entry(
        DataType::Struct,
        vec![
            entry(DataType::Int, vec![]),
            bits,
            entry(DataType::Word, vec![]),
        ],
    );
    let mut iface = Interface {
        instance_access: Some(InstanceAccess::Ar2Relative),
        fb_static_base: Some(0),
        ..Interface::default()
    };
    iface.add_members(MemberSpace::Local, &record, "TEMP0", 2, FIELDS);
    iface.add_members(MemberSpace::Instance, &record, "TEMP0", 8, FIELDS);
    let fields = [
        ("FIELD0", "s.a"),
        ("FIELD1", "s.bits"),
        ("FIELD1[1]", "s.bits[1]"),
        ("FIELD1[9]", "s.bits[9]"),
        ("FIELD2", "s.w"),
    ]
    .into_iter()
    .map(|(placeholder, name)| (placeholder.to_owned(), name.to_owned()))
    .collect();
    iface.name_members(
        &[("TEMP0".to_owned(), "s".to_owned())].into(),
        &[("s".to_owned(), fields)].into(),
    );
    for (space, base) in [(MemberSpace::Local, 2), (MemberSpace::Instance, 8)] {
        for (byte, bit, expected) in [(base + 2, 0, "s.bits[1]"), (base + 3, 0, "s.bits[9]")] {
            assert_eq!(
                iface.member_at(space, byte, bit, |member| member.ty == DataType::Bool),
                Some(expected.to_owned()),
                "{space:?} {byte}.{bit}"
            );
        }
        assert_eq!(
            iface.member_at(space, base + 4, 0, |member| member.ty == DataType::Word),
            Some("s.w".to_owned()),
        );
    }
}

#[test]
fn text_names_win_over_the_positional_ones() {
    let mut iface = temp_struct();
    assert_eq!(
        iface.member_at(MemberSpace::Local, 4, 0, |m| crate::datatype::fits_width(
            m.ty,
            Width::Word
        )),
        Some("TEMP1.FIELD2".to_owned())
    );
    let replacements = [("TEMP1".to_owned(), "t_s".to_owned())].into();
    let names = ["b0", "b1", "w", "d"];
    let tree_names = [(
        "t_s".to_owned(),
        names
            .iter()
            .enumerate()
            .map(|(i, name)| (format!("FIELD{i}"), format!("t_s.{name}")))
            .collect(),
    )]
    .into();
    iface.name_members(&replacements, &tree_names);
    let rows = [
        (MemberSpace::Local, 4, 0, Width::Word, Some("t_s.w")),
        (MemberSpace::Local, 6, 0, Width::Dword, Some("t_s.d")),
        (MemberSpace::Local, 2, 0, Width::Bit, Some("t_s.b0")),
        (MemberSpace::Local, 2, 1, Width::Bit, Some("t_s.b1")),
        // The width does not fit the member: the address stays.
        (MemberSpace::Local, 4, 0, Width::Dword, None),
        (MemberSpace::Local, 4, 0, Width::Byte, None),
        (MemberSpace::Local, 2, 0, Width::Byte, None),
        (MemberSpace::Local, 4, 3, Width::Bit, None),
        (MemberSpace::Instance, 4, 0, Width::Word, None),
    ];
    for (space, byte, bit, width, expected) in rows {
        assert_eq!(
            iface
                .member_at(space, byte, bit, |m| crate::datatype::fits_width(
                    m.ty, width
                ))
                .as_deref(),
            expected,
            "{space:?} {byte}.{bit} {width:?}"
        );
    }
}

#[test]
fn a_struct_the_text_lists_differently_stays_unnamed() {
    let mut iface = temp_struct();
    let replacements = [("TEMP1".to_owned(), "t_s".to_owned())].into();
    let tree_names = [(
        "t_s".to_owned(),
        [("FIELD0".to_owned(), "t_s.u".to_owned())].into(),
    )]
    .into();
    iface.name_members(&replacements, &tree_names);
    assert_eq!(
        iface.member_at(MemberSpace::Local, 4, 0, |m| crate::datatype::fits_width(
            m.ty,
            Width::Word
        )),
        None
    );
}

#[test]
fn nested_struct_names_use_the_outermost_member_at_the_shared_byte() {
    let record = entry(
        DataType::Struct,
        vec![entry(
            DataType::Struct,
            vec![entry(DataType::Struct, vec![entry(DataType::Int, vec![])])],
        )],
    );
    let mut iface = Interface {
        instance_access: Some(InstanceAccess::Ar2Relative),
        ..Interface::default()
    };
    iface.add_members(MemberSpace::Instance, &record, "STAT1", 4, FIELDS);
    let tree_names = [(
        "outer".to_owned(),
        [
            ("FIELD0".into(), "outer.nested".into()),
            ("FIELD0.FIELD0".into(), "outer.nested.inner".into()),
            (
                "FIELD0.FIELD0.FIELD0".into(),
                "outer.nested.inner.value".into(),
            ),
        ]
        .into(),
    )]
    .into();
    iface.name_members(
        &[("STAT1".to_owned(), "outer".to_owned())].into(),
        &tree_names,
    );

    assert_eq!(
        iface.member_at(MemberSpace::Instance, 4, 0, |member| member.ty
            == DataType::Struct),
        Some("outer.nested".to_owned())
    );
}

#[test]
fn member_lookup_names_struct_array_elements_and_keeps_unaligned_addresses() {
    let mut array = entry(DataType::Array, vec![]);
    array.array_bounds = vec![Bounds { lower: 0, upper: 7 }];
    array.array_len = Some(8);
    array.element_type = Some(DataType::Byte);
    array.element = Some(Box::new(entry(DataType::Byte, vec![])));
    let record = entry(DataType::Struct, vec![entry(DataType::Int, vec![]), array]);
    let mut iface = Interface {
        instance_access: Some(InstanceAccess::Ar2Relative),
        local_ranges: vec![LocalRange {
            bit: None,
            start: 2,
            end: 12,
            name: "s_s".into(),
            ty: DataType::Struct,
            array: None,
        }],
        fb_static_ranges: vec![LocalRange {
            bit: None,
            start: 8,
            end: 18,
            name: "s_s".into(),
            ty: DataType::Struct,
            array: None,
        }],
        fb_static_base: Some(0),
        ..Interface::default()
    };
    iface.add_members(MemberSpace::Local, &record, "s_s", 2, FIELDS);
    iface.add_members(MemberSpace::Instance, &record, "s_s", 8, FIELDS);
    iface.name_members(
        &BTreeMap::new(),
        &[(
            "s_s".to_owned(),
            [
                ("FIELD0".into(), "s_s.a".into()),
                ("FIELD1".into(), "s_s.arr".into()),
            ]
            .into(),
        )]
        .into(),
    );

    let fits_int = |member: &Temp| member.ty == DataType::Int && member.size == 2;
    let fits_byte = |member: &Temp| member.ty == DataType::Byte && member.size == 1;
    let rows = [
        (
            MemberSpace::Local,
            2,
            fits_int as fn(&Temp) -> bool,
            Some("s_s.a"),
        ),
        (
            MemberSpace::Local,
            7,
            fits_byte as fn(&Temp) -> bool,
            Some("s_s.arr[3]"),
        ),
        (
            MemberSpace::Local,
            5,
            fits_byte as fn(&Temp) -> bool,
            Some("s_s.arr[1]"),
        ),
        (
            MemberSpace::Instance,
            13,
            fits_byte as fn(&Temp) -> bool,
            Some("s_s.arr[3]"),
        ),
        (
            MemberSpace::Instance,
            11,
            fits_byte as fn(&Temp) -> bool,
            Some("s_s.arr[1]"),
        ),
        (
            MemberSpace::Instance,
            8,
            fits_int as fn(&Temp) -> bool,
            Some("s_s.a"),
        ),
    ];
    for (space, byte, fits, expected) in rows {
        assert_eq!(iface.member_at(space, byte, 0, fits).as_deref(), expected);
    }
    assert_eq!(
        iface.member_at(MemberSpace::Local, 3, 0, fits_int),
        None,
        "an address in the middle of an INT has no member start"
    );
    assert_eq!(
        iface.member_at(MemberSpace::Local, 2, 0, |_| true),
        Some("s_s".into()),
        "POINTER lookup chooses the outermost declaration"
    );
    assert_eq!(
        iface.member_at(MemberSpace::Instance, 8, 0, |_| true),
        Some("s_s".into())
    );
}

#[test]
fn array_of_struct_slots_are_named_by_positional_path_and_lookup() {
    let element = entry(
        DataType::Struct,
        vec![
            entry(DataType::Char, vec![]),
            entry(DataType::Byte, vec![]),
            entry(DataType::DWord, vec![]),
        ],
    );
    let mut array = entry(DataType::Array, vec![]);
    array.array_bounds = vec![Bounds { lower: 1, upper: 3 }];
    array.array_len = Some(3);
    array.element_type = Some(DataType::Struct);
    array.element = Some(Box::new(element));
    let record = entry(
        DataType::Struct,
        vec![
            entry(DataType::Int, vec![]),
            array,
            entry(DataType::DWord, vec![]),
            entry(DataType::Bool, vec![]),
        ],
    );
    let mut interface = Interface::default();
    interface.add_members(MemberSpace::Local, &record, "TEMP0", 2, FIELDS);
    let paths = [
        ("FIELD0", "s_s.a"),
        ("FIELD1", "s_s.arr"),
        ("FIELD1[2]", "s_s.arr[2]"),
        ("FIELD1[2].FIELD0", "s_s.arr[2].c"),
        ("FIELD1[2].FIELD1", "s_s.arr[2].b"),
        ("FIELD1[2].FIELD2", "s_s.arr[2].d"),
        ("FIELD2", "s_s.w"),
        ("FIELD3", "s_s.f"),
    ];
    let names = paths
        .into_iter()
        .map(|(placeholder, name)| (placeholder.to_owned(), name.to_owned()))
        .collect();
    interface.name_members(
        &[("TEMP0".to_owned(), "s_s".to_owned())].into(),
        &[("s_s".to_owned(), names)].into(),
    );
    let named = interface
        .members
        .iter()
        .filter(|slot| slot.named)
        .map(|slot| slot.path.as_str())
        .collect::<Vec<_>>();
    let placeholders = interface
        .members
        .iter()
        .map(|slot| (slot.path.as_str(), slot.placeholder.as_str()))
        .collect::<Vec<_>>();
    assert!(placeholders.contains(&("s_s.arr[2]", "FIELD1[2]")));
    assert!(placeholders.contains(&("s_s.arr[2].c", "FIELD1[2].FIELD0")));
    for path in [
        "s_s.a",
        "s_s.arr",
        "s_s.arr[2]",
        "s_s.arr[2].d",
        "s_s.w",
        "s_s.f",
    ] {
        assert!(named.contains(&path), "missing slot {path}: {named:?}");
    }
    let dword = interface
        .members
        .iter()
        .find(|slot| slot.path == "s_s.arr[2].d")
        .unwrap();
    assert_eq!(
        interface.member_at(MemberSpace::Local, dword.byte, 0, |m| {
            crate::datatype::fits_width(m.ty, Width::Dword)
        }),
        Some("s_s.arr[2].d".to_owned())
    );
    assert_eq!(
        interface.member_at(
            MemberSpace::Local,
            interface
                .members
                .iter()
                .find(|slot| slot.path == "s_s.arr[2]")
                .unwrap()
                .byte,
            0,
            |member| member.ty == DataType::Struct,
        ),
        Some("s_s.arr[2]".to_owned())
    );
    let array_byte = interface
        .members
        .iter()
        .find(|slot| slot.path == "s_s.arr")
        .unwrap()
        .byte;
    let element_byte = interface
        .members
        .iter()
        .find(|slot| slot.path == "s_s.arr[2]")
        .unwrap()
        .byte;
    assert_eq!(
        interface
            .member_at(MemberSpace::Local, element_byte, 0, |_| true)
            .as_deref(),
        Some("s_s.arr[2]")
    );
    assert_eq!(
        interface
            .member_at(MemberSpace::Local, array_byte, 0, |_| true)
            .as_deref(),
        Some("s_s.arr")
    );
}

#[test]
fn top_level_array_of_struct_slots_name_elements() {
    let element = entry(
        DataType::Struct,
        vec![entry(DataType::Int, vec![]), entry(DataType::DWord, vec![])],
    );
    let mut array = entry(DataType::Array, vec![]);
    array.array_bounds = vec![Bounds { lower: 0, upper: 2 }];
    array.array_len = Some(3);
    array.element_type = Some(DataType::Struct);
    array.element = Some(Box::new(element));
    let mut interface = Interface::default();
    interface.add_members(MemberSpace::Local, &array, "STAT0", 0, FIELDS);
    let paths = [
        ("[1]", "s_a[1]"),
        ("[1].FIELD0", "s_a[1].x"),
        ("[1].FIELD1", "s_a[1].y"),
    ]
    .into_iter()
    .map(|(placeholder, name)| (placeholder.to_owned(), name.to_owned()))
    .collect();
    interface.name_members(
        &[("STAT0".to_owned(), "s_a".to_owned())].into(),
        &[("s_a".to_owned(), paths)].into(),
    );
    assert!(
        interface
            .members
            .iter()
            .any(|slot| slot.named && slot.path == "s_a[1].x")
    );
    let element_slot = interface
        .members
        .iter()
        .find(|slot| slot.path == "s_a[1]")
        .unwrap();
    assert_eq!(
        interface.member_at(MemberSpace::Local, element_slot.byte, 0, |member| member.ty
            == DataType::Struct),
        Some("s_a[1]".to_owned())
    );
    assert_eq!(
        interface
            .member_at(MemberSpace::Local, element_slot.byte, 0, |_| true)
            .as_deref(),
        Some("s_a[1]")
    );
    assert!(
        interface
            .members
            .iter()
            .all(|slot| !slot.placeholder.is_empty())
    );
}

/// Composite formals reached through their pointers: offsets count from
/// each formal's start, the access width picks the member, and two
/// formals with a member at the same offset keep their own.
#[test]
fn pointee_members_are_looked_up_by_root_offset_and_width() {
    let element = entry(
        DataType::Struct,
        vec![
            entry(DataType::Char, vec![]),
            entry(DataType::DWord, vec![]),
        ],
    );
    let mut arr = entry(DataType::Array, vec![]);
    arr.array_bounds = vec![Bounds { lower: 1, upper: 2 }];
    arr.array_len = Some(2);
    arr.element_type = Some(DataType::Struct);
    arr.element = Some(Box::new(element));
    let rec = entry(
        DataType::Struct,
        vec![
            entry(DataType::Int, vec![]),
            entry(DataType::Bool, vec![]),
            entry(DataType::Bool, vec![]),
            arr,
        ],
    );
    let other = entry(DataType::Struct, vec![entry(DataType::Word, vec![])]);
    let mut interface = Interface::default();
    interface.add_pointee_members(&rec, "IN0", FIELDS);
    interface.add_pointee_members(&other, "IN1", FIELDS);
    let names = |pairs: &[(&str, &str)]| -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(key, name)| ((*key).to_owned(), (*name).to_owned()))
            .collect()
    };
    interface.name_members(
        &names(&[("IN0", "rec"), ("IN1", "other")]),
        &[
            (
                "rec".to_owned(),
                names(&[
                    ("FIELD0", "rec.a"),
                    ("FIELD2", "rec.ready"),
                    ("FIELD3", "rec.arr"),
                    ("FIELD3[2]", "rec.arr[2]"),
                    ("FIELD3[2].FIELD1", "rec.arr[2].d"),
                ]),
            ),
            ("other".to_owned(), names(&[("FIELD0", "other.w")])),
        ]
        .into(),
    );
    let d_byte = interface
        .members
        .iter()
        .find(|slot| slot.path == "rec.arr[2].d")
        .map(|slot| slot.byte)
        .expect("the DWORD of the second element has a slot");
    let rows = [
        ("rec", 0, 0, Width::Word, Some("rec.a")),
        ("REC", 0, 0, Width::Word, Some("rec.a")),
        ("rec", 2, 1, Width::Bit, Some("rec.ready")),
        ("rec", d_byte, 0, Width::Dword, Some("rec.arr[2].d")),
        ("rec", d_byte, 0, Width::Byte, None),
        ("rec", 0, 0, Width::Dword, None),
        ("other", 0, 0, Width::Word, Some("other.w")),
        ("other", 2, 1, Width::Bit, None),
    ];
    for (root, byte, bit, width, expected) in rows {
        assert_eq!(
            interface
                .pointee_member_at(root, byte, bit, |m| crate::datatype::fits_width(
                    m.ty, width
                ))
                .as_deref(),
            expected,
            "{root} {byte}.{bit} {width:?}"
        );
    }
}

/// An ARRAY of scalars is the formal's only leaf: its elements are the
/// members, named from the formal's own name.
#[test]
fn pointee_array_of_scalars_names_its_elements() {
    let mut array = entry(DataType::Array, vec![]);
    array.array_bounds = vec![Bounds { lower: 1, upper: 3 }];
    array.array_len = Some(3);
    array.element_type = Some(DataType::Int);
    array.element = Some(Box::new(entry(DataType::Int, vec![])));
    let mut interface = Interface::default();
    interface.add_pointee_members(&array, "IO0", FIELDS);
    interface.name_members(
        &[("IO0".to_owned(), "io_a".to_owned())].into(),
        &BTreeMap::new(),
    );
    let fits_int = |m: &Temp| crate::datatype::fits_width(m.ty, Width::Word);
    assert_eq!(
        interface
            .pointee_member_at("io_a", 2, 0, fits_int)
            .as_deref(),
        Some("io_a[2]")
    );
    assert_eq!(interface.pointee_member_at("io_a", 6, 0, fits_int), None);
}

fn member_slot(byte: u16, path: &str, tree: TypeTree) -> MemberSlot {
    MemberSlot {
        space: MemberSpace::Instance,
        root: path.split('.').next().unwrap_or(path).into(),
        byte,
        bit: None,
        ty: match &tree {
            TypeTree::Scalar(ty) => *ty,
            TypeTree::Attrs { inner, .. } => match inner.as_ref() {
                TypeTree::Scalar(ty) => *ty,
                _ => DataType::Struct,
            },
            _ => DataType::Struct,
        },
        size: 4,
        depth: 1,
        array: None,
        placeholder: String::new(),
        path: path.into(),
        named: true,
        of_instance: None,
        recorded: false,
        tree: Some(tree),
    }
}

/// A member actual matches by whole type tree, names ignored; equal-size
/// parent and child differ by nesting, and ties, unavailable types,
/// bounds, lengths, block numbers or attributes refuse.
#[test]
fn member_by_tree_matches_the_declared_type_not_its_name() {
    let pair = TypeTree::Struct(vec![
        TypeTree::Scalar(DataType::Int),
        TypeTree::Scalar(DataType::Bool),
    ]);
    let tree = TypeTree::Struct(vec![pair.clone()]);
    let array = |upper| TypeTree::Array {
        bounds: vec![Bounds { lower: 1, upper }],
        element: Box::new(TypeTree::Scalar(DataType::Int)),
    };
    let string = |capacity| TypeTree::String { capacity };
    let instance = |number| TypeTree::Instance {
        block: InstanceBlock {
            kind: BlockKind::Fb,
            number,
        },
        shape: Box::new(TypeTree::Struct(vec![TypeTree::Scalar(DataType::Int)])),
    };
    let attrs = TypeAttrs::parse(&[b"{S7_m_c := 'true'}".to_vec()]).unwrap();
    let mut attributed = pair.clone();
    attributed.set_attrs(attrs.clone());
    let cases: Vec<(TypeTree, Vec<MemberSlot>, Option<&str>)> = vec![
        (
            pair.clone(),
            vec![member_slot(0, "renamed", pair.clone())],
            Some("renamed"),
        ),
        (
            pair.clone(),
            vec![
                member_slot(0, "one", pair.clone()),
                member_slot(0, "two", pair.clone()),
            ],
            None,
        ),
        (
            pair.clone(),
            vec![member_slot(0, "parent", tree.clone())],
            None,
        ),
        (
            tree.clone(),
            vec![member_slot(0, "child", pair.clone())],
            None,
        ),
        (
            pair.clone(),
            vec![member_slot(0, "parent", tree.clone())],
            None,
        ),
        (
            tree.clone(),
            vec![member_slot(0, "parent", tree.clone())],
            Some("parent"),
        ),
        (array(2), vec![member_slot(0, "a", array(2))], Some("a")),
        (array(3), vec![member_slot(0, "a", array(2))], None),
        (string(8), vec![member_slot(0, "s", string(8))], Some("s")),
        (string(10), vec![member_slot(0, "s", string(8))], None),
        (
            instance(20),
            vec![member_slot(0, "i", instance(20))],
            Some("i"),
        ),
        (instance(21), vec![member_slot(0, "i", instance(20))], None),
        (
            attributed.clone(),
            vec![member_slot(0, "a", attributed.clone())],
            Some("a"),
        ),
        (attributed, vec![member_slot(0, "a", pair.clone())], None),
        (
            TypeTree::Unavailable,
            vec![member_slot(0, "u", TypeTree::Unavailable)],
            None,
        ),
    ];
    for (wanted, members, expected) in cases {
        let interface = Interface {
            members,
            ..Interface::default()
        };
        assert_eq!(
            interface
                .member_by_tree(MemberSpace::Instance, 0, 0, &wanted)
                .as_deref(),
            expected,
            "{wanted:?}"
        );
    }
    // `S7_server = connection` on both leaves the trees equal.
    let connection = TypeAttrs::parse(&[b"{S7_server := 'connection'}".to_vec()]).unwrap();
    assert_eq!(connection, TypeAttrs::default());
    let mut connection_tree = pair.clone();
    connection_tree.set_attrs(connection);
    assert_eq!(connection_tree, pair);

    // A candidate at the address whose type is unknown refuses the match,
    // even when another candidate has the wanted tree.
    for unknown_tree in [None, Some(TypeTree::Unavailable)] {
        let mut unknown = member_slot(0, "unknown", pair.clone());
        unknown.tree = unknown_tree;
        let interface = Interface {
            members: vec![member_slot(0, "known", pair.clone()), unknown],
            ..Interface::default()
        };
        assert_eq!(
            interface
                .member_by_tree(MemberSpace::Instance, 0, 0, &pair)
                .as_deref(),
            None
        );
    }
}

#[test]
fn a_composite_formal_without_its_declaration_has_no_type_tree() {
    let tree = TypeTree::Struct(vec![TypeTree::Scalar(DataType::Int)]);
    let interface = Interface {
        declarations: vec![Declaration {
            name: "x".into(),
            section: Section::In,
            ty: DataType::Struct,
            shape: None,
        }],
        type_trees: [("x".into(), tree.clone())].into(),
        ..Interface::default()
    };
    let formal = |name: &str, section, ty| CallFormal {
        name: name.into(),
        section,
        ty,
        shape: None,
    };
    assert_eq!(
        interface.formal_type_tree(&formal("x", Section::In, DataType::Struct)),
        Some(tree.clone())
    );
    assert_eq!(
        interface.formal_type_tree(&formal("x", Section::InOut, DataType::Struct)),
        None
    );
    assert_eq!(
        interface.formal_type_tree(&formal("y", Section::In, DataType::Array)),
        None
    );
    assert_eq!(
        interface.formal_type_tree(&formal("z", Section::In, DataType::Int)),
        TypeTree::scalar(DataType::Int)
    );
}
