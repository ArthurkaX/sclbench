use super::*;

fn tag_only_row(tag: &sclbench_cli::hmi::diff::TagRow, side: SlotSide, counts: bool) -> Row {
    let present = |v: String| match side {
        SlotSide::A => (Some(v), None),
        SlotSide::B => (None, Some(v)),
    };
    let (name_a, name_b) = present(tag.name.clone());
    let (addr_a, addr_b) = present(tag.address.clone());
    let (type_a, type_b) = present(tag.type_text.clone());
    let conn = tag
        .connection
        .clone()
        .unwrap_or_else(|| "internal".to_owned());
    let (conn_a, conn_b) = present(conn);
    let kind = match tag.internal {
        true => "internal",
        false => "PLC tag",
    }
    .to_owned();
    let (kind_a, kind_b) = present(kind);
    let fields = vec![
        changed_field("Tag name", name_a, name_b),
        changed_field("PLC address", addr_a, addr_b),
        changed_field("Data type", type_a, type_b),
        changed_field("Connection", conn_a, conn_b),
        changed_field("Kind", kind_a, kind_b),
    ];
    let mut subtitle = format!("{} · {}", tag.address, tag.type_text);
    if tag.internal {
        subtitle.push_str(" · internal");
    }
    let pill = if counts {
        subtitle.push_str(match side {
            SlotSide::A => " · only in A",
            SlotSide::B => " · only in B",
        });
        match side {
            SlotSide::A => Pill::OnlyA,
            SlotSide::B => Pill::OnlyB,
        }
    } else {
        subtitle.push_str(" · not counted");
        Pill::Internal
    };
    row(tag.name.clone(), subtitle, pill, fields, counts, None)
}

pub(crate) fn tags_section(diff: &TagDiff) -> Vec<Row> {
    let mut rows = Vec::new();
    let mut changes: BTreeMap<String, Vec<(&'static str, &FieldPair)>> = BTreeMap::new();
    for pair in &diff.address_rows {
        changes
            .entry(pair.name.clone())
            .or_default()
            .push(("PLC address", pair));
    }
    for pair in &diff.type_rows {
        changes
            .entry(pair.name.clone())
            .or_default()
            .push(("Data type", pair));
    }
    for pair in &diff.connection_rows {
        changes
            .entry(pair.name.clone())
            .or_default()
            .push(("Connection", pair));
    }
    for (name, pairs) in changes {
        let subtitle = pairs
            .iter()
            .map(|(_, p)| format!("{} → {}", p.a, p.b))
            .collect::<Vec<_>>()
            .join(" · ");
        let mut fields = vec![both_field("Tag name", &name, &name)];
        for (label, pair) in &pairs {
            fields.push(DetailField {
                name: (*label).to_owned(),
                a: Some(pair.a.clone()),
                b: Some(pair.b.clone()),
                differs: true,
            });
        }
        rows.push(row(
            name,
            subtitle,
            Pill::Changed,
            fields,
            true,
            Some("Tag cycle times, scaling and access levels are not compared yet."),
        ));
    }
    for renamed in &diff.renamed_rows {
        let conn = renamed
            .connection
            .clone()
            .unwrap_or_else(|| "internal".to_owned());
        let fields = vec![
            changed_field(
                "Tag name",
                Some(renamed.old.clone()),
                Some(renamed.new.clone()),
            ),
            both_field("PLC address", &renamed.address, &renamed.address),
            both_field("Data type", &renamed.type_text, &renamed.type_text),
            both_field("Connection", &conn, &conn),
        ];
        rows.push(row(
            format!("{} → {}", renamed.old, renamed.new),
            format!("{} · {} · renamed", renamed.address, renamed.type_text),
            Pill::Changed,
            fields,
            true,
            Some("Paired by address and type because each side had one candidate."),
        ));
    }
    for tag in &diff.only_a_rows {
        rows.push(tag_only_row(tag, SlotSide::A, true));
    }
    for tag in &diff.only_b_rows {
        rows.push(tag_only_row(tag, SlotSide::B, true));
    }
    for tag in &diff.internal_only_a_rows {
        rows.push(tag_only_row(tag, SlotSide::A, false));
    }
    for tag in &diff.internal_only_b_rows {
        rows.push(tag_only_row(tag, SlotSide::B, false));
    }
    rows
}
