mod common;

use common::*;

#[allow(clippy::too_many_arguments)]
fn ident_instruction_full(
    refid: u32,
    name: &str,
    version_id: &str,
    net: u32,
    uid: &str,
    impl_type: &str,
    orig: &str,
    params: &[&str],
    templates: &[(&str, &str)],
) -> String {
    let parameters: String = params
        .iter()
        .map(|p| format!("<Parameter Name=\"{p}\" />"))
        .collect();
    let implementation = if impl_type == "Sequence" {
        "<ImplementationDetails Type=\"Sequence\" />".to_owned()
    } else {
        format!(
            "<ImplementationDetails Type=\"{impl_type}\"><DetailsBlock Number=\"1\" OrigPartName=\"{orig}\" /></ImplementationDetails>"
        )
    };
    let template_values: String = templates
        .iter()
        .map(|(key, value)| {
            format!("<TemplateValue TemplateType=\"type\" Name=\"{key}\" Value=\"{value}\" />")
        })
        .collect();
    format!(
        "<Ident Name=\"{name}\" Scope=\"Instruction\" RefId=\"{refid}\" Version=\"15.0.0.1\"><Access>\
<Instruction LibraryObjId=\"lib\" VersionId=\"{version_id}\" NeedsInstance=\"True\">{parameters}\
<InstructionUsages><InstructionUsage><Location NetId=\"{net}\" UId=\"{uid}\" />{implementation}{template_values}</InstructionUsage></InstructionUsages>\
</Instruction></Access></Ident>"
    )
}

fn ident_instance_full(
    refid: u32,
    name: &str,
    typ: &str,
    type_name: &str,
    version_id: &str,
) -> String {
    format!(
        "<Ident Name=\"{name}\" Scope=\"Global\" RefId=\"{refid}\" Version=\"15.0.0.1\"><Access>\
<AufDBBlock BlockNumber=\"1\" BlockType=\"DB\" Type=\"{typ}\" TypeName=\"{type_name}\" VersionId=\"{version_id}\" />\
</Access></Ident>"
    )
}

fn ident_local(refid: u32, name: &str, typ: &str) -> String {
    format!(
        "<Ident Name=\"_x0023_{name}\" Scope=\"Local\" RefId=\"{refid}\" Version=\"15.0.0.1\"><Access>\
<InterfaceAccess AbsOffset=\"0\" AccessModifier=\"undef\" Type=\"{typ}\" TypeName=\"{typ}\" RId=\"1\" TD=\"{typ}\">\
<AccessObject Name=\"{name}\" Type=\"{typ}\" TD=\"{typ}\" /></InterfaceAccess></Access></Ident>"
    )
}

fn ident_indexed(refid: u32, name_component: &str, index: &str, path_encoded: &str) -> String {
    format!(
        "<Ident Name=\"{path_encoded}\" Scope=\"Global\" RefId=\"{refid}\" Version=\"15.0.0.1\"><Access>\
<GlobalAccess AbsOffset=\"0\" AccessModifier=\"undef\" AccessedArea=\"Retain\" DbNumber=\"1\" RId=\"1\" TD=\"x\" Type=\"Real\" TypeName=\"Real\">\
<AccessObject Name=\"Cfg_DB\" Type=\"Block_DB\" TD=\"a\" />\
<AccessObject Name=\"Item\" Type=\"Array\" ArrayType=\"Block_UDT\" TD=\"b\" ATD=\"c\">\
<Ident Name=\"_x0030_\" Scope=\"Constant\" RefId=\"9\" Version=\"15.0.0.1\"><Access>\
<Constant Type=\"DInt\" TypeName=\"DInt\" RId=\"1\" Format=\"Dec_signed\" Value=\"0\" ValueString=\"{index}\" TD=\"DInt\" />\
</Access></Ident></AccessObject>\
<AccessObject Name=\"{name_component}\" Type=\"Real\" TD=\"d\" /></GlobalAccess></Access></Ident>",
        path_encoded = path_encoded,
    )
}

