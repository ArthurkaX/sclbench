use super::*;

pub(crate) fn recipes_section(diff: &RecipeDiff) -> Vec<Row> {
    let mut rows = Vec::new();
    for change in &diff.differ_rows {
        let fields = change.fields.iter().map(pair_field).collect::<Vec<_>>();
        let subtitle = change
            .fields
            .iter()
            .map(|f| format!("{}: {} → {}", field_name(&f.name), f.a, f.b))
            .collect::<Vec<_>>()
            .join(" · ");
        rows.push(row(
            change.element.clone(),
            subtitle,
            Pill::Changed,
            fields,
            true,
            None,
        ));
    }
    for recipe in &diff.only_a_rows {
        let fields = vec![
            changed_field("Element", Some(recipe.element.clone()), None),
            changed_field("Tag", recipe.tag.clone(), None),
            changed_field("Address", recipe.address.clone(), None),
            changed_field("Data type", recipe.type_text.clone(), None),
        ];
        rows.push(row(
            recipe.element.clone(),
            "only in A",
            Pill::OnlyA,
            fields,
            true,
            None,
        ));
    }
    for recipe in &diff.only_b_rows {
        let fields = vec![
            changed_field("Element", None, Some(recipe.element.clone())),
            changed_field("Tag", None, recipe.tag.clone()),
            changed_field("Address", None, recipe.address.clone()),
            changed_field("Data type", None, recipe.type_text.clone()),
        ];
        rows.push(row(
            recipe.element.clone(),
            "only in B",
            Pill::OnlyB,
            fields,
            true,
            None,
        ));
    }
    rows
}
