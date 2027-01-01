//! LAD_CLASSIC networks, parts, operands and the instruction version table.

use super::LadXmlError;
use super::xml::{
    NodeOut, SW_NS, add, attr, check, child_elements, decoded, fail, fields, index, shape, text,
};
use roxmltree::Node;
use std::collections::{BTreeMap, BTreeSet};

const LAD_NS: &str = "http://www.siemens.com/automation/2015/FunctionLadderDiagram";

/// One instruction signature proved against V18: the card version ids select
/// the export version, and an instruction with another id refuses the block.
struct LadInstruction {
    name: &'static str,
    version_id: &'static str,
    instance_id: &'static str,
    instance_type: &'static str,
    instance_name: &'static str,
    version: &'static str,
    implementation: &'static str,
    templates: &'static [(&'static str, &'static str)],
}

const LAD_VERSIONS: &[LadInstruction] = &[
    LadInstruction {
        name: "MC_POWER",
        version_id: "9ace6d5d-c268-d8e3-586a-3baf83dfb5e7",
        instance_id: "9ace6d5d-c268-d8e3-586a-3baf83dfb5e7",
        instance_type: "Block_FB",
        instance_name: "MC_POWER",
        version: "4.0",
        implementation: "FB",
        templates: &[],
    },
    LadInstruction {
        name: "MC_RESET",
        version_id: "39c9a593-b8d8-41c4-8953-ae0d4846f795",
        instance_id: "39c9a593-b8d8-41c4-8953-ae0d4846f795",
        instance_type: "Block_FB",
        instance_name: "MC_RESET",
        version: "4.0",
        implementation: "FB",
        templates: &[],
    },
    LadInstruction {
        name: "MC_HOME",
        version_id: "ed4fc02e-45c7-2664-fad9-8a17c874b017",
        instance_id: "ed4fc02e-45c7-2664-fad9-8a17c874b017",
        instance_type: "Block_FB",
        instance_name: "MC_HOME",
        version: "4.0",
        implementation: "FB",
        templates: &[],
    },
    LadInstruction {
        name: "MC_HALT",
        version_id: "34af2f84-97f5-69cd-54aa-bb76213359a5",
        instance_id: "34af2f84-97f5-69cd-54aa-bb76213359a5",
        instance_type: "Block_FB",
        instance_name: "MC_HALT",
        version: "4.0",
        implementation: "FB",
        templates: &[],
    },
    LadInstruction {
        name: "MC_MOVEABSOLUTE",
        version_id: "7ae632ae-d520-2d54-e7c6-9fa6d7124eb4",
        instance_id: "7ae632ae-d520-2d54-e7c6-9fa6d7124eb4",
        instance_type: "Block_FB",
        instance_name: "MC_MOVEABSOLUTE",
        version: "4.0",
        implementation: "FB",
        templates: &[],
    },
    LadInstruction {
        name: "MC_MOVERELATIVE",
        version_id: "7752747f-bbae-5864-0540-2a33e8fdb13f",
        instance_id: "7752747f-bbae-5864-0540-2a33e8fdb13f",
        instance_type: "Block_FB",
        instance_name: "MC_MOVERELATIVE",
        version: "4.0",
        implementation: "FB",
        templates: &[],
    },
    LadInstruction {
        name: "MC_MOVEJOG",
        version_id: "07bc9b98-a78f-7285-be77-60c507f2d6db",
        instance_id: "07bc9b98-a78f-7285-be77-60c507f2d6db",
        instance_type: "Block_FB",
        instance_name: "MC_MOVEJOG",
        version: "4.0",
        implementation: "FB",
        templates: &[],
    },
    LadInstruction {
        name: "MC_GEARIN",
        version_id: "2f278e91-f96c-74e4-2132-ab4f340bea06",
        instance_id: "2f278e91-f96c-74e4-2132-ab4f340bea06",
        instance_type: "Block_FB",
        instance_name: "MC_GEARIN",
        version: "4.0",
        implementation: "FB",
        templates: &[],
    },
    LadInstruction {
        name: "MC_MOVEVELOCITY",
        version_id: "68416848-bd02-cfda-6d1d-5e9bd53de069",
        instance_id: "68416848-bd02-cfda-6d1d-5e9bd53de069",
        instance_type: "Block_FB",
        instance_name: "MC_MOVEVELOCITY",
        version: "4.0",
        implementation: "FB",
        templates: &[],
    },
    LadInstruction {
        name: "SinaParaS",
        version_id: "001ae9e9-94c1-4c69-8a19-5bd80b796604",
        instance_id: "001ae9e9-94c1-4c69-8a19-5bd80b796604",
        instance_type: "Block_FB",
        instance_name: "SinaParaS",
        version: "1.0",
        implementation: "FB",
        templates: &[],
    },
    LadInstruction {
        name: "R_TRIG",
        version_id: "0878877c-7401-11e1-9706-a2f44724019b",
        instance_id: "0878877c-7401-11e1-9706-a2f44724019b",
        instance_type: "Block_FB",
        instance_name: "R_TRIG",
        version: "1.0",
        implementation: "FB",
        templates: &[],
    },
    LadInstruction {
        name: "TON",
        version_id: "b966b86b-3345-49ba-8b4b-c930e1b67fde",
        instance_id: "b68d17d6-3fcc-4468-818a-b36d847990bb",
        instance_type: "IEC_Timer",
        instance_name: "IEC_TIMER",
        version: "1.0",
        implementation: "Sequence",
        templates: &[("time_type", "Time")],
    },
    LadInstruction {
        name: "PUT",
        version_id: "366e63d3-15d8-4ea8-b6de-0121462a47d4",
        instance_id: "366e63d3-15d8-4ea8-b6de-0121462a47d4",
        instance_type: "Block_SFB",
        instance_name: "PUT_SFB",
        version: "1.3",
        implementation: "SFB",
        templates: &[("remote_type", "Remote"), ("local_type", "Variant")],
    },
    LadInstruction {
        name: "GET",
        version_id: "d7949cb6-2596-4454-97f2-3762339de757",
        instance_id: "d7949cb6-2596-4454-97f2-3762339de757",
        instance_type: "Block_SFB",
        instance_name: "GET_SFB",
        version: "1.3",
        implementation: "SFB",
        templates: &[("remote_type", "Remote"), ("local_type", "Variant")],
    },
    LadInstruction {
        name: "PID_Compact",
        version_id: "43a8157a-8505-49e8-9cf2-087a8ffc030d",
        instance_id: "43a8157a-8505-49e8-9cf2-087a8ffc030d",
        instance_type: "Block_FB",
        instance_name: "PID_Compact",
        version: "2.3",
        implementation: "FB",
        templates: &[],
    },
];

