//! WinCC flexible `.hmi` project database observations and their export
//! rendering, through the same typed matcher as `.fwx` panels.

use super::*;

/// Escape text that is quoted in an export or context line: a line break or
/// Markdown sign must not make a new row or heading.
pub(crate) fn escape_quoted(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '"' => out.push_str("\\\""),
            '#' | '*' | '`' | '|' | '<' | '>' | '[' | ']' => {
                out.push('\\');
                out.push(ch);
            }
            c => out.push(c),
        }
    }
    out
}

fn quoted(text: &str) -> String {
    format!("\"{}\"", escape_quoted(text))
}

fn wincc_field_text<T: std::fmt::Display>(field: &WinccField<T>) -> String {
    field
        .display_text()
        .unwrap_or_else(|| "<missing>".to_owned())
}

fn wincc_localized_detail(texts: &[wincc::LocalizedText]) -> String {
    if texts.is_empty() {
        return "(no text)".to_owned();
    }
    texts
        .iter()
        .map(|text| format!("{}: {}", escape_quoted(&text.language), quoted(&text.text)))
        .collect::<Vec<_>>()
        .join("; ")
}

fn project_connection_label(data: &WinccDatabase, index: Option<usize>) -> String {
    match index.and_then(|i| data.connections.get(i).map(|c| (i, c))) {
        Some((i, connection)) => {
            format!("connection {i} \"{}\"", escape_quoted(&connection.name))
        }
        None => "connection ?".to_owned(),
    }
}

/// How many distinct (connection, address) places carry each non-empty tag
/// comment in this project database.
fn project_comment_counts(data: &WinccDatabase) -> BTreeMap<String, usize> {
    let mut places: BTreeMap<String, BTreeSet<(Option<usize>, String)>> = BTreeMap::new();
    for tag in &data.tags {
        if tag.comment.trim().is_empty() {
            continue;
        }
        if let WinccField::Understood(TagAddress::Plc(address)) = &tag.address {
            places
                .entry(tag.comment.clone())
                .or_default()
                .insert((tag.connection_index, address.to_string()));
        }
    }
    places
        .into_iter()
        .map(|(comment, found)| (comment, found.len()))
        .collect()
}

fn project_notes(data: &WinccDatabase) -> ProjectNotes {
    let unread_tags = data
        .tags
        .iter()
        .filter(|tag| !tag.understood())
        .map(|tag| ProjectUnreadTag {
            name: tag.name.clone(),
            address: match &tag.address {
                WinccField::Understood(address) => Some(address.to_string()),
                WinccField::NotUnderstood { raw, .. } => raw.clone(),
            },
            type_text: match &tag.data_type {
                WinccField::Understood(data_type) => Some(data_type.to_string()),
                WinccField::NotUnderstood { raw, .. } => raw.clone(),
            },
            comment: (!tag.comment.trim().is_empty()).then(|| tag.comment.clone()),
            reason: tag
                .not_understood_reason()
                .unwrap_or_else(|| "not understood".to_owned()),
        })
        .collect();
    let text_lists = data
        .text_lists
        .iter()
        .map(|list| ProjectTextList {
            index: list.index,
            name: list.name.clone(),
            list_type: list.list_type.clone(),
            list_range: list.list_range.clone(),
            entries: list
                .entries
                .iter()
                .map(|entry| ProjectTextEntry {
                    range: match entry.min == entry.max {
                        true => format!("{}", entry.min),
                        false => format!("{}..={}", entry.min, entry.max),
                    },
                    texts: wincc_localized_detail(&entry.texts),
                    reason: entry.reason.clone(),
                })
                .collect(),
            reason: list.reason.clone(),
        })
        .collect();
    ProjectNotes {
        warnings: data.warnings.iter().map(ToString::to_string).collect(),
        unread_tags,
        text_lists,
        system_message_count: data.system_message_count,
        analog_alarm_count: data.analog_alarm_count,
        controller_alarm_count: data.controller_alarm_count,
    }
}

