mod common;

use common::*;

#[test]
fn contact_plain_and_negated() {
    let plain = render_fb(&[contact_network(1, 1)]).unwrap();
    assert!(plain.contains("<Part UId=\"10\" Name=\"Contact\" />"));
    assert!(!has(&plain, "Component", &[("Name", "Data_DB")]));
    let negated = render_fb(&[net(
        1,
        1,
        "LAD_CLASSIC",
        &flgnet(
            "<Part UId=\"10\" Gate=\"Contact\"><Negated PinName=\"operand\" /></Part>\
<ORef UId=\"20\" RefId=\"1\" /><ORef UId=\"21\" />",
            "<Wire UId=\"1\"><Powerrail /><PCon UId=\"10\" PinName=\"in\" /></Wire>\
<Wire UId=\"2\"><OCon UId=\"20\" /><PCon UId=\"10\" PinName=\"operand\" /></Wire>\
<Wire UId=\"3\"><PCon UId=\"10\" PinName=\"out\" /><OCon UId=\"21\" /></Wire>",
            "LAD_CLASSIC",
            "14.0.0.2",
        ),
    )])
    .unwrap();
    assert!(negated.contains("<Negated Name=\"operand\" />"));
}

#[test]
fn coils_and_move() {
    for gate in ["Coil", "RCoil", "SCoil"] {
        let parts = format!(
            "<Part UId=\"10\" Gate=\"{gate}\" /><ORef UId=\"20\" RefId=\"1\" /><ORef UId=\"21\" />"
        );
        let wires = "<Wire UId=\"1\"><Powerrail /><PCon UId=\"10\" PinName=\"in\" /></Wire>\
<Wire UId=\"2\"><OCon UId=\"20\" /><PCon UId=\"10\" PinName=\"operand\" /></Wire>\
<Wire UId=\"3\"><PCon UId=\"10\" PinName=\"out\" /><OCon UId=\"21\" /></Wire>";
        let xml = render_fb(&[net(
            1,
            1,
            "LAD_CLASSIC",
            &flgnet(&parts, wires, "LAD_CLASSIC", "14.0.0.2"),
        )])
        .unwrap();
        assert!(xml.contains(&format!("<Part UId=\"10\" Name=\"{gate}\" />")));
    }
    let xml = render_fb(&[net(
        1,
        1,
        "LAD_CLASSIC",
        &flgnet(
            "<Part UId=\"10\" Gate=\"Move\" DisableENO=\"true\">\
<TemplateValue Name=\"Card\" Type=\"Cardinality\">1</TemplateValue></Part>\
<ORef UId=\"20\" RefId=\"1\" /><ORef UId=\"21\" />",
            "<Wire UId=\"1\"><Powerrail /><PCon UId=\"10\" PinName=\"en\" /></Wire>\
<Wire UId=\"2\"><OCon UId=\"20\" /><PCon UId=\"10\" PinName=\"in\" /></Wire>\
<Wire UId=\"3\"><PCon UId=\"10\" PinName=\"out1\" /><OCon UId=\"21\" /></Wire>",
            "LAD_CLASSIC",
            "14.0.0.2",
        ),
    )])
    .unwrap();
    assert!(xml.contains("<Part UId=\"10\" Name=\"Move\" DisabledENO=\"true\">"));
    assert!(xml.contains("<TemplateValue Name=\"Card\" Type=\"Cardinality\">1</TemplateValue>"));
}

#[test]
fn literal_constants_and_hardware_constant() {
    let cases = [
        (
            "_x0031_6_x0023_0002",
            "16#0002",
            "Word",
            "Hex",
            "Word",
            "16#0002",
        ),
        ("-12", "-12", "Int", "Dec_signed", "Int", "-12"),
        ("123456", "123456", "DInt", "Dec_signed", "DInt", "123456"),
        ("TRUE", "TRUE", "Bool", "Bool", "Bool", "TRUE"),
    ];
    for (encoded, value, typ, format, want_type, want_value) in cases {
        let xml = render(
            BlockKind::Fb,
            1,
            "Mixer_A",
            &meta_fb(),
            &iface_fb(""),
            &ids(&[ident_const(1, encoded, value, typ, format)]),
            &[],
            &[contact_network(1, 1)],
            &[],
        )
        .unwrap();
        assert!(xml.contains(&format!("<ConstantType>{want_type}</ConstantType>")));
        assert!(xml.contains(&format!("<ConstantValue>{want_value}</ConstantValue>")));
    }
    let xml = render(
        BlockKind::Fb,
        1,
        "Mixer_A",
        &meta_fb(),
        &iface_fb(""),
        &ids(&[ident_hw(1)]),
        &[],
        &[contact_network(1, 1)],
        &[],
    )
    .unwrap();
    assert!(has(
        &xml,
        "Access",
        &[("UId", "20"), ("Scope", "GlobalConstant")]
    ));
    assert!(has(&xml, "Constant", &[("Name", "HW_A")]));
}

#[test]
fn global_db_and_tag_operands() {
    let xml = render(
        BlockKind::Fb,
        1,
        "Mixer_A",
        &meta_fb(),
        &iface_fb(""),
        &ids(&[ident_db(1)]),
        &[],
        &[contact_network(1, 1)],
        &[],
    )
    .unwrap();
    assert!(has(
        &xml,
        "Access",
        &[("UId", "20"), ("Scope", "GlobalVariable")]
    ));
    assert!(has(&xml, "Component", &[("Name", "Data_DB")]));
    assert!(has(&xml, "Component", &[("Name", "Flag")]));
    for (name, range, typ) in [("Tag_M", "Memory", "Bool"), ("Tag_Q", "Output", "Word")] {
        let xml = render(
            BlockKind::Fb,
            1,
            "Mixer_A",
            &meta_fb(),
            &iface_fb(""),
            &ids(&[ident_simple(1, name, range, typ)]),
            &[],
            &[contact_network(1, 1)],
            &[],
        )
        .unwrap();
        assert!(has(&xml, "Component", &[("Name", name)]));
        assert!(has(
            &xml,
            "Access",
            &[("UId", "20"), ("Scope", "GlobalVariable")]
        ));
    }
    for typ in ["TO_PositioningAxis", "TO_SynchronousAxis"] {
        let xml = render(
            BlockKind::Fb,
            1,
            "Mixer_A",
            &meta_fb(),
            &iface_fb(""),
            &ids(&[ident_to(1, "Axis_1", typ)]),
            &[],
            &[contact_network(1, 1)],
            &[],
        )
        .unwrap();
        assert!(has(&xml, "Component", &[("Name", "Axis_1")]));
    }
}

fn lref_network(name: &str, version_id: &str) -> (String, String) {
    let ids_doc = ids(&[
        ident_lib(1, name, version_id, 1, "10", name),
        ident_instance(2, "Axis_DB", name, version_id),
        ident_to(3, "Axis_1", "TO_PositioningAxis"),
    ]);
    let parts = "<LRef UId=\"10\" RefId=\"1\"><Instance UId=\"11\" RefId=\"2\" /></LRef>\
<ORef UId=\"20\" RefId=\"3\" />";
    let wires = "<Wire UId=\"1\"><Powerrail /><PCon UId=\"10\" PinName=\"en\" /></Wire>\
<Wire UId=\"2\"><OCon UId=\"20\" /><PCon UId=\"10\" PinName=\"Axis\" /></Wire>";
    let network = net(
        1,
        1,
        "LAD_CLASSIC",
        &flgnet(parts, wires, "LAD_CLASSIC", "14.0.0.2"),
    );
    (ids_doc, network)
}