fn access<'a, 'i>(ident: Node<'a, 'i>) -> Result<Node<'a, 'i>, LadXmlError> {
    let containers: Vec<Node<'a, 'i>> = child_elements(ident)
        .filter(|c| c.tag_name().name() == "Access")
        .collect();
    check(
        containers.len() == 1 && child_elements(containers[0]).count() == 1,
        "ambiguous access",
    )?;
    Ok(child_elements(containers[0]).next().expect("one child"))
}

fn operand(
    parent: &mut NodeOut,
    uid: &str,
    ident: Node<'_, '_>,
    next_uid: &mut u64,
) -> Result<(), LadXmlError> {
    let reference = access(ident)?;
    let name = decoded(ident)?;
    let typ = attr(reference, "Type")?;
    let scope = attr(ident, "Scope")?;
    check(!name.is_empty(), "empty operand name")?;
    if reference.tag_name().name() == "Constant" {
        check(
            reference.attributes().all(|a| {
                matches!(
                    a.name(),
                    "Format"
                        | "FormatFlags"
                        | "RId"
                        | "TD"
                        | "Type"
                        | "TypeName"
                        | "Value"
                        | "ValueString"
                )
            }) && reference
                .attribute("FormatFlags")
                .is_none_or(|flags| flags == "TypeQualifier"),
            "unsupported Constant attributes",
        )?;
        shape(reference, &[])?;
        if typ == "HW_INTERFACE" && scope == "Global" {
            let c = add(
                add(
                    parent,
                    "Access",
                    &[("UId", uid), ("Scope", "GlobalConstant")],
                ),
                "Constant",
                &[],
            );
            c.attr("Name", name);
            return Ok(());
        }
        let format = match typ {
            "Word" => Some("Hex"),
            "Int" | "DInt" => Some("Dec_signed"),
            "Bool" => Some("Bool"),
            "Time" => Some("Time"),
            "Remote" | "Any" => Some("Any"),
            _ => None,
        };
        check(
            scope == "Constant"
                && format.is_some()
                && format == reference.attribute("Format")
                && reference.attribute("ValueString") == Some(name.as_str()),
            format!("unsupported literal {typ} {name}"),
        )?;
        if typ == "Time" {
            let c = add(
                add(
                    parent,
                    "Access",
                    &[("UId", uid), ("Scope", "TypedConstant")],
                ),
                "Constant",
                &[],
            );
            text(c, "ConstantValue", name, &[]);
            return Ok(());
        }
        let c = add(
            add(
                parent,
                "Access",
                &[("UId", uid), ("Scope", "LiteralConstant")],
            ),
            "Constant",
            &[],
        );
        text(c, "ConstantType", typ, &[]);
        let value = if typ == "Word" {
            name.strip_prefix("W#").unwrap_or(&name)
        } else {
            &name
        };
        text(c, "ConstantValue", value, &[]);
        return Ok(());
    }
    if reference.tag_name().name() == "InterfaceAccess" {
        check(
            scope == "Local" && reference.attribute("AccessModifier").unwrap_or("undef") == "undef",
            "modified access",
        )?;
        fields(reference, "AbsOffset AccessModifier RId TD Type TypeName")?;
        let objects: Vec<Node<'_, '_>> = child_elements(reference).collect();
        check(objects.len() == 1, "unsupported local operand")?;
        let obj = objects[0];
        check(
            obj.tag_name().name() == "AccessObject",
            "unsupported local operand",
        )?;
        fields(obj, "Name Type TD")?;
        shape(obj, &[])?;
        let component = decoded(obj)?;
        check(
            !component.is_empty()
                && name == format!("#{component}")
                && obj.attribute("Type") == Some(typ),
            "local path mismatch",
        )?;
        let symbol = add(
            add(
                parent,
                "Access",
                &[("UId", uid), ("Scope", "LocalVariable")],
            ),
            "Symbol",
            &[],
        );
        add(symbol, "Component", &[("Name", &component)]);
        return Ok(());
    }
    check(
        scope == "Global" && reference.attribute("AccessModifier").unwrap_or("undef") == "undef",
        "modified access",
    )?;
    let mut names = vec![name.clone()];
    let mut components: Option<Vec<(String, Option<String>)>> = None;
    match reference.tag_name().name() {
        "GlobalAccess" => {
            fields(
                reference,
                "AbsOffset AccessModifier AccessedArea DbNumber RId TD Type TypeName",
            )?;
            check(
                matches!(
                    typ,
                    "Bool" | "Int" | "DInt" | "Real" | "LReal" | "Word" | "DWord"
                ),
                "unknown DB value type",
            )?;
            let children: Vec<Node<'_, '_>> = child_elements(reference).collect();
            check(
                children.len() >= 2 && children[0].attribute("Type") == Some("Block_DB"),
                "expected DB path",
            )?;
            names.clear();
            let mut path = Vec::new();
            for obj in children {
                check(
                    obj.tag_name().name() == "AccessObject",
                    "indexed or unknown DB path",
                )?;
                let component = decoded(obj)?;
                let attributes: BTreeSet<&str> = obj.attributes().map(|a| a.name()).collect();
                let array = obj.attribute("Type") == Some("Array");
                let allowed: BTreeSet<&str> = if array {
                    "Name Type TD ArrayType ATD".split_whitespace().collect()
                } else {
                    "Name Type TD".split_whitespace().collect()
                };
                check(
                    attributes.is_subset(&allowed)
                        && attributes.contains("Name")
                        && attributes.contains("Type")
                        && attributes.contains("TD"),
                    "unsupported DB path member",
                )?;
                let kids: Vec<Node<'_, '_>> = child_elements(obj).collect();
                if array {
                    check(kids.len() == 1, "unsupported array index")?;
                    let index = kids[0];
                    check(
                        index.tag_name().name() == "Ident"
                            && index.attribute("Scope") == Some("Constant"),
                        "unsupported array index",
                    )?;
                    fields(index, "Name RefId Scope Version")?;
                    let ident_children: Vec<&str> =
                        child_elements(index).map(|c| c.tag_name().name()).collect();
                    check(
                        ident_children == ["Access"]
                            || ident_children == ["CrossRefInfo", "Access"],
                        "unsupported array index",
                    )?;
                    let index_name = decoded(index)?;
                    let constant = access(index)?;
                    check(
                        constant.tag_name().name() == "Constant"
                            && constant.attribute("Type") == Some("DInt")
                            && constant.attribute("Format") == Some("Dec_signed")
                            && constant.attribute("TypeName") == Some("DInt")
                            && constant.attribute("ValueString") == Some(index_name.as_str())
                            && !index_name.is_empty()
                            && child_elements(constant).next().is_none()
                            && constant.attributes().all(|a| {
                                matches!(
                                    a.name(),
                                    "Format"
                                        | "FormatFlags"
                                        | "RId"
                                        | "TD"
                                        | "Type"
                                        | "TypeName"
                                        | "Value"
                                        | "ValueString"
                                )
                            })
                            && constant
                                .attribute("FormatFlags")
                                .is_none_or(|flags| flags == "TypeQualifier"),
                        "unsupported array index",
                    )?;
                    names.push(format!("{component}[{index_name}]"));
                    path.push((component, Some(index_name)));
                    continue;
                }
                check(kids.is_empty(), "unsupported DB path member")?;
                names.push(component.clone());
                path.push((component, None));
            }
            check(names.join(".") == name.replace('"', ""), "DB path mismatch")?;
            components = Some(path);
        }
        "SimpleAccess" => {
            fields(
                reference,
                "AbsOffset AccessModifier RId Range SimpleAccessModifier TD Type TypeName",
            )?;
            shape(reference, &[])?;
            check(
                reference.attribute("SimpleAccessModifier") == Some("None")
                    && matches!(
                        (reference.attribute("Range"), typ),
                        (Some("Memory"), "Bool") | (Some("Output"), "Word")
                    ),
                "tag access",
            )?;
        }
        "AufDBBlock" => {
            shape(reference, &[])?;
            check(
                typ == "Multi_FB"
                    && matches!(
                        reference.attribute("TypeName"),
                        Some("TO_PositioningAxis" | "TO_SynchronousAxis")
                    ),
                "unknown whole DB operand",
            )?;
        }
        other => return fail(format!("unsupported operand {other}")),
    }
    let symbol = add(
        add(
            parent,
            "Access",
            &[("UId", uid), ("Scope", "GlobalVariable")],
        ),
        "Symbol",
        &[],
    );
    if let Some(path) = components {
        for (component, index) in path {
            if let Some(index) = index {
                let nested_uid = next_uid.to_string();
                *next_uid += 1;
                let comp = add(
                    symbol,
                    "Component",
                    &[("Name", &component), ("AccessModifier", "Array")],
                );
                let nested = add(
                    comp,
                    "Access",
                    &[("UId", &nested_uid), ("Scope", "LiteralConstant")],
                );
                let value = add(nested, "Constant", &[]);
                text(value, "ConstantType", "DInt", &[]);
                text(value, "ConstantValue", index, &[]);
            } else {
                add(symbol, "Component", &[("Name", &component)]);
            }
        }
    } else {
        for name in &names {
            add(symbol, "Component", &[("Name", name)]);
        }
    }
    Ok(())
}