#[test]
fn lref_ton_typed_time_and_local_variable() {
    let ids_doc = ids(&[
        ident_instruction_full(
            1,
            "TON",
            "b966b86b-3345-49ba-8b4b-c930e1b67fde",
            1,
            "21",
            "Sequence",
            "",
            &["IN", "PT", "Q", "ET"],
            &[("time_type", "Time")],
        ),
        ident_instance_full(
            2,
            "Timer_DB",
            "IEC_Timer",
            "IEC_TIMER",
            "b68d17d6-3fcc-4468-818a-b36d847990bb",
        ),
        ident_simple(3, "Enable_A", "Memory", "Bool"),
        ident_const(4, "t_x0023_10s", "t#10s", "Time", "Time"),
        ident_local(5, "Local_T", "Time"),
    ]);
    let parts = "<LRef UId=\"21\" RefId=\"1\" EN=\"false\" ENO=\"false\"><Instance UId=\"22\" RefId=\"2\" /></LRef>\
<ORef UId=\"23\" RefId=\"3\" /><ORef UId=\"24\" RefId=\"4\" /><ORef UId=\"25\" /><ORef UId=\"26\" RefId=\"5\" />";
    let wires = "<Wire UId=\"31\"><Powerrail /><PCon UId=\"21\" PinName=\"en\" /></Wire>\
<Wire UId=\"32\"><OCon UId=\"23\" /><PCon UId=\"21\" PinName=\"IN\" /></Wire>\
<Wire UId=\"33\"><OCon UId=\"24\" /><PCon UId=\"21\" PinName=\"PT\" /></Wire>\
<Wire UId=\"34\"><PCon UId=\"21\" PinName=\"Q\" /><OCon UId=\"25\" /></Wire>\
<Wire UId=\"35\"><PCon UId=\"21\" PinName=\"ET\" /><OCon UId=\"26\" /></Wire>";
    let network = net(
        1,
        1,
        "LAD_CLASSIC",
        &flgnet(parts, wires, "LAD_CLASSIC", "14.0.0.2"),
    );
    let xml = render(
        BlockKind::Fb,
        1,
        "Mixer_A",
        &meta_fb(),
        &iface_fb(""),
        &ids_doc,
        &[],
        std::slice::from_ref(&network),
        &[],
    )
    .unwrap();
    assert!(has(
        &xml,
        "Part",
        &[("UId", "21"), ("Name", "TON"), ("Version", "1.0")]
    ));
    assert!(has(
        &xml,
        "TemplateValue",
        &[("Name", "time_type"), ("Type", "Type")]
    ));
    assert!(has_text(&xml, "TemplateValue", "Time"));
    assert!(has(&xml, "Access", &[("Scope", "TypedConstant")]));
    assert!(has(&xml, "Access", &[("Scope", "LocalVariable")]));
    assert!(has(&xml, "Component", &[("Name", "Local_T")]));
    assert!(has_text(&xml, "ConstantValue", "t#10s"));
    assert!(!xml.contains("DisabledENO"));

    let flags = network.replace("EN=\"false\"", "EN=\"true\"");
    let err = render(
        BlockKind::Fb,
        1,
        "Mixer_A",
        &meta_fb(),
        &iface_fb(""),
        &ids_doc,
        &[],
        &[flags],
        &[],
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("unsupported instruction flags"), "{err}");

    let wrong_template = ids_doc.replace("Value=\"Time\"", "Value=\"Int\"");
    let err = render(
        BlockKind::Fb,
        1,
        "Mixer_A",
        &meta_fb(),
        &iface_fb(""),
        &wrong_template,
        &[],
        std::slice::from_ref(&network),
        &[],
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("unknown template values of TON"), "{err}");

    let no_instance = ids_doc.replace("AufDBBlock BlockNumber=\"1\" BlockType=\"DB\" Type=\"IEC_Timer\" TypeName=\"IEC_TIMER\" VersionId=\"b68d17d6-3fcc-4468-818a-b36d847990bb\"", "AufDBBlock BlockNumber=\"1\" BlockType=\"DB\" Type=\"Block_FB\" TypeName=\"TON\" VersionId=\"b966b86b-3345-49ba-8b4b-c930e1b67fde\"");
    let err = render(
        BlockKind::Fb,
        1,
        "Mixer_C",
        &meta_fb(),
        &iface_fb(""),
        &no_instance,
        &[],
        &[network],
        &[],
    )
    .unwrap_err()
    .to_string();
    assert!(
        err.contains("instruction or instance mismatch TON"),
        "{err}"
    );
}