#[test]
fn lref_instructions_with_instance_and_version() {
    for (name, version_id, version) in [
        ("MC_POWER", "9ace6d5d-c268-d8e3-586a-3baf83dfb5e7", "4.0"),
        ("SinaParaS", "001ae9e9-94c1-4c69-8a19-5bd80b796604", "1.0"),
    ] {
        let (ids_doc, network) = lref_network(name, version_id);
        let xml = render(
            BlockKind::Fb,
            1,
            "Mixer_A",
            &meta_fb(),
            &iface_fb(""),
            &ids_doc,
            &[],
            &[network],
            &[],
        )
        .unwrap();
        assert!(has(
            &xml,
            "Part",
            &[("UId", "10"), ("Name", name), ("Version", version)]
        ));
        assert!(has(
            &xml,
            "Instance",
            &[("Scope", "GlobalVariable"), ("UId", "11")]
        ));
        assert!(has(&xml, "Component", &[("Name", "Axis_DB")]));
    }
}

#[test]
fn titles_are_localized_text_items() {
    let title = "<Comment RefID=\"1\"><DictEntry Language=\"en-US\">Start A</DictEntry>\
<DictEntry Language=\"de-DE\">Start A DE</DictEntry></Comment>"
        .to_owned();
    let xml = render(
        BlockKind::Fb,
        1,
        "Mixer_A",
        &meta_fb(),
        &iface_fb(""),
        &ids_basic(),
        &[title],
        &[contact_network(1, 1)],
        &[],
    )
    .unwrap();
    assert!(xml.contains("<MultilingualText ID=\"2\" CompositionName=\"Title\">"));
    assert!(xml.contains("<Culture>en-US</Culture>"));
    assert!(xml.contains("<Text>Start A</Text>"));
    assert!(xml.contains("<Culture>de-DE</Culture>"));
}

#[test]
fn ob_post_servo_empty_network_and_input_section() {
    let xml = render(
        BlockKind::Ob,
        95,
        "PostServo_A",
        &meta_ob(),
        &iface_ob(),
        &ids_basic(),
        &[],
        &[net(1, 1, "LAD_CLASSIC", ""), contact_network(2, 2)],
        &[],
    )
    .unwrap();
    assert!(xml.contains("<SW.Blocks.OB ID=\"0\">"));
    assert!(xml.contains("<SecondaryType>PostServo</SecondaryType>"));
    assert!(xml.contains("<Member Name=\"Input_A\" Datatype=\"Bool\" Accessibility=\"Public\" Informative=\"true\" />"));
    assert!(xml.contains("<NetworkSource />"));
}

#[test]
fn ob_program_cycle_and_cyclic_interrupt_sections() {
    let iface = concat!(
        "<BlockInterface Version=\"2.0\"><Part Kind=\"BlockSource\"><Payload><Root>",
        "<Member ID=\"2\" Name=\"Input\" SubPartIndex=\"2\" StdO=\"0\">",
        "<Member ID=\"51\" Name=\"Input_A\" RID=\"0x02000001\" StdO=\"0\" LID=\"9\" MFlags=\"23\" />",
        "<Member ID=\"52\" Name=\"Input_B\" RID=\"0x02000005\" StdO=\"0\" LID=\"10\" MFlags=\"23\" />",
        "</Member>",
        "<Member ID=\"6\" Name=\"Temp\" SubPartIndex=\"0\" StdO=\"0\" />",
        "<Member ID=\"8\" Name=\"Constant\" SubPartIndex=\"1\" StdO=\"0\" />",
        "</Root></Payload><SubParts>",
        "<Part Kind=\"TempSection\" Info=\"x\"><Payload><Member><Member ID=\"53\" Name=\"Temp_A\" RID=\"0x02000001\" StdO=\"0\" LID=\"11\" /><Member ID=\"54\" Name=\"Temp_B\" RID=\"0x0200000B\" StdO=\"16\" LID=\"13\" v=\"2\" /></Member></Payload></Part>",
        "<Part /><Part Kind=\"InputSection\" Info=\"x\"><Payload><Member><Member ID=\"51\" Name=\"Input_A\" RID=\"0x02000001\" StdO=\"0\" LID=\"9\" MFlags=\"23\" /><Member ID=\"52\" Name=\"Input_B\" RID=\"0x02000005\" StdO=\"0\" LID=\"10\" MFlags=\"23\" /></Member></Payload></Part>",
        "</SubParts></Part></BlockInterface>"
    );
    for (constant, secondary) in [
        ("OB_Main", "ProgramCycle"),
        ("OB_Cyclic interrupt", "CyclicInterrupt"),
    ] {
        let xml = render(
            BlockKind::Ob,
            30,
            "Cycle_A",
            &meta_ob_type(constant),
            iface,
            &ids_basic(),
            &[],
            &[contact_network(1, 1)],
            &[],
        )
        .unwrap();
        assert!(xml.contains(&format!("<SecondaryType>{secondary}</SecondaryType>")));
        assert!(xml.contains("<Number>30</Number>"));
        assert!(has(
            &xml,
            "Member",
            &[
                ("Name", "Input_A"),
                ("Datatype", "Bool"),
                ("Accessibility", "Public"),
                ("Informative", "true")
            ]
        ));
        assert!(has(
            &xml,
            "Member",
            &[("Name", "Temp_B"), ("Datatype", "Time")]
        ));
        assert!(!xml.contains("Name=\"Temp_B\" Datatype=\"Time\" Accessibility"));
    }
}

#[test]
fn trigger_interface_adds_sections_under_member() {
    let trigger = concat!(
        "<BlockInterface Version=\"2.0\"><Part Kind=\"BlockSource\" ",
        "BlockRID=\"0x020503E9\" ",
        "VersionElement=\"_BIVE:R_TRIG_1500/1.0.3/00000000-0000-0000-0000-000000000001\">",
        "<Payload><Root>",
        "<Member Name=\"Input\"><Member Name=\"CLK\" RID=\"0x02000001\" /></Member>",
        "<Member Name=\"Output\"><Member Name=\"Q\" RID=\"0x02000001\" /></Member>",
        "<Member Name=\"InOut\" />",
        "<Member Name=\"Static\"><Member Name=\"Stat_Bit\" RID=\"0x02000001\" /></Member>",
        "<Member Name=\"Temp\" />",
        "</Root></Payload></Part></BlockInterface>"
    );
    let triggers = [LadTrigger {
        number: 1001,
        interface: trigger.as_bytes(),
    }];
    let iface = iface_fb(
        "<Member ID=\"20\" Name=\"Clock_A\" RID=\"0x020503E9\" Type=\"R_TRIG\" SubPartIndex=\"6\" StdO=\"0\" LID=\"1\" MFlags=\"527\" />",
    )
    .replace(
        "<Part /><Part /><Part /></SubParts>",
        "<Part /><Part /><Part Block=\"R_TRIG\" LibElement=\"00000000-0000-0000-0000-000000000001:R_TRIG_1500:1.0.3\" /></SubParts>",
    );
    let xml = render(
        BlockKind::Fb,
        1,
        "Mixer_A",
        &meta_fb(),
        &iface,
        &ids_basic(),
        &[],
        &[contact_network(1, 1)],
        &triggers,
    )
    .unwrap();
    assert!(has(
        &xml,
        "Member",
        &[
            ("Name", "Clock_A"),
            ("Datatype", "R_TRIG"),
            ("Version", "1.0")
        ]
    ));
    assert!(has(&xml, "Section", &[("Name", "Input")]));
    assert!(has(
        &xml,
        "Member",
        &[("Name", "CLK"), ("Datatype", "Bool")]
    ));
    assert!(has(&xml, "Section", &[("Name", "Static")]));
    assert!(has(
        &xml,
        "Member",
        &[("Name", "Stat_Bit"), ("Datatype", "Bool")]
    ));
}

