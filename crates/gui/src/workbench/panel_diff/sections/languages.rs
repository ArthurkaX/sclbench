use super::*;

pub(crate) fn languages_section(diff: &LanguageDiff) -> Vec<Row> {
    let mut rows = Vec::new();
    for change in &diff.differ_rows {
        let fields = vec![changed_field(
            "Language name",
            Some(change.a.clone()),
            Some(change.b.clone()),
        )];
        rows.push(row(
            change.name.clone(),
            "language name differs",
            Pill::Changed,
            fields,
            true,
            None,
        ));
    }
    for language in &diff.only_a_rows {
        let label = language_label(language.lcid, &language.name);
        let fields = vec![
            changed_field("LCID", language.lcid.map(|l| format!("0x{l:04x}")), None),
            changed_field("Language name", Some(language.name.clone()), None),
        ];
        rows.push(row(label, "only in A", Pill::OnlyA, fields, true, None));
    }
    for language in &diff.only_b_rows {
        let label = language_label(language.lcid, &language.name);
        let fields = vec![
            changed_field("LCID", None, language.lcid.map(|l| format!("0x{l:04x}"))),
            changed_field("Language name", None, Some(language.name.clone())),
        ];
        rows.push(row(label, "only in B", Pill::OnlyB, fields, true, None));
    }
    rows
}
