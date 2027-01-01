//! `sclbench card build`: turn an S7-1500 / PLCSIM Advanced card into a
//! folder `s7daemon-cli tia create --build DIR` can make a TIA project from.
//! The card is read only; blocks whose text is incomplete or protected, and
//! Siemens library blocks TIA has itself, are left out and named with reasons.

use crate::exit::Failure;
use crate::io::card::cycles::{INTERFACE_DIR, break_cycles};
use crate::io::card::{CardSource, load_card, load_dictionaries, prepare_output};
use crate::io::card_tags::read_tag_table;
use crate::io::card_text::{DecompressedBlock, decompress_block_docs, extension_for};
use crate::project::build::order::{Input, compile_order, named_blocks};
use crate::project::build::{tia_file_bytes, tia_tags_table};
use crate::symbols::TableRow;
use sclbench_s7card::{BlockKind, BlockTextInput, RenderedBlock, decode_xml_name, render_block};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

struct TextResult {
    rendered: RenderedBlock,
    left_out: Option<(String, String)>,
}

fn block_key(kind: BlockKind, number: u32) -> String {
    format!("{kind}{number}")
}

fn is_windows_reserved(segment: &str) -> bool {
    let upper = segment.trim().to_ascii_uppercase();
    matches!(
        upper.as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    )
}

/// The source filename TIA gives a block name: invalid Windows filename
/// characters become `_`, trailing dots/spaces are dropped, and Windows
/// reserved device names (`CON`, `PRN`, `AUX`, `NUL`, `COM1`..`9`, `LPT1`..`9`)
/// in any dot-separated segment are rewritten so TIA accepts the source name.
fn tia_source_name(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    for ch in name.chars() {
        if matches!(ch, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') || ch.is_control() {
            out.push('_');
        } else {
            out.push(ch);
        }
    }
    let trimmed = out.trim_end_matches([' ', '.']);
    if trimmed.is_empty() {
        return "block".to_owned();
    }
    let mut safe = String::with_capacity(trimmed.len() + 1);
    for (idx, seg) in trimmed.split('.').enumerate() {
        if is_windows_reserved(seg) {
            if idx == 0 {
                safe.push_str(seg);
                safe.push('_');
            } else {
                safe.push('_');
                safe.push_str(seg);
            }
        } else {
            if idx > 0 {
                safe.push('.');
            }
            safe.push_str(seg);
        }
    }
    safe
}

/// `tia_source_name`, made unique: two block names may differ only in characters a file name
/// cannot hold or in letter case, and the second file would silently replace the first.
fn unique_source_name(name: &str, key: &str, used: &mut BTreeSet<String>) -> String {
    let mut source = tia_source_name(name);
    while !used.insert(source.to_lowercase()) {
        source = format!("{source}_{key}");
    }
    source
}

fn push_note(notes: &mut BTreeMap<String, Vec<String>>, block: &str, text: String) {
    let list = notes.entry(block.to_owned()).or_default();
    if !list.contains(&text) {
        list.push(text);
    }
}

fn markdown_xml_text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn is_siemens_library(d: &DecompressedBlock) -> bool {
    let Some(xml) = d.ident_es.as_deref() else {
        return false;
    };
    let text = markdown_xml_text(xml);
    text.contains("<IsSystemLibraryElement") || text.contains("<IsSystem>True</IsSystem>")
}

fn left_out_reason(d: &DecompressedBlock, rendered: &RenderedBlock) -> Option<(String, String)> {
    if is_siemens_library(d) {
        return Some((
            "siemens_library".to_owned(),
            "Siemens library block which TIA has itself".to_owned(),
        ));
    }
    if rendered.protected {
        return Some(("protected".to_owned(), "know-how protected".to_owned()));
    }
    if !rendered.unrendered_networks.is_empty() {
        let parts: Vec<String> = rendered
            .unrendered_networks
            .iter()
            .map(|(lang, n)| format!("{lang} {n}"))
            .collect();
        return Some((
            "networks".to_owned(),
            format!("LAD/FBD/Motion networks not rendered: {}", parts.join(", ")),
        ));
    }
    if rendered.text.contains("??") {
        return Some(("unknown".to_owned(), "text has ??".to_owned()));
    }
    None
}