#[test]
fn refuses_malformed_scl_and_unknown_language() {
    let scl = net(2, 2, "SCL", "<SCLSource />");
    assert!(
        refused_fb(&[contact_network(1, 1), scl]).starts_with("network 2: unexpected SCLSource")
    );
    let weird = net(2, 2, "FBD_CLASSIC", "");
    assert!(refused_fb(&[contact_network(1, 1), weird]).contains("network 2:"));
    assert_eq!(
        refused_fb(&[net(1, 1, "SCL", "<SCLSource />")]),
        "missing LAD networks"
    );
}

#[test]
fn refuses_unknown_part_operand_pin_wire_terminal() {
    let gate = net(
        1,
        1,
        "LAD_CLASSIC",
        &flgnet(
            "<Part UId=\"10\" Gate=\"Timer\" /><ORef UId=\"20\" RefId=\"1\" /><ORef UId=\"21\" />",
            "<Wire UId=\"1\"><Powerrail /><PCon UId=\"10\" PinName=\"in\" /></Wire>\
<Wire UId=\"2\"><OCon UId=\"20\" /><PCon UId=\"10\" PinName=\"operand\" /></Wire>\
<Wire UId=\"3\"><PCon UId=\"10\" PinName=\"out\" /><OCon UId=\"21\" /></Wire>",
            "LAD_CLASSIC",
            "14.0.0.2",
        ),
    );
    assert!(refused_fb(&[gate]).contains("network 1: unsupported gate Timer"));

    let bad_operand = "<Ident Name=\"Odd\" Scope=\"Global\" RefId=\"1\"><Access><OddAccess Type=\"Bool\" /></Access></Ident>";
    let xml_err = render(
        BlockKind::Fb,
        1,
        "Mixer_A",
        &meta_fb(),
        &iface_fb(""),
        &ids(&[bad_operand.to_owned()]),
        &[],
        &[contact_network(1, 1)],
        &[],
    )
    .unwrap_err()
    .to_string();
    assert!(xml_err.contains("network 1: unsupported operand OddAccess"));

    let bad_pin = net(
        1,
        1,
        "LAD_CLASSIC",
        &flgnet(
            "<Part UId=\"10\" Gate=\"Contact\" /><ORef UId=\"20\" RefId=\"1\" /><ORef UId=\"21\" />",
            "<Wire UId=\"1\"><Powerrail /><PCon UId=\"10\" PinName=\"bogus\" /></Wire>\
<Wire UId=\"2\"><OCon UId=\"20\" /><PCon UId=\"10\" PinName=\"operand\" /></Wire>\
<Wire UId=\"3\"><PCon UId=\"10\" PinName=\"out\" /><OCon UId=\"21\" /></Wire>",
            "LAD_CLASSIC",
            "14.0.0.2",
        ),
    );
    assert!(refused_fb(&[bad_pin]).contains("network 1: unknown or repeated pin 10.bogus"));

    let bad_wire = net(
        1,
        1,
        "LAD_CLASSIC",
        &flgnet(
            "<Part UId=\"10\" Gate=\"Contact\" /><ORef UId=\"20\" RefId=\"1\" /><ORef UId=\"21\" />",
            "<Wire UId=\"1\"><OCon UId=\"20\" /><OCon UId=\"21\" /></Wire>",
            "LAD_CLASSIC",
            "14.0.0.2",
        ),
    );
    assert!(refused_fb(&[bad_wire]).contains("network 1: unsupported wire"));

    let bad_terminal = net(
        1,
        1,
        "LAD_CLASSIC",
        &flgnet(
            "<Part UId=\"10\" Gate=\"Contact\" /><ORef UId=\"20\" RefId=\"1\" /><ORef UId=\"21\" />",
            "<Wire UId=\"1\"><Powerrail /><PCon UId=\"10\" PinName=\"in\" /></Wire>\
<Wire UId=\"2\"><OCon UId=\"20\" /><PCon UId=\"10\" PinName=\"operand\" /></Wire>\
<Wire UId=\"3\"><PCon UId=\"10\" PinName=\"out\" /><Thing UId=\"21\" /></Wire>",
            "LAD_CLASSIC",
            "14.0.0.2",
        ),
    );
    assert!(refused_fb(&[bad_terminal]).contains("network 1: unsupported wire"));
}

#[test]
fn refuses_attributes_sections_versions_and_graph() {
    let meta_bad = meta_fb().replace("<IsSystem>False</IsSystem>", "<IsSystem>True</IsSystem>");
    let err = render(
        BlockKind::Fb,
        1,
        "Mixer_A",
        &meta_bad,
        &iface_fb(""),
        &ids_basic(),
        &[],
        &[contact_network(1, 1)],
        &[],
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("expected optimized user block"));

    let iface_bad = iface_fb("").replace("Name=\"Constant\"", "Name=\"Mystery\"");
    let err = render(
        BlockKind::Fb,
        1,
        "Mixer_A",
        &meta_fb(),
        &iface_bad,
        &ids_basic(),
        &[],
        &[contact_network(1, 1)],
        &[],
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("unexpected sections"));

    let iface_attr = iface_fb(
        "<Member ID=\"20\" Name=\"Ready_A\" RID=\"0x02000001\" StdO=\"0\" LID=\"1\" Weird=\"x\" />",
    );
    let err = render(
        BlockKind::Fb,
        1,
        "Mixer_A",
        &meta_fb(),
        &iface_attr,
        &ids_basic(),
        &[],
        &[contact_network(1, 1)],
        &[],
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("unknown member metadata"));

    let bad_version = net(
        1,
        1,
        "LAD_CLASSIC",
        &flgnet(
            "<Part UId=\"10\" Gate=\"Contact\" /><ORef UId=\"20\" RefId=\"1\" /><ORef UId=\"21\" />",
            "<Wire UId=\"1\"><Powerrail /><PCon UId=\"10\" PinName=\"in\" /></Wire>\
<Wire UId=\"2\"><OCon UId=\"20\" /><PCon UId=\"10\" PinName=\"operand\" /></Wire>\
<Wire UId=\"3\"><PCon UId=\"10\" PinName=\"out\" /><OCon UId=\"21\" /></Wire>",
            "LAD_CLASSIC",
            "15.0.0.2",
        ),
    );
    assert!(refused_fb(&[bad_version]).contains("network 1: unsupported graph version"));

    let bad_attr = net(1, 1, "LAD_CLASSIC", "").replace("Mnemonic=", "Extra=\"x\" Mnemonic=");
    assert!(refused_fb(&[bad_attr]).contains("unsupported Network attributes"));

    let bad_uid = net(
        1,
        1,
        "LAD_CLASSIC",
        &flgnet(
            "<Part UId=\"0\" Gate=\"Contact\" /><ORef UId=\"20\" RefId=\"1\" /><ORef UId=\"21\" />",
            "<Wire UId=\"1\"><Powerrail /><PCon UId=\"0\" PinName=\"in\" /></Wire>\
<Wire UId=\"2\"><OCon UId=\"20\" /><PCon UId=\"0\" PinName=\"operand\" /></Wire>\
<Wire UId=\"3\"><PCon UId=\"0\" PinName=\"out\" /><OCon UId=\"21\" /></Wire>",
            "LAD_CLASSIC",
            "14.0.0.2",
        ),
    );
    assert!(refused_fb(&[bad_uid]).contains("network 1: invalid UId"));
}

