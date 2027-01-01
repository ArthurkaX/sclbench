#![allow(dead_code)]
pub use sclbench_s7card::{BlockKind, LadBlockInput, LadTrigger, LadXmlError, render_lad_xml};

const LAD: &str = "http://www.siemens.com/automation/2015/FunctionLadderDiagram";

pub fn meta_fb() -> String {
    let mut s = String::from(
        "<IdentES><OnlySymbolicAccess>True</OnlySymbolicAccess><IecCheck>False</IecCheck><HeaderData Version=\"0.1\" /><IsSystem>False</IsSystem>",
    );
    s.push_str("</IdentES>");
    s
}

pub fn meta_ob() -> String {
    meta_ob_type("OB_PostServo")
}

pub fn meta_ob_type(name: &str) -> String {
    meta_fb().replace(
        "</IdentES>",
        &format!("<OB_Constant Name=\"{name}\" /></IdentES>"),
    )
}

pub fn iface_fb(static_members: &str) -> String {
    format!(
        "<BlockInterface Version=\"2.0\"><Part Kind=\"BlockSource\"><Payload><Root>\
<Member ID=\"2\" Name=\"Input\" SubPartIndex=\"0\" StdO=\"0\" />\
<Member ID=\"3\" Name=\"Output\" SubPartIndex=\"1\" StdO=\"0\" />\
<Member ID=\"4\" Name=\"InOut\" SubPartIndex=\"2\" StdO=\"0\" />\
<Member ID=\"5\" Name=\"Static\" SubPartIndex=\"3\" StdO=\"0\" />\
<Member ID=\"6\" Name=\"Temp\" SubPartIndex=\"4\" StdO=\"0\" />\
<Member ID=\"8\" Name=\"Constant\" SubPartIndex=\"5\" StdO=\"0\" />\
</Root></Payload><SubParts>\
<Part /><Part /><Part />\
<Part Kind=\"StaticSection\"><Payload><Member>{static_members}</Member></Payload></Part>\
<Part /><Part /><Part /></SubParts></Part></BlockInterface>"
    )
}

pub fn iface_ob() -> String {
    String::from(
        "<BlockInterface Version=\"2.0\"><Part Kind=\"BlockSource\"><Payload><Root>\
<Member ID=\"2\" Name=\"Input\" SubPartIndex=\"2\" StdO=\"0\" n=\"1\">\
<Member ID=\"20\" Name=\"Input_A\" RID=\"0x02000001\" StdO=\"0\" LID=\"1\" /></Member>\
<Member ID=\"6\" Name=\"Temp\" SubPartIndex=\"0\" StdO=\"0\" />\
<Member ID=\"8\" Name=\"Constant\" SubPartIndex=\"1\" StdO=\"0\" />\
</Root></Payload><SubParts><Part Kind=\"TempSection\" Info=\"x\" /><Part /><Part /></SubParts></Part></BlockInterface>",
    )
}

pub fn ident_const(refid: u32, encoded: &str, value: &str, typ: &str, format: &str) -> String {
    format!(
        "<Ident Name=\"{encoded}\" Scope=\"Constant\" RefId=\"{refid}\" Version=\"15.0.0.1\"><Access>\
<Constant Type=\"{typ}\" TypeName=\"{typ}\" RId=\"1\" Format=\"{format}\" Value=\"0\" ValueString=\"{value}\" TD=\"{typ}\" />\
</Access></Ident>"
    )
}

pub fn ids_basic() -> String {
    format!(
        "<IdentContainer>{}</IdentContainer>",
        ident_const(1, "_x0031_6_x0023_0001", "16#0001", "Word", "Hex")
    )
}

pub fn ident_hw(refid: u32) -> String {
    format!(
        "<Ident Name=\"HW_A\" Scope=\"Global\" RefId=\"{refid}\" Version=\"15.0.0.1\"><Access>\
<Constant Type=\"HW_INTERFACE\" TypeName=\"HW_INTERFACE\" RId=\"1\" Format=\"Hex\" Value=\"0\" ValueString=\"HW_A\" TD=\"HW_INTERFACE\" />\
</Access></Ident>"
    )
}

pub fn ident_db(refid: u32) -> String {
    format!(
        "<Ident Name=\"_x0022_Data_DB_x0022_.Flag\" Scope=\"Global\" RefId=\"{refid}\" Version=\"15.0.0.1\"><Access>\
<GlobalAccess AbsOffset=\"0\" AccessModifier=\"undef\" AccessedArea=\"Volatile\" DbNumber=\"1\" RId=\"1\" TD=\"x\" Type=\"Bool\" TypeName=\"Bool\">\
<AccessObject Name=\"Data_DB\" Type=\"Block_DB\" TD=\"a\" /><AccessObject Name=\"Flag\" Type=\"Bool\" TD=\"b\" />\
</GlobalAccess></Access></Ident>"
    )
}

pub fn ident_simple(refid: u32, name: &str, range: &str, typ: &str) -> String {
    format!(
        "<Ident Name=\"{name}\" Scope=\"Global\" RefId=\"{refid}\" Version=\"15.0.0.1\"><Access>\
<SimpleAccess AbsOffset=\"0\" AccessModifier=\"undef\" RId=\"1\" Range=\"{range}\" SimpleAccessModifier=\"None\" TD=\"x\" Type=\"{typ}\" TypeName=\"{typ}\" />\
</Access></Ident>"
    )
}

pub fn ident_to(refid: u32, name: &str, typ: &str) -> String {
    format!(
        "<Ident Name=\"{name}\" Scope=\"Global\" RefId=\"{refid}\" Version=\"15.0.0.1\"><Access>\
<AufDBBlock Type=\"Multi_FB\" TypeName=\"{typ}\" /></Access></Ident>"
    )
}