#[test]
fn lref_r_trig_and_put_get_parts() {
    let r_ids = ids(&[
        ident_instruction_full(
            1,
            "R_TRIG",
            "0878877c-7401-11e1-9706-a2f44724019b",
            1,
            "10",
            "FB",
            "R_TRIG_1500",
            &["CLK", "Q"],
            &[],
        ),
        ident_instance_full(
            2,
            "Edge_DB",
            "Block_FB",
            "R_TRIG",
            "0878877c-7401-11e1-9706-a2f44724019b",
        ),
        ident_simple(3, "Clock_A", "Memory", "Bool"),
    ]);
    let r_net = net(
        1,
        1,
        "LAD_CLASSIC",
        &flgnet(
            "<LRef UId=\"10\" RefId=\"1\"><Instance UId=\"11\" RefId=\"2\" /></LRef><ORef UId=\"12\" RefId=\"3\" /><ORef UId=\"13\" />",
            "<Wire UId=\"20\"><Powerrail /><PCon UId=\"10\" PinName=\"en\" /></Wire>\
<Wire UId=\"21\"><OCon UId=\"12\" /><PCon UId=\"10\" PinName=\"CLK\" /></Wire>\
<Wire UId=\"22\"><PCon UId=\"10\" PinName=\"Q\" /><OCon UId=\"13\" /></Wire>",
            "LAD_CLASSIC",
            "14.0.0.2",
        ),
    );
    let xml = render(
        BlockKind::Fb,
        1,
        "Mixer_A",
        &meta_fb(),
        &iface_fb(""),
        &r_ids,
        &[],
        std::slice::from_ref(&r_net),
        &[],
    )
    .unwrap();
    assert!(has(
        &xml,
        "Part",
        &[("UId", "10"), ("Name", "R_TRIG"), ("Version", "1.0")]
    ));
    assert!(has(&xml, "Component", &[("Name", "Edge_DB")]));
    assert!(!xml.contains("TemplateValue"));

    let bad_r_net = render(
        BlockKind::Fb,
        1,
        "Mixer_A",
        &meta_fb(),
        &iface_fb(""),
        &r_ids.replace(
            "0878877c-7401-11e1-9706-a2f44724019b",
            "00000000-0000-0000-0000-000000000000",
        ),
        &[],
        &[r_net],
        &[],
    )
    .unwrap_err()
    .to_string();
    assert!(
        bad_r_net.contains("instruction or instance mismatch R_TRIG"),
        "{bad_r_net}"
    );

    let params = [
        "REQ", "ID", "DONE", "NDR", "ERROR", "STATUS", "ADDR_1", "ADDR_2", "ADDR_3", "ADDR_4",
        "SD_1", "SD_2", "SD_3", "SD_4", "RD_1", "RD_2", "RD_3", "RD_4",
    ];
    for (name, vid, db_type, type_name, orig, local_pin, local_encoded, local_text) in [
        (
            "PUT",
            "366e63d3-15d8-4ea8-b6de-0121462a47d4",
            "Block_SFB",
            "PUT_SFB",
            "PUT_SFB_PART",
            "SD_1",
            "P_x0023_DB20.DBX0.0_x0020_BYTE_x0020_8",
            "P#DB20.DBX0.0 BYTE 8",
        ),
        (
            "GET",
            "d7949cb6-2596-4454-97f2-3762339de757",
            "Block_SFB",
            "GET_SFB",
            "GET_SFB_PART",
            "RD_1",
            "P_x0023_DB20.DBX0.0_x0020_BYTE_x0020_8",
            "P#DB20.DBX0.0 BYTE 8",
        ),
    ] {
        let ids_doc = ids(&[
            ident_instruction_full(
                1,
                name,
                vid,
                1,
                "21",
                "SFB",
                orig,
                &params,
                &[("remote_type", "Remote"), ("local_type", "Variant")],
            ),
            ident_instance_full(2, &format!("{name}_DB"), db_type, type_name, vid),
            ident_const(3, "W_x0023_16_x0023_100", "W#16#100", "Word", "Hex"),
            ident_const(
                4,
                "P_x0023_DB7.DBX0.0_x0020_BYTE_x0020_8",
                "P#DB7.DBX0.0 BYTE 8",
                "Remote",
                "Any",
            ),
            ident_const(5, local_encoded, local_text, "Any", "Any"),
        ]);
        let parts = "<LRef UId=\"21\" RefId=\"1\"><Instance UId=\"22\" RefId=\"2\" /></LRef>\
<ORef UId=\"23\" RefId=\"3\" /><ORef UId=\"24\" RefId=\"4\" /><ORef UId=\"25\" RefId=\"5\" />";
        let wires = format!(
            "<Wire UId=\"31\"><Powerrail /><PCon UId=\"21\" PinName=\"en\" /></Wire>\
<Wire UId=\"32\"><OCon UId=\"23\" /><PCon UId=\"21\" PinName=\"ID\" /></Wire>\
<Wire UId=\"33\"><OCon UId=\"24\" /><PCon UId=\"21\" PinName=\"ADDR_1\" /></Wire>\
<Wire UId=\"34\"><OCon UId=\"25\" /><PCon UId=\"21\" PinName=\"{local_pin}\" /></Wire>"
        );
        let network = net(
            1,
            1,
            "LAD_CLASSIC",
            &flgnet(parts, &wires, "LAD_CLASSIC", "14.0.0.2"),
        );
        let xml = render(
            BlockKind::Fb,
            1,
            "Mixer_A",
            &meta_fb(),
            &iface_fb(""),
            &ids_doc,
            &[],
            std::slice::from_ref(&network),
            &[],
        )
        .unwrap();
        assert!(has(&xml, "Part", &[("Name", name), ("Version", "1.3")]));
        assert!(has(
            &xml,
            "TemplateValue",
            &[("Name", "remote_type"), ("Type", "Type")]
        ));
        assert!(has(
            &xml,
            "TemplateValue",
            &[("Name", "local_type"), ("Type", "Type")]
        ));
        assert!(has_text(&xml, "TemplateValue", "Remote"));
        assert!(has_text(&xml, "TemplateValue", "Variant"));
        assert!(has(&xml, "Constant", &[]));
        assert!(has_text(&xml, "ConstantValue", "16#100"));
        assert!(has_text(&xml, "ConstantValue", "P#DB7.DBX0.0 BYTE 8"));
        assert!(has_text(&xml, "ConstantValue", local_text));
        assert!(has(&xml, "ConstantType", &[]));

        let bad_template = ids_doc.replace("Value=\"Variant\"", "Value=\"Any\"");
        let err = render(
            BlockKind::Fb,
            1,
            "Mixer_A",
            &meta_fb(),
            &iface_fb(""),
            &bad_template,
            &[],
            std::slice::from_ref(&network),
            &[],
        )
        .unwrap_err()
        .to_string();
        assert!(
            err.contains(&format!("unknown template values of {name}")),
            "{err}"
        );

        let bad_instance = ids_doc.replace(
            &format!("TypeName=\"{type_name}\""),
            "TypeName=\"Other_FB\"",
        );
        let err = render(
            BlockKind::Fb,
            1,
            "Mixer_A",
            &meta_fb(),
            &iface_fb(""),
            &bad_instance,
            &[],
            &[network],
            &[],
        )
        .unwrap_err()
        .to_string();
        assert!(
            err.contains(&format!("instruction or instance mismatch {name}")),
            "{err}"
        );
    }
}