#[test]
fn refuses_instruction_rules() {
    let (_, network) = lref_network("MC_POWER", "9ace6d5d-c268-d8e3-586a-3baf83dfb5e7");
    let other = render(
        BlockKind::Fb,
        1,
        "Mixer_A",
        &meta_fb(),
        &iface_fb(""),
        &ids(&[
            ident_lib(1, "Fancy_Instr", "id", 1, "10", "Fancy_Instr"),
            ident_instance(2, "Axis_DB", "Fancy_Instr", "id"),
            ident_to(3, "Axis_1", "TO_PositioningAxis"),
        ]),
        &[],
        std::slice::from_ref(&network),
        &[],
    )
    .unwrap_err()
    .to_string();
    assert!(other.contains("network 1: unpaired instruction Fancy_Instr"));

    let wrong_version = render(
        BlockKind::Fb,
        1,
        "Mixer_A",
        &meta_fb(),
        &iface_fb(""),
        &ids(&[
            ident_lib(
                1,
                "MC_POWER",
                "00000000-0000-0000-0000-000000000000",
                1,
                "10",
                "MC_POWER",
            ),
            ident_instance(
                2,
                "Axis_DB",
                "MC_POWER",
                "00000000-0000-0000-0000-000000000000",
            ),
            ident_to(3, "Axis_1", "TO_PositioningAxis"),
        ]),
        &[],
        std::slice::from_ref(&network),
        &[],
    )
    .unwrap_err()
    .to_string();
    assert!(wrong_version.contains("instruction or instance mismatch MC_POWER"));

    let mut missing_usage = ident_lib(
        1,
        "SinaParaS",
        "001ae9e9-94c1-4c69-8a19-5bd80b796604",
        9,
        "10",
        "SinaParaS",
    );
    missing_usage = missing_usage.replace("NetId=\"9\"", "NetId=\"99\"");
    let (_, sina_net) = lref_network("SinaParaS", "001ae9e9-94c1-4c69-8a19-5bd80b796604");
    let err = render(
        BlockKind::Fb,
        1,
        "Mixer_A",
        &meta_fb(),
        &iface_fb(""),
        &ids(&[
            missing_usage,
            ident_instance(
                2,
                "Axis_DB",
                "SinaParaS",
                "001ae9e9-94c1-4c69-8a19-5bd80b796604",
            ),
            ident_to(3, "Axis_1", "TO_PositioningAxis"),
        ]),
        &[],
        &[sina_net],
        &[],
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("missing or ambiguous usage of SinaParaS"));

    let bad_impl = ident_lib(
        1,
        "MC_POWER",
        "9ace6d5d-c268-d8e3-586a-3baf83dfb5e7",
        1,
        "10",
        "MC_POWER",
    )
    .replace("Type=\"FB\"", "Type=\"FC\"");
    let err = render(
        BlockKind::Fb,
        1,
        "Mixer_A",
        &meta_fb(),
        &iface_fb(""),
        &ids(&[
            bad_impl,
            ident_instance(
                2,
                "Axis_DB",
                "MC_POWER",
                "9ace6d5d-c268-d8e3-586a-3baf83dfb5e7",
            ),
            ident_to(3, "Axis_1", "TO_PositioningAxis"),
        ]),
        &[],
        &[network],
        &[],
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("unknown implementation of MC_POWER"));
}

#[test]
fn refuses_operand_and_literal_rules() {
    let bad_value = ident_const(1, "_x0031_6_x0023_0001", "16#9999", "Word", "Hex");
    let err = render(
        BlockKind::Fb,
        1,
        "Mixer_A",
        &meta_fb(),
        &iface_fb(""),
        &ids(&[bad_value]),
        &[],
        &[contact_network(1, 1)],
        &[],
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("network 1: unsupported literal Word"));

    let bad_format = ident_const(1, "_x0031_6_x0023_0001", "16#0001", "Word", "Dec_signed");
    let err = render(
        BlockKind::Fb,
        1,
        "Mixer_A",
        &meta_fb(),
        &iface_fb(""),
        &ids(&[bad_format]),
        &[],
        &[contact_network(1, 1)],
        &[],
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("unsupported literal Word"));

    let modified = ident_db(1).replace("AccessModifier=\"undef\"", "AccessModifier=\"set\"");
    let err = render(
        BlockKind::Fb,
        1,
        "Mixer_A",
        &meta_fb(),
        &iface_fb(""),
        &ids(&[modified]),
        &[],
        &[contact_network(1, 1)],
        &[],
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("network 1: modified access"));

    let mismatch = ident_db(1).replace(
        "Name=\"Flag\" Type=\"Bool\"",
        "Name=\"Other\" Type=\"Bool\"",
    );
    let err = render(
        BlockKind::Fb,
        1,
        "Mixer_A",
        &meta_fb(),
        &iface_fb(""),
        &ids(&[mismatch]),
        &[],
        &[contact_network(1, 1)],
        &[],
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("network 1: DB path mismatch"));

    let bad_to = ident_to(1, "Axis_1", "TO_Other");
    let err = render(
        BlockKind::Fb,
        1,
        "Mixer_A",
        &meta_fb(),
        &iface_fb(""),
        &ids(&[bad_to]),
        &[],
        &[contact_network(1, 1)],
        &[],
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("network 1: unknown whole DB operand"));

    let bad_tag = ident_simple(1, "Tag_M", "Input", "Bool");
    let err = render(
        BlockKind::Fb,
        1,
        "Mixer_A",
        &meta_fb(),
        &iface_fb(""),
        &ids(&[bad_tag]),
        &[],
        &[contact_network(1, 1)],
        &[],
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("network 1: tag access"));
}

#[test]
fn refuses_unused_part_and_reused_operand() {
    let unused = net(
        1,
        1,
        "LAD_CLASSIC",
        &flgnet(
            "<Part UId=\"10\" Gate=\"Contact\" /><Part UId=\"11\" Gate=\"Contact\" />\
<ORef UId=\"20\" RefId=\"1\" /><ORef UId=\"21\" />",
            "<Wire UId=\"1\"><Powerrail /><PCon UId=\"10\" PinName=\"in\" /></Wire>\
<Wire UId=\"2\"><OCon UId=\"20\" /><PCon UId=\"10\" PinName=\"operand\" /></Wire>\
<Wire UId=\"3\"><PCon UId=\"10\" PinName=\"out\" /><OCon UId=\"21\" /></Wire>",
            "LAD_CLASSIC",
            "14.0.0.2",
        ),
    );
    assert!(refused_fb(&[unused]).contains("network 1: unused part"));

    let reused = net(
        1,
        1,
        "LAD_CLASSIC",
        &flgnet(
            "<Part UId=\"10\" Gate=\"Contact\" /><ORef UId=\"20\" RefId=\"1\" /><ORef UId=\"21\" />",
            "<Wire UId=\"1\"><Powerrail /><PCon UId=\"10\" PinName=\"in\" /></Wire>\
<Wire UId=\"2\"><OCon UId=\"20\" /><PCon UId=\"10\" PinName=\"operand\" /></Wire>\
<Wire UId=\"3\"><PCon UId=\"10\" PinName=\"out\" /><OCon UId=\"20\" /></Wire>",
            "LAD_CLASSIC",
            "14.0.0.2",
        ),
    );
    assert!(refused_fb(&[reused]).contains("network 1: reused operand 20"));
}

#[test]
fn bare_operand_and_ident_con() {
    let xml = render_fb(&[contact_network(1, 1)]).unwrap();
    assert!(has(&xml, "IdentCon", &[("UId", "20")]));
    assert!(has(&xml, "OpenCon", &[("UId", "21")]));
}