pub fn ident_lib(
    refid: u32,
    name: &str,
    version_id: &str,
    net: u32,
    uid: &str,
    orig: &str,
) -> String {
    format!(
        "<Ident Name=\"{name}\" Scope=\"Instruction\" RefId=\"{refid}\" Version=\"15.0.0.1\"><Access>\
<Instruction LibraryObjId=\"lib\" VersionId=\"{version_id}\" NeedsInstance=\"True\">\
<InstructionUsages><InstructionUsage><Location NetId=\"{net}\" UId=\"{uid}\" />\
<ImplementationDetails Type=\"FB\"><DetailsBlock Number=\"1206\" OrigPartName=\"{orig}\" /></ImplementationDetails>\
</InstructionUsage></InstructionUsages><Parameter Name=\"Axis\" /></Instruction></Access></Ident>"
    )
}

pub fn ident_instance(refid: u32, name: &str, instr: &str, version_id: &str) -> String {
    format!(
        "<Ident Name=\"{name}\" Scope=\"Global\" RefId=\"{refid}\" Version=\"15.0.0.1\"><Access>\
<AufDBBlock Type=\"Block_FB\" TypeName=\"{instr}\" VersionId=\"{version_id}\" /></Access></Ident>"
    )
}

pub fn ids(items: &[String]) -> String {
    format!("<IdentContainer>{}</IdentContainer>", items.concat())
}

pub fn flgnet(parts: &str, wires: &str, lang: &str, version: &str) -> String {
    format!(
        "<FlgNet xmlns=\"{LAD}\" Version=\"{version}\" Lang=\"{lang}\" Routed=\"true\">\
<Parts>{parts}</Parts><Wires>{wires}</Wires></FlgNet>"
    )
}

pub fn net(pos: u32, refid: u32, lang: &str, body: &str) -> String {
    format!(
        "<Network Lang=\"{lang}\" ProgrammingContext=\"Plain\" Mnemonic=\"International\" RefID=\"{refid}\" NetPos=\"{pos}\">{body}</Network>"
    )
}

pub fn contact_network(pos: u32, refid: u32) -> String {
    let parts =
        "<Part UId=\"10\" Gate=\"Contact\" /><ORef UId=\"20\" RefId=\"1\" /><ORef UId=\"21\" />";
    let wires = "<Wire UId=\"1\"><Powerrail /><PCon UId=\"10\" PinName=\"in\" /></Wire>\
<Wire UId=\"2\"><OCon UId=\"20\" /><PCon UId=\"10\" PinName=\"operand\" /></Wire>\
<Wire UId=\"3\"><PCon UId=\"10\" PinName=\"out\" /><OCon UId=\"21\" /></Wire>";
    net(
        pos,
        refid,
        "LAD_CLASSIC",
        &flgnet(parts, wires, "LAD_CLASSIC", "14.0.0.2"),
    )
}

#[allow(clippy::too_many_arguments)]
pub fn render(
    kind: BlockKind,
    number: u32,
    name: &str,
    meta: &str,
    interface: &str,
    container: &str,
    titles: &[String],
    networks: &[String],
    triggers: &[LadTrigger<'_>],
) -> Result<String, LadXmlError> {
    let title_bytes: Vec<Vec<u8>> = titles.iter().map(|t| t.as_bytes().to_vec()).collect();
    let net_bytes: Vec<Vec<u8>> = networks.iter().map(|n| n.as_bytes().to_vec()).collect();
    let input = LadBlockInput {
        kind,
        number,
        name,
        ident_es: meta.as_bytes(),
        block_interface: interface.as_bytes(),
        ident_container: container.as_bytes(),
        titles: title_bytes.iter().map(Vec::as_slice).collect(),
        networks: net_bytes.iter().map(Vec::as_slice).collect(),
    };
    let xml = render_lad_xml(&input, triggers)?;
    roxmltree::Document::parse(&xml).expect("well-formed XML");
    Ok(xml)
}

pub fn render_fb(networks: &[String]) -> Result<String, LadXmlError> {
    render(
        BlockKind::Fb,
        1,
        "Mixer_A",
        &meta_fb(),
        &iface_fb(""),
        &ids_basic(),
        &[],
        networks,
        &[],
    )
}

pub fn refused_fb(networks: &[String]) -> String {
    let error = render_fb(networks).expect_err("must be refused");
    error.to_string()
}

pub fn has(xml: &str, tag: &str, attrs: &[(&str, &str)]) -> bool {
    let doc = roxmltree::Document::parse(xml).unwrap();
    doc.descendants().any(|node| {
        node.is_element()
            && node.tag_name().name() == tag
            && attrs
                .iter()
                .all(|(name, value)| node.attribute(*name) == Some(*value))
    })
}

pub fn has_text(xml: &str, tag: &str, value: &str) -> bool {
    let doc = roxmltree::Document::parse(xml).unwrap();
    doc.descendants().any(|node| {
        node.is_element() && node.tag_name().name() == tag && node.text() == Some(value)
    })
}

pub fn scl_net(pos: u32, refid: u32, symbols: &str, statements: &str) -> String {
    net(
        pos,
        refid,
        "SCL",
        &format!(
            "<SCLSource Version=\"3.0.0.1\"><Symbols>{symbols}</Symbols>\
<RootStatements Version=\"3.0.0.1\">{statements}</RootStatements></SCLSource>"
        ),
    )
}

pub fn scl_render(symbols: &str, statements: &str) -> Result<String, LadXmlError> {
    render_fb(&[contact_network(1, 1), scl_net(2, 2, symbols, statements)])
}