fn project_observations(data: &WinccDatabase) -> Vec<Observation> {
    let counts = project_comment_counts(data);
    let mut out = Vec::new();
    for tag in &data.tags {
        let WinccField::Understood(TagAddress::Plc(address)) = &tag.address else {
            continue;
        };
        let place = format!("tag \"{}\"", escape_quoted(&tag.name));
        let type_text = wincc_field_text(&tag.data_type);
        let mut detail = format!(
            "{} {} length {} array {}",
            wincc_field_text(&tag.address),
            type_text,
            tag.length,
            tag.array_count
        );
        if let Some(reason) = tag.not_understood_reason() {
            detail.push_str(&format!(" | NOT UNDERSTOOD: {reason}"));
        }
        let comment = (!tag.comment.trim().is_empty()).then(|| tag.comment.clone());
        let comment_addresses = comment
            .as_ref()
            .and_then(|text| counts.get(text).copied())
            .filter(|count| *count > 1);
        if let Some(text) = &comment {
            let connection = project_connection_label(data, tag.connection_index);
            let mut evidence = format!("comment {} (rank 6 evidence, {connection}", quoted(text));
            if let Some(count) = comment_addresses {
                evidence.push_str(&format!(", on {count} addresses"));
            }
            evidence.push(')');
            detail.push_str(" | ");
            detail.push_str(&evidence);
        }
        out.push(Observation {
            connection: tag.connection_index,
            address: address.clone(),
            source: SourceKind::Tag,
            place,
            detail,
            guess: None,
            screen: None,
            record_index: None,
            sort_value: None,
            comment,
            comment_addresses,
            differs: None,
            tag_name: Some(tag.name.clone()),
            type_text: Some(type_text),
            alarm_text: None,
        });
    }
    for alarm in &data.alarms {
        let text = wincc_localized_detail(&alarm.texts);
        let acknowledge = alarm.acknowledge.as_ref();
        for (field, role) in [
            (Some(&alarm.trigger), "trigger"),
            (acknowledge, "acknowledge"),
        ] {
            let Some(WinccField::Understood(bit)) = field else {
                continue;
            };
            out.push(Observation {
                connection: bit.connection_index,
                address: bit.address.clone(),
                source: SourceKind::Alarm,
                place: format!(
                    "alarm {} (message {}) {role}",
                    alarm.number, alarm.message_number
                ),
                detail: text.clone(),
                guess: None,
                screen: None,
                record_index: None,
                sort_value: None,
                comment: None,
                comment_addresses: None,
                differs: None,
                tag_name: None,
                type_text: None,
                alarm_text: Some(text.clone()),
            });
        }
    }
    out
}

/// Joins one kept `.hmi` project database to one program through the same
/// typed matcher and address groups as a `.fwx` panel.
pub fn join_project<P: ProgramLayouts + ?Sized>(
    panel: &str,
    data: &WinccDatabase,
    program: &P,
) -> PanelJoin {
    let connections = data
        .connections
        .iter()
        .map(|connection| JoinedConnection {
            name: connection.name.clone(),
            guid: Some(connection.guid.clone()),
            device_index: None,
            network_type: None,
            plc_address: None,
            rack: None,
            slot: None,
        })
        .collect::<Vec<_>>();
    let meta = PanelMeta {
        panel: panel.to_owned(),
        format: PanelFormat::HmiProject,
        device: String::new(),
        multi_connection: connections.len() > 1,
        connections,
        skipped: 0,
        project: Some(project_notes(data)),
        screens_not_read: true,
    };
    let layouts = Layouts::of(program);
    join_observations(
        meta,
        project_observations(data),
        program.program_id(),
        &layouts,
    )
}

fn tag_signature(group: &AddressGroup) -> Vec<(Option<String>, Option<String>)> {
    let mut tags: Vec<(Option<String>, Option<String>)> = group
        .items
        .iter()
        .filter(|item| item.source == SourceKind::Tag)
        .map(|item| (item.tag_name.clone(), item.type_text.clone()))
        .collect();
    tags.sort();
    tags.dedup();
    tags
}

fn describe_tag_signature(signature: &[(Option<String>, Option<String>)]) -> String {
    signature
        .iter()
        .map(|(name, type_text)| {
            let name = name.as_deref().unwrap_or("?");
            match type_text {
                Some(type_text) if !type_text.is_empty() => {
                    format!("tag {} type {}", quoted(name), quoted(type_text))
                }
                _ => format!("tag {}", quoted(name)),
            }
        })
        .collect::<Vec<_>>()
        .join("; ")
}