#[test]
fn refuses_unknown_part_move_negation_and_repeated_pin() {
    let cref = net(
        1,
        1,
        "LAD_CLASSIC",
        &flgnet(
            "<CRef UId=\"10\" RefId=\"1\" />",
            "<Wire UId=\"1\"><Powerrail /><PCon UId=\"10\" PinName=\"en\" /></Wire>",
            "LAD_CLASSIC",
            "14.0.0.2",
        ),
    );
    assert!(refused_fb(&[cref]).contains("network 1: unsupported call"));

    let move_bad = net(
        1,
        1,
        "LAD_CLASSIC",
        &flgnet(
            "<Part UId=\"10\" Gate=\"Move\" DisableENO=\"false\"><TemplateValue Name=\"Card\" Type=\"Cardinality\">1</TemplateValue></Part><ORef UId=\"20\" RefId=\"1\" /><ORef UId=\"21\" />",
            "<Wire UId=\"1\"><Powerrail /><PCon UId=\"10\" PinName=\"en\" /></Wire><Wire UId=\"2\"><OCon UId=\"20\" /><PCon UId=\"10\" PinName=\"in\" /></Wire><Wire UId=\"3\"><PCon UId=\"10\" PinName=\"out1\" /><OCon UId=\"21\" /></Wire>",
            "LAD_CLASSIC",
            "14.0.0.2",
        ),
    );
    assert!(refused_fb(&[move_bad]).contains("network 1: unsupported Move"));

    let neg_bad = net(
        1,
        1,
        "LAD_CLASSIC",
        &flgnet(
            "<Part UId=\"10\" Gate=\"Contact\"><Negated PinName=\"other\" /></Part><ORef UId=\"20\" RefId=\"1\" /><ORef UId=\"21\" />",
            "<Wire UId=\"1\"><Powerrail /><PCon UId=\"10\" PinName=\"in\" /></Wire><Wire UId=\"2\"><OCon UId=\"20\" /><PCon UId=\"10\" PinName=\"operand\" /></Wire><Wire UId=\"3\"><PCon UId=\"10\" PinName=\"out\" /><OCon UId=\"21\" /></Wire>",
            "LAD_CLASSIC",
            "14.0.0.2",
        ),
    );
    assert!(refused_fb(&[neg_bad]).contains("network 1: unknown negation"));

    let repeated_pin = net(
        1,
        1,
        "LAD_CLASSIC",
        &flgnet(
            "<Part UId=\"10\" Gate=\"Contact\" /><ORef UId=\"20\" RefId=\"1\" /><ORef UId=\"21\" />",
            "<Wire UId=\"1\"><Powerrail /><PCon UId=\"10\" PinName=\"in\" /></Wire><Wire UId=\"2\"><OCon UId=\"20\" /><PCon UId=\"10\" PinName=\"operand\" /></Wire><Wire UId=\"3\"><PCon UId=\"10\" PinName=\"out\" /><OCon UId=\"21\" /></Wire><Wire UId=\"4\"><Powerrail /><PCon UId=\"10\" PinName=\"in\" /></Wire>",
            "LAD_CLASSIC",
            "14.0.0.2",
        ),
    );
    assert!(refused_fb(&[repeated_pin]).contains("network 1: unknown or repeated pin 10.in"));
}

#[test]
fn refuses_titles_interface_and_trigger_rules() {
    let title = "<Comment RefID=\"1\"><DictEntry Language=\"en-US\">Start A</DictEntry></Comment>"
        .to_owned();
    let err = render(
        BlockKind::Fb,
        1,
        "Mixer_A",
        &meta_fb(),
        &iface_fb(""),
        &ids_basic(),
        &[title],
        &[contact_network(1, 2)],
        &[],
    )
    .unwrap_err()
    .to_string();
    assert_eq!(err, "unmatched title");

    let bad_title =
        "<Other RefID=\"1\"><DictEntry Language=\"en-US\">Start A</DictEntry></Other>".to_owned();
    let err = render(
        BlockKind::Fb,
        1,
        "Mixer_A",
        &meta_fb(),
        &iface_fb(""),
        &ids_basic(),
        &[bad_title],
        &[contact_network(1, 1)],
        &[],
    )
    .unwrap_err()
    .to_string();
    assert_eq!(err, "unknown title");

    let iface_bad = iface_fb("").replace(
        "<Member ID=\"2\" Name=\"Input\" SubPartIndex=\"0\" StdO=\"0\" />",
        "<Member ID=\"2\" Name=\"Input\" SubPartIndex=\"0\" StdO=\"0\"><Member ID=\"21\" Name=\"In_A\" RID=\"0x02000001\" /></Member>",
    );
    let err = render(
        BlockKind::Fb,
        1,
        "Mixer_A",
        &meta_fb(),
        &iface_bad,
        &ids_basic(),
        &[],
        &[contact_network(1, 1)],
        &[],
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("unsupported section Input"));

    let iface_trigger = iface_fb(
        "<Member ID=\"20\" Name=\"Clock_A\" RID=\"0x020503E9\" Type=\"R_TRIG\" SubPartIndex=\"6\" StdO=\"0\" LID=\"1\" MFlags=\"527\" />",
    )
    .replace(
        "<Part /><Part /><Part /></SubParts>",
        "<Part /><Part /><Part Block=\"R_TRIG\" LibElement=\"00000000-0000-0000-0000-000000000001:R_TRIG_1500:1.0.3\" /></SubParts>",
    );
    let err = render(
        BlockKind::Fb,
        1,
        "Mixer_A",
        &meta_fb(),
        &iface_trigger,
        &ids_basic(),
        &[],
        &[contact_network(1, 1)],
        &[],
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("missing or ambiguous trigger interface FB1001"));

    let bad_meta = meta_ob().replace("OB_PostServo", "OB_Other");
    let err = render(
        BlockKind::Ob,
        95,
        "PostServo_A",
        &bad_meta,
        &iface_ob(),
        &ids_basic(),
        &[],
        &[net(1, 1, "LAD_CLASSIC", "")],
        &[],
    )
    .unwrap_err()
    .to_string();
    assert_eq!(err, "unsupported OB type");
}

fn cref_ids(iface_kind: &str, callee_tag: &str, callee_type: &str, instance_type: &str) -> String {
    ids(&[
        format!(
            "<Ident Name=\"Call_FB\" Scope=\"BlockInterfaceInfo\" RefId=\"1\"><Access>\
<BlockInterfaceInfo BlockType=\"{iface_kind}\" /></Access></Ident>"
        ),
        format!(
            "<Ident Name=\"Worker_FB\" Scope=\"Global\" RefId=\"2\"><Access>\
<{callee_tag} BlockType=\"FB\" Type=\"{callee_type}\" TypeName=\"Worker_FB\" /></Access></Ident>"
        ),
        format!(
            "<Ident Name=\"Worker_DB\" Scope=\"Global\" RefId=\"3\"><Access>\
<AufDBBlock BlockType=\"DB\" Type=\"{instance_type}\" TypeName=\"Worker_FB\" /></Access></Ident>"
        ),
    ])
}

fn cref_network(extra_wire: &str) -> String {
    let parts = "<CRef UId=\"23\" RefId=\"1\">\
<CodeBlock UId=\"22\" RefId=\"2\" /><Instance UId=\"24\" RefId=\"3\" /></CRef>";
    let wires = format!(
        "<Wire UId=\"21\"><Powerrail /><PCon UId=\"23\" PinName=\"en\" /></Wire>{extra_wire}"
    );
    net(
        1,
        1,
        "LAD_CLASSIC",
        &flgnet(parts, &wires, "LAD_CLASSIC", "14.0.0.2"),
    )
}

