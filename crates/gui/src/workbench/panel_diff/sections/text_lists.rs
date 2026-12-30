use super::*;

pub(crate) fn text_lists_section(diff: &TextListDiff, project_side: Option<SlotSide>) -> Vec<Row> {
    let mut rows = Vec::new();
    for probably in &diff.probably_rows {
        let title = match &probably.name {
            Some(name) => format!("probably {name}"),
            None => format!("probably {}", summary_who(&probably.list)),
        };
        let (a_summary, b_summary) = match (probably.other.as_ref(), probably.side) {
            (Some(other), "B") => (Some(other), Some(&probably.list)),
            (Some(other), _) => (Some(&probably.list), Some(other)),
            (None, "B") => (None, Some(&probably.list)),
            (None, _) => (Some(&probably.list), None),
        };
        let mut fields = summary_fields_pair(a_summary, b_summary);
        fields.extend(entry_fields(&probably.entries, "Value "));
        let counts = match (a_summary, b_summary) {
            (Some(a), Some(b)) => format!(
                "{} in A, {} in B",
                entry_count(a.entries),
                entry_count(b.entries)
            ),
            _ => summary_subtitle(&probably.list),
        };
        rows.push(row(
            title,
            format!("{counts} · probably the same list"),
            Pill::Changed,
            fields,
            true,
            Some("Only a near match: the entries differ."),
        ));
    }
    for differ in &diff.differ_rows {
        let mut fields = summary_fields_pair(Some(&differ.a), Some(&differ.b));
        fields.extend(entry_fields(&differ.entries, "Value "));
        let differing = differ.entries.len();
        let subtitle = format!(
            "{} in A, {} in B · {} {}",
            entry_count(differ.a.entries),
            entry_count(differ.b.entries),
            differing,
            if differing == 1 {
                "value differs"
            } else {
                "values differ"
            }
        );
        rows.push(row(
            differ.name.clone(),
            subtitle,
            Pill::Changed,
            fields,
            true,
            None,
        ));
    }
    for list in &diff.not_paired_a_rows {
        let fields = one_sided_summary_fields(list, SlotSide::A);
        rows.push(row(
            summary_who(list),
            format!("{} · not paired", summary_subtitle(list)),
            Pill::OnlyA,
            fields,
            true,
            None,
        ));
    }
    for list in &diff.not_paired_b_rows {
        let fields = one_sided_summary_fields(list, SlotSide::B);
        rows.push(row(
            summary_who(list),
            format!("{} · not paired", summary_subtitle(list)),
            Pill::OnlyB,
            fields,
            true,
            None,
        ));
    }
    for list in &diff.only_a_rows {
        let fields = one_sided_summary_fields(list, SlotSide::A);
        rows.push(row(
            summary_who(list),
            format!("{} · only in A", summary_subtitle(list)),
            Pill::OnlyA,
            fields,
            true,
            None,
        ));
    }
    for list in &diff.only_b_rows {
        let fields = one_sided_summary_fields(list, SlotSide::B);
        rows.push(row(
            summary_who(list),
            format!("{} · only in B", summary_subtitle(list)),
            Pill::OnlyB,
            fields,
            true,
            None,
        ));
    }
    let project_text = "only in the .hmi project (unused by screens)";
    let _ = project_side;
    for list in &diff.only_in_project_rows {
        let side = match project_side {
            Some(SlotSide::B) => SlotSide::B,
            _ => SlotSide::A,
        };
        let fields = one_sided_summary_fields(list, side);
        rows.push(row(
            summary_who(list),
            format!("{project_text} · {}", entry_count(list.entries)),
            Pill::ProjectOnly,
            fields,
            false,
            Some("A panel keeps only the lists its screens use, so this list is not counted as a difference."),
        ));
    }
    rows
}
