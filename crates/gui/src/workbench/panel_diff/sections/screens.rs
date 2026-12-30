use super::*;

fn screen_title(number: Option<u32>, name: &str) -> String {
    match number {
        Some(number) => format!("[{number}] {name}"),
        None => name.to_owned(),
    }
}

fn screen_fields_and_row(number: Option<u32>, name: &str, side: SlotSide) -> Row {
    let n = number.map_or_else(|| "none".to_owned(), |n| n.to_string());
    let mut fields = vec![changed_field(
        "Screen",
        Some(screen_title(number, name)),
        None,
    )];
    if side == SlotSide::B {
        fields[0].a = None;
        fields[0].b = Some(screen_title(number, name));
    }
    fields.push(DetailField {
        name: "Number".to_owned(),
        a: (side == SlotSide::A).then(|| n.clone()),
        b: (side == SlotSide::B).then_some(n),
        differs: true,
    });
    fields.push(DetailField {
        name: "Name".to_owned(),
        a: (side == SlotSide::A).then(|| name.to_owned()),
        b: (side == SlotSide::B).then(|| name.to_owned()),
        differs: true,
    });
    row(
        screen_title(number, name),
        match side {
            SlotSide::A => "only in A",
            SlotSide::B => "only in B",
        },
        match side {
            SlotSide::A => Pill::OnlyA,
            SlotSide::B => Pill::OnlyB,
        },
        fields,
        true,
        None,
    )
}

pub(crate) fn screens_section(diff: &ScreenDiff) -> Vec<Row> {
    let mut rows = Vec::new();
    for screen in &diff.only_a_rows {
        let mut r = screen_fields_and_row(screen.number, &screen.name, SlotSide::A);
        r.subtitle = format!(
            "{}x{} · {} · only in A",
            screen.width,
            screen.height,
            counted(screen.widgets, "widget", "widgets")
        );
        r.fields.push(DetailField {
            name: "Size".into(),
            a: Some(format!("{}x{}", screen.width, screen.height)),
            b: None,
            differs: true,
        });
        r.fields.push(DetailField {
            name: "Widget count".into(),
            a: Some(screen.widgets.to_string()),
            b: None,
            differs: true,
        });
        rows.push(r);
    }
    for screen in &diff.only_b_rows {
        let mut r = screen_fields_and_row(screen.number, &screen.name, SlotSide::B);
        r.subtitle = format!(
            "{}x{} · {} · only in B",
            screen.width,
            screen.height,
            counted(screen.widgets, "widget", "widgets")
        );
        r.fields.push(DetailField {
            name: "Size".into(),
            a: None,
            b: Some(format!("{}x{}", screen.width, screen.height)),
            differs: true,
        });
        r.fields.push(DetailField {
            name: "Widget count".into(),
            a: None,
            b: Some(screen.widgets.to_string()),
            differs: true,
        });
        rows.push(r);
    }
    for diff_row in &diff.differ_rows {
        let fields = diff_row.fields.iter().map(pair_field).collect::<Vec<_>>();
        let subtitle = diff_row
            .fields
            .iter()
            .map(|f| field_name(&f.name))
            .collect::<Vec<_>>()
            .join(", ");
        rows.push(row(
            screen_title(diff_row.number, &diff_row.name),
            subtitle,
            Pill::Changed,
            fields,
            true,
            None,
        ));
    }
    rows
}