#[test]
fn cref_fb_call_and_refusals() {
    let ids_doc = cref_ids("FB", "FBBlock", "Block_FB", "Block_FB");
    let xml = render(
        BlockKind::Fb,
        1,
        "Mixer_A",
        &meta_fb(),
        &iface_fb(""),
        &ids_doc,
        &[],
        &[cref_network("")],
        &[],
    )
    .unwrap();
    assert!(has(&xml, "Call", &[("UId", "23")]));
    assert!(has(
        &xml,
        "CallInfo",
        &[("Name", "Worker_FB"), ("BlockType", "FB")]
    ));
    assert!(has(
        &xml,
        "Instance",
        &[("Scope", "GlobalVariable"), ("UId", "24")]
    ));
    assert!(has(&xml, "Component", &[("Name", "Worker_DB")]));
    assert!(has(&xml, "NameCon", &[("UId", "23"), ("Name", "en")]));

    let wired_param = "<Wire UId=\"25\"><Powerrail /><PCon UId=\"23\" PinName=\"in\" /></Wire>";
    let err = render(
        BlockKind::Fb,
        1,
        "Mixer_A",
        &meta_fb(),
        &iface_fb(""),
        &ids_doc,
        &[],
        &[cref_network(wired_param)],
        &[],
    )
    .unwrap_err()
    .to_string();
    assert!(
        err.contains("network 1: unknown or repeated pin 23.in"),
        "{err}"
    );

    for (iface_kind, callee_tag, callee_type, instance_type, wanted) in [
        (
            "FC",
            "FBBlock",
            "Block_FB",
            "Block_FB",
            "only FB call supported",
        ),
        (
            "FB",
            "FCBlock",
            "Block_FC",
            "Block_FB",
            "only FB call supported",
        ),
        (
            "FB",
            "FBBlock",
            "Block_FB",
            "Block_DB",
            "call instance mismatch",
        ),
    ] {
        let ids_doc = cref_ids(iface_kind, callee_tag, callee_type, instance_type);
        let err = render(
            BlockKind::Fb,
            1,
            "Mixer_A",
            &meta_fb(),
            &iface_fb(""),
            &ids_doc,
            &[],
            &[cref_network("")],
            &[],
        )
        .unwrap_err()
        .to_string();
        assert!(err.contains(wanted), "{wanted}: {err}");
    }

    let fcall = net(
        1,
        1,
        "LAD_CLASSIC",
        &flgnet(
            "<CRef UId=\"23\" RefId=\"1\"><CodeBlock UId=\"22\" RefId=\"2\" /></CRef>",
            "<Wire UId=\"21\"><Powerrail /><PCon UId=\"23\" PinName=\"en\" /></Wire>",
            "LAD_CLASSIC",
            "14.0.0.2",
        ),
    );
    let err = render(
        BlockKind::Fb,
        1,
        "Mixer_A",
        &meta_fb(),
        &iface_fb(""),
        &cref_ids("FB", "FBBlock", "Block_FB", "Block_FB"),
        &[],
        &[fcall],
        &[],
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("only FB call supported"), "{err}");
}

#[test]
fn refuses_lref_implementation_and_missing_identifier() {
    let (_, network) = lref_network("MC_POWER", "9ace6d5d-c268-d8e3-586a-3baf83dfb5e7");
    let bad_orig = ident_lib(
        1,
        "MC_POWER",
        "9ace6d5d-c268-d8e3-586a-3baf83dfb5e7",
        1,
        "10",
        "Other_Part",
    );
    let err = render(
        BlockKind::Fb,
        1,
        "Mixer_A",
        &meta_fb(),
        &iface_fb(""),
        &ids(&[
            bad_orig,
            ident_instance(
                2,
                "Axis_DB",
                "MC_POWER",
                "9ace6d5d-c268-d8e3-586a-3baf83dfb5e7",
            ),
            ident_to(3, "Axis_1", "TO_PositioningAxis"),
        ]),
        &[],
        &[network],
        &[],
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("network 1: unexpected implementation"));

    let missing = net(
        1,
        1,
        "LAD_CLASSIC",
        &flgnet(
            "<Part UId=\"10\" Gate=\"Contact\" /><ORef UId=\"20\" RefId=\"99\" /><ORef UId=\"21\" />",
            "<Wire UId=\"1\"><Powerrail /><PCon UId=\"10\" PinName=\"in\" /></Wire><Wire UId=\"2\"><OCon UId=\"20\" /><PCon UId=\"10\" PinName=\"operand\" /></Wire><Wire UId=\"3\"><PCon UId=\"10\" PinName=\"out\" /><OCon UId=\"21\" /></Wire>",
            "LAD_CLASSIC",
            "14.0.0.2",
        ),
    );
    assert_eq!(refused_fb(&[missing]), "network 1: missing identifier");
}

#[test]
fn refuses_network_order_language_duplicate_uid_and_unknown_operand() {
    let wrong_pos = contact_network(2, 1);
    assert!(
        refused_fb(&[wrong_pos])
            .contains("network 1: unsupported network context or missing position")
    );

    let stl = net(1, 1, "STL", "");
    assert_eq!(refused_fb(&[stl]), "missing LAD networks");

    let duplicate_uid = net(
        1,
        1,
        "LAD_CLASSIC",
        &flgnet(
            "<Part UId=\"10\" Gate=\"Contact\" /><ORef UId=\"10\" RefId=\"1\" /><ORef UId=\"21\" />",
            "<Wire UId=\"1\"><Powerrail /><PCon UId=\"10\" PinName=\"in\" /></Wire><Wire UId=\"2\"><OCon UId=\"10\" /><PCon UId=\"10\" PinName=\"operand\" /></Wire><Wire UId=\"3\"><PCon UId=\"10\" PinName=\"out\" /><OCon UId=\"21\" /></Wire>",
            "LAD_CLASSIC",
            "14.0.0.2",
        ),
    );
    assert!(refused_fb(&[duplicate_uid]).contains("network 1: duplicate UId 10"));

    let unknown_operand = net(
        1,
        1,
        "LAD_CLASSIC",
        &flgnet(
            "<Part UId=\"10\" Gate=\"Contact\" /><ORef UId=\"20\" RefId=\"1\" />",
            "<Wire UId=\"1\"><Powerrail /><PCon UId=\"10\" PinName=\"in\" /></Wire><Wire UId=\"2\"><OCon UId=\"20\" /><PCon UId=\"10\" PinName=\"operand\" /></Wire><Wire UId=\"3\"><PCon UId=\"10\" PinName=\"out\" /><OCon UId=\"77\" /></Wire>",
            "LAD_CLASSIC",
            "14.0.0.2",
        ),
    );
    assert!(refused_fb(&[unknown_operand]).contains("network 1: unknown operand 77"));
}

#[test]
fn scl_tokens_and_whitespace_merge() {
    let tokens = [
        ("OpAs", ":="),
        ("Dot", "."),
        ("FiSt", ";"),
        ("OpG", ">"),
        ("OpL", "<"),
        ("OpE", "="),
        ("BracO", "("),
        ("BracC", ")"),
        ("OpMi", "-"),
        ("OpDi", "/"),
        ("OpMu", "*"),
        ("KwTHEN", "THEN"),
        ("KwELSE", "ELSE"),
        ("KwENDIF", "END_IF"),
        ("OpNOT", "NOT"),
        ("OpAND", "AND"),
    ];
    let mut body = String::new();
    for (tag, _) in tokens {
        body.push_str(&format!("<{tag} />"));
    }
    body.push_str("<NL /><NL /><BL /><BL NumBLs=\"3\" /><NL />");
    let xml = scl_render("", &body).unwrap();
    for (_, text) in tokens {
        assert!(
            has(&xml, "Token", &[("Text", text)]),
            "missing token {text}"
        );
    }
    assert!(has(&xml, "NewLine", &[("Num", "2")]));
    assert!(has(&xml, "NewLine", &[("Num", "1")]));
    assert!(has(&xml, "Blank", &[("Num", "4")]));
}

