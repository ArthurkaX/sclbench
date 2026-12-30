use super::*;

fn limit_who(limit: &sclbench_cli::hmi::diff::LimitRow) -> String {
    limit
        .name
        .clone()
        .or_else(|| limit.tag.clone())
        .unwrap_or_else(|| "?".to_owned())
}

const PROJECT_LIMIT_NOTE: &str = "The panel has no such limit and no screen that was read uses the tag, so it is neither equal nor different.";

fn limit_only_row(
    limit: &sclbench_cli::hmi::diff::LimitRow,
    side: SlotSide,
    project_only: bool,
) -> Row {
    let present = |v: Option<String>| match side {
        SlotSide::A => (v, None),
        SlotSide::B => (None, v),
    };
    let (tag_a, tag_b) = present(limit.tag.clone());
    let (addr_a, addr_b) = present(limit.address.clone());
    let auth = limit
        .auth_level
        .map(|n| n.to_string())
        .unwrap_or_else(|| "none".to_owned());
    let (auth_a, auth_b) = present(Some(auth));
    let (type_a, type_b) = present(Some(limit.value_type.to_string()));
    let (range_a, range_b) = present(Some(limit.range.clone()));
    let fields = vec![
        changed_field("Tag", tag_a, tag_b),
        changed_field("Address", addr_a, addr_b),
        changed_field("Value type", type_a, type_b),
        changed_field("Range", range_a, range_b),
        changed_field("Auth level", auth_a, auth_b),
    ];
    let (tail, pill, counts, note) = if project_only {
        (
            "project only".to_owned(),
            Pill::ProjectOnly,
            false,
            Some(PROJECT_LIMIT_NOTE),
        )
    } else {
        (
            format!("only in {}", side.letter()),
            match side {
                SlotSide::A => Pill::OnlyA,
                SlotSide::B => Pill::OnlyB,
            },
            true,
            None,
        )
    };
    let subtitle = format!(
        "{} · {} · type {} · auth {} · {tail}",
        limit.address.as_deref().unwrap_or("none"),
        limit.range,
        limit.value_type,
        limit
            .auth_level
            .map(|n| n.to_string())
            .unwrap_or_else(|| "none".to_owned()),
    );
    row(limit_who(limit), subtitle, pill, fields, counts, note)
}

pub(crate) fn limits_section(diff: &LimitDiff, project_side: Option<SlotSide>) -> Vec<Row> {
    let mut rows = Vec::new();
    for change in &diff.differ_rows {
        let fields = change.fields.iter().map(pair_field).collect::<Vec<_>>();
        let title = change.name.clone().unwrap_or_else(|| "Limit".to_owned());
        let subtitle = change
            .fields
            .iter()
            .map(|f| format!("{}: {} → {}", field_name(&f.name), f.a, f.b))
            .collect::<Vec<_>>()
            .join(" · ");
        rows.push(row(title, subtitle, Pill::Changed, fields, true, None));
    }
    for limit in &diff.only_a_rows {
        rows.push(limit_only_row(limit, SlotSide::A, false));
    }
    for limit in &diff.only_b_rows {
        rows.push(limit_only_row(limit, SlotSide::B, false));
    }
    for limit in &diff.only_in_project_rows {
        let side = match project_side {
            Some(SlotSide::B) => SlotSide::B,
            _ => SlotSide::A,
        };
        rows.push(limit_only_row(limit, side, true));
    }
    rows
}