#[test]
fn lref_pid_compact_and_indexed_array_operand() {
    let ids_doc = ids(&[
        ident_instruction_full(
            1,
            "PID_Compact",
            "43a8157a-8505-49e8-9cf2-087a8ffc030d",
            1,
            "21",
            "FB",
            "PID_Compact_1500",
            &["Setpoint", "Input", "Output"],
            &[],
        ),
        ident_instance_full(
            2,
            "Pid_DB",
            "Block_FB",
            "PID_Compact",
            "43a8157a-8505-49e8-9cf2-087a8ffc030d",
        ),
        ident_indexed(
            3,
            "SetP",
            "0",
            "_x0022_Cfg_DB_x0022_.Item_x005B_0_x005D_.SetP",
        ),
    ]);
    let parts = "<LRef UId=\"21\" RefId=\"1\"><Instance UId=\"22\" RefId=\"2\" /></LRef><ORef UId=\"23\" RefId=\"3\" />";
    let wires = "<Wire UId=\"31\"><Powerrail /><PCon UId=\"21\" PinName=\"en\" /></Wire>\
<Wire UId=\"32\"><OCon UId=\"23\" /><PCon UId=\"21\" PinName=\"Setpoint\" /></Wire>";
    let network = net(
        1,
        1,
        "LAD_CLASSIC",
        &flgnet(parts, wires, "LAD_CLASSIC", "14.0.0.2"),
    );
    let xml = render(
        BlockKind::Fb,
        1,
        "Mixer_A",
        &meta_fb(),
        &iface_fb(""),
        &ids_doc,
        &[],
        std::slice::from_ref(&network),
        &[],
    )
    .unwrap();
    assert!(has(
        &xml,
        "Part",
        &[("Name", "PID_Compact"), ("Version", "2.3")]
    ));
    assert!(has(&xml, "Component", &[("Name", "Pid_DB")]));
    assert!(has(
        &xml,
        "Component",
        &[("Name", "Item"), ("AccessModifier", "Array")]
    ));
    assert!(has(&xml, "Component", &[("Name", "SetP")]));
    assert!(has(&xml, "Access", &[("Scope", "LiteralConstant")]));
    assert!(has_text(&xml, "ConstantValue", "0"));

    let bad_path = ids_doc.replace("_x005B_0_x005D_", "_x005B_1_x005D_");
    let err = render(
        BlockKind::Fb,
        1,
        "Mixer_A",
        &meta_fb(),
        &iface_fb(""),
        &bad_path,
        &[],
        std::slice::from_ref(&network),
        &[],
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("DB path mismatch"), "{err}");

    let bad_index = ids_doc.replace(
        "Type=\"DInt\" TypeName=\"DInt\" RId=\"1\" Format=\"Dec_signed\"",
        "Type=\"Int\" TypeName=\"Int\" RId=\"1\" Format=\"Dec_signed\"",
    );
    let err = render(
        BlockKind::Fb,
        1,
        "Mixer_A",
        &meta_fb(),
        &iface_fb(""),
        &bad_index,
        &[],
        std::slice::from_ref(&network),
        &[],
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("unsupported array index"), "{err}");

    let no_index = ids_doc.replace(
        "<Ident Name=\"_x0030_\" Scope=\"Constant\" RefId=\"9\" Version=\"15.0.0.1\"><Access><Constant Type=\"DInt\" TypeName=\"DInt\" RId=\"1\" Format=\"Dec_signed\" Value=\"0\" ValueString=\"0\" TD=\"DInt\" /></Access></Ident>",
        "",
    );
    let err = render(
        BlockKind::Fb,
        1,
        "Mixer_A",
        &meta_fb(),
        &iface_fb(""),
        &no_index,
        &[],
        &[network],
        &[],
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("unsupported array index"), "{err}");
}