#[test]
fn scl_literals_comments_and_statement_kinds() {
    let statements = r##"
<LC TE="a comment;" />
<Const SI="ConstInt" UId="1" TE="1" ODN="1" />
<Const SI="ConstWord" UId="2" TE="16#1" ODN="16#1" />
<Const SI="ConstLReal" UId="3" TE="1.5" ODN="1.5" />
<Const SI="ConstLInt" UId="4" TE="7" ODN="7" />
<Const SI="ConstBool" UId="5" TE="TRUE" ODN="TRUE" />
<Statement SI="STAss" UId="6"><Const SI="ConstInt" UId="7" TE="2" ODN="2" /></Statement>
<Statement SI="STSub" UId="8" />
<Statement SI="IF" UId="9"><KwTHEN /><Const SI="ConstBool" UId="10" TE="TRUE" ODN="TRUE" /><KwENDIF /></Statement>
<Statement SI="IFE" UId="11"><KwELSE /><KwENDIF /></Statement>
"##;
    let xml = scl_render("", statements).unwrap();
    assert!(has(
        &xml,
        "LineComment",
        &[("Inserted", "false"), ("NoClosingBracket", "false")]
    ));
    assert!(has_text(&xml, "Text", "a comment;"));
    for value in ["1", "16#1", "1.5", "7", "TRUE", "2"] {
        assert!(
            has_text(&xml, "ConstantValue", value),
            "missing value {value}"
        );
    }
    assert!(has(&xml, "Access", &[("Scope", "LiteralConstant")]));
    assert!(has(&xml, "Token", &[("Text", "IF")]));
    assert!(has(&xml, "Token", &[("Text", "THEN")]));
    assert!(has(&xml, "Token", &[("Text", "ELSE")]));
    assert!(has(&xml, "Token", &[("Text", "END_IF")]));
}

#[test]
fn scl_expression_kinds_and_containers() {
    let kinds = [
        "ExprPrimD",
        "ExprPrimC",
        "ExprPrimE",
        "ExprAnd",
        "ExprSub",
        "ExprTermM",
        "ExprTermD",
        "ExprEquG",
        "ExprEquL",
        "ExprCompE",
        "ExprUnaryN",
    ];
    let mut body = String::new();
    for kind in kinds {
        body.push_str(&format!(
            "<Expression SI=\"{kind}\" UId=\"1\"><OpE /></Expression>"
        ));
    }
    body.push_str("<Statements><OpAND /></Statements><Fold><OpNOT /></Fold>");
    let xml = scl_render("", &body).unwrap();
    assert!(has(&xml, "Token", &[("Text", "=")]));
    assert!(has(&xml, "Token", &[("Text", "AND")]));
    assert!(has(&xml, "Token", &[("Text", "NOT")]));
}

#[test]
fn scl_symbol_paths_and_symbol_kinds() {
    let symbols = r##"
<DBBlock SymID="1" />
<GlobalStructuredTag SymID="2" />
<Instruction SymID="3" Name="CONVERT" />
<GlobalUDTTag SymID="4" />
<LibraryParameter SymID="5" />
<LiteralConst SymID="6" />
<Instance SymID="7" />
<LocalStructuredTag SymID="8" />
<Instruction SymID="9" Name="ABS" />
<Instruction SymID="10" Name="R_TRIG" />
"##;
    let statements = r##"
<Expression SI="ExprDot" UId="1">
<Expression SI="ExprPrimD" UId="2"><SymVa SI="VarDB" UId="3" SyId="1" ODN="&quot;Data_DB&quot;" /></Expression>
<Dot UId="4" /><SymVa SI="Var" UId="5" SyId="2" ODN="&quot;Member_A&quot;" /></Expression>
<Expression SI="ExprDot" UId="6">
<Expression SI="ExprPrimD" UId="7"><SymVa SI="Var" UId="8" SyId="8" ODN="#Local_A" /></Expression>
<Dot UId="9" /><SymVa SI="VarStruct" UId="10" SyId="8" ODN="Member_B" /></Expression>
<Expression SI="ExprDot" UId="11">
<Expression SI="ExprPrimD" UId="12"><SymVa SI="VarStruct" UId="13" SyId="8" ODN="#Struct_A" /></Expression>
<Dot UId="14" /><SymVa SI="Var" UId="15" SyId="8" ODN="Inner" /></Expression>
"##;
    let xml = scl_render(symbols, statements).unwrap();
    assert!(has(&xml, "Access", &[("Scope", "GlobalVariable")]));
    assert!(has(&xml, "Access", &[("Scope", "LocalVariable")]));
    assert!(has(&xml, "Component", &[("Name", "Data_DB")]));
    assert!(has(&xml, "Component", &[("Name", "Member_A")]));
    assert!(has(&xml, "Component", &[("Name", "Local_A")]));
    assert!(has(&xml, "Component", &[("Name", "Struct_A")]));
    assert!(has(&xml, "Component", &[("Name", "Inner")]));
    assert!(has(&xml, "BooleanAttribute", &[("Name", "HasQuotes")]));
    assert!(has(&xml, "Token", &[("Text", ".")]));
}

#[test]
fn scl_calls_functions_and_parameters() {
    let symbols = r##"<Instance SymID="1" /><LibraryParameter SymID="2" />"##;
    let statements = r##"
<InstCa UId="1">
<Sub SI="FB" UId="2" SyId="1" ODN="#Timer_A" />
<BracO UId="3" />
<Param SI="ParaIn" UId="4">
<SymPa V="0" UId="5" SyId="2" ODN="" FormalName="IN" />
<Const SI="ConstInt" UId="6" TE="1" ODN="1" />
</Param>
<Param SI="ParaIn" UId="7">
<SymPa V="0" UId="8" SyId="2" ODN="CLK" FormalName="CLK" />
<Const SI="ConstBool" UId="9" TE="TRUE" ODN="TRUE" />
</Param>
<BracC UId="10" />
</InstCa>
<FctCa UId="11">
<Sub SI="Instruction" UId="12" ODN="DINT_TO_LREAL" />
<BracO UId="13" /><BracC UId="14" />
</FctCa>
<FctCa UId="15"><Sub SI="Instruction" UId="16" ODN="DWORD_TO_DINT" /></FctCa>
<FctCa UId="17"><Sub SI="Instruction" UId="18" ODN="ABS" /></FctCa>
<FctCa UId="19"><Sub SI="Instruction" UId="20" ODN="WORD_TO_INT" /></FctCa>
"##;
    let xml = scl_render(symbols, statements).unwrap();
    assert!(has(&xml, "Access", &[("Scope", "Call")]));
    assert!(has(&xml, "Instruction", &[("Name", "DINT_TO_LREAL")]));
    assert!(has(&xml, "Instruction", &[("Name", "DWORD_TO_DINT")]));
    assert!(has(&xml, "Instruction", &[("Name", "ABS")]));
    assert!(has(&xml, "Instruction", &[("Name", "WORD_TO_INT")]));
    assert!(has(&xml, "NamelessParameter", &[]));
    assert!(has(&xml, "Parameter", &[("Name", "CLK")]));
    assert!(has(&xml, "Component", &[("Name", "Timer_A")]));
    assert!(has(&xml, "Token", &[("Text", "(")]));
    assert!(has(&xml, "Token", &[("Text", ")")]));
}