fn append_note(existing: &mut Option<String>, note: String) {
    match existing {
        Some(text) if text == &note => {}
        Some(text) => {
            if !text.contains(&note) {
                text.push_str("; ");
                text.push_str(&note);
            }
        }
        None => *existing = Some(note),
    }
}

/// Where a `.fwx` and a `.hmi` source of the same program give evidence at
/// the same address with another tag name, type or alarm text, say so on
/// each line and quote the other source; neither wins.
pub fn annotate_differences(joins: &mut [PanelJoin]) {
    let mut tag_notes: Vec<Vec<Option<String>>> = joins
        .iter()
        .map(|join| vec![None; join.groups.len()])
        .collect();
    let mut alarm_notes: Vec<Vec<Option<String>>> = joins
        .iter()
        .map(|join| vec![None; join.groups.len()])
        .collect();
    struct Snapshot {
        address: String,
        tags: Vec<(Option<String>, Option<String>)>,
        alarms: Vec<String>,
    }
    let snapshots: Vec<Vec<Snapshot>> = joins
        .iter()
        .map(|join| {
            join.groups
                .iter()
                .map(|group| {
                    let mut texts: Vec<String> = group
                        .items
                        .iter()
                        .filter(|item| item.source == SourceKind::Alarm)
                        .filter_map(|item| item.alarm_text.clone())
                        .collect();
                    texts.sort();
                    texts.dedup();
                    Snapshot {
                        address: group.address.clone(),
                        tags: tag_signature(group),
                        alarms: texts,
                    }
                })
                .collect()
        })
        .collect();
    for i in 0..joins.len() {
        for j in (i + 1)..joins.len() {
            if joins[i].format == joins[j].format || joins[i].program != joins[j].program {
                continue;
            }
            for (gi, group_i) in snapshots[i].iter().enumerate() {
                for (gj, group_j) in snapshots[j].iter().enumerate() {
                    if group_i.address != group_j.address {
                        continue;
                    }
                    let (tags_i, tags_j) = (&group_i.tags, &group_j.tags);
                    let (alarms_i, alarms_j) = (&group_i.alarms, &group_j.alarms);
                    if tags_i != tags_j && !tags_i.is_empty() && !tags_j.is_empty() {
                        let note_i = format!(
                            "differs from {}: {}",
                            escape_quoted(&joins[j].panel),
                            describe_tag_signature(tags_j)
                        );
                        let note_j = format!(
                            "differs from {}: {}",
                            escape_quoted(&joins[i].panel),
                            describe_tag_signature(tags_i)
                        );
                        append_note(&mut tag_notes[i][gi], note_i);
                        append_note(&mut tag_notes[j][gj], note_j);
                    }
                    if alarms_i != alarms_j && !alarms_i.is_empty() && !alarms_j.is_empty() {
                        let note_i = format!(
                            "differs from {}: alarm text {}",
                            escape_quoted(&joins[j].panel),
                            alarms_j
                                .iter()
                                .map(|text| quoted(text))
                                .collect::<Vec<_>>()
                                .join(", ")
                        );
                        let note_j = format!(
                            "differs from {}: alarm text {}",
                            escape_quoted(&joins[i].panel),
                            alarms_i
                                .iter()
                                .map(|text| quoted(text))
                                .collect::<Vec<_>>()
                                .join(", ")
                        );
                        append_note(&mut alarm_notes[i][gi], note_i);
                        append_note(&mut alarm_notes[j][gj], note_j);
                    }
                }
            }
        }
    }
    for (i, join) in joins.iter_mut().enumerate() {
        for (gi, group) in join.groups.iter_mut().enumerate() {
            for item in &mut group.items {
                match item.source {
                    SourceKind::Tag => {
                        if let Some(note) = &tag_notes[i][gi] {
                            append_note(&mut item.differs, note.clone());
                        }
                    }
                    SourceKind::Alarm => {
                        if let Some(note) = &alarm_notes[i][gi] {
                            append_note(&mut item.differs, note.clone());
                        }
                    }
                    _ => {}
                }
            }
        }
    }
}
/// The export text of one kept `.hmi` project database (`hmi/NAME.md`):
/// format, connections with their GUIDs, the same evidence groups as a
/// `.fwx` panel, named text lists apart, tags not understood, warnings and
/// screens explicitly not read.
pub fn markdown_project(panel: &str, joins: &[PanelJoin]) -> String {
    let mut out = format!("# HMI project database `{}`\n\n", escape_quoted(panel));
    let source = joins.first();
    let programs = joins.iter().filter(|join| !join.program.is_empty()).count();
    if let Some(join) = source {
        out += "- Format: WinCC flexible .hmi project database (read only)\n";
        out += &format!("- Programs: {programs}\n");
        out += "- Screens: not read\n";
        out += &format!(
            "- Connections: {} ({})\n",
            join.connections.len(),
            match join.multi_connection {
                true => "every line names its connection",
                false => "one connection",
            }
        );
        if let Some(notes) = &join.project {
            out += &format!("- Warnings: {}\n", notes.warnings.len());
            out += &format!("- Tags not understood: {}\n", notes.unread_tags.len());
            let entries: usize = notes.text_lists.iter().map(|list| list.entries.len()).sum();
            out += &format!(
                "- Named text lists: {} ({entries} entries)\n",
                notes.text_lists.len()
            );
            out += &format!(
                "- Not read: screens; Siemens system message texts ({} system messages), analog alarms ({}), controller alarms ({})\n",
                notes.system_message_count, notes.analog_alarm_count, notes.controller_alarm_count
            );
        }
        let counts = all_counts(joins);
        out += &format!(
            "- Addresses: {} (exact member {}, bit in word member {}, member in wider tag {}, tag inside a wider member {}, partial overlap {}, no block {}, unreadable layout {}, M/I/Q {})\n",
            counts.exact_member
                + counts.bit_in_word
                + counts.member_in_wider_tag
                + counts.tag_inside_wider_member
                + counts.partial_overlap
                + counts.no_block
                + counts.unreadable_layout
                + counts.non_db,
            counts.exact_member,
            counts.bit_in_word,
            counts.member_in_wider_tag,
            counts.tag_inside_wider_member,
            counts.partial_overlap,
            counts.no_block,
            counts.unreadable_layout,
            counts.non_db
        );
    }
    out += "\n## Connections\n\n";
    if source.is_none_or(|join| join.connections.is_empty()) {
        out += "- none\n";
    } else if let Some(join) = source {
        for (index, connection) in join.connections.iter().enumerate() {
            let name = escape_quoted(&connection.name);
            match &connection.guid {
                Some(guid) => {
                    out += &format!(
                        "- connection {index}: `{name}` (guid `{}`)\n",
                        escape_quoted(guid)
                    )
                }
                None => out += &format!("- connection {index}: `{name}`\n"),
            }
        }
    }
    out += "\n## Summary\n\n";
    let total = all_counts(joins);
    for (kind, count) in [
        (MatchKind::ExactMember, total.exact_member),
        (MatchKind::BitInWord, total.bit_in_word),
        (MatchKind::MemberInWiderTag, total.member_in_wider_tag),
        (
            MatchKind::TagInsideWiderMember,
            total.tag_inside_wider_member,
        ),
        (MatchKind::PartialOverlap, total.partial_overlap),
        (MatchKind::NoBlock, total.no_block),
        (MatchKind::UnreadableLayout, total.unreadable_layout),
        (MatchKind::NonDb, total.non_db),
    ] {
        out += &format!("- {}: {count}\n", kind.label());
    }
    let unmatched: Vec<&AddressGroup> = joins
        .iter()
        .flat_map(|j| &j.groups)
        .filter(|g| is_unmatched(g.match_kind))
        .collect();
    out += &format!("\n## No block in the program ({})\n\n", unmatched.len());
    if unmatched.is_empty() {
        out += "- none\n";
    }
    for group in &unmatched {
        for item in &group.items {
            let connection = match joins.first().is_some_and(|j| j.multi_connection) {
                true => format!(
                    " | {}",
                    group.connection.as_deref().unwrap_or("connection ?")
                ),
                false => String::new(),
            };
            out += &format!(
                "- {} | {}{} | {} | {} | {}",
                item.panel, group.address, connection, item.place, group.matched, item.detail
            );
            if let Some(differs) = &item.differs {
                out += &format!(" | {differs}");
            }
            out += "\n";
        }
    }
    for join in joins {
        if joins.len() > 1 && !join.program.is_empty() {
            out += &format!("\n## Program `{}`\n", join.program);
        }
        out += "\n## Evidence by DB and address\n\n";
        let mut dbs: BTreeMap<u16, Vec<&AddressGroup>> = BTreeMap::new();
        for group in &join.groups {
            if let Area::DataBlock(db) = group.raw_address.area {
                dbs.entry(db).or_default().push(group);
            }
        }
        if dbs.is_empty() {
            out += "- no DB addresses\n";
        }
        for (db, groups) in &dbs {
            out += &format!("### DB{db}\n\n");
            for group in groups {
                out += &format!(
                    "#### {} — {}: {}\n\n",
                    group.address,
                    group.match_kind.label(),
                    group.matched
                );
                for item in &group.items {
                    out += &render_item(join, group, item);
                }
                out += "\n";
            }
        }
        out += "## M/I/Q and other areas\n\n";
        let mut areas: BTreeMap<(u8, u16), Vec<&AddressGroup>> = BTreeMap::new();
        for group in &join.groups {
            if !matches!(group.raw_address.area, Area::DataBlock(_)) {
                areas
                    .entry(area_sort_key(&group.raw_address.area))
                    .or_default()
                    .push(group);
            }
        }
        if areas.is_empty() {
            out += "- none\n";
        }
        for groups in areas.values() {
            for group in groups {
                out += &format!(
                    "### {} — {}: {}\n\n",
                    group.address,
                    group.match_kind.label(),
                    group.matched
                );
                for item in &group.items {
                    out += &render_item(join, group, item);
                }
                out += "\n";
            }
        }
    }
    let notes = source.and_then(|join| join.project.as_ref());
    out += "\n## Tags not understood\n\n";
    if let Some(notes) = notes
        && !notes.unread_tags.is_empty()
    {
        for tag in &notes.unread_tags {
            out += &format!(
                "- `{}` | address {} | type {} | comment {} | NOT UNDERSTOOD: {}\n",
                escape_quoted(&tag.name),
                tag.address
                    .as_deref()
                    .map(quoted)
                    .unwrap_or_else(|| "<missing>".to_owned()),
                tag.type_text
                    .as_deref()
                    .map(quoted)
                    .unwrap_or_else(|| "<missing>".to_owned()),
                tag.comment
                    .as_deref()
                    .map(quoted)
                    .unwrap_or_else(|| "none".to_owned()),
                escape_quoted(&tag.reason)
            );
        }
    } else {
        out += "- none\n";
    }
    out += "\n## Warnings\n\n";
    if let Some(notes) = notes
        && !notes.warnings.is_empty()
    {
        for warning in &notes.warnings {
            out += &format!("- {}\n", escape_quoted(warning));
        }
    } else {
        out += "- none\n";
    }
    out += "\n## Named text lists\n\nNamed text lists of a `.hmi` project database; no link to a tag is guessed.\n\n";
    if let Some(notes) = notes
        && !notes.text_lists.is_empty()
    {
        for list in &notes.text_lists {
            out += &format!(
                "### Text list [{}] `{}` — type `{}`, range `{}`\n\n",
                list.index,
                escape_quoted(&list.name),
                escape_quoted(&list.list_type),
                escape_quoted(&list.list_range)
            );
            if let Some(reason) = &list.reason {
                out += &format!("- NOT UNDERSTOOD: {}\n", escape_quoted(reason));
            }
            if list.entries.is_empty() {
                out += "- no entries\n";
            }
            for entry in &list.entries {
                out += &format!("- range {} | {}", escape_quoted(&entry.range), entry.texts);
                if let Some(reason) = &entry.reason {
                    out += &format!(" | NOT UNDERSTOOD: {}", escape_quoted(reason));
                }
                out += "\n";
            }
            out += "\n";
        }
    } else {
        out += "- none\n";
    }
    out +=
        "\n## Screens\n\n- screens: not read (a .hmi project database is not read for screens)\n";
    out
}