/// Parse a block's CompilerSettings document for its Mlfb/FwVersion target
/// attributes. XML attribute values use XmlConvert escape sequences.
fn compiler_target(bytes: &[u8]) -> Result<(Option<String>, Option<String>), String> {
    let text = std::str::from_utf8(bytes).map_err(|e| e.to_string())?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let doc = roxmltree::Document::parse(text).map_err(|e| e.to_string())?;
    let mut mlfb = None;
    let mut fw = None;
    for node in doc.descendants().filter(|n| n.is_element()) {
        if node.tag_name().name() != "Attribut" {
            continue;
        }
        let Some(key) = node.attribute("Key") else {
            continue;
        };
        let value = node.attribute("Value").unwrap_or("").trim();
        match key {
            "Mlfb" => mlfb = Some(decode_xml_name(value)),
            "FwVersion" => fw = Some(decode_xml_name(value)),
            _ => {}
        }
    }
    Ok((mlfb, fw))
}

fn is_plain_order(bytes: &[u8]) -> bool {
    if bytes.len() != 19 || &bytes[..5] != b"6ES7 " {
        return false;
    }
    let digits = || bytes[5..8].iter().all(|b| b.is_ascii_digit());
    let alnum = |part: &[u8]| part.iter().all(|b| b.is_ascii_alphanumeric());
    digits()
        && bytes[8] == b'-'
        && alnum(&bytes[9..14])
        && bytes[14] == b'-'
        && alnum(&bytes[15..19])
}

fn plain_order_numbers(files: &[Vec<u8>]) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for bytes in files {
        if bytes.len() < 19 {
            continue;
        }
        for i in 0..=bytes.len() - 19 {
            if is_plain_order(&bytes[i..i + 19]) {
                out.insert(String::from_utf8_lossy(&bytes[i..i + 19]).into_owned());
            }
        }
    }
    out
}

struct Device {
    line: Option<String>,
    note: Option<String>,
}

fn device_from_blocks(blocks: &[DecompressedBlock], plain: &BTreeSet<String>) -> Device {
    let mut values = BTreeSet::new();
    let mut issues = Vec::new();
    for d in blocks {
        let Some(bytes) = d.compiler_settings.as_deref() else {
            continue;
        };
        match compiler_target(bytes) {
            Ok((Some(mlfb), Some(fw))) => {
                values.insert(format!("{mlfb}/{fw}"));
            }
            Ok((mlfb, fw)) => {
                issues.push(format!("{} has Mlfb={:?} FwVersion={:?}", d.name, mlfb, fw));
            }
            Err(error) => issues.push(format!("{} property document: {error}", d.name)),
        }
    }
    if values.len() == 1 && issues.is_empty() {
        let value = values.iter().next().expect("one value").clone();
        let order = value.split_once('/').map(|(o, _)| o).unwrap_or("");
        if plain.contains(order) {
            return Device {
                line: Some(value),
                note: None,
            };
        }
        let listed: Vec<&str> = plain.iter().map(String::as_str).collect();
        return Device {
            line: None,
            note: Some(format!(
                "no tia-device.txt: block property documents say {value}, not among the plain order numbers of class 72 ({})",
                listed.join(", ")
            )),
        };
    }
    let found: Vec<&str> = values.iter().map(String::as_str).collect();
    let mut why = if values.is_empty() {
        "no Mlfb and FwVersion in the block property documents".to_owned()
    } else {
        format!(
            "block property documents do not agree: {}",
            found.join(", ")
        )
    };
    if !issues.is_empty() {
        why.push_str(&format!("; {}", issues.join("; ")));
    }
    if !found.is_empty() && plain.is_empty() {
        why.push_str("; class 72 has no plain order numbers");
    }
    Device {
        line: None,
        note: Some(format!("no tia-device.txt: {why}")),
    }
}