#[test]
fn scl_uids_are_numbered_from_21() {
    let xml = scl_render(
        "",
        r##"<Statement SI="STAss" UId="999"><Const SI="ConstInt" UId="1" TE="1" ODN="1" /></Statement>"##,
    )
    .unwrap();
    assert!(has(
        &xml,
        "Access",
        &[("UId", "21"), ("Scope", "LiteralConstant")]
    ));
    assert!(has(&xml, "Constant", &[("UId", "22")]));
    assert!(has_text(&xml, "ConstantValue", "1"));
    assert!(has(&xml, "ConstantValue", &[("UId", "23")]));
}

#[test]
fn refuses_scl_version_shape_symbols_and_attributes() {
    let bad_version = net(
        2,
        2,
        "SCL",
        "<SCLSource Version=\"2.0\"><Symbols /><RootStatements Version=\"2.0\" /></SCLSource>",
    );
    let err = refused_fb(&[contact_network(1, 1), bad_version]);
    assert!(err.contains("network 2: unknown SCL version"), "{err}");

    let symbols_attr = scl_net(2, 2, "<DBBlock SymID=\"1\" />", "");
    let symbols_attr = symbols_attr.replace("<Symbols>", "<Symbols Extra=\"x\">");
    let err = refused_fb(&[contact_network(1, 1), symbols_attr]);
    assert!(
        err.contains("network 2: unsupported Symbols attributes"),
        "{err}"
    );

    let unknown_symbol = scl_render("<Mystery SymID=\"1\" />", "");
    assert!(
        unknown_symbol
            .unwrap_err()
            .to_string()
            .contains("unknown SCL symbol Mystery")
    );

    let unknown_instr = scl_render("<Instruction SymID=\"1\" Name=\"OTHER\" />", "");
    assert!(
        unknown_instr
            .unwrap_err()
            .to_string()
            .contains("unsupported SCL instruction")
    );

    let duplicate = scl_render("<DBBlock SymID=\"1\" /><DBBlock SymID=\"1\" />", "");
    assert!(
        duplicate
            .unwrap_err()
            .to_string()
            .contains("duplicate SymID 1")
    );

    let unknown_attr = scl_render(
        "<DBBlock SymID=\"1\" />",
        "<SymVa UId=\"1\" SyId=\"1\" ODN=\"#A\" Weird=\"x\" />",
    );
    assert!(
        unknown_attr
            .unwrap_err()
            .to_string()
            .contains("unknown SCL attributes on SymVa")
    );

    let missing_symbol = scl_render("<DBBlock SymID=\"1\" />", "<SymVa UId=\"1\" SyId=\"99\" />");
    assert!(
        missing_symbol
            .unwrap_err()
            .to_string()
            .contains("missing SCL symbol")
    );

    let bad_text = scl_render("", "stray text");
    assert!(
        bad_text
            .unwrap_err()
            .to_string()
            .contains("unparsed SCL text")
    );
}

#[test]
fn refuses_scl_unknown_nodes_constants_tokens_and_paths() {
    let cases: [(&str, &str, &str); 16] = [
        ("", "<Mystery />", "unknown SCL node Mystery"),
        ("", "<OpX />", "unknown SCL node OpX"),
        (
            "",
            "<Const SI=\"ConstReal\" UId=\"1\" TE=\"1\" ODN=\"1\" />",
            "unsupported constant ConstReal",
        ),
        (
            "",
            "<Const SI=\"ConstInt\" UId=\"1\" TE=\"1\" ODN=\"2\" />",
            "unsupported constant ConstInt",
        ),
        (
            "",
            "<Const SI=\"ConstInt\" UId=\"1\" />",
            "missing TE on Const",
        ),
        ("", "<BL NumBLs=\"x\" />", "unsupported blank count x"),
        ("", "<LC />", "missing TE on LC"),
        (
            "",
            "<Statement SI=\"STWhile\" />",
            "unknown statement STWhile",
        ),
        (
            "",
            "<Expression SI=\"ExprBad\" />",
            "unknown expression ExprBad",
        ),
        (
            "",
            "<Expression SI=\"ExprDot\" />",
            "unexpected Expression children []",
        ),
        (
            "",
            "<Expression SI=\"ExprDot\"><Expression SI=\"ExprPrimD\" /><Dot /><SymVa /></Expression>",
            "unexpected Expression children []",
        ),
        (
            "",
            "<Expression SI=\"ExprDot\"><Expression SI=\"ExprPrimD\"><SymVa SI=\"Var\" ODN=\"&quot;A&quot;\" /></Expression><Dot /><SymVa SI=\"Bad\" ODN=\"B\" /></Expression>",
            "unsupported SCL symbol",
        ),
        (
            "",
            "<Expression SI=\"ExprDot\"><Expression SI=\"ExprPrimD\"><SymVa SI=\"Var\" ODN=\"A\" /></Expression><Dot /><SymVa SI=\"Var\" ODN=\"B\" /></Expression>",
            "unsupported SCL root A",
        ),
        (
            "",
            "<Expression SI=\"ExprDot\"><Expression SI=\"ExprPrimD\"><SymVa SI=\"Var\" ODN=\"#&quot;A&quot;\" /></Expression><Dot /><SymVa SI=\"Var\" ODN=\"B&quot;\" /></Expression>",
            "unsupported quoted name",
        ),
        (
            "",
            "<FctCa><Sub SI=\"Instruction\" ODN=\"OTHER\" /></FctCa>",
            "unknown function OTHER",
        ),
        (
            "",
            "<InstCa><Sub SI=\"FB\" ODN=\"NoLocal\" /></InstCa>",
            "nonlocal FB",
        ),
    ];
    for (symbols, statements, wanted) in cases {
        let err = scl_render(symbols, statements).unwrap_err().to_string();
        assert!(err.contains(wanted), "{wanted}: {err}");
    }
}

#[test]
fn refuses_scl_parameters_and_call_shapes() {
    let cases: [(&str, &str); 4] = [
        (
            "<InstCa><Sub SI=\"FB\" ODN=\"A\" /></InstCa>",
            "nonlocal FB",
        ),
        ("<InstCa />", "missing subroutine"),
        (
            "<FctCa><Sub SI=\"FB\" ODN=\"ABS\" /></FctCa>",
            "unknown function ABS",
        ),
        (
            "<Param SI=\"ParaOut\"><SymPa ODN=\"CLK\" /></Param>",
            "unknown parameter",
        ),
    ];
    for (statements, wanted) in &cases[..3] {
        let err = scl_render("", statements).unwrap_err().to_string();
        assert!(err.contains(wanted), "{wanted}: {err}");
    }
    let bad_param = scl_render(
        "<LibraryParameter SymID=\"1\" />",
        "<Param SI=\"ParaIn\"><SymPa SyId=\"1\" ODN=\"NOPE\" /></Param>",
    )
    .unwrap_err()
    .to_string();
    assert!(bad_param.contains("unsupported parameter"), "{bad_param}");
    let bad_param_kind = scl_render("", cases[3].0).unwrap_err().to_string();
    assert!(
        bad_param_kind.contains("unknown parameter"),
        "{bad_param_kind}"
    );
    let bad_sub_shape = scl_render(
        "",
        "<FctCa><Sub SI=\"Instruction\" ODN=\"ABS\"><OpE /></Sub></FctCa>",
    )
    .unwrap_err()
    .to_string();
    assert!(bad_sub_shape.contains("unexpected Sub children [OpE]"));
}