fn instruction_of(name: &str) -> Option<&'static LadInstruction> {
    LAD_VERSIONS.iter().find(|instr| instr.name == name)
}

fn part(
    parent: &mut NodeOut,
    item: Node<'_, '_>,
    ids: &BTreeMap<String, Node<'_, '_>>,
    network: &str,
) -> Result<BTreeSet<String>, LadXmlError> {
    let uid = attr(item, "UId")?;
    if item.tag_name().name() == "CRef" {
        fields(item, "UId RefId")?;
        let children: Vec<Node<'_, '_>> = child_elements(item).collect();
        check(
            !children.is_empty()
                && children[0].tag_name().name() == "CodeBlock"
                && children[1..]
                    .iter()
                    .all(|c| c.tag_name().name() == "Instance")
                && children.len() <= 2,
            "unsupported call",
        )?;
        check(children.len() == 2, "only FB call supported")?;
        let code_node = children[0];
        let instance_node = children[1];
        fields(code_node, "UId RefId")?;
        shape(code_node, &[])?;
        fields(instance_node, "UId RefId")?;
        shape(instance_node, &[])?;
        let iface_ident = ids
            .get(attr(item, "RefId")?)
            .ok_or_else(|| LadXmlError::block("missing identifier"))?;
        let callee = ids
            .get(attr(code_node, "RefId")?)
            .ok_or_else(|| LadXmlError::block("missing identifier"))?;
        let instance = ids
            .get(attr(instance_node, "RefId")?)
            .ok_or_else(|| LadXmlError::block("missing identifier"))?;
        let block_info = access(*iface_ident)?;
        let call = access(*callee)?;
        let db = access(*instance)?;
        check(
            iface_ident.attribute("Scope") == Some("BlockInterfaceInfo")
                && block_info.tag_name().name() == "BlockInterfaceInfo"
                && block_info.attribute("BlockType") == Some("FB"),
            "only FB call supported",
        )?;
        let name = decoded(*callee)?;
        check(
            callee.attribute("Scope") == Some("Global")
                && call.tag_name().name() == "FBBlock"
                && call.attribute("BlockType") == Some("FB")
                && call.attribute("Type") == Some("Block_FB")
                && call.attribute("TypeName") == Some(name.as_str()),
            "only FB call supported",
        )?;
        check(
            instance.attribute("Scope") == Some("Global")
                && db.tag_name().name() == "AufDBBlock"
                && db.attribute("BlockType") == Some("DB")
                && db.attribute("Type") == Some("Block_FB")
                && db.attribute("TypeName") == Some(name.as_str()),
            "call instance mismatch",
        )?;
        let instance_name = decoded(*instance)?;
        check(!instance_name.is_empty(), "empty call instance")?;
        let out = add(parent, "Call", &[("UId", uid)]);
        let info = add(out, "CallInfo", &[("Name", &name), ("BlockType", "FB")]);
        let inst = add(
            info,
            "Instance",
            &[
                ("Scope", "GlobalVariable"),
                ("UId", attr(instance_node, "UId")?),
            ],
        );
        add(inst, "Component", &[("Name", &instance_name)]);
        return Ok(["en"].into_iter().map(str::to_owned).collect());
    }
    if item.tag_name().name() == "LRef" {
        shape(item, &["Instance"])?;
        if item.attribute("EN").is_some() || item.attribute("ENO").is_some() {
            fields(item, "UId RefId EN ENO")?;
            check(
                item.attribute("EN") == Some("false") && item.attribute("ENO") == Some("false"),
                "unsupported instruction flags",
            )?;
        } else {
            fields(item, "UId RefId")?;
        }
        let instance_node = child_elements(item).next().expect("one child");
        fields(instance_node, "UId RefId")?;
        shape(instance_node, &[])?;
        let lib = ids
            .get(attr(item, "RefId")?)
            .ok_or_else(|| LadXmlError::block("missing identifier"))?;
        let instance = ids
            .get(attr(instance_node, "RefId")?)
            .ok_or_else(|| LadXmlError::block("missing identifier"))?;
        let instr = access(*lib)?;
        let db = access(*instance)?;
        let name = decoded(*lib)?;
        let Some(spec) = instruction_of(&name) else {
            return fail(format!("unpaired instruction {name}"));
        };
        check(
            instr.tag_name().name() == "Instruction"
                && instr.attribute("VersionId") == Some(spec.version_id)
                && instr.attribute("NeedsInstance") == Some("True")
                && lib.attribute("Scope") == Some("Instruction")
                && db.tag_name().name() == "AufDBBlock"
                && db.attribute("Type") == Some(spec.instance_type)
                && db.attribute("TypeName") == Some(spec.instance_name)
                && (db.attribute("VersionId") == Some(spec.instance_id)
                    || db.attribute("VersionId") == Some(spec.version_id))
                && instance.attribute("Scope") == Some("Global"),
            format!("instruction or instance mismatch {name}"),
        )?;
        let usages: Vec<Node<'_, '_>> = instr
            .children()
            .filter(|c| c.is_element() && c.tag_name().name() == "InstructionUsages")
            .flat_map(child_elements)
            .filter(|u| u.tag_name().name() == "InstructionUsage")
            .filter(|u| {
                child_elements(*u)
                    .filter(|c| c.tag_name().name() == "Location")
                    .any(|loc| {
                        loc.attribute("NetId") == Some(network) && loc.attribute("UId") == Some(uid)
                    })
            })
            .collect();
        check(
            usages.len() == 1,
            format!("missing or ambiguous usage of {name}"),
        )?;
        let usage_children: Vec<Node<'_, '_>> = child_elements(usages[0]).collect();
        check(
            usage_children.len() >= 2
                && usage_children[0].tag_name().name() == "Location"
                && usage_children[1].tag_name().name() == "ImplementationDetails",
            format!("unsupported usage of {name}"),
        )?;
        let location = usage_children[0];
        fields(location, "NetId UId")?;
        shape(location, &[])?;
        check(
            location.attribute("NetId") == Some(network) && location.attribute("UId") == Some(uid),
            format!("usage location mismatch {name}"),
        )?;
        let implementation = usage_children[1];
        fields(implementation, "Type")?;
        check(
            implementation.attribute("Type") == Some(spec.implementation),
            format!("unknown implementation of {name}"),
        )?;
        if spec.implementation == "Sequence" {
            shape(implementation, &[])?;
        } else {
            shape(implementation, &["DetailsBlock"])?;
            let detail = child_elements(implementation).next().expect("DetailsBlock");
            fields(detail, "Number OrigPartName")?;
            shape(detail, &[])?;
            check(
                attr(detail, "OrigPartName")?.starts_with(&name),
                "unexpected implementation",
            )?;
        }
        let mut templates = BTreeMap::new();
        for child in &usage_children[2..] {
            check(
                child.tag_name().name() == "TemplateValue",
                format!("unknown usage child of {name}"),
            )?;
            fields(*child, "TemplateType Name Value")?;
            shape(*child, &[])?;
            check(
                child.attribute("TemplateType") == Some("type"),
                format!("unknown template type of {name}"),
            )?;
            let key = attr(*child, "Name")?.to_owned();
            check(
                templates
                    .insert(key, attr(*child, "Value")?.to_owned())
                    .is_none(),
                format!("repeated template value of {name}"),
            )?;
        }
        check(
            templates.len() == spec.templates.len()
                && spec
                    .templates
                    .iter()
                    .all(|(key, value)| templates.get(*key) == Some(&(*value).to_owned())),
            format!("unknown template values of {name}"),
        )?;
        let part = add(
            parent,
            "Part",
            &[("UId", uid), ("Name", &name), ("Version", spec.version)],
        );
        let child = add(
            part,
            "Instance",
            &[
                ("Scope", "GlobalVariable"),
                ("UId", attr(instance_node, "UId")?),
            ],
        );
        let instance_name = decoded(*instance)?;
        add(child, "Component", &[("Name", &instance_name)]);
        for (key, value) in spec.templates {
            text(
                part,
                "TemplateValue",
                *value,
                &[("Name", *key), ("Type", "Type")],
            );
        }
        let mut pins: BTreeSet<String> = instr
            .children()
            .filter(|c| c.is_element() && c.tag_name().name() == "Parameter")
            .filter_map(|p| p.attribute("Name").map(str::to_owned))
            .collect();
        pins.insert("en".to_owned());
        pins.insert("eno".to_owned());
        return Ok(pins);
    }
    check(
        item.tag_name().name() == "Part",
        format!("unknown part {}", item.tag_name().name()),
    )?;
    let name = attr(item, "Gate")?;
    if name == "Move" {
        fields(item, "UId Gate DisableENO")?;
        shape(item, &["TemplateValue"])?;
        let template = child_elements(item).next().expect("one child");
        shape(template, &[])?;
        check(
            item.attribute("DisableENO") == Some("true")
                && template.attribute("Name") == Some("Card")
                && template.attribute("Type") == Some("Cardinality")
                && template.text() == Some("1"),
            "unsupported Move",
        )?;
        let part = add(
            parent,
            "Part",
            &[("UId", uid), ("Name", "Move"), ("DisabledENO", "true")],
        );
        text(
            part,
            "TemplateValue",
            "1",
            &[("Name", "Card"), ("Type", "Cardinality")],
        );
        return Ok(["en", "eno", "in", "out1"]
            .into_iter()
            .map(str::to_owned)
            .collect());
    }
    fields(item, "UId Gate")?;
    check(
        matches!(name, "Contact" | "Coil" | "RCoil" | "SCoil"),
        format!("unsupported gate {name}"),
    )?;
    let part = add(parent, "Part", &[("UId", uid), ("Name", name)]);
    if child_elements(item).next().is_some() {
        shape(item, &["Negated"])?;
        let negated = child_elements(item).next().expect("one child");
        shape(negated, &[])?;
        check(
            name == "Contact" && negated.attribute("PinName") == Some("operand"),
            "unknown negation",
        )?;
        add(part, "Negated", &[("Name", "operand")]);
    }
    Ok(["in", "out", "operand"]
        .into_iter()
        .map(str::to_owned)
        .collect())
}