/// `sclbench card build FOLDER OUT [--dicts DIR]`
pub fn build(folder: &Path, out: &Path, explicit_dicts: Option<&Path>) -> Result<(), Failure> {
    let mut source = CardSource::open(folder)?;
    let card = load_card(&mut source)?;
    let loaded = load_dictionaries(explicit_dicts)?;
    if loaded.dictionaries.is_empty() {
        return Err(Failure::input(format!(
            "no dictionaries in {}: put the XML dictionary files there (default is the card-dicts folder in the cache folder, beside sysif.txt)",
            loaded.dir.display()
        )));
    }
    prepare_output(out)?;

    let mut remaining_budget = source.remaining_budget();
    let mut decompressed = Vec::with_capacity(card.blocks.len());
    let mut failed_decompress: BTreeMap<String, String> = BTreeMap::new();
    for block in &card.blocks {
        let key = block_key(block.meta.kind, block.meta.number);
        match decompress_block_docs(block, &loaded.dictionaries, &mut remaining_budget) {
            Ok(b) => decompressed.push(b),
            Err(reason) => {
                eprintln!("{}: {reason}", block.label());
                failed_decompress.insert(key, reason);
            }
        }
    }

    let inputs: Vec<BlockTextInput<'_>> = decompressed
        .iter()
        .map(|b| BlockTextInput {
            kind: b.kind,
            number: b.number,
            name: &b.name,
            title: b.title.as_deref(),
            comment: b.comment.as_deref(),
            non_retain: b.non_retain,
            ident_es: b.ident_es.as_deref(),
            block_interface: b.block_interface.as_deref(),
            line_comments: b.line_comments.iter().map(Vec::as_slice).collect(),
            ident_container: b.ident_container.as_deref(),
            networks: b.networks.iter().map(|(k, v)| (*k, v.as_slice())).collect(),
            nw_titles: b
                .nw_titles
                .iter()
                .map(|(k, v)| (*k, v.as_slice()))
                .collect(),
            nw_comments: b
                .nw_comments
                .iter()
                .map(|(k, v)| (*k, v.as_slice()))
                .collect(),
        })
        .collect();
    let lookup: BTreeMap<&str, BlockTextInput<'_>> = inputs
        .iter()
        .map(|input| (input.name, input.clone()))
        .collect();
    let mut rendered_by_key: BTreeMap<String, TextResult> = BTreeMap::new();
    let mut label_to_index: BTreeMap<String, usize> = BTreeMap::new();
    for (index, (b, input)) in decompressed.iter().zip(inputs.iter()).enumerate() {
        let key = block_key(b.kind, b.number);
        label_to_index.insert(key.clone(), index);
        match render_block(input, &lookup) {
            Ok(mut rendered) => {
                if b.kind == BlockKind::Db {
                    rendered.text = without_timer_state(&rendered.text);
                }
                let left_out = left_out_reason(b, &rendered);
                rendered_by_key.insert(key, TextResult { rendered, left_out });
            }
            Err(error) => {
                eprintln!("{error}");
                failed_decompress.insert(key, error.to_string());
            }
        }
    }

    let mut symbols: BTreeMap<String, String> = BTreeMap::new();
    for b in &card.blocks {
        symbols
            .entry(b.meta.name.to_ascii_uppercase())
            .or_insert_with(|| block_key(b.meta.kind, b.meta.number));
    }

    let mut left_out: Vec<(String, String)> = Vec::new();
    let mut left_out_reason: BTreeMap<String, String> = BTreeMap::new();
    let mut category_counts: BTreeMap<String, usize> = BTreeMap::new();
    // label, TIA source name, file name, text
    let mut included: Vec<(String, String, String, String)> = Vec::new();
    let mut used_names: BTreeSet<String> = BTreeSet::new();
    let mut written = 0usize;
    let mut notes: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for block in &card.blocks {
        let key = block_key(block.meta.kind, block.meta.number);
        if let Some(reason) = failed_decompress.get(&key) {
            let detail = format!("unreadable: {reason}");
            *category_counts.entry("unreadable".to_owned()).or_default() += 1;
            left_out_reason.insert(key.clone(), detail.clone());
            left_out.push((key, detail));
            continue;
        }
        let Some(index) = label_to_index.get(&key).copied() else {
            continue;
        };
        let result = rendered_by_key
            .get(&key)
            .expect("rendered result for decompressed block");
        if let Some((category, detail)) = &result.left_out {
            *category_counts.entry(category.clone()).or_default() += 1;
            left_out_reason.insert(key.clone(), detail.clone());
            left_out.push((key, detail.clone()));
            continue;
        }
        let d = &decompressed[index];
        let (_sub_dir, ext) = extension_for(d.kind, d.language, result.rendered.scl);
        let source_name = unique_source_name(&d.name, &key, &mut used_names);
        let file_name = format!("{source_name}.{ext}");
        let (bytes, missing) = tia_file_bytes(&result.rendered.text);
        if missing > 0 {
            push_note(
                &mut notes,
                &source_name,
                format!("{missing} characters neither cp1252 nor cp1251 has, written as ?"),
            );
        }
        fs::write(out.join(&file_name), bytes).map_err(|error| {
            Failure::input(format!("{}: {error}", out.join(&file_name).display()))
        })?;
        written += 1;
        included.push((key, source_name, file_name, result.rendered.text.clone()));
    }

    let label_to_source: BTreeMap<String, String> = included
        .iter()
        .map(|(label, source, _, _)| (label.clone(), source.clone()))
        .collect();
    let mut order_inputs: Vec<Input> = included
        .iter()
        .map(|(label, source, file, text)| {
            let mut labels = named_blocks(text, &symbols);
            labels.remove(label);
            let needs = labels
                .iter()
                .filter_map(|need| label_to_source.get(need).cloned())
                .collect();
            Input {
                block: source.clone(),
                file: Some(file.clone()),
                needs,
            }
        })
        .collect();
    let texts: BTreeMap<String, &str> = included
        .iter()
        .map(|(_, source, _, text)| (source.clone(), text.as_str()))
        .collect();
    let source_of: BTreeMap<String, String> = symbols
        .iter()
        .filter_map(|(name, label)| Some((name.clone(), label_to_source.get(label)?.clone())))
        .collect();
    let interfaces = break_cycles(&mut order_inputs, &texts, &source_of);
    if !interfaces.is_empty() {
        let dir = out.join(INTERFACE_DIR);
        fs::create_dir_all(&dir)
            .map_err(|error| Failure::input(format!("{}: {error}", dir.display())))?;
    }
    for interface in &interfaces {
        let path = out.join(&interface.file);
        fs::write(&path, tia_file_bytes(&interface.text).0)
            .map_err(|error| Failure::input(format!("{}: {error}", path.display())))?;
    }
    let (ordered, cycles) = compile_order(&order_inputs);
    for cycle in cycles {
        push_note(
            &mut notes,
            &cycle.block,
            format!("compile order cycle: {} names {}", cycle.block, cycle.names),
        );
    }
    for (_label, source, _, text) in &included {
        let labels = named_blocks(text, &symbols);
        let missing: Vec<String> = labels
            .iter()
            .filter_map(|need| {
                left_out_reason
                    .get(need)
                    .map(|reason| format!("{need} ({reason})"))
            })
            .collect();
        if !missing.is_empty() {
            push_note(
                &mut notes,
                source,
                format!("missing left-out {}", missing.join(", ")),
            );
        }
    }
    let ordered_names: Vec<String> = ordered.iter().map(|i| i.block.clone()).collect();
    let mut order_text = String::new();
    for input in &ordered {
        order_text.push_str(&format!(
            "{}\t{}\n",
            input.block,
            input.file.as_deref().unwrap_or_default()
        ));
    }
    let (order_bytes, _) = tia_file_bytes(&order_text);
    fs::write(out.join("tia-order.txt"), order_bytes).map_err(|error| {
        Failure::input(format!("{}: {error}", out.join("tia-order.txt").display()))
    })?;

    if !left_out.is_empty() {
        let mut text = String::new();
        for (name, reason) in &left_out {
            text.push_str(&format!("{name}\t{reason}\n"));
        }
        let (bytes, _) = tia_file_bytes(&text);
        fs::write(out.join("tia-left-out.txt"), bytes).map_err(|error| {
            Failure::input(format!(
                "{}: {error}",
                out.join("tia-left-out.txt").display()
            ))
        })?;
    }

    let (tag_table, tag_failed) = read_tag_table(&mut source, &loaded.dictionaries)?;
    let tag_rows: Vec<TableRow> = tag_table
        .rows
        .iter()
        .map(|row| TableRow {
            name: row.name.clone(),
            address: row.address.clone(),
            data_type: row.effective_type().to_owned(),
            comment: row
                .comments
                .first()
                .map(|(_, text)| text.clone())
                .unwrap_or_default(),
        })
        .collect();
    let tag_plc = "card";
    let tia_tags = tia_tags_table(tag_plc, &tag_rows);
    if let Some(text) = tia_tags.text() {
        fs::write(out.join("tia-tags.txt"), text.as_bytes()).map_err(|error| {
            Failure::input(format!("{}: {error}", out.join("tia-tags.txt").display()))
        })?;
    }
    let tag_count = tia_tags.tags.len();
    for (name, reason) in tia_tags.notes {
        push_note(&mut notes, &name, reason);
    }
    if tag_failed > 0 {
        push_note(
            &mut notes,
            "tia-tags",
            format!("{tag_failed} tag documents failed to read"),
        );
    }
    if tag_table.user_constants > 0 {
        push_note(
            &mut notes,
            "tia-tags",
            format!(
                "{} user constants not written: tia-tags.txt has no constant rows",
                tag_table.user_constants
            ),
        );
    }

    let plain = {
        let mut files = source.read_class_files("00000072", "0")?;
        files.extend(source.read_class_files("00000072", "1")?);
        plain_order_numbers(&files)
    };
    let device = device_from_blocks(&decompressed, &plain);
    if let Some(line) = &device.line {
        let (bytes, _) = tia_file_bytes(&format!("{line}\n"));
        fs::write(out.join("tia-device.txt"), bytes).map_err(|error| {
            Failure::input(format!("{}: {error}", out.join("tia-device.txt").display()))
        })?;
    }
    if let Some(note) = &device.note {
        push_note(&mut notes, "device", note.clone());
    }

    let mut note_text = String::new();
    for name in &ordered_names {
        if let Some(reasons) = notes.get(name) {
            note_text.push_str(&format!("{name}\t{}\n", reasons.join("; ")));
        }
    }
    for (name, reasons) in &notes {
        if ordered_names.contains(name) {
            continue;
        }
        note_text.push_str(&format!("{name}\t{}\n", reasons.join("; ")));
    }
    let (note_bytes, _) = tia_file_bytes(&note_text);
    fs::write(out.join("tia-notes.txt"), note_bytes).map_err(|error| {
        Failure::input(format!("{}: {error}", out.join("tia-notes.txt").display()))
    })?;

    let total = card.blocks.len();
    outln!("wrote {written} block files to {}", out.display())?;
    outln!(
        "blocks: {total} in card list, {written} written, {} left out",
        left_out.len()
    )?;
    for (category, count) in &category_counts {
        outln!("left out by reason: {category}: {count}")?;
    }
    if category_counts.is_empty() {
        outln!("left out by reason: none")?;
    }
    outln!(
        "tia-tags: {tag_count} tags{}",
        if tag_table.user_constants > 0 {
            format!(
                ", {} user constants (not written)",
                tag_table.user_constants
            )
        } else {
            String::new()
        }
    )?;
    match &device.line {
        Some(line) => outln!("tia-device: {line}")?,
        None => outln!(
            "tia-device: none: {}",
            device.note.as_deref().unwrap_or("not known")
        )?,
    }
    Ok(())
}

