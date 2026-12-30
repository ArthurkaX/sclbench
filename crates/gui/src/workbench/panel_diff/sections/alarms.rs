use super::*;

fn alarm_text_field(row: &sclbench_cli::hmi::diff::AlarmTextDiff, spaces: bool) -> DetailField {
    let label = language_label(row.lcid, &row.language);
    let name = match spaces {
        true => format!("Text ({label}, spaces only)"),
        false => format!("Text ({label})"),
    };
    let (a, b) = if spaces {
        (
            row.a.as_deref().map(quote_visible_spaces),
            row.b.as_deref().map(quote_visible_spaces),
        )
    } else {
        (row.a.clone(), row.b.clone())
    };
    changed_field(&name, a, b)
}

pub(crate) fn alarms_section(diff: &AlarmDiff) -> Vec<Row> {
    let mut rows = Vec::new();
    for alarm in &diff.only_a_rows {
        let mut fields = vec![changed_field(
            "Alarm #",
            Some(alarm.number.to_string()),
            None,
        )];
        fields.push(changed_field("Trigger bit", alarm.trigger.clone(), None));
        fields.push(changed_field(
            "Acknowledge bit",
            alarm.acknowledge.clone(),
            None,
        ));
        for text in &alarm.texts {
            fields.push(changed_field(
                &format!("Text ({})", language_label(text.lcid, &text.language)),
                Some(text.text.clone()),
                None,
            ));
        }
        rows.push(row(
            format!("Alarm {}", alarm.number),
            "only in A",
            Pill::OnlyA,
            fields,
            true,
            None,
        ));
    }
    for alarm in &diff.only_b_rows {
        let mut fields = vec![changed_field(
            "Alarm #",
            None,
            Some(alarm.number.to_string()),
        )];
        fields.push(changed_field("Trigger bit", None, alarm.trigger.clone()));
        fields.push(changed_field(
            "Acknowledge bit",
            None,
            alarm.acknowledge.clone(),
        ));
        for text in &alarm.texts {
            fields.push(changed_field(
                &format!("Text ({})", language_label(text.lcid, &text.language)),
                None,
                Some(text.text.clone()),
            ));
        }
        rows.push(row(
            format!("Alarm {}", alarm.number),
            "only in B",
            Pill::OnlyB,
            fields,
            true,
            None,
        ));
    }
    let mut by_number: BTreeMap<i64, Vec<DetailField>> = BTreeMap::new();
    for trigger in &diff.trigger_rows {
        by_number
            .entry(trigger.number)
            .or_default()
            .push(changed_field(
                "Trigger bit",
                trigger.a.clone(),
                trigger.b.clone(),
            ));
    }
    for ack in &diff.acknowledge_rows {
        by_number.entry(ack.number).or_default().push(changed_field(
            "Acknowledge bit",
            ack.a.clone(),
            ack.b.clone(),
        ));
    }
    for text in &diff.text_rows {
        by_number
            .entry(text.number)
            .or_default()
            .push(alarm_text_field(text, false));
    }
    for text in &diff.spaces_only_rows {
        by_number
            .entry(text.number)
            .or_default()
            .push(alarm_text_field(text, true));
    }
    for (number, fields) in by_number {
        let subtitle = fields
            .iter()
            .map(|f| f.name.clone())
            .collect::<Vec<_>>()
            .join(", ");
        let mut all = vec![both_field(
            "Alarm #",
            number.to_string(),
            number.to_string(),
        )];
        all.extend(fields);
        rows.push(row(
            format!("Alarm {number}"),
            subtitle,
            Pill::Changed,
            all,
            true,
            None,
        ));
    }
    rows
}