pub(super) fn ladder(
    source: &mut NodeOut,
    network: Node<'_, '_>,
    ids: &BTreeMap<String, Node<'_, '_>>,
    network_id: &str,
) -> Result<(), LadXmlError> {
    if child_elements(network).next().is_none() {
        let nonblank = network
            .children()
            .any(|c| c.is_text() && c.text().is_some_and(|t| !t.trim().is_empty()));
        check(!nonblank, "unknown LAD content")?;
        return Ok(());
    }
    shape(network, &["FlgNet"])?;
    let graph = child_elements(network).next().expect("FlgNet");
    check(
        graph
            .descendants()
            .filter(|n| n.is_element())
            .all(|n| n.tag_name().namespace() == Some(LAD_NS)),
        "unknown namespace",
    )?;
    shape(graph, &["Parts", "Wires"])?;
    fields(graph, "Lang Routed Version")?;
    let parts_node = child_elements(graph).next().expect("Parts");
    let wires_node = child_elements(graph).nth(1).expect("Wires");
    fields(parts_node, "")?;
    fields(wires_node, "")?;
    check(
        graph.attribute("Version") == Some("14.0.0.2")
            && graph.attribute("Lang") == Some("LAD_CLASSIC"),
        "unsupported graph version",
    )?;
    let mut declared_nodes: Vec<Node<'_, '_>> = child_elements(parts_node)
        .chain(child_elements(wires_node))
        .collect();
    for child in child_elements(parts_node) {
        declared_nodes.extend(
            child.descendants().filter(|n| {
                n.is_element() && matches!(n.tag_name().name(), "Instance" | "CodeBlock")
            }),
        );
    }
    let declared = index(declared_nodes.into_iter(), "UId")?;
    check(
        declared.keys().all(|key| {
            !key.is_empty() && key.bytes().all(|b| b.is_ascii_digit()) && !key.starts_with('0')
        }),
        "invalid UId",
    )?;
    let out = add(
        source,
        "FlgNet",
        &[("xmlns", &format!("{SW_NS}NetworkSource/FlgNet/v4"))],
    );
    let parts = add(out, "Parts", &[]);
    let mut next_uid: u64 = declared
        .keys()
        .filter_map(|key| key.parse().ok())
        .max()
        .unwrap_or(20)
        + 1;
    let mut operands: BTreeMap<String, Option<String>> = BTreeMap::new();
    let mut gates: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for item in child_elements(parts_node) {
        if item.tag_name().name() != "ORef" {
            continue;
        }
        shape(item, &[])?;
        let reference = item.attribute("RefId");
        if reference.is_some() {
            fields(item, "UId RefId")?;
        } else {
            fields(item, "UId")?;
        }
        let uid = attr(item, "UId")?.to_owned();
        if let Some(reference) = reference {
            let ident = ids
                .get(reference)
                .ok_or_else(|| LadXmlError::block("missing identifier"))?;
            operand(parts, &uid, *ident, &mut next_uid)?;
            operands.insert(uid, Some(reference.to_owned()));
        } else {
            operands.insert(uid, None);
        }
    }
    for item in child_elements(parts_node) {
        if item.tag_name().name() == "ORef" {
            continue;
        }
        let uid = attr(item, "UId")?.to_owned();
        let pins = part(parts, item, ids, network_id)?;
        gates.insert(uid, pins);
    }
    let wires = add(out, "Wires", &[]);
    let mut used: BTreeSet<String> = BTreeSet::new();
    let mut pins_seen: BTreeSet<(String, String)> = BTreeSet::new();
    for wire in child_elements(wires_node) {
        fields(wire, "UId")?;
        check(wire.tag_name().name() == "Wire", "bad wire")?;
        let terminals: Vec<Node<'_, '_>> = child_elements(wire).collect();
        check(terminals.len() >= 2, "bad wire")?;
        let form: Vec<&str> = terminals.iter().map(|t| t.tag_name().name()).collect();
        let allowed = matches!(
            form.as_slice(),
            ["PCon", "OCon"] | ["OCon", "PCon"] | ["PCon", "PCon"]
        ) || (form.first() == Some(&"Powerrail")
            && form[1..].iter().all(|tag| *tag == "PCon"));
        check(allowed, format!("unsupported wire [{}]", form.join(", ")))?;
        let line = add(wires, "Wire", &[("UId", attr(wire, "UId")?)]);
        for terminal in terminals {
            shape(terminal, &[])?;
            let uid = attr(terminal, "UId").ok();
            match terminal.tag_name().name() {
                "Powerrail" => {
                    fields(terminal, "")?;
                    add(line, "Powerrail", &[]);
                }
                "PCon" => {
                    fields(terminal, "UId PinName")?;
                    let pin = attr(terminal, "PinName")?;
                    let uid = uid.expect("UId field checked");
                    check(
                        gates.get(uid).is_some_and(|pins| pins.contains(pin))
                            && !pins_seen.contains(&(uid.to_owned(), pin.to_owned())),
                        format!("unknown or repeated pin {uid}.{pin}"),
                    )?;
                    pins_seen.insert((uid.to_owned(), pin.to_owned()));
                    add(line, "NameCon", &[("UId", uid), ("Name", pin)]);
                }
                "OCon" => {
                    fields(terminal, "UId")?;
                    let uid = uid.expect("UId field checked");
                    check(!used.contains(uid), format!("reused operand {uid}"))?;
                    used.insert(uid.to_owned());
                    let bound = operands
                        .get(uid)
                        .ok_or_else(|| LadXmlError::block(format!("unknown operand {uid}")))?;
                    if bound.is_some() {
                        add(line, "IdentCon", &[("UId", uid)]);
                    } else {
                        add(line, "OpenCon", &[("UId", uid)]);
                    }
                }
                other => return fail(format!("unsupported terminal {other}")),
            }
        }
    }
    let pins_parts: BTreeSet<&str> = pins_seen.iter().map(|(uid, _)| uid.as_str()).collect();
    let gate_names: BTreeSet<&str> = gates.keys().map(String::as_str).collect();
    check(
        !gates.is_empty()
            && used.iter().map(String::as_str).collect::<BTreeSet<_>>()
                == operands.keys().map(String::as_str).collect::<BTreeSet<_>>()
            && pins_parts == gate_names,
        "unused part",
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{LAD_VERSIONS, instruction_of};

    #[test]
    fn instruction_versions_cover_the_card_pairs() {
        assert_eq!(LAD_VERSIONS.len(), 15);
        for spec in LAD_VERSIONS {
            assert_eq!(instruction_of(spec.name).map(|s| s.name), Some(spec.name));
        }
        assert!(instruction_of("Other_Instr").is_none());
    }
}