/// The members of an IEC timer, and whether a DB's source may give one a start value: TIA V18
/// writes all of them into its own sources and refuses four ("The tag is read-only"; one DB per
/// member imported). A counter's and an edge's members are all taken.
const TIMER_MEMBERS: [(&str, bool); 6] = [
    ("IN", true),
    ("PT", true),
    ("ST", false),
    ("RU", false),
    ("ET", false),
    ("Q", false),
];

/// `(owner, member, value)` of a line `a.b.MEMBER := value;`.
fn start_value(line: &str) -> Option<(&str, &str, &str)> {
    let (path, value) = line.trim().strip_suffix(';')?.split_once(" := ")?;
    let (owner, member) = path.rsplit_once('.').unwrap_or(("", path));
    Some((owner, member, value))
}

/// Without the start values TIA refuses in a timer. A timer is an owner with two or more members,
/// all of them a timer's. A value other than the default stays as a comment.
fn without_timer_state(text: &str) -> String {
    let mut owners: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for (owner, member, _) in text.lines().filter_map(start_value) {
        owners.entry(owner).or_default().insert(member);
    }
    owners.retain(|_, members| {
        members.len() > 1
            && members
                .iter()
                .all(|member| TIMER_MEMBERS.iter().any(|(name, _)| name == member))
    });
    let mut kept = Vec::new();
    for line in text.lines() {
        let refused = start_value(line).filter(|(owner, member, _)| {
            owners.contains_key(owner) && TIMER_MEMBERS.contains(&(*member, false))
        });
        match refused {
            None => kept.push(line.to_string()),
            Some((_, _, "FALSE" | "T#0MS")) => {}
            Some(_) => kept.push(format!("  // not taken by TIA Portal: {}", line.trim())),
        }
    }
    kept.join("\n")
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_timers_read_only_members_go() {
        let text = "BEGIN\n  a.T.ST := T#0MS;\n  a.T.PT := T#5S;\n  a.T.RU := TRUE;\n  a.T.IN := TRUE;\n  b.ST := T#0MS;\n  c.ST := T#1S;\n  c.PT := T#1S;\n  c.Other := 1;\n  e.CLK := FALSE;\n  e.Q := FALSE;\nEND_DATA_BLOCK";
        assert_eq!(
            without_timer_state(text),
            "BEGIN\n  a.T.PT := T#5S;\n  // not taken by TIA Portal: a.T.RU := TRUE;\n  a.T.IN := TRUE;\n  b.ST := T#0MS;\n  c.ST := T#1S;\n  c.PT := T#1S;\n  c.Other := 1;\n  e.CLK := FALSE;\n  e.Q := FALSE;\nEND_DATA_BLOCK"
        );
    }

    use super::*;

    #[test]
    fn names_that_meet_in_one_file_name_stay_apart() {
        let mut used = BTreeSet::new();
        assert_eq!(unique_source_name("A => B", "FC1", &mut used), "A =_ B");
        assert_eq!(unique_source_name("A =< B", "FC2", &mut used), "A =_ B_FC2");
        assert_eq!(unique_source_name("a =_ b", "FC3", &mut used), "a =_ b_FC3");
    }

    fn decompressed_with_settings(xml: Option<&str>) -> DecompressedBlock {
        DecompressedBlock {
            kind: BlockKind::Fb,
            number: 1,
            name: "Demo".to_owned(),
            language: sclbench_s7card::Language::Stl,
            title: None,
            comment: None,
            non_retain: false,
            ident_es: None,
            block_interface: None,
            compiler_settings: xml.map(|s| s.as_bytes().to_vec()),
            line_comments: Vec::new(),
            ident_container: None,
            networks: Vec::new(),
            nw_titles: Vec::new(),
            nw_comments: Vec::new(),
        }
    }

    #[test]
    fn source_names_follow_tia_filenames() {
        assert_eq!(tia_source_name("Pump 1"), "Pump 1");
        assert_eq!(tia_source_name("A/B<C>D:E\"F|G?H*I"), "A_B_C_D_E_F_G_H_I");
        assert_eq!(tia_source_name("Trailing... "), "Trailing");
        assert_eq!(tia_source_name("..."), "block");
    }

    #[test]
    fn compiler_settings_and_plain_order_numbers_are_read() {
        let xml = "\u{feff}<?xml version=\"1.0\"?><CompilerSettingsDocument><Target>\
                   <Attribut Key=\"FwVersion\" Value=\"V2.8\" />\
                   <Attribut Key=\"Mlfb\" Value=\"_x0036_ES7_x0020_510-1DJ01-0AB0\" />\
                   </Target></CompilerSettingsDocument>";
        let (mlfb, fw) = compiler_target(xml.as_bytes()).unwrap();
        assert_eq!(mlfb.as_deref(), Some("6ES7 510-1DJ01-0AB0"));
        assert_eq!(fw.as_deref(), Some("V2.8"));
        let found = plain_order_numbers(&[
            b"junk\x13\x006ES7 510-1DJ01-0AB0\x13\x006ES7 131-6BH01-0BA0".to_vec(),
        ]);
        assert!(found.contains("6ES7 510-1DJ01-0AB0"));
        assert!(found.contains("6ES7 131-6BH01-0BA0"));
        assert!(!found.contains("6ES7 999-XXXXX-XXXX"));
    }

    #[test]
    fn device_needs_agreement_and_a_class_72_plain_order() {
        let xml = "<?xml version=\"1.0\"?><CompilerSettingsDocument><Target>\
                   <Attribut Key=\"FwVersion\" Value=\"V2.8\" />\
                   <Attribut Key=\"Mlfb\" Value=\"_x0036_ES7_x0020_510-1DJ01-0AB0\" />\
                   </Target></CompilerSettingsDocument>";
        let one = [decompressed_with_settings(Some(xml))];
        let mut plain = BTreeSet::new();
        plain.insert("6ES7 510-1DJ01-0AB0".to_owned());
        let good = device_from_blocks(&one, &plain);
        assert_eq!(good.line.as_deref(), Some("6ES7 510-1DJ01-0AB0/V2.8"));
        assert!(good.note.is_none());
        let absent = device_from_blocks(&one, &BTreeSet::new());
        assert!(absent.line.is_none());
        assert!(absent.note.unwrap().contains("class 72"));
        let two = [
            decompressed_with_settings(Some(xml)),
            decompressed_with_settings(Some(
                "<CompilerSettingsDocument><Target><Attribut Key=\"FwVersion\" Value=\"V2.5\" />\
                 <Attribut Key=\"Mlfb\" Value=\"_x0036_ES7_x0020_510-1DJ01-0AB0\" /></Target></CompilerSettingsDocument>",
            )),
        ];
        let split = device_from_blocks(&two, &plain);
        assert!(split.line.is_none());
        assert!(split.note.unwrap().contains("do not agree"));
    }

    #[test]
    fn windows_reserved_source_name_segments_are_rewritten() {
        assert_eq!(tia_source_name("mem.aux"), "mem_aux");
        assert_eq!(tia_source_name("mem.AUX"), "mem_AUX");
        assert_eq!(tia_source_name("aux"), "aux_");
        assert_eq!(tia_source_name("CON.bar"), "CON_.bar");
        assert_eq!(tia_source_name("a.com1.b"), "a_com1.b");
        assert_eq!(tia_source_name("LPT9"), "LPT9_");
        assert_eq!(tia_source_name("normal.name"), "normal.name");
    }
}