#[test]
fn local_variable_operand_and_refusals() {
    let ids_doc = ids(&[
        ident_simple(1, "Enable_A", "Memory", "Bool"),
        ident_local(2, "Local_A", "Bool"),
    ]);
    let parts = "<Part UId=\"10\" Gate=\"Contact\" /><ORef UId=\"20\" RefId=\"1\" /><ORef UId=\"21\" RefId=\"2\" />";
    let wires = "<Wire UId=\"1\"><Powerrail /><PCon UId=\"10\" PinName=\"in\" /></Wire>\
<Wire UId=\"2\"><OCon UId=\"20\" /><PCon UId=\"10\" PinName=\"operand\" /></Wire>\
<Wire UId=\"3\"><PCon UId=\"10\" PinName=\"out\" /><OCon UId=\"21\" /></Wire>";
    let network = net(
        1,
        1,
        "LAD_CLASSIC",
        &flgnet(parts, wires, "LAD_CLASSIC", "14.0.0.2"),
    );
    let xml = render(
        BlockKind::Fb,
        1,
        "Mixer_A",
        &meta_fb(),
        &iface_fb(""),
        &ids_doc,
        &[],
        std::slice::from_ref(&network),
        &[],
    )
    .unwrap();
    assert!(has(&xml, "Access", &[("Scope", "LocalVariable")]));
    assert!(has(&xml, "Component", &[("Name", "Local_A")]));

    let wrong_name = ids_doc.replace("_x0023_Local_A", "_x0023_Local_B");
    let err = render(
        BlockKind::Fb,
        1,
        "Mixer_A",
        &meta_fb(),
        &iface_fb(""),
        &wrong_name,
        &[],
        std::slice::from_ref(&network),
        &[],
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("local path mismatch"), "{err}");

    let wrong_type = ids_doc.replace("TypeName=\"Bool\" RId=\"1\" TD=\"Bool\"><AccessObject Name=\"Local_A\" Type=\"Bool\" TD=\"Bool\"", "TypeName=\"Bool\" RId=\"1\" TD=\"Bool\"><AccessObject Name=\"Local_A\" Type=\"Time\" TD=\"Time\"");
    let err = render(
        BlockKind::Fb,
        1,
        "Mixer_A",
        &meta_fb(),
        &iface_fb(""),
        &wrong_type,
        &[],
        &[network],
        &[],
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("local path mismatch"), "{err}");
}

