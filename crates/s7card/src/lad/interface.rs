//! Block interface sections and the static trigger interface lookup.

use super::xml::{
    NodeOut, SW_NS, add, attr, check, child_elements, decoded, fail, shape, text, with_doc,
};
use super::{LadTrigger, LadXmlError};
use roxmltree::Node;
use std::collections::BTreeSet;

fn payload_members<'a, 'i>(part: Node<'a, 'i>) -> Vec<Node<'a, 'i>> {
    part.children()
        .find(|c| c.is_element() && c.tag_name().name() == "Payload")
        .map(|p| {
            p.children()
                .filter(|c| c.is_element() && c.tag_name().name() == "Member")
                .flat_map(child_elements)
                .filter(|c| c.tag_name().name() == "Member")
                .collect()
        })
        .unwrap_or_default()
}

fn trigger_sections(
    entry: &mut NodeOut,
    triggers: &[LadTrigger<'_>],
    rid: &str,
    lib: Node<'_, '_>,
) -> Result<(), LadXmlError> {
    let hex = rid.strip_prefix("0x").unwrap_or(rid);
    let number = u32::from_str_radix(hex, 16)
        .map_err(|_| LadXmlError::block(format!("trigger RID {rid}")))?
        & 0xffff;
    let matches: Vec<&LadTrigger<'_>> = triggers
        .iter()
        .filter(|trigger| trigger.number == number)
        .collect();
    check(
        matches.len() == 1,
        format!("missing or ambiguous trigger interface FB{number}"),
    )?;
    let element = attr(lib, "LibElement")?;
    let fields_lib: Vec<&str> = element.split(':').collect();
    check(fields_lib.len() == 3, "trigger interface version mismatch")?;
    let expected = format!(
        "_BIVE:{}/{}/{}",
        fields_lib[1], fields_lib[2], fields_lib[0]
    );
    with_doc(matches[0].interface, "9370", |root| {
        shape(root, &["Part"])?;
        let part = child_elements(root).next().expect("Part");
        check(
            part.attribute("BlockRID") == Some(rid)
                && part.attribute("VersionElement") == Some(expected.as_str()),
            "trigger interface version mismatch",
        )?;
        let groups: Vec<Node<'_, '_>> = part
            .children()
            .filter(|c| c.is_element() && c.tag_name().name() == "Payload")
            .flat_map(child_elements)
            .filter(|c| c.tag_name().name() == "Root")
            .flat_map(child_elements)
            .filter(|c| c.tag_name().name() == "Member")
            .collect();
        let names: Vec<&str> = groups.iter().filter_map(|g| g.attribute("Name")).collect();
        check(
            names == ["Input", "Output", "InOut", "Static", "Temp"]
                && child_elements(groups[4])
                    .find(|c| c.tag_name().name() == "Member")
                    .is_none(),
            "unknown trigger sections",
        )?;
        let sections = add(entry, "Sections", &[]);
        for group in &groups[..4] {
            let section = add(sections, "Section", &[("Name", attr(*group, "Name")?)]);
            for field in child_elements(*group).filter(|c| c.tag_name().name() == "Member") {
                shape(field, &[])?;
                check(
                    field.attribute("RID") == Some("0x02000001"),
                    "unknown trigger member",
                )?;
                add(
                    section,
                    "Member",
                    &[("Name", &decoded(field)?), ("Datatype", "Bool")],
                );
            }
        }
        Ok(())
    })
}

pub(super) fn interface(
    attrs: &mut NodeOut,
    root: Node<'_, '_>,
    family: &str,
    triggers: &[LadTrigger<'_>],
) -> Result<(), LadXmlError> {
    shape(root, &["Part"])?;
    let block = child_elements(root).next().expect("Part");
    let sections = add(
        add(attrs, "Interface", &[]),
        "Sections",
        &[("xmlns", &format!("{SW_NS}Interface/v5"))],
    );
    let mut expected = vec!["Input", "Temp", "Constant"];
    if family == "FB" {
        expected.splice(1..1, ["Output", "InOut", "Static"]);
    }
    let groups: Vec<Node<'_, '_>> = block
        .children()
        .filter(|c| c.is_element() && c.tag_name().name() == "Payload")
        .flat_map(child_elements)
        .filter(|c| c.tag_name().name() == "Root")
        .flat_map(child_elements)
        .filter(|c| c.tag_name().name() == "Member")
        .collect();
    let names: Vec<&str> = groups
        .iter()
        .map(|g| g.attribute("Name").unwrap_or(""))
        .collect();
    check(names == expected, "unexpected sections")?;
    let parts: Vec<Node<'_, '_>> = block
        .children()
        .filter(|c| c.is_element() && c.tag_name().name() == "SubParts")
        .flat_map(child_elements)
        .collect();
    let mut seen: BTreeSet<String> = BTreeSet::new();
    for group in groups {
        let name = attr(group, "Name")?.to_owned();
        let section = add(sections, "Section", &[("Name", &name)]);
        let slot: usize = attr(group, "SubPartIndex")?.parse().unwrap_or(usize::MAX);
        let sub = parts.get(slot).copied();
        let mut children: Vec<Node<'_, '_>> = child_elements(group)
            .filter(|c| c.tag_name().name() == "Member")
            .collect();
        if name == "Static" {
            check(
                sub.and_then(|s| s.attribute("Kind")) == Some("StaticSection"),
                "unexpected static data",
            )?;
            children = sub.map(payload_members).unwrap_or_default();
        } else if children.is_empty() && (name == "Temp" || (family == "OB" && name == "Input")) {
            let kind = if name == "Temp" {
                "TempSection"
            } else {
                "InputSection"
            };
            if let Some(s) = sub.filter(|s| s.attribute("Kind") == Some(kind)) {
                children = payload_members(s);
            } else {
                check(
                    sub.is_none_or(|s| child_elements(s).next().is_none()),
                    format!("unsupported section {name}"),
                )?;
            }
        } else {
            let input_with_payload = family == "OB"
                && name == "Input"
                && sub.is_some_and(|s| s.attribute("Kind") == Some("InputSection"));
            let empty = sub.is_none_or(|s| child_elements(s).next().is_none());
            check(
                (empty || input_with_payload)
                    && (children.is_empty() || (family == "OB" && name == "Input")),
                format!("unsupported section {name}"),
            )?;
        }
        for member in children {
            shape(member, &[])?;
            let allowed: BTreeSet<&str> = "Name RID ID StdO LID MFlags Type SubPartIndex v"
                .split_whitespace()
                .collect();
            check(
                member.attributes().all(|a| allowed.contains(a.name())),
                "unknown member metadata",
            )?;
            let rid = attr(member, "RID")?;
            seen.insert(format!("{}|{}", rid, attr(member, "ID")?));
            let typ = match rid {
                "0x02000001" => "Bool",
                "0x02000034" => "USInt",
                "0x02000005" => "Int",
                "0x02000036" => "UDInt",
                "0x0200000B" => "Time",
                "0x020503E9" => "R_TRIG",
                _ => return fail(format!("unknown member type {rid}")),
            };
            let member_name = decoded(member)?;
            let informative = family == "OB" && name == "Input";
            let mut attrs_list: Vec<(&str, &str)> = vec![("Name", &member_name), ("Datatype", typ)];
            if !(family == "OB" && name == "Temp") {
                attrs_list.push(("Accessibility", "Public"));
            }
            let mut extra: Vec<(&str, &str)> = Vec::new();
            if informative {
                extra.push(("Informative", "true"));
            } else if family == "OB" {
                // Temp members carry only Name and Datatype.
            } else if typ == "R_TRIG" {
                let found = parts
                    .get(
                        attr(member, "SubPartIndex")?
                            .parse::<usize>()
                            .unwrap_or(usize::MAX),
                    )
                    .copied();
                let lib_part =
                    found.ok_or_else(|| LadXmlError::block("unpaired trigger version"))?;
                check(
                    lib_part.attribute("Block") == Some(typ)
                        && lib_part
                            .attribute("LibElement")
                            .is_some_and(|v| v.ends_with(":R_TRIG_1500:1.0.3")),
                    "unpaired trigger version",
                )?;
                extra.push(("Version", "1.0"));
            } else {
                check(typ == "Bool", "unsupported static type")?;
                extra.push(("Remanence", "NonRetain"));
            }
            attrs_list.extend(extra);
            let entry = add(section, "Member", &attrs_list);
            if family == "FB" {
                let flags = add(entry, "AttributeList", &[]);
                check(
                    member.attribute("MFlags").is_none_or(|f| f == "527"),
                    "unsupported member flags",
                )?;
                for key in [
                    "ExternalAccessible",
                    "ExternalVisible",
                    "ExternalWritable",
                    "SetPoint",
                ] {
                    let value = key != "SetPoint"
                        || (typ == "R_TRIG" && member.attribute("MFlags").is_none());
                    text(
                        flags,
                        "BooleanAttribute",
                        if value { "true" } else { "false" },
                        &[("Name", key), ("SystemDefined", "true")],
                    );
                }
                if typ == "R_TRIG" {
                    let lib_part = parts
                        .get(
                            attr(member, "SubPartIndex")?
                                .parse::<usize>()
                                .unwrap_or(usize::MAX),
                        )
                        .copied()
                        .ok_or_else(|| LadXmlError::block("unpaired trigger version"))?;
                    trigger_sections(entry, triggers, rid, lib_part)?;
                }
            }
        }
    }
    let all: BTreeSet<String> = block
        .descendants()
        .filter(|n| n.is_element() && n.tag_name().name() == "Member")
        .filter_map(|n| Some(format!("{}|{}", n.attribute("RID")?, n.attribute("ID")?)))
        .collect();
    check(seen == all, "unhandled interface member")?;
    Ok(())
}