#[test]
fn scl_array_index_or_pid_symbol_and_refusals() {
    let symbols = r##"
<DBBlock SymID="1" RefId="1" />
<GlobalStructuredTag SymID="2" RefId="2" ParentSymID="1" />
<GlobalStructuredTag SymID="3" RefId="3" ParentSymID="2" />
<LiteralConst SymID="4" Name="0" OrigInputName="0" Typ="DInt" RefCount="1" />
<DBBlock SymID="5" RefId="4" TypeSymID="6" BlockInterfaceSymID="6" />
<Instruction SymID="6" RefId="5" VGuid="43a8157a-8505-49e8-9cf2-087a8ffc030d" Name="PID_Compact" />
<LibraryParameter SymID="7" ParentSymID="6" Name="Setpoint" BaseOnr="0" />
"##;
    let statements = r##"
<Statement SI="STAss" UId="1">
<Expression Result="Real" SI="ExprDot" UId="2">
<Expression Result="Struct" SI="ExprInd" UId="3">
<Expression Result="Array" SI="ExprDot" UId="4">
<Expression Result="Block_DB" SI="ExprPrimD" UId="5"><SymVa SI="VarDB" SyId="1" ODN="&quot;Data_DB&quot;" UId="6" /></Expression>
<Dot UId="7" /><SymVa SI="VarArray" SyId="2" ODN="Item" UId="8" />
</Expression>
<BoxO UId="9" />
<Expression Result="DInt" SI="ExprPrimC" UId="10"><Const SI="ConstDInt" TE="0" ODN="0" SyId="4" UId="11" /></Expression>
<BoxC UId="12" />
<SymVa SI="VarElem" ODN="" Deco="ArrayElement§2" SyId="3" UId="13" />
</Expression>
<Dot UId="14" /><SymVa SI="VarStruct" SyId="3" ODN="Field" UId="15" />
</Expression>
<OpAs UId="16" />
<Expression Result="Bool" SI="ExprOr" UId="17">
<Expression Result="Bool" SI="ExprPrimE" UId="18"><Const SI="ConstBool" TE="TRUE" ODN="TRUE" UId="19" /></Expression>
<OpOR UId="20" />
<Expression Result="Bool" SI="ExprPrimE" UId="21"><Const SI="ConstBool" TE="FALSE" ODN="FALSE" UId="22" /></Expression>
</Expression>
<FiSt UId="23" />
</Statement>
"##;
    let xml = scl_render(symbols, statements).unwrap();
    let doc = roxmltree::Document::parse(&xml).unwrap();
    let item = doc
        .descendants()
        .find(|n| n.tag_name().name() == "Component" && n.attribute("Name") == Some("Item"))
        .unwrap();
    assert_eq!(item.attribute("AccessModifier"), None);
    let inside: Vec<_> = item
        .children()
        .filter(|n| n.is_element())
        .map(|n| (n.tag_name().name(), n.attribute("Text")))
        .collect();
    assert_eq!(
        inside,
        [("Token", Some("[")), ("Access", None), ("Token", Some("]"))]
    );
    assert!(has(&xml, "Component", &[("Name", "Field")]));
    assert!(has_text(&xml, "ConstantValue", "0"));
    assert!(has(&xml, "Token", &[("Text", "OR")]));
    assert!(has(&xml, "Token", &[("Text", ":=")]));
    assert!(has(&xml, "Token", &[("Text", ";")]));
    assert!(has_text(&xml, "ConstantValue", "TRUE"));
    assert!(has_text(&xml, "ConstantValue", "FALSE"));

    let bad_index = statements.replace("SI=\"ConstDInt\" TE=\"0\"", "SI=\"ConstInt\" TE=\"0\"");
    let err = scl_render(symbols, &bad_index).unwrap_err().to_string();
    assert!(err.contains("unsupported array index"), "{err}");

    let bad_pid = symbols.replace(
        "43a8157a-8505-49e8-9cf2-087a8ffc030d",
        "00000000-0000-0000-0000-000000000000",
    );
    let err = scl_render(&bad_pid, statements).unwrap_err().to_string();
    assert!(err.contains("unsupported SCL instruction"), "{err}");
}
